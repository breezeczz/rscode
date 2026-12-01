// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// syntaxRangeProvider.ts (sanitizeRanges) and vscode-json-languageservice jsonFolding.ts.
use super::regions::{FoldRange, FoldingRegions, MAX_LINE, MAX_REGIONS};
use crate::editor::piece_tree::PieceTree;
#[derive(Clone)]
pub struct ProviderRange {
    pub start: usize,
    pub end: usize,
    pub rank: usize,
    pub kind: Option<String>,
}
pub fn sanitize(mut ranges: Vec<ProviderRange>, limit: usize) -> FoldingRegions {
    ranges.sort_by_key(|r| (r.start, r.rank));
    let mut top: Option<&ProviderRange> = None;
    let mut parents = vec![];
    let mut kept = Vec::new();
    let mut counts = Vec::new();
    for entry in &ranges {
        if let Some(last) = top {
            if entry.start <= last.start {
                continue;
            }
            if entry.end <= last.end {
                parents.push(last);
                top = Some(entry);
            } else if entry.start > last.end {
                while parents.last().is_some_and(|r| entry.start > r.end) {
                    parents.pop();
                }
                top = Some(entry);
            }
        } else {
            top = Some(entry);
        }
        if entry.end <= MAX_LINE && entry.start <= MAX_LINE {
            let level = parents.len();
            kept.push((entry, level));
            if level < 30 {
                if counts.len() <= level {
                    counts.resize(level + 1, 0usize);
                }
                counts[level] += 1;
            }
        }
    }
    let limit = limit.min(MAX_REGIONS);
    let restricted = kept.len() > limit;
    let mut max = counts.len();
    let mut entries = 0;
    if restricted {
        for (i, n) in counts.into_iter().enumerate() {
            if entries + n > limit {
                max = i;
                break;
            }
            entries += n;
        }
    }
    let mut out = vec![];
    for (r, level) in kept {
        if !restricted
            || level < max
            || (level == max && {
                let ok = entries < limit;
                entries += 1;
                ok
            })
        {
            let mut range = FoldRange::provider(r.start, r.end);
            range.kind = r.kind.clone();
            out.push(range);
        }
    }
    if restricted {
        out.resize_with(limit, || FoldRange::provider(0, 0));
    }
    FoldingRegions::from_ranges(&out).unwrap()
}
pub fn json_folding(b: &PieceTree, limit: usize) -> FoldingRegions {
    json_folding_while(b, limit, || true).unwrap()
}
pub(super) fn json_folding_while(
    b: &PieceTree,
    limit: usize,
    keep: impl Fn() -> bool,
) -> Option<FoldingRegions> {
    let mut ranges = vec![];
    let mut stack: Vec<(usize, &'static str)> = vec![];
    let mut previous = 0;
    let mut line = 1;
    let total = b.line_count();
    let mut comment: Option<usize> = None;
    let mut recovery_line = None;
    while line <= total {
        if !keep() {
            return None;
        }
        let units = b.slice(b.line_start(line)..b.line_end(line));
        let mut i = 0;
        while i < units.len() {
            if let Some(start) = comment {
                if units[i..].starts_with(&[42, 47]) {
                    if line > start {
                        ranges.push(ProviderRange {
                            start,
                            end: line,
                            kind: Some("comment".into()),
                            rank: 0,
                        });
                        previous = start;
                    }
                    comment = None;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            match units[i] {
                34 => {
                    i += 1;
                    while i < units.len() {
                        let c = units[i];
                        i += 1;
                        if c == 92 {
                            i = (i + 1).min(units.len())
                        } else if c == 34 {
                            break;
                        }
                    }
                }
                123 | 91 => {
                    stack.push((line, if units[i] == 123 { "object" } else { "array" }));
                    i += 1;
                }
                125 | 93 => {
                    let kind = if units[i] == 125 { "object" } else { "array" };
                    if stack.last().is_some_and(|t| t.1 == kind) {
                        let (start, _) = stack.pop().unwrap();
                        if line > start + 1 && previous != start {
                            ranges.push(ProviderRange {
                                start,
                                end: line - 1,
                                kind: Some(kind.into()),
                                rank: 0,
                            });
                            previous = start;
                        }
                    }
                    i += 1;
                }
                47 if units.get(i + 1) == Some(&42) => {
                    comment = Some(line);
                    i += 2;
                }
                47 if units.get(i + 1) == Some(&47) => {
                    let text = String::from_utf16_lossy(&units[i + 2..]);
                    let first = text.trim_start();
                    let boundary = |s: &str| {
                        s.chars()
                            .next()
                            .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
                    };
                    if first.strip_prefix("#region").is_some_and(boundary) {
                        stack.push((line, "region"));
                    } else if text
                        .match_indices("endregion")
                        .any(|(i, _)| boundary(&text[i + 9..]))
                    {
                        if let Some(j) = stack.iter().rposition(|t| t.1 == "region") {
                            let start = stack[j].0;
                            stack.truncate(j);
                            if line > start && previous != start {
                                ranges.push(ProviderRange {
                                    start,
                                    end: line,
                                    kind: Some("region".into()),
                                    rank: 0,
                                });
                                previous = start;
                            }
                        }
                    }
                    break;
                }
                _ => i += 1,
            }
        }
        if line == total {
            if let Some(start) = comment.take() {
                if start < total && recovery_line != Some(start) {
                    recovery_line = Some(start);
                    line = start + 1;
                    continue;
                }
            }
        }
        line += 1;
    }
    Some(sanitize(ranges, limit))
}
