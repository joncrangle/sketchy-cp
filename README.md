# sketchy-cp

A command palette for a hidden macOS menu bar. It lists the front app's menu items, the status
items on the right of the menu bar, and toggles for the menu bar and Dock, then runs your pick
through Accessibility. Built with [Rune](https://github.com/anomalyco/rune) and themed in
Catppuccin Mocha. It's designed to sit alongside [SketchyBar](https://github.com/FelixKratz/SketchyBar).

While it runs, the daemon hides the menu bar and pushes the Dock out of reach (autohide with a
very long reveal delay). It shows both again when it exits, whether that's through `quit`,
SIGTERM/SIGINT/SIGHUP/SIGQUIT, a panic or logout. Only one daemon runs at a time.

## Requirements

- macOS, plus a recent Rust toolchain and [just](https://github.com/casey/just)
- Fonts, for icons (text is Inter, which is bundled): [LiterationMono Nerd Font](https://www.nerdfonts.com/) and
  [sketchybar-app-font](https://github.com/kvndrsslr/sketchybar-app-font). App glyphs are looked up
  through `$CONFIG_DIR/app_icons.lua`, falling back to `~/.config/sketchybar/app_icons.lua`. Apps
  that aren't in that file get a generic glyph.
- Accessibility access for the binary, or for whatever starts it (for example SketchyBar)

## Install

```sh
just install    # release build → bin/sketchy-cp, signed ad hoc
```

The first run asks for Accessibility access. Until you grant it, the palette shows a button that
opens the settings pane. Every `just install` changes the ad-hoc signature, so macOS may ask
again after a rebuild.

## Usage

```sh
sketchy-cp daemon               # hide the menu bar and Dock, serve the palette
sketchy-cp daemon --keep-bars   # palette only: leave the bars alone
sketchy-cp toggle               # open or close the palette
sketchy-cp menubar [toggle|show|hide]
sketchy-cp dock    [toggle|show|hide]
sketchy-cp bars    [toggle|show|hide]   # both at once
sketchy-cp status
sketchy-cp quit                 # restore the bars and exit
sketchy-cp dump                 # print what the palette would list for the front app
```

SIGKILL can't be caught, so if the daemon is killed that way, run `sketchy-cp bars show` to get
the bars back. The `show` commands work without a daemon.

### SketchyBar and AeroSpace

Start the daemon from your SketchyBar config and toggle the palette from an item:

```lua
sbar.exec '/path/to/sketchy-cp daemon &'

sbar.add('item', 'palette', {
  click_script = '/path/to/sketchy-cp toggle',
})
```

Bind a key in [AeroSpace](https://github.com/nikitabobko/AeroSpace) (or any hotkey tool):

```toml
[mode.main.binding]
ctrl-alt-space = 'exec-and-forget /path/to/sketchy-cp toggle'
```

## Keys

| Key | Action |
| --- | --- |
| type | fuzzy search: every space-separated word must match; typos are forgiven from 5 letters |
| ↑ ↓, ⌃N ⌃P, ⌃J ⌃K | move |
| PgUp PgDn, ⌃U ⌃D | move by 8 |
| ↩ | run the selected item |
| ⇥ / ⇧⇥, ⌘1–⌘4 | scope: All, Menus, Extras, System |
| esc | clear the query, then close |

With nothing typed, items are grouped under their top-level menu, starting with the front app's
own menus. The Apple menu comes after them. Disabled items are dimmed and can't be run.

Search runs on [`neo_frizbee`](https://crates.io/crates/neo_frizbee), the matcher behind
[fff](https://github.com/dmtrKovalenko/fff.nvim), set up the same way fff sets it up.

## Development

Rune's headless flags render the palette over canned Finder menus, with no effect on the system:

```sh
just test                                    # headless keyboard, mouse, ranking and scope tests
just snaps                                   # render every scene to target/snaps/*.png
cargo run -- --list-scenes
cargo run -- --snap out.png --scene search --scale 2
cargo run -- --tree out.json --scene search  # the element tree as JSON
```

- `src/mac/`: CoreFoundation and Accessibility bindings, SkyLight (the menu bar and the front app),
  Dock defaults
- `src/bars.rs`: the menu bar and Dock state, plus status-item clicks
- `src/daemon.rs`, `src/ipc.rs`, `src/lock.rs`: the daemon, its command socket and its
  single-instance lock (both live in the per-user temp folder)
- `src/palette.rs`, `src/view.rs`, `src/theme.rs`: the palette's state, its view, its colors
- `src/search.rs`: ranking and match highlighting
- `src/fixtures.rs`, `src/tests.rs`: preview scenes and tests

## License

MIT
