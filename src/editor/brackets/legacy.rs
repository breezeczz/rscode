// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// Large-document branch of bracketPairsImpl.ts for the built-in bracket configurations.
use super::{apply_action, resolve, Action, Lookup};
use crate::editor::{model::TextModel, piece_tree::PieceTree};
use std::time::Instant;
pub const MAX_AST_LENGTH: usize = 50_000 * 100;
fn kind(u: u16) -> i8 {
    match u {
        40 => 1,
        41 => -1,
        91 => 2,
        93 => -2,
        123 => 3,
        125 => -3,
        _ => 0,
    }
}
pub struct Scanner<'a, F> {
    buffer: &'a PieceTree,
    allowed: F,
    deadline: Option<Instant>,
    active: Option<&'a std::sync::atomic::AtomicBool>,
    block: Vec<u16>,
    origin: usize,
}
impl<'a, F: FnMut(usize, u16) -> bool> Scanner<'a, F> {
    pub fn new(buffer: &'a PieceTree, allowed: F, deadline: Option<Instant>) -> Self {
        Self {
            buffer,
            allowed,
            deadline,
            active: None,
            block: vec![],
            origin: 0,
        }
    }
    pub fn while_active(mut self, active: &'a std::sync::atomic::AtomicBool) -> Self {
        self.active = Some(active);
        self
    }
    fn scan(
        &mut self,
        mut p: usize,
        forward: bool,
        mut accept: impl FnMut(i8) -> bool,
    ) -> Option<(usize, i8)> {
        const BLOCK: usize = 8192;
        p = p.min(self.buffer.len());
        loop {
            if self.deadline.is_some_and(|end| Instant::now() >= end) {
                return None;
            }
            if self
                .active
                .is_some_and(|flag| !flag.load(std::sync::atomic::Ordering::Acquire))
            {
                return None;
            }
            let at = if forward {
                if p >= self.buffer.len() {
                    return None;
                }
                p
            } else {
                p.checked_sub(1)?
            };
            let origin = at / BLOCK * BLOCK;
            if origin != self.origin || self.block.is_empty() {
                self.origin = origin;
                self.block = self
                    .buffer
                    .slice(origin..(origin + BLOCK).min(self.buffer.len()));
            }
            let lo = if forward { at - origin } else { 0 };
            let hi = if forward {
                self.block.len()
            } else {
                at - origin + 1
            };
            for step in 0..hi - lo {
                let i = if forward { lo + step } else { hi - 1 - step };
                let unit = self.block[i];
                let kind = kind(unit);
                if kind != 0 && (self.allowed)(origin + i, unit) && accept(kind) {
                    return Some((origin + i, kind));
                }
            }
            p = if forward { origin + hi } else { origin };
        }
    }
    fn counterpart(&mut self, at: usize, k: i8) -> Option<[usize; 2]> {
        let forward = k > 0;
        let mut count = 1;
        let (other, _) = self.scan(at + usize::from(forward), forward, |n| {
            if k == n {
                count += 1
            } else if k == -n {
                count -= 1
            }
            count == 0
        })?;
        Some([at, other])
    }
    pub fn matching_open(&mut self, p: usize, opening: u16) -> Option<usize> {
        self.counterpart(p, -kind(opening)).map(|r| r[1])
    }
    pub fn previous(&mut self, p: usize) -> Option<usize> {
        self.scan(p, false, |_| true).map(|v| v.0)
    }
}
impl<F: FnMut(usize, u16) -> bool> Lookup for Scanner<'_, F> {
    fn matched_at(&mut self, p: usize) -> Option<[usize; 2]> {
        for at in [Some(p), p.checked_sub(1)].into_iter().flatten() {
            let Some(u) = self.buffer.unit(at) else {
                continue;
            };
            let k = kind(u);
            if k != 0 && (self.allowed)(at, u) {
                if let Some(pair) = self.counterpart(at, k) {
                    return Some(pair);
                }
            }
        }
        None
    }
    fn enclosing_at(&mut self, p: usize) -> Option<[usize; 2]> {
        let mut counts = [0i64; 4];
        let (at, k) = self.scan(p, true, |k| {
            let count = &mut counts[usize::from(k.unsigned_abs())];
            *count += i64::from(k.signum());
            *count == -1
        })?;
        self.counterpart(at, k)
    }
    fn previous_at(&mut self, p: usize) -> Option<usize> {
        self.previous(p)
    }
    fn next_at(&mut self, p: usize) -> Option<usize> {
        self.scan(p, true, |_| true).map(|v| v.0)
    }
}
pub fn run(
    model: &mut TextModel,
    action: Action,
    mut allowed: impl FnMut(&TextModel, usize, u16) -> bool,
) -> Result<super::EditEvents, String> {
    apply_action(model, action, |m, p| {
        resolve(
            &mut Scanner::new(&m.buffer, |at, u| allowed(m, at, u), None),
            action,
            p,
        )
    })
}
