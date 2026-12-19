//! OpenGL drivers sometimes identify discrete devices only as "Other".
//! Keep per-process kernel evidence alongside the API's own adapter report.
//! Never infer the active device from an unused GPU installed in the machine.
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Ord, PartialOrd, PartialEq, Eq, serde::Serialize)]
pub(super) struct Device {
    node: String,
    vendor: u32,
    device: u32,
    driver: String,
}

fn number(path: PathBuf) -> Option<u32> {
    let value = fs::read_to_string(path).ok()?;
    u32::from_str_radix(value.trim().trim_start_matches("0x"), 16).ok()
}

fn card(node: &Path, sys: &Path) -> Option<Device> {
    let name = node.strip_prefix("/dev/dri").ok()?.to_str()?;
    let suffix = name
        .strip_prefix("renderD")
        .or_else(|| name.strip_prefix("card"))?;
    suffix.parse::<u32>().ok()?;
    let dev = sys.join(name).join("device");
    Some(Device {
        node: name.to_owned(),
        vendor: number(dev.join("vendor"))?,
        device: number(dev.join("device"))?,
        driver: fs::read_link(dev.join("driver"))
            .ok()?
            .file_name()?
            .to_str()?
            .to_owned(),
    })
}

pub(super) fn opened() -> BTreeSet<Device> {
    let Ok(files) = fs::read_dir("/proc/self/fd") else {
        return BTreeSet::new();
    };
    let paths = files
        .flatten()
        .filter_map(|entry| fs::read_link(entry.path()).ok())
        .filter(|p| p.starts_with("/dev/dri"))
        .collect::<BTreeSet<_>>();
    paths
        .iter()
        .filter_map(|node| card(node, Path::new("/sys/class/drm")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_gpu_nodes_with_vendor_device_and_bound_driver_are_evidence() {
        let temp = tempfile::tempdir().unwrap();
        let sys = temp.path();
        let path = sys.join("renderD130/device");
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("vendor"), "0x1002\n").unwrap();
        fs::write(path.join("device"), "0x73bf\n").unwrap();
        let node = Path::new("/dev/dri/renderD130");
        assert!(card(node, sys).is_none());
        std::os::unix::fs::symlink("/sys/bus/pci/drivers/amdgpu", path.join("driver")).unwrap();
        let info = card(node, sys).unwrap();
        assert_eq!((info.vendor, info.device), (0x1002, 0x73bf));
        assert_eq!(info.driver, "amdgpu");
        assert!(card(Path::new("/tmp/renderD130"), sys).is_none());
        assert!(card(Path::new("/dev/dri/renderD130/device"), sys).is_none());
    }
}
