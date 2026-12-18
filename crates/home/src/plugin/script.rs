use super::*;
use rhai::{Dynamic, Engine, Scope};
use serde_json::json;
use std::time::{Duration, Instant};

fn engine() -> Engine {
    let now = Instant::now();
    let mut engine = Engine::new();
    engine
        .set_max_operations(100_000)
        .set_max_variables(128)
        .set_max_functions(32)
        .set_max_call_levels(12)
        .set_max_expr_depths(32, 16)
        .set_max_array_size(8192)
        .set_max_map_size(1024)
        .set_max_string_size(8192)
        .set_optimization_level(rhai::OptimizationLevel::None)
        .on_progress(move |_| {
            (now.elapsed() > Duration::from_secs(2)).then(|| Dynamic::from("Plugin timed out"))
        });
    for token in ["eval", "import", "export", "print", "debug", "is_def_fn"] {
        engine.disable_symbol(token);
    }
    engine.on_print(|_| {}).on_debug(|_, _, _| {});
    engine
}
fn checked(code: &str) -> Result<()> {
    if code.len() > 32768 || code.trim().is_empty() {
        return Err("Use a script of 1 to 32768 bytes.".into());
    }
    Ok(())
}
pub(super) fn verify(code: &str) -> Result<()> {
    checked(code)?;
    engine().compile(code).map(|_| ()).map_err(storage::err)
}

fn dynamic(input: Value) -> Result<Dynamic> {
    rhai::serde::to_dynamic(input).map_err(storage::err)
}

pub(super) fn run(
    code: &str,
    p: &Project,
    idx: usize,
    params: &Arguments,
    selection: Option<Id>,
) -> Result<Vec<Command>> {
    checked(code)?;
    let l = p.levels.get(idx).ok_or("Unknown level")?;
    let mut scope = Scope::new();
    // Expose geometry, never project paths, other storeys, raw assets or history.
    let rooms:Vec<_>=l.rooms.iter().map(|r|json!({
        "id":r.id,"name":r.name,"center":r.center(),"area":r.area(),"points":r.points,"surface":r.surface
    })).collect();
    let items:Vec<_>=l.items.iter().map(|i|json!({
        "id":i.id,"kind":i.kind,"name":i.name,"pos":i.pos,"width":i.width,"depth":i.depth,"height":i.height,
        "angle":i.angle,"price":i.price,"elevation":i.elevation,"locked":i.locked,"color":i.surface.color
    })).collect();
    let catalog: Vec<_> = CATALOG
        .iter()
        .map(|c| json!({"kind":c.key,"name":c.name,"size":c.size,"price":c.cost}))
        .collect();
    let floor = json!({"name":l.name,"id":l.id,"rooms":rooms,"items":items,"walls":l.walls,
        "elevation":l.elevation,"area":l.area(),"bounds":l.bounds()});
    let settings: serde_json::Map<String, Value> = params
        .iter()
        .map(|(key, &v)| {
            (
                key.clone(),
                if v.fract() == 0. {
                    json!(v as i64)
                } else {
                    json!(v)
                },
            )
        })
        .collect();
    scope.push_constant_dynamic("params", dynamic(Value::Object(settings))?);
    scope.push_constant_dynamic("floor", dynamic(floor)?);
    scope.push_constant_dynamic("selection", dynamic(json!(selection))?);
    scope.push_constant_dynamic("catalog", dynamic(Value::Array(catalog))?);
    let result = engine()
        .eval_with_scope::<Dynamic>(&mut scope, code)
        .map_err(storage::err)?;
    let list = result
        .try_cast::<rhai::Array>()
        .ok_or("Return an array of edit commands.")?;
    if !(1..=512).contains(&list.len()) {
        return Err("Return between 1 and 512 commands.".into());
    }
    let mut budget = 1024 * 1024usize;
    list.into_iter()
        .map(|v| {
            let data: Value = rhai::serde::from_dynamic(&v).map_err(storage::err)?;
            budget = budget
                .checked_sub(data.to_string().len())
                .ok_or("Plugin result exceeds 1 MiB.")?;
            serde_json::from_value(data).map_err(storage::err)
        })
        .collect()
}
