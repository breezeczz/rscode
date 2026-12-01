// Code - OSS WorkingCopyBackupsModel: version/metadata checks and insertion-ordered resources.
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
#[derive(Default)]
pub struct BackupIndex {
    entries: HashMap<PathBuf, (u64, Option<Value>, u64)>,
    next: u64,
}
impl BackupIndex {
    pub fn add(&mut self, path: PathBuf, version: Option<u64>, meta: Option<&Value>) {
        let order = self.entries.get(&path).map(|e| e.2).unwrap_or_else(|| {
            self.next += 1;
            self.next
        });
        self.entries
            .insert(path, (version.unwrap_or(0), meta.cloned(), order));
    }
    pub fn update(&mut self, path: &Path, meta: Option<&Value>) {
        if let Some(e) = self.entries.get_mut(path) {
            e.1 = meta.cloned();
        }
    }
    pub fn has(&self, path: &Path, version: Option<u64>, meta: Option<&Value>) -> bool {
        self.entries.get(path).is_some_and(|e| {
            version.is_none_or(|v| v == e.0)
                && meta
                    .filter(|v| !v.is_null())
                    .is_none_or(|v| e.1.as_ref() == Some(v))
        })
    }
    pub fn get(&self) -> Vec<&Path> {
        let mut entries: Vec<_> = self.entries.iter().collect();
        entries.sort_by_key(|(_, e)| e.2);
        entries.into_iter().map(|(p, _)| p.as_path()).collect()
    }
    pub fn count(&self) -> usize {
        self.entries.len()
    }
    pub fn remove(&mut self, p: &Path) {
        self.entries.remove(p);
    }
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}
