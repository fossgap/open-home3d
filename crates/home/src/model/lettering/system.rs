//! Match installed outline fonts by family. A project can only refer to
//! these names, never to a filesystem path or a fontconfig expression.
use super::LabelFont;
use crate::storage;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};

const MAX_FONT_BYTES: usize = 64 * 1024 * 1024;
type FontFile = OnceLock<Option<Vec<u8>>>;

struct Face {
    file: PathBuf,
    index: u32,
    // Fontconfig weights: regular 80, bold 200. Normal width is 100.
    weight: u16,
    width: u16,
    italic: bool,
    usable: OnceLock<bool>,
}

impl Face {
    fn distance(&self, bold: bool, italic: bool) -> (bool, u16, u16) {
        (
            self.italic != italic,
            self.width.abs_diff(100),
            self.weight.abs_diff(if bold { 200 } else { 80 }),
        )
    }
}

#[derive(Default)]
struct Catalog {
    families: BTreeMap<String, (String, Vec<Face>)>,
    // All faces of a collection share the same bytes. Enumerating menu
    // entries never installs every face into the editor's font atlas.
    files: BTreeMap<PathBuf, FontFile>,
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && name == name.trim()
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}

fn outline_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    ["ttf", "otf", "ttc", "otc"]
        .iter()
        .any(|e| ext.eq_ignore_ascii_case(e))
}

fn catalog() -> &'static Catalog {
    static INSTALLED: OnceLock<Catalog> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let mut catalog = Catalog::default();
        // Fontconfig includes user fonts, additional directories and the
        // desktop's enable/disable rules. Ignore named variable instances:
        // the font readers need the collection index of the base face.
        if let Ok(result) = std::process::Command::new("/usr/bin/fc-list")
            .args([
                "--format",
                "%{family[0]}\t%{weight[0]}\t%{slant[0]}\t%{width[0]}\t%{index}\t%{file}\n",
                ":outline=true",
            ])
            .output()
            && result.status.success()
        {
            catalog.fontconfig(&String::from_utf8_lossy(&result.stdout));
        }
        if catalog.families.is_empty() {
            catalog.standard_directories();
        }
        catalog
    })
}

pub(super) fn names() -> impl Iterator<Item = &'static str> {
    catalog()
        .families
        .values()
        .map(|(name, _)| name.as_str())
        .filter(|name| {
            !LabelFont::ALL
                .iter()
                .any(|f| f.name().eq_ignore_ascii_case(name))
        })
}

pub(super) fn resolve(name: &str, bold: bool, italic: bool) -> Option<(&'static [u8], u32)> {
    catalog().resolve(name, bold, italic)
}

impl Catalog {
    fn insert(&mut self, name: &str, face: Face) {
        if !valid_name(name) {
            return;
        }
        self.files.entry(face.file.clone()).or_default();
        let (_, faces) = self
            .families
            .entry(name.to_lowercase())
            .or_insert_with(|| (name.to_owned(), Vec::new()));
        if !faces
            .iter()
            .any(|f| f.file == face.file && f.index == face.index)
        {
            faces.push(face);
        }
    }

    fn fontconfig(&mut self, records: &str) {
        for line in records.lines() {
            let fields: Vec<_> = line.splitn(6, '\t').collect();
            let [family, weight, slant, width, index, path] = fields.as_slice() else {
                continue;
            };
            let file = PathBuf::from(path);
            let Ok(index) = index.parse::<u16>() else {
                continue;
            };
            if !file.is_absolute() || !outline_file(&file) {
                continue;
            }
            self.insert(
                family,
                Face {
                    file,
                    index: u32::from(index),
                    weight: weight.parse().unwrap_or(80),
                    width: width.parse().unwrap_or(100),
                    italic: slant.parse::<u16>().is_ok_and(|s| s != 0),
                    usable: OnceLock::new(),
                },
            );
        }
    }

    fn resolve(&self, name: &str, bold: bool, italic: bool) -> Option<(&[u8], u32)> {
        let (_, faces) = self.families.get(&name.to_lowercase())?;
        let mut choices: Vec<_> = faces.iter().collect();
        choices.sort_by_key(|face| (face.distance(bold, italic), &face.file, face.index));
        choices.into_iter().find_map(|face| {
            let bytes = self
                .files
                .get(&face.file)?
                .get_or_init(|| storage::read_bytes(&face.file, MAX_FONT_BYTES).ok())
                .as_deref()?;
            let usable = face.usable.get_or_init(|| {
                ttf_parser::Face::parse(bytes, face.index).is_ok_and(|f| {
                    let t = f.tables();
                    (t.glyf.is_some() || t.cff.is_some() || t.cff2.is_some()) && f.height() > 0
                })
            });
            usable.then_some((bytes, face.index))
        })
    }

    // Minimal desktops and self-contained packages can omit fc-list.
    fn standard_directories(&mut self) {
        let mut dirs = vec![
            PathBuf::from("/usr/share/fonts"),
            PathBuf::from("/usr/local/share/fonts"),
        ];
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            dirs.push(home.join(".fonts"));
            dirs.push(home.join(".local/share/fonts"));
        }
        if let Some(data) = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from) {
            dirs.push(data.join("fonts"));
        }
        dirs.sort();
        dirs.dedup();
        for path in dirs {
            if path.is_absolute() {
                self.scan(&path);
            }
        }
    }

    fn scan(&mut self, dir: &Path) {
        use ttf_parser::name_id::{FAMILY, TYPOGRAPHIC_FAMILY};
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let file = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                self.scan(&file);
                continue;
            }
            if !outline_file(&file) || !file.is_file() {
                continue;
            }
            let Ok(bytes) = storage::read_bytes(&file, MAX_FONT_BYTES) else {
                continue;
            };
            for index in 0..ttf_parser::fonts_in_collection(&bytes)
                .unwrap_or(1)
                .min(65536)
            {
                let Ok(face) = ttf_parser::Face::parse(&bytes, index) else {
                    continue;
                };
                let name = [TYPOGRAPHIC_FAMILY, FAMILY].into_iter().find_map(|id| {
                    face.names()
                        .into_iter()
                        .filter(|name| name.name_id == id)
                        .find_map(|n| n.to_string())
                });
                let Some(name) = name else { continue };
                self.insert(
                    &name,
                    Face {
                        file: file.clone(),
                        index,
                        weight: match face.weight().to_number() {
                            0..=349 => 50,
                            350..=449 => 80,
                            450..=549 => 100,
                            550..=649 => 180,
                            650..=749 => 200,
                            _ => 210,
                        },
                        width: 20 * face.width().to_number(),
                        italic: face.is_italic() || face.is_oblique(),
                        usable: OnceLock::new(),
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fontconfig_matches_variants_by_metadata_and_rejects_bad_faces() {
        let tmp = tempfile::tempdir().unwrap();
        let mut catalog = Catalog::default();
        for (n, (bold, italic)) in [(true, true), (true, false), (false, true), (false, false)]
            .into_iter()
            .enumerate()
        {
            // Opaque filenames exercise matching by family and face, not filename.
            let file = tmp.path().join(format!("face {n}.ttf"));
            std::fs::write(&file, LabelFont::LiberationSerif.bundled(bold, italic)).unwrap();
            let weight = if bold { 200 } else { 80 };
            let slant = if italic { 110 } else { 0 };
            catalog.fontconfig(&format!(
                "Example Serif\t{weight}\t{slant}\t100\t0\t{}",
                file.display()
            ));
        }
        let bad = tmp.path().join("broken.otf");
        std::fs::write(&bad, b"invalid").unwrap();
        catalog.fontconfig(&format!(
            "Example Serif\t80\t0\t100\t0\t{}\nBroken\t80\t0\t100\t0\t{}",
            bad.display(),
            bad.display()
        ));
        catalog.fontconfig("No path\t80\t0\t100\t0\tfile.ttf\nBad\t80\t0\t100\t0\t/tmp/a.txt");
        assert_eq!(catalog.families.len(), 2);
        assert!(catalog.files.values().all(|f| f.get().is_none()));
        assert!(catalog.resolve("Broken", true, false).is_none());
        assert!(catalog.resolve("/tmp/file.ttf", false, false).is_none());
        for bold in [false, true] {
            for italic in [false, true] {
                let (data, index) = catalog.resolve("EXAMPLE serif", bold, italic).unwrap();
                assert_eq!(index, 0);
                assert!(data == LabelFont::LiberationSerif.bundled(bold, italic));
            }
        }
    }

    #[test]
    fn directory_fallback_reads_family_and_preserves_a_missing_variant() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("custom");
        std::fs::create_dir(&dir).unwrap();
        let data = LabelFont::LiberationMono.bundled(false, false);
        std::fs::write(dir.join("unrelated-name.TTF"), data).unwrap();
        let mut catalog = Catalog::default();
        catalog.scan(tmp.path());
        let (found, index) = catalog.resolve("Liberation Mono", true, true).unwrap();
        assert_eq!(index, 0);
        assert!(found == data);
    }
}
