//! Measure independent edits and prove both replay directions, on Linux.
//! cargo run --release -p home-model --example history -- 1000 1000
use home_model::*;
use std::time::Instant;

fn memory_kib(key: &str) -> usize {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|s| s.strip_prefix(key)?.split_whitespace().next()?.parse().ok())
        .unwrap_or_default()
}

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let count = args
        .next()
        .as_deref()
        .unwrap_or("1000")
        .parse::<usize>()
        .map_err(storage::err)?;
    let edits = args
        .next()
        .as_deref()
        .unwrap_or("1000")
        .parse::<usize>()
        .map_err(storage::err)?;
    if !(1..=20_000).contains(&count) || !(1..=100_000).contains(&edits) {
        return Err("Use 1–20,000 items and 1–100,000 edits.".into());
    }
    let source = Project::stress(count);
    let mut history = History::new(source.clone());
    let start = memory_kib("VmRSS:");
    let timer = Instant::now();
    for n in 0..edits {
        history.change("Move", |p| {
            p.levels[0].items[(n * 37) % count].pos += pt(1., -1.);
            Ok(())
        })?;
    }
    let edit_ms = timer.elapsed().as_millis();
    let used = memory_kib("VmRSS:");
    let expected = history.project().clone();
    let timer = Instant::now();
    for _ in 0..edits {
        assert!(history.undo());
    }
    let undo_us = timer.elapsed().as_micros();
    assert_eq!(history.project(), &source);
    let timer = Instant::now();
    for _ in 0..edits {
        assert!(history.redo());
    }
    let redo_us = timer.elapsed().as_micros();
    assert_eq!(history.project(), &expected);
    println!(
        "items={count} edits={edits} edit_ms={edit_ms} undo_us={undo_us} redo_us={redo_us} rss_start_kib={start} rss_final_kib={used} peak_kib={}",
        memory_kib("VmHWM:")
    );
    Ok(())
}
fn main() {
    if let Err(message) = run() {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
