//! Named source-space group transforms. Both the original and a copy with
//! a different pose share the raw OBJ. Apply before fitting the bounding box.
use glam::Mat4;
use std::collections::BTreeMap;

pub(super) type Poses = BTreeMap<String, [f32; 12]>;

pub(super) fn group(table: &Poses, name: &str) -> Option<Mat4> {
    if table.is_empty() || name.len() > 512 {
        return None;
    }
    let read = |key: &str| {
        let &[a, b, c, x, d, e, f, y, g, h, i, z] = table.get(key)?;
        Some(Mat4::from_cols_array(&[
            a, d, g, 0., b, e, h, 0., c, f, i, 0., x, y, z, 1.,
        ]))
    };
    let Some(suffix) = name.strip_prefix("sweethome3d_") else {
        return read(name);
    };
    if let Some(part) = suffix.strip_prefix("mannequin_") {
        let mut pose = Mat4::IDENTITY;
        for joint in skeleton(part) {
            if let Some(matrix) = read(&format!("sweethome3d_mannequin_{joint}")) {
                pose *= matrix;
            }
        }
        return Some(pose);
    }
    for kind in [
        "opening_on_",
        "window_pane_on_",
        "window_mirror_on_",
        "arm_on_",
    ] {
        if let Some(component) = suffix.strip_prefix(kind) {
            let (axis, id) = component.split_once('_')?;
            let index = id.split('_').next()?.parse::<u16>().ok()?;
            return read(&format!("sweethome3d_{axis}_{index}"));
        }
    }
    // Hinge and rail markers designate stationary pivots.
    None
}

fn skeleton(name: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut top = || paths.push("abdomen_chest".to_owned());
    if name.starts_with("head") {
        top();
        paths.push("neck".to_owned())
    } else if name.starts_with("chest") || name.starts_with("neck") {
        top();
    } else if name.starts_with("pelvis") {
        paths.push("abdomen_pelvis".to_owned())
    } else if let Some((side, part)) = name.split_once('_') {
        let arm = ["shoulder", "arm", "elbow", "forearm", "wrist", "hand"];
        let leg = ["hip", "thigh", "knee", "leg", "ankle", "foot"];
        for (root, bones) in [("abdomen_chest", arm), ("abdomen_pelvis", leg)] {
            if let Some(index) = bones
                .iter()
                .position(|b| part.split('_').next() == Some(*b))
            {
                paths.push(root.to_owned());
                for n in (0..index).step_by(2) {
                    paths.push(format!("{side}_{}", bones[n]));
                }
                break;
            }
        }
    }
    paths
}
