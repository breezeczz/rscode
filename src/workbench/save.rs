// fileCommands.saveDirtyEditorsOfGroups, EditorService.save: deduplicate, save named files together,
// then handle the untitled editors that may require a file dialog, in MRU order.
use super::*;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SaveScope {
    All,
    Group,
    Files,
}
impl App {
    pub(super) fn save_targets(&self, scope: SaveScope) -> Vec<usize> {
        let mut groups = vec![self.group];
        if scope != SaveScope::Group {
            for gid in &self.group_mru {
                if let Some(g) = self.views.iter().position(|v| v.tabs.id == *gid) {
                    if !groups.contains(&g) {
                        groups.push(g);
                    }
                }
            }
            for g in 0..self.views.len() {
                if !groups.contains(&g) {
                    groups.push(g);
                }
            }
        }
        crate::backup::tracker::dirty_editors(
            groups
                .into_iter()
                .map(|g| self.views[g].tabs.mru.as_slice()),
            |id| {
                self.docs[id].as_ref().is_some_and(|d| {
                    d.modified() && (scope != SaveScope::Files || d.path.is_some())
                })
            },
        )
    }
    pub(super) fn save_all(&mut self, scope: SaveScope) {
        let targets = self.save_targets(scope);
        let (mut named, untitled): (Vec<_>, Vec<_>) = targets
            .into_iter()
            .partition(|&id| self.docs[id].as_ref().unwrap().path.is_some());
        if named.len() == 1 {
            self.save(named[0], false);
        } else if !named.is_empty() {
            let selected: HashSet<_> = named.iter().copied().collect();
            let mut jobs: Vec<_> = self
                .docs
                .iter_mut()
                .enumerate()
                .filter(|(id, _)| selected.contains(id))
                .map(|(id, d)| (id, d.as_mut().unwrap()))
                .collect();
            let workers = std::thread::available_parallelism()
                .map_or(1, usize::from)
                .min(jobs.len());
            let batch = jobs.len().div_ceil(workers);
            let mut results = std::thread::scope(|s| {
                let threads: Vec<_> = jobs
                    .chunks_mut(batch)
                    .map(|chunk| {
                        s.spawn(move || {
                            chunk
                                .iter_mut()
                                .map(|(id, d)| {
                                    let path = d.path.clone().unwrap();
                                    (*id, d.save(&path))
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                threads
                    .into_iter()
                    .flat_map(|t| t.join().unwrap())
                    .collect::<HashMap<_, _>>()
            });
            for id in named.drain(..) {
                match results.remove(&id).unwrap() {
                    Ok(()) => {
                        let d = self.docs[id].as_ref().unwrap();
                        let settings = self.settings_file(d.path.as_deref());
                        self.discard_saved_backup(d.resource());
                        if settings {
                            self.reload_settings();
                        }
                    }
                    Err(e) => {
                        self.notice(e);
                        self.panel = true;
                    }
                }
            }
            self.refresh_files();
        }
        for id in untitled {
            if self.docs[id].as_ref().is_some_and(Document::modified) && !self.save(id, false) {
                break;
            }
        }
        self.schedule_checkpoint(Instant::now());
    }
}
