//! Only the pinned data file is accepted by the editor. Executables are
//! provided by the installation or an explicit local configuration.
use super::*;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;
use std::sync::atomic::AtomicU64;

const PACK_SHA256: &str = "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e";
const WRONG_PACK: &str = "Choose the original Qwen2.5 1.5B Instruct Q4_K_M GGUF file.";
const EXISTS: &str = "A local model already exists. The existing file was kept.";

fn executable(path: &Path) -> bool {
    path.is_absolute()
        && fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(target_arch = "x86_64")]
fn vector_cpu() -> bool {
    use std::is_x86_feature_detected as has;
    has!("avx2") && has!("avx") && has!("sse4.2") && has!("f16c") && has!("bmi2") && has!("fma")
}
#[cfg(not(target_arch = "x86_64"))]
fn vector_cpu() -> bool {
    false
}

fn packaged(app: &Path, vector: bool) -> Option<PathBuf> {
    let bin = app.parent()?;
    if bin.file_name()? != "bin" {
        return None;
    }
    let directory = bin.parent()?.join("libexec/open-home3d/assistant");
    let fast = directory.join("llama-completion-avx2");
    if vector && executable(&fast) {
        return Some(fast);
    }
    let base = directory.join("llama-completion");
    executable(&base).then_some(base)
}

impl LocalModel {
    pub const PACK_BYTES: u64 = 1_117_320_736;

    pub fn engine_path() -> Option<PathBuf> {
        if let Some(raw) = std::env::var_os("OH3D_LLM") {
            let path = PathBuf::from(raw);
            return executable(&path).then_some(path);
        }
        std::env::current_exe()
            .ok()
            .and_then(|path| packaged(&path, vector_cpu()))
            .or_else(|| {
                data_dir()
                    .map(|d| d.join("llama-completion"))
                    .filter(|f| executable(f))
            })
            .or_else(|| {
                std::env::var_os("PATH").and_then(|path| {
                    std::env::split_paths(&path)
                        .filter(|dir| dir.is_absolute())
                        .map(|dir| dir.join("llama-completion"))
                        .find(|f| executable(f))
                })
            })
    }

    pub fn model_path() -> Option<PathBuf> {
        std::env::var_os("OH3D_MODEL")
            .map(PathBuf::from)
            .or_else(|| data_dir().map(|d| d.join("model.gguf")))
            .filter(|p| p.is_absolute())
    }

    pub fn discover() -> Option<Self> {
        let model = Self::model_path().filter(|p| p.is_file())?;
        let engine = Self::engine_path()?;
        Some(Self { model, engine })
    }
    pub fn install_path() -> Result<PathBuf> {
        if std::env::var_os("OH3D_MODEL").is_some() {
            return Err("OH3D_MODEL is set. Check the configured model path.".into());
        }
        if Self::engine_path().is_none() {
            return Err(
                "Install a package with the local assistant runtime or install llama-completion."
                    .into(),
            );
        }
        Self::model_path().ok_or_else(|| "No local data directory is available.".into())
    }
    pub fn install_pack(src: &Path, progress: &AtomicU64, cancel: &AtomicBool) -> Result<()> {
        copy_verified(
            src,
            &Self::install_path()?,
            Self::PACK_BYTES,
            PACK_SHA256,
            progress,
            cancel,
        )
    }
}

fn copy_verified(
    source: &Path,
    dest: &Path,
    size: u64,
    digest: &str,
    progress: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<()> {
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            Err("Model installation stopped.".to_string())
        } else {
            Ok(())
        }
    };
    check()?;
    if dest.symlink_metadata().is_ok() {
        return Err(EXISTS.into());
    }
    let meta = source.metadata().map_err(storage::err)?;
    if !meta.is_file() || meta.len() != size {
        return Err(WRONG_PACK.into());
    }
    let mut input = File::open(source).map_err(storage::err)?.take(size + 1);
    let root = storage::parent(dest);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(root)
        .map_err(storage::err)?;
    let mut out = tempfile::NamedTempFile::new_in(root).map_err(storage::err)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 256 * 1024];
    let mut total = 0;
    loop {
        check()?;
        let count = input.read(&mut buf).map_err(storage::err)?;
        if count == 0 {
            break;
        }
        out.write_all(&buf[..count]).map_err(storage::err)?;
        hasher.update(&buf[..count]);
        total += count as u64;
        progress.store(total, Ordering::Relaxed);
    }
    if total != size || format!("{:x}", hasher.finalize()) != digest {
        return Err(WRONG_PACK.into());
    }
    out.as_file().sync_all().map_err(storage::err)?;
    check()?;
    out.persist_noclobber(dest).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            EXISTS.to_string()
        } else {
            storage::err(e.error)
        }
    })?;
    File::open(root)
        .and_then(|f| f.sync_all())
        .map_err(storage::err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_complete_verified_pack_is_published() {
        let dir = tempfile::tempdir().unwrap();
        let data = vec![42u8; 800000];
        let src = dir.path().join("this model.gguf");
        let dest = dir.path().join("private/model.gguf");
        fs::write(&src, &data).unwrap();
        let hash = format!("{:x}", Sha256::digest(&data));
        let progress = AtomicU64::new(0);
        let stop = AtomicBool::new(true);
        let apply =
            |digest: &str| copy_verified(&src, &dest, data.len() as u64, digest, &progress, &stop);
        assert!(apply(&hash).unwrap_err().contains("stopped"));
        stop.store(false, Ordering::Relaxed);
        assert!(apply("wrong").is_err());
        assert_eq!(fs::read_dir(dest.parent().unwrap()).unwrap().count(), 0);
        apply(&hash).unwrap();
        assert_eq!(progress.load(Ordering::Relaxed), data.len() as u64);
        assert_eq!(dest.metadata().unwrap().permissions().mode() & 0o077, 0);
        fs::write(&dest, b"keep me").unwrap();
        assert_eq!(apply(&hash).unwrap_err(), EXISTS);
        assert_eq!(fs::read(&dest).unwrap(), b"keep me");
    }
    #[test]
    fn the_packaged_runner_uses_only_supported_instruction_sets() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("bin/open-home3d");
        let base = dir
            .path()
            .join("libexec/open-home3d/assistant/llama-completion");
        let fast = base.with_file_name("llama-completion-avx2");
        fs::create_dir_all(base.parent().unwrap()).unwrap();
        for path in [&base, &fast] {
            fs::write(path, []).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert_eq!(packaged(&exe, false).unwrap(), base);
        assert_eq!(packaged(&exe, true).unwrap(), fast);
        fs::set_permissions(&fast, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(packaged(&exe, true).unwrap(), base);
        assert!(packaged(&dir.path().join("home/open-home3d"), true).is_none());
    }
}
