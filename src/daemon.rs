//! The long-running process sketchybar starts: owns the bars, listens on the socket, and keeps
//! the palette window warm so it appears on the first frame.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rune::{Align, App, AppHandle, AppSpec, DisplayTarget, OverlayPlacement, ScreenEdge, WindowOptions};

use crate::bars;
use crate::icons::AppIcons;
use crate::ipc;
use crate::lock;
use crate::mac::{ax, cf, skylight};
use crate::model::{Action, Bar, Entry, Kind};
use crate::palette::{Exec, Palette};
use crate::theme;
use crate::view;

static QUIT: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: i32) {
    QUIT.store(true, Ordering::SeqCst);
}

/// Leave the menu bar and Dock alone (`daemon --keep-bars`): palette only.
static KEEP_BARS: AtomicBool = AtomicBool::new(false);

pub fn run(keep_bars: bool) -> i32 {
    KEEP_BARS.store(keep_bars, Ordering::SeqCst);
    let Some(_lock) = take_lock() else { return 0 };
    // Before anything touches the bars, so an early SIGTERM still restores them.
    install_signal_handlers();
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default_hook(info);
        shutdown();
        std::process::exit(101);
    }));
    // Every quit Rune runs itself (logout, restart, `AppHandle::quit`) ends the process from
    // inside `run`, so the restore goes in its exit hook.
    rune::fast_exit(shutdown);
    let listener = match ipc::bind() {
        Ok(l) => l,
        Err(e) => {
            eprintln!("sketchy-cp: can't listen on {}: {e}", ipc::socket_path().display());
            return 1;
        }
    };
    // Ask once at launch; the palette explains the rest if it's refused.
    ax::is_trusted(true);
    if !keep_bars {
        bars::start();
    }

    let icons = Arc::new(AppIcons::load());
    let spec = AppSpec::<Palette> {
        families: (theme::SANS, theme::FAMILY),
        on_key: Some(view::on_key),
        ..AppSpec::new("sketchy-cp", view::SIZE, || unreachable!("state comes from App::init"), view::view)
    };
    let app = App::new(spec).windowless().accessory().keep_running().window_options(WindowOptions::launcher_panel().macos(|m| m.corner_radius(view::RADIUS).shadow(true)));
    let me = app.handle();
    let exec: Exec = Arc::new(execute);
    let init_me = me.clone();
    let app = app
        .init(move || {
            let mut p = Palette::new(icons, Some(init_me), Some(exec));
            p.set_manage_bars(!keep_bars);
            p
        })
        .on_focus(|s, focused, _| {
        if !focused {
            s.dismiss();
        }
    });

    {
        let me = me.clone();
        bars::on_change(move |b| me.update(move |s, _| s.set_bars(b)));
    }
    {
        let me = me.clone();
        ipc::serve(listener, move |cmd| command(&me, cmd));
    }
    watch_signals(me);
    app.run();
    shutdown();
    0
}

/// Take the single-daemon lock. A daemon that answers on the socket means this launch is a
/// duplicate (a sketchybar reload) and leaves; a held lock with no answer is a daemon on its way
/// out, restoring the bars, so wait for it rather than leave nothing running.
fn take_lock() -> Option<std::fs::File> {
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    loop {
        match lock::acquire() {
            Ok(Some(file)) => return Some(file),
            Ok(None) if ipc::send("ping").is_ok_and(|r| r == "pong") => {
                eprintln!("sketchy-cp: daemon already running");
                return None;
            }
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            Ok(None) => {
                eprintln!("sketchy-cp: another daemon holds {} but doesn't answer", lock::path().display());
                return None;
            }
            Err(e) => {
                eprintln!("sketchy-cp: can't take {}: {e}", lock::path().display());
                return None;
            }
        }
    }
}

/// SIGTERM, SIGINT, SIGHUP and SIGQUIT (sketchybar reloads, `kill`, a closed terminal) put the
/// bars back before the process goes. SIGKILL can't be caught; `sketchy-cp bars show` repairs.
fn install_signal_handlers() {
    let handler = on_signal as extern "C" fn(i32) as usize;
    // SAFETY: the handler only stores to an atomic, which is async-signal-safe.
    unsafe {
        for sig in [1, 2, 3, 15] {
            cf::signal(sig, handler);
        }
    }
}

fn watch_signals(me: AppHandle<Palette>) {
    std::thread::spawn(move || {
        while !QUIT.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(100));
        }
        // Rune's run loop ends the process itself, so put things back before asking it to.
        shutdown();
        me.quit();
        std::thread::sleep(Duration::from_secs(2));
        std::process::exit(0);
    });
}

fn shutdown() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    ipc::cleanup();
    if !KEEP_BARS.load(Ordering::SeqCst) {
        bars::restore();
    }
}

/// One socket command. Replies are short status lines for scripts.
fn command(me: &AppHandle<Palette>, cmd: &str) -> String {
    if QUIT.load(Ordering::SeqCst) {
        return "stopping".into();
    }
    let mut words = cmd.split_whitespace();
    let verb = words.next().unwrap_or("");
    let arg = words.next();
    let hidden = match arg {
        None | Some("toggle") => None,
        Some("hide") => Some(true),
        Some("show") => Some(false),
        Some(other) => return format!("error: expected toggle, show or hide, got {other}"),
    };
    match verb {
        "toggle" => {
            if me.is_visible() {
                me.hide();
            } else {
                show(me);
            }
        }
        "show" => show(me),
        "hide" => me.hide(),
        "menubar" | "dock" | "bars" if KEEP_BARS.load(Ordering::SeqCst) => {
            return "error: this daemon runs with --keep-bars and leaves the menu bar and Dock alone".into();
        }
        "menubar" => {
            bars::set(Bar::MenuBar, hidden);
        }
        "dock" => {
            bars::set(Bar::Dock, hidden);
        }
        "bars" => {
            bars::set(Bar::Both, hidden);
        }
        "status" => {}
        "ping" => return "pong".into(),
        "quit" => {
            QUIT.store(true, Ordering::SeqCst);
            return "bye".into();
        }
        _ => return format!("error: unknown command {verb:?}"),
    }
    status(me)
}

fn status(me: &AppHandle<Palette>) -> String {
    let b = bars::get();
    let word = |h: bool| if h { "hidden" } else { "shown" };
    // What the palette last loaded, for "why is it empty?" questions.
    let (tx, rx) = std::sync::mpsc::channel();
    me.update(move |s, _| {
        let _ = tx.send(format!("app={:?} menus={} extras={}", s.app_name, s.menus.len(), s.extras.len()));
    });
    let loaded = rx.recv_timeout(Duration::from_millis(500)).unwrap_or_else(|_| "app=? (UI busy)".into());
    format!(
        "menubar={} dock={} palette={} accessibility={} {loaded}",
        word(b.menu_hidden),
        word(b.dock_hidden),
        if me.is_visible() { "open" } else { "closed" },
        if ax::is_trusted(false) { "granted" } else { "missing" }
    )
}

/// Capture the front app before the panel shows, show the panel, then read menus off-thread.
fn show(me: &AppHandle<Palette>) {
    // SAFETY: no arguments.
    let own = unsafe { cf::getpid() };
    let pid = skylight::front_pid().filter(|&p| p != own);
    let trusted = ax::is_trusted(false);
    let name = pid.filter(|_| trusted).and_then(ax::app_name);
    let (tx_gen, rx_gen) = std::sync::mpsc::channel();
    let b = bars::get();
    me.update(move |s, tx| {
        let _ = tx_gen.send(s.begin(pid, name, trusted, b));
        tx.focus("query", false);
        Palette::scroll_to_top(tx);
    });
    // Centered, with a bit over a third of the spare height above.
    let margin = cf::pointer_display_height().map_or(140.0, |h| ((h - view::SIZE.1) * 0.354).max(0.0).round());
    me.place(DisplayTarget::UnderPointer, OverlayPlacement::Edge { edge: ScreenEdge::Top, margin, align: Align::Center, inset: 0.0 });
    me.open();
    if !trusted {
        return;
    }
    let me = me.clone();
    std::thread::spawn(move || {
        let Ok(generation) = rx_gen.recv_timeout(Duration::from_secs(2)) else { return };
        if let Some(pid) = pid {
            let menus = menu_entries(pid);
            me.update(move |s, _| s.set_menus(generation, pid, menus));
        }
        let extras = extra_entries();
        me.update(move |s, _| s.set_extras(generation, extras));
    });
}

fn menu_entries(pid: i32) -> Vec<Entry> {
    ax::menu_items(pid)
        .into_iter()
        .map(|m| {
            Entry::menu(&m.path, m.title, Action::Press(Some(m.el)))
                .shortcut(m.shortcut)
                .enabled(m.enabled)
                .checked(m.checked)
        })
        .collect()
}

fn extra_entries() -> Vec<Entry> {
    ax::extras()
        .into_iter()
        .map(|x| Entry::new(Kind::Extra, x.label, x.owner, "Menu bar extras", Action::PressExtra(Some(x.el))))
        .collect()
}

/// Run an action once the panel has handed keyboard focus back to the app it was opened over.
fn execute(action: Action) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(70));
        match action {
            Action::Press(Some(el)) => {
                if ax::is_enabled(&el) && !ax::press(&el) {
                    eprintln!("sketchy-cp: menu item didn't respond");
                }
            }
            Action::PressExtra(Some(el)) => {
                if !bars::click_extra(&el) {
                    eprintln!("sketchy-cp: status item didn't respond");
                }
            }
            Action::Toggle(bar) => {
                if !KEEP_BARS.load(Ordering::SeqCst) {
                    bars::set(bar, None);
                }
            }
            Action::OpenAccessibility => {
                let _ = std::process::Command::new("/usr/bin/open")
                    .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
                    .status();
            }
            Action::Press(None) | Action::PressExtra(None) => {}
        }
    });
}
