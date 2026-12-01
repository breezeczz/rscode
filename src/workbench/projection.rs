use super::*;
use crate::editor::{
    folding::model::HiddenLines,
    view_lines::{ViewLines, WrapIndex},
};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc,
};
#[derive(Clone, PartialEq, Eq)]
pub(super) struct WrapKey {
    widths: [u32; 3],
    advanced: Option<crate::editor::wrapping::advanced::Font>,
    pub(super) viewport: Option<(u32, usize, bool)>,
    rules: crate::editor::wrapping::LineBreakRules,
    identity: u64,
    version: u64,
    columns: usize,
    injections: u64,
    pub(super) owner: u64,
}
#[derive(Default)]
pub(super) struct Projection {
    ready: Option<WrapKey>,
    pending: Option<(WrapKey, Arc<AtomicBool>)>,
    folds: Option<u64>,
    failed: Option<WrapKey>,
    provisional: bool,
    pub(super) reveal_intent: Option<(u64, u64, usize)>,
    pub lines: Arc<ViewLines>,
    pub generation: u64,
}
impl Clone for Projection {
    fn clone(&self) -> Self {
        // A new split may reuse completed rows. It owns its own layout request and cancellation.
        Self {
            ready: self.ready.clone(),
            failed: None,
            pending: None,
            provisional: self.provisional,
            reveal_intent: None,
            folds: self.folds,
            lines: self.lines.clone(),
            generation: self.generation,
        }
    }
}
impl Projection {
    pub(super) fn waiting(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn advanced(&self) -> bool {
        !self.provisional
            && self.ready.as_ref().is_some_and(|k| k.advanced.is_some())
            && self.failed.is_none()
    }
    fn clear_job(&mut self) {
        if let Some((_, flag)) = self.pending.take() {
            flag.store(true, Ordering::Relaxed);
        }
    }
    fn install(&mut self, key: WrapKey, index: Arc<WrapIndex>, folds: Option<&folding::ViewFolds>) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let empty = HiddenLines::default();
        let hidden = folds.map_or(&empty, |f| &f.model.hidden);
        self.lines = Arc::new(ViewLines::new(index, hidden));
        self.ready = Some(key);
        self.provisional = false;
        self.folds = folds.map(|f| f.generation);
        self.generation = NEXT.fetch_add(1, Ordering::Relaxed);
    }
}
impl App {
    pub(super) fn toggle_wrap(&mut self) {
        let identity = self.doc().model.identity;
        let enabled = self.effective_wrap(self.id());
        if self.wrapped.remove(&identity).is_none() {
            self.wrapped.insert(identity, !enabled);
        }
        self.views[self.group].left = 0;
        self.reveal();
    }
    pub(super) fn prepare_line_breaks(&mut self, g: usize, width: f32) {
        let mut settings = self.prepare_margin(g);
        let view = &mut self.views[g];
        let model = &self.docs[view.doc].as_ref().unwrap().model;
        let b = &model.buffer;
        let gutter = view.margin.geometry.content_left;
        let viewport =
            ((width - gutter - minimap::width(width - gutter, view.metrics.half) as f32 - 14. - 2.)
                / view.metrics.half)
                .floor()
                .max(1.) as usize;
        let columns = if model.large {
            0
        } else {
            settings.wrapping_column(viewport, self.wrapped.get(&model.identity).copied())
        };
        if columns != 0 {
            view.left = view
                .left
                .min(columns.saturating_sub(viewport).max(view.wrap_scroll_limit));
        }
        let widths = [
            f64::from(view.metrics.half),
            f64::from(view.metrics.full),
            f64::from(settings.font.size),
        ];
        settings.wrap_rules.two_cell = settings.two_cell && view.metrics.monospace;
        let advanced = (settings.advanced_wrap
            && columns != 0
            && (b.len() > 1 || model.decorations.has_injections()))
        .then(|| crate::editor::wrapping::advanced::Font {
            base: settings.font.clone(),
            space: f64::from(view.metrics.space),
        });
        use crate::editor::view_settings::Wrap;
        let mode = self
            .wrapped
            .get(&model.identity)
            .map_or(
                settings.wrap,
                |enabled| if *enabled { Wrap::On } else { Wrap::Off },
            );
        let viewport = if advanced.is_some() && matches!(mode, Wrap::On | Wrap::Bounded) {
            Some((
                (width - gutter).to_bits(),
                if mode == Wrap::Bounded {
                    settings.wrap_column
                } else {
                    usize::MAX
                },
                settings.wrap_indicator,
            ))
        } else {
            None
        };
        if advanced.is_some() {
            settings.wrap_rules.two_cell = settings.two_cell;
        }
        let key = WrapKey {
            viewport,
            advanced,
            rules: settings.wrap_rules,
            widths: [
                view.metrics.half.to_bits(),
                view.metrics.full.to_bits(),
                settings.font.size.to_bits(),
            ],
            identity: model.identity,
            injections: if !model.large && model.decorations.has_injections() {
                model.decorations.injection_revision
            } else {
                0
            },
            owner: view.tabs.id,
            version: model.version,
            columns,
        };
        let folds = view.folds.get(&view.doc);
        let fold_version = folds.map(|f| f.generation);
        let layout = &mut view.projection;
        if layout.failed.as_ref() == Some(&key) {
            return;
        }
        layout.failed = None;
        if !layout.provisional && layout.ready.as_ref() == Some(&key) {
            layout.clear_job();
            if layout.folds != fold_version {
                let empty = HiddenLines::default();
                if layout.lines.model_hidden() == folds.map_or(&empty, |f| &f.model.hidden) {
                    layout.folds = fold_version;
                } else {
                    layout.install(key, layout.lines.wrap.clone(), folds);
                }
            }
            return;
        }
        if layout.pending.as_ref().is_some_and(|p| p.0 == key) {
            return;
        }
        layout.clear_job();
        if columns == 0 && key.injections == 0 {
            layout.install(key, Arc::default(), folds);
            return;
        }
        let injections = model.decorations.snapshot_injections(b, view.tabs.id);
        if let Some(font) = &key.advanced {
            let previous = layout
                .ready
                .as_ref()
                .filter(|old| {
                    !layout.provisional
                        && old.widths == key.widths
                        && old.rules == key.rules
                        && old.columns == columns
                        && old.advanced == key.advanced
                        && old.identity == key.identity
                        && old.version + 1 == key.version
                        && old.injections == 0
                        && key.injections == 0
                })
                .and_then(|_| model.last_event.clone())
                .map(|e| (layout.lines.wrap.clone(), e));
            let cancel = Arc::new(AtomicBool::new(false));
            layout.pending = Some((key.clone(), cancel.clone()));
            if layout
                .ready
                .as_ref()
                .is_none_or(|old| old.identity != key.identity || old.version != key.version)
            {
                let interim = layout
                    .ready
                    .as_ref()
                    .filter(|k| {
                        k.identity == key.identity
                            && k.version + 1 == key.version
                            && k.injections == 0
                            && key.injections == 0
                    })
                    .and(model.last_event.as_ref())
                    .and_then(|event| layout.lines.wrap.provisional(b, event));
                layout.install(
                    key.clone(),
                    interim.map(Arc::new).unwrap_or_default(),
                    folds,
                );
                layout.provisional = true;
            }
            let profile = self
                .session
                .as_ref()
                .map(|s| s.data_dir.clone())
                .unwrap_or_else(|| std::env::temp_dir().join("rsCode-layout-cache"))
                .join("Cache/advanced-wrap");
            let job = advanced_wrap::Work {
                key: key.clone(),
                config: crate::editor::wrapping::advanced::Config {
                    font: font.clone(),
                    widths,
                    columns,
                    rules: key.rules.clone(),
                },
                buffer: b.clone(),
                injections,
                previous,
                cancel,
            };
            if let Err(e) = self.advanced_wrap.submit(job, profile, self.proxy.clone()) {
                self.wrap_failed(key, e);
            }
            return;
        }
        if layout.ready.as_ref().is_some_and(|old| {
            old.advanced.is_none()
                && key.injections == 0
                && old.injections == 0
                && old.identity == key.identity
                && old.widths == key.widths
                && old.rules == key.rules
                && old.columns == columns
                && old.version + 1 == key.version
        }) {
            if let Some(event) = &model.last_event {
                let mut index = std::mem::take(&mut Arc::make_mut(&mut layout.lines).wrap);
                if Arc::make_mut(&mut index).update(b, event) {
                    layout.install(key, index, folds);
                    return;
                }
            }
        }
        let previous = layout
            .ready
            .as_ref()
            .filter(|old| {
                old.advanced.is_none()
                    && old.injections == key.injections
                    && old.owner == key.owner
                    && old.identity == key.identity
                    && old.version == key.version
                    && old.columns > 0
            })
            .map(|_| layout.lines.wrap.clone());
        if b.len() < 100_000 {
            let index = WrapIndex::with_rules(
                b,
                columns,
                previous.as_deref(),
                &injections,
                widths,
                &key.rules,
                || true,
            )
            .unwrap();
            layout.install(key, Arc::new(index), folds);
        } else {
            let flag = Arc::new(AtomicBool::new(false));
            let stop = flag.clone();
            layout.pending = Some((key.clone(), flag));
            // Use a valid projection of the current document while the new breaks are being computed.
            layout.install(
                WrapKey {
                    columns: 0,
                    ..key.clone()
                },
                Arc::default(),
                folds,
            );
            let buffer = b.clone();
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                if let Some(index) = WrapIndex::with_rules(
                    &buffer,
                    columns,
                    previous.as_deref(),
                    &injections,
                    widths,
                    &key.rules,
                    || !stop.load(Ordering::Relaxed),
                ) {
                    let _ = proxy.send_event(Job::Wrapped(key, Arc::new(index)));
                }
            });
        }
    }
    pub(super) fn receive_measured(
        &mut self,
        key: WrapKey,
        ticket: Arc<AtomicBool>,
        result: Result<Arc<WrapIndex>, String>,
    ) {
        if self.views.iter().any(|v| {
            v.projection
                .pending
                .as_ref()
                .is_some_and(|(k, t)| *k == key && Arc::ptr_eq(t, &ticket))
        }) {
            match result {
                Ok(index) => self.receive_wrap(key, index),
                Err(error) => self.wrap_failed(key, error),
            }
        }
    }
    pub(super) fn retire_advanced_layout(&mut self) {
        if !self.advanced_wrap.started() {
            return;
        }
        self.advanced_wrap.retain_jobs(|owner, t| {
            self.views.iter().any(|v| {
                v.tabs.id == owner
                    && v.projection
                        .pending
                        .as_ref()
                        .is_some_and(|(_, p)| Arc::ptr_eq(p, t))
            })
        });
        if !self.views.iter().any(|v| {
            v.projection
                .pending
                .as_ref()
                .is_some_and(|p| p.0.advanced.is_some())
                || v.projection
                    .ready
                    .as_ref()
                    .is_some_and(|k| k.advanced.is_some())
        }) {
            self.advanced_wrap.stop();
        }
    }
    pub(super) fn wrap_failed(&mut self, key: WrapKey, error: String) {
        let mut report = false;
        for v in &mut self.views {
            if v.projection.pending.as_ref().is_some_and(|p| p.0 == key) {
                v.projection.clear_job();
                let m = &self.docs[v.doc].as_ref().unwrap().model;
                let index = if key.injections == 0 {
                    Arc::default()
                } else {
                    Arc::new(
                        WrapIndex::with_injections(
                            &m.buffer,
                            0,
                            None,
                            &m.decorations.snapshot_injections(&m.buffer, v.tabs.id),
                            || true,
                        )
                        .unwrap(),
                    )
                };
                v.projection.install(
                    WrapKey {
                        advanced: None,
                        columns: 0,
                        ..key.clone()
                    },
                    index,
                    v.folds.get(&v.doc),
                );
                v.projection.failed = Some(key.clone());
                report = true;
            }
        }
        if report {
            self.notice(format!("Advanced wrapping failed in WebView2: {error}"));
        }
    }
    pub(super) fn receive_wrap(&mut self, key: WrapKey, index: Arc<WrapIndex>) {
        let mut reveal = None;
        let mut published = false;
        for (g, v) in self.views.iter_mut().enumerate() {
            if v.projection.pending.as_ref().is_some_and(|p| p.0 == key) {
                v.projection.clear_job();
                let current = &self.docs[v.doc].as_ref().unwrap().model;
                if current.identity == key.identity && current.version == key.version {
                    v.projection
                        .install(key.clone(), index.clone(), v.folds.get(&v.doc));
                    published = true;
                    let intent = v
                        .projection
                        .reveal_intent
                        .take()
                        .filter(|(id, version, _)| *id == key.identity && *version == key.version);
                    if g == self.group && !v.restoring_viewport() {
                        reveal = intent.map(|(_, _, at)| at);
                    }
                }
            }
        }
        if let Some(at) = reveal {
            self.reveal_at(at);
        }
        if published {
            self.schedule_checkpoint(Instant::now());
        }
    }
}
