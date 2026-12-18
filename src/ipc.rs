//! A Unix socket between the daemon and the one-shot commands aerospace and sketchybar run.
//! One line in (`toggle`, `menubar hide`, …), one line out.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

use crate::mac::cf::confstr;

/// This user's private temporary folder (`/var/folders/…/T/`), the same one whatever `TMPDIR` the
/// caller inherited, so the socket and lock aren't in world-writable `/tmp`.
pub fn runtime_dir() -> PathBuf {
    let mut buf = [0u8; 1024];
    // SAFETY: buf is writable for its full length. _CS_DARWIN_USER_TEMP_DIR = 65537.
    let n = unsafe { confstr(65537, buf.as_mut_ptr().cast(), buf.len()) };
    if n > 1 && n <= buf.len() {
        return PathBuf::from(String::from_utf8_lossy(&buf[..n - 1]).into_owned());
    }
    std::env::temp_dir()
}

pub fn socket_path() -> PathBuf {
    runtime_dir().join("sketchy-cp.sock")
}

/// Send one command to the running daemon and return its reply.
pub fn send(command: &str) -> std::io::Result<String> {
    let mut stream = UnixStream::connect(socket_path())?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.write_all(command.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    Ok(reply.trim_end().to_owned())
}

/// Claim the socket. Call only while holding the daemon lock: any socket file already there
/// belongs to a daemon that has died, and is replaced.
pub fn bind() -> std::io::Result<UnixListener> {
    let path = socket_path();
    let _ = std::fs::remove_file(&path);
    UnixListener::bind(&path)
}

/// Serve commands on a background thread; each runs on its own thread so a slow Dock restart
/// never holds up the palette.
pub fn serve(listener: UnixListener, handle: impl Fn(&str) -> String + Send + Sync + 'static) {
    let handle = std::sync::Arc::new(handle);
    std::thread::Builder::new()
        .name("ipc".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let handle = handle.clone();
                std::thread::spawn(move || {
                    // A client that never finishes its line doesn't get to hold a thread.
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut line = String::new();
                    let mut reader = BufReader::new(&stream);
                    if reader.read_line(&mut line).is_err() {
                        return;
                    }
                    let reply = handle(line.trim());
                    let mut stream = &stream;
                    let _ = stream.write_all(reply.as_bytes());
                    let _ = stream.write_all(b"\n");
                });
            }
        })
        .expect("spawn ipc");
}

pub fn cleanup() {
    let _ = std::fs::remove_file(socket_path());
}
