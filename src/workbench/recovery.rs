use super::*;
use crate::backup::{
    read_record,
    scheduler::Tracker,
    tracker::{HotExit, Shutdown},
    BackupStore, Identifier, Record,
};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Recovery {
    pub tracker: Option<Tracker>,
    pub hot_exit: HotExit,
    checkpoint: Option<Instant>,
    first_checkpoint: bool,
    discarding: bool,
    first_change: Option<Instant>,
    layout_error: Option<String>,
    scan: bool,
    backup_due: Option<Instant>,
}
impl App {
    pub(super) fn backup_progress(&mut self) {
        self.recovery.scan = true;
    }
    pub(super) fn discard_saved_backup(&mut self, resource: Option<crate::backup::Resource>) {
        if let (Some(t), Some(r)) = (&mut self.recovery.tracker, resource) {
            if let Err(e) = t.discard_now(&Identifier::text(r)) {
                self.notice(format!("Could not clear the backup: {e}"));
            }
        }
    }
    pub(super) fn schedule_checkpoint(&mut self, now: Instant) {
        if self.recovery.tracker.is_some() && !self.close {
            self.recovery.scan = true;
            if self.recovery.first_checkpoint {
                self.recovery.checkpoint = Some(now);
                return;
            }
            let first = *self.recovery.first_change.get_or_insert(now);
            self.recovery.checkpoint =
                Some((now + Duration::from_millis(650)).min(first + Duration::from_secs(5)));
        }
    }
    pub(super) fn poll_recovery(&mut self, now: Instant) -> Option<Instant> {
        if self.close {
            return None;
        }
        let tracker = self.recovery.tracker.as_mut()?;
        if self.recovery.scan || self.recovery.backup_due.is_some_and(|at| at <= now) {
            self.recovery.scan = false;
            let (next, errors) = tracker.poll(&self.docs, now);
            self.recovery.backup_due = next;
            for e in errors {
                self.notice(format!("Could not update the working copy backup: {e}"));
            }
        }
        if self.recovery.checkpoint.is_some_and(|at| at <= now) {
            self.recovery.first_checkpoint = false;
            self.recovery.first_change = None;
            self.recovery.checkpoint = None;
            match self.persist_session() {
                Ok(()) => self.recovery.layout_error = None,
                Err(e) => {
                    if self.recovery.layout_error.as_ref() != Some(&e) {
                        self.notice(format!("Could not save window layout: {e}"));
                    }
                    self.recovery.layout_error = Some(e);
                    self.recovery.checkpoint = Some(now + Duration::from_secs(2));
                }
            }
        }
        self.recovery
            .backup_due
            .into_iter()
            .chain(self.recovery.checkpoint)
            .min()
    }
    pub(super) fn attach_backups(&mut self) -> Vec<Record> {
        self.recovery.tracker.take();
        let Some(store) = self.session.as_mut() else {
            return vec![];
        };
        let path = match store.attach(self.root.as_deref()) {
            Ok(p) => p,
            Err(e) => {
                self.notice(format!("Could not acquire workspace storage: {e}"));
                return vec![];
            }
        };
        let records = BackupStore::new(path.clone()).scan(|e| {
            self.notice(format!("Could not read a working copy backup: {e}"));
        });
        let proxy = self.proxy.clone();
        self.recovery.tracker = Some(Tracker::new(path, move || {
            let _ = proxy.send_event(Job::BackupProgress);
        }));
        self.recovery.first_checkpoint = true;
        self.schedule_checkpoint(Instant::now());
        match records {
            Ok(v) => v
                .into_iter()
                .filter(|r| {
                    r.id.type_id.is_empty()
                        && (r.id.resource.file_path().is_some()
                            || r.id.resource.untitled_number().is_some())
                })
                .collect(),
            Err(e) => {
                self.notice(format!("Could not read working copy backups: {e}"));
                vec![]
            }
        }
    }
    pub(super) fn restore_backup(record: &Record) -> Result<Document, String> {
        let bytes = read_record(record).map_err(|e| e.to_string())?;
        Document::recovered(&record.id.resource, &bytes, record.meta.as_ref())
    }
    pub(super) fn finish_window(&mut self, reason: Shutdown) -> bool {
        let windows = if reason == Shutdown::Close {
            self.session
                .as_ref()
                .and_then(|s| s.window_count().ok())
                .unwrap_or(2)
        } else {
            1
        };
        let hot = self.recovery.tracker.is_some()
            && self
                .recovery
                .hot_exit
                .backup_on(reason, self.root.is_some(), windows, false);
        if hot {
            if let Err(e) = self
                .recovery
                .tracker
                .as_mut()
                .unwrap()
                .flush(&self.docs, false)
            {
                self.notice(format!("Could not back up unsaved editors: {e}"));
                // The normal save/discard dialog remains available if the backup device is unavailable.
                return self.close_with_confirmation();
            }
            if let Err(e) = self.persist_session() {
                self.notice(format!("Could not save window layout: {e}"));
                return false;
            }
            true
        } else {
            self.close_with_confirmation()
        }
    }
    fn close_with_confirmation(&mut self) -> bool {
        if !(0..self.docs.len()).all(|id| self.confirm_close(id)) {
            return false;
        }
        if let Some(t) = &mut self.recovery.tracker {
            if let Err(e) = t.flush(&self.docs, true) {
                self.notice(format!("Could not clear working copy backups: {e}"));
                return false;
            }
        }
        self.recovery.discarding = true;
        let result = self.persist_session();
        self.recovery.discarding = false;
        if let Err(e) = result {
            self.notice(format!("Could not save window layout: {e}"));
            return false;
        }
        true
    }
    pub(super) fn include_untitled(&self, d: &Document) -> bool {
        self.recovery.hot_exit != HotExit::Off && (!self.recovery.discarding || !d.modified())
    }
    pub(super) fn adopt_restored(&mut self, records: &[Record]) {
        if let Some(t) = &mut self.recovery.tracker {
            for r in records {
                if let Some(id) = self
                    .docs
                    .iter()
                    .flatten()
                    .filter(|d| d.model.dirty())
                    .filter_map(Document::resource)
                    .map(Identifier::text)
                    .find(|id| id.same(&r.id))
                {
                    t.adopt(id);
                }
            }
            let (next, errors) = t.poll(&self.docs, Instant::now());
            self.recovery.backup_due = next;
            for e in errors {
                self.notice(format!("Could not update the working copy backup: {e}"));
            }
        }
    }
}
