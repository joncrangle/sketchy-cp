default:
    @just --list

# Build, sign ad hoc and move into bin/. The move swaps in a new file, so a running daemon keeps
# its own copy. Re-signing changes the binary's identity, so macOS may ask for Accessibility again.
install:
    cargo build --release
    mkdir -p bin
    cp target/release/sketchy-cp bin/sketchy-cp.new
    codesign --force -s - bin/sketchy-cp.new
    mv -f bin/sketchy-cp.new bin/sketchy-cp

test:
    cargo test

# Render every preview scene to target/snaps/ (headless, touches nothing on the system).
snaps:
    cargo build
    mkdir -p target/snaps
    for s in $(target/debug/sketchy-cp --list-scenes); do target/debug/sketchy-cp --snap target/snaps/$s.png --scene $s --scale 2 >/dev/null 2>&1; done
    @ls target/snaps

# Restart the daemon (SIGTERM restores the bars, the new one hides them again).
restart:
    -pkill -TERM -f "sketchy-cp daemon"
    sleep 1
    nohup bin/sketchy-cp daemon >/dev/null 2>&1 &
