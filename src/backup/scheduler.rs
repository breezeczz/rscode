// Native ordered I/O adapter for WorkingCopyBackupTracker. Snapshots share immutable text pieces.
use super::{tracker::schedule_delay, BackupStore, Identifier};
use crate::{editor::piece_tree::PieceTree, platform::Document};
use serde_json::Value;
use std::io::{self, Write};
struct CurrentWriter<'a> {
    out: &'a mut dyn Write,
    serial: &'a AtomicU64,
    sequence: u64,
}
impl Write for CurrentWriter<'_> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if self.serial.load(Ordering::Acquire) != self.sequence {
            return Err(io::Error::other("Backup superseded"));
        }
        self.out.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

enum Task {
    Write {
        buffer: PieceTree,
        meta: Option<Value>,
    },
    Discard,
}
enum Message {
    Job(Identifier, u64, Arc<AtomicU64>, Box<Task>),
    Barrier(mpsc::Sender<()>),
}
struct Reply {
    id: Identifier,
    sequence: u64,
    result: Result<(), String>,
}
#[derive(Default)]
struct Entry {
    observed: Option<(u64, u64, bool)>,
    doc: Option<usize>,
    serial: Arc<AtomicU64>,
    due: Option<Instant>,
    may_exist: bool,
    in_flight: bool,
    last_error: Option<String>,
}
pub struct Tracker {
    tx: Option<mpsc::Sender<Message>>,
    rx: mpsc::Receiver<Reply>,
    thread: Option<thread::JoinHandle<()>>,
    entries: HashMap<Identifier, Entry>,
    next: u64,
}
impl Tracker {
    pub fn new(root: PathBuf, wake: impl Fn() + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let (reports, replies) = mpsc::channel();
        let thread = thread::spawn(move || {
            let mut store = BackupStore::new(root);
            while let Ok(op) = rx.recv() {
                match op {
                    Message::Barrier(done) => {
                        let _ = done.send(());
                    }
                    Message::Job(id, sequence, current, task) => {
                        if current.load(Ordering::Acquire) != sequence {
                            continue;
                        }
                        let result = match *task {
                            Task::Write { buffer, meta } => store
                                .backup(&id, Some(sequence), meta.as_ref(), |w| {
                                    buffer.write_utf8(CurrentWriter {
                                        out: w,
                                        serial: &current,
                                        sequence,
                                    })?;
                                    if current.load(Ordering::Acquire) != sequence {
                                        return Err(std::io::ErrorKind::Interrupted.into());
                                    }
                                    Ok(())
                                })
                                .map(|_| ()),
                            Task::Discard => store.discard(&id),
                        }
                        .map_err(|e| format!("{}: {e}", id.resource.uri()));
                        if reports
                            .send(Reply {
                                id,
                                sequence,
                                result,
                            })
                            .is_err()
                        {
                            break;
                        }
                        wake();
                    }
                }
            }
        });
        Self {
            tx: Some(tx),
            rx: replies,
            thread: Some(thread),
            entries: Default::default(),
            next: 0,
        }
    }
    fn collect(&mut self, now: Instant) -> Vec<String> {
        let mut errors = vec![];
        for reply in self.rx.try_iter() {
            let Some(e) = self.entries.get_mut(&reply.id) else {
                continue;
            };
            if e.serial.load(Ordering::Relaxed) != reply.sequence {
                continue;
            }
            e.in_flight = false;
            match reply.result {
                Ok(()) => {
                    e.may_exist = e.observed.is_some_and(|v| v.2);
                    e.last_error = None;
                }
                Err(error) => {
                    if e.last_error.as_ref() != Some(&error) {
                        errors.push(error.clone())
                    }
                    e.last_error = Some(error);
                    e.due = Some(now + Duration::from_secs(2));
                }
            }
        }
        self.entries
            .retain(|_, e| e.observed.is_some() || e.may_exist || e.in_flight || e.due.is_some());
        errors
    }
    fn update(
        &mut self,
        docs: &[Option<Document>],
        now: Instant,
        force: bool,
        discard: bool,
    ) -> Vec<String> {
        let mut errors = self.collect(now);
        for e in self.entries.values_mut() {
            e.doc = None;
        }
        for (index, d) in docs
            .iter()
            .enumerate()
            .filter_map(|(i, d)| d.as_ref().map(|d| (i, d)))
        {
            let Some(resource) = d.resource() else {
                continue;
            };
            let id = Identifier::text(resource);
            let dirty = !discard && d.modified();
            let stamp = (d.model.identity, d.model.version, dirty);
            let e = self.entries.entry(id).or_default();
            e.doc = Some(index);
            if e.observed != Some(stamp) {
                self.next += 1;
                e.serial.store(self.next, Ordering::Release);
                e.in_flight = false;
                e.observed = Some(stamp);
                e.last_error = None;
                e.due = if dirty {
                    Some(now + schedule_delay(d.path.is_none(), false, None))
                } else {
                    e.may_exist.then_some(now)
                };
            }
        }
        for (id, e) in &mut self.entries {
            if e.doc.is_none() && e.observed.take().is_some() {
                self.next += 1;
                e.serial.store(self.next, Ordering::Release);
                e.in_flight = false;
                e.last_error = None;
                e.due = e.may_exist.then_some(now);
            }
            if e.due.is_some_and(|at| force || at <= now) {
                let op = if e.observed.is_some_and(|v| v.2) {
                    let d = docs[e.doc.unwrap()].as_ref().unwrap();
                    e.may_exist = true;
                    Task::Write {
                        buffer: d.model.buffer.clone(),
                        meta: d.backup_meta(),
                    }
                } else {
                    Task::Discard
                };
                if self
                    .tx
                    .as_ref()
                    .unwrap()
                    .send(Message::Job(
                        id.clone(),
                        e.serial.load(Ordering::Relaxed),
                        e.serial.clone(),
                        Box::new(op),
                    ))
                    .is_err()
                {
                    let msg = "Backup worker stopped".to_owned();
                    errors.push(msg.clone());
                    e.last_error = Some(msg);
                } else {
                    e.due = None;
                    e.in_flight = true;
                }
            }
        }
        errors
    }
    pub fn poll(
        &mut self,
        docs: &[Option<Document>],
        now: Instant,
    ) -> (Option<Instant>, Vec<String>) {
        let errors = self.update(docs, now, false, false);
        (self.entries.values().filter_map(|e| e.due).min(), errors)
    }
    /// The restored snapshot already exists on disk even before its first idle backup.
    pub fn adopt(&mut self, id: Identifier) {
        self.entries.entry(id).or_default().may_exist = true;
    }
    pub fn discard_now(&mut self, id: &Identifier) -> Result<(), String> {
        let Some(e) = self.entries.get_mut(id) else {
            return Ok(());
        };
        self.next += 1;
        e.serial.store(self.next, Ordering::Release);
        e.observed = None;
        e.doc = None;
        e.due = None;
        e.in_flight = false;
        if !e.may_exist {
            self.entries.remove(id);
            return Ok(());
        }
        e.in_flight = true;
        self.tx
            .as_ref()
            .unwrap()
            .send(Message::Job(
                id.clone(),
                self.next,
                e.serial.clone(),
                Box::new(Task::Discard),
            ))
            .map_err(|e| e.to_string())?;
        self.barrier()?;
        self.collect(Instant::now());
        self.entries
            .get(id)
            .and_then(|e| e.last_error.clone())
            .map_or(Ok(()), Err)
    }
    fn barrier(&self) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .unwrap()
            .send(Message::Barrier(tx))
            .map_err(|e| e.to_string())?;
        rx.recv().map_err(|e| e.to_string())
    }
    pub fn flush(&mut self, docs: &[Option<Document>], discard: bool) -> Result<(), String> {
        self.update(docs, Instant::now(), true, discard);
        self.barrier()?;
        self.collect(Instant::now());
        if let Some(error) = self.entries.values().find_map(|e| e.last_error.clone()) {
            Err(error)
        } else {
            Ok(())
        }
    }
}
impl Drop for Tracker {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
