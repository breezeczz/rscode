// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// BracketMatchingController._recomputeBrackets and _updateBrackets.
use super::Lookup;
use crate::editor::{
    core::Range,
    decoration_store::{DecorationId, Delta, Options},
    model::{Cursor, TextModel},
};
use std::sync::{Arc, LazyLock};
pub fn positions(focused: bool, selections: &[Cursor]) -> Vec<usize> {
    if !focused || selections.len() > 100 {
        return vec![];
    }
    let mut result: Vec<_> = selections
        .iter()
        .filter(|c| c.anchor == c.active)
        .map(|c| c.active)
        .collect();
    result.sort_unstable();
    result
}
#[derive(Clone, Copy)]
pub struct Mark {
    pub offset: usize,
    pub overview: bool,
}
pub fn collect(
    positions: &[usize],
    mut lookup: impl FnMut(usize) -> Option<([usize; 2], bool)>,
) -> Vec<Mark> {
    let mut marks = vec![];
    for &p in positions {
        if let Some((pair, overview)) = lookup(p) {
            marks.extend(pair.map(|offset| Mark { offset, overview }))
        }
    }
    marks
}
pub fn lookup(q: &mut impl Lookup, p: usize) -> Option<([usize; 2], bool)> {
    q.matched_at(p)
        .map(|pair| (pair, true))
        .or_else(|| q.enclosing_at(p).map(|pair| (pair, false)))
}
static INLINE: LazyLock<Arc<Options>> = LazyLock::new(|| {
    Arc::new(Options::new(serde_json::json!({
        "description":"bracket-match-no-overview","className":"bracket-match","inlineClassName":"bracket-match-inline","stickiness":1
    })))
});
static OVERVIEW: LazyLock<Arc<Options>> = LazyLock::new(|| {
    let mut v = INLINE.attributes().clone();
    v["description"] = "bracket-match-overview".into();
    v["overviewRuler"] = serde_json::json!({"color":{"id":"editorOverviewRuler.bracketMatchForeground"},"position":2});
    Arc::new(Options::new(v))
});
pub fn install(
    m: &mut TextModel,
    owner: u64,
    old: &[DecorationId],
    marks: &[Mark],
) -> Vec<DecorationId> {
    let items: Vec<_> = marks
        .iter()
        .map(|v| Delta {
            range: Range::new(
                m.buffer.position_at(v.offset),
                m.buffer.position_at(v.offset + 1),
            ),
            options: if v.overview {
                OVERVIEW.clone()
            } else {
                INLINE.clone()
            },
        })
        .collect();
    m.decorations.delta(&m.buffer, owner, old, &items, false)
}
