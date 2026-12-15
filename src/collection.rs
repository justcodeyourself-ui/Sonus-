use crate::model::Library;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, io::Write, path::Path};
#[derive(Serialize, Deserialize)]
struct Backup {
    format: String,
    version: u32,
    library: Library,
}
fn new_file(path: &Path, write: impl FnOnce(&mut fs::File) -> Result<()>) -> Result<()> {
    let mut tmp =
        tempfile::NamedTempFile::new_in(path.parent().context("Missing parent directory")?)?;
    write(tmp.as_file_mut())?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(path)
        .context("Choose a new file name")?;
    Ok(())
}
impl Library {
    pub fn backup(&self, path: &Path) -> Result<()> {
        new_file(path, |f| {
            let mut out = std::io::BufWriter::new(f);
            serde_json::to_writer(
                &mut out,
                &Backup {
                    format: "Sonus".into(),
                    version: 1,
                    library: self.clone(),
                },
            )?;
            out.flush()?;
            Ok(())
        })
    }
    pub fn restore(path: &Path) -> Result<Self> {
        let f = fs::File::open(path)?;
        ensure!(
            f.metadata()?.len() <= 64 * 1024 * 1024,
            "Backup is too large"
        );
        let doc: Backup = serde_json::from_reader(std::io::BufReader::new(f))?;
        ensure!(
            doc.version == 1 && matches!(doc.format.as_str(),"Sonus"|"BitChord Native"),
            "Unsupported backup"
        );
        let db = doc.library.validated();
        for t in &db.tracks {
            ensure!(
                t.path.is_absolute()
                    && crate::model::supported(&t.path)
                    && !t.path.to_string_lossy().starts_with(r"\\"),
                "Backup must contain local audio paths only"
            );
        }
        ensure!(
            db.folders
                .iter()
                .all(|p| p.is_absolute() && !p.to_string_lossy().starts_with(r"\\")),
            "Only local folder paths can be restored"
        );
        Ok(db)
    }
    pub fn playlist_names(&self) -> Vec<String> {
        let mut names: std::collections::BTreeSet<String> = self.lists.keys().cloned().collect();
        names.extend(self.yt_playlists.keys().cloned());
        let mut out = names.into_iter().collect::<Vec<_>>();
        out.sort_by_key(|n| self.pins.iter().position(|p| p == n).unwrap_or(usize::MAX));
        out
    }
    pub fn export(&self, ids: &[usize], path: &Path) -> Result<()> {
        new_file(path, |f| {
            writeln!(f, "#EXTM3U")?;
            for &id in ids {
                let t = self.tracks.get(id).context("Missing track")?;
                let title = t.title.replace(['\r', '\n'], " ");
                writeln!(f, "#EXTINF:{},{}", t.seconds.round() as u32, title)?;
                writeln!(f, "{}", t.path.display())?;
            }
            Ok(())
        })
    }
    pub fn import_list(&mut self, path: &Path) -> Result<(String, usize, usize)> {
        ensure!(
            fs::metadata(path)?.len() < 16 * 1024 * 1024,
            "Playlist exceeds the import limit"
        );
        let text = fs::read_to_string(path)?;
        // Restrict imports to already indexed tracks. No playlist entry can trigger a network request.
        let norm = |p: &Path| {
            p.components()
                .fold(std::path::PathBuf::new(), |mut acc, c| {
                    if c == std::path::Component::ParentDir {
                        acc.pop();
                    } else {
                        acc.push(c)
                    }
                    acc
                })
                .to_string_lossy()
                .to_lowercase()
        };
        let known: HashMap<_, _> = self
            .all()
            .into_iter()
            .map(|i| (norm(&self.tracks[i].path), i))
            .collect();
        let mut ids = vec![];
        let mut skipped = 0;
        for line in text
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
            .filter(|x| !x.is_empty() && !x.starts_with('#'))
        {
            let p = path.parent().unwrap_or(Path::new(".")).join(line);
            if let Some(&i) = known.get(&norm(&p)) {
                ids.push(i)
            } else {
                skipped += 1
            }
        }
        ensure!(!ids.is_empty(), "No matches. Add the music folder first.");
        let base = path.file_stem().unwrap_or_default().to_string_lossy();
        let mut name = base.to_string();
        let mut counter = 1;
        while self.lists.contains_key(&name) {
            counter += 1;
            name = format!("{base} ({counter})")
        }
        let n = ids.len();
        self.lists.insert(name.clone(), ids);
        Ok((name, n, skipped))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track;
    #[test]
    fn backup_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("data.json");
        let mut db = Library::default();
        db.tracks.push(Track {
            path: dir.path().join("item.wav"),
            ..Default::default()
        });
        db.log(0);
        db.backup(&p).unwrap();
        assert!(db.backup(&p).is_err());
        let copy = Library::restore(&p).unwrap();
        assert_eq!(copy.history, [0]);
        assert_eq!(copy.stats.summary(&copy, 0).total.starts, 1)
    }
    #[test]
    fn playlists() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("曲.m3u8");
        let mut db = Library::default();
        db.tracks.push(Track {
            path: d.path().join("hi.flac"),
            ..Default::default()
        });
        db.export(&[0, 0], &p).unwrap();
        assert_eq!(db.import_list(&p).unwrap().1, 2);
        fs::write(&p, "hi.flac\nhttps://example.org/unknown\n").unwrap();
        assert_eq!(db.import_list(&p).unwrap(), ("曲 (2)".to_string(), 1, 1));
        db.pins.push("曲 (2)".into());
        assert_eq!(db.playlist_names()[0], "曲 (2)");
    }
    #[test]
    fn refuse_network_paths() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("data.json");
        let mut db = Library::default();
        db.tracks.push(Track {
            path: r"\\server\share\track.wav".into(),
            ..Default::default()
        });
        db.backup(&p).unwrap();
        assert!(Library::restore(&p).is_err())
    }
}
