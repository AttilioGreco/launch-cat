//! Colours come from `~/.config/launch-cat/theme.json`, or from the file shared by
//! the desktop apps, `~/.config/desktop-theme.json`. Missing keys keep launch-cat's
//! own colours, unknown keys are ignored.
use eframe::egui::Color32;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub background: Color32,
    pub surface: Color32,
    /// Selected rows and raised blocks.
    pub elevated: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: Color32::from_rgb(18, 20, 25),
            surface: Color32::from_rgb(25, 28, 35),
            elevated: Color32::from_rgb(38, 48, 64),
            border: Color32::from_rgb(43, 48, 58),
            text: Color32::from_rgb(232, 236, 244),
            muted: Color32::from_rgb(144, 153, 169),
            accent: Color32::from_rgb(126, 181, 255),
        }
    }
}

impl Theme {
    pub fn load() -> Self {
        let Some(config) = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))
        else {
            return Self::default();
        };
        for path in [
            config.join("launch-cat/theme.json"),
            config.join("desktop-theme.json"),
        ] {
            match std::fs::read_to_string(&path) {
                Ok(text) => {
                    let (theme, problems) = Self::parse(&text);
                    for problem in problems {
                        eprintln!("launch-cat: {}: {problem}", path.display());
                    }
                    return theme;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => eprintln!("launch-cat: {}: {e}", path.display()),
            }
        }
        Self::default()
    }

    /// A wrong value only loses its own colour.
    fn parse(text: &str) -> (Self, Vec<String>) {
        let mut theme = Self::default();
        let mut problems = Vec::new();
        let file: serde_json::Value = match serde_json::from_str(text) {
            Ok(file) => file,
            Err(e) => return (theme, vec![e.to_string()]),
        };
        for (key, slot) in [
            ("background", &mut theme.background),
            ("surface", &mut theme.surface),
            ("elevated", &mut theme.elevated),
            ("border", &mut theme.border),
            ("text", &mut theme.text),
            ("muted", &mut theme.muted),
            ("accent", &mut theme.accent),
        ] {
            let Some(value) = file["colors"].get(key) else {
                continue;
            };
            match value.as_str().and_then(|hex| Color32::from_hex(hex).ok()) {
                Some(color) => *slot = color,
                None => problems.push(format!("colore non valido per {key}: {value}")),
            }
        }
        (theme, problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_colours_and_keeps_defaults_for_the_rest() {
        let (theme, problems) =
            Theme::parse(r##"{"colors":{"accent":"#d8d8de","warning":"#e6b996"}}"##);
        assert!(problems.is_empty());
        assert_eq!(theme.accent, Color32::from_rgb(0xd8, 0xd8, 0xde));
        assert_eq!(theme.text, Theme::default().text);
    }

    #[test]
    fn a_wrong_value_loses_only_itself() {
        let (theme, problems) =
            Theme::parse(r##"{"colors":{"accent":"blu","surface":3,"text":"#ffffff"}}"##);
        assert_eq!(problems.len(), 2);
        assert_eq!(theme.accent, Theme::default().accent);
        assert_eq!(theme.text, Color32::WHITE);
        let (theme, problems) = Theme::parse("non json");
        assert_eq!((theme, problems.len()), (Theme::default(), 1));
    }
}
