use super::*;
use crate::editor::folding::debounce::FoldingDebounce;
use crate::editor::folding::{
    model::{FoldCommand, FoldingModel},
    regions::FoldingRegions,
    FoldingState, Provider,
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;
#[derive(Default, Clone)]
pub(super) struct ViewFolds {
    pub model: Arc<FoldingModel>,
    identity: u64,
    ready: Option<Request>,
    folded_imports: bool,
    observed: u64,
    pub generation: u64,
    queued: Vec<(FoldCommand, Option<usize>)>,
    reveal_pending: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Request {
    version: u64,
    provider: Provider,
    lang: &'static str,
    limit: usize,
    has_syntax: bool,
    tab: usize,
}
#[derive(Default)]
pub(super) struct ProviderCache {
    entries: HashMap<u64, Entry>,
    timing: FoldingDebounce,
    deadline: Option<Instant>,
}
struct Entry {
    doc: usize,
    request: Request,
    phase: Phase,
}
enum Phase {
    Waiting(Instant),
    Running(Arc<AtomicBool>),
    Ready(Arc<FoldingRegions>),
}
impl Drop for Phase {
    fn drop(&mut self) {
        if let Self::Running(cancel) = self {
            cancel.store(true, Ordering::Release);
        }
    }
}
pub(super) struct ComputedFolds {
    doc: usize,
    identity: u64,
    request: Request,
    cancel: Arc<AtomicBool>,
    elapsed: Duration,
    regions: Arc<FoldingRegions>,
}

fn generation() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
impl ViewFolds {
    pub(super) fn save_state(&self, m: &TextModel, cache: &ProviderCache) -> FoldingState {
        let previous = self.ready.map(|r| r.provider);
        let provider = match cache.entries.get(&m.identity) {
            Some(entry) if matches!(entry.phase, Phase::Waiting(_)) => {
                previous.filter(|p| *p == entry.request.provider)
            }
            Some(entry) => Some(entry.request.provider),
            None => previous,
        };
        FoldingState::capture(&self.model, &m.buffer, provider, self.folded_imports)
    }
    pub(super) fn restore(
        m: &TextModel,
        mem: &[crate::editor::folding::model::Memento],
        folded_imports: bool,
    ) -> Self {
        let mut state = FoldingModel::default();
        state.restore(&m.buffer, mem);
        Self {
            identity: m.identity,
            observed: m.version,
            folded_imports,
            generation: generation(),
            model: Arc::new(state),
            ..Default::default()
        }
    }
}
impl App {
    pub(super) fn observe_fold_edit(
        &mut self,
        id: usize,
        ev: &crate::editor::model::ContentChanged,
    ) {
        for v in &mut self.views {
            if let Some(f) = v.folds.get_mut(&id) {
                if f.observed + 1 == ev.version {
                    Arc::make_mut(&mut f.model).accept_event(ev);
                    f.observed = ev.version;
                }
            }
        }
    }
    pub(super) fn fold_binding(
        &mut self,
        ctrl: bool,
        shift: bool,
        alt: bool,
        ch: &str,
        event: &winit::event::KeyEvent,
    ) -> bool {
        use winit::keyboard::{KeyCode, PhysicalKey};
        if matches!(
            event.logical_key,
            winit::keyboard::Key::Named(
                winit::keyboard::NamedKey::Control
                    | winit::keyboard::NamedKey::Shift
                    | winit::keyboard::NamedKey::Alt
                    | winit::keyboard::NamedKey::Meta
            )
        ) {
            return false;
        }
        if self.focus.is_some() || alt {
            return false;
        }
        if ctrl && !shift && ch == "k" {
            self.fold_chord = Some(Instant::now());
            return true;
        }
        let cmd = if let Some(_time) = self
            .fold_chord
            .take()
            .filter(|t| t.elapsed().as_secs() < 5 && ctrl)
        {
            match event.physical_key {
                PhysicalKey::Code(KeyCode::BracketLeft) => Some(FoldCommand::Recursive(true)),
                PhysicalKey::Code(KeyCode::BracketRight) => Some(FoldCommand::Recursive(false)),
                _ => match ch {
                    "l" => Some(if shift {
                        FoldCommand::ToggleRecursive
                    } else {
                        FoldCommand::Toggle
                    }),
                    "/" => Some(FoldCommand::Comments),
                    "8" => Some(FoldCommand::Regions(true)),
                    "9" => Some(FoldCommand::Regions(false)),
                    "0" => Some(FoldCommand::All(true)),
                    "j" => Some(FoldCommand::All(false)),
                    "-" => Some(FoldCommand::Except(true)),
                    "=" => Some(FoldCommand::Except(false)),
                    "," => Some(FoldCommand::Create),
                    "." => Some(FoldCommand::Remove),
                    _ => ch
                        .parse::<usize>()
                        .ok()
                        .filter(|n| (1..=7).contains(n))
                        .map(FoldCommand::Level),
                },
            }
        } else if ctrl && shift {
            match event.physical_key {
                PhysicalKey::Code(KeyCode::BracketLeft) => Some(FoldCommand::Fold),
                PhysicalKey::Code(KeyCode::BracketRight) => Some(FoldCommand::Unfold),
                _ => None,
            }
        } else {
            None
        };
        if let Some(cmd) = cmd {
            self.run_fold(cmd, None);
            true
        } else {
            false
        }
    }

    pub(super) fn ensure_folds(&mut self, group: usize) {
        let id = self.views[group].doc;
        let doc = self.docs[id].as_ref().unwrap();
        let m = &doc.model;
        let config = self.view_settings(id).folding;
        if m.large || !config.enabled {
            self.views[group].folds.remove(&id);
            self.fold_cache.entries.remove(&m.identity);
            return;
        }
        let lang = doc.language_id();
        let request = Request {
            tab: m.indentation.tab_size,
            version: m.version,
            provider: Provider::for_extension(lang, config.indentation_only),
            lang,
            has_syntax: Provider::for_extension(lang, false) == Provider::Syntax,
            limit: config.maximum_regions,
        };
        let identity = m.identity;
        let version = m.version;
        let f = self.views[group].folds.entry(id).or_default();
        if f.identity != identity || f.ready.is_some_and(|r| r.limit != request.limit) {
            *f = ViewFolds {
                identity,
                ..Default::default()
            };
        }
        if f.observed != version {
            if let Some(event) = m
                .last_event
                .as_ref()
                .filter(|e| e.version == f.observed + 1)
            {
                Arc::make_mut(&mut f.model).accept_event(event);
            } else if f.observed != 0 {
                f.model = Arc::default();
            }
            f.observed = version;
        }
        if f.ready == Some(request)
            && self
                .fold_cache
                .entries
                .get(&identity)
                .is_some_and(|e| e.request == request && matches!(e.phase, Phase::Ready(_)))
        {
            self.apply_pending_folds(group, id);
            return;
        }
        if let Some(entry) = self
            .fold_cache
            .entries
            .get(&identity)
            .filter(|e| e.request == request)
        {
            if let Phase::Ready(provided) = &entry.phase {
                let selected: Vec<_> = if group == self.group {
                    m.cursors
                        .iter()
                        .map(|c| m.buffer.position_at(c.range().start).line)
                        .collect()
                } else {
                    self.views[group]
                        .selections
                        .get(&id)
                        .into_iter()
                        .flat_map(|(_, c)| c)
                        .map(|c| m.buffer.position_at(c.range().start).line)
                        .collect()
                };
                let f = self.views[group].folds.get_mut(&id).unwrap();
                let current = Arc::make_mut(&mut f.model);
                current.update_from_provider(
                    &m.buffer,
                    provided,
                    &selected,
                    config.fold_imports,
                    &mut f.folded_imports,
                );
                f.ready = Some(request);
                f.generation = generation();
                self.apply_pending_folds(group, id);
            }
            return;
        }
        let due = Instant::now() + self.fold_cache.timing.delay(identity, request.has_syntax);
        self.fold_cache.entries.insert(
            identity,
            Entry {
                doc: id,
                request,
                phase: Phase::Waiting(due),
            },
        );
        self.fold_cache.deadline = Some(self.fold_cache.deadline.map_or(due, |old| old.min(due)));
    }
    fn apply_pending_folds(&mut self, group: usize, id: usize) {
        if group != self.group {
            return;
        }
        let f = self.views[group].folds.get_mut(&id).unwrap();
        let reveal = std::mem::take(&mut f.reveal_pending);
        let queued = std::mem::take(&mut f.queued);
        if reveal {
            self.reveal_folded_selections();
        }
        for (cmd, at) in queued {
            self.run_fold(cmd, at);
        }
    }
    pub(super) fn poll_folds(&mut self, now: Instant) -> Option<Instant> {
        let deadline = self.fold_cache.deadline?;
        if deadline > now {
            return Some(deadline);
        }
        let mut next = None;
        self.fold_cache.entries.retain(|&identity, entry| {
            let Phase::Waiting(at) = entry.phase else {
                return true;
            };
            if at > now {
                next = Some(next.map_or(at, |old: Instant| old.min(at)));
                return true;
            }
            let id = entry.doc;
            let request = entry.request;
            let Some(doc) = self
                .docs
                .get(id)
                .and_then(Option::as_ref)
                .filter(|d| d.model.identity == identity && d.model.version == request.version)
            else {
                return false;
            };
            let text = doc.model.buffer.clone();
            let cancel = Arc::new(AtomicBool::new(false));
            entry.phase = Phase::Running(cancel.clone());
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                let started = Instant::now();
                if let Some(regions) = request.provider.compute_for_language(
                    request.lang,
                    &text,
                    request.limit,
                    request.tab,
                    || !cancel.load(Ordering::Acquire),
                ) {
                    let _ = proxy.send_event(Job::Folds(ComputedFolds {
                        doc: id,
                        identity,
                        request,
                        cancel,
                        elapsed: started.elapsed(),
                        regions: Arc::new(regions),
                    }));
                }
            });
            true
        });
        self.fold_cache.deadline = next;
        next
    }
    pub(super) fn receive_folds(&mut self, result: ComputedFolds) {
        let ComputedFolds {
            doc: id,
            identity,
            request,
            cancel,
            elapsed,
            regions,
        } = result;
        let Some(entry) = self.fold_cache.entries.get_mut(&identity) else {
            return;
        };
        if !matches!(&entry.phase,Phase::Running(active) if Arc::ptr_eq(active,&cancel)) {
            return;
        }
        let Some(doc) = self.docs.get(id).and_then(Option::as_ref) else {
            return;
        };
        if doc.model.identity != identity {
            return;
        }
        if doc.model.version == request.version {
            self.fold_cache
                .timing
                .update(identity, request.has_syntax, elapsed);
            entry.phase = Phase::Ready(regions);
        } else {
            self.fold_cache.entries.remove(&identity);
        }
        for g in 0..self.views.len() {
            if self.views[g].doc == id {
                self.ensure_folds(g);
            }
        }
        self.schedule_checkpoint(Instant::now());
    }
    pub(super) fn folding_pending(&self) -> bool {
        self.views.iter().any(|v| {
            self.docs[v.doc].as_ref().is_some_and(|d| {
                self.fold_cache
                    .entries
                    .get(&d.model.identity)
                    .is_some_and(|e| !matches!(e.phase, Phase::Ready(_)))
            })
        })
    }
    pub(super) fn forget_folds(&mut self, id: usize, identity: u64) {
        self.fold_cache.entries.remove(&identity);
        for v in &mut self.views {
            v.folds.remove(&id);
        }
    }
    pub(super) fn arm_fold(&mut self, g: usize, line: usize, icon: bool, middle: bool) {
        self.focus_group(g);
        self.fold_press = Some((
            self.views[g].tabs.id,
            self.doc().model.identity,
            line,
            icon,
            middle,
        ));
    }
    pub(super) fn fold_target(&self) -> Option<(usize, usize, bool)> {
        let (x, y) = self.mouse;
        self.zones
            .iter()
            .rev()
            .find(|(r, _)| r.hit(x, y))
            .and_then(|(_, a)| match *a {
                Action::FoldGutter(g, line) => Some((g, line, true)),
                Action::FoldPlaceholder(g, line) => Some((g, line, false)),
                _ => None,
            })
    }
    pub(super) fn release_fold(&mut self) {
        if let Some((id, model, line, icon, middle)) = self.fold_press.take() {
            if self.views[self.group].tabs.id == id
                && self.doc().model.identity == model
                && self.fold_target() == Some((self.group, line, icon))
            {
                self.run_fold(
                    FoldCommand::Mouse {
                        recursive: middle || self.mods.shift_key(),
                        surrounding: self.mods.alt_key(),
                    },
                    Some(line),
                );
            }
        }
    }
    pub(super) fn run_fold(&mut self, cmd: FoldCommand, at: Option<usize>) {
        if self.doc().model.large || !self.view_settings(self.id()).folding.enabled {
            return;
        }
        let g = self.group;
        self.ensure_folds(g);
        let id = self.id();
        let f = self.views[g].folds.get_mut(&id).unwrap();
        let doc = self.docs[id].as_mut().unwrap();
        if !self
            .fold_cache
            .entries
            .get(&doc.model.identity)
            .is_some_and(|e| {
                f.ready == Some(e.request)
                    && e.request.version == doc.model.version
                    && matches!(e.phase, Phase::Ready(_))
            })
        {
            f.queued.push((cmd, at));
            return;
        }
        let is_rust = doc.language_id() == "rust";
        let model = &mut doc.model;
        let b = &model.buffer;
        let folding = Arc::make_mut(&mut f.model);
        let lines: Vec<_> = at.map(|l| vec![l]).unwrap_or_else(|| {
            model
                .cursors
                .iter()
                .map(|c| b.position_at(c.range().start).line)
                .collect()
        });
        match cmd {
            FoldCommand::Fold => folding.nearest_up(true, &lines),
            FoldCommand::Unfold => folding.levels_down(false, 1, &lines),
            FoldCommand::Toggle | FoldCommand::ToggleRecursive => {
                folding.toggle_at(cmd == FoldCommand::ToggleRecursive, &lines)
            }
            FoldCommand::Mouse {
                recursive,
                surrounding,
            } => {
                if let Some(line) = at {
                    folding.click(line, recursive, surrounding)
                }
            }
            FoldCommand::All(state) => folding.levels_down(state, usize::MAX, &[]),
            FoldCommand::Recursive(state) => folding.levels_down(state, usize::MAX, &lines),
            FoldCommand::Except(state) => folding.except(state, &lines),
            FoldCommand::Level(n) => folding.at_level(n, true, &lines),
            FoldCommand::Imports => folding.by_type("imports", None),
            FoldCommand::Regions(state) => {
                if is_rust {
                    folding.matching(
                        b,
                        &regress::Regex::new(r"^\s*//\s*#?region\b").unwrap(),
                        state,
                    )
                } else {
                    folding.by_type("region", Some(state))
                }
            }
            FoldCommand::Comments => {
                if is_rust {
                    folding.matching(b, &regress::Regex::new(r"^\s*/\*").unwrap(), true)
                } else {
                    folding.by_type("comment", Some(true))
                }
            }
            FoldCommand::Create => folding.create(b, &mut model.cursors),
            FoldCommand::Remove => {
                folding.remove_manual(b, &model.cursors);
                if let Some(Entry {
                    phase: Phase::Ready(provider),
                    ..
                }) = self.fold_cache.entries.get(&model.identity)
                {
                    folding.track(b);
                    folding.update(b, provider, &lines);
                }
            }
            FoldCommand::Parent | FoldCommand::Previous | FoldCommand::Next => {
                if let Some(line) = folding.navigate(cmd, lines[0]) {
                    let dest = b.line_start(line);
                    model.cursors = vec![Cursor::at(dest)];
                    folding.reveal(line);
                }
            }
        }
        folding.hidden.adjust(b, &mut model.cursors);
        folding.track(b);
        f.generation = generation();
        model.stop_group();
        self.focus = None;
        if let Some(line) = at {
            let offset = self.doc().model.buffer.line_start(line);
            self.reveal_at(offset);
        } else {
            self.reveal();
        }
    }
    pub(super) fn reveal_folded_selections(&mut self) {
        let id = self.id();
        let Some(f) = self.views[self.group].folds.get_mut(&id) else {
            return;
        };
        if f.model.hidden.spans().next().is_none() {
            return;
        }
        let m = &self.docs[id].as_ref().unwrap().model;
        if f.ready.is_none_or(|r| r.version != m.version) {
            f.reveal_pending = true;
            return;
        }
        let anchors = m
            .cursors
            .iter()
            .map(|c| m.buffer.position_at(c.anchor).line);
        if !anchors
            .clone()
            .any(|l| f.model.hidden.hidden_header(l).is_some())
        {
            return;
        }
        let folding = Arc::make_mut(&mut f.model);
        if folding.reveal_anchors(anchors) {
            folding.track(&m.buffer);
            f.generation = generation();
        }
    }
}
