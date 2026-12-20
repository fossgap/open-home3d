//! Files are read in memory with explicit expansion budgets. ZIP names never become disk paths.
use crate::*;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};
pub const PROJECT_LIMIT: usize = 256 * 1024 * 1024;
pub const ASSET_LIMIT: usize = 48 * 1024 * 1024;
pub const JSON_LIMIT: usize = 16 * 1024 * 1024;
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn fingerprint(project: &Project) -> Result<String> {
    Ok(digest(&serde_json::to_vec(project).map_err(err)?))
}
pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}
pub fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}
/// UTC wall clock for file metadata and the recovery list.
pub fn utc_timestamp(time: std::time::SystemTime) -> Option<String> {
    let s = time.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let mut days = s / 86400;
    let mut date = Sun {
        year: 1970,
        ..Sun::default()
    };
    while days >= date.days() as u64 {
        if date.year >= 9999 {
            return None;
        }
        days -= date.days() as u64;
        date.year += 1;
    }
    date.day = days as u16 + 1;
    let (month, day) = date.date();
    Some(format!(
        "{}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        date.year,
        s / 3600 % 24,
        s / 60 % 60,
        s % 60
    ))
}

pub fn read_bytes(path: &Path, max: usize) -> Result<Vec<u8>> {
    let file = File::open(path).map_err(|e| format!("{} · {e}", path.display()))?;
    if !file.metadata().map_err(err)?.is_file() {
        return Err("Expected a regular file".into());
    }
    bounded(file, max)
}
pub fn bounded(reader: impl Read, max: usize) -> Result<Vec<u8>> {
    let mut data = vec![];
    reader
        .take(max as u64 + 1)
        .read_to_end(&mut data)
        .map_err(err)?;
    if data.len() > max {
        Err(format!("Input exceeds {} MiB", max / 1024 / 1024))
    } else {
        Ok(data)
    }
}
pub fn member<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str, max: usize) -> Result<Vec<u8>> {
    let file = zip
        .by_name(name)
        .map_err(|e| format!("Missing or unreadable {name}. {e}"))?;
    if file.size() > max as u64 {
        return Err(format!("Member {name} is too large"));
    }
    bounded(file, max)
}
impl Project {
    pub fn asset(
        &mut self,
        bytes: Vec<u8>,
        name: String,
        media: &str,
        credit: &str,
        license: &str,
    ) -> Result<String> {
        if bytes.is_empty() || bytes.len() > ASSET_LIMIT {
            return Err("Asset must be between 1 byte and 48 MiB".into());
        }
        let hash = digest(&bytes);
        if !self.assets.contains_key(&hash)
            && (self.assets.len() >= 4096
                || bytes.len() + self.assets.values().map(|a| a.bytes.len()).sum::<usize>()
                    > PROJECT_LIMIT)
        {
            return Err("The project asset budget is 4,096 files and 256 MiB".into());
        }
        self.assets.entry(hash.clone()).or_insert_with(|| Asset {
            source: name.clone(),
            name,
            media: media.into(),
            credit: credit.into(),
            license: license.into(),
            bytes: Arc::new(bytes),
        });
        Ok(hash)
    }
}
const TOO_LARGE: &str =
    "The project is too large to save. Remove unused files or split the design into smaller homes.";

struct Manifest<'a> {
    space: usize,
    output: Option<&'a mut Vec<u8>>,
}
impl Write for Manifest<'_> {
    fn write(&mut self, chunk: &[u8]) -> std::io::Result<usize> {
        self.space = self
            .space
            .checked_sub(chunk.len())
            .ok_or_else(|| std::io::Error::other(TOO_LARGE))?;
        if let Some(output) = &mut self.output {
            output.extend_from_slice(chunk);
        }
        Ok(chunk.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn space_for_manifest(project: &Project) -> usize {
    let binary = project
        .assets
        .values()
        .map(|a| a.bytes.len())
        .sum::<usize>();
    PROJECT_LIMIT.saturating_sub(binary).min(JSON_LIMIT)
}
fn manifest(project: &Project, output: Option<&mut Vec<u8>>) -> Result<usize> {
    let space = space_for_manifest(project);
    let mut budget = Manifest { space, output };
    serde_json::to_writer(&mut budget, project).map_err(err)?;
    Ok(space - budget.space)
}

/// Keep the editor and accepted proposals inside the loader's expansion
/// budget. This counts compact UTF-8 bytes without allocating a second copy.
pub(crate) fn check_space(project: &Project) -> Result<()> {
    manifest(project, None).map(|_| ())
}

pub(crate) fn encoded_len<T: serde::Serialize + ?Sized>(value: &T) -> usize {
    let mut budget = Manifest {
        space: JSON_LIMIT,
        output: None,
    };
    if serde_json::to_writer(&mut budget, value).is_err() {
        return JSON_LIMIT + 1;
    }
    JSON_LIMIT - budget.space
}

/// Use a conservative bound from undo records. Near a limit, count the
/// actual bytes so a valid project can always be accepted.
pub(crate) fn checked_bound(project: &Project, upper: usize) -> Result<usize> {
    if upper <= space_for_manifest(project) {
        Ok(upper)
    } else {
        manifest(project, None)
    }
}

fn encode<W: Write + Seek>(p: &Project, out: W) -> Result<()> {
    p.validate()?;
    let mut json = Vec::new();
    manifest(p, Some(&mut json))?;
    let mut zip = ZipWriter::new(out);
    zip.start_file(
        "project.json",
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
    )
    .map_err(err)?;
    zip.write_all(&json).map_err(err)?;
    let mut size = json.len();
    for (key, asset) in &p.assets {
        size += asset.bytes.len();
        if key != &digest(&asset.bytes)
            || asset.bytes.is_empty()
            || asset.bytes.len() > ASSET_LIMIT
            || size > PROJECT_LIMIT
        {
            return Err(format!("Invalid or oversized asset {}", asset.name));
        }
        zip.start_file(
            format!("assets/{key}"),
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .map_err(err)?;
        zip.write_all(&asset.bytes).map_err(err)?;
    }
    zip.finish().map_err(err)?;
    Ok(())
}
pub fn bytes(project: &Project) -> Result<Vec<u8>> {
    let mut data = Cursor::new(Vec::new());
    encode(project, &mut data)?;
    Ok(data.into_inner())
}
pub fn decode<R: Read + Seek>(input: R) -> Result<Project> {
    let mut zip =
        ZipArchive::new(input).map_err(|e| format!("Cannot open project archive. {e}"))?;
    if zip.len() > 4097 {
        return Err("Too many archive members".into());
    }
    let raw = member(&mut zip, "project.json", JSON_LIMIT)?;
    #[derive(serde::Deserialize)]
    struct Header {
        version: u32,
    }
    let header = serde_json::from_slice::<Header>(&raw).map_err(err)?;
    let mut p: Project = match header.version {
        0 => {
            // Early test archives predated units and the daylight settings.
            let mut value: serde_json::Value = serde_json::from_slice(&raw).map_err(err)?;
            if value.get("imperial").is_none() {
                value["imperial"] = false.into();
            }
            if value.get("sun").is_none() {
                value["sun"] = serde_json::to_value(Sun::default()).map_err(err)?;
            }
            serde_json::from_value(value).map_err(err)?
        }
        // Version 1 defaults all added fields. Decode directly into the
        // typed model, leaving the full JSON tree out of memory.
        1 | FORMAT => serde_json::from_slice(&raw).map_err(err)?,
        _ => return Err("Unsupported project version. Keep the original file.".into()),
    };
    p.version = FORMAT;
    let mut remaining = PROJECT_LIMIT - raw.len();
    for (key, asset) in &mut p.assets {
        if key.len() != 64 || !key.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("Invalid asset reference".into());
        }
        let data = member(
            &mut zip,
            &format!("assets/{key}"),
            remaining.min(ASSET_LIMIT),
        )?;
        if data.is_empty() || digest(&data) != *key {
            return Err(format!("Asset checksum mismatch for {}", asset.name));
        }
        remaining -= data.len();
        asset.bytes = Arc::new(data);
    }
    p.validate()?;
    if p.sun.horizon.asset().is_some() {
        scene::environment(&p)?;
    }
    Ok(p)
}
pub fn load(path: &Path) -> Result<Project> {
    let f = File::open(path).map_err(|e| format!("Could not open {}. {e}", path.display()))?;
    load_open(&f)
}

fn load_open(f: &File) -> Result<Project> {
    let meta = f.metadata().map_err(err)?;
    if !meta.is_file() || meta.len() > PROJECT_LIMIT as u64 + 1024 * 1024 {
        return Err("Expected a project file of at most 257 MiB".into());
    }
    decode(f)
}
/// The temporary file is on the destination filesystem. No truncate of the original path.
fn publish(
    path: &Path,
    write: impl FnOnce(&mut File) -> Result<()>,
    check: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    publish_mode(path, write, check, true)
}
fn publish_mode(
    path: &Path,
    write: impl FnOnce(&mut File) -> Result<()>,
    check: impl FnOnce(&Path) -> Result<()>,
    replace: bool,
) -> Result<()> {
    let dir = parent(path);
    let mut temp = tempfile::Builder::new()
        .prefix(".open-home3d-")
        .tempfile_in(dir)
        .map_err(err)?;
    write(temp.as_file_mut())?;
    temp.as_file_mut().flush().map_err(err)?;
    temp.as_file().sync_all().map_err(err)?;
    check(temp.path())?;
    finish_output(temp, path, replace)
}

/// Check the overwrite policy at the instant a complete, synced file is installed.
/// A second exporter can take a name after the user chose it, even minutes later.
pub(crate) fn finish_output(
    temp: tempfile::NamedTempFile,
    path: &Path,
    replace: bool,
) -> Result<()> {
    if replace {
        temp.persist(path)
    } else {
        temp.persist_noclobber(path)
    }
    .map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            format!(
                "{} already exists. Choose a new name or confirm replacement.",
                path.display()
            )
        } else {
            err(e)
        }
    })?;
    File::open(parent(path))
        .and_then(|f| f.sync_all())
        .map_err(err)?;
    Ok(())
}
pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    write_output(path, data, true)
}
pub fn write_output(path: &Path, data: &[u8], replace: bool) -> Result<()> {
    publish_mode(
        path,
        |f| f.write_all(data).map_err(err),
        |_| Ok(()),
        replace,
    )
}
pub fn create_project(path: &Path, p: &Project, replace: bool) -> Result<()> {
    if replace {
        save_versioned(path, p)
    } else {
        publish_mode(path, |f| encode(p, f), |file| check_saved(file, p), false)
    }
}
fn check_saved(file: &Path, p: &Project) -> Result<()> {
    if &load(file)? == p {
        Ok(())
    } else {
        Err("The saved data did not match the project".into())
    }
}
pub fn save(path: &Path, p: &Project) -> Result<()> {
    publish(path, |f| encode(p, f), |file| check_saved(file, p))
}
/// Compare two paths to an existing file, including relative spellings,
/// symbolic links and alternate hard links. Missing paths match only literally.
pub fn same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(x), Ok(y)) = (a.metadata(), b.metadata()) {
            return x.dev() == y.dev() && x.ino() == y.ino();
        }
    }
    matches!((a.canonicalize(),b.canonicalize()),(Ok(x),Ok(y)) if x==y)
}

pub fn save_versioned(path: &Path, p: &Project) -> Result<()> {
    save_checked(path, p, None)
}

const CHANGED: &str =
    "The saved file changed in another window. Use Save as to keep your changes in a new file.";

/// Check the path still points to the exact archive we locked. Other programs
/// can replace a document without observing its advisory lock. Check again
/// after staging and verification, immediately before the final rename.
pub(crate) fn unchanged(path: &Path, original: &fs::Metadata) -> Result<()> {
    let current = fs::symlink_metadata(path).map_err(|_| CHANGED)?;
    if !current.is_file()
        || original.len() != current.len()
        || original.modified().ok() != current.modified().ok()
    {
        return Err(CHANGED.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if original.dev() != current.dev()
            || original.ino() != current.ino()
            || original.ctime() != current.ctime()
            || original.ctime_nsec() != current.ctime_nsec()
        {
            return Err(CHANGED.into());
        }
    }
    Ok(())
}

/// `expected` is the last saved revision seen by an editing window. A different
/// writer must never be silently discarded by a later Ctrl+S from that window.
pub fn save_checked(path: &Path, p: &Project, expected: Option<&str>) -> Result<()> {
    if path.is_symlink() {
        return Err("Choose a regular file for saving, or open the link target directly.".into());
    }
    if !path.try_exists().map_err(err)? {
        if expected.is_some() {
            return Err(CHANGED.into());
        }
        return publish_mode(path, |f| encode(p, f), |file| check_saved(file, p), false);
    }
    if !path.is_file() {
        return Err("Select a regular project file.".into());
    }
    // Hold a lock on the old inode while checking and replacing it. The
    // timestamp is insufficient when two writes occur in the same clock tick.
    let mut source = File::open(path).map_err(err)?;
    source
        .try_lock()
        .map_err(|e| format!("Cannot lock the project for saving. {e}"))?;
    let original = source.metadata().map_err(err)?;
    unchanged(path, &original)?;
    let old = load_open(&source)?;
    unchanged(path, &original)?;
    if &old == p {
        return Ok(());
    }
    if original.permissions().readonly() {
        return Err("The project is read-only. Use Save as to keep your changes.".into());
    }
    let revision = fingerprint(&old)?;
    if expected.is_some_and(|s| s != revision) {
        return Err(CHANGED.into());
    }
    let dir = sidecar(path, ".history");
    if !dir.try_exists().map_err(err)? {
        fs::create_dir(&dir).map_err(err)?
    }
    if dir.is_symlink() || !dir.is_dir() {
        return Err("History folder must be a regular directory".into());
    }
    let file = dir.join(format!("{revision}.oh3d"));
    if file.is_symlink() {
        return Err("The history copy is a symbolic link. Choose Save as.".into());
    }
    if file.try_exists().map_err(err)? {
        if !file.is_file() || load(&file).as_ref() != Ok(&old) {
            return Err(
                "The previous history copy is damaged. Choose Save as to keep both versions."
                    .into(),
            );
        }
    } else {
        // Copy the original bytes, including an older file format, and verify
        // the copy before replacing the main file with the current version.
        publish_mode(
            &file,
            |dest| {
                source.rewind().map_err(err)?;
                std::io::copy(&mut source, dest).map_err(err)?;
                Ok(())
            },
            |copy| check_saved(copy, &old),
            false,
        )?;
    }
    publish(
        path,
        |f| encode(p, f),
        |temp| {
            check_saved(temp, p)?;
            unchanged(path, &original)
        },
    )
}
pub fn versions(path: &Path) -> Vec<PathBuf> {
    let history = sidecar(path, ".history");
    if history.is_symlink() {
        return vec![];
    }
    let mut entries: Vec<_> = fs::read_dir(history)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|f| f.extension().is_some_and(|e| e == "oh3d") && f.is_file() && !f.is_symlink())
        .collect();
    entries.sort_by_key(|path| std::cmp::Reverse(path.metadata().and_then(|m| m.modified()).ok()));
    entries
}
pub fn newer(journal: &Path, saved: &Path) -> bool {
    let time = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    time(journal) > time(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changed_during_save_never_replaces_the_other_writers_archive() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("A.oh3d");
        let p = Project::prototype();
        save(&path, &p).unwrap();
        let original = fs::metadata(&path).unwrap();
        let q = Project::example();
        let other = Project::duplex();
        let outcome = publish(
            &path,
            |f| encode(&q, f),
            |candidate| {
                check_saved(candidate, &q)?;
                save(&path, &other)?;
                unchanged(&path, &original)
            },
        );
        assert_eq!(outcome.unwrap_err(), CHANGED);
        assert_eq!(load(&path).unwrap(), other);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        let same_bytes = fs::metadata(&path).unwrap();
        atomic_write(&path, &fs::read(&path).unwrap()).unwrap();
        #[cfg(unix)]
        assert!(unchanged(&path, &same_bytes).is_err());
    }

    #[test]
    fn read_only_document_is_not_replaced_in_a_writable_directory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Shared.oh3d");
        let p = Project::example();
        save(&path, &p).unwrap();
        let mut mode = fs::metadata(&path).unwrap().permissions();
        mode.set_readonly(true);
        fs::set_permissions(&path, mode).unwrap();
        assert!(
            save_versioned(&path, &Project::duplex())
                .unwrap_err()
                .contains("read-only")
        );
        assert!(versions(&path).is_empty());
        save_versioned(&path, &p).unwrap();
        assert_eq!(load(&path).unwrap(), p);
    }

    #[test]
    fn full_disk_leaves_previous_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("A.oh3d");
        let p = Project::example();
        save(&target, &p).unwrap();
        let failure = publish(
            &target,
            |f| {
                f.write_all(b"interrupted partial write").unwrap();
                Err(std::io::Error::from_raw_os_error(28).to_string())
            },
            |_| Ok(()),
        );
        assert!(failure.is_err());
        assert_eq!(load(&target).unwrap(), p);
        assert!(
            publish(
                &target,
                |f| f.write_all(b"bad archive").map_err(err),
                |p| load(p).map(|_| ())
            )
            .is_err()
        );
        assert_eq!(load(&target).unwrap(), p);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
