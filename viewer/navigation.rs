//! Shared collision table for offline walkthroughs. Units are metres.
//! Build with scripts/build-viewer.sh. No imports, host calls or allocation.
#![no_std]

#[path = "../crates/home/src/footprint/contact.rs"]
mod contact;
#[path = "../crates/home/src/stairs/step.rs"]
mod step;

const TRACE_MAX: usize = 132;
static mut TRACK: [[f64; 3]; TRACE_MAX] = [[0.; 3]; TRACE_MAX];

#[unsafe(no_mangle)]
pub extern "C" fn track() -> *mut f64 {
    (&raw mut TRACK).cast()
}

/// The single-threaded viewer loads the current trace immediately before
/// querying it. This module has no imports and cannot re-enter the host.
fn trace(width: f64, count: f64) -> step::Trace<'static> {
    let points = unsafe {
        core::slice::from_raw_parts(
            (&raw const TRACK).cast::<[f64; 3]>(),
            (count as usize).min(TRACE_MAX),
        )
    };
    step::Trace { points, width }
}

const MAX: usize = 65536;
static mut BARRIERS: [[f32; 6]; MAX] = [[0.; 6]; MAX];
static mut TOPS: [[f32; 2]; MAX] = [[0.; 2]; MAX];

#[unsafe(no_mangle)]
pub extern "C" fn tops() -> *mut f32 {
    (&raw mut TOPS).cast()
}

#[panic_handler]
fn abort(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

#[unsafe(no_mangle)]
pub extern "C" fn barriers() -> *mut f32 {
    (&raw mut BARRIERS).cast()
}

/// Bounds are oriented boxes or ellipses (negative half-width). A 16 cm body passes through doors
/// and slides along solid edges. Each step from the host is at most 6 cm.
#[unsafe(no_mangle)]
pub extern "C" fn clear(
    x: f32,
    z: f32,
    radius: f32,
    count: usize,
    traced: bool,
    feet: f32,
    beneath: bool,
) -> bool {
    if count > MAX || !x.is_finite() || !z.is_finite() {
        return false;
    }
    let mut hole = contact::Void::default();
    for i in 0..count {
        // Only the single-threaded loader writes to the region, before navigation starts.
        let [cx, cz, c, s, w, d] = unsafe { BARRIERS[i] };
        let [base, top] = unsafe { TOPS[i] };
        // Measured stair supports stop visitors standing downstairs.
        // Generated flights use their own entrance gates, so their low
        // supports apply only while crossing under the high end.
        if base == -2. || base == -3. {
            if (base == -2. && traced) || (base == -3. && !beneath) {
                continue;
            }
        } else if base < 0. {
            if traced && feet > 0. && top < feet + 0.20 {
                continue;
            }
        } else if top > 0. && (base >= feet + 1.85 || top < feet + 0.065) {
            continue;
        }
        if d == -2. && traced {
            continue;
        }
        if d < 0. {
            hole.edge(
                [x as f64, z as f64],
                [cx as f64, cz as f64],
                [c as f64, s as f64],
                radius as f64,
            );
            if w > 0. {
                if hole.blocks() {
                    return false;
                }
                hole = contact::Void::default();
            }
            continue;
        }
        let (dx, dz) = (x - cx, z - cz);
        if w < 0. {
            if contact::ellipse(
                (dx * c + dz * s) as f64,
                (dz * c - dx * s) as f64,
                -w as f64,
                d as f64,
                radius as f64,
            ) {
                return false;
            }
            continue;
        }
        let u = ((dx * c + dz * s).abs() - w).max(0.);
        let v = ((dz * c - dx * s).abs() - d).max(0.);
        if u * u + v * v < radius * radius {
            return false;
        }
    }
    true
}

/// Identical side clearance and landing rules to the native editor.
#[unsafe(no_mangle)]
pub extern "C" fn landing(
    x0: f64,
    z0: f64,
    x1: f64,
    z1: f64,
    w: f64,
    d: f64,
    turn: i32,
    width: f64,
    rest: f64,
    upper: bool,
    underpass: bool,
) -> i32 {
    if turn == 4 {
        return trace(width, rest).landing([x0, z0], [x1, z1], upper) as i32;
    }
    step::Profile {
        w,
        d,
        turn,
        width,
        rest,
    }
    .landing([x0, z0], [x1, z1], upper, underpass) as i32
}
/// Return the fraction of total rise at this point, or -1 outside the opening.
#[unsafe(no_mangle)]
pub extern "C" fn progress(
    x: f64,
    z: f64,
    w: f64,
    d: f64,
    turn: i32,
    width: f64,
    rest: f64,
) -> f64 {
    if turn == 4 {
        return trace(width, rest).progress([x, z]);
    }
    step::Profile {
        w,
        d,
        turn,
        width,
        rest,
    }
    .progress([x, z])
}
