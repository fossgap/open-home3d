//! Resolve provider source IDs here. A proposal can carry a public product
//! reference, never a URL invented by a tool call or copied from project text.
use super::*;
use crate::chat::{samples::Samples, search::Source};
use serde::de::DeserializeOwned;
use serde_json::Map;

fn take<T: DeserializeOwned>(obj: &mut Map<String, Value>, field: &str) -> Result<T> {
    serde_json::from_value(obj.remove(field).unwrap_or(Value::Null))
        .map_err(|_| format!("Check the {field} field."))
}

// Revising a dimension or adding a room can reuse a measured finish without
// a second network request. Only an unambiguous exact match in the current
// preview qualifies. Neither a search handle nor a URL becomes active again.
fn retain_sample(
    obj: &mut Map<String, Value>,
    product: &mut ProductRef,
    preview: &[Command],
) -> Result<()> {
    let finish: Finish = serde_json::from_value(obj.get("finish").cloned().unwrap_or_default())
        .map_err(|_| "Supply the finish to match.")?;
    let vanity = obj.contains_key("cabinet_mm");
    let decor = obj.get("decor").is_some_and(|v| v == true);
    let mut matched = None;
    for edit in preview {
        let (old, texture) = match edit {
            Command::Cover { material, .. }
                if !vanity
                    && material.finish == finish
                    && material.decor == decor
                    && material.product.name == product.name
                    && material.swatch.is_some() =>
            {
                (&material.product, json!(material.swatch))
            }
            Command::FitVanity { spec, .. }
                if vanity
                    && spec.finish == finish
                    && spec.product.name == product.name
                    && spec.swatch.is_some() =>
            {
                (&spec.product, json!(spec.swatch))
            }
            _ => continue,
        };
        if product.source.is_some() && product.source != old.source {
            continue;
        }
        let candidate = (old, texture);
        if matched.as_ref().is_some_and(|other| other != &candidate) {
            return Err("Several samples match this name. Select a fresh sample_id.".into());
        }
        matched = Some(candidate);
    }
    let (old, texture) = matched.ok_or("Use a measured sample_id or an estimated RGB color.")?;
    let proof = old.sample.as_ref().ok_or("Missing sample details.")?;
    obj.insert("swatch".into(), texture);
    obj.insert("color".into(), json!(proof.rgb));
    product.sample = Some(proof.clone());
    product.source.clone_from(&old.source);
    product.provisional |= old.provisional;
    product.thickness_mm = product.thickness_mm.or(old.thickness_mm);
    Ok(())
}

fn spec<T: DeserializeOwned>(
    mut args: Value,
    sources: &[Source],
    samples: &Samples,
    preview: &[Command],
) -> Result<T> {
    let obj = args
        .as_object_mut()
        .ok_or("Supply a product specification.")?;
    if obj.contains_key("swatch") {
        return Err(
            "Use a sample_id for the measured texture. Raw image data is not allowed.".into(),
        );
    }
    let measured = take::<Option<usize>>(obj, "sample_id")?
        .map(|id| samples.get(id))
        .transpose()?;
    if let Some(m) = measured {
        let texture = if obj.contains_key("cabinet_mm") {
            json!(m.swatch)
        } else {
            m.detail
                .as_ref()
                .map(|p| json!(p))
                .unwrap_or_else(|| json!(m.swatch))
        };
        obj.insert("swatch".into(), texture);
        obj.insert("color".into(), json!(m.proof.rgb));
    }
    let name: String = take(obj, "product")?;
    let source_id: Option<usize> = take(obj, "source_id")?;
    let source = source_id
        .map(|n| {
            n.checked_sub(1)
                .and_then(|i| sources.get(i))
                .map(|s| s.url.clone())
                .ok_or("Use a source ID returned by web_search this turn or omit source_id.")
        })
        .transpose()?;
    let mut product = ProductRef {
        name: name.trim().to_owned(),
        source,
        thickness_mm: take(obj, "thickness_mm")?,
        provisional: take::<Option<bool>>(obj, "provisional")?.unwrap_or(false)
            || measured.is_some_and(|m| m.photo),
        sample: measured.map(|m| m.proof.clone()),
    };
    if !obj.contains_key("color") {
        retain_sample(obj, &mut product, preview)?;
    }
    obj.insert("product".into(), json!(product));
    serde_json::from_value(args).map_err(storage::err)
}

pub(super) fn vanity(
    mut args: Value,
    sources: &[Source],
    samples: &Samples,
    preview: &[Command],
) -> Result<Command> {
    let id = take(args.as_object_mut().ok_or("Specify a vanity.")?, "id")?;
    Ok(Command::FitVanity {
        id,
        spec: spec(args, sources, samples, preview)?,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    finishes: Vec<Value>,
}

pub(super) fn finishes(
    level: &Level,
    args: Value,
    sources: &[Source],
    samples: &Samples,
    preview: &[Command],
) -> Result<Vec<Command>> {
    let Batch { mut finishes } = serde_json::from_value(args).map_err(storage::err)?;
    if !(1..=64).contains(&finishes.len()) {
        return Err("Supply 1–64 finish specifications.".into());
    }
    // Apply whole-room defaults first, then explicit accent walls. Every
    // target appears only once in the undo step and in the approval list.
    finishes.sort_by_key(|v| v.get("ids").is_some());
    let mut edits = vec![];
    for mut entry in finishes {
        let obj = entry
            .as_object_mut()
            .ok_or("Supply one object per finish.")?;
        let target: String = take(obj, "target")?;
        let ids: Option<Vec<Id>> = take(obj, "ids")?;
        let room: Option<Id> = take(obj, "room")?;
        let (part, ids) = match (target.as_str(), room) {
            ("walls", Some(id)) => {
                let r = level
                    .room(id)
                    .ok_or("Use an existing room ID for the interior wall faces.")?;
                let ids = ids.unwrap_or_else(|| {
                    r.boundary
                        .iter()
                        .copied()
                        .filter(|&id| {
                            level
                                .wall(id)
                                .is_some_and(|w| !w.divider() && !w.fitted_front)
                        })
                        .collect()
                });
                (SurfacePart::Room(id), ids)
            }
            ("walls", None) => {
                return Err("Specify room to protect the opposite side and adjacent rooms.".into());
            }
            ("ceiling" | "floor" | "item", None) => (
                if target == "ceiling" {
                    SurfacePart::Ceiling
                } else {
                    SurfacePart::Main
                },
                ids.ok_or("Give room IDs for floors and ceilings or furniture IDs for items.")?,
            ),
            _ => return Err("Use floor, ceiling, item or walls. Only walls take room.".into()),
        };
        if !(1..=128).contains(&ids.len()) || ids.len() + edits.len() > 512 {
            return Err("Use 1–128 matching IDs per finish and up to 512 edits.".into());
        }
        let material: Covering = spec(entry, sources, samples, preview)?;
        for id in ids {
            let valid = match part {
                SurfacePart::Room(room) => {
                    level.room(room).is_some_and(|r| r.boundary.contains(&id))
                        && level
                            .wall(id)
                            .is_some_and(|w| !w.divider() && !w.fitted_front)
                }
                SurfacePart::Ceiling => level.room(id).is_some_and(|r| r.ceiling.is_some()),
                _ if target == "item" => level.item(id).is_some(),
                _ => level.room(id).is_some_and(|r| !r.floor_hidden),
            };
            if !valid {
                return Err(format!(
                    "ID {id} is not a matching {target} surface. Inspect the target first."
                ));
            }
            let edit = Command::Cover {
                id,
                part,
                material: Box::new(material.clone()),
            };
            if let Some(e) = edits
                .iter_mut()
                .find(|e| matches!(e,Command::Cover{id:old,part:p,..} if *old==id && *p==part))
            {
                *e = edit;
            } else {
                edits.push(edit);
            }
        }
    }
    Ok(edits)
}

/// Drop superseded material assignments only in an uninterrupted run of
/// product edits. Never rewrite a drawing prefix or an intervening operation
/// that could depend on an earlier material or change a target's identity.
pub(super) fn supersede(existing: &mut Vec<Command>, updates: &[Command]) {
    let suffix = existing
        .iter()
        .rposition(|c| !matches!(c, Command::Cover { .. } | Command::FitVanity { .. }))
        .map_or(0, |i| i + 1);
    let mut position = 0;
    existing.retain(|earlier| {
        let keep = position < suffix
            || !updates.iter().any(|update| match (earlier, update) {
                (
                    Command::Cover { id, part, .. },
                    Command::Cover {
                        id: other, part: p, ..
                    },
                ) => id == other && part == p,
                (Command::FitVanity { id, .. }, Command::FitVanity { id: other, .. }) => {
                    id == other
                }
                _ => false,
            });
        position += 1;
        keep
    });
}

/// Report final placement and physical dimensions from the validated draft,
/// including projections. The provider has no need for asset hashes or URLs.
pub(super) fn report(level: &Level, edits: &[Command]) -> Value {
    let mut entries = Vec::new();
    for edit in edits {
        match edit {
            Command::Cover { id, part, .. } => {
                if let Some(s) = level.surface_part(*id, *part) {
                    entries.push(json!({"id":id,"part":part,"material":inspect::surface(s)}));
                }
            }
            Command::FitVanity { id, spec } => {
                if let Some(i) = level.item(*id) {
                    let [panel, gap, drawer, foot] = spec.detail_sizes();
                    entries.push(json!({"id":id,"product":i.name,"basins":spec.basins,
                        "cabinet_mm":spec.cabinet_mm, "top_mm":spec.top_mm, "feet_mm":spec.feet_mm,
                        "panel_mm":panel, "service_gap_mm":gap, "drawer_depth_mm":drawer,
                        "bowl_mm":spec.bowl_opening(), "drawer_front_mm":spec.front_height(),
                        "foot_width_mm":foot, "rear_lip":spec.rear_lip, "provisional":spec.product.provisional,
                        "has_source":spec.product.source.is_some(),
                        "cabinet_rgb":spec.color,"sampled":spec.swatch.is_some(),
                        "drawers":spec.drawer_rows as usize * spec.drawer_columns,
                        "top_height_mm":i.elevation+f64::from(spec.feet_mm+spec.cabinet_mm[2]+spec.top_mm[2]),
                        "overall_with_handles_and_taps_mm":[i.width,i.depth,i.height],"back_edge_retained":true}));
                }
            }
            _ => {}
        }
        if entries.len() >= 32 {
            break;
        }
    }
    json!({"checked":entries,"total":edits.len(),"visual_match":"Sampled RGB and texture come from image pixels. Report unsampled colours and provisional products, dimensions and layout assumptions. Lighting and relief are simulated."})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::tools::tests::workspace;

    fn floor(id: Id) -> Value {
        json!({"target":"floor","ids":[id],"finish":"oak","color":[184,163,148],
            "product":"Greige plank","size_mm":[212,1239],"thickness_mm":5.5,"source_id":1})
    }

    #[test]
    fn revising_a_batch_replaces_only_the_same_room_faces() {
        let project = Project::example();
        let mut ws = workspace(&project);
        let r = &project.levels[0].rooms[0];
        let base = json!({"target":"walls","room":r.id,"product":"Plain",
            "finish":"tile","size_mm":[600,200],"color":[175,171,166]});
        let initial = ws
            .call("apply_finishes", &json!({"finishes":[base]}).to_string())
            .unwrap();
        let total = initial["edits"].as_u64().unwrap();
        assert!(total >= 2);
        let mut replacement = base.clone();
        replacement["ids"] = json!([r.boundary[0]]);
        replacement["product"] = json!("Decor");
        replacement["decor"] = json!(true);
        for _ in 0..2 {
            let result = ws
                .call(
                    "apply_finishes",
                    &json!({"finishes":[replacement]}).to_string(),
                )
                .unwrap();
            assert_eq!(result["edits"], total);
            assert_eq!(result["products"]["total"], 1);
            assert_eq!(
                result["products"]["checked"][0]["material"]["product"],
                "Decor"
            );
        }
        let draft = &ws.proposal.as_ref().unwrap().ready;
        assert_eq!(draft.commands.len(), total as usize);
        assert_eq!(project.preview(0, &draft.commands).unwrap(), draft.draft);
    }

    #[test]
    fn named_finishes_bind_sources_and_override_one_interior_face_in_any_order() {
        let project = Project::example();
        let mut ws = workspace(&project);
        let room = &project.levels[0].rooms[0];
        let id = room.id;
        let wall = room.boundary[0];
        let url = "https://example.org/catalogue/planks";
        ws.sources.push(Source {
            url: url.into(),
            title: "Catalogue".into(),
        });
        let batch = json!({"finishes":[
            {"target":"walls","room":id,"ids":[wall],"product":"Relief","provisional":true,
                "color":[175,175,175],"finish":"tile","size_mm":[600,300],"decor":true},
            floor(id),
            {"target":"walls","room":id,"product":"Plain","color":[185,185,185],"finish":"tile","size_mm":[600,300]}
        ]});
        let reply = ws.call("apply_finishes", &batch.to_string()).unwrap();
        let draft = &ws.proposal.as_ref().unwrap().ready;
        let coated = draft.draft.levels[0].room(id).unwrap();
        assert_eq!(reply["applied"], false);
        assert_eq!(reply["products"]["total"], coated.wall_finishes.len() + 1);
        assert_eq!(
            coated.surface.product.as_ref().unwrap().source.as_deref(),
            Some(url)
        );
        assert!(coated.wall_finishes.len() > 1);
        for (&w, s) in &coated.wall_finishes {
            assert_eq!(s.map(MapChannel::Normal).is_some(), w == wall);
            assert_eq!(
                s.product.as_ref().unwrap().name,
                if w == wall { "Relief" } else { "Plain" }
            );
        }
        assert_ne!(coated, room);
        assert_eq!(draft.draft.levels[0].walls, project.levels[0].walls);
        let inspection = ws
            .call("inspect_objects", &json!({"ids":[id]}).to_string())
            .unwrap();
        let surface = &inspection["entries"][0]["floor"];
        assert_eq!(surface["product"], "Greige plank");
        assert_eq!(surface["piece_mm"], json!([1239.0, 212.0]));
        assert_eq!(surface["has_source"], true);
        assert!(!inspection.to_string().contains(url));
        assert!(!reply.to_string().contains(url));
    }

    #[test]
    fn unsupported_targets_and_spoofed_references_cannot_bypass_preview() {
        let project = Project::example();
        let mut ws = workspace(&project);
        let room = &project.levels[0].rooms[0];
        let mut entry = floor(room.id);
        let args = |v: &Value| json!({"finishes":[v]}).to_string();
        assert!(
            ws.call("apply_finishes", &args(&entry))
                .unwrap_err()
                .contains("source ID")
        );
        entry.as_object_mut().unwrap().remove("source_id");
        ws.editable = false;
        assert!(ws.call("apply_finishes", &args(&entry)).is_err());
        ws.editable = true;
        ws.call("apply_finishes", &args(&entry)).unwrap();
        let preview = ws.proposal.as_ref().unwrap().ready.draft.clone();
        let mut raw = serde_json::to_value(&ws.proposal.as_ref().unwrap().ready.commands).unwrap();
        raw[0]["material"]["product"]["source"] = json!("https://example.org/unverified");
        assert!(
            ws.call("propose_edits", &json!({"commands":raw}).to_string())
                .is_err()
        );
        for obj in [
            json!({"ids":[room.boundary[0]]}),
            json!({"target":"walls"}),
            json!({"source":"https://example.org/unverified"}),
            json!({"ids":[]}),
            json!({"source_id":0}),
            json!({"target":"item"}),
            json!({"size_mm":[12,-1]}),
        ] {
            let mut bad = entry.clone();
            bad.as_object_mut()
                .unwrap()
                .extend(obj.as_object().unwrap().clone());
            assert!(ws.call("apply_finishes", &args(&bad)).is_err());
            assert_eq!(ws.proposal.as_ref().unwrap().ready.draft, preview);
            assert!(ws.rejected.is_some());
        }
    }

    #[test]
    fn vanity_reports_top_height_separately_from_fittings() {
        let mut p = Project::blank();
        let id = p.add_item(0, "twin-basin", pt(1000., 500.)).unwrap();
        let mut ws = workspace(&p);
        let request = json!({"id":id,"product":"Ash with drawers","color":[113,104,97],
            "finish":"oak","provisional":true,"cabinet_mm":[1200,460,640],
            "feet_mm":240,"top_mm":[1210,470,20],"basins":2,"drawer_rows":2});
        ws.editable = false;
        assert!(ws.call("fit_vanity", &request.to_string()).is_err());
        ws.editable = true;
        let reply = ws.call("fit_vanity", &request.to_string()).unwrap();
        let fitted = &reply["products"]["checked"][0];
        assert_eq!(fitted["id"], id);
        assert_eq!(fitted["top_height_mm"], 900.);
        assert_eq!(fitted["drawers"], 2);
        assert_eq!(fitted["basins"], 2);
        assert_eq!(reply["requires_user_approval"], true);
        assert!(
            fitted["overall_with_handles_and_taps_mm"][2]
                .as_f64()
                .unwrap()
                > 900.
        );
        let inspection = ws
            .call("inspect_objects", &json!({"ids":[id]}).to_string())
            .unwrap();
        assert_eq!(inspection["entries"][0]["assembled"], true);
        assert_eq!(inspection["entries"][0]["surface"]["provisional"], true);
        assert_eq!(p.levels[0].item(id).unwrap().kind, "twin-basin");
    }
}
