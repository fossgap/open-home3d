use super::*;

fn discover(p: &Project) -> Draft {
    let mut d = Draft::new(p, 1);
    d.discovery.rebuild(&d.home, &d.summary);
    d
}

fn example_offer(price: f64, currency: &str) -> Found {
    let checked = "2026-03-10T12:00:00Z".to_owned();
    Found {
        position: 0,
        title: "Chair".into(),
        source: Source {
            supplier: "Local Store".into(),
            url: "https://shop.example/fr/one".into(),
            checked: checked.clone(),
            ..Default::default()
        },
        quote: prices::Quote {
            offer: offer::Offer {
                currency: currency.into(),
                price,
            },
            checked,
        },
    }
}

fn choose(d: &mut Draft, id: &LineId, found: Found) {
    let product = d.discovery.targets[id].product.clone();
    d.discovery.cache.insert(product, Some(found));
    d.discovery.selected.insert(id.clone());
}

#[test]
fn discovery_never_includes_private_expenses_links_or_covered_items() {
    let mut p = Project::example();
    p.name = "secret project".into();
    p.levels[0].name = "secret floor".into();
    let mut expense = Expense::new(90002);
    expense.name = "secret contractor".into();
    p.pricing.budget.expenses.push(expense);
    let mut excluded = vec![LineId::Expense(90002)];
    for (i, item) in p.levels[0].items.iter_mut().take(4).enumerate() {
        let mut order = Order::default();
        match i {
            0 => order.status = Status::Owned,
            1 => order.status = Status::Purchased,
            2 => order.source.url = "https://secret.test/product".into(),
            _ => order.source.feed = "https://secret.test/feed".into(),
        }
        item.name = format!("secret furniture {i}");
        p.pricing.budget.items.insert(item.id, order);
        excluded.push(LineId::Object(item.id));
    }
    let m = p.estimate().materials.into_values().next().unwrap();
    p.pricing.budget.supplies.insert(
        m.order_key(),
        Supply {
            owned: m.quantity,
            ..Default::default()
        },
    );
    excluded.push(LineId::Material(m.key()));
    let mut draft = discover(&p);
    for id in &excluded {
        assert!(!draft.discovery.targets.contains_key(id), "{id:?}");
    }
    assert!(!draft.discovery.has_search());
    assert!(draft.discovery.current.is_none());
    let json = serde_json::to_string(&draft.discovery.unique).unwrap();
    assert!(!json.contains("secret"));
    assert!(
        draft
            .discovery
            .unique
            .iter()
            .any(|product| product.kind == "Door")
    );
    assert!(
        draft
            .discovery
            .unique
            .iter()
            .any(|product| product.kind == "Window")
    );
    draft.discovery.only_missing = true;
    draft.update();
    assert!(
        draft
            .discovery
            .targets
            .values()
            .all(|target| target.price == 0.)
    );
    assert_eq!(draft.home, p);
}

#[test]
fn identical_products_share_search_but_have_independent_approvals() {
    let mut p = Project::example();
    let first = &p.levels[0].items[0];
    let one = LineId::Object(first.id);
    let mut other = first.clone();
    other.id = 91574;
    let two = LineId::Object(other.id);
    p.levels[0].items.push(other);
    let mut draft = discover(&p);
    let unique = draft.discovery.unique.len();
    let product = draft.discovery.targets[&one].product.clone();
    assert_eq!(draft.discovery.targets[&two].product, product);
    assert_eq!(
        draft
            .discovery
            .unique
            .iter()
            .filter(|p| **p == product)
            .count(),
        1
    );
    choose(&mut draft, &two, example_offer(8.9, "EUR"));
    assert!(draft.discovery.offer(&one).is_some());
    assert_eq!(draft.discovery.unchecked().count(), unique - 1);
    assert_eq!(draft.home, p);
    draft.use_selected();
    draft.update();
    assert_eq!(draft.home.levels[0].items[0], p.levels[0].items[0]);
    assert_eq!(draft.home.levels[0].item(91574).unwrap().price, 8.9);
    assert!(draft.discovery.offer(&two).is_none());
    assert!(draft.discovery.offer(&one).is_some());
    assert_eq!(draft.discovery.unchecked().count(), unique - 1);
    assert_eq!(draft.links.len(), 1);
    assert!(draft.home.pricing.budget.validate().is_ok());
}

#[test]
fn changing_manual_values_status_or_source_clears_earlier_selections() {
    let p = Project::example();
    let mut d = discover(&p);
    let ids: Vec<_> = p.levels[0].items.iter().take(3).map(|i| i.id).collect();
    for &id in &ids {
        choose(&mut d, &LineId::Object(id), example_offer(31.5, "EUR"));
    }
    d.home.levels[0].items[0].price = 70.;
    d.home
        .pricing
        .budget
        .items
        .entry(ids[1])
        .or_default()
        .status = Status::Purchased;
    d.home
        .pricing
        .budget
        .items
        .entry(ids[2])
        .or_default()
        .source
        .url = "https://retailer.example/own".into();
    d.update();
    assert!(d.discovery.selected.is_empty());
    assert!(d.discovery.offer(&LineId::Object(ids[1])).is_none());
    assert!(d.discovery.offer(&LineId::Object(ids[2])).is_none());
    let snapshot = d.home.clone();
    d.use_selected();
    assert_eq!(d.home, snapshot);
    d.discovery.only_missing = true;
    d.update();
    assert!(d.discovery.offer(&LineId::Object(ids[0])).is_none());
}

#[test]
fn unit_and_pack_changes_invalidate_matches_and_stock_keeps_historical_spending() {
    let mut p = Project::example();
    let m = p
        .estimate()
        .materials
        .into_values()
        .find(|m| m.rate.tile[0] > 0.)
        .unwrap();
    let key = m.key();
    let id = LineId::Material(key.clone());
    p.pricing.budget.supplies.insert(
        m.order_key(),
        Supply {
            bought: 1.,
            paid_price: 43.,
            ..Default::default()
        },
    );
    let mut d = discover(&p);
    choose(&mut d, &id, example_offer(52.5, "USD"));
    let old = d.home.clone();
    d.use_selected();
    assert_eq!(old, d.home, "no implicit exchange rate");
    d.home.pricing.budget.exchange.select("USD", 1.25).unwrap();
    d.update();
    d.discovery.selected.insert(id.clone());
    d.use_selected();
    d.update();
    assert_eq!(d.home.pricing.materials[&key].price, 42.);
    let stock = &d.home.pricing.budget.supplies[&m.order_key()];
    assert_eq!(stock.paid_price, 43.);
    assert_eq!(stock.bought, 1.);
    assert_eq!(stock.source.supplier, "Local Store");
    assert_eq!(d.summary.lines[d.indices[&id]].price, 52.5);

    let mut d = discover(&p);
    let mut rate = m.rate.clone();
    rate.unit = Unit::Pack;
    rate.per_pack = 8;
    d.home.pricing.materials.insert(key.clone(), rate);
    d.update();
    choose(&mut d, &id, example_offer(44., "EUR"));
    let product = &d.discovery.targets[&id].product;
    assert_eq!(product.unit, "pack");
    assert!(product.details.contains("pack of 8"));
    d.home.pricing.materials.get_mut(&key).unwrap().per_pack = 12;
    d.update();
    assert!(d.discovery.offer(&id).is_none());
    assert!(d.discovery.selected.is_empty());
    assert!(
        d.discovery.targets[&id]
            .product
            .details
            .contains("pack of 12")
    );
    d.home.pricing.materials.get_mut(&key).unwrap().unit = Unit::Tile;
    d.update();
    assert_eq!(d.discovery.targets[&id].product.unit, "tile");
}

#[test]
fn each_search_is_limited_to_the_products_requested_at_click_time() {
    let mut d = discover(&Project::example());
    let search = &mut d.discovery;
    assert!(search.unique.len() > LIMIT);
    search.start(&Profile::default());
    let initial = search.queued.clone();
    assert_eq!(initial, search.unique[..LIMIT]);
    let first = &initial[0];
    let removed: Vec<_> = search
        .targets
        .iter()
        .filter(|(_, t)| t.product == *first)
        .map(|(id, _)| id.clone())
        .collect();
    for id in &removed {
        let LineId::Object(id) = id else {
            panic!("Expected an unpriced fitting")
        };
        d.home.pricing.budget.items.entry(*id).or_default().status = Status::Owned;
    }
    d.update();
    assert_eq!(d.discovery.queued, initial[1..]);
    for id in &removed {
        if let LineId::Object(id) = id {
            d.home.pricing.budget.items.remove(id);
        }
    }
    d.update();
    assert!(d.discovery.unchecked().any(|product| product == first));
    assert_eq!(d.discovery.queued, initial[1..]);

    // Finish the requested products, then simulate another budget edit.
    let search = &mut d.discovery;
    for product in search.queued.drain(..) {
        search.cache.insert(product, None);
    }
    let mut panel = design::Panel::default();
    let ctx = egui::Context::default();
    d.home.levels[0].items[0].price = 0.;
    d.update();
    let search = &mut d.discovery;
    search.poll(&mut panel, &ctx);
    assert!(!search.running() && search.current.is_none());
    assert!(search.error.is_empty() && !search.paused);
    search.queue_next();
    assert!(search.running() && search.queued.contains(first));
    assert!(
        search
            .queued
            .iter()
            .all(|product| !search.cache.contains_key(product))
    );
}

#[test]
fn failed_search_waits_for_an_explicit_retry_and_preserves_earlier_results() {
    let p = Project::example();
    let mut d = discover(&p);
    d.discovery.start(&Profile::default());
    let id = LineId::Object(p.levels[0].items[0].id);
    choose(&mut d, &id, example_offer(10., "EUR"));
    let search = &mut d.discovery;
    let pending = search.unchecked().count();
    search.current = Some(Batch {
        products: search.unchecked().take(4).cloned().collect(),
        task: design::Task::spawn(|_| Err("Provider unavailable".into())).unwrap(),
    });
    let mut panel = design::Panel::default();
    let ctx = egui::Context::default();
    for _ in 0..200 {
        search.poll(&mut panel, &ctx);
        if search.paused {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(search.paused);
    // Recalculating the budget or repainting must never resubmit a paid query.
    search.rebuild(&d.home, &d.summary);
    search.poll(&mut panel, &ctx);
    assert!(search.current.is_none());
    assert_eq!(search.error, "Provider unavailable");
    assert_eq!(search.unchecked().count(), pending);
    assert!(search.selected.contains(&id));
    search.resume();
    assert!(!search.paused && search.error.is_empty());
    assert_eq!(search.unchecked().count(), pending);
    assert!(search.offer(&id).is_some());
    assert_eq!(d.home, p);
}

#[test]
fn stop_keeps_offers_and_new_search_clears_them_without_touching_the_home() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let p = Project::example();
    let mut d = discover(&p);
    d.discovery.start(&Profile::default());
    let id = LineId::Object(p.levels[0].items[0].id);
    choose(&mut d, &id, example_offer(10., "EUR"));
    let stopped = Arc::new(AtomicBool::new(false));
    let observed = stopped.clone();
    d.discovery.current = Some(Batch {
        products: d.discovery.unique.iter().take(4).cloned().collect(),
        task: design::Task::spawn(move |stop| {
            let stop_at = Instant::now() + Duration::from_secs(2);
            while Instant::now() < stop_at && !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(5));
            }
            observed.store(stop.load(Ordering::Relaxed), Ordering::Relaxed);
            Ok(BTreeMap::new())
        })
        .unwrap(),
    });
    let pending = d.discovery.queued.clone();
    d.discovery.stop();
    assert!(d.discovery.has_search() && d.discovery.paused);
    assert!(!d.discovery.running() && d.discovery.current.is_none());
    assert!(d.discovery.offer(&id).is_some() && d.discovery.selected.contains(&id));
    for _ in 0..200 {
        if stopped.load(Ordering::Relaxed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(stopped.load(Ordering::Relaxed));
    d.discovery.resume();
    assert!(d.discovery.running());
    assert_eq!(d.discovery.queued, pending);
    d.discovery.stop();
    d.discovery.new_search();
    assert!(!d.discovery.has_search() && !d.discovery.running());
    assert!(d.discovery.cache.is_empty() && d.discovery.selected.is_empty());
    assert!(d.discovery.queued.is_empty() && !d.discovery.paused);
    assert_eq!(d.home, p);
}
