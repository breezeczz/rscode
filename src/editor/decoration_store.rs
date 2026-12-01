// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// TextModel._deltaDecorationsImpl, DecorationsTrees and ModelDecorationOptions.
use super::{
    core::Range as ModelRange, decorations::Stickiness, interval_tree::IntervalTree,
    piece_tree::PieceTree,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeSet, HashMap},
    ops::Range,
    sync::Arc,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DecorationId {
    pub model: u64,
    pub local: u64,
}
#[derive(Debug)]
pub struct Options {
    values: Value,
    sticky: Stickiness,
    tree: usize,
    pub affects_font: bool,
}
fn truth(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|v| v != 0.),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
impl Options {
    pub fn new(mut raw: Value) -> Self {
        if !raw.is_object() {
            raw = json!({});
        }
        for key in [
            "className",
            "blockClassName",
            "glyphMarginClassName",
            "linesDecorationsClassName",
            "firstLineDecorationClassName",
            "marginClassName",
            "inlineClassName",
            "lineNumberClassName",
            "beforeContentClassName",
            "afterContentClassName",
        ] {
            if let Some(s) = raw[key].as_str() {
                raw[key] = if s.is_empty() {
                    Value::Null
                } else {
                    s.chars()
                        .map(|c| {
                            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                                c
                            } else {
                                ' '
                            }
                        })
                        .collect::<String>()
                        .into()
                };
            }
        }
        let sticky = match raw["stickiness"].as_u64() {
            Some(1) => Stickiness::Never,
            Some(2) => Stickiness::Before,
            Some(3) => Stickiness::After,
            _ => Stickiness::Always,
        };
        raw["stickiness"] = (sticky as u8).into();
        for key in [
            "isWholeLine",
            "showIfCollapsed",
            "collapseOnReplaceEdit",
            "inlineClassNameAffectsLetterSpacing",
            "hideInCommentTokens",
            "hideInStringTokens",
        ] {
            raw[key] = truth(&raw[key]).into();
        }
        let affects_font = ["fontSize", "fontFamily", "fontWeight", "fontStyle"]
            .iter()
            .any(|&k| truth(&raw[k]));
        raw["affectsFont"] = affects_font.into();
        if let Some(v) = raw["lineHeight"].as_f64() {
            raw["lineHeight"] = if v == 0. {
                Value::Null
            } else {
                json!(v.min(300.))
            };
        }
        for key in ["before", "after"] {
            if let Some(v) = raw[key].as_object_mut() {
                if !v
                    .get("widthInEm")
                    .and_then(Value::as_f64)
                    .is_some_and(|w| w.is_finite() && w >= 0.)
                {
                    v.remove("widthInEm");
                }
                for k in ["tokens", "inlineClassName", "attachedData", "cursorStops"] {
                    v.entry(k).or_insert(Value::Null);
                }
                v.entry("content").or_insert("".into());
                v.entry("inlineClassNameAffectsLetterSpacing")
                    .or_insert(false.into());
            }
        }
        let tree = if truth(&raw["before"]) || truth(&raw["after"]) {
            2
        } else if truth(&raw["overviewRuler"]["color"]) {
            1
        } else {
            0
        };
        Self {
            values: raw,
            sticky,
            tree,
            affects_font,
        }
    }
    pub fn attributes(&self) -> &Value {
        &self.values
    }
    pub fn class(&self) -> Option<&str> {
        self.values["className"].as_str()
    }
    pub fn flag(&self, key: &str) -> bool {
        truth(&self.values[key])
    }
}
#[derive(Clone)]
pub struct Delta {
    pub range: ModelRange,
    pub options: Arc<Options>,
}
pub struct Decoration<'a> {
    pub id: DecorationId,
    pub owner: u64,
    pub range: Range<usize>,
    pub options: &'a Options,
}
#[derive(Default, Clone, Copy)]
pub struct Filter {
    pub owner: u64,
    pub exclude_validation: bool,
    pub exclude_font: bool,
    pub margin_only: bool,
    pub overview_only: bool,
    pub injected_only: bool,
}
#[derive(Debug, Clone, Default)]
pub struct Changed {
    pub minimap: bool,
    pub ruler: bool,
    pub margin: bool,
    pub numbers: bool,
    pub injected_lines: BTreeSet<usize>,
    pub font_lines: BTreeSet<usize>,
    pub height_lines: BTreeSet<usize>,
}
impl Changed {
    fn record(&mut self, b: &PieceTree, r: &Range<usize>, options: &Options) {
        self.minimap |= truth(&options.values["minimap"]["position"]);
        self.ruler |= truth(&options.values["overviewRuler"]["color"]);
        self.margin |= options.flag("glyphMarginClassName");
        self.numbers |= options.flag("lineNumberClassName");
        if options.flag("before") {
            self.injected_lines.insert(b.position_at(r.start).line);
        }
        if options.flag("after") {
            self.injected_lines.insert(b.position_at(r.end).line);
        }
        if options.affects_font {
            self.font_lines.insert(b.position_at(r.start).line);
        }
        if options.flag("lineHeight") {
            self.height_lines.insert(b.position_at(r.start).line);
        }
    }
}
struct Entry {
    owner: u64,
    options: Arc<Options>,
}
pub struct DecorationStore {
    model: u64,
    next: u64,
    trees: [IntervalTree; 3],
    entries: HashMap<u64, Entry>,
    pub revision: u64,
    pub injection_revision: u64,
    pub glyph_revision: u64,
    glyph_ids: BTreeSet<u64>,
    height_ids: BTreeSet<u64>,
    pub height_revision: u64,
    pub last_event: Option<Changed>,
    deferred: usize,
    pending: Option<Changed>,
}
impl DecorationStore {
    pub fn new(model: u64) -> Self {
        Self {
            model,
            next: 1,
            trees: Default::default(),
            entries: HashMap::new(),
            revision: 0,
            injection_revision: 0,
            glyph_revision: 0,
            glyph_ids: BTreeSet::new(),
            height_ids: BTreeSet::new(),
            height_revision: 0,
            last_event: None,
            deferred: 0,
            pending: None,
        }
    }
    fn id(&self, local: u64) -> DecorationId {
        DecorationId {
            local,
            model: self.model,
        }
    }
    fn remove(&mut self, b: &PieceTree, id: DecorationId, silent: bool) -> bool {
        if id.model != self.model {
            return false;
        }
        let Some(entry) = self.entries.remove(&id.local) else {
            return false;
        };
        if self.height_ids.remove(&id.local) {
            self.height_revision += 1;
        }
        if self.glyph_ids.remove(&id.local) {
            self.glyph_revision += 1;
        }
        if entry.options.tree == 2 {
            self.injection_revision += 1;
        }
        let tree = &mut self.trees[entry.options.tree];
        if !silent {
            self.pending.get_or_insert_with(Default::default).record(
                b,
                &tree.range(id.local).unwrap(),
                &entry.options,
            );
        }
        tree.remove(id.local)
    }
    fn insert(
        &mut self,
        b: &PieceTree,
        id: DecorationId,
        r: Range<usize>,
        owner: u64,
        options: Arc<Options>,
        silent: bool,
    ) {
        if !silent {
            self.pending
                .get_or_insert_with(Default::default)
                .record(b, &r, &options);
        }
        if options.attributes()["lineHeight"].is_number() {
            self.height_ids.insert(id.local);
            self.height_revision += 1;
        }
        if options.flag("glyphMarginClassName") {
            self.glyph_ids.insert(id.local);
            self.glyph_revision += 1;
        }
        if options.tree == 2 {
            self.injection_revision += 1;
        }
        self.trees[options.tree].insert(
            id.local,
            r,
            options.sticky,
            options.flag("collapseOnReplaceEdit"),
        );
        self.entries.insert(id.local, Entry { owner, options });
    }
    fn flush(&mut self) {
        if self.deferred == 0 {
            if let Some(event) = self.pending.take() {
                self.revision += 1;
                self.last_event = Some(event);
            }
        }
    }
    pub fn change<R>(&mut self, op: impl FnOnce(&mut Self) -> R) -> R {
        self.deferred += 1;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| op(self)));
        self.deferred -= 1;
        self.flush();
        match result {
            Ok(r) => r,
            Err(p) => std::panic::resume_unwind(p),
        }
    }
    pub fn delta(
        &mut self,
        b: &PieceTree,
        owner: u64,
        old: &[DecorationId],
        new: &[Delta],
        silent: bool,
    ) -> Vec<DecorationId> {
        let mut old = old.iter().copied();
        let mut result = Vec::with_capacity(new.len());
        for d in new {
            let id = old
                .find(|&id| self.remove(b, id, silent))
                .unwrap_or_else(|| {
                    let id = self.id(self.next);
                    self.next += 1;
                    id
                });
            let a = b.offset_at(d.range.start);
            let z = b.offset_at(d.range.end);
            self.insert(b, id, a.min(z)..a.max(z), owner, d.options.clone(), silent);
            result.push(id);
        }
        for id in old {
            self.remove(b, id, silent);
        }
        self.flush();
        result
    }
    pub fn change_options(
        &mut self,
        b: &PieceTree,
        id: DecorationId,
        options: Arc<Options>,
    ) -> bool {
        let Some(old) = self.get(id) else {
            return false;
        };
        let range = old.range;
        let owner = old.owner;
        self.remove(b, id, false);
        self.insert(b, id, range, owner, options, false);
        self.flush();
        true
    }
    pub fn change_range(&mut self, b: &PieceTree, id: DecorationId, to: ModelRange) -> bool {
        let Some(old) = self.get(id) else {
            return false;
        };
        let owner = old.owner;
        let options = self.entries[&id.local].options.clone();
        self.remove(b, id, false);
        self.insert(
            b,
            id,
            b.offset_at(to.start)..b.offset_at(to.end),
            owner,
            options,
            false,
        );
        self.flush();
        true
    }
    pub fn height_decorations(&self, owner: u64) -> impl Iterator<Item = Decoration<'_>> {
        self.height_ids
            .iter()
            .filter_map(|&id| self.get(self.id(id)))
            .filter(move |d| owner == 0 || d.owner == 0 || owner == d.owner)
    }
    pub fn glyph_decorations(&self) -> impl Iterator<Item = Decoration<'_>> {
        self.glyph_ids
            .iter()
            .filter_map(|&id| self.get(self.id(id)))
    }
    pub fn has_injections(&self) -> bool {
        !self.trees[2].is_empty()
    }
    pub fn snapshot_injections(
        &self,
        b: &PieceTree,
        owner: u64,
    ) -> HashMap<usize, Vec<super::wrapping::Injection>> {
        let touched: BTreeSet<_> = self
            .query(
                0..b.len(),
                Filter {
                    owner,
                    injected_only: true,
                    ..Default::default()
                },
            )
            .into_iter()
            .flat_map(|d| {
                [
                    b.position_at(d.range.start).line,
                    b.position_at(d.range.end).line,
                ]
            })
            .collect();
        touched
            .into_iter()
            .map(|l| (l, self.injected_on_line(b, l, owner)))
            .collect()
    }
    pub fn injected_on_line(
        &self,
        b: &PieceTree,
        line: usize,
        owner: u64,
    ) -> Vec<super::wrapping::Injection> {
        let start = b.line_start(line);
        let end = b.line_end(line);
        let mut result = vec![];
        for d in self.query(
            start..end,
            Filter {
                owner,
                injected_only: true,
                ..Default::default()
            },
        ) {
            for (order, key, at) in [(0, "before", d.range.start), (1, "after", d.range.end)] {
                let opts = &d.options.values[key];
                let text = opts["content"].as_str().unwrap_or("");
                let width = opts["widthInEm"].as_f64();
                if (start..=end).contains(&at)
                    && (!text.is_empty() || width.is_some_and(|w| w > 0.))
                {
                    result.push((
                        at,
                        order,
                        super::wrapping::Injection {
                            offset: at - start,
                            text: text.to_owned(),
                            width,
                            stops: opts["cursorStops"].as_u64().unwrap_or(0) as u8,
                        },
                    ));
                }
            }
        }
        result.sort_by_key(|t| (t.0, t.1));
        result.into_iter().map(|(_, _, v)| v).collect()
    }
    pub fn get(&self, id: DecorationId) -> Option<Decoration<'_>> {
        if id.model != self.model {
            return None;
        }
        let e = self.entries.get(&id.local)?;
        Some(Decoration {
            id,
            owner: e.owner,
            range: self.trees[e.options.tree].range(id.local)?,
            options: &e.options,
        })
    }
    pub fn query(&self, r: Range<usize>, filter: Filter) -> Vec<Decoration<'_>> {
        let mut result = vec![];
        for (k, t) in self.trees.iter().enumerate() {
            if (filter.overview_only && k != 1) || (filter.injected_only && k != 2) {
                continue;
            }
            for (id, range) in t.search(r.clone()) {
                let e = &self.entries[&id];
                let o = &e.options;
                if filter.owner != 0 && e.owner != 0 && e.owner != filter.owner {
                    continue;
                }
                if filter.margin_only && !o.flag("glyphMarginClassName")
                    || filter.exclude_font && o.affects_font
                    || filter.exclude_validation
                        && matches!(
                            o.class(),
                            Some("squiggly-error" | "squiggly-warning" | "squiggly-info")
                        )
                {
                    continue;
                }
                if filter.injected_only && range.is_empty() && !o.flag("showIfCollapsed") {
                    continue;
                }
                result.push(Decoration {
                    id: self.id(id),
                    owner: e.owner,
                    range,
                    options: o,
                });
            }
        }
        result
    }
    pub fn remove_owner(&mut self, b: &PieceTree, owner: u64) {
        let ids: Vec<_> = self
            .entries
            .iter()
            .filter_map(|(&id, e)| (e.owner == owner).then_some(self.id(id)))
            .collect();
        self.delta(b, owner, &ids, &[], false);
    }
    pub fn accept_replace(&mut self, offset: usize, removed: usize, inserted: usize, force: bool) {
        for tree in &mut self.trees {
            tree.accept_replace(offset, removed, inserted, force);
        }
        if !self.entries.is_empty() {
            let e = self.pending.get_or_insert_with(Default::default);
            e.minimap = true;
            e.ruler = true;
            e.margin = true;
            e.numbers = true;
            self.flush();
        }
    }
    pub fn remap_eol(&mut self, old: &PieceTree, new: &PieceTree) {
        for tree in &mut self.trees {
            tree.remap_offsets(|n| new.offset_at(old.position_at(n)));
        }
    }
}
