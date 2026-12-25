//! A chat turn owns its snapshot. The only possible output is a checked
//! proposal. This module has no handle to an editor, file, socket or history.
mod assembly;
#[cfg(test)]
mod assembly_tests;
mod definitions;
mod inspect;
pub use definitions::schema;
use home_model::{
    assistant::{self, Layout, Suggestion},
    *,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

#[derive(Clone, Debug, serde::Serialize)]
pub struct Plan {
    pub room: Id,
    pub layout: Layout,
    pub variant: usize,
}
#[cfg(any(feature = "desktop", test))]
impl Plan {
    pub fn preview(
        &self,
        p: &Project,
        level: usize,
        variant: usize,
        stop: &AtomicBool,
    ) -> Result<Suggestion> {
        let edits = self.layout.commands(p, level, self.room, variant, stop)?;
        assistant::checked_preview(p, level, edits, stop)
    }
}

pub struct Draft {
    pub ready: Suggestion,
    pub plan: Option<Plan>,
}

pub(super) fn writes(name: &str) -> bool {
    matches!(
        name,
        "propose_edits"
            | "plan_layout"
            | "create_apartment"
            | "draw_plan"
            | "trace_plan"
            | "build_furniture"
    )
}

pub struct Workspace<'a> {
    pub image: Option<&'a super::Attachment>,
    pub project: &'a Project,
    pub level: usize,
    pub selection: &'a [Id],
    pub editable: bool,
    pub stop: &'a AtomicBool,
    pub proposal: Option<Draft>,
    pub changed: bool,
    // Any later failed write needs a successful correction before we can
    // show a proposal. Never silently submit a prefix of a compound edit.
    pub rejected: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    commands: Vec<Command>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trace {
    width_mm: f64,
    #[serde(default)]
    orthogonal: bool,
}
impl Workspace<'_> {
    pub fn call(&mut self, name: &str, args: &str) -> Result<Value> {
        let result = self.execute(name, args);
        if writes(name) {
            self.rejected = result.as_ref().err().cloned();
        }
        result
    }
    fn execute(&mut self, name: &str, arguments: &str) -> Result<Value> {
        let mut args: Value =
            serde_json::from_str(arguments).map_err(|_| "Use a valid JSON arguments object.")?;
        if !args.is_object() {
            return Err("Use an arguments object.".into());
        }
        let current = self
            .proposal
            .as_ref()
            .map(|q| &q.ready.draft)
            .unwrap_or(self.project);
        let previous = self
            .proposal
            .as_ref()
            .map(|q| q.ready.commands.as_slice())
            .unwrap_or_default();
        match name {
            "sample_material" => return assembly::measure(self.image, args),
            "inspect_furniture" => return assembly::inspect(current, self.level, args),
            "get_project" | "inspect_objects" | "list_catalog" | "get_estimate" => {
                return inspect::call(
                    current,
                    self.level,
                    self.selection,
                    name,
                    args,
                    previous.len(),
                );
            }
            "describe_edit" if self.editable => {
                let op = args["op"].as_str().ok_or("Pass an op.")?;
                let schemas = crate::mcp::command_schema();
                return schemas["oneOf"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|def| def["properties"]["op"]["const"] == op)
                    .cloned()
                    .ok_or("Unknown edit operation.".into());
            }
            _ if self.editable && writes(name) => (),
            _ => return Err("That tool is unavailable. Use only the listed editor tools.".into()),
        }
        let obj = args.as_object_mut().unwrap();
        let replace: bool =
            serde_json::from_value(obj.remove("replace").unwrap_or(Value::Bool(false)))
                .map_err(storage::err)?;
        let base = if replace { self.project } else { current };
        let mut plan = None;
        let mut built = None;
        let mut amend = None;
        let edits = match name {
            "propose_edits" => {
                let edits = serde_json::from_value::<Batch>(args)
                    .map_err(storage::err)?
                    .commands;
                if edits
                    .iter()
                    .any(|c| matches!(c, Command::BuildFurniture { .. }))
                {
                    return Err(
                        "Use the dedicated build_furniture tool for custom geometry.".into(),
                    );
                }
                edits
            }
            "build_furniture" => {
                let prev = if replace { &[][..] } else { previous };
                let build = assembly::prepare(base, self.level, self.image, prev, args)?;
                amend = build.amend;
                built = Some((build.id, build.metrics));
                vec![build.command]
            }
            "create_apartment" => serde_json::from_value::<assistant::Apartment>(args)
                .map_err(storage::err)?
                .commands(base, self.level, self.stop)?,
            "draw_plan" => serde_json::from_value::<assistant::FloorPlan>(args)
                .map_err(storage::err)?
                .commands(base, self.level, self.stop)?,
            "trace_plan" => {
                let image = self.image.ok_or("Attach a plan first.")?;
                let floor = base.levels.get(self.level).ok_or("Unknown level")?;
                if !floor.rooms.is_empty() || !floor.walls.is_empty() || !floor.items.is_empty() {
                    return Err(
                        "Trace on an empty level. Use replace to redraw a pending draft.".into(),
                    );
                }
                let trace: Trace = serde_json::from_value(args).map_err(storage::err)?;
                image.trace(trace.width_mm, trace.orthogonal)?
            }
            "plan_layout" => {
                let room = obj
                    .remove("room")
                    .and_then(|v| v.as_u64())
                    .ok_or("Specify a room ID from get_project.")?;
                let variant: usize =
                    serde_json::from_value(obj.remove("variant").unwrap_or(json!(1)))
                        .map_err(storage::err)?;
                let layout: Layout = serde_json::from_value(args).map_err(storage::err)?;
                let edits = layout.commands(base, self.level, room, variant, self.stop)?;
                plan = Some(Plan {
                    room,
                    layout,
                    variant,
                });
                edits
            }
            _ => unreachable!(),
        };
        if edits.is_empty() {
            return Err("There are no new edits to review.".into());
        }
        let append = !replace && !previous.is_empty();
        let initial = if append {
            current.next_id
        } else {
            self.project.next_id
        };
        let mut combined = if append {
            previous.to_vec()
        } else {
            Vec::new()
        };
        if let Some(index) = amend {
            combined.splice(index..=index, edits);
        } else {
            combined.extend(edits);
        }
        if combined
            .iter()
            .any(|c| matches!(c, Command::BuildFurniture { .. }))
            && serde_json::to_vec(&combined).map_err(storage::err)?.len() >= 1024 * 1024
        {
            return Err(
                "This preview exceeds 1 MiB. Use fewer photo samples or simplify the model.".into(),
            );
        }
        let ready = assistant::checked_preview(self.project, self.level, combined, self.stop)?;
        if ready.draft == *self.project {
            return Err("These edits have no effect.".into());
        }
        let floor = &ready.draft.levels[self.level];
        if name == "trace_plan" && floor.rooms.is_empty() {
            return Err(
                "Tracing found no closed rooms. Use draw_plan with measured corners instead."
                    .into(),
            );
        }
        let created: Vec<_> = floor
            .items
            .iter()
            .map(|i| (i.id, inspect::item_kind(i)))
            .chain(floor.rooms.iter().map(|r| (r.id, "room")))
            .chain(floor.walls.iter().map(|w| (w.id, "wall")))
            .chain(
                floor
                    .walls
                    .iter()
                    .flat_map(|w| w.openings.iter().map(|o| (o.id, "opening"))),
            )
            .chain(floor.notes.iter().map(|n| (n.id, "note")))
            .filter(|(id, _)| *id >= initial)
            .take(64)
            .collect();
        let mut result = json!({"status":"preview_only","requires_user_approval":true,"applied":false,
            "edits":ready.commands.len(),"created_ids_and_types":created,"estimate_eur":ready.draft.estimate().total(),
            "details":"Success. Do not send these edits again. Complete remaining work or summarize the pending preview."});
        if let Some((id, metrics)) = built {
            let item = floor.item(id).ok_or("Missing assembled item.")?;
            result["furniture"] = json!({
                "id":id,"name":item.name,"center":item.pos,"angle":item.angle,
                "size_mm":[item.width,item.depth,item.height],"parts":metrics.copies,
                "triangles":metrics.triangles,"catalogue_kind":item.preset,
                "revision":"For corrections call build_furniture with this id and only the named changes."
            });
        }
        if matches!(name, "draw_plan" | "trace_plan" | "create_apartment") {
            result["floor"] = json!({
                "area_m2":(floor.area()*100.).round()/100.,
                "rooms":floor.rooms.iter().take(64).map(|r|json!({
                    "id":r.id,"name":r.name.chars().take(100).collect::<String>(),
                    "area_m2":(r.area()*100.).round()/100.
                })).collect::<Vec<_>>(),
                "walls":floor.walls.len(),
                "openings":floor.walls.iter().map(|w|w.openings.len()).sum::<usize>(),
                "furniture":floor.items.len()
            });
        }
        if matches!(name, "draw_plan" | "trace_plan") {
            // Let the model check the drawing, including door/window types,
            // without a separate round trip for every object category.
            let point = |p: Point| [p.x.round() as i64, p.y.round() as i64];
            result["floor"]["wall_axes_mm"] =
                json!(floor.walls.iter().take(48)
                .map(|w| json!({"id":w.id,"a":point(w.a),"b":point(w.b),"thickness":w.thickness}))
                .collect::<Vec<_>>());
            result["floor"]["opening_positions_mm"] = json!(
                floor
                    .walls
                    .iter()
                    .flat_map(|w| w.openings.iter().map(move |o| (w, o)))
                    .take(48)
                    .map(|(w, o)| {
                        let mut opening = json!({"id":o.id,"wall":w.id,"kind":o.kind,
                            "at":point(w.point(o.offset)),"width":o.width});
                        if let Some(leaf) = o.leaves(w).first() {
                            let [hinge, tip] = leaf.at(1.);
                            opening["hinge"] = json!(point(hinge));
                            opening["toward"] = json!(point(tip));
                        }
                        opening
                    })
                    .collect::<Vec<_>>()
            );
        }
        self.proposal = Some(Draft {
            ready,
            plan: plan.filter(|_| !append),
        });
        self.changed = true;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn workspace(p: &Project) -> Workspace<'_> {
        static STOP: AtomicBool = AtomicBool::new(false);
        Workspace {
            image: None,
            project: p,
            level: 0,
            selection: &[23],
            editable: true,
            stop: &STOP,
            proposal: None,
            changed: false,
            rejected: None,
        }
    }

    #[test]
    fn placement_preview_preserves_alder_positions_and_measured_elevations() {
        let alder = Project::example();
        let empty = Project::blank();
        let mut ws = workspace(&empty);
        let schema = ws.call("describe_edit", r#"{"op":"place"}"#).unwrap();
        assert_eq!(schema["properties"]["elevation"]["minimum"], 0);
        assert!(
            !schema["required"]
                .as_array()
                .unwrap()
                .contains(&json!("elevation"))
        );
        let items = &alder.levels[0].items;
        let commands: Vec<_> = items
            .iter()
            .map(|i| {
                json!({
                    "op":"place","kind":i.kind,"at":i.pos,"angle":i.angle,"elevation":i.elevation
                })
            })
            .collect();
        ws.call("propose_edits", &json!({"commands":commands}).to_string())
            .unwrap();
        let draft = &ws.proposal.as_ref().unwrap().ready.draft;
        assert_eq!(draft.levels[0].items.len(), items.len());
        for (placed, original) in draft.levels[0].items.iter().zip(items) {
            assert_eq!(placed.kind, original.kind);
            assert_eq!(placed.pos, original.pos);
            assert_eq!(placed.angle, original.angle);
            assert_eq!(placed.elevation, original.elevation);
        }
        for height in [-1, 50001] {
            let cmd = json!({"op":"place","kind":"pot","at":[0,0],"elevation":height});
            assert!(
                ws.call("propose_edits", &json!({"commands":[cmd]}).to_string())
                    .is_err()
            );
        }
        assert_eq!(
            ws.proposal.as_ref().unwrap().ready.commands.len(),
            items.len()
        );
        assert!(empty.levels[0].items.is_empty());
    }

    #[test]
    fn drawn_door_pivots_and_swings_match_the_plan_on_both_wall_axes() {
        let blank = Project::blank();
        let mut ws = workspace(&blank);
        for (center, axis) in [
            (pt(2000., 0.), pt(1., 0.)),
            (pt(2000., 4000.), pt(1., 0.)),
            (pt(0., 2000.), pt(0., 1.)),
            (pt(4000., 2000.), pt(0., 1.)),
        ] {
            for jamb in [-1., 1.] {
                for swing in [-1., 1.] {
                    let mut args = json!({
                        "replace":true, "rooms":[{"name":"Room", "a":[0,0],"b":[4000,4000]}],
                        "openings":[{"kind":"door","at":center,"width":900,
                            "hinge":center + axis * jamb * 450.,
                            "toward":center + axis.perp() * swing * 1000.}]
                    });
                    let result = ws.call("draw_plan", &args.to_string()).unwrap();
                    let door = &result["floor"]["opening_positions_mm"][0];
                    let hinge: Point = serde_json::from_value(door["hinge"].clone()).unwrap();
                    let tip: Point = serde_json::from_value(door["toward"].clone()).unwrap();
                    assert!((hinge - center).dot(axis) * jamb > 400.);
                    assert!((tip - hinge).dot(axis.perp()) * swing > 800.);
                    args["openings"][0]["hinge"] = json!(center);
                    assert!(
                        ws.call("draw_plan", &args.to_string())
                            .unwrap_err()
                            .contains("hinge")
                    );
                }
            }
        }
    }

    #[test]
    fn plan_tools_report_geometry_and_require_a_writable_empty_floor() {
        let blank = Project::blank();
        let mut ws = workspace(&blank);
        let input = r#"{"rooms":[{"name":"Study","a":[200,100],"b":[3200,4100]}],
            "openings":[{"kind":"window","at":[2000,100],"width":1300}]}"#;
        let result = ws.call("draw_plan", input).unwrap();
        assert_eq!(result["floor"]["wall_axes_mm"].as_array().unwrap().len(), 4);
        let window = &result["floor"]["opening_positions_mm"][0];
        assert_eq!(window["kind"], "window");
        assert_eq!(window["at"], json!([2000, 100]));
        assert_eq!(window["width"], 1300.);
        assert!(window.get("hinge").is_none());
        assert!(ws.call("create_apartment", r#"{"bedrooms":2}"#).is_err());
        assert!(ws.call("trace_plan", r#"{"width_mm":4000}"#).is_err());
        let next = ws
            .call(
                "create_apartment",
                r#"{"replace":true,"bedrooms":1,"furnished":false}"#,
            )
            .unwrap();
        assert_eq!(next["floor"]["furniture"], 0);
        assert_eq!(next["floor"]["rooms"].as_array().unwrap().len(), 5);
        assert!(ws.rejected.is_none());
        let occupied = Project::example();
        let mut ws = workspace(&occupied);
        assert!(ws.call("draw_plan", input).is_err());
        let mut ws = workspace(&blank);
        ws.editable = false;
        for (name, args) in [
            ("draw_plan", input),
            ("create_apartment", r#"{"bedrooms":2}"#),
            ("trace_plan", r#"{"width_mm":5000}"#),
        ] {
            assert!(ws.call(name, args).is_err());
        }
        assert!(ws.proposal.is_none());
        assert!(blank.levels[0].walls.is_empty());
    }
    #[test]
    fn tools_use_current_snapshot_and_report_only_their_own_draft() {
        let mut p = Project::example();
        p.levels[0]
            .items
            .iter_mut()
            .find(|i| i.id == 23)
            .unwrap()
            .name = "Unsaved sofa".into();
        let mut ws = workspace(&p);
        assert_eq!(
            ws.call("get_project", "{}").unwrap()["selected"],
            json!([23])
        );
        let before = ws.call("inspect_objects", r#"{"ids":[23]}"#).unwrap();
        assert_eq!(before["entries"][0]["name"], "Unsaved sofa");
        assert!(
            !ws.call("list_catalog", r#"{"query":"plant"}"#).unwrap()["entries"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        ws.call(
            "propose_edits",
            r#"{"commands":[{"op":"move","id":23,"delta":[100,0]}]}"#,
        )
        .unwrap();
        assert_eq!(
            ws.call("inspect_objects", r#"{"ids":[23]}"#).unwrap()["entries"][0]["center"][0],
            755.0
        );
        assert_eq!(p.levels[0].item(23).unwrap().pos.x, 655.);
        assert!(ws.call("propose_edits",r#"{"commands":[{"op":"paint","id":23,"color":[1,2,3]},{"op":"delete","id":999999}]}"#).is_err());
        assert!(ws.rejected.is_some());
        assert_eq!(ws.proposal.as_ref().unwrap().ready.commands.len(), 1);
        ws.call(
            "propose_edits",
            r#"{"replace":true,"commands":[{"op":"rename","id":23,"name":"My sofa"}]}"#,
        )
        .unwrap();
        assert!(ws.rejected.is_none());
        let next = ws.proposal.unwrap().ready;
        assert_eq!(next.draft.levels[0].item(23).unwrap().pos.x, 655.);
        assert_eq!(next.draft.levels[0].item(23).unwrap().name, "My sofa");
        assert_eq!(p.levels[0].item(23).unwrap().name, "Unsaved sofa");
    }
    #[test]
    fn inspect_filters_by_room_and_category_and_uses_stable_offsets() {
        let p = Project::example();
        let mut ws = workspace(&p);
        let rooms = ws
            .call("inspect_objects", r#"{"category":"room","limit":1}"#)
            .unwrap();
        assert_eq!(rooms["entries"][0]["id"], 19);
        assert_eq!(rooms["next_offset"], 1);
        let second = ws
            .call(
                "inspect_objects",
                r#"{"category":"room","offset":1,"limit":1}"#,
            )
            .unwrap();
        assert_eq!(second["entries"][0]["id"], 20);
        for category in ["wall", "opening", "furniture"] {
            let query = json!({"category":category,"room":20});
            let result = ws.call("inspect_objects", &query.to_string()).unwrap();
            let entries = result["entries"].as_array().unwrap();
            assert!(!entries.is_empty(), "{category}");
            for entry in entries {
                assert_eq!(entry["type"], category);
                if category == "furniture" {
                    assert_eq!(entry["room"], 20);
                } else {
                    let wall = if category == "wall" {
                        &entry["id"]
                    } else {
                        &entry["wall"]
                    };
                    assert!(
                        p.levels[0]
                            .room(20)
                            .unwrap()
                            .boundary
                            .contains(&wall.as_u64().unwrap())
                    );
                }
            }
        }
        assert!(ws.call("inspect_objects", r#"{"limit":0}"#).is_err());
    }

    #[test]
    fn large_selections_still_return_a_bounded_project_summary() {
        let p = Project::example();
        let selection = (1..=20_000).collect::<Vec<_>>();
        let mut ws = workspace(&p);
        ws.selection = &selection;
        let summary = ws.call("get_project", "{}").unwrap();
        assert_eq!(summary["selection_count"], 20_000);
        assert_eq!(summary["selected"], json!(&selection[..32]));
        assert_eq!(summary["next_offset"], 32);
        let page = ws.call("get_project", r#"{"offset":32}"#).unwrap();
        assert_eq!(page["selected"], json!(&selection[32..64]));
        assert!(summary.to_string().len() < 48 * 1024);
    }

    #[test]
    fn estimate_uses_the_project_currency_without_exposing_shopping_records() {
        use home_model::estimate::{Expense, Status};
        let mut p = Project::blank();
        let budget = &mut p.pricing.budget;
        budget.exchange.select("USD", 1.25).unwrap();
        budget.target = 400.;
        let mut job = Expense::new(1);
        job.name = "Private job".into();
        job.price = 240.;
        job.order.status = Status::Purchased;
        job.order.source.supplier = "Private contractor".into();
        job.order.source.feed = "https://example.test/Private".into();
        budget.expenses.push(job);
        p.save_scenario("Private scenario").unwrap();
        let mut ws = workspace(&p);
        let e = ws.call("get_estimate", "{}").unwrap();
        assert_eq!(e["currency"], "USD");
        assert_eq!(e["total"], 300.);
        assert_eq!(e["expenses"], 300.);
        assert_eq!(e["spent"], 300.);
        assert_eq!(e["outstanding"], 0.);
        assert_eq!(e["budget_remaining"], 200.);
        assert_eq!(e["budget_target"], 500.);
        assert!(!e.to_string().contains("Private"));
    }

    #[test]
    fn forbidden_calls_cannot_read_assets_approve_or_persist() {
        let mut p = Project::example();
        let item = &mut p.levels[0].items[0];
        item.model = Some("asset-secret".into());
        item.surface.texture = Some("photo-secret".into());
        let mut ws = workspace(&p);
        for name in [
            "get_project",
            "inspect_objects",
            "list_catalog",
            "get_estimate",
        ] {
            let text = ws.call(name, "{}").unwrap().to_string();
            assert!(!text.contains("secret"), "{name}");
        }
        for name in [
            "approve",
            "commit",
            "save",
            "run_plugin",
            "get_asset",
            "read_file",
            "start_session",
            "fetch",
        ] {
            assert!(ws.call(name, "{}").is_err());
        }
        ws.editable = false;
        assert!(
            ws.call("propose_edits", r#"{"commands":[{"op":"delete","id":23}]}"#)
                .is_err()
        );
        assert!(ws.proposal.is_none());
    }
    #[test]
    fn planner_checks_the_real_kitchen_and_can_find_a_second_layout() {
        let p = Project::example();
        let mut ws = workspace(&p);
        ws.call(
            "plan_layout",
            r#"{"task":"kitchen","room":19,"direction":"north","island":true}"#,
        )
        .unwrap();
        let kitchen = ws.proposal.as_ref().unwrap();
        assert!(assistant::warnings(&p, &kitchen.ready.draft, 0).is_empty());
        assert_eq!(kitchen.ready.draft.levels[0].items.len(), 30);
        ws.call(
            "plan_layout",
            r#"{"replace":true,"task":"place","kind":"plant","room":20}"#,
        )
        .unwrap();
        let placed = ws.proposal.unwrap();
        assert_eq!(placed.ready.commands.len(), 1);
        let plan = placed.plan.unwrap();
        assert_eq!(plan.variant, 1);
        assert!(plan.preview(&p, 0, 2, ws.stop).is_ok());
    }
}
