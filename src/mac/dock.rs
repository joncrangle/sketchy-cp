//! The Dock: autohide stays on in both states, and "hidden"
//! means a 1000-second reveal delay with no animation.

use std::process::{Command, Stdio};
use std::time::Duration;

fn run(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn write(key: &str, kind: &str, value: &str) {
    run("/usr/bin/defaults", &["write", "com.apple.dock", key, kind, value]);
}

pub fn apply_dock(hide: bool) {
    write("autohide", "-bool", "true");
    if hide {
        write("autohide-delay", "-float", "1000");
        write("autohide-time-modifier", "-float", "0");
    } else {
        write("autohide-delay", "-float", "0");
        write("autohide-time-modifier", "-float", "0.1");
    }
    run("/usr/bin/killall", &["Dock"]);
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(100));
        if run("/usr/bin/pgrep", &["-x", "Dock"]) {
            return;
        }
    }
}
