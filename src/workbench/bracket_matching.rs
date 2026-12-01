// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// bracketMatching.ts schedules decoration updates after cursor, focus and model changes.
use super::*;
use crate::editor::{
    brackets::{
        highlights::{self, Mark},
        legacy::{Scanner, MAX_AST_LENGTH},
        Controller,
    },
    decoration_store::DecorationId,
};
use std::{sync::mpsc, time::Duration};

#[derive(Clone, PartialEq, Eq)]
struct Key {
    doc: usize,
    identity: u64,
    version: u64,
    owner: u64,
    ext: String,
    positions: Vec<usize>,
}
struct Work {
    revision: u64,
    model: TextModel,
    ext: String,
    positions: Vec<usize>,
}
#[derive(Default)]
pub(super) struct BracketMarks {
    key: Option<Key>,
    revision: u64,
    due: Option<Instant>,
    worker: Option<mpsc::Sender<Option<Work>>>,
    installed: Option<(usize, u64, Vec<DecorationId>)>,
}
impl BracketMarks {
    pub(super) fn installed(&self) -> bool {
        self.installed.is_some()
    }
}
fn worker(rx: mpsc::Receiver<Option<Work>>, proxy: winit::event_loop::EventLoopProxy<Job>) {
    let mut tokens = syntax::Tokens::default();
    let mut controller = Controller::default();
    let mut identity = None;
    while let Ok(mut work) = rx.recv() {
        // Only the newest cursor/model snapshot can still affect the visible editor.
        for newer in rx.try_iter() {
            work = newer;
        }
        let Some(work) = work else {
            tokens = Default::default();
            controller = Default::default();
            identity = None;
            continue;
        };
        let Work {
            revision,
            model,
            ext,
            positions,
        } = work;
        if identity != Some(model.identity) {
            tokens = Default::default();
            controller = Default::default();
            identity = Some(model.identity);
        }
        let marks = if model.buffer.len() > MAX_AST_LENGTH {
            highlights::collect(&positions, |p| {
                let mut q = Scanner::new(
                    &model.buffer,
                    |at, u| tokens.bracket_allowed(&model, &ext, at, u),
                    Some(Instant::now() + Duration::from_millis(20)),
                );
                highlights::lookup(&mut q, p)
            })
        } else {
            let mut index = controller.update(&model, &ext, |m, first, i| {
                tokens.scan_brackets(m, &ext, first, i)
            });
            highlights::collect(&positions, |p| highlights::lookup(&mut index, p))
        };
        if proxy
            .send_event(Job::BracketMarks(revision, marks))
            .is_err()
        {
            break;
        }
    }
}
impl App {
    fn wanted_brackets(&self) -> Option<Key> {
        let capture_focus = self
            .layout_check
            .as_ref()
            .is_some_and(|c| c.scene == "brackets");
        let focused = (capture_focus || self.window.as_ref().is_some_and(Window::has_focus))
            && self.focus.is_none()
            && !self.palette;
        let doc = self.doc();
        let positions = highlights::positions(focused, &doc.model.cursors);
        if positions.is_empty() {
            return None;
        }
        let ext = doc.language_ext().to_owned();
        Some(Key {
            doc: self.id(),
            identity: doc.model.identity,
            version: doc.model.version,
            owner: self.views[self.group].tabs.id,
            positions,
            ext,
        })
    }
    pub(super) fn poll_brackets(&mut self, now: Instant) -> Option<Instant> {
        let key = self.wanted_brackets();
        if self.bracket_marks.key != key {
            self.bracket_marks.key = key;
            self.bracket_marks.revision += 1;
            self.bracket_marks.due = Some(now + Duration::from_millis(50));
        }
        let at = self.bracket_marks.due?;
        if at > now {
            return Some(at);
        }
        self.bracket_marks.due = None;
        let state = &mut self.bracket_marks;
        if let Some(key) = &state.key {
            let tx = state.worker.get_or_insert_with(|| {
                let (tx, rx) = mpsc::channel();
                let proxy = self.proxy.clone();
                std::thread::spawn(move || worker(rx, proxy));
                tx
            });
            let model = self.docs[key.doc]
                .as_ref()
                .unwrap()
                .model
                .tokenization_snapshot();
            let _ = tx.send(Some(Work {
                revision: state.revision,
                model,
                ext: key.ext.clone(),
                positions: key.positions.clone(),
            }));
        } else {
            if let Some(tx) = &state.worker {
                let _ = tx.send(None);
            }
            let revision = state.revision;
            self.receive_brackets(revision, vec![]);
            self.redraw();
        }
        None
    }
    pub(super) fn receive_brackets(&mut self, revision: u64, marks: Vec<Mark>) {
        if revision != self.bracket_marks.revision
            || self.wanted_brackets() != self.bracket_marks.key
        {
            return;
        }
        let mut old = vec![];
        if let Some((id, owner, ids)) = self.bracket_marks.installed.take() {
            if self
                .bracket_marks
                .key
                .as_ref()
                .is_some_and(|k| k.doc == id && k.owner == owner)
            {
                old = ids;
            } else if let Some(Some(doc)) = self.docs.get_mut(id) {
                highlights::install(&mut doc.model, owner, &ids, &[]);
            }
        }
        if let Some(key) = &self.bracket_marks.key {
            let m = &mut self.docs[key.doc].as_mut().unwrap().model;
            let ids = highlights::install(m, key.owner, &old, &marks);
            self.bracket_marks.installed = Some((key.doc, key.owner, ids));
        }
    }
}
