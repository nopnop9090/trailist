//! Which messages a click turns into, and which program wants them differently.
//!
//! An application says with `NIM_SETVERSION` how it expects to be told about the
//! mouse, and then not every application handles what it asked for. "Automatic"
//! follows the version, with the additions that have proved harmless. Every other
//! method is one the user picked for one program, so an exception made here cannot
//! change what any other icon receives.
//!
//! Nothing in this module touches Windows: it only decides. The host posts.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

const NIN_SELECT: u32 = 0x0400;
const WM_CONTEXTMENU: u32 = 0x007B;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;

/// What the user did to the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Gesture {
    Left,
    Right,
    Double,
}

/// How that is put to the program.
///
/// Read through a string, because an unknown name has to become `Auto`: as an
/// error it would make the whole settings file unreadable, and one typo in a
/// hand-edited rule would reset every other preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "String")]
pub enum Method {
    /// Whatever the registered version calls for.
    #[default]
    Auto,
    /// Classic mouse messages: press, then release.
    Classic,
    /// The classic press alone.
    ClassicDown,
    /// The classic release alone.
    ClassicUp,
    /// Press and release in the classic form, then the shell's own notification.
    Version3,
    /// The version-4 notification alone.
    Version4,
    /// Press, release and notification, all in the version-4 form.
    Version4Full,
    /// The version-4 notification, then the classic mouse messages.
    Both,
}

impl From<String> for Method {
    fn from(name: String) -> Self {
        match name.as_str() {
            "classic" => Self::Classic,
            "classicDown" => Self::ClassicDown,
            "classicUp" => Self::ClassicUp,
            "version3" => Self::Version3,
            "version4" => Self::Version4,
            "version4Full" => Self::Version4Full,
            "both" => Self::Both,
            _ => Self::Auto,
        }
    }
}

/// One message to post. The host adds the window, the callback and the point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub event: u32,
    /// The version-4 form: the point in `wParam`, event and id in `lParam`.
    /// Otherwise the id is in `wParam` and the event is all of `lParam`.
    pub packed: bool,
}

const fn classic(event: u32) -> Step {
    Step { event, packed: false }
}

const fn packed(event: u32) -> Step {
    Step { event, packed: true }
}

impl Gesture {
    /// Press, release, and what the shell calls the finished gesture.
    ///
    /// The press of a double-click is `WM_LBUTTONDBLCLK`: Windows sends that in
    /// place of the second button-down. It has no notification of its own.
    fn events(self) -> (u32, u32, Option<u32>) {
        match self {
            Self::Left => (WM_LBUTTONDOWN, WM_LBUTTONUP, Some(NIN_SELECT)),
            Self::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, Some(WM_CONTEXTMENU)),
            Self::Double => (WM_LBUTTONDBLCLK, WM_LBUTTONUP, None),
        }
    }

    /// The methods that differ for this gesture, in the order they are offered.
    fn methods(self) -> &'static [Method] {
        use Method::*;
        match self {
            Self::Left | Self::Right => &[
                Auto, Classic, ClassicDown, ClassicUp, Version3, Version4, Version4Full, Both,
            ],
            // Without a notification, version 3 is the classic pair again.
            Self::Double => &[Auto, Classic, ClassicDown, ClassicUp, Version4, Version4Full, Both],
        }
    }
}

/// The messages `method` posts for `gesture`, in order.
///
/// `version` is what the icon registered, zero when it never said. Only `Auto`
/// looks at it, and has to give what `tray::deliver` in the host gives, because an
/// ordinary click on an icon without a rule still goes that way.
pub fn steps(method: Method, gesture: Gesture, version: u32) -> Vec<Step> {
    let (down, up, notification) = gesture.events();
    match method {
        Method::Auto => {
            let method = match (version >= 4, gesture) {
                (true, _) => Method::Both,
                // The release would be a single click to Steam, which opens its
                // menu from it.
                (false, Gesture::Double) => Method::ClassicDown,
                (false, _) => Method::Classic,
            };
            steps(method, gesture, version)
        }
        Method::Classic => vec![classic(down), classic(up)],
        Method::ClassicDown => vec![classic(down)],
        Method::ClassicUp => vec![classic(up)],
        Method::Version3 => [Some(down), Some(up), notification]
            .into_iter()
            .flatten()
            .map(classic)
            .collect(),
        Method::Version4 => vec![packed(notification.unwrap_or(down))],
        Method::Version4Full => [Some(down), Some(up), notification]
            .into_iter()
            .flatten()
            .map(packed)
            .collect(),
        Method::Both => match notification {
            Some(event) => vec![packed(event), classic(down), classic(up)],
            None => vec![packed(down), classic(down)],
        },
    }
}

/// The message names as the Windows headers spell them, for the dialog.
fn event_name(event: u32) -> &'static str {
    match event {
        NIN_SELECT => "NIN_SELECT",
        WM_CONTEXTMENU => "WM_CONTEXTMENU",
        WM_LBUTTONDOWN => "WM_LBUTTONDOWN",
        WM_LBUTTONUP => "WM_LBUTTONUP",
        WM_LBUTTONDBLCLK => "WM_LBUTTONDBLCLK",
        WM_RBUTTONDOWN => "WM_RBUTTONDOWN",
        WM_RBUTTONUP => "WM_RBUTTONUP",
        _ => "?",
    }
}

/// One message as the dialog shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub name: &'static str,
    pub packed: bool,
}

/// One method the dialog offers, with what it would send.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub method: Method,
    pub messages: Vec<Message>,
}

/// Every method for every gesture, for an icon that registered `version`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offers {
    pub left: Vec<Offer>,
    pub right: Vec<Offer>,
    pub double: Vec<Offer>,
}

pub fn offers(version: u32) -> Offers {
    let of = |gesture: Gesture| {
        gesture
            .methods()
            .iter()
            .map(|&method| Offer {
                method,
                messages: steps(method, gesture, version)
                    .into_iter()
                    .map(|step| Message {
                        name: event_name(step.event),
                        packed: step.packed,
                    })
                    .collect(),
            })
            .collect()
    };
    Offers {
        left: of(Gesture::Left),
        right: of(Gesture::Right),
        double: of(Gesture::Double),
    }
}

/// What one program gets instead of the automatic choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Rule {
    pub left: Method,
    pub right: Method,
    pub double: Method,
}

impl Rule {
    pub fn method(&self, gesture: Gesture) -> Method {
        match gesture {
            Gesture::Left => self.left,
            Gesture::Right => self.right,
            Gesture::Double => self.double,
        }
    }
}

/// The rules in the settings file, by [`rule_key`].
pub type Rules = BTreeMap<String, Rule>;

pub fn method_for(rules: &Rules, key: Option<&str>, gesture: Gesture) -> Method {
    key.and_then(|key| rules.get(key))
        .map(|rule| rule.method(gesture))
        .unwrap_or_default()
}

/// The name a program keeps across restarts.
///
/// A registration without a GUID is only a window and a number, and both are new
/// the next time the program starts. The executable stays, so it is the key, and a
/// GUID is added where there is one to tell two icons of one program apart.
///
/// Version numbers in folder names become `*`. Discord lives in `app-1.0.9175` and
/// store apps carry theirs in the package folder, so the plain path would forget
/// the rule with every update.
pub fn rule_key(exe: &str, host_key: &str) -> Option<String> {
    let guid = host_key.strip_prefix("guid:");
    if exe.is_empty() {
        return guid.map(str::to_ascii_lowercase);
    }
    let lower = exe.to_lowercase();
    let path = match lower.rsplit_once('\\') {
        Some((folder, file)) => format!("{}\\{file}", without_versions(folder)),
        None => lower,
    };
    Some(match guid {
        Some(guid) => format!("{path}|{}", guid.to_ascii_lowercase()),
        None => path,
    })
}

/// Replaces every dotted number (`1.0.9175`) with `*`. A number without a dot is
/// more likely a name (`7zip`, `system32`) and stays.
fn without_versions(folder: &str) -> String {
    let mut out = String::with_capacity(folder.len());
    let mut rest = folder;
    while let Some(start) = rest.find(|ch: char| ch.is_ascii_digit()) {
        out.push_str(&rest[..start]);
        let run = &rest[start..];
        let end = run
            .find(|ch: char| !ch.is_ascii_digit() && ch != '.')
            .unwrap_or(run.len());
        let number = run[..end].trim_end_matches('.');
        if number.contains('.') {
            out.push('*');
        } else {
            out.push_str(number);
        }
        rest = &run[number.len()..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(method: Method, gesture: Gesture, version: u32) -> Vec<(u32, bool)> {
        steps(method, gesture, version)
            .into_iter()
            .map(|step| (step.event, step.packed))
            .collect()
    }

    /// The same sequences `tray::deliver` posts. Discord needs the press, Steam
    /// must not get a release after a double-click, MuMu needs the classic pair.
    #[test]
    fn automatic_is_what_the_host_posts_on_its_own() {
        use Gesture::*;
        assert_eq!(events(Method::Auto, Left, 0), [(0x201, false), (0x202, false)]);
        assert_eq!(events(Method::Auto, Right, 0), [(0x204, false), (0x205, false)]);
        assert_eq!(events(Method::Auto, Double, 0), [(0x203, false)]);
        assert_eq!(events(Method::Auto, Right, 3), [(0x204, false), (0x205, false)]);
        assert_eq!(
            events(Method::Auto, Left, 4),
            [(0x400, true), (0x201, false), (0x202, false)]
        );
        assert_eq!(
            events(Method::Auto, Right, 4),
            [(0x07B, true), (0x204, false), (0x205, false)]
        );
        assert_eq!(events(Method::Auto, Double, 4), [(0x203, true), (0x203, false)]);
    }

    #[test]
    fn a_chosen_method_ignores_the_registered_version() {
        for gesture in [Gesture::Left, Gesture::Right, Gesture::Double] {
            for &method in gesture.methods().iter().filter(|&&method| method != Method::Auto) {
                assert_eq!(steps(method, gesture, 0), steps(method, gesture, 4));
            }
        }
    }

    #[test]
    fn no_two_offered_methods_are_the_same() {
        for gesture in [Gesture::Left, Gesture::Right, Gesture::Double] {
            let methods = &gesture.methods()[1..];
            for (index, &one) in methods.iter().enumerate() {
                for &other in &methods[index + 1..] {
                    assert_ne!(steps(one, gesture, 0), steps(other, gesture, 0));
                }
            }
        }
    }

    #[test]
    fn the_full_forms_end_with_the_notification() {
        assert_eq!(
            events(Method::Version3, Gesture::Right, 0),
            [(0x204, false), (0x205, false), (0x07B, false)]
        );
        assert_eq!(
            events(Method::Version4Full, Gesture::Left, 0),
            [(0x201, true), (0x202, true), (0x400, true)]
        );
    }

    #[test]
    fn a_rule_survives_an_update_into_a_new_folder() {
        let old = rule_key(r"C:\Users\S\AppData\Local\Discord\app-1.0.9175\Discord.exe", "hwnd:1:id:2");
        let new = rule_key(r"C:\Users\S\AppData\Local\Discord\app-1.0.9180\Discord.exe", "hwnd:7:id:9");
        assert_eq!(old, new);
        assert_eq!(
            old.as_deref(),
            Some(r"c:\users\s\appdata\local\discord\app-*\discord.exe")
        );
        assert_eq!(
            rule_key(r"C:\Program Files\WindowsApps\Foo_1.2.3.0_x64__abc\Foo.exe", "").as_deref(),
            Some(r"c:\program files\windowsapps\foo_*_x64__abc\foo.exe")
        );
    }

    #[test]
    fn only_dotted_numbers_in_folders_are_versions() {
        assert_eq!(
            rule_key(r"C:\Windows\System32\7zip\tool2.1.exe", "").as_deref(),
            Some(r"c:\windows\system32\7zip\tool2.1.exe")
        );
        assert_eq!(without_versions(r"a\v2.\b"), r"a\v2.\b");
        assert_eq!(without_versions(r"müller\1.2"), r"müller\*");
    }

    #[test]
    fn a_guid_tells_two_icons_of_one_program_apart() {
        let one = rule_key(r"C:\a\b.exe", "guid:{AA}");
        assert_ne!(one, rule_key(r"C:\a\b.exe", "guid:{BB}"));
        assert_eq!(rule_key("", "guid:{AA}").as_deref(), Some("{aa}"));
        assert_eq!(rule_key("", "hwnd:1:id:2"), None);
    }

    #[test]
    fn an_unknown_method_in_the_file_is_automatic_rather_than_an_error() {
        let rule: Rule = serde_json::from_str(r#"{"left":"typo","right":"classicDown"}"#).unwrap();
        assert_eq!(rule.left, Method::Auto);
        assert_eq!(rule.right, Method::ClassicDown);
        assert_eq!(rule.double, Method::Auto);
    }

    #[test]
    fn every_method_reads_back_as_it_was_written() {
        for &method in Gesture::Left.methods() {
            let text = serde_json::to_string(&method).unwrap();
            assert_eq!(serde_json::from_str::<Method>(&text).unwrap(), method);
        }
    }
}
