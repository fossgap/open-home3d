use super::*;

pub(super) const TOPICS: &[(&str, &str)] = &[
    (
        "Your first edit",
        "Select a chair in the plan or 3D view. Press an arrow key to move it 10 mm. Ctrl+Z undoes the move. Ctrl+Shift+S saves a separate copy.",
    ),
    (
        "Draw a room",
        "Choose Room and click two opposite corners. To draw connected walls, choose Wall. To close a custom Floor, click the first corner. Choose Door or Window and click a wall to add an opening.",
    ),
    (
        "Furnish a room",
        "Drag furniture from the library into either view. In the plan, drag a side handle to change width or depth, the corner to change both, or the outer circle to rotate. Enter exact sizes in Inspect.",
    ),
    (
        "Navigate",
        "Drag the plan with the middle button or hold Space and drag. Scroll to zoom. Drag in 3D to orbit. In Walk or Follow, move with WASD or the arrow keys and drag to look around.",
    ),
    (
        "Work without a mouse",
        "Use Ctrl+K to insert by measurement. F6 selects the next object. F7 opens Inspect. Use Tab to move between fields and Enter to confirm a value.",
    ),
    (
        "Trace a drawing",
        "Choose Project → Import blueprint. Open an image, SVG or PDF page. Calibrate with two points a known distance apart, then review the walls and openings before applying them.",
    ),
    (
        "Add a storey",
        "Choose Project → Levels → Add. Click the pencil beside a level to set its elevation. Place stairs on the lower floor and choose Fit height to next floor in Inspect. Keep both landings clear.",
    ),
    (
        "Try a layout",
        "Use Ctrl+L for layouts and Ctrl+Shift+L for styles. In Assistant, connect a model and describe a change. Refine the preview in chat, then apply or discard it.",
    ),
    (
        "Search the web",
        "In Assistant, enable Web search to look up public information with a compatible model. Open a numbered source to check the details before applying changes.",
    ),
    (
        "Model a piece from photos",
        "Choose File → Furniture from photo. Mark the front outline and set the real width. Add a side view or a depth map to shape recesses.",
    ),
    (
        "Estimate costs",
        "Open Project → Costs & shopping list to set a target and currency. Check quantities and rates, record purchases, add expenses and compare scenarios. Apply changes before saving the home.",
    ),
    (
        "Print and share",
        "Press Ctrl+P to check the paper size, scale and PDF sheets. For a tour, choose Export → Walkthrough → Save walkthrough. The HTML file opens offline in a browser.",
    ),
    (
        "Recover a design",
        "Press Ctrl+H to preview earlier edits and saves. Save a copy before restoring a different version.",
    ),
    (
        "Build a plan in chat",
        "Choose a model with image and tool support in Assistant. Attach a PNG, JPEG or WebP with the paperclip. Include a known length. Live shows changes in both views. Stop restores the previous view. Apply keeps the edits.",
    ),
    (
        "Build furniture in chat",
        "Describe a piece or attach a photo in Assistant. Include dimensions you know. Drag the preview to rotate it. Check parts and photo samples in Details. Ask for changes before applying. Select the piece to refine it later.",
    ),
    (
        "Templates and recent projects",
        "Choose File → Open templates for four editable examples. Open recent lists the last ten projects. Clearing the list keeps your files.",
    ),
    (
        "Floor plan picture",
        "Choose File → Floor plan picture to save the visible plan as a PNG. It keeps the current zoom, grid, labels and selection. Press Esc first for a picture without selection handles.",
    ),
    (
        "Hide and restore objects",
        "Select objects and press H to hide them. Use Edit → Show hidden to restore one, or Shift+H for the whole floor. Ctrl+F finds hidden objects too.",
    ),
    (
        "Move the visitor",
        "Choose Walk or Follow. Drag the blue dot on the plan to move and the ring to turn. Hold Shift to turn in 45° steps. Set visitor height in the 3D toolbar or Edit → Preferences.",
    ),
    (
        "Format plan text",
        "Press T, enter a label and choose the font, size and colour in Inspect. Click to place it. Double-click to edit. For exact coordinates, use Ctrl+K then Alt+6.",
    ),
    (
        "Read the rulers",
        "Turn on Rulers beside Grid. The blue marks show the pointer’s position along the top and left edges of the plan. Change units in the status bar.",
    ),
    (
        "Choose a GPU",
        "Click the graphics indicator in the lower right. Choose a Vulkan device or Automatic. Apply uses it for new renders. Save your work before restarting to switch the 3D view.",
    ),
    (
        "Reopen chats and images",
        "Open Chats in Assistant to find locally saved conversations. Click an attachment to preview it, scroll to zoom and drag to pan. Esc closes the image. Delete chat removes the local messages and images.",
    ),
    (
        "Insert several pieces",
        "In Library, Ctrl-click pieces or Shift-click a range. Drag a selected tile into either view, or click the plan to place the set. Enter inserts at the centre. Ctrl+Z undoes the entire insertion.",
    ),
    (
        "Edit multiple objects",
        "Shift-click objects to adjust the selection. Mixed fields show where values differ. Colour preserves each material. Centre X and Centre Y move furniture together. Unlock all before editing a partly locked selection.",
    ),
    (
        "Select inside a rectangle",
        "With Select active, hold Ctrl and drag anywhere in the plan. Drag right to enclose objects or left to include anything you cross. Esc cancels. Change Ctrl to Shift or Alt in Edit → Preferences, or use the Rectangle selection button.",
    ),
    (
        "Find and change fonts",
        "In Inspect, open Font and type part of a family name. Press Enter to use a match. Select several labels to format them together. If a family is missing, Lato is used until the original is available again.",
    ),
    (
        "Edit a selection",
        "In Inspect, use the eye to hide the selection or open Actions to copy or duplicate it. For a wall, pick a side or room under Wall finish. For a room, choose Floor or Ceiling before applying a finish or texture.",
    ),
    (
        "Choose an export format",
        "In Export, use Images and video for a render, Drawings for scaled sheets or a plan picture, 3D model for file exchange and Project details for CSV or JSON. Cancel the file chooser to return to the settings.",
    ),
];

pub(super) const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+K", "Insert by measurement"),
    ("Ctrl+L", "Room layouts"),
    ("Ctrl+Shift+L", "Style room"),
    ("Ctrl+H", "Design history"),
    ("Ctrl+F", "Find by name, type or #ID"),
    ("F6 / Shift+F6", "Next / previous object"),
    ("F7", "Edit selected object"),
    ("V   W   M   T", "Select, wall, measure, label"),
    (
        "Shift / Alt",
        "Lock angles or extend selection / bypass snap",
    ),
    ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
    ("Ctrl+N", "New blank home"),
    ("Ctrl+S", "Save"),
    ("Ctrl+Shift+S", "Save as…"),
    ("Ctrl+O", "Open…"),
    ("Ctrl+P", "Print preview"),
    ("Ctrl+A", "Select all visible objects on this floor"),
    ("H / Shift+H", "Hide selection / show all on this floor"),
    ("Ctrl+X / Ctrl+C", "Cut / copy"),
    ("Ctrl+V / Ctrl+D", "Paste / duplicate"),
    ("Ctrl+G / Ctrl+Shift+G", "Group / ungroup furniture"),
    ("Arrows / Shift", "Nudge by 10 mm / 100 mm"),
    ("R / Shift+R", "Rotate 15° clockwise / counterclockwise"),
    ("Esc / F", "Cancel tool / fit both views"),
    ("F1", "Using Open Home 3D"),
];

// Index the same labels the person sees, plus their English equivalents so a
// term from the printed manual also works on a translated desktop.
fn fold(s: &str) -> String {
    locale::search(s).replace(" + ", "+")
}

fn matches(query: &str, title: &str, description: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let text = fold(&format!(
        "{title} {description} {} {}",
        tr(title),
        tr(description)
    ));
    query.split_whitespace().all(|word| text.contains(word))
}

pub(super) struct Help {
    opening: bool,
    query: String,
    shortcuts: bool,
    offset: f32,
}

impl Help {
    pub fn new() -> Self {
        Self {
            opening: true,
            query: String::new(),
            shortcuts: false,
            offset: 0.,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, rectangle_shortcut: &str) -> bool {
        let mut open = true;
        let mut close =
            ctx.input(|i| i.key_pressed(Key::Escape) || !self.opening && i.key_pressed(Key::F1));
        egui::Window::new(tr("Using Open Home 3D"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 60.).clamp(340., 568.));
                let height = (ctx.content_rect().height() - 224.).clamp(120., 395.);
                let mut reset = self.opening;
                ui.horizontal(|ui| {
                    let label = ui.label(tr("Search help"));
                    let field = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.query)
                                .desired_width((ui.available_width() - 100.).max(90.))
                                .hint_text(tr("Try door, PDF or Ctrl+K"))
                                .char_limit(100),
                        )
                        .labelled_by(label.id);
                    if self.opening
                        || ctx.input(|i| {
                            pressed_modifiers(i, Key::F).is_some_and(|mods| mods.command)
                        })
                    {
                        field.request_focus();
                    }
                    reset |= field.changed();
                    let clear =
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_enabled(!self.query.is_empty(), egui::Button::new(tr("Clear")))
                                .clicked()
                        });
                    if clear.inner {
                        self.query.clear();
                        field.request_focus();
                        reset = true;
                    }
                });
                let query = fold(self.query.trim());
                let search = !query.is_empty();
                ui.horizontal(|ui| {
                    ui.set_min_height(30.);
                    if search {
                        ui.label(title("Search results"));
                    } else {
                        reset |= ui
                            .selectable_value(&mut self.shortcuts, false, tr("Guide"))
                            .changed();
                        reset |= ui
                            .selectable_value(&mut self.shortcuts, true, tr("Keyboard shortcuts"))
                            .changed();
                    }
                });
                ui.separator();
                let step = ctx.input(|i| {
                    i.key_pressed(Key::PageDown) as i32 - i.key_pressed(Key::PageUp) as i32
                });
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("help_text")
                    .max_height(height)
                    .auto_shrink([false, false]);
                if reset || step != 0 {
                    scroll = scroll.vertical_scroll_offset(if reset {
                        0.
                    } else {
                        (self.offset + step as f32 * (height - 32.)).max(0.)
                    });
                }
                let body = scroll.show(ui, |ui| {
                    let mut found = false;
                    if search || !self.shortcuts {
                        for &(name, detail) in TOPICS {
                            if !matches(&query, name, detail) {
                                continue;
                            }
                            if found {
                                ui.add_space(9.)
                            }
                            ui.label(title(name));
                            ui.label(tr(detail));
                            found = true;
                        }
                    }
                    if search || self.shortcuts {
                        let mut first = true;
                        for (keys, action) in SHORTCUTS
                            .iter()
                            .copied()
                            .chain([(rectangle_shortcut, "Rectangle selection")])
                        {
                            if !matches(&query, keys, action) {
                                continue;
                            }
                            if first && search {
                                if found {
                                    ui.add_space(10.)
                                }
                                ui.label(title("Keyboard shortcuts"));
                            }
                            first = false;
                            ui.horizontal_top(|ui| {
                                ui.set_min_height(22.);
                                ui.allocate_ui(vec2(182., 20.), |ui| {
                                    ui.set_width(182.);
                                    ui.label(RichText::new(tr(keys)).font(bold(14.)).color(INK));
                                });
                                ui.add(egui::Label::new(tr(action)).wrap());
                            });
                            found = true;
                        }
                    }
                    if !found {
                        ui.label(tr("No matches. Try a shorter word or clear the search."));
                    }
                });
                self.offset = body.state.offset.y;
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(sub("Page Up / Page Down to scroll"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close |= ui.button(tr("Close")).clicked();
                        ui.label(sub("Esc"));
                    });
                });
            });
        self.opening = false;
        open && !close
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_accepts_words_in_any_order_and_key_chords() {
        assert!(matches(&fold("PDF page"), TOPICS[5].0, TOPICS[5].1));
        assert!(matches(
            &fold("Ctrl + Shift + L"),
            "Ctrl+Shift+L",
            "Style room"
        ));
        assert!(!matches(&fold("Ctrl+L"), "Ctrl+Shift+L", "Style room"));
        assert_eq!(fold("Étage Möbel Edicio\u{301}n"), "etage mobel edicion");
    }
}
