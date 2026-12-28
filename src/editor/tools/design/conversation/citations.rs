//! The model can refer to provider citations by number. Its own Markdown
//! URLs, HTML and images remain plain text, including during streaming.
use super::*;
use chat::search::Source;
use egui::text::{LayoutJob, TextFormat};

fn marker(text: &str, count: usize) -> Option<(usize, usize)> {
    let rest = text.strip_prefix('[')?;
    let end = rest.as_bytes().iter().take(3).position(|&b| b == b']')?;
    let digits = &rest[..end];
    if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let index = digits.parse::<usize>().ok()?.checked_sub(1)?;
    // Keep trailing punctuation with its citation at the edge of a line.
    let len = end + 2;
    let suffix = text[len..]
        .chars()
        .next()
        .filter(|c| ".,;:!?…)。！？、，".contains(*c))
        .map_or(0, char::len_utf8);
    (index < count).then_some((index, len + suffix))
}

fn link(ui: &mut Ui, label: RichText, source: &Source, browser: &mut Browser) {
    let hover = format!("{}\n{}", source.title, source.url);
    if ui.link(label).on_hover_text(hover).clicked() {
        browser.open(&source.url);
    }
}

pub(super) fn message(ui: &mut Ui, text: &str, sources: &[Source], browser: &mut Browser) {
    if sources.is_empty() {
        prose(ui, text, sources, browser);
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.spacing_mut().interact_size.y = 17.;
        // Prose labels explicitly wrap. Each short link moves as a unit.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        prose(ui, text, sources, browser);
    });
    ui.label(RichText::new(tr("Sources")).font(bold(13.)).color(INK));
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 3.;
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        for (i, source) in sources.iter().enumerate() {
            let Ok(url) = reqwest::Url::parse(&source.url) else {
                continue;
            };
            let host = url.host_str().unwrap_or_default();
            let label = if source.title.is_empty() || source.title == host {
                format!("[{}] {host}", i + 1)
            } else {
                format!("[{}] {host}  ·  {}", i + 1, source.title)
            };
            link(ui, RichText::new(label).size(13.5), source, browser);
            if browser.error.as_ref() == Some(&source.url) {
                ui.add(
                    egui::Label::new(sub("Could not open the browser. Copy the link instead."))
                        .wrap(),
                );
                if ui.small_button(tr("Copy link")).clicked() {
                    ui.ctx().copy_text(source.url.clone());
                }
            }
        }
    });
}

fn prose(ui: &mut Ui, text: &str, sources: &[Source], browser: &mut Browser) {
    let mut job = LayoutJob::default();
    // A reply can be 64 KiB of repeated markers. Bound interactive widgets
    // per answer. Further markers stay readable and the source list works.
    let mut links_left = if sources.is_empty() { 0 } else { 128 };
    let mut code = false;
    for (n, line) in text.lines().enumerate() {
        if line.starts_with("```") {
            code = !code;
            continue;
        }
        if n > 0 && (!job.text.is_empty() || !sources.is_empty()) {
            job.append("\n", 0., TextFormat::default());
        }
        let mut line = line;
        let heading = line.starts_with('#') && line.trim_start_matches('#').starts_with(' ');
        if heading {
            line = line.trim_start_matches('#').trim_start();
        }
        let mut strong = false;
        let mut inline = false;
        while !line.is_empty() {
            if !code && line.starts_with("**") {
                strong = !strong;
                line = &line[2..];
                continue;
            }
            if !code && line.starts_with('`') {
                inline = !inline;
                line = &line[1..];
                continue;
            }
            if links_left > 0
                && !code
                && !inline
                && let Some((index, len)) = marker(line, sources.len())
            {
                links_left -= 1;
                if !job.text.is_empty() {
                    ui.add(
                        egui::Label::new(std::mem::take(&mut job))
                            .wrap()
                            .selectable(true),
                    );
                }
                link(
                    ui,
                    RichText::new(&line[..len]).font(bold(14.)),
                    &sources[index],
                    browser,
                );
                line = &line[len..];
                continue;
            }
            let end = if code {
                line.len()
            } else if links_left == 0 || inline {
                line.find(['*', '`']).unwrap_or(line.len()).max(1)
            } else {
                line.find(['*', '`', '[']).unwrap_or(line.len()).max(1)
            };
            let format = TextFormat {
                font_id: if code || inline {
                    FontId::monospace(13.)
                } else if heading || strong {
                    bold(15.)
                } else {
                    FontId::proportional(15.)
                },
                color: INK,
                background: if code || inline {
                    PAPER
                } else {
                    Color::TRANSPARENT
                },
                ..Default::default()
            };
            job.append(&line[..end], 0., format);
            line = &line[end..];
        }
    }
    if !job.text.is_empty() {
        ui.add(egui::Label::new(job).wrap().selectable(true));
    }
}

#[test]
fn markers_only_reference_known_sources() {
    assert_eq!(marker("[1]. Next", 1), Some((0, 4)));
    assert_eq!(marker("[1]。", 1), Some((0, 6)));
    assert_eq!(marker("[1] again", 1), Some((0, 3)));
    assert_eq!(marker("[12][3]", 12), Some((11, 4)));
    for text in [
        "[",
        "[]",
        "[0]",
        "[01]",
        "[+1]",
        "[9999]",
        "[13]",
        "[É]",
        "[🛋]",
        "[text](file:///a)",
    ] {
        assert_eq!(marker(text, 12), None);
    }
}
