// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// indentRangeProvider.ts and editor/common/model/utils.ts
use super::regions::{FoldRange, FoldingRegions, MAX_LINE, MAX_REGIONS};
use crate::editor::piece_tree::PieceTree;
use regress::Regex;
pub enum Markers {
    Combined(Regex),
    Separate(Regex, Regex),
}
impl Markers {
    pub fn compile(
        start: &str,
        start_flags: &str,
        end: &str,
        end_flags: &str,
    ) -> Result<Self, regress::Error> {
        if start_flags == end_flags {
            Ok(Self::Combined(Regex::with_flags(
                &format!("({start})|(?:{end})"),
                start_flags,
            )?))
        } else {
            Ok(Self::Separate(
                Regex::with_flags(start, start_flags)?,
                Regex::with_flags(end, end_flags)?,
            ))
        }
    }
    fn is_start(&self, line: &[u16]) -> Option<bool> {
        match self {
            Self::Combined(re) => {
                let m = re.find_from_utf16(line, 0).next()?;
                Some(m.group(1).is_some_and(|s| !s.is_empty()))
            }
            Self::Separate(start, end) => {
                if start.find_from_utf16(line, 0).next().is_some() {
                    Some(true)
                } else if end.find_from_utf16(line, 0).next().is_some() {
                    Some(false)
                } else {
                    None
                }
            }
        }
    }
}
pub fn indent_level(line: &[u16], tab: usize) -> Option<usize> {
    let mut indent = 0;
    for &c in line {
        match c {
            32 => indent += 1,
            9 => indent += tab - indent % tab,
            _ => return Some(indent),
        }
    }
    None
}
#[derive(Clone, Copy)]
struct Previous {
    indent: isize,
    end_above: usize,
    line: usize,
}
pub fn compute(
    buffer: &PieceTree,
    tab: usize,
    off_side: bool,
    markers: Option<&Markers>,
    limit: usize,
) -> FoldingRegions {
    compute_while(buffer, tab, off_side, markers, limit, || true).unwrap()
}
pub(super) fn compute_while(
    buffer: &PieceTree,
    tab: usize,
    off_side: bool,
    markers: Option<&Markers>,
    limit: usize,
    keep: impl Fn() -> bool,
) -> Option<FoldingRegions> {
    assert!(tab > 0);
    let limit = limit.min(MAX_REGIONS);
    let sentinel = buffer.line_count() + 1;
    let mut stack = vec![Previous {
        indent: -1,
        end_above: sentinel,
        line: sentinel,
    }];
    let mut found = vec![];
    let mut counts = Vec::new();
    let mut insert_first = |start, end, indent: usize| {
        if end <= MAX_LINE && start <= MAX_LINE {
            found.push((start, end, indent));
            if indent < 1000 {
                if counts.len() <= indent {
                    counts.resize(indent + 1, 0usize);
                }
                counts[indent] += 1;
            }
        }
    };
    for line in (1..sentinel).rev() {
        if !keep() {
            return None;
        }
        let units = buffer.slice(buffer.line_start(line)..buffer.line_end(line));
        let Some(indent) = indent_level(&units, tab) else {
            if off_side {
                stack.last_mut().unwrap().end_above = line;
            }
            continue;
        };
        let level = indent as isize;
        match markers.and_then(|m| m.is_start(&units)) {
            Some(true) => {
                if let Some(i) = stack.iter().rposition(|p| p.indent == -2) {
                    stack.truncate(i + 1);
                    let p = stack.last_mut().unwrap();
                    insert_first(line, p.line, indent);
                    *p = Previous {
                        indent: level,
                        end_above: line,
                        line,
                    };
                    continue;
                }
            }
            Some(false) => {
                stack.push(Previous {
                    indent: -2,
                    end_above: line,
                    line,
                });
                continue;
            }
            None => {}
        }
        if stack.last().unwrap().indent > level {
            while stack.last().unwrap().indent > level {
                stack.pop();
            }
            let end = stack.last().unwrap().end_above - 1;
            if end > line {
                insert_first(line, end, indent);
            }
        }
        if stack.last().unwrap().indent == level {
            stack.last_mut().unwrap().end_above = line;
        } else {
            stack.push(Previous {
                indent: level,
                end_above: line,
                line,
            });
        }
    }
    let mut ranges = Vec::with_capacity(found.len().min(limit));
    if found.len() <= limit {
        ranges.extend(
            found
                .into_iter()
                .rev()
                .map(|(a, b, _)| FoldRange::provider(a, b)),
        );
    } else {
        let mut entries = 0;
        let mut max_indent = counts.len();
        for (i, count) in counts.into_iter().enumerate() {
            if entries + count > limit {
                max_indent = i;
                break;
            }
            entries += count;
        }
        for (a, b, indent) in found.into_iter().rev() {
            if indent < max_indent
                || (indent == max_indent && {
                    let keep = entries < limit;
                    entries += 1;
                    keep
                })
            {
                ranges.push(FoldRange::provider(a, b));
            }
        }
        // Upstream allocates two zero-filled Uint32Arrays of exactly limit entries.
        ranges.resize_with(limit, || FoldRange::provider(0, 0));
    }
    Some(FoldingRegions::from_ranges(&ranges).expect("collector enforces the packed region limits"))
}
