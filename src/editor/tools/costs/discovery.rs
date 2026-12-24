//! Opt-in web discovery lives only for the lifetime of the budget dialog.
//! The search, its cache and approvals are never loaded from a home.
use super::*;
use crate::chat::{
    self,
    config::Profile,
    shopping::{self, Market, Product},
};
mod market;
mod products;
pub(super) use market::suggested;
mod view;

const LIMIT: usize = 24;
const CHANGED: &str = "The provider changed. Choose New search to use the current provider.";

#[derive(Clone, Debug)]
struct Found {
    position: usize,
    title: String,
    source: Source,
    quote: prices::Quote,
}

struct Batch {
    products: Vec<Product>,
    task: design::Task<BTreeMap<usize, Found>>,
}

impl Batch {
    fn start(
        panel: &mut design::Panel,
        profile: &Profile,
        market: Market,
        products: Vec<Product>,
        offset: usize,
    ) -> Result<Self> {
        if panel.price_profile()? != profile {
            return Err(CHANGED.into());
        }
        let key = panel.price_key();
        let profile = profile.clone();
        let queries = products.clone();
        let task = design::Task::spawn(move |stop| {
            chat::run(stop, async {
                let local = prices::local_port();
                let listings = shopping::search(&profile, key, &market, &queries, local).await?;
                // At most BATCH links. Each uses the direct supplier checks'
                // network restrictions and receives no provider credentials.
                let mut checks = tokio::task::JoinSet::new();
                for (id, listing) in listings {
                    checks.spawn(async move {
                        let cited = offer::Offer {
                            price: listing.price,
                            currency: listing.currency,
                        };
                        let quote = prices::corroborate(&listing.url, cited, local).await?;
                        let source = Source {
                            supplier: listing.supplier,
                            url: listing.url,
                            feed: String::new(),
                            checked: quote.checked.clone(),
                        };
                        source.validate().ok()?;
                        Some((
                            id,
                            Found {
                                position: offset + id,
                                title: listing.title,
                                source,
                                quote,
                            },
                        ))
                    });
                }
                let mut found = BTreeMap::new();
                while let Some(result) = checks.join_next().await {
                    if let Ok(Some((id, product))) = result {
                        found.insert(id, product);
                    }
                }
                Ok(found)
            })
        })?;
        Ok(Self { products, task })
    }
}

#[derive(Default)]
pub(super) struct Discovery {
    pub market: Market,
    pub provider_form: bool,
    only_missing: bool,
    prepared: bool,
    targets: BTreeMap<LineId, products::Target>,
    unique: Vec<Product>,
    selected: BTreeSet<LineId>,
    provider: Option<Profile>,
    cache: BTreeMap<Product, Option<Found>>,
    current: Option<Batch>,
    // A click authorizes this specific list, including any batch in flight.
    // Recalculating the budget can remove items, never silently add new ones.
    queued: Vec<Product>,
    paused: bool,
    focus_stop: bool,
    error: String,
    applied: usize,
}

impl Discovery {
    pub fn has_search(&self) -> bool {
        self.provider.is_some()
    }

    fn running(&self) -> bool {
        !self.paused && !self.queued.is_empty()
    }

    fn start(&mut self, provider: &Profile) {
        self.market.city = self.market.city.trim().to_owned();
        self.provider = Some(provider.clone());
        self.queue_next();
    }

    fn new_search(&mut self) {
        self.current = None; // Drops the cancellation token owned by Task.
        self.provider = None;
        self.queued.clear();
        self.cache.clear();
        self.selected.clear();
        self.error.clear();
        self.paused = false;
        self.applied = 0;
    }

    fn queue_next(&mut self) {
        self.queued = self.unchecked().take(LIMIT).cloned().collect();
        self.resume();
    }

    fn resume(&mut self) {
        self.error.clear();
        self.paused = false;
    }

    fn restart(&mut self) {
        self.cache.clear();
        self.selected.clear();
        self.queue_next();
    }

    fn stop(&mut self) {
        self.paused = true;
        self.current = None;
    }

    fn rebuild(&mut self, home: &Project, summary: &Estimate) {
        self.prepared = true;
        let next = products::targets(home, summary, self.only_missing);
        if self.targets == next {
            return;
        }
        self.selected
            .retain(|id| next.contains_key(id) && next.get(id) == self.targets.get(id));
        self.targets = next;
        let mut distinct = BTreeSet::new();
        // Cover gaps before comparing existing prices. Keep shopping-list
        // order within each group even for imported IDs.
        let products = summary
            .lines
            .iter()
            .filter_map(|line| self.targets.get(&line.id));
        self.unique = products
            .clone()
            .filter(|t| t.price == 0.)
            .chain(products.filter(|t| t.price != 0.))
            .map(|t| &t.product)
            .filter(|product| distinct.insert(*product))
            .cloned()
            .collect();
        self.queued.retain(|p| distinct.contains(p));
        if self
            .current
            .as_ref()
            .is_some_and(|job| job.products.iter().all(|p| !distinct.contains(p)))
        {
            self.current = None;
        }
        if self.queued.is_empty() {
            self.error.clear();
            self.paused = false;
        }
    }

    pub fn update(&mut self, home: &Project, summary: &Estimate) {
        if self.prepared {
            self.rebuild(home, summary);
        }
    }

    fn unchecked(&self) -> impl Iterator<Item = &Product> {
        self.unique.iter().filter(|p| !self.cache.contains_key(*p))
    }

    fn poll(&mut self, panel: &mut design::Panel, ctx: &egui::Context) {
        let Some(profile) = &self.provider else {
            return;
        };
        if !self.running() {
            return;
        }
        if let Some(job) = &mut self.current {
            let Some(answer) = job.task.poll(ctx) else {
                return;
            };
            let completed = self.current.take().unwrap();
            ctx.request_repaint();
            match answer {
                Ok(mut found) => {
                    for (id, product) in completed.products.into_iter().enumerate() {
                        self.cache.insert(product, found.remove(&id));
                    }
                    self.queued.retain(|p| !self.cache.contains_key(p));
                }
                Err(e) => {
                    self.paused = true;
                    self.error = e;
                    return;
                }
            }
        }
        if self.queued.is_empty() {
            return;
        }
        let batch = self.queued.iter().take(shopping::BATCH).cloned().collect();
        match Batch::start(panel, profile, self.market.clone(), batch, self.cache.len()) {
            Ok(job) => self.current = Some(job),
            Err(e) => {
                self.paused = true;
                self.error = e;
            }
        }
        ctx.request_repaint();
    }

    fn offer(&self, id: &LineId) -> Option<&Found> {
        self.cache.get(&self.targets.get(id)?.product)?.as_ref()
    }
}

impl Draft {
    pub(super) fn poll_discovery(&mut self, panel: &mut design::Panel, ctx: &egui::Context) {
        self.discovery.poll(panel, ctx);
    }

    fn use_selected(&mut self) {
        let selected = std::mem::take(&mut self.discovery.selected);
        for id in selected {
            let Some(&index) = self.indices.get(&id) else {
                continue;
            };
            let line = &self.summary.lines[index];
            if line.status() != Status::Needed || !line.source.endpoint().is_empty() {
                continue;
            }
            let Some(found) = self.discovery.offer(&id) else {
                continue;
            };
            let Ok(value) = found.quote.euros(self.money()) else {
                continue;
            };
            self.set_unit_price(index, value, found.source.clone());
            self.discovery.applied += 1;
        }
    }
}

#[cfg(test)]
mod tests;
