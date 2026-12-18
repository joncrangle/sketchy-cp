//! App glyphs from sketchybar-app-font, looked up through the bar's own `app_icons.lua`.

use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Default, Debug)]
pub struct AppIcons {
    map: HashMap<String, String>,
}

impl AppIcons {
    /// Reads `$CONFIG_DIR/app_icons.lua` (or `~/.config/sketchybar/app_icons.lua`). Missing or
    /// unreadable files give an empty table, and every app falls back to `:default:`.
    pub fn load() -> AppIcons {
        let path = std::env::var_os("CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/sketchybar")))
            .map(|d| d.join("app_icons.lua"));
        path.and_then(|p| std::fs::read_to_string(p).ok()).map(|s| AppIcons::parse(&s)).unwrap_or_default()
    }

    /// Lines look like `[ [[Safari]] ] = ':safari:',`.
    pub fn parse(source: &str) -> AppIcons {
        let mut map = HashMap::new();
        for line in source.lines() {
            let Some((name, rest)) = line.split_once("[[").and_then(|(_, r)| r.split_once("]]")) else { continue };
            let Some(glyph) = rest.split('\'').nth(1).filter(|g| g.starts_with(':') && g.ends_with(':')) else { continue };
            map.insert(name.to_owned(), glyph.to_owned());
        }
        AppIcons { map }
    }

    pub fn glyph(&self, app: &str) -> &str {
        self.map.get(app).map_or(":default:", String::as_str)
    }

    pub fn has(&self, app: &str) -> bool {
        self.map.contains_key(app)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_bar_table_and_falls_back() {
        let icons = AppIcons::parse("return {\n  [ [[Safari]] ] = ':safari:',\n  [ [[UGREEN NAS]] ] = ':ugreen-nas:',\n}");
        assert_eq!(icons.glyph("Safari"), ":safari:");
        assert_eq!(icons.glyph("UGREEN NAS"), ":ugreen-nas:");
        assert_eq!(icons.glyph("Nope"), ":default:");
    }
}
