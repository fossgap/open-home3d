use std::{env, io, path::PathBuf, process::Command};

fn main() {
    if env::var_os("CARGO_FEATURE_GLES").is_none()
        || env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux")
        || env::var_os("HOST") != env::var_os("TARGET")
    {
        return;
    }
    println!("cargo:rerun-if-changed=scripts/nvidia_wayland.py");
    println!("cargo:rerun-if-changed=vendor/egl-wayland2");
    for var in ["CC", "CFLAGS", "CPPFLAGS", "LDFLAGS", "PKG_CONFIG_PATH"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let result = Command::new("python3")
        .arg("scripts/nvidia_wayland.py")
        .arg(&out)
        .status();
    match result {
        Ok(status) if status.success() => {
            // Cargo puts the executable and build/ under the same profile.
            // Packaged builds use their own libexec directory instead.
            let build = out.parent().unwrap().file_name().unwrap().to_string_lossy();
            println!("cargo:rustc-env=OH3D_EGL_BUILD_DIR=build/{build}/out");
            return;
        }
        Ok(status) if status.code() == Some(77) => (),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        other => panic!("Failed to build the private Wayland EGL provider: {other:?}"),
    }
    println!(
        "cargo:warning=Skipping the optional Wayland EGL offload fallback. See docs/linux.md for build dependencies."
    );
}
