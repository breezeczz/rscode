// Copyright (c) Microsoft Corporation. MIT license.
// languageConfiguration.ts, characterPair.ts and cursorTypeEditOperations.ts.
use super::{apply_commands, apply_grouped_commands, Target, Transaction};
use crate::editor::{
    core::Range as ModelRange,
    decoration_store::{DecorationId, Delta, Options},
    decorations::Stickiness,
    model::{Cursor, TextModel},
    piece_tree::PieceTree,
};
mod composition;
pub use composition::Composition;
use regress::Regex;
use serde_json::Value;
use std::{
    ops::Range,
    sync::{Arc, LazyLock},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditStrategy {
    Never,
    #[default]
    Auto,
    Always,
}
impl EditStrategy {
    pub fn read(v: &Value) -> Self {
        match v.as_str() {
            Some("never") => Self::Never,
            Some("always") => Self::Always,
            _ => Self::Auto,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Strategy {
    Never,
    #[default]
    Language,
    Whitespace,
    Always,
}
impl Strategy {
    pub fn read(v: &Value) -> Self {
        match v.as_str() {
            Some("never") => Self::Never,
            Some("always") => Self::Always,
            Some("beforeWhitespace") => Self::Whitespace,
            _ => Self::Language,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Surround {
    Never,
    #[default]
    Language,
    Quotes,
    Brackets,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub brackets: Strategy,
    pub quotes: Strategy,
    pub comments: Strategy,
    pub overtype: EditStrategy,
    pub delete: EditStrategy,
    pub surround: Surround,
}
pub fn is_quote(c: u32) -> bool {
    matches!(c, 34 | 39 | 96)
}
pub struct Pair {
    pub open: Vec<u16>,
    pub close: Vec<u16>,
    excluded: u8,
    before: Option<Regex>,
}
impl Pair {
    fn parse(v: &Value) -> Option<Self> {
        let open = v.get("open").or_else(|| v.get(0))?.as_str()?;
        let close = v.get("close").or_else(|| v.get(1))?.as_str()?;
        if open.is_empty() {
            return None;
        }
        let before = v
            .get("beforeText")
            .and_then(|re| {
                re.as_str()
                    .or_else(|| re["source"].as_str())
                    .or_else(|| re["pattern"].as_str())
            })
            .and_then(|s| Regex::new(s).ok());
        let excluded = v["notIn"]
            .as_array()
            .into_iter()
            .flatten()
            .fold(0, |mask, kind| {
                mask | match kind.as_str() {
                    Some("comment") => 2,
                    Some("string") => 4,
                    Some("regex") => 8,
                    _ => 0,
                }
            });
        Some(Self {
            open: open.encode_utf16().collect(),
            close: close.encode_utf16().collect(),
            excluded,
            before,
        })
    }
}
pub struct Language {
    pub pairs: Vec<Pair>,
    pub surrounding: Vec<Pair>,
    before: Option<Vec<u16>>,
    comment: Option<String>,
}
impl Language {
    pub fn native(lang: &str) -> &'static Self {
        static CACHE: LazyLock<Vec<std::sync::OnceLock<Language>>> = LazyLock::new(|| {
            (0..crate::languages::all().len())
                .map(|_| std::sync::OnceLock::new())
                .collect()
        });
        let info = crate::languages::by_id(lang).unwrap_or_else(crate::languages::plaintext);
        CACHE[info.index].get_or_init(|| Language::new(&info.config))
    }
    pub fn accepts(&self, ch: u16) -> bool {
        self.pairs
            .iter()
            .any(|p| p.open.last() == Some(&ch) || p.close.as_slice() == [ch])
            || self.surrounding.iter().any(|p| p.open.as_slice() == [ch])
    }
    pub fn new(v: &Value) -> Self {
        let read = |v: Option<&Value>| {
            v.and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Pair::parse)
                .collect()
        };
        let pairs = v.get("autoClosingPairs").or_else(|| v.get("brackets"));
        Self {
            pairs: read(pairs),
            surrounding: read(v.get("surroundingPairs").or(pairs)),
            before: v["autoCloseBefore"]
                .as_str()
                .map(|s| s.encode_utf16().collect()),
            comment: v["comments"]["blockComment"]
                .get(0)
                .and_then(Value::as_str)
                .map(str::to_owned),
        }
    }
}

#[derive(Clone, Default)]
pub struct Closed {
    actions: Vec<Vec<(DecorationId, DecorationId)>>,
}
impl Closed {
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }
    pub fn ranges(&self, m: &TextModel) -> Vec<Range<usize>> {
        self.actions
            .iter()
            .flatten()
            .filter_map(|(id, _)| m.decorations.get(*id).map(|d| d.range))
            .collect()
    }
    pub fn clear(&mut self, m: &mut TextModel) {
        let ids: Vec<_> = self
            .actions
            .drain(..)
            .flatten()
            .flat_map(|(a, b)| [a, b])
            .collect();
        if !ids.is_empty() {
            m.decorations.delta(&m.buffer, 0, &ids, &[], false);
        }
    }
    pub fn validate(&mut self, m: &mut TextModel, cursors: &[Cursor]) {
        if self.actions.is_empty() {
            return;
        }
        let mut sels: Vec<_> = cursors.iter().copied().map(Cursor::range).collect();
        sels.sort_by_key(|r| (r.start, r.end));
        self.actions.retain(|action| {
            let mut ranges: Vec<_> = action
                .iter()
                .filter_map(|(_, id)| m.decorations.get(*id).map(|d| d.range))
                .collect();
            ranges.sort_by_key(|r| (r.start, r.end));
            let valid = sels.len() <= ranges.len()
                && ranges.iter().all(|r| {
                    m.buffer.position_at(r.start).line == m.buffer.position_at(r.end).line
                })
                && sels
                    .iter()
                    .zip(ranges)
                    .all(|(s, r)| r.start < s.start && s.end < r.end);
            if !valid {
                let ids: Vec<_> = action.iter().flat_map(|&(a, b)| [a, b]).collect();
                m.decorations.delta(&m.buffer, 0, &ids, &[], false);
            }
            valid
        });
    }
    pub fn decorations(&self, m: &TextModel) -> Vec<Vec<[usize; 4]>> {
        self.actions
            .iter()
            .map(|action| {
                action
                    .iter()
                    .filter_map(|(a, b)| {
                        let close = m.decorations.get(*a)?.range;
                        let enclosing = m.decorations.get(*b)?.range;
                        Some([close.start, close.end, enclosing.start, enclosing.end])
                    })
                    .collect()
            })
            .collect()
    }
    fn add(&mut self, m: &mut TextModel, owner: u64, open: usize, close: usize) {
        let ranges = m
            .cursors
            .iter()
            .map(|c| {
                [
                    c.active,
                    c.active + close,
                    c.active - open,
                    c.active + close,
                ]
            })
            .collect::<Vec<_>>();
        self.register(m, owner, &ranges);
    }
    pub fn register(&mut self, m: &mut TextModel, owner: u64, ranges: &[[usize; 4]]) {
        static CHARACTER: LazyLock<Arc<Options>> = LazyLock::new(|| {
            Arc::new(Options::new(
                serde_json::json!({"description":"auto-closed-character","inlineClassName":"auto-closed-character","stickiness":1}),
            ))
        });
        static ENCLOSING: LazyLock<Arc<Options>> = LazyLock::new(|| {
            Arc::new(Options::new(
                serde_json::json!({"description":"auto-closed-enclosing","stickiness":1}),
            ))
        });
        let delta = |start, end, opts: &Arc<Options>| Delta {
            range: ModelRange::new(m.buffer.position_at(start), m.buffer.position_at(end)),
            options: opts.clone(),
        };
        let marks: Vec<_> = ranges
            .iter()
            .flat_map(|&[a, z, start, end]| {
                [delta(a, z, &CHARACTER), delta(start, end, &ENCLOSING)]
            })
            .collect();
        let ids = m.decorations.delta(&m.buffer, owner, &[], &marks, false);
        self.actions
            .push(ids.chunks_exact(2).map(|p| (p[0], p[1])).collect());
    }
}
pub trait Syntax {
    fn cheap(&self, m: &TextModel, line: usize) -> bool;
    /// StandardTokenType before the caret, or the type of the hypothetical inserted character.
    fn token(&mut self, m: &TextModel, at: usize, neutral: Option<u16>) -> u8;
    fn unmatched(&mut self, m: &TextModel, at: usize, open: &[u16]) -> bool;
}
fn starts(b: &PieceTree, at: usize, pattern: &[u16]) -> bool {
    pattern
        .iter()
        .enumerate()
        .all(|(i, &u)| b.unit(at + i) == Some(u))
}
impl Language {
    fn closing(
        &self,
        m: &TextModel,
        ch: u16,
        o: &Settings,
        separators: &str,
        syntax: &mut impl Syntax,
        already: bool,
    ) -> Option<(bool, Vec<u16>)> {
        if m.cursors.iter().any(|c| !c.range().is_empty()) {
            return None;
        }
        let b = &m.buffer;
        let mut best = None;
        for p in &self.pairs {
            if p.open.last() != Some(&ch)
                || best.is_some_and(|q: &Pair| q.open.len() >= p.open.len())
            {
                continue;
            }
            if m.cursors.iter().all(|c| {
                let n = b.position_at(c.active).line;
                let start = b.line_start(n);
                let count = p.open.len() - 1;
                let at = c.active.saturating_sub(usize::from(already));
                at >= start + count
                    && starts(b, at - count, &p.open[..count])
                    && p.before.as_ref().is_none_or(|rx| {
                        let mut prefix = b.slice(start..at);
                        prefix.push(ch);
                        rx.find(&String::from_utf16_lossy(&prefix)).is_some()
                    })
            }) {
                best = Some(p);
            }
        }
        let pair = best?;
        let quote = is_quote(u32::from(ch));
        let comment = !quote
            && self
                .comment
                .as_ref()
                .is_some_and(|s| String::from_utf16_lossy(&pair.open).contains(s));
        let mode = if quote {
            o.quotes
        } else if comment {
            o.comments
        } else {
            o.brackets
        };
        if mode == Strategy::Never {
            return None;
        }
        let contained = self
            .pairs
            .iter()
            .filter(|p| {
                p.open != pair.open
                    && pair.open.windows(p.open.len()).any(|s| s == p.open)
                    && pair.close.ends_with(&p.close)
            })
            .max_by_key(|p| p.open.len())
            .map_or(&[][..], |p| p.close.as_slice());
        let mut all_contained = true;
        for c in &m.cursors {
            let at = c.active;
            let n = b.position_at(at).line;
            let before = at.saturating_sub(usize::from(already));
            all_contained &= starts(b, at, contained);
            if at < b.line_end(n) {
                let next = b.unit(at)?;
                let before_closing = !self.pairs.iter().any(|p| starts(b, at, &p.open))
                    && self
                        .pairs
                        .iter()
                        .any(|p| !p.close.is_empty() && starts(b, at, &p.close));
                let allowed = match mode {
                    Strategy::Always => true,
                    Strategy::Whitespace => matches!(next, 9 | 10 | 32),
                    _ => self.before.as_ref().map_or_else(
                        || {
                            let set = if quote {
                                ";:.,=}])> \n\t"
                            } else {
                                "'\"`;:.,=}])> \n\t"
                            };
                            set.encode_utf16().any(|u| u == next)
                        },
                        |set| set.contains(&next),
                    ),
                };
                if !before_closing && !allowed {
                    return None;
                }
            }
            if !already
                && !quote
                && !comment
                && mode != Strategy::Always
                && syntax.unmatched(m, at, &pair.open)
            {
                return None;
            }
            if pair.open.len() == 1
                && matches!(ch, 34 | 39)
                && mode != Strategy::Always
                && before > b.line_start(n)
            {
                let before = b.unit(before - 1)?;
                if !matches!(before, 9 | 32) && !separators.encode_utf16().any(|u| u == before) {
                    return None;
                }
            }
            if !syntax.cheap(m, n) {
                return None;
            }
            if pair.excluded != 0 {
                if pair.excluded & (1 << syntax.token(m, before, None)) != 0 {
                    return None;
                }
                let neutral = (b'0'..=b'9')
                    .chain(b'a'..=b'z')
                    .chain(b'A'..=b'Z')
                    .map(u16::from)
                    .find(|u| !pair.open.contains(u) && !pair.close.contains(u));
                if let Some(u) = neutral {
                    if pair.excluded & (1 << syntax.token(m, before, Some(u))) != 0 {
                        return None;
                    }
                }
            }
        }
        let remove = if all_contained { contained.len() } else { 0 };
        Some((
            pair.open.len() > 1,
            pair.close[..pair.close.len() - remove].to_vec(),
        ))
    }
    fn surround(&self, m: &TextModel, ch: u16, mode: Surround) -> Option<&Pair> {
        let quoted = is_quote(u32::from(ch));
        if mode == Surround::Never
            || mode == Surround::Quotes && !quoted
            || mode == Surround::Brackets && quoted
        {
            return None;
        }
        let pair = self
            .surrounding
            .iter()
            .find(|p| p.open.as_slice() == [ch])?;
        m.cursors
            .iter()
            .all(|c| {
                let r = c.range();
                if r.is_empty()
                    || quoted
                        && r.len() == 1
                        && m.buffer
                            .unit(r.start)
                            .is_some_and(|u| is_quote(u32::from(u)))
                {
                    return false;
                }
                (r.start..r.end).step_by(1024).any(|i| {
                    m.buffer
                        .slice(i..(i + 1024).min(r.end))
                        .iter()
                        .any(|u| !matches!(u, 9 | 10 | 13 | 32))
                })
            })
            .then_some(pair)
    }
}
pub struct Input<'a> {
    pub language: &'a Language,
    pub config: &'a Settings,
    pub separators: &'a str,
    pub owner: u64,
}
impl Input<'_> {
    fn overtype(&self, m: &TextModel, tracked: &[Range<usize>], ch: u16) -> bool {
        self.config.overtype != EditStrategy::Never
            && self
                .language
                .pairs
                .iter()
                .any(|p| p.open.len() == 1 && p.close.as_slice() == [ch])
            && m.cursors.iter().all(|c| {
                c.range().is_empty()
                    && m.buffer.unit(c.active) == Some(ch)
                    && !(is_quote(u32::from(ch))
                        && m.buffer.position_at(c.active).column > 2
                        && m.buffer.unit(c.active - 1) == Some(92))
                    && (self.config.overtype == EditStrategy::Always
                        || tracked.iter().any(|r| r.start == c.active))
            })
    }
    fn complete_pair(
        &self,
        m: &mut TextModel,
        closed: &mut Closed,
        typed: &str,
        close: &[u16],
        already: bool,
    ) -> Result<(), String> {
        let text = if already {
            String::from_utf16_lossy(close)
        } else {
            typed.to_owned() + &String::from_utf16_lossy(close)
        };
        let offset = usize::from(!already);
        let commands = m
            .cursors
            .iter()
            .map(|c| {
                let mut t = Transaction::default();
                t.edit(&m.buffer, c.range(), &text);
                t.targets.push(Target::Inserted(c.active, offset, offset));
                t
            })
            .collect();
        apply_commands(m, commands)?;
        m.continue_typing_other();
        closed.add(m, self.owner, 1, close.len());
        Ok(())
    }
    pub fn type_char(
        &self,
        m: &mut TextModel,
        closed: &mut Closed,
        ch: u16,
        syntax: &mut impl Syntax,
        composing: bool,
    ) -> Result<Option<Vec<Arc<crate::editor::model::ContentChanged>>>, String> {
        let rules = self.language;
        let config = self.config;
        if !rules.accepts(ch) {
            return Ok(None);
        }
        let cursors = m.cursors.clone();
        closed.validate(m, &cursors);
        let tracked = closed.ranges(m);
        let buffer = &m.buffer;
        let typed = String::from_utf16_lossy(&[ch]);
        if self.overtype(m, &tracked, ch) {
            let commands = cursors
                .iter()
                .map(|c| {
                    let mut t = Transaction::default();
                    t.edit(buffer, c.active..c.active + 1, &typed);
                    t.targets.push(Target::Inserted(c.active, 1, 1));
                    t
                })
                .collect();
            m.prepare_typing(&typed, true);
            apply_grouped_commands(m, commands, true)?;
            return Ok(Some(vec![]));
        }
        if composing {
            return Ok(None);
        }
        if let Some((multiple, close)) =
            rules.closing(m, ch, config, self.separators, syntax, false)
        {
            let mut events = Vec::new();
            if multiple {
                m.stop_group();
                m.insert(&typed, false)?;
                events.extend(m.last_event.iter().cloned());
            }
            self.complete_pair(m, closed, &typed, &close, multiple)?;
            return Ok(Some(events));
        }
        if let Some(pair) = rules.surround(m, ch, config.surround) {
            let close = String::from_utf16_lossy(&pair.close);
            let commands = cursors
                .iter()
                .map(|c| {
                    let r = c.range();
                    let mut t = Transaction::default();
                    t.edit(buffer, r.start..r.start, &typed);
                    t.edit(buffer, r.end..r.end, &close);
                    t.targets.push(Target::Track(
                        Cursor {
                            anchor: r.start,
                            active: r.end,
                        },
                        Stickiness::Never,
                    ));
                    t
                })
                .collect();
            apply_commands(m, commands)?;
            return Ok(Some(vec![]));
        }
        Ok(None)
    }
}
