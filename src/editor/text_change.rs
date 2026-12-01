// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// src/vs/editor/common/core/textChange.ts: TextChangeCompressor.
use std::collections::VecDeque;
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub before: usize,
    pub after: usize,
    pub removed: Vec<u16>,
    pub inserted: Vec<u16>,
}
impl Change {
    fn delta(&self) -> isize {
        self.inserted.len() as isize - self.removed.len() as isize
    }
    fn split_prev(&mut self, n: usize) -> Self {
        let rest = self.inserted.split_off(n);
        Self {
            before: self.before + self.removed.len(),
            after: self.after + n,
            removed: vec![],
            inserted: rest,
        }
    }
    fn split_curr(&mut self, n: usize) -> Self {
        let rest = self.removed.split_off(n);
        Self {
            before: self.before + n,
            after: self.after + self.inserted.len(),
            removed: rest,
            inserted: vec![],
        }
    }
}
pub fn compress(prev: Vec<Change>, curr: Vec<Change>) -> Vec<Change> {
    if prev.is_empty() {
        return curr;
    }
    let mut left = VecDeque::from(prev);
    let mut right = VecDeque::from(curr);
    let (mut left_delta, mut right_delta) = (0isize, 0isize);
    let mut result: Vec<Change> = vec![];
    while !left.is_empty() || !right.is_empty() {
        let mut emit = if right.front().is_some_and(|r| {
            left.front()
                .is_none_or(|l| r.before + r.removed.len() <= l.after)
        }) {
            let mut r = right.pop_front().unwrap();
            right_delta += r.delta();
            r.before = r.before.checked_add_signed(-left_delta).unwrap();
            r
        } else if left.front().is_some_and(|l| {
            right
                .front()
                .is_none_or(|r| l.after + l.inserted.len() <= r.before)
        }) {
            let mut l = left.pop_front().unwrap();
            left_delta += l.delta();
            l.after = l.after.checked_add_signed(right_delta).unwrap();
            l
        } else {
            let mut l = left.pop_front().unwrap();
            let mut r = right.pop_front().unwrap();
            if r.before < l.after {
                let tail = r.split_curr(l.after - r.before);
                right.push_front(tail);
                left.push_front(l);
                right_delta += r.delta();
                r.before = r.before.checked_add_signed(-left_delta).unwrap();
                r
            } else if l.after < r.before {
                let tail = l.split_prev(r.before - l.after);
                left.push_front(tail);
                right.push_front(r);
                left_delta += l.delta();
                l.after = l.after.checked_add_signed(right_delta).unwrap();
                l
            } else {
                if l.inserted.len() > r.removed.len() {
                    let tail = l.split_prev(r.removed.len());
                    left.push_front(tail);
                } else if r.removed.len() > l.inserted.len() {
                    let tail = r.split_curr(l.inserted.len());
                    right.push_front(tail);
                }
                left_delta += l.delta();
                right_delta += r.delta();
                Change {
                    before: l.before,
                    removed: l.removed,
                    after: r.after,
                    inserted: r.inserted,
                }
            }
        };
        if let Some(last) = result.last_mut() {
            if last.before + last.removed.len() == emit.before {
                last.removed.append(&mut emit.removed);
                last.inserted.append(&mut emit.inserted);
                continue;
            }
        }
        result.push(emit);
    }
    result.retain(|c| c.removed != c.inserted);
    result
}
