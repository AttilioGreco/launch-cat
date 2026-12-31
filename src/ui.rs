use crate::theme::Theme;
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Key, Layout, RichText, Stroke, Vec2,
};
use std::collections::BTreeSet;

/// Show the application or project picker and return the selected source index.
pub fn choose(projects: bool, items: Vec<crate::Item>) -> Result<Option<usize>, String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let title = if projects {
        "launch-cat · Progetti"
    } else {
        "launch-cat · Applicazioni"
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("launch-cat")
            .with_title(title)
            .with_inner_size([760.0, 520.0])
            .with_min_inner_size([600.0, 400.0])
            .with_transparent(false)
            .with_decorations(false),
        ..Default::default()
    };
    eframe::run_native(
        title,
        options,
        Box::new(move |_cc| Ok(Box::new(Launcher::new(projects, items, sender)))),
    )
    .map_err(|e| format!("could not open launch-cat: {e}"))?;
    Ok(receiver.try_recv().ok().flatten())
}

/// A word that names a language keeps only its projects, and those with that
/// word in the name. Returns the rest of the query, or None to hide the item.
fn without_languages(query: &str, known: &BTreeSet<String>, item: &crate::Item) -> Option<String> {
    let mut rest = Vec::new();
    for word in query.split_whitespace() {
        if !known.contains(word) {
            rest.push(word);
        } else if !item.languages.iter().any(|l| l.to_lowercase() == word)
            && !item.name.to_lowercase().contains(word)
        {
            return None;
        }
    }
    Some(rest.join(" "))
}

struct Launcher {
    projects: bool,
    items: Vec<crate::Item>,
    icons: crate::icons::Icons,
    query: String,
    selected: usize,
    theme: Theme,
    sender: std::sync::mpsc::Sender<Option<usize>>,
    sent: bool,
}

impl Launcher {
    fn new(
        projects: bool,
        items: Vec<crate::Item>,
        sender: std::sync::mpsc::Sender<Option<usize>>,
    ) -> Self {
        Self {
            projects,
            items,
            icons: crate::icons::Icons::default(),
            query: String::new(),
            selected: 0,
            theme: Theme::load(),
            sender,
            sent: false,
        }
    }

    fn matches(&self) -> Vec<(usize, i32)> {
        let query = self.query.trim().to_lowercase();
        let known: BTreeSet<String> = self
            .items
            .iter()
            .flat_map(|item| item.languages.iter().map(|l| l.to_lowercase()))
            .collect();
        let mut rows: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                if !query.is_empty() && item.name.to_lowercase() == query {
                    return Some((i, i32::MAX));
                }
                let query = without_languages(&query, &known, item)?;
                let score = fuzzy_score(&query, &format!("{} {}", item.name, item.detail))?;
                Some((i, score))
            })
            .collect();
        rows.sort_by(|a, b| {
            b.1.cmp(&a.1).then_with(|| {
                self.items[a.0]
                    .name
                    .to_lowercase()
                    .cmp(&self.items[b.0].name.to_lowercase())
            })
        });
        rows
    }

    fn finish(&mut self, value: Option<usize>, ctx: &egui::Context) {
        if !self.sent {
            let _ = self.sender.send(value);
            self.sent = true;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

impl eframe::App for Launcher {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let theme = self.theme;
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.finish(None, &ctx);
            return;
        }
        let visuals = ctx.style_of(egui::Theme::Dark).visuals.clone();
        ctx.set_visuals(egui::Visuals {
            panel_fill: theme.background,
            window_fill: theme.surface,
            override_text_color: Some(theme.text),
            extreme_bg_color: theme.surface,
            selection: egui::style::Selection {
                bg_fill: theme.accent.gamma_multiply(0.35),
                stroke: Stroke::new(1.0, theme.accent),
            },
            ..visuals
        });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme.background).inner_margin(22))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    icon(
                        ui,
                        if self.projects {
                            Icon::Projects
                        } else {
                            Icon::Apps
                        },
                        24.0,
                        theme.accent,
                    );
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(if self.projects {
                                "Progetti"
                            } else {
                                "Applicazioni"
                            })
                            .font(FontId::proportional(20.0))
                            .strong(),
                        );
                        ui.label(RichText::new("launch-cat").size(11.0).color(theme.muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("apri").size(11.0).color(theme.muted));
                        icon(ui, Icon::Enter, 16.0, theme.muted);
                        ui.add_space(5.0);
                        ui.label(RichText::new("seleziona").size(11.0).color(theme.muted));
                        icon(ui, Icon::Down, 16.0, theme.muted);
                        icon(ui, Icon::Up, 16.0, theme.muted);
                        ui.add_space(5.0);
                        ui.label(RichText::new("ESC  chiudi").size(11.0).color(theme.muted));
                    });
                });
                ui.add_space(18.0);
                let response = ui.add_sized(
                    [ui.available_width(), 46.0],
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text(if self.projects {
                            "Cerca un progetto…"
                        } else {
                            "Cerca un'applicazione…"
                        })
                        .font(FontId::proportional(16.0))
                        .align(egui::Align2::LEFT_CENTER)
                        .margin(egui::Margin::symmetric(12, 0)),
                );
                if response.changed() {
                    self.selected = 0;
                }
                let rows = self.matches();
                self.selected = self.selected.min(rows.len().saturating_sub(1));
                let moved_down = ctx.input(|i| i.key_pressed(Key::ArrowDown));
                let moved_up = ctx.input(|i| i.key_pressed(Key::ArrowUp));
                if moved_down && !rows.is_empty() {
                    self.selected = (self.selected + 1).min(rows.len() - 1);
                }
                if moved_up {
                    self.selected = self.selected.saturating_sub(1);
                }
                let scroll_selected = response.changed() || moved_down || moved_up;
                if ctx.input(|i| i.key_pressed(Key::Enter))
                    && let Some((index, _)) = rows.get(self.selected)
                {
                    self.finish(Some(*index), &ctx);
                    return;
                }

                if self.query.is_empty() {
                    response.request_focus();
                }
                ui.add_space(14.0);
                let available = ui.available_height();
                let preview_width = if self.projects { 224.0 } else { 0.0 };
                ui.horizontal_top(|ui| {
                    let list_width = (ui.available_width()
                        - if self.projects {
                            preview_width + 16.0
                        } else {
                            0.0
                        })
                    .max(180.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(list_width, available),
                        Layout::top_down(Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("launcher-results")
                                .show(ui, |ui| {
                                    if rows.is_empty() {
                                        ui.add_space(26.0);
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                RichText::new("Nessun risultato")
                                                    .size(15.0)
                                                    .color(theme.muted),
                                            );
                                        });
                                    }
                                    for (position, (index, _)) in rows.iter().enumerate() {
                                        let item = &self.items[*index];
                                        let active = position == self.selected;
                                        let frame = if active {
                                            egui::Frame::new()
                                                .fill(theme.elevated)
                                                .stroke(Stroke::new(1.0, theme.accent))
                                        } else {
                                            egui::Frame::new()
                                                .fill(theme.surface)
                                                .stroke(Stroke::new(1.0, Color32::TRANSPARENT))
                                        };
                                        let response = frame
                                            .corner_radius(CornerRadius::same(9))
                                            .inner_margin(egui::Margin::symmetric(12, 9))
                                            .show(ui, |ui| {
                                                ui.set_min_width((list_width - 26.0).max(120.0));
                                                ui.horizontal(|ui| {
                                                    let color = if active {
                                                        theme.accent
                                                    } else {
                                                        theme.muted
                                                    };
                                                    if self.projects {
                                                        icon(ui, Icon::ProjectRow, 17.0, color);
                                                    } else {
                                                        app_icon(
                                                            ui,
                                                            &mut self.icons,
                                                            item.icon.as_deref(),
                                                            color,
                                                        );
                                                    }
                                                    ui.vertical(|ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new(&item.name)
                                                                    .strong()
                                                                    .size(14.0),
                                                            );
                                                            for language in &item.languages {
                                                                ui.label(
                                                                    RichText::new(language)
                                                                        .size(10.0)
                                                                        .color(theme.muted)
                                                                        .background_color(
                                                                            theme.border,
                                                                        ),
                                                                );
                                                            }
                                                        });
                                                        if !item.detail.trim().is_empty() {
                                                            ui.label(
                                                                RichText::new(&item.detail)
                                                                    .size(11.0)
                                                                    .color(theme.muted),
                                                            );
                                                        }
                                                    });
                                                });
                                            })
                                            .response
                                            .interact(egui::Sense::click());
                                        if position == self.selected && scroll_selected {
                                            response.scroll_to_me(Some(Align::Center));
                                        }
                                        if response.clicked() {
                                            self.selected = position;
                                        }
                                        if response.double_clicked() {
                                            self.finish(Some(*index), &ctx);
                                        }
                                        ui.add_space(5.0);
                                    }
                                });
                        },
                    );
                    if self.projects {
                        ui.allocate_ui_with_layout(
                            Vec2::new(preview_width, available),
                            Layout::top_down(Align::Min),
                            |ui| {
                                egui::Frame::new()
                                    .fill(theme.surface)
                                    .stroke(Stroke::new(1.0, theme.border))
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(14)
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("ANTEPRIMA LAYOUT")
                                                .size(10.0)
                                                .strong()
                                                .color(theme.muted),
                                        );
                                        ui.add_space(12.0);
                                        let preview = ui
                                            .available_size_before_wrap()
                                            .x
                                            .min(ui.available_size_before_wrap().y - 64.0)
                                            .max(100.0);
                                        let (rect, _) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width(), preview),
                                            egui::Sense::hover(),
                                        );
                                        if let Some((index, _)) = rows.get(self.selected) {
                                            if let Some(layout) = &self.items[*index].layout {
                                                paint_layout(ui, theme, layout, rect, 0);
                                            } else {
                                                placeholder(ui, theme, rect, "Nessun layout");
                                            }
                                        } else {
                                            placeholder(ui, theme, rect, "Seleziona un progetto");
                                        }
                                        ui.add_space(10.0);
                                        if let Some((index, _)) = rows.get(self.selected) {
                                            ui.label(
                                                RichText::new(&self.items[*index].name)
                                                    .strong()
                                                    .size(13.0),
                                            );
                                            ui.label(
                                                RichText::new(&self.items[*index].detail)
                                                    .size(10.0)
                                                    .color(theme.muted),
                                            );
                                        }
                                    });
                            },
                        );
                    }
                });
            });
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Apps,
    Projects,
    AppRow,
    ProjectRow,
    Up,
    Down,
    Enter,
}

/// Paint compact Lucide-like outline icons so the launcher does not depend on
/// platform font coverage for its navigation and item marks.
fn icon(ui: &mut egui::Ui, kind: Icon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint_icon(ui, rect, kind, color);
}

fn app_icon(
    ui: &mut egui::Ui,
    icons: &mut crate::icons::Icons,
    name: Option<&str>,
    color: Color32,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    if let Some(texture) = name.and_then(|name| icons.texture(ui.ctx(), name)) {
        ui.painter().image(
            texture,
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        paint_icon(ui, rect, Icon::AppRow, color);
    }
}

fn paint_icon(ui: &egui::Ui, rect: egui::Rect, kind: Icon, color: Color32) {
    let size = rect.width();
    let p = ui.painter();
    let side = size * 0.72;
    let r = egui::Rect::from_center_size(rect.center(), Vec2::splat(side));
    let stroke = Stroke::new((size / 13.0).clamp(1.15, 1.8), color);
    let line = |a: egui::Pos2, b: egui::Pos2| p.line_segment([a, b], stroke);
    let point = |x: f32, y: f32| egui::pos2(r.left() + side * x, r.top() + side * y);
    match kind {
        Icon::Apps => {
            let gap = side * 0.13;
            let cell = (side - gap) / 2.0;
            for row in 0..2 {
                for col in 0..2 {
                    let min = egui::pos2(
                        r.left() + col as f32 * (cell + gap),
                        r.top() + row as f32 * (cell + gap),
                    );
                    p.rect_stroke(
                        egui::Rect::from_min_size(min, Vec2::splat(cell)),
                        2.0,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        Icon::Projects => {
            let top = point(0.12, 0.28);
            let right = point(0.88, 0.78);
            let folder = egui::Rect::from_min_max(top, right);
            p.rect_stroke(folder, 2.0, stroke, egui::StrokeKind::Inside);
            line(point(0.12, 0.39), point(0.88, 0.39));
            line(point(0.33, 0.28), point(0.42, 0.16));
            line(point(0.42, 0.16), point(0.66, 0.16));
            line(point(0.66, 0.16), point(0.75, 0.28));
        }
        Icon::AppRow => {
            p.rect_stroke(r, 2.5, stroke, egui::StrokeKind::Inside);
            line(point(0.12, 0.32), point(0.88, 0.32));
            for x in [0.23, 0.39, 0.55] {
                p.circle_filled(point(x, 0.21), stroke.width * 0.7, color);
            }
        }
        Icon::ProjectRow => {
            p.rect_stroke(r, 2.0, stroke, egui::StrokeKind::Inside);
            line(point(0.12, 0.35), point(0.88, 0.35));
            line(point(0.24, 0.52), point(0.76, 0.52));
            line(point(0.24, 0.68), point(0.63, 0.68));
        }
        Icon::Up | Icon::Down => {
            let (a, b, c) = if matches!(kind, Icon::Up) {
                (point(0.22, 0.62), point(0.5, 0.34), point(0.78, 0.62))
            } else {
                (point(0.22, 0.38), point(0.5, 0.66), point(0.78, 0.38))
            };
            line(a, b);
            line(b, c);
        }
        Icon::Enter => {
            line(point(0.82, 0.25), point(0.82, 0.72));
            line(point(0.82, 0.72), point(0.22, 0.72));
            line(point(0.42, 0.49), point(0.19, 0.72));
            line(point(0.19, 0.72), point(0.42, 0.94));
        }
    }
}

fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let text = text.to_lowercase();
    let mut score = 0;
    let mut cursor = 0;
    let mut previous = None;
    for wanted in query.chars() {
        let found = text[cursor..]
            .char_indices()
            .find(|(_, ch)| *ch == wanted)?;
        let at = cursor + found.0;
        score += if previous == Some(at) { 12 } else { 2 };
        if at == 0
            || text
                .as_bytes()
                .get(at.wrapping_sub(1))
                .is_some_and(|c| !c.is_ascii_alphanumeric())
        {
            score += 8;
        }
        previous = Some(at + wanted.len_utf8());
        cursor = at + wanted.len_utf8();
    }
    Some(score - text.len().min(i32::MAX as usize) as i32 / 20)
}

fn placeholder(ui: &egui::Ui, theme: Theme, rect: egui::Rect, text: &str) {
    ui.painter().rect_filled(rect, 7.0, theme.background);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::proportional(11.0),
        theme.muted,
    );
}

fn paint_layout(
    ui: &egui::Ui,
    theme: Theme,
    layout: &crate::projects::Layout,
    rect: egui::Rect,
    depth: usize,
) {
    let painter = ui.painter();
    if depth > 12 {
        placeholder(ui, theme, rect, "…");
        return;
    }
    match layout {
        crate::projects::Layout::Leaf(name) => {
            painter.rect_filled(rect, 6.0, theme.elevated);
            painter.rect_stroke(
                rect,
                6.0,
                Stroke::new(1.0, theme.accent.gamma_multiply(0.6)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                name,
                FontId::proportional(11.0),
                theme.text,
            );
        }
        crate::projects::Layout::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            let ratio = ratio.clamp(0.12, 0.88);
            let gap = 5.0;
            let (a, b) = if axis == "x" {
                let cut = rect.left() + (rect.width() - gap) * ratio;
                (
                    egui::Rect::from_min_max(rect.min, egui::pos2(cut, rect.bottom())),
                    egui::Rect::from_min_max(egui::pos2(cut + gap, rect.top()), rect.max),
                )
            } else {
                let cut = rect.top() + (rect.height() - gap) * ratio;
                (
                    egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), cut)),
                    egui::Rect::from_min_max(egui::pos2(rect.left(), cut + gap), rect.max),
                )
            };
            paint_layout(ui, theme, first, a, depth + 1);
            paint_layout(ui, theme, second, b, depth + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fuzzy_score, without_languages};

    #[test]
    fn exact_name_comes_before_language_matches() {
        let item = |name: &str| crate::Item {
            name: name.into(),
            detail: String::new(),
            icon: None,
            layout: None,
            languages: vec!["go".into()],
        };
        let (sender, _receiver) = std::sync::mpsc::channel();
        let mut launcher = super::Launcher::new(true, vec![item("api"), item("go")], sender);
        launcher.query = "go".into();
        assert_eq!(launcher.matches()[0].0, 1);
    }

    #[test]
    fn language_words_filter_projects() {
        let item = |name: &str, languages: &[&str]| crate::Item {
            name: name.into(),
            detail: String::new(),
            icon: None,
            layout: None,
            languages: languages.iter().map(|l| l.to_string()).collect(),
        };
        let known = ["go".to_string(), "rust".to_string()].into();
        let search = |q, i| without_languages(q, &known, &i);
        assert_eq!(
            search("rust ni", item("nido", &["rust"])),
            Some("ni".into())
        );
        assert_eq!(search("go", item("nido", &["rust"])), None);
        assert_eq!(search("go", item("go-tool", &[])), Some("".into()));
        assert_eq!(search("nido", item("nido", &["rust"])), Some("nido".into()));
    }

    #[test]
    fn fuzzy_search_matches_subsequences_and_prefers_adjacent_letters() {
        assert!(fuzzy_score("nix", "nixOS").is_some());
        assert!(fuzzy_score("nxs", "nixOS").is_some());
        assert!(fuzzy_score("xyz", "nixOS").is_none());
        assert!(
            fuzzy_score("nix", "nixOS").unwrap() > fuzzy_score("nix", "network index x").unwrap()
        );
    }

    #[test]
    fn empty_query_matches_everything() {
        assert_eq!(fuzzy_score("", "anything"), Some(0));
    }
}
