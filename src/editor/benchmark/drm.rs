//! Linux per-client accounting, described at https://docs.kernel.org/gpu/drm-usage-stats.html.
//! Deduplicate repeated file descriptors and keep resident and allocated memory separate.
use std::collections::{BTreeMap, HashSet};
use std::fs;

#[derive(Default, Debug, PartialEq)]
pub(super) struct Memory {
    pub allocated: BTreeMap<String, u64>,
    pub resident: BTreeMap<String, u64>,
}
impl Memory {
    pub fn allocated_kib(&self) -> Option<u64> {
        (!self.allocated.is_empty()).then(|| self.allocated.values().sum())
    }
    pub fn sample() -> Self {
        let Ok(entries) = fs::read_dir("/proc/self/fdinfo") else {
            return Self::default();
        };
        Self::collect(
            entries
                .flatten()
                .filter_map(|file| fs::read_to_string(file.path()).ok()),
        )
    }
    fn collect(files: impl Iterator<Item = String>) -> Self {
        let mut memory = Self::default();
        let mut clients = HashSet::new();
        for file in files {
            let fields: BTreeMap<_, _> = file
                .lines()
                .filter_map(|l| l.split_once(':'))
                .map(|(k, v)| (k, v.trim()))
                .collect();
            let (Some(driver), Some(id)) = (fields.get("drm-driver"), fields.get("drm-client-id"))
            else {
                continue;
            };
            if !clients.insert((
                driver.to_string(),
                fields.get("drm-pdev").copied().unwrap_or("").to_string(),
                id.to_string(),
            )) {
                continue;
            }
            for (&key, &value) in &fields {
                let (region, target) = if let Some(space) = key.strip_prefix("drm-total-") {
                    if space.starts_with("cycles-") {
                        continue;
                    }
                    (space, &mut memory.allocated)
                } else if let Some(space) = key.strip_prefix("drm-resident-") {
                    (space, &mut memory.resident)
                } else if let Some(space) = key.strip_prefix("drm-memory-") {
                    if fields.contains_key(format!("drm-resident-{space}").as_str()) {
                        continue;
                    }
                    (space, &mut memory.resident)
                } else {
                    continue;
                };
                let mut words = value.split_ascii_whitespace();
                let Some(n) = words.next().and_then(|v| v.parse::<u64>().ok()) else {
                    continue;
                };
                let kib = match words.next() {
                    Some("KiB") => n,
                    Some("MiB") => n.saturating_mul(1024),
                    None | Some("B") => n.div_ceil(1024),
                    _ => continue,
                };
                *target.entry(region.to_owned()).or_default() += kib;
            }
        }
        memory
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_keeps_missing_counters_unknown_and_counts_each_client_once() {
        let duplicate = "drm-driver: amdgpu\ndrm-client-id: 5\ndrm-memory-vram: 3 MiB\ndrm-resident-vram: 3072 KiB\ndrm-total-vram: 5 MiB\ndrm-total-cycles-gfx: 3680";
        let other = "drm-driver: xe\ndrm-client-id: 5\ndrm-total-system: 4096";
        assert_eq!(Memory::default().allocated_kib(), None);
        let sample = Memory::collect([duplicate, duplicate, other].into_iter().map(str::to_owned));
        assert_eq!(sample.allocated_kib(), Some(5124));
        assert_eq!(sample.resident["vram"], 3072);
    }
}
