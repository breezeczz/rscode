// Copyright (c) Microsoft Corporation. MIT license.
// wordHelper.ts getWordAtText: bound the regex input and extend the search to the left in 15-unit steps.
use super::{core::Position, piece_tree::PieceTree};
use regress::Regex;
use std::{
    ops::Range,
    sync::LazyLock,
    time::{Duration, Instant},
};
pub fn word_at(b: &PieceTree, p: Position, definition: Option<&Regex>) -> Option<Range<usize>> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(-?\d*\.\d\w*)|([^`~!@#$%^&*()\-=+\[\]{}\\|;:'",.<>/?\s]+)"#).unwrap()
    });
    let line = b.line_start(p.line);
    let len = b.line_end(p.line) - line;
    let (lo, hi) = if len > 1000 {
        (
            p.column.saturating_sub(500).min(len),
            (p.column + 500).min(len),
        )
    } else {
        (0, len)
    };
    let units = b.slice(line + lo..line + hi);
    let at = p.column.saturating_sub(1 + lo);
    let regex = definition.unwrap_or(&WORD);
    let start = Instant::now();
    let mut last = None;
    let mut from = at;
    let mut stop = None;
    loop {
        from = from.saturating_sub(15);
        let found = regex
            .find_from_utf16(&units, from)
            .take_while(|m| stop.is_none_or(|s| m.start() <= s || m.start() <= at && m.end() >= at))
            .find(|m| m.start() <= at && at <= m.end());
        match found {
            Some(m) => last = Some(line + lo + m.start()..line + lo + m.end()),
            None if last.is_some() => break,
            None => {}
        }
        if from == 0 || start.elapsed() >= Duration::from_millis(150) {
            break;
        }
        stop = Some(from);
    }
    last
}
