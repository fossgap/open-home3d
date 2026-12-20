//! Optional private checkpoints for a long movie export. Each record has a
//! fixed size, determined by the validated settings, never by file contents.
//! The digest is written last. A partial write costs at most one frame.
use super::{Level, Path, Project, Result, Settings, Write, storage};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

const MAGIC: &[u8] = b"Open Home 3D movie frames\x01";
const HASH: u64 = 32;
const HEADER: u64 = MAGIC.len() as u64 + HASH;
const MISMATCH: &str = "The video recovery file is for a different home, view or render setup. Choose a new video name or disable recovery.";
const UNSAFE_PATH: &str = "Choose a video name with a private recovery file next to it.";

impl Settings {
    fn record_size(self) -> u64 {
        u64::from(self.width) * u64::from(self.height) * 4 + HASH
    }
    /// Peak recovery space in addition to the MP4 output.
    pub fn checkpoint_bytes(self) -> u64 {
        HEADER + self.record_size() * u64::from(self.fps) * u64::from(self.seconds)
    }
}

pub(super) struct Frames {
    path: PathBuf,
    file: File,
    key: [u8; 32],
    record: u64,
    available: u64,
}

impl Frames {
    pub fn open(path: &Path, p: &Project, l: &Level, cfg: Settings, device: &str) -> Result<Self> {
        cfg.validate()?;
        let path = storage::sidecar(path, ".oh3d-frames");
        let description = format!(
            "{}\n{}\n{}\n{cfg:?}\n{device}",
            env!("CARGO_PKG_VERSION"),
            storage::fingerprint(p)?,
            l.id
        );
        let key: [u8; 32] = Sha256::digest(description.as_bytes()).into();
        let mut header = MAGIC.to_vec();
        header.extend_from_slice(&key);
        if !path.try_exists().map_err(storage::err)? {
            storage::write_output(&path, &header, false)?;
        }
        let info = fs::symlink_metadata(&path).map_err(storage::err)?;
        if !info.is_file() || info.len() < HEADER || info.len() > cfg.checkpoint_bytes() {
            return Err(MISMATCH.into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if info.nlink() != 1 || info.mode() & 0o077 != 0 {
                return Err(UNSAFE_PATH.into());
            }
        }
        let mut file = File::options()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(storage::err)?;
        file.try_lock()
            .map_err(|_| "Cannot lock the video recovery file. Check for another export.")?;
        let opened = file.metadata().map_err(storage::err)?;
        storage::unchanged(&path, &opened).map_err(|_| UNSAFE_PATH)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if info.dev() != opened.dev() || info.ino() != opened.ino() {
                return Err(UNSAFE_PATH.into());
            }
        }
        let mut saved = vec![0u8; header.len()];
        file.read_exact(&mut saved).map_err(storage::err)?;
        if saved != header {
            return Err(MISMATCH.into());
        }
        let record = cfg.record_size();
        Ok(Self {
            path,
            file,
            key,
            record,
            available: (opened.len() - HEADER) / record,
        })
    }

    fn digest(&self, index: u32, pixels: &[u8]) -> [u8; 32] {
        Sha256::new()
            .chain_update(self.key)
            .chain_update(index.to_le_bytes())
            .chain_update(pixels)
            .finalize()
            .into()
    }
    fn seek(&mut self, index: u32) -> Result<()> {
        self.file
            .seek(SeekFrom::Start(HEADER + u64::from(index) * self.record))
            .map(|_| ())
            .map_err(storage::err)
    }
    pub fn load(&mut self, index: u32) -> Result<Option<Vec<u8>>> {
        if u64::from(index) >= self.available {
            return Ok(None);
        }
        self.seek(index)?;
        let mut bytes = vec![0u8; (self.record - HASH) as usize];
        let mut tag = [0u8; 32];
        self.file.read_exact(&mut bytes).map_err(storage::err)?;
        self.file.read_exact(&mut tag).map_err(storage::err)?;
        Ok((tag == self.digest(index, &bytes)).then_some(bytes))
    }
    pub fn store(&mut self, index: u32, pixels: &[u8]) -> Result<()> {
        debug_assert_eq!(pixels.len() as u64, self.record - HASH);
        self.seek(index)?;
        let tag = self.digest(index, pixels);
        self.file
            .write_all(pixels)
            .and_then(|_| self.file.write_all(&tag))
            .and_then(|_| self.file.sync_data())
            .map_err(storage::err)?;
        Ok(())
    }
    pub fn finish(self) -> Result<()> {
        let metadata = self.file.metadata().map_err(storage::err)?;
        storage::unchanged(&self.path, &metadata)
            .and_then(|_| fs::remove_file(&self.path).map_err(storage::err))
            .map_err(|e| {
                format!(
                    "The movie was saved. Could not clear {}. {e}",
                    self.path.display()
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Media;
    fn setup() -> (tempfile::TempDir, PathBuf, Project, Settings) {
        let dir = tempfile::tempdir().unwrap();
        let movie = dir.path().join("Alder.mp4");
        let project = Project::example();
        let cfg = Settings {
            media: Media::Movie,
            width: 64,
            height: 36,
            resume: true,
            ..Default::default()
        };
        (dir, movie, project, cfg)
    }

    #[test]
    fn exclusive_movie_checkpoints_are_bound_to_the_frame_number_and_device() {
        let (_dir, movie, project, cfg) = setup();
        let open = |device| Frames::open(&movie, &project, &project.levels[0], cfg, device);
        let mut writer = open("CPU").unwrap();
        assert!(open("CPU").is_err());
        let data = vec![52; 64 * 36 * 4];
        writer.store(0, &data).unwrap();
        let path = writer.path.clone();
        drop(writer);
        assert!(open("GPU").is_err());
        let bytes = fs::read(&path).unwrap();
        let mut forged = bytes.clone();
        forged.extend_from_slice(&bytes[HEADER as usize..]);
        fs::write(&path, forged).unwrap();
        let mut reader = open("CPU").unwrap();
        assert_eq!(reader.load(0).unwrap().unwrap(), data);
        assert!(reader.load(1).unwrap().is_none());
        assert!(reader.load(2).unwrap().is_none());
        // Publishing must never remove a replacement put at the same path.
        fs::rename(&path, movie.with_extension("old")).unwrap();
        fs::write(&path, b"other").unwrap();
        assert!(reader.finish().is_err());
        assert_eq!(fs::read(&path).unwrap(), b"other");
    }

    #[test]
    #[cfg(unix)]
    fn links_and_foreign_files_cannot_become_recovery_data() {
        use std::os::unix::fs::{MetadataExt, symlink};
        let (dir, movie, project, cfg) = setup();
        let open = || Frames::open(&movie, &project, &project.levels[0], cfg, "CPU");
        let file = open().unwrap().path;
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o077, 0);
        let backup = dir.path().join("copy");
        fs::hard_link(&file, &backup).unwrap();
        assert!(open().is_err());
        fs::remove_file(&file).unwrap();
        symlink(&backup, &file).unwrap();
        assert!(open().is_err());
        fs::remove_file(&file).unwrap();
        let junk = vec![0xa7; 1024];
        storage::write_output(&file, &junk, false).unwrap();
        assert!(open().is_err());
        assert_eq!(fs::read(&file).unwrap(), junk);
    }
}
