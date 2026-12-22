//! sketchy-cp: a Catppuccin command palette over the hidden macOS menu bar.
//!
//! `sketchy-cp daemon` hides the menu bar and Dock and waits on a socket; `sketchy-cp toggle`
//! (bound in aerospace, clicked from sketchybar's Apple item) opens the palette over the front
//! app. Rune's headless flags (`--snap`, `--tree`, `--script`, …) render the palette over canned
//! Finder menus instead, touching nothing on the system.

mod bars;
mod daemon;
mod fixtures;
mod icons;
mod ipc;
mod lock;
mod mac;
mod model;
mod palette;
mod search;
mod theme;
mod view;

use rune::AppSpec;

const USAGE: &str = "usage:
  sketchy-cp daemon [--keep-bars]   hide the menu bar and Dock, serve the palette
                                    (--keep-bars: palette only, bars untouched)
  sketchy-cp toggle | show | hide   the palette
  sketchy-cp menubar [toggle|show|hide]
  sketchy-cp dock [toggle|show|hide]
  sketchy-cp bars [toggle|show|hide]  both at once
  sketchy-cp status | quit
  sketchy-cp dump                   print the front app's menus and the status items
  sketchy-cp --snap out.png [--scene NAME]   headless preview (scenes: --list-scenes)";

const HEADLESS: &[&str] = &["--snap", "--tree", "--script", "--list-scenes", "--video", "--strip", "--html", "--trace", "--scene"];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| HEADLESS.contains(&a.as_str())) {
        preview();
        return;
    }
    let code = match args.first().map(String::as_str) {
        Some("daemon") => daemon::run(args.iter().any(|a| a == "--keep-bars")),
        Some("dump") => dump(),
        Some("-h" | "--help" | "help") | None => {
            println!("{USAGE}");
            0
        }
        Some(_) => {
            let line = args.join(" ");
            match ipc::send(&line) {
                Ok(reply) if reply.starts_with("error") => {
                    eprintln!("sketchy-cp: {reply}");
                    2
                }
                Ok(reply) => {
                    println!("{reply}");
                    0
                }
                // A killed daemon leaves the bars hidden, so `show` works without one.
                Err(_) if repair(&args) => 0,
                Err(e) => {
                    eprintln!("sketchy-cp: daemon not reachable at {} ({e}); start it with `sketchy-cp daemon`", ipc::socket_path().display());
                    1
                }
            }
        }
    };
    std::process::exit(code);
}

/// `menubar show`, `dock show` or `bars show` with no daemon running: put the bars back directly.
fn repair(args: &[String]) -> bool {
    let (menu, dock) = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["menubar", "show"] => (true, false),
        ["dock", "show"] => (false, true),
        ["bars", "show"] => (true, true),
        _ => return false,
    };
    // A daemon that holds the lock but doesn't answer is starting or stopping and owns the bars.
    let Ok(Some(_lock)) = lock::acquire() else { return false };
    if menu {
        mac::skylight::apply_menu_bar(false);
    }
    if dock {
        mac::dock::apply_dock(false);
    }
    println!("no daemon running; shown directly");
    true
}

fn preview() {
    let (w, h) = view::SIZE;
    let pad = view::PREVIEW_PAD * 2.0;
    rune::run(AppSpec {
        scenes: fixtures::SCENES,
        families: (theme::SANS, theme::FAMILY),
        on_key: Some(view::on_key),
        ..AppSpec::new("sketchy-cp", (w + pad, h + pad), fixtures::palette, view::view)
    });
}

/// What the daemon would list for the app in front of this terminal.
fn dump() -> i32 {
    let started = std::time::Instant::now();
    let Some(pid) = mac::skylight::front_pid() else {
        eprintln!("sketchy-cp: no front app");
        return 1;
    };
    if !mac::ax::is_trusted(false) {
        let owners = mac::ax::status_item_owners();
        eprintln!("front pid {pid}; status items from: {}", owners.values().map(String::as_str).collect::<Vec<_>>().join(", "));
        eprintln!("sketchy-cp: this process isn't allowed Accessibility access, so menus can't be read");
        return 1;
    }
    let name = mac::ax::app_name(pid).unwrap_or_default();
    let items = mac::ax::menu_items(pid);
    let menus_ms = started.elapsed().as_millis();
    for m in &items {
        let keys = m.shortcut.as_ref().map(|s| s.caps().concat()).unwrap_or_default();
        let flags = format!("{}{}", if m.enabled { "" } else { " (disabled)" }, if m.checked { " ✓" } else { "" });
        println!("{}{}{}  {keys}{flags}", m.path.join(model::CRUMB), model::CRUMB, m.title);
    }
    let started = std::time::Instant::now();
    let extras = mac::ax::extras();
    for x in &extras {
        println!("[extra] {} — {}", x.label, x.owner);
    }
    eprintln!("{name} (pid {pid}): {} menu items in {menus_ms} ms, {} status items in {} ms", items.len(), extras.len(), started.elapsed().as_millis());
    0
}

#[cfg(test)]
mod tests;
