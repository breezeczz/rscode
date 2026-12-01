// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// ClipboardUtils, ViewModel.getPlainTextToCopy, PasteOperation, and ColumnSelectionPasteCommand.
use super::{
    model::{Cursor, Edit, TextModel},
    navigation::{column_from_visible, visible},
    piece_tree::{normalize_eol, PieceTree},
};
use serde::{Deserialize, Serialize};
use std::ops::Range;
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Metadata {
    pub version: u8,
    pub is_from_empty_selection: bool,
    pub is_block: bool,
    pub multicursor_text: Option<Vec<String>>,
    pub mode: Option<String>,
}
pub fn file_list_text(paths: &[String]) -> String {
    paths.join("\n")
}
impl Metadata {
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let bytes = bytes.split(|b| *b == 0).next()?;
        let m: Self = serde_json::from_slice(bytes).ok()?;
        (m.version == 1).then_some(m)
    }
}
#[derive(Default)]
pub struct LastCopy(Option<(String, Metadata)>);
impl LastCopy {
    pub fn set(&mut self, text: String, metadata: Metadata) {
        self.0 = Some((text, metadata));
    }
    pub fn lookup(&mut self, text: &str) -> Option<Metadata> {
        if let Some((value, meta)) = &self.0 {
            if value == text {
                return Some(meta.clone());
            }
        }
        self.0 = None;
        None
    }
}
pub struct CopyData {
    pub text: String,
    pub ranges: Vec<Range<usize>>,
    pub metadata: Metadata,
}
pub fn copy(
    b: &PieceTree,
    selections: &[Cursor],
    empty_selection: bool,
    block: bool,
    windows: bool,
) -> CopyData {
    let eol = if windows { "\r\n" } else { b.eol };
    let mut sorted: Vec<_> = selections.iter().map(|c| c.range()).collect();
    sorted.sort_by_key(|r| (r.start, r.end));
    let mut parts = vec![];
    let mut ranges = vec![];
    let mut prev = 0;
    for r in sorted {
        let line = b.position_at(r.start).line;
        if !r.is_empty() {
            let s = String::from_utf16_lossy(&b.slice(r.clone()));
            parts.push(normalize_eol(&s, eol));
            ranges.push(r);
        } else if empty_selection && line != prev {
            let range = b.line_start(line)..b.line_end(line);
            parts.push(String::from_utf16_lossy(&b.slice(range.clone())) + eol);
            ranges.push(range);
        }
        prev = line;
    }
    let text = parts.join(b.eol);
    let multi = (parts.len() != 1 && (empty_selection || !parts.is_empty())).then_some(parts);
    CopyData {
        text,
        ranges,
        metadata: Metadata {
            version: 1,
            is_block: block,
            multicursor_text: multi,
            is_from_empty_selection: empty_selection
                && selections.len() == 1
                && selections[0].range().is_empty(),
            mode: None,
        },
    }
}
pub fn cut(m: &mut TextModel, include_empty: bool) -> Result<(), String> {
    let b = &m.buffer;
    let mut sels = m.cursors.clone();
    sels.sort_by_key(|c| (c.range().start, c.range().end));
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut last_full_line = None;
    for c in sels {
        let mut r = c.range();
        if r.is_empty() {
            if !include_empty {
                continue;
            }
            let n = b.position_at(c.active).line;
            r = if n < b.line_count() {
                b.line_start(n)..b.line_start(n + 1)
            } else if n > 1 && last_full_line != Some(n) {
                b.line_end(n - 1)..b.line_end(n)
            } else {
                b.line_start(n)..b.line_end(n)
            };
            last_full_line = Some(b.position_at(r.end).line);
        }
        if r.is_empty() {
            continue;
        }
        if let Some(last) = ranges.last_mut() {
            if last.end > r.start {
                last.end = last.end.max(r.end);
                continue;
            }
        }
        ranges.push(r);
    }
    let mut delta = 0;
    let cursors = ranges
        .iter()
        .map(|r| {
            let p = r.start - delta;
            delta += r.len();
            Cursor::at(p)
        })
        .collect::<Vec<_>>();
    if ranges.is_empty() {
        return Ok(());
    }
    m.apply(
        ranges
            .into_iter()
            .map(|range| Edit {
                range,
                text: vec![],
            })
            .collect(),
        false,
    )?;
    m.cursors = super::commands::multicursor::normalize(cursors);
    m.record_final_selection();
    Ok(())
}
pub struct PasteOptions {
    pub tab: usize,
    pub spread: bool,
    pub overtype: bool,
    pub read_only: bool,
}
impl Default for PasteOptions {
    fn default() -> Self {
        Self {
            tab: 4,
            spread: true,
            overtype: false,
            read_only: false,
        }
    }
}
fn lines(s: &str) -> Vec<String> {
    normalize_eol(s, "\n")
        .split('\n')
        .map(str::to_owned)
        .collect()
}
fn replace(b: &PieceTree, mut r: Range<usize>, s: &str, overtype: bool) -> Edit {
    let n = s.encode_utf16().count();
    if overtype {
        let line = b.position_at(r.end).line;
        let delta = n as isize - isize::from(!r.is_empty());
        r.end = r.end.saturating_add_signed(delta).min(b.line_end(line));
        r.end = r.end.max(r.start);
    }
    Edit {
        range: r,
        text: normalize_eol(s, b.eol).encode_utf16().collect(),
    }
}
pub fn paste(
    m: &mut TextModel,
    s: &str,
    metadata: Option<&Metadata>,
    cfg: &PasteOptions,
) -> Result<(), String> {
    if cfg.read_only {
        return Ok(());
    }
    let b = &m.buffer;
    let mut cursors = m.cursors.clone();
    let mut edits = vec![];
    let mut linewise = metadata.is_some_and(|md| md.is_from_empty_selection);
    let block = metadata.is_some_and(|md| md.is_block) && cfg.spread && cursors.len() == 1;
    let mut preserve = Vec::new();
    if block {
        let r = cursors[0].range();
        let a = b.position_at(r.start);
        let z = b.position_at(r.end);
        let col = visible(
            &b.slice(b.line_start(a.line)..b.line_end(a.line)),
            a.column,
            cfg.tab,
        );
        let mut rows = lines(s);
        let mut widths = vec![];
        for row in &rows {
            let units: Vec<_> = row.encode_utf16().collect();
            let mut pref = vec![32; col];
            pref.extend(units);
            widths.push(visible(&pref, pref.len() + 1, cfg.tab));
        }
        let width = widths.iter().max().copied().unwrap_or(col);
        for (row, n) in rows.iter_mut().zip(widths) {
            row.push_str(&" ".repeat(width - n));
        }
        for (i, row) in rows.iter().enumerate() {
            let n = z.line + i;
            if n > b.line_count() {
                let padding = " ".repeat(col);
                let insert = format!("\n{padding}{}", rows[i..].join(&format!("\n{padding}")));
                edits.push(replace(b, b.len()..b.len(), &insert, false));
                break;
            }
            if i == 0 {
                edits.push(replace(b, r.clone(), row, cfg.overtype));
                continue;
            }
            let start = b.line_start(n);
            let end = b.line_end(n);
            let units = b.slice(start..end);
            let at = start + column_from_visible(&units, col, cfg.tab) - 1;
            let pad = if at == end {
                col.saturating_sub(visible(&units, units.len() + 1, cfg.tab))
            } else {
                0
            };
            edits.push(replace(b, at..at, &(" ".repeat(pad) + row), cfg.overtype));
        }
    } else {
        let mut distributed = None;
        if cursors.len() > 1 {
            if let Some(parts) = metadata
                .and_then(|x| x.multicursor_text.as_ref())
                .filter(|v| v.len() == cursors.len())
            {
                distributed = Some(parts.clone());
            } else if cfg.spread && !linewise {
                let trimmed = s.strip_suffix('\n').unwrap_or(s);
                let rows = lines(trimmed.strip_suffix('\r').unwrap_or(trimmed));
                if rows.len() == cursors.len() {
                    distributed = Some(rows);
                }
            }
        }
        if distributed.is_some() {
            cursors.sort_by_key(|c| (c.range().start, c.range().end));
        }
        for (i, &c) in cursors.iter().enumerate() {
            let part = distributed.as_ref().map_or(s, |p| &p[i]);
            if distributed.is_none()
                && linewise
                && (!c.range().is_empty() || s.find('\n') != s.len().checked_sub(1))
            {
                linewise = false;
            }
            if linewise && distributed.is_none() {
                let p = b.line_start(b.position_at(c.active).line);
                edits.push(replace(b, p..p, part, false));
                preserve.push(Some(c));
            } else {
                edits.push(replace(b, c.range(), part, cfg.overtype));
                preserve.push(None)
            }
        }
    }
    // Compute inverse edit endpoints in original command order, including equal insertion offsets.
    let mut order: Vec<_> = (0..edits.len()).collect();
    order.sort_by_key(|&i| (edits[i].range.start, edits[i].range.end));
    let mut delta = 0isize;
    let mut endpoints = vec![0; edits.len()];
    for i in order {
        let e = &edits[i];
        endpoints[i] = e.range.start.checked_add_signed(delta).unwrap() + e.text.len();
        delta += e.text.len() as isize - e.range.len() as isize;
    }
    let mut result = vec![];
    if block {
        if let Some(&offset) = endpoints.last() {
            result.push(Cursor::at(offset));
        }
    } else {
        for (i, at) in endpoints.into_iter().enumerate() {
            let cursor = if let Some(c) = preserve[i] {
                let mut r = super::decorations::TrackedRange {
                    range: c.range(),
                    stickiness: super::decorations::Stickiness::Before,
                    collapse_on_replace: false,
                };
                let mut order: Vec<_> = edits.iter().enumerate().collect();
                order.sort_by_key(|(_, e)| (e.range.start, e.range.end));
                for (i, e) in order.into_iter().rev() {
                    r.accept_edit(
                        e.range.clone(),
                        e.text.len(),
                        preserve.get(i).is_some_and(Option::is_some),
                    );
                }
                Cursor::at(r.range.start)
            } else {
                Cursor::at(at)
            };
            result.push(cursor);
        }
    }
    let before = m.version;
    m.apply_with_markers(
        edits
            .into_iter()
            .enumerate()
            .map(|(i, e)| (e, preserve.get(i).is_some_and(Option::is_some)))
            .collect(),
        false,
    )?;
    if before != m.version && !result.is_empty() {
        m.cursors = super::commands::multicursor::normalize(result);
        m.record_final_selection();
    }
    Ok(())
}
