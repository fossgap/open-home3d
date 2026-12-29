//! A chat turn owns its snapshot. The only possible output is a checked
//! proposal. This module has no handle to an editor, file, socket or history.
mod assembly;
#[cfg(test)]
mod assembly_tests;
mod definitions;
mod finishes;
mod inspect;
mod sheets;
pub(super) use definitions::{inspect_product_image, read_product_sheet, schema, web_search};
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
            | "apply_finishes"
            | "fit_vanity"
            | "plan_layout"
            | "create_apartment"
            | "draw_measured_plan"
            | "adjust_openings"
            | "draw_outdoor"
            | "install_fixtures"
            | "draw_connections"
            | "correct_drawing"
            | "draw_plan"
            | "trace_plan"
            | "build_furniture"
    )
}

pub struct Workspace<'a> {
    pub images: &'a [super::Attachment],
    pub(super) sources: Vec<super::search::Source>,
    pub(super) samples: super::samples::Samples,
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
    /// Retain the last drawing input only within this turn. Never part of
    /// history, saved projects or the provider's future context.
    pub(super) drawing: Option<Drawing>,
    pub(super) views: sheets::Views,
}

#[derive(Clone)]
pub(super) struct Drawing {
    name: String,
    input: Value,
    /// Number of validated commands preceding this batch.
    before: usize,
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
        let result = if self.editable && name == "correct_drawing" {
            self.correct(args)
        } else if self.editable
            && matches!(
                name,
                "draw_measured_plan"
                    | "adjust_openings"
                    | "draw_outdoor"
                    | "install_fixtures"
                    | "draw_connections"
            )
        {
            self.draw(name, args, None)
        } else {
            if writes(name) {
                self.drawing = None;
            }
            self.execute(name, args, None)
        };
        if writes(name) {
            self.rejected = result.as_ref().err().cloned();
        }
        result
    }

    fn draw(&mut self, name: &str, args: &str, prefix: Option<usize>) -> Result<Value> {
        self.drawing = None;
        let before =
            prefix.unwrap_or_else(|| self.proposal.as_ref().map_or(0, |p| p.ready.commands.len()));
        let result = self.execute(name, args, prefix);
        if args.len() <= 256 * 1024
            && let Ok(input @ Value::Object(_)) = serde_json::from_str::<Value>(args)
        {
            self.drawing = Some(Drawing {
                name: name.into(),
                before: if input["replace"] == true { 0 } else { before },
                input,
            });
            return result.map_err(|e|format!("{e} You can use correct_drawing to change individual fields of this {name} call."));
        }
        result
    }

    fn correct(&mut self, args: &str) -> Result<Value> {
        let Drawing {
            name,
            mut input,
            before,
        } = self
            .drawing
            .clone()
            .ok_or("Retry a failed drawing or fixture batch first.")?;
        sheets::correct(&mut input, args)?;
        let text = input.to_string();
        if text.len() > 256 * 1024 {
            return Err("Use a smaller drawing.".into());
        }
        self.draw(&name, &text, Some(before))
    }

    fn execute(&mut self, name: &str, arguments: &str, prefix: Option<usize>) -> Result<Value> {
        let mut args: Value =
            serde_json::from_str(arguments).map_err(|_| "Use a valid JSON arguments object.")?;
        if !args.is_object() {
            return Err("Use an arguments object.".into());
        }
        let index = if matches!(
            name,
            "sample_material" | "build_furniture" | "trace_plan" | "inspect_sheet"
        ) && let Some(n) = args.as_object_mut().unwrap().remove("image")
        {
            let i = n
                .as_u64()
                .and_then(|i| i.checked_sub(1))
                .ok_or("Use an image number starting at 1.")?;
            if i >= self.images.len() as u64 {
                return Err("Choose an image in the current reference set.".into());
            }
            i as usize
        } else {
            0
        };
        let image = self.images.get(index);
        let reference = if let Some(frame) = args.get("frame") {
            let index = frame.get("image").and_then(Value::as_u64).unwrap_or(0);
            if !(1..=self.images.len() as u64).contains(&index) {
                return Err("Use a one-based image number for the frame, or omit frame for positions in mm.".into());
            }
            Some((
                &self.images[index as usize - 1],
                serde_json::from_value::<assistant::survey::Frame>(frame.clone())
                    .map_err(storage::err)?,
            ))
        } else {
            None
        };
        let last = self.proposal.as_ref().map(|q| &q.ready);
        let commands = last.map(|q| q.commands.as_slice()).unwrap_or_default();
        let previous = commands
            .get(..prefix.unwrap_or(commands.len()))
            .ok_or("Missing drawing history.")?;
        // Replay the prefix only for a correction of a successful batch.
        // Keep the entire last preview intact until the revision validates.
        let prior;
        let current = if previous.is_empty() {
            self.project
        } else if previous.len() < commands.len() {
            prior =
                assistant::checked_preview(self.project, self.level, previous.to_vec(), self.stop)?;
            &prior.draft
        } else {
            &last.unwrap().draft
        };
        match name {
            "review_drawing" => {
                let mut report = serde_json::from_value::<assistant::survey::Review>(args)
                    .map_err(storage::err)?
                    .report(current, self.level)?;
                if let Some((source, frame)) = reference {
                    report["sheet_checks"] =
                        sheets::verify(source, frame, &current.levels[self.level])?;
                }
                return Ok(report);
            }
            "inspect_sheet" => {
                let image = image.ok_or("Attach a reference sheet first.")?;
                let floor = current.levels.get(self.level).ok_or("Unknown level.")?;
                return self.views.inspect(image, index + 1, args, floor);
            }
            "sample_material" => return assembly::measure(image, args, &mut self.samples),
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
        let preview = if replace { &[][..] } else { previous };
        let mut plan = None;
        let mut survey = None;
        let mut built = None;
        let mut amend = None;
        let edits = match name {
            "apply_finishes" => finishes::finishes(
                &base.levels[self.level],
                args,
                &self.sources,
                &self.samples,
                preview,
            )?,
            "fit_vanity" => vec![finishes::vanity(
                args,
                &self.sources,
                &self.samples,
                preview,
            )?],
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
                if edits
                    .iter()
                    .any(|e| matches!(e, Command::Cover { .. } | Command::FitVanity { .. }))
                {
                    return Err(
                        "Use apply_finishes or fit_vanity for product specifications.".into(),
                    );
                }
                edits
            }
            "build_furniture" => {
                let build =
                    assembly::prepare(base, self.level, image, preview, args, &self.samples)?;
                amend = build.amend;
                built = Some((build.id, build.metrics));
                vec![build.command]
            }
            "create_apartment" => serde_json::from_value::<assistant::Apartment>(args)
                .map_err(storage::err)?
                .commands(base, self.level, self.stop)?,
            "draw_connections" => serde_json::from_value::<assistant::survey::Connections>(args)
                .map_err(storage::err)?
                .commands(base, self.level, self.stop)?,
            "install_fixtures" => {
                let (commands, report) =
                    serde_json::from_value::<assistant::survey::Fixtures>(args)
                        .map_err(storage::err)?
                        .commands(base, self.level, self.stop)?;
                survey = Some(report);
                commands
            }
            "adjust_openings" => serde_json::from_value::<assistant::survey::Refit>(args)
                .map_err(storage::err)?
                .commands(base, self.level)?,
            "draw_outdoor" => {
                let (commands, report) = serde_json::from_value::<assistant::survey::Outdoor>(args)
                    .map_err(storage::err)?
                    .commands(base, self.level, self.stop)?;
                survey = Some(report);
                commands
            }
            "draw_measured_plan" => {
                let (commands, report) = serde_json::from_value::<assistant::survey::Survey>(args)
                    .map_err(storage::err)?
                    .commands(base, self.level, self.stop)?;
                survey = Some(report);
                commands
            }
            "draw_plan" => serde_json::from_value::<assistant::FloorPlan>(args)
                .map_err(storage::err)?
                .commands(base, self.level, self.stop)?,
            "trace_plan" => {
                let image = image.ok_or("Attach a plan first.")?;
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
        let new_count = edits.len();
        if append && matches!(name, "apply_finishes" | "fit_vanity") {
            finishes::supersede(&mut combined, &edits);
        }
        if let Some(index) = amend {
            combined.splice(index..=index, edits);
        } else {
            combined.extend(edits);
        }
        if combined.iter().any(|c| {
            matches!(
                c,
                Command::BuildFurniture { .. } | Command::Cover { .. } | Command::FitVanity { .. }
            )
        }) && serde_json::to_vec(&combined).map_err(storage::err)?.len() >= 1024 * 1024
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
        if matches!(name, "apply_finishes" | "fit_vanity") {
            let first = ready.commands.len() - new_count;
            result["products"] = finishes::report(floor, &ready.commands[first..]);
        }
        if let Some(report) = survey {
            result["survey"] = report;
        }
        // Give the model fresh diagnostics in the batch response itself.
        // Partial work (for example lights before their switches) can still
        // be staged. Never assume that unmarked wiring should be invented.
        if matches!(
            name,
            "draw_measured_plan"
                | "adjust_openings"
                | "draw_outdoor"
                | "install_fixtures"
                | "draw_connections"
        ) {
            result["checks"] = drawing_checks(&ready.draft, self.level)?;
            if matches!(
                name,
                "draw_measured_plan" | "adjust_openings" | "install_fixtures"
            ) && let Some((source, frame)) = reference
            {
                result["sheet_checks"] = sheets::verify(source, frame, floor)?;
            }
        }
        if let Some((id, metrics)) = built {
            let item = floor.item(id).ok_or("Missing assembled item.")?;
            result["furniture"] = json!({
                "id":id,"name":item.name,"center":item.pos,"angle":item.angle,
                "size_mm":[item.width,item.depth,item.height],"parts":metrics.copies,
                "triangles":metrics.triangles,"catalogue_kind":item.preset,
                "revision":"For corrections call build_furniture with this id and only the named changes."
            });
        }
        if matches!(
            name,
            "draw_measured_plan" | "draw_plan" | "trace_plan" | "create_apartment"
        ) {
            result["floor"] = json!({
                "area_m2":(floor.area()*100.).round()/100.,
                "rooms":floor.rooms.iter().take(64).map(|r|json!({
                    "id":r.id,"name":r.name.chars().take(100).collect::<String>(),
                    "area_m2":(r.area()*100.).round()/100.,"floor_visible":!r.floor_hidden,"outdoor":r.outdoor
                })).collect::<Vec<_>>(),
                "walls":floor.walls.len(),
                "openings":floor.walls.iter().map(|w|w.openings.len()).sum::<usize>(),
                "furniture":floor.items.len()
            });
        }
        if matches!(name, "draw_measured_plan" | "draw_plan" | "trace_plan") {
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
                            "at":point(w.point(o.offset)),"width":o.width,"sill":o.sill,"height":o.height,"settings":o.joinery});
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
        // Preserve the acknowledgement even if a large set of names,
        // axes and openings would exceed the tool transport limit.
        if result.to_string().len() > 47 * 1024 {
            result["floor"] = json!({"area_m2":floor.area(),"outdoor_m2":floor.outdoor_area(),
                "truncated":true,"details":"Use review_drawing or page through inspect_objects."});
            if result.to_string().len() > 47 * 1024 {
                result["survey"] = json!({"truncated":true,"check_dimensions":result["survey"]["check_dimensions"]});
            }
        }
        self.proposal = Some(Draft {
            ready,
            plan: plan.filter(|_| !append),
        });
        self.changed = true;
        Ok(result)
    }
}

fn drawing_checks(p: &Project, level: usize) -> Result<Value> {
    let report = assistant::survey::Review::default().report(p, level)?;
    let mut checks = json!({
        "indoor_m2":report["indoor_m2"], "outdoor_m2":report["outdoor_m2"],
        "visitor_rooms_without_clear_route":report["visitor"]["rooms_without_clear_route"]
    });
    for key in [
        "overlapping_door_panels",
        "threshold_gap_room_edge_door_mm",
        "ceiling_mounts_to_check_id_gap_mm",
        "check_control_id_panel_id_gap_overhang_mm",
        "light_points_without_pinned_route",
    ] {
        if let Some(list) = report[key].as_array().filter(|v| !v.is_empty()) {
            checks[key] = json!(list);
        }
    }
    if report["truncated"] == true {
        checks["truncated"] = json!(true);
    }
    Ok(checks)
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn workspace(p: &Project) -> Workspace<'_> {
        static STOP: AtomicBool = AtomicBool::new(false);
        Workspace {
            images: &[],
            sources: Vec::new(),
            samples: Default::default(),
            project: p,
            level: 0,
            selection: &[23],
            editable: true,
            stop: &STOP,
            proposal: None,
            changed: false,
            rejected: None,
            drawing: None,
            views: Default::default(),
        }
    }

    #[test]
    fn drawing_corrections_are_validated_and_never_repeat_an_installation() {
        let p = Project::blank();
        let mut ws = workspace(&p);
        let spec = json!({"walls":[{"points":[[0,0],[4200,0],[4200,3500],[0,3500],[0,0]]}],
            "rooms":[{"name":"Studio","at":[1000,1000]}]});
        ws.call("draw_measured_plan", &spec.to_string()).unwrap();
        ws.call(
            "correct_drawing",
            r#"{"changes":[{"path":"/rooms/0/name","value":"Suite"}]}"#,
        )
        .unwrap();
        assert_eq!(
            ws.proposal.as_ref().unwrap().ready.draft.levels[0].rooms[0].name,
            "Suite"
        );
        let bad = r#"{"room":"Suite","items":[{"kind":"stove","at":[2000,350]},{"kind":"fridge","at":[2000,350]}]}"#;
        assert!(
            ws.call("install_fixtures", bad)
                .unwrap_err()
                .contains("items[1]")
        );
        assert!(ws.rejected.is_some());
        assert!(
            ws.call(
                "correct_drawing",
                r#"{"changes":[{"path":"/replace","value":true}]}"#
            )
            .is_err()
        );
        assert!(
            ws.proposal.as_ref().unwrap().ready.draft.levels[0]
                .items
                .is_empty()
        );
        let delta = r#"{"changes":[{"path":"/items/0/wall","value":"north"},{"path":"/items/1/at","value":[1100,600]},{"path":"/items/-","value":{"kind":"dcl","at":[1150,2100]}}]}"#;
        let repaired = ws.call("correct_drawing", delta).unwrap();
        assert_eq!(
            repaired["checks"]["visitor_rooms_without_clear_route"],
            json!([])
        );
        assert_eq!(
            repaired["checks"]["light_points_without_pinned_route"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(
            repaired["checks"]
                .get("ceiling_mounts_to_check_id_gap_mm")
                .is_none()
        );
        assert!(ws.rejected.is_none());
        assert_eq!(
            ws.proposal.as_ref().unwrap().ready.draft.levels[0]
                .items
                .len(),
            3
        );
        let before = ws.proposal.as_ref().unwrap().ready.draft.clone();
        assert!(ws.call("correct_drawing", delta).is_err());
        assert_eq!(ws.proposal.as_ref().unwrap().ready.draft, before);
        ws.call(
            "correct_drawing",
            r#"{"changes":[{"path":"/items/3"},{"path":"/items/2/at","value":[1800,2250]}]}"#,
        )
        .unwrap();
        let revised = &ws.proposal.as_ref().unwrap().ready.draft.levels[0];
        assert_eq!(revised.items.len(), 3);
        assert_eq!(revised.items[2].pos, pt(1800., 2250.));
        assert_eq!(revised.rooms[0].name, "Suite");
        assert!(p.levels[0].rooms.is_empty());
        ws.editable = false;
        for tool in [
            "install_fixtures",
            "correct_drawing",
            "draw_outdoor",
            "adjust_openings",
            "draw_measured_plan",
        ] {
            assert!(ws.call(tool, "{}").unwrap_err().contains("unavailable"));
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
    fn reviews_work_without_attachments_in_read_only_and_bound_dense_reports() {
        let schema = schema(false, false);
        let review = schema
            .iter()
            .find(|t| t["function"]["name"] == "review_drawing")
            .unwrap();
        assert!(
            review["function"]["parameters"]["properties"]
                .get("frame")
                .is_none()
        );
        let mut p = Project::example();
        for n in 0..160 {
            let item = p.add_item(0, "outlet", pt(n as f64 * 150., 50.)).unwrap();
            p.levels[0]
                .items
                .iter_mut()
                .find(|i| i.id == item)
                .unwrap()
                .name = "🛋".repeat(55);
        }
        let mut ws = workspace(&p);
        ws.editable = false;
        let result = ws.call("review_drawing", r#"{"axes":true}"#).unwrap();
        assert!(result["indoor_m2"].as_f64().unwrap() > 0.);
        assert!(result.get("visitor").is_some());
        assert_eq!(result["truncated"], true);
        assert!(result.to_string().len() < 48 * 1024);
        let short = ws
            .call("review_drawing", r#"{"checks_only":true}"#)
            .unwrap();
        for field in [
            "indoor_m2",
            "visitor",
            "overlapping_door_panels",
            "ceiling_mounts_to_check_id_gap_mm",
            "light_points_without_pinned_route",
            "truncated",
        ] {
            assert_eq!(short[field], result[field]);
        }
        assert_eq!(short["counts"]["fixtures"], p.levels[0].items.len());
        assert!(
            short
                .get("fixtures_id_kind_name_room_at_centerHeight")
                .is_none()
        );
        assert!(short.to_string().len() * 3 < result.to_string().len());
        assert!(
            ws.call(
                "review_drawing",
                r#"{"frame":{"image":1,"origin":[0,0],"mm_per_pixel":10}}"#
            )
            .is_err()
        );
        assert!(ws.proposal.is_none());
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
