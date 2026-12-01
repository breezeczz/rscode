// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// comment.ts, lineCommentCommand.ts, blockCommentCommand.ts.
use super::*;
use serde::Deserialize;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Toggle,
    Add,
    Remove,
    Block,
}
pub const ACTIONS: &[(Action, &str, &str)] = &[
    (
        Action::Toggle,
        "Toggle Line Comment",
        "editor.action.commentLine",
    ),
    (
        Action::Add,
        "Add Line Comment",
        "editor.action.addCommentLine",
    ),
    (
        Action::Remove,
        "Remove Line Comment",
        "editor.action.removeCommentLine",
    ),
    (
        Action::Block,
        "Toggle Block Comment",
        "editor.action.blockComment",
    ),
];
#[derive(Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Comments {
    pub line_comment_token: Option<String>,
    pub line_comment_no_indent: bool,
    pub block_comment_start_token: Option<String>,
    pub block_comment_end_token: Option<String>,
}
impl Comments {
    pub fn language(cfg: &serde_json::Value) -> Self {
        let rule = &cfg["comments"];
        let line = &rule["lineComment"];
        Self {
            line_comment_token: line
                .as_str()
                .or_else(|| line["comment"].as_str())
                .map(str::to_owned),
            line_comment_no_indent: line["noIndent"].as_bool().unwrap_or(false),
            block_comment_start_token: rule["blockComment"][0].as_str().map(str::to_owned),
            block_comment_end_token: rule["blockComment"][1].as_str().map(str::to_owned),
        }
    }
}
#[derive(Clone, Deserialize, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Preflight {
    pub ignore: bool,
    pub comment_str: String,
    pub comment_str_offset: usize,
    pub comment_str_length: usize,
}
fn space(c: u16) -> bool {
    matches!(c, 9 | 32)
}
fn matches_ignore_ascii(a: &[u16], token: &[u16]) -> bool {
    a.len() >= token.len()
        && a.iter().zip(token).all(|(&a, &b)| {
            a == b || a < 128 && b < 128 && (a as u8).eq_ignore_ascii_case(&(b as u8))
        })
}
pub fn analyze(
    action: Action,
    spaces: bool,
    empty: bool,
    first: bool,
    no_indent: bool,
    text: &[Vec<u16>],
    data: &mut [Preflight],
) -> bool {
    let mut remove = action != Action::Add;
    let mut blanks = true;
    for (i, (l, d)) in text.iter().zip(&mut *data).enumerate() {
        if i == 0 && first {
            d.ignore = true;
            continue;
        }
        let Some(start) = l.iter().position(|&c| !space(c)) else {
            d.ignore = empty;
            d.comment_str_offset = if no_indent { 0 } else { l.len() };
            continue;
        };
        blanks = false;
        d.ignore = false;
        d.comment_str_offset = if no_indent { 0 } else { start };
        if remove
            && !matches_ignore_ascii(
                &l[d.comment_str_offset..],
                &d.comment_str.encode_utf16().collect::<Vec<_>>(),
            )
        {
            if action == Action::Toggle {
                remove = false
            } else if action == Action::Remove {
                d.ignore = true
            }
        }
        if remove && spaces && l.get(start + d.comment_str_length) == Some(&32) {
            d.comment_str_length += 1;
        }
    }
    if action == Action::Toggle && blanks {
        remove = false;
        for d in data {
            d.ignore = false;
        }
    }
    remove
}
pub fn align(text: &[Vec<u16>], data: &mut [Preflight], size: usize) {
    let next = |v: usize, c: u16| v + if c == 9 { size - v % size } else { 1 };
    let min = data
        .iter()
        .zip(text)
        .filter(|(d, _)| !d.ignore)
        .map(|(d, l)| {
            l.iter()
                .take(d.comment_str_offset)
                .fold(0, |v, &c| next(v, c))
        })
        .min()
        .unwrap_or(0)
        / size
        * size;
    for (d, l) in data.iter_mut().zip(text) {
        if d.ignore {
            continue;
        }
        let mut v = 0;
        let mut i = 0;
        while v < min && i < d.comment_str_offset {
            v = next(v, l[i]);
            i += 1;
        }
        d.comment_str_offset = i - usize::from(v > min);
    }
}
fn last_at(l: &[u16], t: &[u16], i: usize) -> Option<usize> {
    l.windows(t.len())
        .enumerate()
        .take(i.saturating_add(1))
        .filter_map(|(i, sub)| (sub == t).then_some(i))
        .next_back()
}
fn first_at(l: &[u16], t: &[u16], i: usize) -> Option<usize> {
    l.get(i..)?
        .windows(t.len())
        .position(|v| v == t)
        .map(|n| i + n)
}
struct BlockResult {
    target: Target,
    single: bool,
}
fn block(
    tx: &mut Transaction,
    b: &PieceTree,
    s: Selection,
    cfg: &Comments,
    spaces: bool,
    fallback: bool,
) -> Option<BlockResult> {
    let (open, close) = (
        cfg.block_comment_start_token.as_deref()?,
        cfg.block_comment_end_token.as_deref()?,
    );
    if open.is_empty() || close.is_empty() {
        return None;
    }
    let r = s.range();
    let mut a = r.start.line;
    let mut z = r.end.line;
    let first = b.slice(b.line_start(a)..b.line_end(a));
    let last = b.slice(b.line_start(z)..b.line_end(z));
    let ot: Vec<_> = open.encode_utf16().collect();
    let ct: Vec<_> = close.encode_utf16().collect();
    let lead = first.iter().position(|&c| !space(c)).unwrap_or(first.len());
    let mut left = last_at(
        &first,
        &ot,
        if fallback {
            ct.len() + (r.start.column - 1).max(lead)
        } else {
            r.start.column - 1 + ot.len()
        },
    );
    let mut right = first_at(
        &last,
        &ct,
        (r.end.column - 1).saturating_sub(if fallback { ot.len() } else { ct.len() }),
    );
    if fallback {
        if let (Some(i), None) = (left, right) {
            right = first_at(&first, &ct, i + ot.len());
            z = a
        }
        if let (None, Some(j)) = (left, right) {
            left = last_at(&last, &ot, j);
            a = z;
        }
        if r.is_empty() && (left.is_none() || right.is_none()) {
            left = first_at(&first, &ot, 0);
            right = left.and_then(|i| first_at(&last, &ct, i + ot.len()));
        }
    } else if let (Some(i), Some(j)) = (left, right) {
        let interior = i + ot.len();
        let invalid = if a == z {
            first_at(&first[interior.min(j)..interior.max(j)], &ct, 0).is_some()
        } else {
            first_at(&first[interior..], &ct, 0).is_some() || first_at(&last[..j], &ct, 0).is_some()
        };
        if invalid {
            left = None;
            right = None;
        }
    }
    if let (Some(i), Some(j)) = (left, right) {
        let start = b.line_start(a) + i;
        let end = b.line_start(z) + j + ct.len();
        let mut inner_start = start + ot.len();
        let mut inner_end = end - ct.len();
        if spaces && b.unit(inner_start) == Some(32) {
            inner_start += 1;
        }
        if spaces && inner_end > 0 && b.unit(inner_end - 1) == Some(32) {
            inner_end -= 1;
        }
        if inner_start == inner_end {
            tx.edit(b, start..end, "");
            return Some(BlockResult {
                target: Target::Inserted(start, 0, 0),
                single: true,
            });
        }
        // Inner text between the two delimiters becomes the resulting block selection.
        let (a, z) = (inner_start.min(inner_end), inner_start.max(inner_end));
        tx.edit(b, start..a, "");
        tx.edit(b, z..end, "");
        return Some(BlockResult {
            target: Target::Track(
                Cursor {
                    anchor: a,
                    active: z,
                },
                Stickiness::Never,
            ),
            single: false,
        });
    }
    let (a, z) = if fallback {
        let to = b.line_end(r.end.line);
        (b.line_start(r.start.line) + lead, to)
    } else {
        (b.offset_at(r.start), b.offset_at(r.end))
    };
    if a == z {
        tx.edit(b, a..a, &format!("{open}  {close}"));
        return Some(BlockResult {
            target: Target::Inserted(a, ot.len() + 1, ot.len() + 1),
            single: true,
        });
    }
    let gap = if spaces { " " } else { "" };
    tx.edit(b, a..a, &format!("{open}{gap}"));
    tx.edit(b, z..z, &format!("{gap}{close}"));
    Some(BlockResult {
        target: Target::Track(
            Cursor {
                anchor: a,
                active: z,
            },
            Stickiness::Never,
        ),
        single: false,
    })
}
pub fn run(
    m: &mut TextModel,
    action: Action,
    cfg: &Comments,
    indent_size: usize,
    spaces: bool,
    ignore_empty: bool,
    ignore_first: bool,
) -> Result<(), String> {
    let b = &m.buffer;
    let mut tx = Transaction::default();
    let mut order: Vec<_> = m.cursors.iter().copied().enumerate().collect();
    order.sort_by_key(|(_, c)| (c.range().start, c.range().end));
    let mut ignore = vec![ignore_first; order.len()];
    let mut last = 0;
    for i in 1..order.len() {
        if b.position_at(order[last].1.range().end).line
            == b.position_at(order[i].1.range().start).line
        {
            if order[last].0 < order[i].0 {
                ignore[i] = true
            } else {
                ignore[last] = true;
                last = i;
            }
        }
    }
    for (i, (_, c)) in order.into_iter().enumerate() {
        let mut sel = selection(b, c);
        let r = sel.range();
        if action == Action::Block {
            if let Some(res) = block(&mut tx, b, sel, cfg, spaces, false) {
                tx.targets.push(res.target);
            }
            continue;
        }
        if r.is_single_line() && ignore[i] {
            let z = b.line_end(r.end.line);
            let end = b.line_start(r.end.line + 1);
            tx.edit(b, z..end, if end > z { b.eol } else { "" });
            tx.targets.push(Target::Track(c, command_stick(b, c)));
            continue;
        }
        let down = !r.is_single_line() && r.end.column == 1;
        if down {
            let end = b.position_at(b.line_end(r.end.line - 1));
            sel = sel.set_end(end);
        }
        let r = sel.range();
        let tracked = cursor(b, sel);
        let mut delta = 0;
        if let Some(token) = cfg.line_comment_token.as_ref().filter(|s| !s.is_empty()) {
            let lines: Vec<_> = (r.start.line..=r.end.line)
                .map(|n| b.slice(b.line_start(n)..b.line_end(n)))
                .collect();
            let mut data = vec![
                Preflight {
                    comment_str: token.clone(),
                    comment_str_length: length(token),
                    ..Default::default()
                };
                lines.len()
            ];
            let remove = analyze(
                action,
                spaces,
                ignore_empty,
                ignore[i],
                cfg.line_comment_no_indent,
                &lines,
                &mut data,
            );
            if !remove {
                align(&lines, &mut data, indent_size);
            }
            for (j, d) in data.iter().enumerate() {
                if d.ignore {
                    continue;
                }
                let n = r.start.line + j;
                let at = b.line_start(n) + d.comment_str_offset;
                if remove {
                    tx.edit(b, at..(at + d.comment_str_length).min(b.line_end(n)), "")
                } else {
                    let value = format!("{token}{}", if spaces { " " } else { "" });
                    tx.edit(b, at..at, &value);
                    if at == tracked.active && at == b.line_end(n) {
                        delta = length(&value);
                    }
                }
            }
        } else if let Some(res) = block(&mut tx, b, sel, cfg, spaces, true) {
            if res.single && tx.edits.last().is_some_and(|e| !e.text.is_empty()) {
                delta = length(cfg.block_comment_start_token.as_deref().unwrap()) + 1
            }
        }
        tx.targets.push(Target::Adjusted(
            tracked,
            command_stick(b, tracked),
            down,
            delta,
        ));
    }
    tx.apply(m)
}
