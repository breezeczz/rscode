// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// src/vs/editor/common/viewLayout/linesLayout.ts
use super::line_heights::{HeightRange, LineHeights};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicUsize, Ordering},
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Whitespace {
    pub id: String,
    pub after_line_number: i64,
    pub ordinal: i64,
    pub height: i64,
    pub min_width: i64,
    #[serde(skip)]
    prefix: i64,
}
impl Whitespace {
    pub fn new(id: String, after: i64, ordinal: i64, height: i64, min_width: i64) -> Self {
        Self {
            id,
            after_line_number: after,
            ordinal,
            height,
            min_width,
            prefix: 0,
        }
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceView<'a> {
    pub id: &'a str,
    pub after_line_number: i64,
    pub vertical_offset: i64,
    pub height: i64,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Viewport {
    pub big_numbers_delta: i64,
    pub start_line_number: i64,
    pub end_line_number: i64,
    pub relative_vertical_offset: Vec<i64>,
    pub centered_line_number: i64,
    pub completely_visible_start_line_number: i64,
    pub completely_visible_end_line_number: i64,
    pub line_height: i64,
}
#[derive(Clone)]
pub struct LinesLayout {
    pub heights: LineHeights,
    count: i64,
    pub padding_top: i64,
    pub padding_bottom: i64,
    spaces: Vec<Whitespace>,
    prefix: char,
    next_id: u64,
}
pub struct SpaceChanges {
    prefix: char,
    next_id: u64,
    inserts: Vec<Whitespace>,
    changes: HashMap<String, (i64, i64)>,
    removes: HashSet<String>,
    count: usize,
}
impl SpaceChanges {
    pub fn insert(&mut self, after: i64, ordinal: i64, height: i64, min_width: i64) -> String {
        self.next_id += 1;
        self.count += 1;
        let id = format!("{}{}", self.prefix, self.next_id);
        self.inserts.push(Whitespace::new(
            id.clone(),
            after,
            ordinal,
            height,
            min_width,
        ));
        id
    }
    pub fn change(&mut self, id: &str, after: i64, height: i64) {
        self.count += 1;
        self.changes.insert(id.to_owned(), (after, height));
    }
    pub fn remove(&mut self, id: &str) {
        self.count += 1;
        self.removes.insert(id.to_owned());
    }
}
impl LinesLayout {
    pub fn new(
        count: i64,
        default: i64,
        top: i64,
        bottom: i64,
        ranges: impl IntoIterator<Item = HeightRange>,
    ) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let n = (NEXT.fetch_add(1, Ordering::Relaxed) % 52) as u8;
        Self {
            heights: LineHeights::new(default, ranges),
            count,
            padding_top: top,
            padding_bottom: bottom,
            spaces: vec![],
            prefix: char::from(if n < 26 { b'a' + n } else { b'A' + n - 26 }),
            next_id: 0,
        }
    }
    pub fn count(&self) -> i64 {
        self.count
    }
    pub fn spaces(&self) -> &[Whitespace] {
        &self.spaces
    }
    pub fn flushed(&mut self, count: i64, ranges: impl IntoIterator<Item = HeightRange>) {
        self.count = count;
        self.heights = LineHeights::new(self.heights.base(), ranges);
    }
    pub fn find_insertion_index(spaces: &[Whitespace], after: i64, ordinal: i64) -> usize {
        spaces.partition_point(|s| (s.after_line_number, s.ordinal) <= (after, ordinal))
    }
    pub fn change_whitespace(&mut self, mutate: impl FnOnce(&mut SpaceChanges)) -> bool {
        let mut edits = SpaceChanges {
            prefix: self.prefix,
            next_id: self.next_id,
            inserts: vec![],
            changes: HashMap::new(),
            removes: HashSet::new(),
            count: 0,
        };
        mutate(&mut edits);
        if edits.count == 0 {
            return false;
        }
        self.next_id = edits.next_id;
        if edits.count == 1 {
            if let Some(s) = edits.inserts.pop() {
                let i = Self::find_insertion_index(&self.spaces, s.after_line_number, s.ordinal);
                self.spaces.insert(i, s);
            } else if let Some((id, (after, h))) = edits.changes.into_iter().next() {
                if let Some(i) = self.spaces.iter().position(|s| s.id == id) {
                    self.spaces[i].height = h;
                    if self.spaces[i].after_line_number != after {
                        let mut s = self.spaces.remove(i);
                        s.after_line_number = after;
                        self.spaces.insert(
                            Self::find_insertion_index(&self.spaces, after, s.ordinal),
                            s,
                        );
                    }
                }
            } else {
                self.spaces.retain(|s| !edits.removes.contains(&s.id));
            }
        } else {
            self.spaces.extend(edits.inserts);
            self.spaces.retain_mut(|s| {
                if edits.removes.contains(&s.id) {
                    return false;
                }
                if let Some(&(a, h)) = edits.changes.get(&s.id) {
                    s.after_line_number = a;
                    s.height = h;
                }
                true
            });
            self.spaces
                .sort_by_key(|s| (s.after_line_number, s.ordinal));
        }
        let mut sum = 0;
        for s in &mut self.spaces {
            sum += s.height;
            s.prefix = sum;
        }
        true
    }
    pub fn lines_deleted(&mut self, from: i64, to: i64) {
        let count = to - from + 1;
        self.count -= count;
        for s in &mut self.spaces {
            if s.after_line_number > to {
                s.after_line_number -= count;
            } else if s.after_line_number >= from {
                s.after_line_number = from - 1;
            }
        }
        self.heights.lines_deleted(from, to);
    }
    pub fn lines_inserted(&mut self, from: i64, to: i64) {
        let count = to - from + 1;
        self.count += count;
        for s in &mut self.spaces {
            if s.after_line_number >= from {
                s.after_line_number += count;
            }
        }
        self.heights.lines_inserted(from, to);
    }
    pub fn space_sum(&self, i: usize) -> i64 {
        self.spaces[i].prefix
    }
    pub fn spaces_height(&self) -> i64 {
        self.spaces.last().map_or(0, |s| s.prefix)
    }
    pub fn min_width(&self) -> i64 {
        self.spaces.iter().map(|s| s.min_width).max().unwrap_or(0)
    }
    pub fn total(&self) -> i64 {
        self.heights.accumulated(self.count)
            + self.spaces_height()
            + self.padding_top
            + self.padding_bottom
    }
    pub fn spaces_before(&self, n: i64) -> i64 {
        self.spaces
            .partition_point(|s| s.after_line_number < n)
            .checked_sub(1)
            .map_or(0, |i| self.spaces[i].prefix)
    }
    pub fn first_space_after(&self, n: i64) -> Option<usize> {
        let i = self.spaces.partition_point(|s| s.after_line_number < n);
        (i < self.spaces.len()).then_some(i)
    }
    pub fn top(&self, n: i64, include_zones: bool) -> i64 {
        self.heights.accumulated((n - 1).max(0))
            + self.spaces_before(n - i64::from(include_zones))
            + self.padding_top
    }
    pub fn bottom(&self, n: i64, include_zones: bool) -> i64 {
        self.heights.accumulated(n)
            + self.spaces_before(n + i64::from(include_zones))
            + self.padding_top
    }
    pub fn line_at(&self, y: i64) -> i64 {
        if y < 0 {
            return 1;
        }
        let (mut lo, mut hi) = (1, self.count);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let top = self.top(mid, false);
            if y >= top + self.heights.height(mid) {
                lo = mid + 1;
            } else if y >= top {
                return mid;
            } else {
                hi = mid;
            }
        }
        lo.min(self.count)
    }
    pub fn viewport(&self, from: i64, to: i64) -> Viewport {
        let start = self.line_at(from);
        let start_y = self.top(start, false);
        let base = self.heights.base();
        let delta = if start_y >= 500000 {
            (start_y / 500000 * 500000) / base * base
        } else {
            0
        };
        let center = from as f64 + (to - from) as f64 / 2.;
        let mut offsets = vec![];
        let mut current = start_y;
        let mut centered = None;
        let mut end = start;
        let mut space = self.spaces.partition_point(|s| s.after_line_number < start);
        for row in start..=self.count {
            end = row;
            let height = self.heights.height(row);
            if centered.is_none() && (current + height) as f64 > center {
                centered = Some(row);
            }
            offsets.push(current - delta);
            current += height;
            while let Some(s) = self
                .spaces
                .get(space)
                .filter(|s| s.after_line_number == row)
            {
                current += s.height;
                space += 1;
            }
            if current >= to {
                break;
            }
        }
        let mut visible_start = start;
        let mut visible_end = end;
        if visible_start < visible_end && start_y < from {
            visible_start += 1;
        }
        if visible_start < visible_end && self.top(end, false) + self.heights.height(end) > to {
            visible_end -= 1;
        }
        Viewport {
            big_numbers_delta: delta,
            start_line_number: start,
            end_line_number: end,
            relative_vertical_offset: offsets,
            centered_line_number: centered.unwrap_or(end),
            completely_visible_start_line_number: visible_start,
            completely_visible_end_line_number: visible_end,
            line_height: base,
        }
    }
    pub fn space_top(&self, i: usize) -> i64 {
        let s = &self.spaces[i];
        self.heights.accumulated(s.after_line_number.max(0)) + s.prefix - s.height
            + self.padding_top
    }
    pub fn space_at_or_after(&self, y: i64) -> Option<usize> {
        let (mut lo, mut hi) = (0, self.spaces.len());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.space_top(mid) + self.spaces[mid].height <= y {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        (lo < self.spaces.len()).then_some(lo)
    }
    fn space_view(&self, i: usize) -> SpaceView<'_> {
        let s = &self.spaces[i];
        SpaceView {
            id: &s.id,
            after_line_number: s.after_line_number,
            vertical_offset: self.space_top(i),
            height: s.height,
        }
    }
    pub fn space_at(&self, y: i64) -> Option<SpaceView<'_>> {
        self.space_at_or_after(y)
            .filter(|&i| self.space_top(i) <= y)
            .map(|i| self.space_view(i))
    }
    pub fn space_viewport(&self, from: i64, to: i64) -> Vec<SpaceView<'_>> {
        let start = self.space_at_or_after(from).unwrap_or(self.spaces.len());
        (start..self.spaces.len())
            .map(|i| self.space_view(i))
            .take_while(|s| s.vertical_offset < to)
            .collect()
    }
}
