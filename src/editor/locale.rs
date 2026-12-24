//! Interface language is an application preference. Names, file formats,
//! dimensions, keyboard shortcuts and automation commands stay portable.
use super::*;
mod rectangle;
pub(super) use rectangle::RectangleKey;
use serde::{Deserialize, Serialize};
use std::sync::{
    OnceLock,
    atomic::{AtomicU8, Ordering},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[repr(u8)]
enum Language {
    #[serde(rename = "en")]
    English,
    #[serde(rename = "fr")]
    French,
    #[serde(rename = "de")]
    German,
    #[serde(rename = "es")]
    Spanish,
}
type Dictionary = HashMap<&'static str, &'static str>;
static LANGUAGE: AtomicU8 = AtomicU8::new(Language::English as u8);
static ENTRIES: [OnceLock<Dictionary>; 4] = [const { OnceLock::new() }; 4];
impl Language {
    const CHOICES: [(Self, &'static str); 4] = [
        (Self::English, "English"),
        (Self::French, "Français"),
        (Self::German, "Deutsch"),
        (Self::Spanish, "Español"),
    ];
    fn parse(value: &str) -> Self {
        match value
            .trim()
            .split(['.', '_', '-', ':', '@'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "fr" => Self::French,
            "de" => Self::German,
            "es" => Self::Spanish,
            _ => Self::English,
        }
    }
    fn table(self) -> &'static str {
        match self {
            Self::English => "",
            Self::French => include_str!("../../assets/locales/fr.tsv"),
            Self::German => include_str!("../../assets/locales/de.tsv"),
            Self::Spanish => include_str!("../../assets/locales/es.tsv"),
        }
    }
    fn translate(self, s: &str) -> &str {
        if self == Self::English {
            return s;
        }
        ENTRIES[self as usize]
            .get_or_init(|| {
                self.table()
                    .lines()
                    .filter_map(|s| s.split_once('\t'))
                    .collect()
            })
            .get(s)
            .copied()
            .unwrap_or(s)
    }
    fn activate(self) {
        LANGUAGE.store(self as u8, Ordering::Relaxed)
    }
    fn money(self, value: f64) -> String {
        let digits = format!("{:.2}", value.abs());
        let Some((whole, fraction)) = digits.split_once('.') else {
            return digits;
        };
        let (group, decimal) = match self {
            Self::English => (',', '.'),
            Self::French => (' ', ','),
            Self::German | Self::Spanish => ('.', ','),
        };
        let mut result = String::new();
        if value < 0. && digits != "0.00" {
            result.push('-');
        }
        for (i, c) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i).is_multiple_of(3) {
                result.push(group);
            }
            result.push(c);
        }
        format!("{result}{decimal}{fraction}")
    }
}
pub(super) fn country_names() -> impl Iterator<Item = (&'static str, &'static str)> {
    let column = LANGUAGE.load(Ordering::Relaxed) as usize;
    crate::chat::shopping::COUNTRIES
        .lines()
        .filter_map(move |row| {
            let mut fields = row.split('\t');
            Some((fields.next()?, fields.nth(column)?))
        })
}

pub(super) fn language_name() -> &'static str {
    Language::CHOICES[LANGUAGE.load(Ordering::Relaxed) as usize].1
}

pub(super) fn tr(s: &str) -> &str {
    Language::CHOICES[LANGUAGE.load(Ordering::Relaxed) as usize]
        .0
        .translate(s)
}

/// Format the numeric part of a price consistently in labels and inputs.
/// The project controls the currency, the interface controls the separators.
pub(super) fn money(value: f64) -> String {
    Language::CHOICES[LANGUAGE.load(Ordering::Relaxed) as usize]
        .0
        .money(value)
}

/// Catalogue and layout prices are stored in euros.
pub(super) fn price(currency: &estimate::Exchange, euros: f64) -> String {
    let value = (euros * currency.factor() * 100.).round() / 100.;
    format!("{}{}", money(value), currency.suffix())
}

/// Translate only the initial editor labels. Never rewrite a saved name.
pub(super) fn display_name(name: &str) -> &str {
    match name {
        "Ground floor" | "Untitled home" => tr(name),
        _ => name,
    }
}

/// Translate fixed labels before inserting user names, paths, and numbers.
pub(super) fn with_value(template: &str, value: impl std::fmt::Display) -> String {
    tr(template).replace("{value}", &value.to_string())
}

fn config() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|dir| dir.join("open-home3d/settings.json"))
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Settings {
    language: Language,
    contrast: bool,
    #[serde(default)]
    pub(super) rulers: bool,
    #[serde(default)]
    pub(super) rectangle_key: RectangleKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) adapter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) shopping_market: Option<crate::chat::shopping::Market>,
    #[serde(default)]
    pub(super) shopping_range: crate::chat::shopping::PriceRange,
    zoom: f32,
    #[serde(default = "standing_height")]
    pub(super) visitor_height: f64,
}
fn standing_height() -> f64 {
    scene::VISITOR_HEIGHT
}

fn height_controls(ui: &mut Ui, height: &mut f64, imperial: bool) {
    panels::value(
        ui,
        "Visitor height",
        height,
        scene::MIN_VISITOR_HEIGHT..=scene::MAX_VISITOR_HEIGHT,
        imperial,
    );
    ui.horizontal(|ui| {
        ui.label(sub(format!(
            "{}   {}",
            tr("Eye height"),
            length_text(scene::eye_height(*height), imperial)
        )));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button(tr("Reset")).clicked() {
                *height = standing_height();
            }
        });
    });
}
impl Settings {
    fn decode(data: &[u8]) -> Option<Self> {
        let mut object: serde_json::Value = serde_json::from_slice(data).ok()?;
        // 0.1 used a single flag. Keep the saved size and contrast too.
        if object.get("language").is_none() {
            let french = object.get("french")?.as_bool()?;
            object["language"] = serde_json::json!(if french { "fr" } else { "en" });
        }
        let mut settings: Self = serde_json::from_value(object).ok()?;
        settings.adapter = settings.adapter.filter(|name| graphics::valid_name(name));
        settings.shopping_market = settings.shopping_market.filter(|market| market.valid());
        settings.zoom = settings.zoom.clamp(1., 1.5);
        settings.visitor_height = settings
            .visitor_height
            .clamp(scene::MIN_VISITOR_HEIGHT, scene::MAX_VISITOR_HEIGHT);
        Some(settings)
    }
    pub fn load() -> Self {
        let mut settings = config()
            .and_then(|path| storage::read_bytes(&path, 4096).ok())
            .and_then(|data| Self::decode(&data))
            .unwrap_or_else(|| Self {
                language: ["LC_ALL", "LC_MESSAGES", "LANG"]
                    .into_iter()
                    .filter_map(|key| std::env::var(key).ok())
                    .find(|s| !s.is_empty())
                    .as_deref()
                    .map_or(Language::English, Language::parse),
                contrast: false,
                rulers: false,
                rectangle_key: RectangleKey::default(),
                adapter: None,
                shopping_market: None,
                shopping_range: Default::default(),
                zoom: 1.,
                visitor_height: standing_height(),
            });
        if let Ok(value) = std::env::var("OH3D_LANG") {
            settings.language = Language::parse(&value)
        }
        settings.language.activate();
        settings
    }
    pub fn translated(&self) -> bool {
        self.language != Language::English
    }
    pub(super) fn save(&self) -> Result<()> {
        let path = config().ok_or("Missing configuration folder")?;
        std::fs::create_dir_all(storage::parent(&path)).map_err(storage::err)?;
        storage::atomic_write(
            &path,
            &serde_json::to_vec_pretty(&self).map_err(storage::err)?,
        )
    }
    pub fn apply(&self, ctx: &egui::Context) {
        self.language.activate();
        configure(ctx);
        if self.contrast {
            ctx.style_mut(|s| {
                s.visuals.override_text_color = Some(Color::BLACK);
                let widgets = &mut s.visuals.widgets;
                for look in [
                    &mut widgets.noninteractive,
                    &mut widgets.inactive,
                    &mut widgets.hovered,
                    &mut widgets.active,
                    &mut widgets.open,
                ] {
                    look.fg_stroke = Stroke::new(1.75_f32, Color::BLACK);
                    look.bg_stroke = Stroke::new(1.3_f32, INK)
                }
                widgets.hovered.bg_stroke = Stroke::new(2.4_f32, BLUE);
                widgets.active.bg_stroke = Stroke::new(2.4_f32, BLUE);
            });
        }
    }
}
impl Editor {
    pub(crate) fn visitor_height(&self) -> f64 {
        self.settings.visitor_height
    }

    pub(crate) fn visitor_scale(&self) -> f32 {
        (self.visitor_height() / scene::VISITOR_HEIGHT) as f32
    }

    pub(super) fn visitor_menu(&mut self, ui: &mut Ui) {
        let button = if ui.available_width() > 90. {
            ui.button(tr("Visitor"))
        } else {
            control(ui, "Visitor height", "", false, false)
        }
        .on_hover_text(tr("Visitor height"));
        egui::Popup::from_toggle_button_response(&button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .layout(egui::Layout::top_down(egui::Align::Min))
            .show(|ui| {
                ui.set_width(276.);
                let mut height = self.visitor_height();
                height_controls(ui, &mut height, self.project().imperial);
                if height != self.visitor_height() {
                    self.settings.visitor_height = height;
                    self.framing = None;
                    self.height_changed = true;
                }
                ui.separator();
                ui.label(sub(
                    "Drag the dot on the plan to move. Drag the ring to turn.",
                ));
            });
    }

    pub(super) fn save_visitor_height(&mut self, ctx: &egui::Context) {
        // Update the lens live while dragging, persist the final value once.
        if self.height_changed && !ctx.input(|i| i.pointer.any_down()) {
            self.height_changed = false;
            if let Err(e) = self.settings.save() {
                self.fail(e);
            }
        }
    }

    pub fn scale_for_window(&self, w: f32, h: f32) -> f32 {
        self.settings.zoom.min((w / 860.).min(h / 550.).max(1.))
    }
    pub(super) fn preferences_window(&mut self, ctx: &egui::Context) {
        let Some(mut pending) = self.preferences.take() else {
            return;
        };
        if self.graphics.choosing() {
            self.graphics_window(ctx, pending);
            return;
        }
        let mut cancel = false;
        let mut save = false;
        dialog(ctx, "Preferences", 485.)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(344.);
                ui.label(title("Language"));
                ui.horizontal_wrapped(|ui| {
                    for (language, name) in Language::CHOICES {
                        ui.selectable_value(&mut pending.language, language, name);
                    }
                });
                ui.separator();
                ui.label(title("Accessibility"));
                ui.checkbox(&mut pending.contrast, tr("Stronger contrast"));
                ui.label(tr("Interface size"));
                ui.horizontal(|ui| {
                    for n in [100, 110, 125, 140, 150] {
                        ui.selectable_value(&mut pending.zoom, n as f32 / 100., format!("{n}%"));
                    }
                });
                ui.label(sub(
                    "Scaling is limited by the window size. Use Tab to move between controls and Enter to activate them.",
                ));
                ui.separator();
                pending.rectangle_key.choose(ui);
                ui.separator();
                height_controls(ui, &mut pending.visitor_height, self.project().imperial);
                ui.separator();
                ui.horizontal(|ui| {
                    cancel = ui.button(tr("Cancel")).clicked() || !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(Key::Escape));
                    save = primary(ui, "Apply").clicked();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("Graphics…")).clicked() {
                            self.choose_graphics(true);
                        }
                    });
                });
            });
        if save {
            if let Err(e) = self.apply_preferences(ctx, pending) {
                self.fail(e)
            }
        } else {
            self.preferences = (!cancel).then_some(pending)
        }
    }

    pub(super) fn apply_preferences(
        &mut self,
        ctx: &egui::Context,
        pending: Settings,
    ) -> Result<()> {
        pending.save()?;
        if self.view != View::Orbit && self.visitor_height() != pending.visitor_height {
            self.framing = None;
        }
        self.settings = pending;
        self.settings.apply(ctx);
        ctx.request_repaint();
        Ok(())
    }
}

pub(super) use home_model::search_text as search;

/// Validation is also consumed by CLI and MCP clients. Keep their messages
/// stable and translate the desktop presentation at the UI boundary.
pub(super) fn notice(message: &str) -> String {
    let lang = Language::CHOICES[LANGUAGE.load(Ordering::Relaxed) as usize].0;
    describe(lang, message)
}

fn describe(language: Language, message: &str) -> String {
    let tr = |s: &'static str| language.translate(s);
    if language == Language::English {
        return message.into();
    }
    if let Some(reason) = message.strip_prefix("The proposed edit failed validation. ") {
        return tr("The proposed edit failed validation. {value}")
            .replace("{value}", &describe(language, reason));
    }
    if let Some((number, reason)) = message
        .strip_prefix("Edit ")
        .and_then(|s| s.split_once(" failed. "))
        && number.parse::<usize>().is_ok()
    {
        return tr("Edit {number} failed. {value}")
            .replace("{number}", number)
            .replace("{value}", &describe(language, reason));
    }
    for key in [
        "Select one of the {value} matching furnishings first.",
        "Touches wall {value}",
        "Blocks door {value}",
        "Blocks passage {value}",
        "Blocks a walking route in {value}",
        "Touches window {value}",
        "Two openings overlap on wall {value}",
        "Overlaps {value}",
        "Invalid dimensions or missing asset for {value}",
        "Wall {value} needs a valid length, height and thickness",
    ] {
        let (before, after) = key.split_once("{value}").unwrap();
        if let Some(value) = message
            .strip_prefix(before)
            .and_then(|v| v.strip_suffix(after))
        {
            return tr(key).replace("{value}", language.translate(value));
        }
    }
    if let Some(issue) = message
        .strip_prefix("No clear placement. ")
        .and_then(|s| s.strip_suffix(". Try another location or a smaller piece."))
    {
        let issue = if let Some((item, why)) = issue.split_once(" · ") {
            format!("{} · {}", language.translate(item), describe(language, why))
        } else {
            describe(language, issue)
        };
        return tr("No clear placement. {issue}. Try another location or a smaller piece.")
            .replace("{issue}", &issue);
    }
    if let Some((item, room)) = message
        .strip_prefix("No clear space for ")
        .and_then(|s| s.strip_suffix(". Try a smaller piece or another room."))
        .and_then(|s| s.rsplit_once(" in "))
    {
        return tr("No clear space for {item} in {room}. Try a smaller piece or another room.")
            .replace("{item}", language.translate(item))
            .replace("{room}", language.translate(room));
    }
    if let Some((opening, id)) = message.split_once(" would no longer fit wall ")
        && let Some((kind, number)) = opening.split_once(' ')
        && matches!(kind, "Window" | "Door" | "Passage")
    {
        return tr("{kind} {number} does not fit on wall {wall}.")
            .replace("{kind}", language.translate(kind))
            .replace("{number}", number)
            .replace("{wall}", id);
    }
    if let Some((item, issue)) = message.rsplit_once(" · ") {
        return format!(
            "{} · {}",
            language.translate(item),
            describe(language, issue)
        );
    }
    language.translate(message).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn displayed_prices_round_trip_through_the_budget_fields() {
        for (language, display) in [
            (Language::English, "1,234,567.80"),
            (Language::French, "1 234 567,80"),
            (Language::German, "1.234.567,80"),
            (Language::Spanish, "1.234.567,80"),
        ] {
            let value = 1_234_567.8;
            assert_eq!(language.money(value), display);
            assert_eq!(measure::amount(display), Some(value));
            assert_eq!(language.money(-value), format!("-{display}"));
            assert_eq!(language.money(-0.003), language.money(0.));
        }
    }
    #[test]
    fn reads_old_settings_and_regional_names() {
        let old = Settings::decode(br#"{"french":true,"contrast":true,"zoom":1.25}"#).unwrap();
        assert_eq!(old.language, Language::French);
        assert!(old.contrast && old.zoom == 1.25);
        assert_eq!(old.visitor_height, scene::VISITOR_HEIGHT);
        assert!(old.adapter.is_none());
        assert!(old.shopping_market.is_none());
        use crate::chat::shopping::PriceRange;
        assert_eq!(old.shopping_range, PriceRange::MidRange);
        let mut market = old.clone();
        market.shopping_range = PriceRange::CompareAll;
        market.shopping_market = Some(crate::chat::shopping::Market {
            country: "DE".into(),
            city: "Köln".into(),
        });
        let bytes = serde_json::to_vec(&market).unwrap();
        assert_eq!(
            Settings::decode(&bytes).unwrap().shopping_range,
            PriceRange::CompareAll
        );
        assert_eq!(
            Settings::decode(&bytes).unwrap().shopping_market,
            market.shopping_market
        );
        market.shopping_market.as_mut().unwrap().country = "ZZ".into();
        assert!(
            Settings::decode(&serde_json::to_vec(&market).unwrap())
                .unwrap()
                .shopping_market
                .is_none()
        );
        let mut custom = old.clone();
        custom.visitor_height = 1530.;
        custom.adapter = Some("Integrated GPU (Mesa)".into());
        let bytes = serde_json::to_vec(&custom).unwrap();
        assert_eq!(Settings::decode(&bytes).unwrap().visitor_height, 1530.);
        assert_eq!(Settings::decode(&bytes).unwrap().adapter, custom.adapter);
        custom.adapter = Some("Invalid\ncard".into());
        assert!(
            Settings::decode(&serde_json::to_vec(&custom).unwrap())
                .unwrap()
                .adapter
                .is_none()
        );
        let back = Settings::decode(&serde_json::to_vec(&old).unwrap()).unwrap();
        assert_eq!(back.language, old.language);
        assert_eq!(Language::parse("de_CH.UTF-8"), Language::German);
        assert_eq!(Language::parse("ES-mx"), Language::Spanish);
        assert_eq!(Language::parse("fr_BE@euro"), Language::French);
        assert_eq!(Language::parse("C"), Language::English);
        assert_eq!(search("SOFÁ DE SALÓN"), "sofa de salon");
        assert_eq!(search("Große Möbel"), "grosse mobel");
        assert_eq!(search("Étagère"), search("E\u{301}tage\u{300}re"));
    }
    #[test]
    fn every_translation_has_the_same_fields_and_all_products() {
        use std::collections::BTreeSet;
        let reference = Language::French
            .table()
            .lines()
            .map(|line| line.split_once('\t').unwrap().0)
            .collect::<BTreeSet<_>>();
        let names = |s: &str| {
            s.split('{')
                .skip(1)
                .map(|p| p.split_once('}').unwrap().0.to_string())
                .collect::<BTreeSet<_>>()
        };
        for (locale, _) in Language::CHOICES.iter().skip(1) {
            let mut keys = BTreeSet::new();
            for line in locale.table().lines() {
                let (key, translation) = line.split_once('\t').unwrap();
                assert!(
                    !translation.trim().is_empty() && !translation.contains('\t'),
                    "{locale:?} {key}"
                );
                assert!(keys.insert(key), "duplicate key {key}");
                assert_eq!(names(key), names(translation), "{locale:?} {key}");
            }
            assert_eq!(keys, reference, "{locale:?}");
            for &(heading, detail) in super::super::help::TOPICS {
                assert!(
                    keys.contains(heading) && keys.contains(detail),
                    "{locale:?}: {heading}"
                );
            }
            for &(chord, action) in super::super::help::SHORTCUTS {
                assert!(keys.contains(action), "{locale:?}: {action}");
                if chord.contains('+') || chord.contains('/') {
                    assert!(keys.contains(chord), "{locale:?}: {chord}");
                }
            }
            for p in CATALOG {
                assert!(keys.contains(p.name) && keys.contains(p.category), "{p:?}");
            }
            for f in Finish::ALL {
                assert!(keys.contains(f.label()), "{f:?}");
            }
        }
        assert!(
            describe(
                Language::French,
                "No clear space for Wardrobe in Bedroom. Try a smaller piece or another room."
            )
            .contains("« Armoire » dans « Chambre »")
        );
        assert!(describe(Language::French,"No clear placement. Lounge sofa · Overlaps Armchair. Try another location or a smaller piece.").contains("Canapé · Chevauche Fauteuil."));
        assert_eq!(
            describe(Language::German, "Touches wall 12"),
            "Berührt Wand 12"
        );
        assert_eq!(
            describe(Language::Spanish, "Door 8 would no longer fit wall 3"),
            "Puerta 8 no cabe en la pared 3."
        );
        assert_eq!(
            describe(Language::French, "Overlaps Lounge sofa"),
            "Chevauche Canapé"
        );
    }
}
