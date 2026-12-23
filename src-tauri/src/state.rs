//! What the watcher thread and the commands share.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

use parking_lot::Mutex;

use crate::clicks::{Gesture, Method};
use crate::settings::Store;
use crate::types::{Fault, TrayItem};
use crate::win::host::HostIcon;
use crate::win::island;

/// The live list plus the few flags the watcher needs to tell its own actions
/// apart from the user's.
#[derive(Default)]
pub struct Shared {
    items: Mutex<Vec<TrayItem>>,
    /// The registrations behind the list, for the click dialog. Without their
    /// bitmaps, which the rows already carry.
    host_icons: Mutex<Vec<HostIcon>>,
    island: Mutex<Option<isize>>,
    /// Where the flyout sat when the panel was opened.
    ///
    /// Kept because a settings change has to re-place an open panel, and the shell
    /// does not need to be asked again for that: where this panel goes is a fact
    /// about the last read, not about the shell right now.
    flyout: Mutex<Option<island::Rect>>,
    /// Whether our panel is on screen. The watcher treats a flyout that appears
    /// while this is set as "the user wants the normal tray back".
    visible: AtomicBool,
    /// The open list came from the host, so clicks name a registration.
    direct: AtomicBool,
    /// A right-click left the list up so another row can be opened. Blur from
    /// the app's own menu must not count as "clicked away".
    menu_hold: AtomicBool,
    /// The click dialog is open. A test hands the foreground to the program, and
    /// the panel has to outlast that to offer the next one.
    configuring: AtomicBool,
    requests: Mutex<Option<Sender<Request>>>,
}

impl Shared {
    pub fn set_items(&self, items: Vec<TrayItem>, island_window: isize, flyout: island::Rect) {
        *self.items.lock() = items;
        *self.island.lock() = Some(island_window);
        *self.flyout.lock() = Some(flyout);
    }

    pub fn set_host_icons(&self, icons: Vec<HostIcon>) {
        *self.host_icons.lock() = icons;
    }

    pub fn host_icon(&self, key: &str) -> Option<HostIcon> {
        self.host_icons.lock().iter().find(|icon| icon.key == key).cloned()
    }

    pub fn items(&self) -> Vec<TrayItem> {
        self.items.lock().clone()
    }

    pub fn item_at(&self, index: usize) -> Option<TrayItem> {
        self.items.lock().get(index).cloned()
    }

    pub fn island(&self) -> Option<isize> {
        *self.island.lock()
    }

    /// Where the flyout sat when the panel was opened, for re-placing it.
    pub fn flyout(&self) -> Option<island::Rect> {
        *self.flyout.lock()
    }

    pub fn set_visible(&self, value: bool) {
        self.visible.store(value, Ordering::SeqCst);
        if !value {
            self.menu_hold.store(false, Ordering::SeqCst);
            self.configuring.store(false, Ordering::SeqCst);
        }
    }

    pub fn set_menu_hold(&self, value: bool) {
        self.menu_hold.store(value, Ordering::SeqCst);
    }

    pub fn menu_hold(&self) -> bool {
        self.menu_hold.load(Ordering::SeqCst)
    }

    pub fn set_configuring(&self, value: bool) {
        self.configuring.store(value, Ordering::SeqCst);
    }

    pub fn configuring(&self) -> bool {
        self.configuring.load(Ordering::SeqCst)
    }

    pub fn visible(&self) -> bool {
        self.visible.load(Ordering::SeqCst)
    }

    pub fn set_direct(&self, value: bool) {
        self.direct.store(value, Ordering::SeqCst);
    }

    pub fn direct(&self) -> bool {
        self.direct.load(Ordering::SeqCst)
    }

    /// Handed to the watcher once at startup; every later request goes through
    /// this channel so the shell is only ever touched from that one thread.
    pub fn attach(&self, sender: Sender<Request>) {
        *self.requests.lock() = Some(sender);
    }

    pub fn send(&self, request: Request) -> bool {
        self.requests
            .lock()
            .as_ref()
            .map(|sender| sender.send(request).is_ok())
            .unwrap_or(false)
    }
}

/// Work that has to happen on the watcher thread, because that is where UI
/// Automation lives and where a click that blocks for a third of a second is
/// allowed to block.
#[derive(Debug, Clone)]
pub enum Request {
    /// Show or hide the list. With the host attached this does not touch the chevron.
    Toggle,
    /// Activate the icon at `index`. `anchor` is the row, in screen pixels.
    Click {
        index: usize,
        right: bool,
        /// Second click of a double-click. Posts `WM_LBUTTONDBLCLK` and closes.
        double_click: bool,
        /// First click of a possible double-click. The message goes out, the
        /// list stays up until the double-click time passes.
        keep: bool,
        anchor: crate::win::host::ScreenRect,
    },
    /// Sends one click by a given method and leaves the panel open. Names the
    /// registration, because the list can be renumbered while the dialog is up.
    TestClick {
        host_key: String,
        gesture: Gesture,
        method: Method,
        anchor: crate::win::host::ScreenRect,
        answer: Sender<Result<(), Fault>>,
    },
    /// Hover entered or left the row. The panel stays open.
    Hover {
        index: usize,
        enter: bool,
        anchor: crate::win::host::ScreenRect,
    },
}

/// Everything Tauri manages for us.
pub struct AppState {
    pub shared: Arc<Shared>,
    pub store: Arc<Store>,
}

impl AppState {
    pub fn prefs(&self) -> crate::types::Prefs {
        self.store.prefs()
    }
}