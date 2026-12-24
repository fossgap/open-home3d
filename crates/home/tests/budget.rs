use home_model::{estimate::*, *};
use std::io::Cursor;

fn room() -> Project {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(4120., 3120.)).unwrap();
    p.floor_cost = 20.;
    p
}

fn item(p: &mut Project, name: &str, price: f64, status: Status) -> Id {
    let id = p.add_item(0, name, pt(1400., 1200.)).unwrap();
    p.levels[0].items.last_mut().unwrap().price = price;
    p.pricing.budget.items.insert(
        id,
        Order {
            status,
            ..Default::default()
        },
    );
    id
}

#[test]
fn old_homes_stay_sparse_and_euro_prices_do_not_drift() {
    let mut p = room();
    let original = serde_json::to_string(&p).unwrap();
    assert!(!original.contains("budget") && !original.contains("cost_scenarios"));
    let old: Project = serde_json::from_str(&original).unwrap();
    assert_eq!(old.budget_estimate().total(), 240.);
    let id = item(&mut p, "chair", 104.99, Status::Needed);
    let mut original = p.estimate().total();
    for _ in 0..10 {
        p.pricing.budget.exchange.select("usd", 1.25).unwrap();
        let dollars = p.budget_estimate();
        assert_eq!(dollars.total(), 431.24);
        assert_eq!(
            dollars
                .lines
                .iter()
                .find(|line| line.id == LineId::Object(id))
                .unwrap()
                .cost,
            131.24
        );
        assert_eq!(p.estimate().total(), original);
        p.pricing.budget.exchange.select("EUR", 1.).unwrap();
        assert_eq!(p.budget_estimate().total(), original);
        original = p.estimate().total();
    }
    assert_eq!(p.pricing.budget.exchange.rate("USD"), Some(1.25));
    assert_eq!(p.levels[0].item(id).unwrap().price, 104.99);
}

#[test]
fn paid_owned_and_unpaid_including_tax_and_exempt_expenses() {
    let mut p = room();
    let owned = item(&mut p, "chair", 300., Status::Owned);
    item(&mut p, "sofa", 100., Status::Purchased);
    item(&mut p, "desk", 50., Status::Needed);
    p.pricing.tax = 20.;
    p.pricing.labour = 2.;
    p.pricing.outside = false;
    let budget = &mut p.pricing.budget;
    budget.expenses.push(Expense {
        name: "Transport".into(),
        quantity: 2.,
        price: 20.,
        taxable: false,
        order: Order {
            status: Status::Purchased,
            ..Default::default()
        },
        ..Expense::new(1)
    });
    budget.expenses.push(Expense {
        name: "Plumbing".into(),
        price: 35.,
        ..Expense::new(2)
    });
    budget.target = 500.;
    p.levels[0].layers[1].hidden = true;
    let e = p.budget_estimate();
    assert_eq!(e.furniture, 150.);
    assert_eq!(e.expenses, 75.);
    assert_eq!(e.material, 240.);
    assert!(e.labour > 24.);
    assert_eq!(e.tax, ((e.subtotal() - 40.) * 20.).round() / 100.);
    assert_eq!(e.spent, 160.);
    assert_eq!(e.paid_tax, 20.);
    assert_eq!(e.outstanding(), ((e.total() - 160.) * 100.).round() / 100.);
    assert_eq!(
        e.balance(),
        Some(((500. - e.total()) * 100.).round() / 100.)
    );
    assert!(e.balance().unwrap() < 0.);
    let chair = e
        .lines
        .iter()
        .find(|l| l.id == LineId::Object(owned))
        .unwrap();
    assert_eq!((chair.cost, chair.needed(), chair.price), (0., 0., 300.));
    let bytes = storage::bytes(&p).unwrap();
    assert_eq!(storage::decode(Cursor::new(bytes)).unwrap(), p);
}

#[test]
fn growth_creates_an_order_for_the_shortfall_only_and_retains_paid_prices() {
    let mut p = room();
    let key = Work::Floor.key(&p.levels[0].rooms[0].surface);
    p.pricing.materials.insert(
        key.clone(),
        Rate {
            unit: Unit::Pack,
            price: 20.,
            labour: 5.,
            tile: [500., 500.],
            per_pack: 8,
            ..Default::default()
        },
    );
    let pre = p.estimate();
    let m = &pre.materials[&key];
    assert_eq!((m.quantity, m.cost, m.labour), (6., 120., 60.));
    let order_key = m.order_key();
    p.pricing.budget.supplies.insert(
        order_key.clone(),
        Supply {
            owned: 1.,
            bought: 5.,
            paid_price: 14.,
            labour_paid: true,
            ..Default::default()
        },
    );
    let complete = p.estimate();
    assert_eq!(
        (complete.total(), complete.spent, complete.outstanding()),
        (130., 130., 0.)
    );
    p.add_level("Copy", 2800., Some(0)).unwrap();
    p.pricing
        .budget
        .supplies
        .get_mut(&order_key)
        .unwrap()
        .labour_paid = false;
    p.pricing.materials.get_mut(&key).unwrap().price = 25.;
    let grown = p.estimate();
    let line = grown
        .lines
        .iter()
        .find(|l| l.id == LineId::Material(key.clone()))
        .unwrap();
    assert!(line.partial());
    assert_eq!(
        (line.quantity, line.needed(), line.paid, line.cost),
        (12., 6., 70., 340.)
    );
    assert_eq!(grown.outstanding(), 270.);
    p.pricing.materials.get_mut(&key).unwrap().per_pack = 4;
    let new_pack = p.estimate();
    assert_ne!(new_pack.materials[&key].order_key(), order_key);
    assert_eq!(
        (new_pack.materials[&key].quantity, new_pack.spent),
        (24., 0.)
    );
}

#[test]
fn compare_and_restore_current_geometry_then_undo_and_reopen() {
    let mut p = room();
    let id = item(&mut p, "chair", 25., Status::Needed);
    p.pricing.budget.target = 300.;
    p.save_scenario("Original").unwrap();
    assert!(p.save_scenario(" original ").is_err());
    p.floor_cost = 35.;
    p.levels[0].items[0].price = 70.;
    p.pricing.budget.items.get_mut(&id).unwrap().status = Status::Owned;
    p.pricing.budget.exchange.select("CAD", 1.5).unwrap();
    let next = item(&mut p, "desk", 80., Status::Purchased);
    p.save_scenario("Alternate").unwrap();
    p.add_level("Upper", 2800., Some(0)).unwrap();
    let before = p.clone();
    let scenario = p.cost_scenarios[0].clone();
    let compare = scenario.compare(&p);
    assert_eq!(compare.material, 720.);
    assert_eq!(compare.furniture, (25. + 80. + 70. + 80.) * 1.5);
    assert_eq!(compare.target, 450.);
    assert_eq!(p, before);
    let mut history = History::new(p);
    history
        .change("Restore", |p| {
            scenario.restore(p);
            p.cost_scenarios.remove(0);
            Ok(())
        })
        .unwrap();
    let after = history.project().clone();
    assert_eq!(after.budget_estimate().total(), compare.total());
    assert_eq!(after.pricing.budget.items[&next].status, Status::Purchased);
    assert_eq!(after.levels[0].item(id).unwrap().price, 25.);
    assert_eq!(after.levels[1], before.levels[1]);
    assert!(history.undo());
    assert_eq!(history.project(), &before);
    assert!(history.redo());
    let reopened =
        storage::decode(Cursor::new(storage::bytes(history.project()).unwrap())).unwrap();
    assert_eq!(reopened, after);
}

#[test]
fn csv_uses_reporting_currency_and_protects_supplier_fields() {
    let mut p = room();
    let id = item(&mut p, "chair", 150., Status::Purchased);
    let b = &mut p.pricing.budget;
    b.exchange.select("USD", 1.25).unwrap();
    b.target = 500.;
    let order = b.items.get_mut(&id).unwrap();
    order.source = Source {
        supplier: "=Vendor, \"A\"".into(),
        url: "https://shop.example/test".into(),
        feed: "https://private.example/price".into(),
        checked: "2026-12-24T11:00:00Z".into(),
    };
    p.validate().unwrap();
    let csv = exchange::shopping(&p);
    assert!(csv.contains("Height mm,USD,Row") && csv.contains("Labour per m USD"));
    assert!(csv.contains("Purchased,\"'=Vendor, \"\"A\"\"\""));
    assert!(csv.contains("https://shop.example/test"));
    assert!(!csv.contains("private.example"));
    assert!(csv.contains(",Total,,,,487.50,Total"));
    assert!(
        csv.lines()
            .last()
            .unwrap()
            .contains(",187.50,300.00,,625.00,137.50,")
    );
}

#[test]
fn reject_invalid_currency_supplier_stock_and_scenario_data() {
    let mut p = room();
    for url in [
        "file:///tmp/x",
        "javascript:go()",
        "https://user:pw@example.com",
        "https://host/\nnext",
        "https://",
    ] {
        assert!(Source::parse_url(url).is_err(), "{url}");
    }
    let b = &mut p.pricing.budget;
    assert!(b.exchange.select("USD", 0.).is_err());
    assert!(b.exchange.select("EU1", 1.).is_err());
    assert!(b.exchange.select("GBP", f64::NAN).is_err());
    b.supplies.insert(
        "test/whole".into(),
        Supply {
            bought: 0.5,
            ..Default::default()
        },
    );
    assert!(b.validate().is_err());
    b.supplies.clear();
    b.expenses.push(Expense::new(1));
    assert!(b.validate().is_err());
    b.expenses[0].name = "Job".into();
    b.expenses.push(b.expenses[0].clone());
    assert!(b.validate().is_err());
    b.expenses.pop();
    p.save_scenario("First").unwrap();
    p.cost_scenarios.push(p.cost_scenarios[0].clone());
    assert!(p.validate().is_err());
}

#[test]
fn doors_and_windows_can_be_quoted_directly_and_passages_are_optional() {
    let mut p = Project::blank();
    let wall = p.add_wall(0, Point::ZERO, pt(7000., 0.));
    let mut ids = Vec::new();
    for (i, kind) in [OpeningKind::Window, OpeningKind::Door, OpeningKind::Passage]
        .into_iter()
        .enumerate()
    {
        let id = Command::Open {
            wall,
            kind,
            offset: 1000. + i as f64 * 2000.,
            width: 900.,
            height: None,
            sill: None,
        }
        .apply(&mut p, 0)
        .unwrap()
        .unwrap();
        ids.push(id);
    }
    let estimate = p.budget_estimate();
    assert_eq!(estimate.lines.iter().filter(|l| l.opening).count(), 2);
    assert!(
        estimate
            .lines
            .iter()
            .filter(|l| l.opening)
            .all(|l| l.price == 0. && l.needed() == 1.)
    );
    p.levels[0].walls[0].openings[0].joinery.price = 175.50;
    p.levels[0].walls[0].openings[1].joinery.price = 120.;
    p.levels[0].walls[0].openings[2].joinery.price = 30.;
    p.pricing.budget.items.insert(
        ids[0],
        Order {
            status: Status::Owned,
            ..Order::default()
        },
    );
    p.pricing.budget.items.insert(
        ids[1],
        Order {
            status: Status::Purchased,
            ..Order::default()
        },
    );
    let priced = p.budget_estimate();
    assert_eq!((priced.furniture, priced.spent), (150., 120.));
    assert_eq!(exchange::shopping(&p).matches(",Opening,").count(), 3);
    p.validate().unwrap();
}

#[test]
fn partial_material_purchase_and_paid_labour_balance_to_the_cent() {
    let mut p = room();
    let key = Work::Floor.key(&p.levels[0].rooms[0].surface);
    p.pricing.materials.insert(
        key.clone(),
        Rate {
            unit: Unit::Tin,
            price: 14.25,
            litres_per_tin: 2.,
            coats: 2,
            coverage: 4.,
            labour: 1.55,
            ..Rate::default()
        },
    );
    p.pricing.tax = 8.5;
    p.pricing.budget.exchange.select("CHF", 0.97).unwrap();
    let id = p.estimate().materials[&key].order_key();
    p.pricing.budget.supplies.insert(
        id,
        Supply {
            owned: 1.,
            bought: 1.,
            paid_price: 11.99,
            labour_paid: true,
            ..Default::default()
        },
    );
    let e = p.budget_estimate();
    let line = e
        .lines
        .iter()
        .find(|l| matches!(&l.id,LineId::Material(k) if k==&key))
        .unwrap();
    assert_eq!(
        (line.quantity, line.needed(), line.bought, line.owned),
        (3., 1., 1., 1.)
    );
    assert!(line.partial());
    assert_eq!(line.label(), "Partly covered");
    assert_eq!(
        (e.material, e.labour, line.paid, line.outstanding()),
        (25.45, 18.04, 29.67, 13.82)
    );
    assert_eq!(
        (e.spent, e.tax, e.paid_tax, e.total(), e.outstanding()),
        (32.19, 3.7, 2.52, 47.19, 15.)
    );
    let csv = exchange::shopping(&p);
    let purchase = csv.lines().find(|s| s.contains("Partly covered")).unwrap();
    assert!(purchase.contains(",11.6303,"), "{purchase}");
}

#[test]
fn refreshed_dialog_matches_a_fresh_takeoff_after_each_change() {
    let mut p = Project::example();
    let mut estimate = Estimate::default();
    let mut refresh = |p: &Project| {
        estimate.refresh_budget(p);
        assert_eq!(estimate, p.budget_estimate());
    };
    refresh(&p);
    p.pricing.budget.exchange.select("USD", 1.231).unwrap();
    p.pricing.budget.target = 9000.;
    p.pricing.tax = 12.5;
    p.pricing.labour = 10.;
    p.pricing.waste = 5.;
    p.floor_cost = 40.;
    p.paint_cost = 11.35;
    p.levels[0].items[0].price = 87.;
    p.pricing.budget.items.insert(
        p.levels[0].items[0].id,
        Order {
            status: Status::Purchased,
            ..Default::default()
        },
    );
    p.pricing.budget.expenses.push(Expense {
        name: "Plumber".into(),
        price: 250.,
        ..Expense::new(1)
    });
    refresh(&p);
    let tile = p
        .estimate()
        .materials
        .into_values()
        .find(|m| m.rate.tile[0] > 0.)
        .unwrap();
    let mut rate = tile.rate.clone();
    rate.unit = Unit::Pack;
    rate.per_pack = 6;
    rate.price = 14.99;
    p.pricing.materials.insert(tile.key(), rate.clone());
    refresh(&p);
    let key = p.estimate().materials[&tile.key()].order_key();
    p.pricing.budget.supplies.insert(
        key,
        Supply {
            bought: 1.,
            paid_price: 10.,
            labour_paid: true,
            ..Default::default()
        },
    );
    refresh(&p);
    for (unit, count, size) in [
        (Unit::Tin, true, 500.),
        (Unit::Litre, true, 500.),
        (Unit::Tile, false, 500.),
        (Unit::Tile, true, 500.),
        (Unit::Pack, true, 250.),
        (Unit::SquareMetre, false, 250.),
    ] {
        rate.unit = unit;
        rate.count_cuts = count;
        rate.tile = [size; 2];
        p.pricing.materials.insert(tile.key(), rate.clone());
        refresh(&p);
    }
    p.pricing.outside = !p.pricing.outside;
    refresh(&p);
    p.pricing.budget = Budget::default();
    p.pricing.materials.clear();
    refresh(&p);
    refresh(&p);
}
