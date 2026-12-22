//! Menu bar and Dock visibility, owned by the daemon.
//!
//! The daemon starts with both hidden, re-hides the menu bar every second while it should be
//! hidden (macOS brings it back on its own now and then), and shows both again when it exits.
//! A mutex serialises changes; it is never held across an Accessibility call, which can block for
//! as long as the app takes to answer.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};

use crate::mac::{ax, cf::Owned, dock, skylight};
use crate::model::Bar;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bars {
    pub menu_hidden: bool,
    pub dock_hidden: bool,
}

struct State {
    bars: Bars,
    /// A status-item click has the menu bar out; the tick leaves it alone until it's done.
    revealing: bool,
}

/// Shutdown is restoring both; nothing may hide them again. Outside the mutex so `restore` can
/// set it even when it can't get the lock.
static STOPPING: AtomicBool = AtomicBool::new(false);

fn stopping() -> bool {
    STOPPING.load(Ordering::SeqCst)
}

static STATE: Mutex<State> = Mutex::new(State {
    bars: Bars { menu_hidden: false, dock_hidden: false },
    revealing: false,
});
/// The last settled state, readable without waiting on a Dock restart that holds the mutex.
static SNAPSHOT: AtomicU8 = AtomicU8::new(0);
static ON_CHANGE: OnceLock<Box<dyn Fn(Bars) + Send + Sync>> = OnceLock::new();

fn lock() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn get() -> Bars {
    let v = SNAPSHOT.load(Ordering::Acquire);
    Bars { menu_hidden: v & 1 != 0, dock_hidden: v & 2 != 0 }
}

fn publish(b: Bars) {
    SNAPSHOT.store(b.menu_hidden as u8 | (b.dock_hidden as u8) << 1, Ordering::Release);
}

/// Called after every change, from the thread that made it.
pub fn on_change(f: impl Fn(Bars) + Send + Sync + 'static) {
    let _ = ON_CHANGE.set(Box::new(f));
}

fn changed(b: Bars) {
    if let Some(f) = ON_CHANGE.get() {
        f(b);
    }
}

/// Hide both and start the re-hide tick.
pub fn start() {
    {
        let mut s = lock();
        if stopping() {
            return;
        }
        s.bars = Bars { menu_hidden: true, dock_hidden: true };
        skylight::apply_menu_bar(true);
        dock::apply_dock(true);
        publish(s.bars);
    }
    std::thread::Builder::new()
        .name("menu-bar-tick".into())
        .spawn(|| {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let s = lock();
                if stopping() {
                    return;
                }
                if s.bars.menu_hidden && !s.revealing {
                    skylight::apply_menu_bar(true);
                }
            }
        })
        .expect("spawn tick");
}

/// Show both again and refuse any later change, as the daemon leaves the screen when it quits.
/// Safe to call from a panic hook: if the lock can't be had within a second (its holder may be
/// the panicking thread), it restores without it.
pub fn restore() {
    STOPPING.store(true, Ordering::SeqCst);
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut guard = loop {
        match STATE.try_lock() {
            Ok(g) => break Some(g),
            Err(TryLockError::Poisoned(e)) => break Some(e.into_inner()),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            Err(TryLockError::WouldBlock) => break None,
        }
    };
    if let Some(s) = guard.as_mut() {
        s.bars = Bars { menu_hidden: false, dock_hidden: false };
    }
    publish(Bars { menu_hidden: false, dock_hidden: false });
    skylight::apply_menu_bar(false);
    dock::apply_dock(false);
}

/// `hidden = None` flips; `Some(h)` sets. `Both` flips the pair together: both hide unless both
/// were already hidden.
pub fn set(bar: Bar, hidden: Option<bool>) -> Bars {
    let mut s = lock();
    if stopping() {
        return s.bars;
    }
    let before = s.bars;
    let b = &mut s.bars;
    match bar {
        Bar::MenuBar => b.menu_hidden = hidden.unwrap_or(!b.menu_hidden),
        Bar::Dock => b.dock_hidden = hidden.unwrap_or(!b.dock_hidden),
        Bar::Both => {
            let h = hidden.unwrap_or(!(b.menu_hidden && b.dock_hidden));
            b.menu_hidden = h;
            b.dock_hidden = h;
        }
    }
    let after = s.bars;
    if after.menu_hidden != before.menu_hidden && !s.revealing {
        skylight::apply_menu_bar(after.menu_hidden);
    }
    if after.dock_hidden != before.dock_hidden {
        dock::apply_dock(after.dock_hidden);
    }
    publish(after);
    drop(s);
    changed(after);
    after
}

/// Click a status item with the menu bar briefly revealed, so its popup has somewhere to hang,
/// then put the bar back as it should be.
pub fn click_extra(el: &Owned) -> bool {
    let hidden = {
        let mut s = lock();
        if stopping() {
            return false;
        }
        s.revealing = true;
        s.bars.menu_hidden
    };
    if hidden {
        skylight::apply_menu_bar(false);
        std::thread::sleep(Duration::from_millis(50));
    }
    let ok = ax::press_extra(el);
    let mut s = lock();
    s.revealing = false;
    if s.bars.menu_hidden && !stopping() {
        skylight::apply_menu_bar(true);
    }
    ok
}
