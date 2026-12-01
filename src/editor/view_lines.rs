// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// modelLineProjectionData.ts, viewModelLines.ts and prefixSumComputer.ts.
// The prefix at index i is the number of visual rows preceding logical line i+1.
use super::{
    core::Position,
    folding::model::HiddenLines,
    model::ContentChanged,
    piece_tree::PieceTree,
    wrapping::{project, Affinity, LineBreakRules, LineProjection, Options},
};
use std::sync::Arc;
#[derive(Default, Clone)]
pub struct WrapIndex {
    columns: usize,
    widths: [f64; 3],
    rules: LineBreakRules,
    #[cfg(windows)]
    measured_font: Option<super::wrapping::advanced::Font>,
    injected: bool,
    lines: Vec<Option<Arc<LineProjection>>>,
    prefix: Vec<usize>,
}
impl WrapIndex {
    pub fn compute(b: &PieceTree, columns: usize, keep: impl Fn() -> bool) -> Option<Self> {
        Self::compute_from(b, columns, None, keep)
    }
    pub fn compute_from(
        b: &PieceTree,
        columns: usize,
        previous: Option<&WrapIndex>,
        keep: impl Fn() -> bool,
    ) -> Option<Self> {
        Self::with_injections(b, columns, previous, &Default::default(), keep)
    }
    pub fn with_injections(
        b: &PieceTree,
        columns: usize,
        previous: Option<&WrapIndex>,
        injections: &std::collections::HashMap<usize, Vec<super::wrapping::Injection>>,
        keep: impl Fn() -> bool,
    ) -> Option<Self> {
        let base = Options::editor(columns);
        Self::with_metrics(
            b,
            columns,
            previous,
            injections,
            [base.half_width, base.full_width],
            keep,
        )
    }
    pub fn with_metrics(
        b: &PieceTree,
        columns: usize,
        previous: Option<&WrapIndex>,
        injections: &std::collections::HashMap<usize, Vec<super::wrapping::Injection>>,
        widths: [f64; 2],
        keep: impl Fn() -> bool,
    ) -> Option<Self> {
        Self::with_font(
            b,
            columns,
            previous,
            injections,
            [widths[0], widths[1], 14.],
            keep,
        )
    }
    pub fn with_font(
        b: &PieceTree,
        columns: usize,
        previous: Option<&WrapIndex>,
        injections: &std::collections::HashMap<usize, Vec<super::wrapping::Injection>>,
        widths: [f64; 3],
        keep: impl Fn() -> bool,
    ) -> Option<Self> {
        Self::with_rules(
            b,
            columns,
            previous,
            injections,
            widths,
            &LineBreakRules::default(),
            keep,
        )
    }
    pub fn with_rules(
        b: &PieceTree,
        columns: usize,
        previous: Option<&WrapIndex>,
        injections: &std::collections::HashMap<usize, Vec<super::wrapping::Injection>>,
        widths: [f64; 3],
        rules: &LineBreakRules,
        keep: impl Fn() -> bool,
    ) -> Option<Self> {
        let previous = previous.filter(|p| p.widths == widths && &p.rules == rules);
        let classifier = rules.classifier();
        let options = rules.options(columns, widths);
        let mut previous_injected = false;
        let mut result = Self {
            columns,
            widths,
            rules: rules.clone(),
            #[cfg(windows)]
            measured_font: None,
            injected: !injections.is_empty(),
            lines: Vec::with_capacity(b.line_count()),
            prefix: vec![0],
        };
        let mut last: Vec<u16> = Vec::new();
        let mut cached = None;
        b.visit_lines(0..b.len(), |_, line| {
            if !keep() {
                return false;
            }
            let injections = injections
                .get(&(result.lines.len() + 1))
                .map_or(&[][..], Vec::as_slice);
            if line != last || previous_injected || !injections.is_empty() {
                let previous = previous
                    .and_then(|p| p.lines.get(result.lines.len()))
                    .and_then(Option::as_deref);
                cached = if !injections.is_empty() {
                    project(line, injections, options, &classifier)
                } else {
                    match previous {
                        Some(p) => super::wrapping::reflow(line, p, options, &classifier),
                        None => project(line, &[], options, &classifier),
                    }
                }
                .map(Arc::new);
                previous_injected = !injections.is_empty();
                last.clear();
                last.extend_from_slice(line);
            }
            result.prefix.push(
                result.prefix.last().unwrap() + cached.as_ref().map_or(1, |p| p.breaks.len()),
            );
            result.lines.push(cached.clone());
            true
        });
        (result.lines.len() == b.line_count() && keep()).then_some(result)
    }
    #[cfg(windows)]
    pub fn measured(
        b: &PieceTree,
        config: &super::wrapping::advanced::Config,
        injections: &std::collections::HashMap<usize, Vec<super::wrapping::Injection>>,
        previous: Option<(&Self, &ContentChanged)>,
        computer: &super::wrapping::advanced::Computer,
        keep: impl Fn() -> bool,
    ) -> Result<Self, String> {
        let previous = previous.filter(|(p, _)| {
            p.measured_font.as_ref() == Some(&config.font)
                && p.columns == config.columns
                && p.widths == config.widths
                && p.rules == config.rules
                && !p.injected
                && injections.is_empty()
        });
        let groups = previous.and_then(|(p, e)| p.edited_lines(b, e).map(|edits| (p, edits)));
        let (mut index, changes) = if let Some((p, edits)) = groups {
            (p.clone(), edits)
        } else {
            (
                Self {
                    measured_font: Some(config.font.clone()),
                    injected: !injections.is_empty(),
                    columns: config.columns,
                    widths: config.widths,
                    rules: config.rules.clone(),
                    ..Default::default()
                },
                vec![(1, 0, 1, b.line_count())],
            )
        };
        let mut first = index.lines.len();
        for (a, z, start, end) in changes {
            let updated = super::wrapping::advanced::measure_lines(
                b,
                start..=end,
                injections,
                config,
                computer,
                &keep,
            )?;
            first = first.min(a - 1);
            index.lines.splice(a - 1..z, updated);
        }
        if !keep() {
            return Err("Layout cancelled".into());
        }
        if index.prefix.is_empty() {
            index.prefix.push(0);
        }
        index.prefix.truncate(first + 1);
        for line in &index.lines[first..] {
            index
                .prefix
                .push(index.prefix.last().unwrap() + line.as_ref().map_or(1, |p| p.breaks.len()));
        }
        Ok(index)
    }
    pub fn data(&self, line: usize) -> Option<&Arc<LineProjection>> {
        self.lines.get(line - 1).and_then(Option::as_ref)
    }
    #[cfg(windows)]
    pub fn measured_half_width(&self) -> Option<f32> {
        self.measured_font.as_ref().map(|_| self.widths[0] as f32)
    }
    pub fn columns(&self) -> usize {
        self.columns
    }
    pub fn line_start(&self, line: usize) -> usize {
        self.prefix
            .get(line.saturating_sub(1))
            .map_or(line, |n| n + 1)
    }
    pub fn total(&self, logical: usize) -> usize {
        self.prefix.last().copied().unwrap_or(logical)
    }
    pub fn output(&self, p: Position) -> (usize, usize) {
        self.output_affine(p, Affinity::None)
    }
    fn output_affine(&self, p: Position, affinity: Affinity) -> (usize, usize) {
        let first = self.line_start(p.line);
        let offset = p.column - 1;
        if let Some(Some(projection)) = self.lines.get(p.line - 1) {
            let (i, c) = projection.output(offset, affinity);
            (first + i, c)
        } else {
            (first, offset)
        }
    }
    fn segment(&self, row: usize) -> Segment {
        if self.prefix.is_empty() {
            return Segment {
                line: row,
                start: 0,
                end: usize::MAX,
                indent: 0,
                first: true,
            };
        }
        let line = self
            .prefix
            .partition_point(|&p| p < row)
            .clamp(1, self.lines.len().max(1));
        let index = row.saturating_sub(self.line_start(line));
        if let Some(Some(p)) = self.lines.get(line - 1) {
            let i = index.min(p.breaks.len() - 1);
            Segment {
                line,
                start: if i == 0 { 0 } else { p.breaks[i - 1] },
                end: p.breaks[i],
                indent: if i == 0 { 0 } else { p.indent },
                first: i == 0,
            }
        } else {
            Segment {
                line,
                start: 0,
                end: usize::MAX,
                indent: 0,
                first: true,
            }
        }
    }
    /// Keep unchanged visual rows available until the browser finishes measuring an edit.
    /// The edited line's previous boundaries follow the same UTF-16 replacements as the text.
    pub fn provisional(&self, b: &PieceTree, event: &ContentChanged) -> Option<Self> {
        let groups = self.edited_lines(b, event)?;
        let mut index = self.clone();
        #[cfg(windows)]
        {
            index.measured_font = None;
        }
        let mut first = index.lines.len();
        for (a, z, new_a, new_z) in groups {
            first = first.min(a - 1);
            let mut replacement = vec![None; new_z + 1 - new_a];
            if a == z && new_a == new_z {
                if let Some(old) = index.data(a).filter(|p| p.chunks.is_empty()) {
                    let len = b.line_end(new_a) - b.line_start(new_a);
                    let mut breaks = vec![];
                    let mut columns = vec![];
                    for (i, &at) in old.breaks.iter().enumerate() {
                        let mut shifted = at;
                        for c in event
                            .changes
                            .iter()
                            .filter(|c| c.range.start.line == a && c.range.end.line == a)
                        {
                            let start = c.range.start.column - 1;
                            if start < shifted {
                                shifted = shifted
                                    .saturating_sub((c.range.end.column - 1).min(shifted) - start)
                                    + c.text.len();
                            }
                        }
                        let end = if i + 1 == old.breaks.len() {
                            len
                        } else {
                            shifted.min(len)
                        };
                        if end > breaks.last().copied().unwrap_or(0) {
                            breaks.push(end);
                            columns.push(
                                old.columns.get(i).copied().unwrap_or(at as f64)
                                    + (end as f64 - at as f64),
                            );
                        }
                    }
                    if breaks.len() > 1 {
                        replacement[0] =
                            Some(Arc::new(LineProjection::plain(breaks, columns, old.indent)));
                    }
                }
            }
            index.lines.splice(a - 1..z, replacement);
        }
        index.prefix.truncate(first + 1);
        for p in &index.lines[first..] {
            index
                .prefix
                .push(index.prefix.last().unwrap() + p.as_ref().map_or(1, |p| p.breaks.len()));
        }
        Some(index)
    }
    fn edited_lines(
        &self,
        b: &PieceTree,
        event: &ContentChanged,
    ) -> Option<Vec<(usize, usize, usize, usize)>> {
        let mut groups: Vec<(usize, usize, isize)> = vec![];
        for c in event.changes.iter().rev() {
            let start = c.range.start.line;
            let end = c.range.end.line;
            let delta =
                c.text.iter().filter(|&&u| u == 10).count() as isize - (end - start) as isize;
            if start == 0 || end > self.lines.len() {
                return None;
            }
            if let Some(last) = groups.last_mut() {
                if start <= last.1 {
                    last.1 = last.1.max(end);
                    last.2 += delta;
                    continue;
                }
            }
            groups.push((start, end, delta));
        }
        let total_delta: isize = groups.iter().map(|g| g.2).sum();
        if self.lines.len().checked_add_signed(total_delta) != Some(b.line_count()) {
            return None;
        }

        let mut shift = total_delta;
        let mut changes = Vec::with_capacity(groups.len());
        for (start, end, delta) in groups.into_iter().rev() {
            let new_end = end.checked_add_signed(shift)?;
            shift -= delta;
            changes.push((start, end, start.checked_add_signed(shift)?, new_end));
        }
        Some(changes)
    }
    pub fn update(&mut self, b: &PieceTree, event: &ContentChanged) -> bool {
        #[cfg(windows)]
        if self.measured_font.is_some() {
            return false;
        }
        if self.injected || self.columns == 0 {
            return false;
        }
        let Some(groups) = self.edited_lines(b, event) else {
            return false;
        };
        let opts = self.rules.options(self.columns, self.widths);
        let classifier = self.rules.classifier();
        let mut earliest = self.lines.len();
        for (start, end, new_start, new_end) in groups {
            let updated: Vec<_> = (new_start..=new_end)
                .map(|l| {
                    project(
                        &b.slice(b.line_start(l)..b.line_end(l)),
                        &[],
                        opts,
                        &classifier,
                    )
                    .map(Arc::new)
                })
                .collect();
            let old = &self.lines[start - 1..end];
            if old.len() != updated.len()
                || old.iter().zip(&updated).any(|(a, b)| {
                    a.as_ref().map_or(1, |p| p.breaks.len())
                        != b.as_ref().map_or(1, |p| p.breaks.len())
                })
            {
                earliest = earliest.min(start - 1);
            }
            self.lines.splice(start - 1..end, updated);
        }
        if earliest < self.lines.len() || self.prefix.len() != self.lines.len() + 1 {
            self.prefix.truncate(earliest + 1);
            for r in &self.lines[earliest..] {
                self.prefix
                    .push(self.prefix.last().unwrap() + r.as_ref().map_or(1, |p| p.breaks.len()));
            }
        }
        true
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub indent: usize,
    pub first: bool,
}
#[derive(Default, Clone)]
pub struct ViewLines {
    model_hidden: HiddenLines,
    pub wrap: Arc<WrapIndex>,
    hidden: HiddenLines,
}
impl ViewLines {
    pub fn decoration_rows(
        &self,
        b: &PieceTree,
        range: super::core::Range,
        whole: bool,
        empty_affinity: Affinity,
    ) -> (usize, usize) {
        let project = |mut p: Position, affinity, below| {
            if let Some((a, z)) = self.model_hidden.covering(p.line) {
                p = if below && z < b.line_count() {
                    Position::new(z + 1, 1)
                } else {
                    b.position_at(b.line_end(a - 1))
                };
            }
            self.hidden
                .view_line(self.wrap.output_affine(p, affinity).0)
        };
        let (a, z) = if whole {
            (
                project(Position::new(range.start.line, 1), Affinity::Left, true),
                project(
                    b.position_at(b.line_end(range.end.line)),
                    Affinity::Right,
                    false,
                ),
            )
        } else if range.start == range.end {
            let row = project(range.start, empty_affinity, false);
            (row, row)
        } else {
            (
                project(range.start, Affinity::Right, false),
                project(range.end, Affinity::Left, false),
            )
        };
        (a.min(z), a.max(z))
    }
    pub fn model_hidden(&self) -> &HiddenLines {
        &self.model_hidden
    }
    pub fn model_to_folded_line(&self, line: usize) -> usize {
        self.model_hidden.view_line(line)
    }
    pub fn folded_to_model_line(&self, line: usize) -> usize {
        self.model_hidden.model_line(line)
    }
    pub fn new(wrap: Arc<WrapIndex>, hide: &HiddenLines) -> Self {
        let hidden = HiddenLines::from_intervals(
            hide.spans()
                .map(|(a, b)| (wrap.line_start(a), wrap.line_start(b + 1) - 1)),
        );
        Self {
            wrap,
            hidden,
            model_hidden: hide.clone(),
        }
    }
    pub fn total(&self, logical: usize) -> usize {
        self.hidden.view_line(self.wrap.total(logical))
    }
    pub fn output(&self, p: Position) -> (usize, usize) {
        let (raw, col) = self.wrap.output(p);
        (self.hidden.view_line(raw), col)
    }
    pub fn segment(&self, row: usize) -> Segment {
        self.wrap.segment(self.hidden.model_line(row))
    }
    pub fn input(&self, row: usize, column: usize, b: &PieceTree) -> Position {
        let s = self.segment(row);
        let data = self.wrap.data(s.line);
        let max = data
            .and_then(|p| p.breaks.last().copied())
            .unwrap_or_else(|| b.line_end(s.line) - b.line_start(s.line))
            .min(s.end);
        let offset = s
            .start
            .saturating_add(column.saturating_sub(s.indent))
            .min(max);
        Position::new(
            s.line,
            data.map_or(offset, |p| p.original_offset(offset)) + 1,
        )
    }
}
