//! Repeatable, full-viewport walkthrough. Only enabled with --benchmark.
mod devices;
mod drm;
use super::*;
use serde_json::json;
use std::fs;
pub(super) struct Benchmark {
    started: Instant,
    last_frame: Option<u64>,
    previous: Instant,
    first_ms: f64,
    warmup: u32,
    times: Vec<f64>,
    target: usize,
}
fn rss_kib() -> Option<u64> {
    fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find(|line| line.starts_with("VmRSS:"))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}
fn cpu() -> String {
    fs::read_to_string("/proc/cpuinfo")
        .unwrap_or_default()
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.trim() == "model name").then(|| value.trim().to_owned())
        })
        .unwrap_or_default()
}
impl Editor {
    pub fn benchmark(mut self, start: Instant, frames: usize) -> Self {
        self.walker = pt(1950., 900.);
        self.heading = std::f32::consts::PI;
        self.look = -0.19;
        self.view = View::Walk;
        self.bench = Some(Benchmark {
            started: start,
            last_frame: None,
            previous: start,
            first_ms: 0.,
            warmup: 0,
            times: Vec::with_capacity(frames),
            target: frames,
        });
        self
    }
    pub(super) fn profile(&mut self, ctx: &egui::Context) {
        let Some(mut stats) = self.bench.take() else {
            return;
        };
        let now = Instant::now();
        self.viewport = ctx.content_rect();
        self.paint_model(&ctx.layer_painter(egui::LayerId::background()));
        // egui may rerun a layout pass. Count only complete frame intervals.
        let frame = ctx.cumulative_frame_nr();
        if stats.last_frame.replace(frame) == Some(frame) {
            self.bench = Some(stats);
            return;
        }
        let delta = now.duration_since(stats.previous);
        stats.previous = now;
        if stats.warmup == 0 {
            stats.first_ms = now.duration_since(stats.started).as_secs_f64() * 1000.
        }
        if stats.warmup < 20 || now.duration_since(stats.started).as_secs_f32() < 2. {
            stats.warmup += 1;
        } else {
            stats.times.push(delta.as_secs_f64() * 1000.);
            let t = stats.times.len() as f64 / stats.target as f64;
            let z = self.floor().bounds().1.y;
            let destination = pt(1950., 900. + (z - 1800.).min(11500.) * t);
            self.walker = self.scene.through_cuts().walk(
                self.floor(),
                self.walker,
                destination - self.walker,
            );
            self.heading = std::f32::consts::PI + 0.33 * (t * std::f64::consts::TAU).sin() as f32;
            if stats.times.len() == stats.target {
                stats.times.sort_by(f64::total_cmp);
                let n = stats.times.len();
                let mean = stats.times.iter().sum::<f64>() / n as f64;
                let percentile = |p: f64| stats.times[((n - 1) as f64 * p).round() as usize];
                let v = self.viewport.size() * self.scale;
                let memory = if self.software {
                    drm::Memory::default()
                } else {
                    drm::Memory::sample()
                };
                println!(
                    "{}",
                    json!({
                        "version":env!("CARGO_PKG_VERSION"),"display":self.display,
                        "drm_devices":devices::opened(),
                        "direct_window":self.window_pass,"vendor":self.driver_ids[0], "device":self.driver_ids[1],
                        "vsync_requested":!std::env::var("OH3D_VSYNC").is_ok_and(|s| s == "0"),
                        "cpu":cpu(),"adapter":self.adapter,"driver":self.driver,"device_type":self.device_type,"software":self.software,
                        "viewport":[v.x as u32,v.y as u32],"shadows":self.render_shadows(),"render_size":self.render_size(),"draft":self.speed,"direct_walk":self.fast_walk(),
                        "objects":self.floor().items.len(),"triangles":self.scene.triangles(),
                        "startup_to_ui_ms":stats.first_ms,"frames":n,"warmup_frames":stats.warmup,
                        "mean_fps":1000./mean,"slowest_fps":1000./percentile(1.),
                        "frames_over_33ms":stats.times.iter().filter(|v| **v > 1000./30.).count(),
                        "p99_frame_ms":percentile(0.99),"p95_frame_ms":percentile(0.95),"median_frame_ms":percentile(0.5),
                        "rss_kib":rss_kib(),"gpu_allocated_kib":memory.allocated_kib(),
                        "drm_allocated_kib":memory.allocated,"drm_resident_kib":memory.resident,
                        "distance_mm":(self.walker.y-900.).round() as i64,
                    })
                );
                self.exit = true;
                return;
            }
        }
        self.bench = Some(stats);
        ctx.request_repaint();
    }
}
