// Copyright (c) Microsoft Corporation. MIT license.
// caretOperations.ts, moveCaretCommand.ts, transpose.ts and CommandExecutor._getLoserCursorMap.
use super::*;
use crate::editor::navigation::adjacent_grapheme;

fn move_selection(b: &PieceTree, c: Cursor, left: bool) -> Transaction {
    let mut tx = Transaction::default();
    let r = c.range();
    let start = b.position_at(r.start);
    let end = b.position_at(r.end);
    if r.is_empty()
        || start.line != end.line
        || (left && start.column == 1)
        || (!left && r.end == b.line_end(end.line))
    {
        return tx;
    }
    let (mut neighbor, dest, delta) = if left {
        (r.start - 1..r.start, r.end, -1)
    } else {
        (r.end..r.end + 1, r.start, 1)
    };
    // ITextModel.validateRange expands an edge inside a surrogate pair.
    let split_pair = |i: usize| {
        i > 0
            && b.unit(i - 1)
                .is_some_and(|u| (0xd800..=0xdbff).contains(&u))
            && b.unit(i).is_some_and(|u| (0xdc00..=0xdfff).contains(&u))
    };
    if split_pair(neighbor.start) {
        neighbor.start -= 1;
    }
    if split_pair(neighbor.end) {
        neighbor.end += 1;
    }
    let value = b.slice(neighbor.clone());
    tx.edits.push(Edit {
        range: neighbor,
        text: vec![],
    });
    tx.edits.push(Edit {
        range: dest..dest,
        text: value,
    });
    tx.targets.push(Target::Position(Selection {
        anchor: start.delta(0, delta),
        active: end.delta(0, delta),
    }));
    tx
}
fn transpose(b: &PieceTree, c: Cursor) -> Option<Transaction> {
    if !c.range().is_empty() {
        return None;
    }
    let pos = b.position_at(c.active);
    let last = b.line_end(pos.line);
    if pos.line == 1 && (pos.column == 1 || (pos.column == 2 && c.active == last)) {
        return None;
    }
    let end = if c.active == last {
        last
    } else {
        adjacent_grapheme(b, c.active, true)
    };
    let middle = adjacent_grapheme(b, end, false);
    let start = adjacent_grapheme(b, middle, false);
    let mut value = b.slice(middle..end);
    value.extend(b.slice(start..middle));
    let length = value.len();
    Some(Transaction {
        edits: vec![Edit {
            range: start..end,
            text: value,
        }],
        targets: vec![Target::Inserted(start, length, length)],
    })
}

pub(super) fn execute(m: &mut TextModel, action: LineAction) -> Result<(), String> {
    let commands: Vec<_> = m
        .cursors
        .iter()
        .filter_map(|&c| match action {
            LineAction::TransposeLetters => transpose(&m.buffer, c),
            _ => Some(move_selection(
                &m.buffer,
                c,
                action == LineAction::MoveSelectedLeft,
            )),
        })
        .collect();
    apply_commands(m, commands)
}
