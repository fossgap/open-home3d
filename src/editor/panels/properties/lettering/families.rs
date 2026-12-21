//! A searchable family picker shared by placement, measured insertion and
//! the inspector. Only the chosen typeface needs to be loaded into egui.
use super::*;

struct Choice {
    font: LabelFont,
    search: String,
}

fn choices() -> &'static [Choice] {
    use std::sync::OnceLock;
    static FAMILIES: OnceLock<Vec<Choice>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        LabelFont::ALL
            .into_iter()
            .chain(LabelFont::installed().map(|name| LabelFont::System(name.to_owned())))
            .map(|font| Choice {
                search: locale::search(font.name()),
                font,
            })
            .collect()
    })
}

#[derive(Clone, Default)]
struct Search {
    query: String,
    cursor: usize,
    focus_next: bool,
}

impl Search {
    fn list(&self) -> Vec<&'static Choice> {
        let query = locale::search(&self.query);
        choices()
            .iter()
            .filter(|choice| {
                query
                    .split_whitespace()
                    .all(|word| choice.search.contains(word))
            })
            .collect()
    }
}

pub(super) fn choose(ui: &mut Ui, current: Option<&LabelFont>) -> Option<LabelFont> {
    let name = current.map_or_else(|| tr("Mixed"), LabelFont::name);
    let id = ui.make_persistent_id("font-search");
    let mut chosen = None;
    let width = ui.available_width();
    let popup = egui::ComboBox::from_id_salt("label-font")
        .width(width)
        .height(330.)
        .truncate()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .selected_text(name)
        .show_ui(ui, |ui| {
            let previous = ui.data_mut(|d| d.remove_temp::<Search>(id));
            let opening = previous.is_none();
            let mut search = previous.unwrap_or_default();
            let (up, down, enter) = ui.input_mut(|i| {
                let mut key = |k| i.consume_key(egui::Modifiers::NONE, k);
                (
                    key(Key::ArrowUp),
                    key(Key::ArrowDown),
                    !opening && key(Key::Enter),
                )
            });
            let field = ui.add(
                egui::TextEdit::singleline(&mut search.query)
                    .hint_text(tr("Search fonts"))
                    .desired_width((width - 30.).max(60.))
                    .char_limit(256),
            );
            // The first popup pass may only measure it, and clicking the
            // combo transfers focus once that pass finishes.
            accessibility::field(&field, "Search fonts", opening || search.focus_next);
            search.focus_next = opening || !field.enabled();
            if search.focus_next {
                ui.ctx().request_repaint();
            }
            let choices = search.list();
            if opening {
                search.cursor = choices
                    .iter()
                    .position(|c| Some(&c.font) == current)
                    .unwrap_or(0);
            } else if field.changed() {
                search.cursor = 0;
            }
            if up {
                search.cursor = search.cursor.saturating_sub(1);
            }
            if down {
                search.cursor = (search.cursor + 1).min(choices.len().saturating_sub(1));
            }
            if choices.is_empty() {
                ui.label(sub("No matching fonts"));
            }
            let height = (ui.ctx().content_rect().height() * 0.39).clamp(94., 248.);
            let mut installed = None;
            egui::ScrollArea::vertical()
                .id_salt("families")
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (n, choice) in choices.iter().enumerate() {
                        let system = matches!(choice.font, LabelFont::System(_));
                        if installed != Some(system) {
                            ui.label(sub(if system {
                                "System fonts"
                            } else {
                                "Included fonts"
                            }));
                            installed = Some(system);
                        }
                        let active = n == search.cursor;
                        let name = choice.font.name();
                        let mut text = RichText::new(name).size(14.);
                        if !system || Some(&choice.font) == current {
                            let sample = LabelStyle {
                                font: choice.font.clone(),
                                size: 11,
                                bold: false,
                                ..Default::default()
                            };
                            text = text.font(label_font(ui.ctx(), &sample));
                        }
                        let row = ui
                            .add(
                                egui::Button::selectable(active, text)
                                    .min_size(vec2((width - 34.).max(64.), 28.))
                                    .truncate(),
                            )
                            .on_hover_text(name);
                        if active && (opening || field.changed() || up || down) {
                            row.scroll_to_me(None);
                        }
                        if row.clicked() || active && enter {
                            chosen = Some(choice.font.clone());
                            field.surrender_focus();
                            ui.close();
                        }
                    }
                });
            ui.data_mut(|d| d.insert_temp(id, search));
        });
    if popup.inner.is_none() {
        ui.data_mut(|d| d.remove::<Search>(id));
    }
    accessibility::choice(&popup.response, "Font", name);
    popup.response.on_hover_text(name);
    chosen
}
