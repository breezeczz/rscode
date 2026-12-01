// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// multicursor.ts: MultiCursorSession and MultiCursorSelectionController.
// cursorCollection.ts: touching empty selections merge, touching nonempty selections stay separate.
use super::{Cursor, PieceTree, Position, TextModel};
use crate::editor::{
    search::{Search, SearchOptions},
    view_lines::ViewLines,
};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    AddNext,
    AddPrevious,
    MoveNext,
    MovePrevious,
    SelectHighlights,
    ChangeAll,
    Above,
    Below,
    EndOfSelectedLines,
    ToBottom,
    ToTop,
    FocusNext,
    FocusPrevious,
}
pub const ACTIONS: &[(Action, &str, &str)] = &[
    (
        Action::AddNext,
        "Add Selection To Next Find Match",
        "editor.action.addSelectionToNextFindMatch",
    ),
    (
        Action::AddPrevious,
        "Add Selection To Previous Find Match",
        "editor.action.addSelectionToPreviousFindMatch",
    ),
    (
        Action::MoveNext,
        "Move Last Selection To Next Find Match",
        "editor.action.moveSelectionToNextFindMatch",
    ),
    (
        Action::MovePrevious,
        "Move Last Selection To Previous Find Match",
        "editor.action.moveSelectionToPreviousFindMatch",
    ),
    (
        Action::SelectHighlights,
        "Select All Occurrences of Find Match",
        "editor.action.selectHighlights",
    ),
    (
        Action::ChangeAll,
        "Change All Occurrences",
        "editor.action.changeAll",
    ),
    (
        Action::EndOfSelectedLines,
        "Add Cursors to Line Ends",
        "editor.action.insertCursorAtEndOfEachLineSelected",
    ),
    (
        Action::ToTop,
        "Add Cursors to Top",
        "editor.action.addCursorsToTop",
    ),
    (
        Action::ToBottom,
        "Add Cursors to Bottom",
        "editor.action.addCursorsToBottom",
    ),
    (
        Action::FocusNext,
        "Focus Next Cursor",
        "editor.action.focusNextCursor",
    ),
    (
        Action::FocusPrevious,
        "Focus Previous Cursor",
        "editor.action.focusPreviousCursor",
    ),
    (
        Action::Above,
        "Add Cursor Above",
        "editor.action.insertCursorAbove",
    ),
    (
        Action::Below,
        "Add Cursor Below",
        "editor.action.insertCursorBelow",
    ),
];
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub query: String,
    pub whole: bool,
    #[serde(rename = "matchCase")]
    pub case: bool,
    #[serde(rename = "takesFind")]
    pub uses_find: bool,
    pub disconnected: bool,
    pub current: Option<[usize; 2]>,
}
#[derive(Default, Deserialize)]
pub struct Find {
    pub shown: bool,
    pub query: String,
    #[serde(rename = "matchCase")]
    pub case: bool,
    pub whole: bool,
    pub regex: bool,
    pub scope: Option<Vec<[usize; 2]>>,
}
pub struct Context<'a> {
    pub find: &'a Find,
    pub focused: bool,
    pub mode: &'a str,
    pub logical_line: bool,
    pub rows: &'a ViewLines,
}
fn expanded(b: &PieceTree, c: Cursor) -> Cursor {
    if !c.range().is_empty() {
        return c;
    }
    crate::editor::word_helper::word_at(b, b.position_at(c.active), None).map_or(c, |r| Cursor {
        anchor: r.start,
        active: r.end,
    })
}
fn contents(b: &PieceTree, c: Cursor) -> String {
    String::from_utf16_lossy(&b.slice(c.range()))
}
pub fn normalize(cursors: Vec<Cursor>) -> Vec<Cursor> {
    let last = cursors.len().saturating_sub(1);
    let mut sorted: Vec<_> = cursors
        .into_iter()
        .enumerate()
        .map(|(i, c)| (i, c, i == last))
        .collect();
    sorted.sort_by_key(|(_, c, _)| (c.range().start, c.range().end));
    let mut merged: Vec<(usize, Cursor, bool)> = vec![];
    for (i, c, recent) in sorted {
        if let Some((j, p, was_recent)) = merged.last_mut() {
            let a = p.range();
            let b = c.range();
            if b.start < a.end || b.start == a.end && (a.is_empty() || b.is_empty()) {
                let dir = if recent || (!*was_recent && i < *j) {
                    c.anchor <= c.active
                } else {
                    p.anchor <= p.active
                };
                let (lo, hi) = (a.start.min(b.start), a.end.max(b.end));
                *p = if dir {
                    Cursor {
                        anchor: lo,
                        active: hi,
                    }
                } else {
                    Cursor {
                        anchor: hi,
                        active: lo,
                    }
                };
                *j = (*j).min(i);
                *was_recent |= recent;
                continue;
            }
        }
        merged.push((i, c, recent));
    }
    merged.sort_by_key(|r| r.0);
    merged.into_iter().map(|r| r.1).collect()
}
fn begin(b: &PieceTree, cs: &[Cursor], c: &Context) -> Option<Session> {
    if !c.focused && c.find.shown && !c.find.query.is_empty() {
        return Some(Session {
            query: c.find.query.clone(),
            whole: c.find.whole,
            case: c.find.case,
            uses_find: true,
            disconnected: false,
            current: None,
        });
    }
    let disconnected = cs.len() == 1 && cs[0].range().is_empty();
    let uses_find = disconnected || c.mode == "findOptions";
    let whole = disconnected || uses_find && c.find.whole;
    let case = disconnected
        || if uses_find {
            c.find.case
        } else {
            c.mode == "caseSensitive"
        };
    let sel = expanded(b, cs[0]);
    if sel.range().is_empty() {
        return None;
    }
    Some(Session {
        query: contents(b, sel).replace("\r\n", "\n"),
        whole,
        case,
        uses_find,
        disconnected,
        current: cs[0]
            .range()
            .is_empty()
            .then_some([sel.range().start, sel.range().end]),
    })
}
pub fn run(
    m: &mut TextModel,
    action: Action,
    session: &mut Option<Session>,
    ctx: &Context,
) -> Result<(), String> {
    use Action::*;
    let b = &m.buffer;
    let cs = &m.cursors;
    let primary = cs[0];
    let mut result = vec![];
    match action {
        FocusNext | FocusPrevious => {
            result = cs.to_vec();
            if action == FocusNext {
                result.rotate_left(1)
            } else {
                result.rotate_right(1)
            }
        }
        EndOfSelectedLines => {
            for &c in cs {
                if c.range().is_empty() {
                    continue;
                }
                let a = b.position_at(c.range().start);
                let z = b.position_at(c.range().end);
                for line in a.line..z.line {
                    result.push(Cursor::at(b.line_end(line)));
                }
                if z.column > 1 {
                    result.push(Cursor::at(c.range().end));
                }
            }
        }
        ToBottom | ToTop => {
            let a = b.position_at(primary.range().start);
            let z = b.position_at(primary.range().end);
            let range = if action == ToTop {
                1..=a.line
            } else {
                a.line..=b.line_count()
            };
            for line in range {
                result.push(Cursor {
                    anchor: b.offset_at(Position::new(line, a.column)),
                    active: b.offset_at(Position::new(line, z.column)),
                });
            }
            if action == ToTop {
                result.reverse();
            }
        }
        Above | Below => {
            let delta = if action == Above { -1 } else { 1 };
            let translate = |at| {
                let p = b.position_at(at);
                if ctx.logical_line {
                    let n = p.line.saturating_add_signed(delta).clamp(1, b.line_count());
                    b.offset_at(Position::new(n, p.column))
                } else {
                    let (row, col) = ctx.rows.output(p);
                    let row = row
                        .saturating_add_signed(delta)
                        .clamp(1, ctx.rows.total(b.line_count()));
                    b.offset_at(ctx.rows.input(row, col, b))
                }
            };
            for &c in cs {
                result.push(c);
                result.push(Cursor {
                    anchor: translate(c.anchor),
                    active: translate(c.active),
                });
            }
        }
        _ => {
            if action == AddNext && session.is_none() && cs.len() > 1 {
                let case = if !ctx.focused && ctx.find.shown && !ctx.find.query.is_empty()
                    || ctx.mode == "findOptions"
                {
                    ctx.find.case
                } else {
                    ctx.mode == "caseSensitive"
                };
                let val = |c| {
                    let s = contents(b, c);
                    if case {
                        s
                    } else {
                        s.to_lowercase()
                    }
                };
                let first = val(cs[0]);
                if cs[1..]
                    .iter()
                    .any(|&c| c.range().is_empty() || val(c) != first)
                {
                    m.cursors = normalize(cs.iter().map(|&c| expanded(b, c)).collect());
                    return Ok(());
                }
            }
            let all = matches!(action, SelectHighlights | ChangeAll);
            let find_regex = all
                && (ctx.mode == "findOptions" || !ctx.focused)
                && ctx.find.shown
                && !ctx.find.query.is_empty()
                && ctx.find.regex;
            if session.is_none() && !find_regex {
                *session = begin(b, cs, ctx);
            }
            let (query, case, whole, regex) = if find_regex {
                (ctx.find.query.clone(), ctx.find.case, ctx.find.whole, true)
            } else if let Some(s) = session.as_ref() {
                (s.query.clone(), s.case, s.whole, false)
            } else {
                return Ok(());
            };
            let search = Search::compile(&SearchOptions {
                query,
                case,
                word: whole,
                regex,
                ..Default::default()
            })?;
            let hit = |a, z| Cursor {
                anchor: a,
                active: z,
            };
            if all {
                let scopes = ctx.find.scope.clone().unwrap_or_else(|| vec![[0, b.len()]]);
                for [a, z] in scopes {
                    result.extend(
                        search
                            .find(b, a..z, usize::MAX)
                            .iter()
                            .map(|h| hit(h.range.start, h.range.end)),
                    );
                }
                if let Some(i) = result.iter().position(|c| {
                    c.range().start <= primary.range().end && primary.range().start <= c.range().end
                }) {
                    result.swap(0, i);
                }
            } else {
                let s = session.as_mut().unwrap();
                let next = if let Some([a, z]) = s.current.take() {
                    Some(hit(a, z))
                } else {
                    let matches = search.find(b, 0..b.len(), usize::MAX);
                    let last = cs.last().unwrap().range();
                    let h = if matches!(action, AddPrevious | MovePrevious) {
                        matches
                            .iter()
                            .rev()
                            .find(|h| h.range.end <= last.start)
                            .or(matches.last())
                    } else {
                        matches
                            .iter()
                            .find(|h| h.range.start >= last.end)
                            .or(matches.first())
                    };
                    h.map(|h| hit(h.range.start, h.range.end))
                };
                if let Some(c) = next {
                    result = cs.to_vec();
                    if matches!(action, MoveNext | MovePrevious) {
                        result.pop();
                    }
                    result.push(c);
                }
            }
        }
    }
    if !result.is_empty() {
        m.cursors = normalize(result);
        m.stop_group();
    }
    Ok(())
}
