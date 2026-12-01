// SmartSelectController: compute one range chain per cursor, then walk it in either direction.
use super::*;
use crate::editor::{
    brackets::{
        legacy::{Scanner, MAX_AST_LENGTH},
        Controller,
    },
    core::Range,
    smart_select::{self as core, Options, Session},
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

struct SelectionState {
    identity: u64,
    version: u64,
    language: &'static str,
    options: Options,
    cursors: Vec<Cursor>,
}
impl SelectionState {
    fn matches(&self, d: &Document, cursors: &[Cursor]) -> bool {
        self.identity == d.model.identity
            && self.version == d.model.version
            && self.language == d.language_id()
            && self.cursors == cursors
    }
}
struct History {
    key: SelectionState,
    session: Session,
}
struct Pending {
    key: SelectionState,
    live: RequestLifetime,
    steps: Vec<bool>,
}
struct RequestLifetime(Arc<AtomicBool>);
impl Drop for RequestLifetime {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
struct Work {
    owner: u64,
    model: TextModel,
    language: &'static str,
    positions: Vec<usize>,
    options: Options,
    live: Arc<AtomicBool>,
}
pub(super) struct Computed {
    owner: u64,
    live: Arc<AtomicBool>,
    ranges: Vec<Vec<Range>>,
}
#[derive(Default)]
pub(super) struct State {
    history: HashMap<u64, History>,
    pending: HashMap<u64, Pending>,
    worker: Option<mpsc::Sender<Option<Work>>>,
    cached: Option<(usize, u64)>,
}
fn worker(rx: mpsc::Receiver<Option<Work>>, proxy: winit::event_loop::EventLoopProxy<Job>) {
    let mut tokens = syntax::Tokens::default();
    let mut controller = Controller::default();
    let mut cached = None;
    while let Ok(work) = rx.recv() {
        let identity = work.as_ref().map(|w| w.model.identity);
        if identity != cached {
            tokens = Default::default();
            controller = Default::default();
            cached = identity;
        }
        let Some(work) = work else {
            continue;
        };
        let keep = || work.live.load(Ordering::Acquire);
        if !keep() {
            continue;
        }
        let b = &work.model.buffer;
        let budget = Duration::from_millis(30);
        let ext = work.language;
        let supplied = if matches!(ext, "json" | "jsonc") {
            let Some(chains) = core::json::selection_ranges(b, &work.positions, keep) else {
                continue;
            };
            chains
        } else if b.len() > MAX_AST_LENGTH {
            let mut lookup = Scanner::new(
                b,
                |at, u| tokens.bracket_allowed(&work.model, ext, at, u),
                None,
            )
            .while_active(&work.live);
            work.positions
                .iter()
                .map(|&p| core::bracket_ranges(b, p, &mut lookup, budget, keep))
                .collect()
        } else {
            let mut lookup = controller.update(&work.model, ext, |m, from, index| {
                tokens.scan_brackets_while(m, ext, from, index, keep)
            });
            if !keep() {
                controller = Default::default();
                continue;
            }
            work.positions
                .iter()
                .map(|&p| core::bracket_ranges(b, p, &mut lookup, budget, keep))
                .collect()
        };
        let mut ranges = Vec::with_capacity(supplied.len());
        for (&p, mut raw) in work.positions.iter().zip(supplied) {
            if !keep() {
                break;
            }
            let pos = b.position_at(p);
            raw.extend(core::word_ranges(b, pos, work.options.subwords, None));
            ranges.push(core::combine(b, pos, raw, work.options.trivia));
        }
        if keep()
            && proxy
                .send_event(Job::SelectionRanges(Computed {
                    owner: work.owner,
                    live: work.live,
                    ranges,
                }))
                .is_err()
        {
            break;
        }
    }
}
impl App {
    pub(super) fn smart_selection(&mut self, forward: bool) {
        let id = self.id();
        let owner = self.views[self.group].tabs.id;
        let opts = self.view_settings(id).smart_select;
        let d = self.docs[id].as_mut().unwrap();
        let lang = d.language_id();
        if let Some(h) = self
            .smart
            .history
            .get_mut(&owner)
            .filter(|s| s.key.options == opts && s.key.matches(d, &d.model.cursors))
        {
            d.model.cursors = h.session.step(&d.model.buffer, forward);
            d.model.stop_group();
            h.key.cursors.clone_from(&d.model.cursors);
            self.reveal();
            return;
        }
        if let Some(p) = self
            .smart
            .pending
            .get_mut(&owner)
            .filter(|p| p.key.options == opts && p.key.matches(d, &d.model.cursors))
        {
            p.steps.push(forward);
            return;
        }
        self.smart.history.remove(&owner);
        let key = SelectionState {
            identity: d.model.identity,
            version: d.model.version,
            language: lang,
            options: opts,
            cursors: d.model.cursors.clone(),
        };
        let live = Arc::new(AtomicBool::new(true));
        let work = Work {
            owner,
            model: d.model.tokenization_snapshot(),
            language: lang,
            positions: key.cursors.iter().map(|c| c.active).collect(),
            options: opts,
            live: live.clone(),
        };
        self.smart.cached = Some((id, key.identity));
        self.smart.pending.insert(
            owner,
            Pending {
                key,
                live: RequestLifetime(live),
                steps: vec![forward],
            },
        );
        let tx = self.smart.worker.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            let proxy = self.proxy.clone();
            std::thread::spawn(move || worker(rx, proxy));
            tx
        });
        if tx.send(Some(work)).is_err() {
            self.smart.pending.clear();
            self.smart.worker = None;
            self.notice("Could not compute selection ranges".into());
        }
    }
    pub(super) fn receive_selection_ranges(&mut self, result: Computed) {
        let owner = result.owner;
        if !self
            .smart
            .pending
            .get(&owner)
            .is_some_and(|p| Arc::ptr_eq(&p.live.0, &result.live))
        {
            return;
        }
        let mut p = self.smart.pending.remove(&owner).unwrap();
        let Some(group) = self.views.iter().position(|v| v.tabs.id == owner) else {
            return;
        };
        let id = self.views[group].doc;
        if p.key.options != self.view_settings(id).smart_select {
            return;
        }
        let d = self.docs[id].as_mut().unwrap();
        let current = if group == self.group {
            &d.model.cursors
        } else {
            let Some((_, cs)) = self.views[group].selections.get(&id) else {
                return;
            };
            cs
        };
        if !p.key.matches(d, current) {
            return;
        }
        let Some(mut session) = Session::new(&d.model.buffer, current, result.ranges) else {
            return;
        };
        for forward in p.steps {
            p.key.cursors = session.step(&d.model.buffer, forward);
        }
        if group == self.group {
            d.model.cursors.clone_from(&p.key.cursors);
            d.model.stop_group();
        } else {
            self.views[group]
                .selections
                .insert(id, (d.model.version, p.key.cursors.clone()));
        }
        self.smart.history.insert(
            owner,
            History {
                key: p.key,
                session,
            },
        );
        if group == self.group {
            self.reveal();
        }
        self.schedule_checkpoint(Instant::now());
    }
    pub(super) fn observe_smart_selections(&mut self) {
        if self.smart.cached.is_none()
            && self.smart.history.is_empty()
            && self.smart.pending.is_empty()
        {
            return;
        }
        let current = |owner: u64, key: &SelectionState| {
            let Some((i, v)) = self
                .views
                .iter()
                .enumerate()
                .find(|(_, v)| v.tabs.id == owner)
            else {
                return false;
            };
            let Some(d) = self.docs[v.doc].as_ref() else {
                return false;
            };
            if i == self.group {
                key.matches(d, &d.model.cursors)
            } else {
                v.selections
                    .get(&v.doc)
                    .is_some_and(|(_, cs)| key.matches(d, cs))
            }
        };
        self.smart
            .pending
            .retain(|&owner, p| current(owner, &p.key));
        self.smart
            .history
            .retain(|&owner, h| current(owner, &h.key));
        if self.smart.cached.is_some_and(|(slot, id)| {
            self.docs
                .get(slot)
                .and_then(Option::as_ref)
                .is_none_or(|d| d.model.identity != id)
        }) {
            if let Some(tx) = &self.smart.worker {
                let _ = tx.send(None);
            }
            self.smart.cached = None;
        }
    }
}
