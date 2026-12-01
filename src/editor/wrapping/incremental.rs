// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// createLineBreaksFromPreviousLineBreaks: search bidirectionally around the closest previous break.
use super::*;
#[derive(Clone, Copy, Default)]
struct Break {
    offset: usize,
    col: f64,
}
fn nearest(previous: &LineProjection, mut i: isize, ceiling: f64) -> isize {
    if i < 0 || i as usize >= previous.columns.len() {
        return i;
    }
    while ((i + 1) as usize) < previous.columns.len() {
        let d = (previous.columns[i as usize] - ceiling).abs();
        if (previous.columns[(i + 1) as usize] - ceiling).abs() >= d {
            break;
        }
        i += 1;
    }
    i
}
pub fn reflow(
    text: &[u16],
    previous: &LineProjection,
    o: Options,
    classifier: &Classifier,
) -> Option<LineProjection> {
    let cap = o.columns? as f64;
    if text.len() <= 1 {
        return None;
    }
    if previous.breaks.last() != Some(&text.len())
        || previous.columns.len() != previous.breaks.len()
        || !previous.injections.is_empty()
        || o.escaped && text.contains(&34) && text.windows(2).any(|x| x == [92, 110])
    {
        return project(text, &[], o, classifier);
    }
    let indent = wrapped_indent(text, o, cap, None);
    let room = cap - indent as f64;
    let mut ceiling = cap;
    let mut last = Break::default();
    let mut breaks = vec![];
    let mut columns = vec![];
    let mut i = nearest(previous, 0, ceiling);
    while i < previous.breaks.len() as isize {
        let mut origin = if i < 0 {
            Break::default()
        } else {
            Break {
                offset: previous.breaks[i as usize],
                col: previous.columns[i as usize],
            }
        };
        if last.offset > origin.offset {
            origin = last
        }
        let mut good = Break::default();
        let mut forced = Break::default();
        if origin.col <= ceiling {
            let mut col = origin.col;
            let mut at = origin.offset;
            let mut prev = at
                .checked_sub(1)
                .map_or(Class::None, |p| classifier.get(text[p]));
            let mut fits = true;
            while at < text.len() {
                let pos = at;
                let c = text[at];
                let (class, w) = if (0xd800..=0xdbff).contains(&c) {
                    at += 2;
                    (Class::None, 2.)
                } else {
                    at += 1;
                    (classifier.get(c), o.char_width(c, col))
                };
                if pos > last.offset && can_break(prev, c, class, o.keep_all) {
                    good = Break { offset: pos, col };
                }
                col += w;
                if col > ceiling {
                    forced = if pos > last.offset {
                        Break {
                            offset: pos,
                            col: col - w,
                        }
                    } else {
                        Break { offset: at, col }
                    };
                    if col - good.col > room {
                        good.offset = 0;
                    }
                    fits = false;
                    break;
                }
                prev = class;
            }
            if fits {
                if !breaks.is_empty() {
                    breaks.push(text.len());
                    columns.push(*previous.columns.last().unwrap());
                }
                break;
            }
        }
        if good.offset == 0 {
            let mut col = origin.col;
            let mut at = origin.offset;
            let mut current = text.get(at).copied().unwrap_or(0);
            let mut class = classifier.get(current);
            let mut tab = false;
            while at > last.offset {
                let pos = at;
                at -= 1;
                let c = text[at];
                if c == 9 {
                    tab = true;
                    break;
                }
                let (prev, w) = if (0xdc00..=0xdfff).contains(&c) {
                    at = at.saturating_sub(1);
                    (Class::None, 2.)
                } else {
                    (
                        classifier.get(c),
                        if c < 32 { 1. } else { o.char_width(c, col) },
                    )
                };
                if col <= ceiling {
                    if forced.offset == 0 {
                        forced = Break { offset: pos, col };
                    }
                    if col <= ceiling - room {
                        break;
                    }
                    if can_break(prev, current, class, o.keep_all) {
                        good = Break { offset: pos, col };
                        break;
                    }
                }
                col -= w;
                current = c;
                class = prev;
            }
            if good.offset != 0 {
                let available = room - (forced.col - good.col);
                if available <= o.tab_size as f64 {
                    let c = text.get(forced.offset).copied();
                    let w = match c {
                        None => 1.,
                        Some(0xd800..=0xdbff) => 2.,
                        Some(c) => o.char_width(c, forced.col),
                    };
                    if available < w {
                        good.offset = 0;
                    }
                }
            }
            if tab {
                i -= 1;
                continue;
            }
        }
        if good.offset == 0 {
            good = forced
        }
        if good.offset <= last.offset {
            let c = text[last.offset];
            let (n, w) = if (0xd800..=0xdbff).contains(&c) {
                (2, 2.)
            } else {
                (1, o.char_width(c, last.col))
            };
            good = Break {
                offset: last.offset + n,
                col: last.col + w,
            };
        }
        last = good;
        breaks.push(last.offset);
        columns.push(last.col);
        ceiling = last.col + room;
        while i < 0
            || (i < previous.columns.len() as isize && previous.columns[i as usize] < last.col)
        {
            i += 1;
        }
        i = nearest(previous, i, ceiling);
    }
    (!breaks.is_empty()).then_some(LineProjection {
        breaks,
        columns,
        indent,
        injections: vec![],
        chunks: Default::default(),
    })
}
