// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// foldingModel.ts and hiddenRangeModel.ts. All line numbers are one-based and inclusive.
use super::regions::{sanitize_and_merge, FoldRange, FoldSource, FoldingRegions};
use crate::editor::{
    decorations::{Stickiness, TrackedRange},
    model::{ContentChanged, Cursor},
    piece_tree::PieceTree,
};
use regress::Regex;
use serde::{Deserialize, Serialize};
#[derive(Default, Clone, PartialEq, Eq)]
pub struct HiddenLines {
    spans: Vec<(usize, usize, usize)>,
}
impl HiddenLines {
    pub fn from_intervals(intervals: impl IntoIterator<Item = (usize, usize)>) -> Self {
        let mut count = 0;
        let spans = intervals
            .into_iter()
            .map(|(a, b)| {
                let before = count;
                count += b - a + 1;
                (a, b, before)
            })
            .collect();
        Self { spans }
    }
    pub fn from_regions(r: &FoldingRegions) -> Self {
        let mut spans = vec![];
        let mut count = 0;
        let mut last_end = 0;
        for i in 0..r.len() {
            if r.collapsed(i) && r.end(i) > last_end {
                let start = r.start(i) + 1;
                let end = r.end(i);
                spans.push((start, end, count));
                count += end - start + 1;
                last_end = end
            }
        }
        Self { spans }
    }
    pub fn spans(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.spans.iter().map(|&(a, b, _)| (a, b))
    }
    pub fn hidden_header(&self, line: usize) -> Option<usize> {
        self.covering(line).map(|(a, _)| a - 1)
    }
    pub fn covering(&self, line: usize) -> Option<(usize, usize)> {
        let i = self.spans.partition_point(|s| s.0 <= line).checked_sub(1)?;
        let (a, b, _) = self.spans[i];
        (line <= b).then_some((a, b))
    }
    pub fn view_line(&self, line: usize) -> usize {
        let Some(i) = self.spans.partition_point(|s| s.0 <= line).checked_sub(1) else {
            return line;
        };
        let (a, b, n) = self.spans[i];
        if line <= b {
            a - 1 - n
        } else {
            line - (n + b - a + 1)
        }
    }
    pub fn model_line(&self, row: usize) -> usize {
        let Some(i) = self
            .spans
            .partition_point(|&(a, _, n)| a - 1 - n < row)
            .checked_sub(1)
        else {
            return row;
        };
        let (a, b, n) = self.spans[i];
        row + n + b - a + 1
    }
    pub fn adjust(&self, b: &PieceTree, cursors: &mut [Cursor]) {
        for c in cursors {
            for offset in [&mut c.anchor, &mut c.active] {
                if let Some(header) = self.hidden_header(b.position_at(*offset).line) {
                    *offset = b.line_end(header);
                }
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoldCommand {
    Fold,
    Unfold,
    Toggle,
    Recursive(bool),
    ToggleRecursive,
    Mouse { recursive: bool, surrounding: bool },
    All(bool),
    Except(bool),
    Level(usize),
    Comments,
    Regions(bool),
    Imports,
    Parent,
    Previous,
    Next,
    Create,
    Remove,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Memento {
    pub start_line_number: usize,
    pub end_line_number: usize,
    #[serde(default, deserialize_with = "null_default")]
    pub checksum: i32,
    #[serde(default = "collapsed_by_default", deserialize_with = "read_collapsed")]
    pub is_collapsed: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub source: FoldSource,
}
fn null_default<'de, T: Deserialize<'de> + Default, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(de)?.unwrap_or_default())
}
fn read_collapsed<'de, D: serde::Deserializer<'de>>(de: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(de)?.unwrap_or(true))
}
pub fn read_mementos<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<Memento>, D::Error> {
    let raw = serde_json::Value::deserialize(de)?;
    Ok(match raw {
        serde_json::Value::Array(entries) => entries
            .into_iter()
            .filter_map(|entry| serde_json::from_value(entry).ok())
            .collect(),
        _ => Vec::new(),
    })
}
fn collapsed_by_default() -> bool {
    true
}
#[derive(Clone, Default)]
pub struct FoldingModel {
    pub regions: FoldingRegions,
    pub hidden: HiddenLines,
    tracked: Vec<(FoldRange, TrackedRange)>,
    tracked_valid: bool,
}
impl FoldingModel {
    pub fn new(regions: FoldingRegions) -> Self {
        Self {
            hidden: HiddenLines::from_regions(&regions),
            regions,
            tracked: vec![],
            tracked_valid: false,
        }
    }
    pub fn navigate(&self, cmd: FoldCommand, line: usize) -> Option<usize> {
        let r = &self.regions;
        let idx = r.find(line);
        if cmd == FoldCommand::Parent {
            let i = idx?;
            return if r.start(i) == line {
                r.parent(i).map(|p| r.start(p))
            } else {
                Some(r.start(i))
            };
        }
        let forward = cmd == FoldCommand::Next;
        if let Some(i) = idx.filter(|&i| r.start(i) == line) {
            let parent = r.parent(i);
            if forward {
                let limit = parent.map_or_else(|| r.end(r.len() - 1), |p| r.end(p));
                (i + 1..r.len())
                    .take_while(|&j| r.start(j) < limit)
                    .find(|&j| r.parent(j) == parent)
                    .map(|j| r.start(j))
            } else {
                let min = parent.map_or(0, |p| r.start(p));
                (0..i)
                    .rev()
                    .take_while(|&j| r.start(j) > min)
                    .find(|&j| r.parent(j) == parent)
                    .map(|j| r.start(j))
            }
        } else if forward {
            (0..r.len())
                .find(|&j| r.start(j) > line)
                .map(|j| r.start(j))
        } else {
            (0..r.len())
                .rev()
                .find(|&j| r.start(j) < line)
                .map(|j| r.start(j))
        }
    }
    fn toggle(&mut self, mut indices: Vec<usize>) {
        if indices.is_empty() {
            return;
        }
        self.tracked_valid = false;
        indices.sort_unstable();
        indices.dedup();
        for i in indices {
            self.regions.set_collapsed(i, !self.regions.collapsed(i));
        }
        self.hidden = HiddenLines::from_regions(&self.regions);
    }
    pub fn levels_up(&mut self, collapse: bool, levels: usize, lines: &[usize]) {
        let mut toggled = vec![];
        for &line in lines {
            let mut cur = self.regions.find(line);
            for _ in 0..levels {
                let Some(i) = cur else { break };
                if self.regions.collapsed(i) != collapse {
                    toggled.push(i)
                }
                cur = self.regions.parent(i);
            }
        }
        self.toggle(toggled);
    }
    pub fn nearest_up(&mut self, collapse: bool, lines: &[usize]) {
        let mut toggled = vec![];
        for &line in lines {
            let mut cur = self.regions.find(line);
            while let Some(i) = cur {
                if self.regions.collapsed(i) != collapse {
                    toggled.push(i);
                    break;
                }
                cur = self.regions.parent(i);
            }
        }
        self.toggle(toggled);
    }
    fn inside(&self, region: Option<usize>, mut visit: impl FnMut(usize, usize)) {
        let mut stack = vec![];
        let limit = region.map_or(usize::MAX, |i| self.regions.end(i));
        for i in region.map_or(0, |i| i + 1)..self.regions.len() {
            if self.regions.start(i) >= limit {
                break;
            }
            while stack
                .last()
                .is_some_and(|&p| self.regions.end(i) > self.regions.end(p))
            {
                stack.pop();
            }
            stack.push(i);
            visit(i, stack.len());
        }
    }
    pub fn levels_down(&mut self, collapse: bool, levels: usize, lines: &[usize]) {
        let mut out = vec![];
        let mut select = |i: usize, level: usize| {
            if level < levels && self.regions.collapsed(i) != collapse {
                out.push(i)
            }
        };
        if lines.is_empty() {
            self.inside(None, &mut select)
        } else {
            for &l in lines {
                if let Some(i) = self.regions.find(l) {
                    select(i, 0);
                    if levels > 1 {
                        self.inside(Some(i), &mut select);
                    }
                }
            }
        }
        self.toggle(out);
    }
    pub fn at_level(&mut self, level: usize, collapse: bool, blocked: &[usize]) {
        let mut out = vec![];
        self.inside(None, |i, d| {
            if d == level
                && self.regions.collapsed(i) != collapse
                && !blocked
                    .iter()
                    .any(|&l| self.regions.start(i) <= l && l <= self.regions.end(i))
            {
                out.push(i)
            }
        });
        self.toggle(out);
    }
    pub fn except(&mut self, collapse: bool, lines: &[usize]) {
        let r = &self.regions;
        let blocked: Vec<_> = lines.iter().filter_map(|&l| r.find(l)).collect();
        let out = (0..r.len())
            .filter(|&i| {
                r.collapsed(i) != collapse
                    && !blocked.iter().any(|&j| {
                        (r.start(i) <= r.start(j) && r.end(i) >= r.end(j))
                            || (r.start(j) <= r.start(i) && r.end(j) >= r.end(i))
                    })
            })
            .collect();
        self.toggle(out);
    }
    pub fn matching(&mut self, b: &PieceTree, re: &Regex, collapse: bool) {
        let r = &self.regions;
        let out = (0..r.len())
            .filter(|&i| {
                if r.collapsed(i) == collapse {
                    return false;
                }
                let l = r.start(i);
                re.find_from_utf16(&b.slice(b.line_start(l)..b.line_end(l)), 0)
                    .next()
                    .is_some()
            })
            .collect();
        self.toggle(out);
    }
    pub fn by_type(&mut self, kind: &str, collapse: Option<bool>) {
        let r = &self.regions;
        let out = (0..r.len())
            .filter(|&i| r.kind(i) == Some(kind) && collapse.is_none_or(|c| c != r.collapsed(i)))
            .collect();
        self.toggle(out);
    }
    pub fn click(&mut self, line: usize, recursive: bool, surrounding: bool) {
        let Some(region) = self.regions.at_header(line) else {
            return;
        };
        let end = self.regions.end(region);
        let collapsed = self.regions.collapsed(region);
        let mut indices = vec![];
        if surrounding {
            self.inside(None, |i, _| {
                if self.regions.end(i) < line || self.regions.start(i) > end {
                    indices.push(i);
                }
            });
            if indices.iter().any(|&i| self.regions.collapsed(i)) {
                indices.retain(|&i| self.regions.collapsed(i));
            }
        } else {
            if recursive {
                self.inside(Some(region), |i, _| {
                    if self.regions.collapsed(i) == collapsed {
                        indices.push(i);
                    }
                });
            }
            if collapsed || !recursive || indices.is_empty() {
                indices.push(region);
            }
        }
        self.toggle(indices);
    }
    pub fn toggle_at(&mut self, recursive: bool, lines: &[usize]) {
        let mut out = vec![];
        for &l in lines {
            if let Some(i) = self.regions.find(l) {
                out.push(i);
                if recursive {
                    self.inside(Some(i), |j, _| {
                        if self.regions.collapsed(i) == self.regions.collapsed(j) {
                            out.push(j)
                        }
                    })
                }
            }
        }
        self.toggle(out);
    }
    pub fn reveal(&mut self, line: usize) {
        self.reveal_anchors([line]);
    }
    pub fn reveal_anchors(&mut self, lines: impl IntoIterator<Item = usize>) -> bool {
        let mut list = vec![];
        for line in lines {
            if self.hidden.hidden_header(line).is_none() {
                continue;
            }
            let mut idx = self.regions.find(line);
            while let Some(i) = idx {
                if self.regions.collapsed(i) && self.regions.start(i) < line {
                    list.push(i);
                }
                idx = self.regions.parent(i);
            }
        }
        if list.is_empty() {
            return false;
        }
        self.toggle(list);
        true
    }
    pub fn create(&mut self, b: &PieceTree, cursors: &mut [Cursor]) {
        let mut manual = vec![];
        for c in cursors {
            let s = b.position_at(c.range().start);
            let e = b.position_at(c.range().end);
            let end = e.line - usize::from(e.column == 1);
            if end > s.line {
                manual.push(FoldRange {
                    start: s.line,
                    end,
                    kind: None,
                    collapsed: true,
                    source: FoldSource::UserDefined,
                });
                *c = Cursor::at(b.line_start(s.line));
            }
        }
        manual.sort_by_key(|r| r.start);
        let next = sanitize_and_merge(
            &self.regions.ranges().collect::<Vec<_>>(),
            &manual,
            b.line_count(),
            &[],
        );
        self.set_ranges(next);
    }
    pub fn remove_manual(&mut self, b: &PieceTree, cursors: &[Cursor]) {
        let mut all = false;
        let mut removed = vec![];
        let mut spans = vec![];
        for c in cursors {
            let start = b.position_at(c.range().start).line;
            let end = b.position_at(c.range().end).line;
            if c.range().is_empty() {
                let mut i = self.regions.find(start);
                while let Some(j) = i {
                    if self.regions.source(j) != FoldSource::Provider {
                        break;
                    }
                    i = self.regions.parent(j);
                }
                if let Some(i) = i {
                    removed.push(i)
                } else {
                    all = true
                }
            } else {
                spans.push((start, end));
            }
        }
        let next = self
            .regions
            .ranges()
            .enumerate()
            .filter_map(|(i, r)| {
                (r.source == FoldSource::Provider
                    || (!all
                        && !removed.contains(&i)
                        && !spans.iter().any(|&(a, b)| a <= r.end && r.start <= b)))
                .then_some(r)
            })
            .collect();
        self.set_ranges(next);
    }
    fn set_ranges(&mut self, mut next: Vec<FoldRange>) {
        self.tracked_valid = false;
        next.truncate(super::regions::MAX_REGIONS);
        self.regions = FoldingRegions::from_ranges(&next).expect("bounded model ranges");
        self.hidden = HiddenLines::from_regions(&self.regions);
    }
    pub fn track(&mut self, b: &PieceTree) {
        self.tracked_valid = true;
        self.tracked.clear();
        for r in self.regions.ranges() {
            if r.collapsed || r.source != FoldSource::Provider {
                let hidden = self.hidden.hidden_header(r.start).is_some();
                let stickiness = if hidden {
                    Stickiness::Never
                } else {
                    Stickiness::Always
                };
                let range = b.line_end(r.start)..b.line_end(r.end);
                self.tracked.push((
                    r,
                    TrackedRange {
                        range,
                        stickiness,
                        collapse_on_replace: false,
                    },
                ));
            }
        }
    }
    pub fn accept_event(&mut self, e: &ContentChanged) {
        for (_, t) in &mut self.tracked {
            for change in &e.changes {
                t.accept_edit(
                    change.range_offset..change.range_offset + change.range_length,
                    change.text.len(),
                    change.force_move_markers,
                );
            }
        }
    }
    pub fn update_from_provider(
        &mut self,
        b: &PieceTree,
        provided: &FoldingRegions,
        selected: &[usize],
        fold_imports: bool,
        folded_imports: &mut bool,
    ) {
        if fold_imports && !*folded_imports && provided.has_type("imports") {
            let mut provided = provided.clone();
            *folded_imports = provided.set_collapsed_all_of_type("imports", true);
            self.update(b, &provided, selected);
        } else {
            self.update(b, provided, selected);
        }
    }
    pub fn update(&mut self, b: &PieceTree, provided: &FoldingRegions, selected: &[usize]) {
        let old = self.current_ranges(b, selected);
        let next = sanitize_and_merge(
            &provided.ranges().collect::<Vec<_>>(),
            &old,
            b.line_count(),
            selected,
        );
        self.set_ranges(next);
        self.track(b);
    }
    fn current_ranges(&self, b: &PieceTree, selected: &[usize]) -> Vec<FoldRange> {
        let mut ranges: Vec<_> = if self.tracked_valid {
            self.tracked
                .iter()
                .map(|(r, t)| {
                    let mut r = r.clone();
                    r.start = b.position_at(t.range.start).line;
                    r.end = b.position_at(t.range.end).line;
                    r
                })
                .collect()
        } else {
            self.regions
                .ranges()
                .filter(|r| r.collapsed || r.source != FoldSource::Provider)
                .collect()
        };
        for r in &mut ranges {
            if selected.iter().any(|&l| r.start < l && l <= r.end) {
                r.collapsed = false;
            }
        }
        ranges
    }
    pub fn memento(&self, b: &PieceTree) -> Vec<Memento> {
        self.current_ranges(b, &[])
            .into_iter()
            .filter(|r| r.start < r.end && r.end <= b.line_count())
            .map(|r| Memento {
                start_line_number: r.start,
                end_line_number: r.end,
                source: r.source,
                is_collapsed: r.collapsed,
                checksum: checksum(b, r.start + 1, r.end),
            })
            .collect()
    }
    pub fn restore(&mut self, b: &PieceTree, state: &[Memento]) {
        let old: Vec<_> = state
            .iter()
            .filter(|r| {
                r.start_line_number >= 1
                    && r.end_line_number > r.start_line_number
                    && r.end_line_number <= b.line_count()
                    && (r.checksum == 0
                        || r.checksum == checksum(b, r.start_line_number + 1, r.end_line_number))
            })
            .map(|m| FoldRange {
                start: m.start_line_number,
                end: m.end_line_number,
                source: m.source,
                collapsed: m.is_collapsed,
                kind: None,
            })
            .collect();
        let next = sanitize_and_merge(
            &self.regions.ranges().collect::<Vec<_>>(),
            &old,
            b.line_count(),
            &[],
        );
        self.set_ranges(next);
        self.track(b);
    }
}
fn checksum(b: &PieceTree, a: usize, z: usize) -> i32 {
    let mut hash = 149417i32;
    for l in [a, z] {
        for u in b.slice(b.line_start(l)..b.line_end(l)) {
            hash = hash.wrapping_mul(31).wrapping_add(i32::from(u));
        }
    }
    hash % 1_000_000
}
