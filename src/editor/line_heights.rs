// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// src/vs/editor/common/viewLayout/lineHeights.ts
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq)]
pub struct HeightRange {
    pub id: Arc<str>,
    pub start: i64,
    pub end: i64,
    pub height: f64,
}
impl HeightRange {
    pub fn new(id: impl Into<Arc<str>>, start: i64, end: i64, height: f64) -> Self {
        Self {
            id: id.into(),
            start,
            end,
            height,
        }
    }
}
#[derive(Clone)]
enum Change {
    Set(HeightRange),
    Remove(Arc<str>),
    Delete(i64, i64),
    Insert(i64, i64),
}
#[derive(Clone)]
struct CustomLine {
    id: Arc<str>,
    line: i64,
    height: i64,
    maximum: i64,
    prefix: i64,
    deleted: bool,
}
type Indices = HashMap<Arc<str>, Vec<usize>>;
#[derive(Default)]
struct Staged {
    lines: Vec<CustomLine>,
    ids: Indices,
}
#[derive(Default, Clone)]
struct HeightIndex {
    ordered: Vec<CustomLine>,
    ids: Indices,
    invalid: Option<usize>,
}
impl HeightIndex {
    // binarySearch2 returns the midpoint match, which matters when equal-line entries overlap.
    fn search(&self, line: i64) -> Result<usize, usize> {
        let (mut lo, mut hi) = (0, self.ordered.len());
        while lo < hi {
            let mid = lo + (hi - lo - 1) / 2;
            match self.ordered[mid].line.cmp(&line) {
                std::cmp::Ordering::Equal => return Ok(mid),
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        Err(lo)
    }
    fn remove(&mut self, id: &str, staged: &mut Staged) {
        if let Some(indices) = self.ids.remove(id) {
            for i in indices {
                self.ordered[i].deleted = true;
                self.invalid = Some(self.invalid.map_or(i, |old| old.min(i)));
            }
        }
        if let Some(indices) = staged.ids.remove(id) {
            for i in indices {
                staged.lines[i].deleted = true;
            }
        }
    }
    fn set(&mut self, data: HeightRange, staged: &mut Staged) {
        self.remove(&data.id, staged);
        let height = (data.height + 0.5).floor() as i64;
        let indices = staged.ids.entry(data.id.clone()).or_default();
        for line in data.start..=data.end {
            indices.push(staged.lines.len());
            staged.lines.push(CustomLine {
                id: data.id.clone(),
                line,
                height,
                maximum: height,
                prefix: 0,
                deleted: false,
            });
        }
    }
    fn flush(&mut self, staged: &mut Staged, base: i64) {
        for entry in staged.lines.drain(..).filter(|e| !e.deleted) {
            let i = self.search(entry.line).unwrap_or_else(|n| n);
            self.ordered.insert(i, entry);
            self.invalid = Some(self.invalid.map_or(i, |old| old.min(i)));
        }
        staged.ids.clear();
        let Some(from) = self.invalid.take() else {
            return;
        };
        self.ordered.retain(|v| !v.deleted);
        // Removed items never precede the first dirty index.
        let mut i = from;
        while i < self.ordered.len() {
            let row = self.ordered[i].line;
            let end = i + self.ordered[i..].partition_point(|e| e.line == row);
            let prior = i.checked_sub(1).map(|p| &self.ordered[p]);
            let prefix = prior.map_or(base * (row - 1), |p| {
                if p.line == row {
                    p.prefix
                } else {
                    p.prefix + p.maximum + base * (row - p.line - 1)
                }
            });
            let maximum = prior.filter(|p| p.line == row).map_or_else(
                || self.ordered[i..end].iter().map(|e| e.height).max().unwrap(),
                |p| p.maximum,
            );
            for entry in &mut self.ordered[i..end] {
                entry.prefix = prefix;
                entry.maximum = maximum;
            }
            i = end;
        }
        self.reindex();
    }
    fn reindex(&mut self) {
        self.ids.clear();
        for (i, e) in self.ordered.iter().enumerate() {
            self.ids.entry(e.id.clone()).or_default().push(i);
        }
    }
    fn delete_lines(&mut self, from: i64, to: i64, base: i64) {
        let len = self.ordered.len();
        if len == 0 {
            return;
        }
        let count = to - from + 1;
        let start = self.ordered.partition_point(|v| v.line < from).min(len - 1);
        let at_end = self.ordered.partition_point(|v| v.line <= to);
        let end = if at_end > 0 && self.ordered[at_end - 1].line == to {
            at_end - 1
        } else {
            at_end.min(len - 1)
        };
        if end == start && !(from..=to).contains(&self.ordered[start].line) {
            for e in &mut self.ordered[end..] {
                if e.line > to {
                    e.line -= count;
                    e.prefix -= count * base;
                }
            }
            return;
        }
        let maximum = self.ordered[start..=end]
            .iter()
            .map(|e| e.maximum)
            .max()
            .unwrap()
            .max(0);
        let prefix = start.checked_sub(1).map_or(base * (from - 1).max(0), |p| {
            let e = &self.ordered[p];
            e.prefix + e.maximum + base * (from - e.line - 1)
        });
        let first = &self.ordered[start];
        let last = &self.ordered[end];
        let after = self
            .ordered
            .get(end + 1)
            .filter(|v| v.line == to + 1)
            .map_or(base, |v| v.maximum);
        let removed = last.prefix + last.maximum - first.prefix
            + base * (to - last.line + first.line - from)
            + after
            - maximum;
        let mut seen = HashSet::new();
        let mut index = 0;
        self.ordered.retain_mut(|e| {
            let old = index;
            index += 1;
            let first_id = seen.insert(e.id.clone());
            if (start..=end).contains(&old) {
                if !first_id {
                    return false;
                }
                e.line = from;
                e.prefix = prefix;
                e.maximum = maximum;
            } else if old > end {
                e.line -= count;
                e.prefix -= removed;
            }
            true
        });
        self.reindex();
    }
    fn insert_lines(&mut self, from: i64, to: i64, base: i64, staged: &mut Staged) {
        let start = self.ordered.partition_point(|e| e.line < from);
        let after: HashSet<_> = self.ordered[start..]
            .iter()
            .take_while(|e| e.line == from)
            .map(|e| e.id.clone())
            .collect();
        let mut gaps = vec![];
        for e in self.ordered[..start]
            .iter()
            .rev()
            .take_while(|e| e.line == from - 1)
        {
            if after.contains(&e.id) && !gaps.contains(&e.id) {
                gaps.push(e.id.clone());
            }
        }
        let count = to - from + 1;
        for e in &mut self.ordered[start..] {
            e.line += count;
            e.prefix += count * base;
        }
        for id in gaps {
            let (mut begin, mut end, mut height) = (from, from, 0);
            for i in &self.ids[&id] {
                let e = &self.ordered[*i];
                begin = begin.min(e.line);
                end = end.max(e.line);
                height = height.max(e.height);
            }
            self.set(HeightRange::new(id, begin, end, height as f64), staged);
        }
    }
    fn height(&self, n: i64, base: i64) -> i64 {
        self.search(n).map_or(base, |i| self.ordered[i].maximum)
    }
    fn accumulated(&self, n: i64, base: i64) -> i64 {
        match self.search(n) {
            Ok(i) => {
                let e = &self.ordered[i];
                e.prefix + e.maximum
            }
            Err(0) => base * n,
            Err(i) => {
                let e = &self.ordered[i - 1];
                e.prefix + e.maximum + base * (n - e.line)
            }
        }
    }
}
#[derive(Clone)]
pub struct LineHeights {
    default: i64,
    pending: RefCell<Vec<Change>>,
    index: RefCell<HeightIndex>,
}
impl LineHeights {
    pub fn new(default: i64, ranges: impl IntoIterator<Item = HeightRange>) -> Self {
        Self {
            default,
            pending: RefCell::new(ranges.into_iter().map(Change::Set).collect()),
            index: RefCell::new(HeightIndex::default()),
        }
    }
    pub fn base(&self) -> i64 {
        self.default
    }
    pub fn set_default(&mut self, default: i64) {
        self.default = default;
    }
    pub fn set(&mut self, range: HeightRange) {
        self.pending.get_mut().push(Change::Set(range));
    }
    pub fn remove(&mut self, id: impl Into<Arc<str>>) {
        self.pending.get_mut().push(Change::Remove(id.into()));
    }
    pub fn lines_deleted(&mut self, from: i64, to: i64) {
        self.pending.get_mut().push(Change::Delete(from, to));
    }
    pub fn lines_inserted(&mut self, from: i64, to: i64) {
        self.pending.get_mut().push(Change::Insert(from, to));
    }
    fn commit(&self) {
        if self.pending.borrow().is_empty() {
            return;
        }
        let mut index = self.index.borrow_mut();
        let mut staged = Staged::default();
        for change in self.pending.take() {
            match change {
                Change::Set(r) => index.set(r, &mut staged),
                Change::Remove(id) => index.remove(&id, &mut staged),
                Change::Delete(a, z) => {
                    index.flush(&mut staged, self.default);
                    index.delete_lines(a, z, self.default);
                }
                Change::Insert(a, z) => {
                    index.flush(&mut staged, self.default);
                    index.insert_lines(a, z, self.default, &mut staged);
                }
            }
        }
        index.flush(&mut staged, self.default);
    }
    pub fn height(&self, line: i64) -> i64 {
        self.commit();
        self.index.borrow().height(line, self.default)
    }
    pub fn accumulated(&self, line: i64) -> i64 {
        self.commit();
        self.index.borrow().accumulated(line, self.default)
    }
}
