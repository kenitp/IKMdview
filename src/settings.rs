//! User preferences persisted as a small `key = value` file.

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub font_size: f32,
    /// Optional custom UI/prose font file. Empty selects a system font.
    pub font_path: String,
    /// Dark color scheme when true, light color scheme when false.
    pub dark_mode: bool,
    /// Maximum readable content width in logical pixels (0.0 = full width).
    pub max_width: f32,
    /// Automatically reload files when modified on disk.
    pub auto_reload: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            font_size: 15.0,
            font_path: String::new(),
            dark_mode: true,
            max_width: 860.0,
            auto_reload: true,
        }
    }
}

impl Settings {
    pub const FONT_SIZE_RANGE: std::ops::RangeInclusive<f32> = 10.0..=32.0;

    fn path() -> Option<PathBuf> {
        let base = if cfg!(windows) {
            std::env::var_os("APPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::home_dir().map(|h| h.join(".config")))
        };
        base.map(|b| b.join("IkMdView").join("settings.conf"))
    }

    pub fn load() -> Self {
        let mut s = Settings::default();
        let Some(text) = Self::path().and_then(|p| std::fs::read_to_string(p).ok()) else {
            return s;
        };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "font_size" => s.font_size = value.parse().unwrap_or(s.font_size),
                "font_path" => s.font_path = value.to_owned(),
                "dark_mode" => s.dark_mode = parse_bool(value),
                "max_width" => {
                    if let Ok(w) = value.parse::<f32>()
                        && (w == 0.0 || (480.0..=2400.0).contains(&w))
                    {
                        s.max_width = w;
                    }
                }
                "auto_reload" => s.auto_reload = parse_bool(value),
                _ => {}
            }
        }
        s.font_size = s
            .font_size
            .clamp(*Self::FONT_SIZE_RANGE.start(), *Self::FONT_SIZE_RANGE.end());
        s
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path =
            Self::path().ok_or_else(|| std::io::Error::other("config directory not found"))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = format!(
            "font_size = {}\nfont_path = {}\ndark_mode = {}\nmax_width = {}\nauto_reload = {}\n",
            self.font_size, self.font_path, self.dark_mode, self.max_width, self.auto_reload
        );
        std::fs::write(path, text)
    }
}

fn parse_bool(value: &str) -> bool {
    matches!(value, "1" | "true" | "yes" | "on")
}

#[cfg(test)]
mod tests {
    use super::parse_bool;

    #[test]
    fn bool_flag() {
        assert!(parse_bool("true"));
        assert!(parse_bool("1"));
        assert!(!parse_bool("false"));
        assert!(!parse_bool("0"));
    }
}
