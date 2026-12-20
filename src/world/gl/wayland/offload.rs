//! Test an explicitly requested NVIDIA PRIME offload before opening a project.
//! A failed dma-buf import disconnects the Wayland client. Keep each trial in
//! its own process and use an unassigned surface so no test window is visible.
use std::{
    env, fs, io,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tempfile::TempDir;
use wayland_client::Connection;

pub(crate) const PROBE: &str = "--probe-wayland-gl";
const LIBRARY: &str = "liboh3d-egl-wayland.so.1";
const PLATFORMS: &str = "__EGL_EXTERNAL_PLATFORM_CONFIG_DIRS";

pub(crate) fn present() -> Result<(), String> {
    let connection = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let window = super::probe(connection.clone(), connection.backend())?;
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::GL,
        ..Default::default()
    });
    let surface = instance.create_surface(window).map_err(|e| e.to_string())?;
    let adapter = bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        compatible_surface: Some(&surface),
        ..Default::default()
    }))
    .map_err(|e| e.to_string())?;
    let config = surface
        .get_default_config(&adapter, 64, 64)
        .ok_or("No EGL window configuration")?;
    let (device, queue) = bevy::tasks::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_defaults(),
        ..Default::default()
    }))
    .map_err(|e| e.to_string())?;
    surface.configure(&device, &config);
    let frame = surface.get_current_texture().map_err(|e| e.to_string())?;
    queue.submit([]);
    frame.present();
    connection.roundtrip().map_err(|e| e.to_string())?;
    Ok(())
}

fn runtime_platforms() -> String {
    // Freedesktop Platform sets this for all applications.
    format!(
        "/etc/egl/egl_external_platform.d:/usr/lib/{}-linux-gnu/GL/egl/egl_external_platform.d:/usr/share/egl/egl_external_platform.d",
        env::consts::ARCH
    )
}

fn requested(get: impl Fn(&str) -> Option<String>) -> bool {
    let Some(backend) = get("WGPU_BACKEND") else {
        return false;
    };
    if wgpu::Backends::from_comma_list(&backend) != wgpu::Backends::GL
        || get("WAYLAND_DISPLAY").is_none_or(|v| v.is_empty())
        || get("WINIT_UNIX_BACKEND").as_deref() == Some("x11")
        || get("__NV_PRIME_RENDER_OFFLOAD").as_deref() != Some("1")
    {
        return false;
    }
    if let Some(dirs) = get(PLATFORMS)
        && (get("FLATPAK_ID").is_none() || dirs != runtime_platforms())
    {
        return false;
    }
    // A pre-opened Wayland socket belongs to the editor, never a probe.
    ![
        "WAYLAND_SOCKET",
        "__EGL_EXTERNAL_PLATFORM_CONFIG_FILENAMES",
        "LIBGL_ALWAYS_SOFTWARE",
        "WGPU_FORCE_FALLBACK_ADAPTER",
        "DRI_PRIME",
        "MESA_LOADER_DRIVER_OVERRIDE",
    ]
    .iter()
    .any(|key| get(key).is_some())
}

fn works(exe: &Path, platforms: Option<&Path>) -> io::Result<bool> {
    let mut command = Command::new(exe);
    if let Some(dir) = platforms {
        command.env(PLATFORMS, dir);
    }
    let mut child = command
        .arg(PROBE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.success());
        }
        if start.elapsed() > Duration::from_secs(3) {
            let _ = child.kill();
            child.wait()?;
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn manifest(library: &Path) -> io::Result<TempDir> {
    // The loader resolves a relative name via the system linker, not the
    // directory containing the manifest. Use only our own installed library.
    let dir = tempfile::Builder::new().prefix("oh3d-egl-").tempdir()?;
    let json = serde_json::json!({
        "file_format_version": "1.0.0",
        "ICD": { "library_path": library.to_str().ok_or(io::ErrorKind::InvalidData)? }
    });
    fs::write(dir.path().join("09_openhome3d.json"), json.to_string())?;
    Ok(dir)
}

fn fallback(
    library: &Path,
    mut test: impl FnMut(Option<&Path>) -> io::Result<bool>,
) -> io::Result<Option<TempDir>> {
    if !library.is_file() || test(None)? {
        return Ok(None);
    }
    let dir = manifest(library)?;
    Ok(test(Some(dir.path()))?.then_some(dir))
}

/// # Safety
/// Call once on the main thread, before creating any other thread.
pub(crate) unsafe fn prepare() -> Option<TempDir> {
    if !requested(|k| env::var_os(k).map(|s| s.to_string_lossy().into_owned())) {
        return None;
    }
    let exe = env::current_exe().ok()?;
    let bin = exe.parent()?;
    let dir = if bin.ends_with("bin") {
        bin.parent()?.join("libexec/open-home3d")
    } else {
        bin.join(option_env!("OH3D_EGL_BUILD_DIR")?)
    };
    let config = fallback(&dir.join(LIBRARY), |path| works(&exe, path))
        .inspect_err(|e| eprintln!("Could not test Wayland EGL offload: {e}"))
        .ok()??;
    eprintln!("Using the bundled Wayland EGL platform after the system offload test failed.");
    // SAFETY: the caller guarantees single-threaded startup. The two
    // subprocesses have exited. Leave GPU and driver selection unchanged.
    unsafe { env::set_var(PLATFORMS, config.path()) };
    Some(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn normal_launches_and_explicit_driver_overrides_skip_the_probe() {
        let mut env = BTreeMap::from([("WGPU_BACKEND", "gl"), ("WAYLAND_DISPLAY", "wayland-0")]);
        let check =
            |env: &BTreeMap<&str, &str>| requested(|key| env.get(key).map(|s| s.to_string()));
        assert!(!check(&env));
        env.insert("__NV_PRIME_RENDER_OFFLOAD", "1");
        assert!(check(&env));
        for (k, v) in [
            ("WGPU_BACKEND", "vulkan"),
            ("WGPU_BACKEND", "vulkan,gl"),
            ("WAYLAND_DISPLAY", ""),
            ("WAYLAND_SOCKET", "3"),
            ("WINIT_UNIX_BACKEND", "x11"),
            ("__NV_PRIME_RENDER_OFFLOAD", "0"),
            ("LIBGL_ALWAYS_SOFTWARE", "1"),
            (
                "__EGL_EXTERNAL_PLATFORM_CONFIG_FILENAMES",
                "/custom/platform.json",
            ),
            (PLATFORMS, "/custom/platforms"),
            ("DRI_PRIME", "1"),
            ("WGPU_FORCE_FALLBACK_ADAPTER", "1"),
        ] {
            let mut custom = env.clone();
            custom.insert(k, v);
            assert!(!check(&custom), "{k}");
        }
        let defaults = runtime_platforms();
        env.insert(PLATFORMS, &defaults);
        assert!(!check(&env));
        env.insert("FLATPAK_ID", "test.app");
        assert!(check(&env));
        env.insert(PLATFORMS, "/custom");
        assert!(!check(&env));
    }

    #[test]
    fn only_a_successful_alternative_can_replace_a_failed_platform() {
        let root = tempfile::tempdir().unwrap();
        let lib = root.path().join("quoted \"library\".so");
        assert!(
            fallback(&lib, |_| panic!("missing library"))
                .unwrap()
                .is_none()
        );
        fs::write(&lib, []).unwrap();
        let system = fallback(&lib, |path| {
            assert!(path.is_none(), "must stop after a successful system probe");
            Ok(true)
        })
        .unwrap();
        assert!(system.is_none());
        assert!(fallback(&lib, |_| Ok(false)).unwrap().is_none());
        assert!(fallback(&lib, |_| Err(io::ErrorKind::PermissionDenied.into())).is_err());
        let config = fallback(&lib, |path| Ok(path.is_some())).unwrap().unwrap();
        let file = config.path().join("09_openhome3d.json");
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(json["ICD"]["library_path"], lib.to_str().unwrap());
        drop(config);
        assert!(!file.exists());
    }
}
