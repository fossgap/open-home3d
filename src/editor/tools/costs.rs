//! A single undoable draft. Measuring, checking supplier prices and
//! comparing alternatives never edit the open home behind the dialog.
use super::*;
use egui::{Align, Layout as Flow};
use home_model::estimate::{
    Estimate, Exchange, Expense, Line, LineId, Material, Order, Rate, Scenario, Source, Status,
    Supply, Unit, Work,
};
use std::collections::{BTreeMap, BTreeSet};

mod widgets;
use widgets::*;
mod discovery;
mod offer;
mod overview;
mod prices;
mod rates;
mod scenarios;
mod shop;
mod suppliers;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
enum Page {
    #[default]
    Overview,
    Rates,
    Measurements,
    Shopping,
    Expenses,
    Suppliers,
    Scenarios,
}

impl Page {
    const ALL: [Self; 7] = [
        Self::Overview,
        Self::Rates,
        Self::Measurements,
        Self::Shopping,
        Self::Expenses,
        Self::Suppliers,
        Self::Scenarios,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Rates => "Rates",
            Self::Measurements => "Measurements",
            Self::Shopping => "Shopping list",
            Self::Expenses => "Expenses",
            Self::Suppliers => "Supplier prices",
            Self::Scenarios => "Scenarios",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Self::Overview => "Costs",
            Self::Rates => "Pencil",
            Self::Measurements => "Measure",
            Self::Shopping => "Shopping",
            Self::Expenses => "Files",
            Self::Suppliers => "Supplier",
            Self::Scenarios => "Layers",
        }
    }
}

#[derive(Default, Hash, PartialEq, Eq, Clone)]
enum Detail {
    #[default]
    None,
    Currency,
    Discovery,
    Scenario(usize),
    Order(LineId),
}

pub(super) struct Draft {
    rev: u64,
    home: Project,
    summary: Estimate,
    indices: BTreeMap<LineId, usize>,
    page: Page,
    detail: Detail,
    shop: shop::Filters,
    expanded: BTreeSet<String>,
    comparisons: scenarios::Comparison,
    currency: overview::CurrencyEditor,
    prices: prices::Prices,
    discovery: discovery::Discovery,
    repeat: bool,
    recalc: bool,
    notice: String,
    focus_invalid: bool,
    confirm: bool,
    links: BTreeSet<String>,
}

impl Draft {
    fn new(home: &Project, rev: u64) -> Self {
        let mut d = Self {
            rev,
            home: home.clone(),
            summary: Estimate::default(),
            indices: BTreeMap::new(),
            page: Page::Overview,
            detail: Detail::None,
            shop: Default::default(),
            expanded: BTreeSet::new(),
            comparisons: Default::default(),
            currency: Default::default(),
            prices: Default::default(),
            discovery: Default::default(),
            repeat: false,
            recalc: false,
            notice: String::new(),
            focus_invalid: false,
            confirm: false,
            links: BTreeSet::new(),
        };
        d.update();
        d
    }
    fn money(&self) -> &Exchange {
        &self.home.pricing.budget.exchange
    }

    fn update(&mut self) {
        self.summary.refresh_budget(&self.home);
        self.indices = self
            .summary
            .lines
            .iter()
            .enumerate()
            .map(|(i, l)| (l.id.clone(), i))
            .collect();
        self.links = self
            .summary
            .lines
            .iter()
            .filter(|l| l.status() == Status::Needed)
            .map(|l| l.source.endpoint())
            .filter(|url| !url.is_empty())
            .map(str::to_owned)
            .collect();
        self.discovery.update(&self.home, &self.summary);
        self.recalc = false;
        self.comparisons.invalidate();
        self.shop.invalidate();
        if let Detail::Order(id) = &self.detail
            && !self.indices.contains_key(id)
        {
            self.detail = Detail::None;
        }
    }

    // Take the user back to an invalid row even if it is outside the
    // currently filtered list or the user has switched to another section.
    fn show_problem(&mut self, reason: String) {
        let pending = self.summary.lines.iter().find(|line| {
            line.source.validate().is_err()
                || matches!(line.id,LineId::Expense(_) if line.name.trim().is_empty())
        });
        if let Some(line) = pending {
            let page = match &line.id {
                LineId::Expense(_) => Page::Expenses,
                LineId::Object(_) => Page::Shopping,
                LineId::Material(_) => Page::Rates,
            };
            let needs_name = matches!(line.id, LineId::Expense(_)) && line.name.trim().is_empty();
            self.go(page, Detail::Order(line.id.clone()));
            self.focus_invalid = true;
            if needs_name {
                self.notice = "Enter an expense name.".into();
            }
            // Supplier errors already appear alongside the affected links.
            return;
        }
        self.notice = reason;
    }

    fn go(&mut self, page: Page, detail: Detail) {
        self.page = page;
        self.detail = detail;
        self.confirm = false;
        self.focus_invalid = false;
        self.notice.clear();
        self.comparisons.reset();
    }

    fn choose(&mut self, page: Page) {
        if page == Page::Shopping {
            self.shop = shop::Filters::default();
        }
        self.go(page, Detail::None);
    }

    fn edit(&mut self, id: LineId) {
        self.go(self.page, Detail::Order(id));
    }

    fn footer(&self, ui: &mut Ui, open: &mut bool, apply: &mut bool, export: &mut bool) {
        let small = ui.available_width() < 740.;
        let money = self.money();
        let total = amount(money, self.summary.total());
        let balance = self.summary.balance();
        let details = match balance {
            Some(left) => balance_text(money, left),
            None => locale::with_value(
                "{value} still to pay",
                amount(money, self.summary.outstanding()),
            ),
        };
        let alert = balance.is_some_and(|v| v < 0.);
        let summary = |ui: &mut Ui| {
            let title = format!("{}   {total}", tr("Estimated total"));
            let fg = if alert { RED } else { MUTED };
            if small {
                ui.horizontal(|ui| {
                    clipped(ui, &title, bold(15.), INK);
                    ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                        clipped(ui, &details, FontId::proportional(13.), fg);
                    });
                });
            } else {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    clipped(ui, &title, bold(17.), INK);
                    clipped(ui, &details, FontId::proportional(13.5), fg);
                });
            }
        };
        if small {
            summary(ui);
        }
        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
            *apply = primary(ui, "Apply changes").clicked();
            *export = ui
                .button(tr(if small {
                    "Export CSV"
                } else {
                    "Apply and export CSV"
                }))
                .on_hover_text(tr("Apply and export CSV"))
                .clicked();
            if ui.button(tr("Cancel")).clicked() {
                *open = false;
            }
            if !small {
                ui.with_layout(Flow::left_to_right(Align::Center), summary);
            }
        });
    }

    fn back_to_discovery(&self) -> bool {
        self.page == Page::Suppliers
            && (self.detail == Detail::Currency
                || (self.detail == Detail::Discovery && self.discovery.provider_form))
    }

    fn back(&mut self) {
        if self.back_to_discovery() {
            self.discovery.provider_form = false;
            self.go(self.page, Detail::Discovery);
        } else {
            self.go(self.page, Detail::None);
        }
    }

    fn body(&mut self, ui: &mut Ui, panel: &mut design::Panel) {
        if self.detail != Detail::None {
            let mut back = false;
            ui.horizontal(|ui| {
                let previous = if self.back_to_discovery() {
                    "Find local prices"
                } else {
                    self.page.label()
                };
                let r = control(ui, "Previous", previous, false, false);
                accessibility::choice(&r, "Back", tr(previous));
                if self.detail == Detail::Discovery && self.discovery.inline_title(ui) {
                    ui.label(title("Find local prices"));
                }
                back = r.clicked();
            });
            if back {
                self.back();
                return;
            }
        }
        match self.detail.clone() {
            Detail::Currency => self.currencies(ui),
            Detail::Discovery if self.discovery.provider_form => {
                panel.price_model(ui, &mut self.discovery.provider_form);
            }
            Detail::Discovery => self.discovery_page(ui, panel),
            Detail::Scenario(index) => self.scenario(ui, index),
            Detail::Order(key) => self.order(ui, key),
            Detail::None => match self.page {
                Page::Overview => self.overview(ui),
                Page::Rates => self.rates(ui),
                Page::Measurements => self.measurements(ui),
                Page::Shopping => self.shopping(ui, false),
                Page::Expenses => self.shopping(ui, true),
                Page::Suppliers => self.suppliers(ui),
                Page::Scenarios => self.scenarios(ui),
            },
        }
    }

    fn layout(&mut self, ctx: &egui::Context, panel: &mut design::Panel) -> (bool, bool, bool) {
        let screen = ctx.content_rect().size();
        let width = (screen.x - 52.).clamp(320., 936.);
        let compact = width < 760. || screen.y < 548.;
        let small = width < 760.;
        let footer_height = if small { 69. } else { 51. };
        let height = (screen.y - footer_height - 102.).clamp(130., 516.);
        let mut open = true;
        let mut cancel = false;
        let mut apply = false;
        let mut export = false;
        let escape = !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(Key::Escape));
        egui::Window::new(tr("Costs & shopping list"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(width);
                let (bounds, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                let content = bounds.shrink2(vec2(10., 7.));
                let mut right = content;
                if compact {
                    let mut tabs = area(ui, "budget pages", content);
                    let mut next = self.page;
                    let select = egui::ComboBox::from_id_salt("budget section")
                        .width(tabs.available_width())
                        .selected_text(tr(self.page.label()))
                        .show_ui(&mut tabs, |ui| {
                            for page in Page::ALL {
                                ui.selectable_value(&mut next, page, tr(page.label()));
                            }
                        });
                    accessibility::choice(&select.response, "Section", tr(self.page.label()));
                    if self.page != next {
                        self.choose(next);
                    }
                    right.min.y += 40.;
                } else {
                    let edge = content.left() + 199.;
                    let mut nav = area(
                        ui,
                        "budget navigation",
                        Rect::from_min_max(content.min, pos2(edge - 12., content.bottom())),
                    );
                    nav.spacing_mut().item_spacing.y = 4.;
                    for page in Page::ALL {
                        if nav_button(&mut nav, page, self.page == page) {
                            self.choose(page);
                        }
                    }
                    ui.painter().line_segment(
                        [pos2(edge, content.top()), pos2(edge, content.bottom())],
                        Stroke::new(1.0_f32, DIVIDER),
                    );
                    right.min.x = edge + 20.;
                }
                let key = (
                    self.page,
                    self.detail.clone(),
                    self.discovery.provider_form && self.detail == Detail::Discovery,
                    self.discovery.has_search() && self.detail == Detail::Discovery,
                );
                // Keep the content's automatic widget IDs stable when an
                // error disappears during typing. Otherwise the field loses focus.
                let mut notice = area(ui, "budget notice", right);
                if !self.notice.is_empty() {
                    let msg = notice.colored_label(RED, tr(&self.notice));
                    accessibility::announce(&msg, tr(&self.notice));
                    right.min.y = notice.cursor().min.y.min(right.bottom());
                }
                let mut detail = area(ui, ("budget content", &key), right);
                egui::ScrollArea::vertical()
                    .id_salt(("budget scroll", key))
                    .auto_shrink([false, false])
                    .show(&mut detail, |ui| {
                        ui.set_width((ui.available_width() - 10.).max(1.));
                        self.body(ui, panel);
                        ui.add_space(6.);
                    });
                if self.recalc {
                    self.notice.clear();
                    self.update();
                    ctx.request_repaint();
                }
                ui.separator();
                let (actions, _) =
                    ui.allocate_exact_size(vec2(width, footer_height), Sense::hover());
                let mut keep = true;
                self.footer(
                    &mut area(ui, "budget actions", actions.shrink2(vec2(10., 1.))),
                    &mut keep,
                    &mut apply,
                    &mut export,
                );
                cancel = !keep;
            });
        if escape && self.detail != Detail::None {
            self.back();
        } else if escape {
            cancel = true;
        }
        (open && !cancel, apply, export)
    }
}

impl Editor {
    pub(super) fn costs(&mut self, ctx: &egui::Context) {
        let rev = self.history.revision();
        let mut d = self
            .tools
            .prices
            .take()
            .filter(|d| d.rev == rev)
            .unwrap_or_else(|| {
                let mut draft = Draft::new(self.history.project(), rev);
                draft.discovery.market = self
                    .settings
                    .shopping_market
                    .clone()
                    .unwrap_or_else(discovery::suggested);
                draft.discovery.range = self.settings.shopping_range;
                draft
            });
        d.poll_prices(ctx);
        let had_search = d.discovery.has_search();
        let (open, apply, export) = d.layout(ctx, &mut self.tools.design);
        if d.discovery.has_search()
            && !had_search
            && (self.settings.shopping_market.as_ref() != Some(&d.discovery.market)
                || self.settings.shopping_range != d.discovery.range)
        {
            self.settings.shopping_market = Some(d.discovery.market.clone());
            self.settings.shopping_range = d.discovery.range;
            if self.settings.save().is_err() {
                d.notice = "Could not save your shopping preferences on this device.".into();
            }
        }
        if apply || export {
            if let Err(e) = d
                .home
                .pricing
                .budget
                .validate()
                .and_then(|_| self.history.commit("Set budget", d.home.clone()))
            {
                d.show_problem(e);
                self.tools.prices = Some(d);
                return;
            }
            if self.history.revision() != rev {
                self.edited(Ok(()));
            }
            self.tools.budget = false;
            if export {
                self.file(FileOp::Output(Output::List));
            }
        } else if open {
            d.poll_discovery(&mut self.tools.design, ctx);
            self.tools.prices = Some(d);
        } else {
            self.tools.budget = false;
        }
    }
}
