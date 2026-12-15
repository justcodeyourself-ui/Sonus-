use crate::{Event, Events, model};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
#[derive(Default)]
pub struct Folders {
    pub enabled: bool,
    roots: Vec<PathBuf>,
    watcher: Option<RecommendedWatcher>,
    generation: u64,
}
impl Folders {
    pub fn current(&self, id: u64) -> bool {
        self.generation == id
    }
    pub fn sync(&mut self, paths: &[PathBuf], active: bool, art: PathBuf, events: &Events) {
        if self.enabled == active && self.roots == paths {
            return;
        }
        self.enabled = active;
        self.roots = paths.to_vec();
        self.generation += 1;
        self.watcher = None;
        if !active || paths.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let Ok(mut watcher) =
            notify::recommended_watcher(move |item: notify::Result<notify::Event>| {
                let _ = tx.send(item);
            })
        else {
            events.send(Event::Error(
                "Windows could not start folder monitoring.".into(),
            ));
            return;
        };
        for root in paths {
            if watcher.watch(root, RecursiveMode::Recursive).is_err() {
                events.send(Event::Error(format!("Cannot monitor {}", root.display())))
            }
        }
        let generation = self.generation;
        let ev = events.clone();
        self.watcher = Some(watcher);
        thread::spawn(move || {
            while let Ok(first) = rx.recv() {
                let start = Instant::now();
                let mut item = first;
                let mut changed = HashSet::new();
                loop {
                    match item {
                        Ok(msg)
                            if matches!(msg.kind, EventKind::Create(_) | EventKind::Modify(_)) =>
                        {
                            changed.extend(msg.paths.into_iter().filter(|p| model::supported(p)))
                        }
                        Err(_) => ev.send(Event::Error(
                            "Folder changes could not be read. Rescan your library.".into(),
                        )),
                        _ => {}
                    }
                    if start.elapsed() > Duration::from_secs(3) {
                        break;
                    }
                    match rx.recv_timeout(Duration::from_millis(650)) {
                        Ok(next) => item = next,
                        Err(_) => break,
                    }
                }
                if changed.is_empty() {
                    continue;
                }
                let mut tracks = vec![];
                for p in changed {
                    if p.is_file()
                        && let Ok(t) = model::read_track(&p, &art)
                    {
                        tracks.push(t)
                    }
                }
                if !tracks.is_empty() {
                    ev.send(Event::Watched(generation, tracks))
                }
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires local silent codec fixtures"]
    fn new_file() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let ev = Events(tx, Default::default(), 0);
        let mut watch = Folders::default();
        watch.sync(
            &[dir.path().to_path_buf()],
            true,
            dir.path().join("art"),
            &ev,
        );
        thread::sleep(Duration::from_millis(150));
        std::fs::copy("qa-output/codecs/silent.wav", dir.path().join("added.wav")).unwrap();
        let Ok(Event::Watched(n, items)) = rx.recv_timeout(Duration::from_secs(6)) else {
            panic!("No folder change received")
        };
        assert!(watch.current(n));
        assert_eq!(items[0].title, "added");
        watch.sync(&[], false, dir.path().into(), &ev);
        assert!(!watch.current(n))
    }
}
