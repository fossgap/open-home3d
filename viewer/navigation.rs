//! Shared collision table for offline walkthroughs. Units are metres.
//! Build with scripts/build-viewer.sh. No imports, host calls or allocation.
#![no_std]

const MAX: usize = 65536;
static mut BARRIERS: [[f32; 6]; MAX] = [[0.; 6]; MAX];

#[panic_handler]
fn abort(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

#[unsafe(no_mangle)]
pub extern "C" fn barriers() -> *mut f32 {
    (&raw mut BARRIERS).cast()
}

/// Bounds are oriented boxes. A rounded 16 cm body can pass through doors
/// and slides along solid edges. Each step from the host is at most 6 cm.
#[unsafe(no_mangle)]
pub extern "C" fn clear(x: f32, z: f32, radius: f32, count: usize) -> bool {
    if count > MAX || !x.is_finite() || !z.is_finite() {
        return false;
    }
    for i in 0..count {
        // Only the single-threaded loader writes to the region, before navigation starts.
        let [cx, cz, c, s, w, d] = unsafe { BARRIERS[i] };
        let (dx, dz) = (x - cx, z - cz);
        let u = ((dx * c + dz * s).abs() - w).max(0.);
        let v = ((dz * c - dx * s).abs() - d).max(0.);
        if u * u + v * v < radius * radius {
            return false;
        }
    }
    true
}
