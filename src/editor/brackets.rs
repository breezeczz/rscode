// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// bracketPairsTree/parser.ts, bracketPairsImpl.ts and bracketMatching.ts.
// The built-in Rust, JSON and plaintext configurations use single UTF-16-unit brackets.
use super::{
    commands::multicursor::normalize,
    model::{Cursor, Edit, TextModel},
};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Jump,
    Select(bool),
    Remove,
}
pub const ACTIONS: &[(Action, &str, &str)] = &[
    (Action::Jump, "Go to Bracket", "editor.action.jumpToBracket"),
    (
        Action::Select(true),
        "Select to Bracket",
        "editor.action.selectToBracket",
    ),
    (
        Action::Remove,
        "Remove Brackets",
        "editor.action.removeBrackets",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub open: usize,
    pub close: usize,
}
impl Pair {
    pub fn ranges(self) -> [Range<usize>; 2] {
        [self.open..self.open + 1, self.close..self.close + 1]
    }
    fn on_close(self, at: usize) -> bool {
        (self.close..=self.close + 1).contains(&at)
    }
}
struct Node {
    open: usize,
    close: Option<usize>,
    parent: Option<usize>,
    kind: u16,
}
#[derive(Default)]
pub struct BracketPairs {
    nodes: Vec<Node>,
    // Bracket leaves in document order. Globally unexpected closing brackets are skipped by next/prev.
    leaves: Vec<(usize, usize)>,
    stack: Vec<usize>,
    unmatched: Vec<(usize, u16)>,
}
impl BracketPairs {
    // Reopen the ancestor chain at the first retokenized line. Discard all pairs originating in the suffix.
    pub fn rewind(&mut self, from: usize) {
        self.unmatched
            .truncate(self.unmatched.partition_point(|&(at, _)| at < from));
        self.leaves
            .truncate(self.leaves.partition_point(|&(offset, _)| offset < from));
        self.nodes
            .truncate(self.nodes.partition_point(|n| n.open < from));
        self.stack.clear();
        let mut parent = self.leaves.last().and_then(|&(at, id)| {
            let node = &self.nodes[id];
            if node.open == at {
                Some(id)
            } else {
                node.parent
            }
        });
        while let Some(id) = parent {
            self.nodes[id].close = None;
            self.stack.push(id);
            parent = self.nodes[id].parent;
        }
        self.stack.reverse();
    }
    pub fn token(&mut self, offset: usize, unit: u16) {
        match unit {
            40 | 91 | 123 => {
                // parseChild is called at levels 1,3,... and treats openings past level 300 as text.
                if self.stack.len() >= 150 {
                    return;
                }
                let id = self.nodes.len();
                self.nodes.push(Node {
                    open: offset,
                    close: None,
                    parent: self.stack.last().copied(),
                    kind: unit,
                });
                self.leaves.push((offset, id));
                self.stack.push(id);
            }
            41 | 93 | 125 => {
                let opening = match unit {
                    41 => 40,
                    93 => 91,
                    _ => 123,
                };
                if let Some(i) = self
                    .stack
                    .iter()
                    .rposition(|&id| self.nodes[id].kind == opening)
                {
                    let id = self.stack[i];
                    self.nodes[id].close = Some(offset);
                    self.leaves.push((offset, id));
                    // A closer for an ancestor leaves every intervening pair incomplete.
                    self.stack.truncate(i);
                } else {
                    self.unmatched.push((offset, opening));
                }
            }
            _ => {}
        }
    }
    pub fn unmatched_after(&self, at: usize, opening: u16) -> bool {
        let first = self.unmatched.partition_point(|&(p, _)| p < at);
        self.unmatched[first..]
            .iter()
            .any(|&(_, kind)| kind == opening)
    }
    fn pair(&self, id: usize) -> Option<Pair> {
        let n = &self.nodes[id];
        Some(Pair {
            open: n.open,
            close: n.close?,
        })
    }
    pub fn matched(&self, p: usize) -> Option<Pair> {
        let end = self.leaves.partition_point(|&(at, _)| at <= p);
        self.leaves[..end]
            .iter()
            .rev()
            .take_while(|&&(at, _)| p - at <= 1)
            .filter_map(|&(_, id)| self.pair(id))
            .max_by_key(|pair| {
                if (pair.open..=pair.open + 1).contains(&p) {
                    pair.open
                } else {
                    pair.close
                }
            })
    }
    /// Innermost bracket of the requested kind at the query point, including unclosed pairs.
    pub fn matching_open(&self, p: usize, kind: u16) -> Option<usize> {
        let end = self.leaves.partition_point(|&(at, _)| at <= p);
        let mut node = self.leaves[..end].last().map(|&(_, id)| id);
        while let Some(id) = node {
            let n = &self.nodes[id];
            if n.kind == kind && n.close.is_none_or(|at| p <= at + 1) {
                return Some(n.open);
            }
            node = n.parent;
        }
        None
    }
    pub fn enclosing(&self, p: usize) -> Option<Pair> {
        let end = self.leaves.partition_point(|&(at, _)| at <= p);
        let mut node = self.leaves[..end].last().map(|&(_, id)| id);
        while let Some(id) = node {
            if let Some(pair) = self.pair(id) {
                if pair.open < p && p <= pair.close {
                    return Some(pair);
                }
            }
            node = self.nodes[id].parent;
        }
        None
    }
    pub fn next(&self, p: usize) -> Option<usize> {
        self.leaves
            .get(self.leaves.partition_point(|&(at, _)| at < p))
            .map(|v| v.0)
    }
    pub fn previous(&self, p: usize) -> Option<usize> {
        self.leaves[..self.leaves.partition_point(|&(at, _)| at < p)]
            .last()
            .map(|v| v.0)
    }
}
pub mod highlights;
pub mod legacy;
// matchBracket and findEnclosingBrackets return ordered ranges. The large-model
// implementation returns the encountered token first, including closing tokens.
pub trait Lookup {
    fn matched_at(&mut self, p: usize) -> Option<[usize; 2]>;
    fn enclosing_at(&mut self, p: usize) -> Option<[usize; 2]>;
    fn next_at(&mut self, p: usize) -> Option<usize>;
    fn previous_at(&mut self, p: usize) -> Option<usize>;
}
impl Lookup for &BracketPairs {
    fn matched_at(&mut self, p: usize) -> Option<[usize; 2]> {
        self.matched(p).map(|v| [v.open, v.close])
    }
    fn enclosing_at(&mut self, p: usize) -> Option<[usize; 2]> {
        self.enclosing(p).map(|v| [v.open, v.close])
    }
    fn next_at(&mut self, p: usize) -> Option<usize> {
        self.next(p)
    }
    fn previous_at(&mut self, p: usize) -> Option<usize> {
        self.previous(p)
    }
}

enum Target {
    Selection(Cursor),
    Delete(Pair),
}
fn resolve(q: &mut impl Lookup, action: Action, p: usize) -> Option<Target> {
    let matched = q.matched_at(p);
    match action {
        Action::Jump => {
            let at = if let Some([first, second]) = matched {
                if (second..=second + 1).contains(&p) {
                    first
                } else {
                    second
                }
            } else {
                q.enclosing_at(p)
                    .map(|v| v[1])
                    .or_else(|| q.next_at(p))
                    .unwrap_or(p)
            };
            Some(Target::Selection(Cursor::at(at)))
        }
        Action::Select(include) => {
            let [a, b] = matched
                .or_else(|| q.enclosing_at(p))
                .or_else(|| q.next_at(p).and_then(|at| q.matched_at(at)))?;
            let pair = Pair {
                open: a.min(b),
                close: a.max(b),
            };
            let (a, b) = if include {
                (pair.open, pair.close + 1)
            } else {
                (pair.open + 1, pair.close)
            };
            let (anchor, active) = if pair.on_close(p) { (b, a) } else { (a, b) };
            Some(Target::Selection(Cursor { anchor, active }))
        }
        Action::Remove => {
            let [a, b] = matched.or_else(|| q.enclosing_at(p))?;
            Some(Target::Delete(Pair {
                open: a.min(b),
                close: a.max(b),
            }))
        }
    }
}
pub type EditEvents = Vec<std::sync::Arc<super::model::ContentChanged>>;
fn apply_action(
    model: &mut TextModel,
    action: Action,
    mut target: impl FnMut(&TextModel, usize) -> Option<Target>,
) -> Result<EditEvents, String> {
    let mut events = EditEvents::new();
    let positions: Vec<_> = model
        .cursors
        .iter()
        .map(|c| {
            model.buffer.position_at(if action == Action::Remove {
                c.active
            } else {
                c.range().start
            })
        })
        .collect();
    let mut selections = Vec::new();
    for pos in positions {
        match target(model, model.buffer.offset_at(pos)) {
            Some(Target::Selection(c)) => selections.push(c),
            Some(Target::Delete(pair)) => {
                remove_pair(model, pair)?;
                events.push(model.last_event.as_ref().unwrap().clone());
            }
            None => {}
        }
    }
    if !selections.is_empty() {
        model.cursors = normalize(selections);
        model.stop_group();
    }
    Ok(events)
}

#[derive(Default)]
pub struct Controller {
    index: BracketPairs,
    key: Option<(u64, u64, String)>,
}
impl Controller {
    pub fn update(
        &mut self,
        model: &TextModel,
        lang: &str,
        mut scan: impl FnMut(&TextModel, usize, &mut BracketPairs),
    ) -> &BracketPairs {
        let old = self
            .key
            .as_ref()
            .filter(|(id, _, ext)| *id == model.identity && ext == lang);
        if old.is_some_and(|(_, v, _)| *v == model.version) {
            return &self.index;
        }
        let first_line = old
            .filter(|(_, v, _)| *v + 1 == model.version)
            .and(model.last_event.as_ref())
            .and_then(|ev| ev.changes.iter().map(|c| c.range.start.line).min())
            .unwrap_or(1);
        self.index.rewind(model.buffer.line_start(first_line));
        scan(model, first_line, &mut self.index);
        self.key = Some((model.identity, model.version, lang.into()));
        &self.index
    }
    pub fn run(
        &mut self,
        model: &mut TextModel,
        lang: &str,
        action: Action,
        mut scan: impl FnMut(&TextModel, usize, &mut BracketPairs),
    ) -> Result<EditEvents, String> {
        apply_action(model, action, |m, p| {
            resolve(&mut self.update(m, lang, &mut scan), action, p)
        })
    }
}

fn remove_pair(model: &mut TextModel, pair: Pair) -> Result<(), String> {
    let cuts = pair.ranges();
    let map = |p: usize| p - usize::from(p > pair.open) - usize::from(p > pair.close);
    let cursors = model
        .cursors
        .iter()
        .map(|c| Cursor {
            anchor: map(c.anchor),
            active: map(c.active),
        })
        .collect();
    model.stop_group();
    model.apply(
        cuts.into_iter()
            .map(|range| Edit {
                range,
                text: vec![],
            })
            .collect(),
        false,
    )?;
    model.cursors = normalize(cursors);
    model.record_final_selection();
    model.stop_group();
    Ok(())
}
