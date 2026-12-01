// InPlaceReplaceController. Keep only the latest request for each editor; the model revalidates
// its version and primary cursor when the worker result reaches the window.
use super::*;
use crate::editor::{
    piece_tree::PieceTree,
    value_replace::{Highlight, Replacement, Request},
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
struct Work {
    owner: u64,
    doc: usize,
    request: Request,
    next: bool,
    buffer: PieceTree,
    live: Arc<AtomicBool>,
}
pub(super) struct Computed {
    owner: u64,
    doc: usize,
    request: Request,
    answer: Option<Replacement>,
    live: Arc<AtomicBool>,
}
struct Pending(Arc<AtomicBool>);
impl Drop for Pending {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
#[derive(Default)]
pub(super) struct State {
    worker: Option<mpsc::Sender<Work>>,
    pending: HashMap<u64, Pending>,
    marks: HashMap<u64, (usize, Highlight)>,
}
fn worker(rx: mpsc::Receiver<Work>, proxy: winit::event_loop::EventLoopProxy<Job>) {
    while let Ok(Work {
        owner,
        doc,
        request,
        next,
        buffer,
        live,
    }) = rx.recv()
    {
        if !live.load(Ordering::Acquire) {
            continue;
        }
        let answer = request.resolve(&buffer, next);
        if live.load(Ordering::Acquire)
            && proxy
                .send_event(Job::ValueReplacement(Computed {
                    owner,
                    doc,
                    request,
                    answer,
                    live,
                }))
                .is_err()
        {
            break;
        }
    }
}
impl App {
    pub(super) fn replace_value(&mut self, next: bool) {
        let owner = self.views[self.group].tabs.id;
        let doc = self.id();
        self.values.pending.remove(&owner);
        let m = &self.docs[doc].as_ref().unwrap().model;
        let Some(request) = Request::capture(m) else {
            return;
        };
        let live = Arc::new(AtomicBool::new(true));
        let work = Work {
            owner,
            doc,
            request,
            next,
            buffer: m.buffer.clone(),
            live: live.clone(),
        };
        self.values.pending.insert(owner, Pending(live));
        let tx = self.values.worker.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            let proxy = self.proxy.clone();
            std::thread::spawn(move || worker(rx, proxy));
            tx
        });
        if tx.send(work).is_err() {
            self.values.worker = None;
            self.values.pending.remove(&owner);
            self.notice("Could not compute the value replacement".into());
        }
    }
    pub(super) fn receive_value(&mut self, r: Computed) {
        if !self
            .values
            .pending
            .get(&r.owner)
            .is_some_and(|p| Arc::ptr_eq(&p.0, &r.live))
        {
            return;
        }
        self.values.pending.remove(&r.owner);
        let Some(answer) = r.answer else {
            return;
        };
        let Some(group) = self
            .views
            .iter()
            .position(|v| v.tabs.id == r.owner && v.doc == r.doc)
        else {
            return;
        };
        let shared_active = group != self.group && self.id() == r.doc;
        let Some(d) = self.docs.get_mut(r.doc).and_then(Option::as_mut) else {
            return;
        };
        let m = &mut d.model;
        let saved = if group != self.group {
            let Some((_, cursors)) = self.views[group].selections.get(&r.doc) else {
                return;
            };
            Some(std::mem::replace(&mut m.cursors, cursors.clone()))
        } else {
            None
        };
        let (mark, event) = match r.request.apply(m, answer) {
            Ok(Some(range)) => (range, m.last_event.clone().unwrap()),
            res => {
                if let Some(old) = saved {
                    m.cursors = old;
                }
                if let Err(e) = res {
                    self.notice(e);
                }
                return;
            }
        };
        self.views[group]
            .selections
            .insert(r.doc, (m.version, m.cursors.clone()));
        if let Some(mut other) = saved.filter(|_| shared_active) {
            event.track_cursors(&mut other);
            m.cursors = other;
        }
        let old = self.values.marks.remove(&r.owner);
        if let Some((id, dec)) = old
            .as_ref()
            .filter(|(id, dec)| *id != r.doc || dec.id.model != m.identity)
        {
            if let Some(doc) = self
                .docs
                .get_mut(*id)
                .and_then(Option::as_mut)
                .filter(|d| d.model.identity == dec.id.model)
            {
                dec.clear(&mut doc.model, r.owner);
            }
        }
        let m = &mut self.docs[r.doc].as_mut().unwrap().model;
        let previous = old
            .filter(|(id, dec)| *id == r.doc && dec.id.model == m.identity)
            .map(|p| p.1);
        let dec = Highlight::install(m, r.owner, mark, Instant::now(), previous);
        self.values.marks.insert(r.owner, (r.doc, dec));
        self.track_event(r.doc, &event);
        if group == self.group {
            self.reveal();
            if self.widget {
                self.find();
            }
        }
    }
    pub(super) fn poll_value_marks(&mut self, now: Instant) -> Option<Instant> {
        let mut next = None;
        let mut removed = false;
        self.values.marks.retain(|&owner, (id, mark)| {
            let Some(d) = self
                .docs
                .get_mut(*id)
                .and_then(Option::as_mut)
                .filter(|d| d.model.identity == mark.id.model)
            else {
                return false;
            };
            if now >= mark.deadline
                || !self
                    .views
                    .iter()
                    .any(|v| v.tabs.id == owner && v.doc == *id)
            {
                mark.clear(&mut d.model, owner);
                removed = true;
                false
            } else {
                next = Some(next.map_or(mark.deadline, |t: Instant| t.min(mark.deadline)));
                true
            }
        });
        if removed {
            self.redraw();
        }
        next
    }
}
