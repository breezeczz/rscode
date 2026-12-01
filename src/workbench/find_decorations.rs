// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// editor/contrib/find/browser/findDecorations.ts.
use super::*;
use crate::editor::{
    core::{Position, Range},
    decoration_store::{DecorationId, Delta, Options},
};
use serde_json::json;
use std::sync::{Arc, LazyLock};
static MATCH: LazyLock<Arc<Options>> = LazyLock::new(|| {
    Arc::new(Options::new(
        json!({"description":"find-match","className":"findMatch","stickiness":1,"showIfCollapsed":true,"overviewRuler":{"color":{"id":"editorOverviewRuler.findMatchForeground"},"position":2},"minimap":{"color":{"id":"minimap.findMatchHighlight"},"position":1}}),
    ))
});
static CURRENT: LazyLock<Arc<Options>> = LazyLock::new(|| {
    let mut v = MATCH.attributes().clone();
    v["description"] = "current-find-match".into();
    v["className"] = "currentFindMatch".into();
    Arc::new(Options::new(v))
});
static NO_RULER: LazyLock<Arc<Options>> = LazyLock::new(|| {
    Arc::new(Options::new(
        json!({"description":"find-match-no-overview","className":"findMatch","stickiness":1,"showIfCollapsed":true}),
    ))
});
static ONLY_RULER: LazyLock<Arc<Options>> = LazyLock::new(|| {
    Arc::new(Options::new(
        json!({"description":"find-match-only-overview","stickiness":1,"overviewRuler":{"color":{"id":"editorOverviewRuler.findMatchForeground"},"position":2}}),
    ))
});
static SCOPE: LazyLock<Arc<Options>> = LazyLock::new(|| {
    Arc::new(Options::new(
        json!({"description":"find-scope","className":"findScope","isWholeLine":true}),
    ))
});
static RANGE_HIGHLIGHT: LazyLock<Arc<Options>> = LazyLock::new(|| {
    Arc::new(Options::new(
        json!({"description":"find-range-highlight","className":"rangeHighlight","isWholeLine":true}),
    ))
});
#[derive(Default)]
pub(super) struct FindDecorations {
    doc: Option<usize>,
    owner: u64,
    matches: Vec<DecorationId>,
    extra: Vec<DecorationId>,
    current: Option<DecorationId>,
    highlight: Vec<DecorationId>,
}
impl App {
    pub(super) fn clear_hits(&mut self) {
        self.hits.clear();
        let state = std::mem::take(&mut self.find_marks);
        if let Some(m) = state
            .doc
            .and_then(|id| self.docs.get_mut(id))
            .and_then(Option::as_mut)
            .map(|d| &mut d.model)
        {
            let mut ids = state.matches;
            ids.extend(state.extra);
            ids.extend(state.highlight);
            m.decorations
                .delta(&m.buffer, state.owner, &ids, &[], false);
        }
    }
    pub(super) fn install_hits(&mut self, hits: Vec<Hit>) {
        self.clear_hits();
        let id = self.id();
        let owner = self.views[self.group].tabs.id;
        let height = self
            .panes
            .get(self.group)
            .map_or(self.size.1, |r| r.h)
            .max(1.) as f64;
        let m = &mut self.docs[id].as_mut().unwrap().model;
        let b = &m.buffer;
        let mut extra = vec![];
        let marks: Vec<_> = hits
            .iter()
            .map(|hit| Delta {
                range: Range::new(b.position_at(hit.range.start), b.position_at(hit.range.end)),
                options: if hits.len() > 1000 {
                    NO_RULER.clone()
                } else {
                    MATCH.clone()
                },
            })
            .collect();
        if hits.len() > 1000 {
            let merge = (3. * b.line_count() as f64 / height).ceil().max(2.) as usize;
            let mut spans: Vec<(usize, usize)> = vec![];
            for d in &marks {
                let (a, z) = (d.range.start.line, d.range.end.line);
                if let Some(last) = spans.last_mut() {
                    if a - last.1 <= merge {
                        last.1 = z;
                        continue;
                    }
                }
                spans.push((a, z));
            }
            extra.extend(spans.into_iter().map(|(a, z)| Delta {
                range: Range::new(Position::new(a, 1), Position::new(z, 1)),
                options: ONLY_RULER.clone(),
            }));
        }
        if let Some(r) = &self.selection_scope {
            extra.push(Delta {
                range: Range::new(b.position_at(r.start), b.position_at(r.end)),
                options: SCOPE.clone(),
            });
        }
        let (matches, extra) = m.decorations.change(|store| {
            (
                store.delta(b, owner, &[], &marks, false),
                store.delta(b, owner, &[], &extra, false),
            )
        });
        self.hits = hits;
        self.find_marks = FindDecorations {
            doc: Some(id),
            owner,
            matches,
            extra,
            ..Default::default()
        };
    }
    pub(super) fn mark_current_hit(&mut self, range: std::ops::Range<usize>) {
        let id = self.id();
        if self.find_marks.doc != Some(id) {
            return;
        }
        let m = &mut self.docs[id].as_mut().unwrap().model;
        let b = &m.buffer;
        let state = &mut self.find_marks;
        let current = self
            .hits
            .iter()
            .position(|h| h.range == range)
            .and_then(|i| state.matches.get(i))
            .copied();
        m.decorations.change(|store| {
            if let Some(old) = state.current {
                store.change_options(b, old, MATCH.clone());
            }
            state.current = current;
            let mut highlight = vec![];
            if let Some(new) = current {
                store.change_options(b, new, CURRENT.clone());
                let a = b.position_at(range.start);
                let mut z = b.position_at(range.end);
                if a.line != z.line && z.column == 1 {
                    z = b.position_at(b.line_end(z.line - 1));
                }
                highlight.push(Delta {
                    range: Range::new(a, z),
                    options: RANGE_HIGHLIGHT.clone(),
                });
            }
            state.highlight = store.delta(b, state.owner, &state.highlight, &highlight, false);
        });
    }
}
