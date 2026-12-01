use super::{Boundary, WordAction};
pub const ACTIONS: &[(WordAction, &str, &str)] = &[
    (
        WordAction::Move {
            right: false,
            kind: Boundary::Start,
            select: false,
        },
        "Cursor Word Start Left",
        "cursorWordStartLeft",
    ),
    (
        WordAction::Move {
            right: false,
            kind: Boundary::Start,
            select: true,
        },
        "Cursor Word Start Left Select",
        "cursorWordStartLeftSelect",
    ),
    (
        WordAction::Move {
            right: false,
            kind: Boundary::End,
            select: false,
        },
        "Cursor Word End Left",
        "cursorWordEndLeft",
    ),
    (
        WordAction::Move {
            right: false,
            kind: Boundary::End,
            select: true,
        },
        "Cursor Word End Left Select",
        "cursorWordEndLeftSelect",
    ),
    (
        WordAction::Move {
            right: false,
            kind: Boundary::Fast,
            select: false,
        },
        "Cursor Word Left",
        "cursorWordLeft",
    ),
    (
        WordAction::Move {
            right: false,
            kind: Boundary::Fast,
            select: true,
        },
        "Cursor Word Left Select",
        "cursorWordLeftSelect",
    ),
    (
        WordAction::Move {
            right: false,
            kind: Boundary::Accessibility,
            select: false,
        },
        "Cursor Word Accessibility Left",
        "cursorWordAccessibilityLeft",
    ),
    (
        WordAction::Move {
            right: false,
            kind: Boundary::Accessibility,
            select: true,
        },
        "Cursor Word Accessibility Left Select",
        "cursorWordAccessibilityLeftSelect",
    ),
    (
        WordAction::Move {
            right: false,
            kind: Boundary::Part,
            select: false,
        },
        "Cursor Word Part Left",
        "cursorWordPartLeft",
    ),
    (
        WordAction::Move {
            right: false,
            kind: Boundary::Part,
            select: true,
        },
        "Cursor Word Part Left Select",
        "cursorWordPartLeftSelect",
    ),
    (
        WordAction::Move {
            right: false,
            kind: Boundary::Part,
            select: false,
        },
        "Cursor Word Part Start Left",
        "cursorWordPartStartLeft",
    ),
    (
        WordAction::Move {
            right: false,
            kind: Boundary::Part,
            select: true,
        },
        "Cursor Word Part Start Left Select",
        "cursorWordPartStartLeftSelect",
    ),
    (
        WordAction::Delete {
            right: false,
            kind: Boundary::Start,
            whitespace: false,
        },
        "Delete Word Start Left",
        "deleteWordStartLeft",
    ),
    (
        WordAction::Delete {
            right: false,
            kind: Boundary::End,
            whitespace: false,
        },
        "Delete Word End Left",
        "deleteWordEndLeft",
    ),
    (
        WordAction::Delete {
            right: false,
            kind: Boundary::Start,
            whitespace: true,
        },
        "Delete Word Left",
        "deleteWordLeft",
    ),
    (
        WordAction::Delete {
            right: false,
            kind: Boundary::Part,
            whitespace: true,
        },
        "Delete Word Part Left",
        "deleteWordPartLeft",
    ),
    (
        WordAction::Move {
            right: true,
            kind: Boundary::Start,
            select: false,
        },
        "Cursor Word Start Right",
        "cursorWordStartRight",
    ),
    (
        WordAction::Move {
            right: true,
            kind: Boundary::Start,
            select: true,
        },
        "Cursor Word Start Right Select",
        "cursorWordStartRightSelect",
    ),
    (
        WordAction::Move {
            right: true,
            kind: Boundary::End,
            select: false,
        },
        "Cursor Word End Right",
        "cursorWordEndRight",
    ),
    (
        WordAction::Move {
            right: true,
            kind: Boundary::End,
            select: true,
        },
        "Cursor Word End Right Select",
        "cursorWordEndRightSelect",
    ),
    (
        WordAction::Move {
            right: true,
            kind: Boundary::End,
            select: false,
        },
        "Cursor Word Right",
        "cursorWordRight",
    ),
    (
        WordAction::Move {
            right: true,
            kind: Boundary::End,
            select: true,
        },
        "Cursor Word Right Select",
        "cursorWordRightSelect",
    ),
    (
        WordAction::Move {
            right: true,
            kind: Boundary::Accessibility,
            select: false,
        },
        "Cursor Word Accessibility Right",
        "cursorWordAccessibilityRight",
    ),
    (
        WordAction::Move {
            right: true,
            kind: Boundary::Accessibility,
            select: true,
        },
        "Cursor Word Accessibility Right Select",
        "cursorWordAccessibilityRightSelect",
    ),
    (
        WordAction::Move {
            right: true,
            kind: Boundary::Part,
            select: false,
        },
        "Cursor Word Part Right",
        "cursorWordPartRight",
    ),
    (
        WordAction::Move {
            right: true,
            kind: Boundary::Part,
            select: true,
        },
        "Cursor Word Part Right Select",
        "cursorWordPartRightSelect",
    ),
    (
        WordAction::Delete {
            right: true,
            kind: Boundary::Start,
            whitespace: false,
        },
        "Delete Word Start Right",
        "deleteWordStartRight",
    ),
    (
        WordAction::Delete {
            right: true,
            kind: Boundary::End,
            whitespace: false,
        },
        "Delete Word End Right",
        "deleteWordEndRight",
    ),
    (
        WordAction::Delete {
            right: true,
            kind: Boundary::End,
            whitespace: true,
        },
        "Delete Word Right",
        "deleteWordRight",
    ),
    (
        WordAction::Delete {
            right: true,
            kind: Boundary::Part,
            whitespace: true,
        },
        "Delete Word Part Right",
        "deleteWordPartRight",
    ),
    (WordAction::Inside, "Delete Inside Word", "deleteInsideWord"),
];
