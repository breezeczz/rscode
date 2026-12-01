// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// editor/common/model/intervalTree.ts. Right children inherit their parent's delta.
// External ids belong to TextModel; internal arena slots stay stable through rotations.
use super::decorations::{Stickiness, TrackedRange};
use std::{collections::HashMap, ops::Range};
#[derive(Clone, Copy)]
struct Node {
    id: u64,
    parent: usize,
    left: usize,
    right: usize,
    red: bool,
    start: i64,
    end: i64,
    max_end: i64,
    delta: i64,
    sticky: Stickiness,
    collapse: bool,
}
impl Default for Node {
    fn default() -> Self {
        Self {
            id: 0,
            parent: 0,
            left: 0,
            right: 0,
            red: false,
            start: 0,
            end: 0,
            max_end: 0,
            delta: 0,
            sticky: Stickiness::Never,
            collapse: false,
        }
    }
}
pub struct IntervalTree {
    root: usize,
    nodes: Vec<Node>,
    slots: HashMap<u64, usize>,
    free: Vec<usize>,
    needs_normalize: bool,
}
impl Default for IntervalTree {
    fn default() -> Self {
        Self {
            root: 0,
            nodes: vec![Node::default()],
            slots: HashMap::new(),
            free: vec![],
            needs_normalize: false,
        }
    }
}
impl IntervalTree {
    fn recompute(&mut self, i: usize) -> bool {
        if i == 0 {
            return false;
        }
        let n = self.nodes[i];
        let mut max = n.end;
        if n.left != 0 {
            max = max.max(self.nodes[n.left].max_end)
        }
        if n.right != 0 {
            max = max.max(n.delta + self.nodes[n.right].max_end)
        }
        self.nodes[i].max_end = max;
        n.max_end != max
    }
    fn up(&mut self, mut i: usize) {
        while i != 0 && self.recompute(i) {
            i = self.nodes[i].parent;
        }
    }
    fn displace(&mut self, i: usize, delta: i64) {
        self.nodes[i].start += delta;
        self.nodes[i].end += delta;
        self.nodes[i].delta += delta;
        if !(-(1i64 << 30)..=(1i64 << 30)).contains(&self.nodes[i].delta) {
            self.needs_normalize = true;
        }
    }
    fn link(&mut self, old: usize, new: usize) {
        let p = self.nodes[old].parent;
        if p == 0 {
            self.root = new
        } else if self.nodes[p].left == old {
            self.nodes[p].left = new
        } else {
            self.nodes[p].right = new
        }
        self.nodes[new].parent = p;
    }
    fn rotate_left(&mut self, x: usize) {
        let y = self.nodes[x].right;
        self.displace(y, self.nodes[x].delta);
        let c = self.nodes[y].left;
        self.nodes[x].right = c;
        if c != 0 {
            self.nodes[c].parent = x;
        }
        self.link(x, y);
        self.nodes[y].left = x;
        self.nodes[x].parent = y;
        self.recompute(x);
        self.recompute(y);
    }
    fn rotate_right(&mut self, y: usize) {
        let x = self.nodes[y].left;
        self.displace(y, -self.nodes[x].delta);
        let c = self.nodes[x].right;
        self.nodes[y].left = c;
        if c != 0 {
            self.nodes[c].parent = y;
        }
        self.link(y, x);
        self.nodes[x].right = y;
        self.nodes[y].parent = x;
        self.recompute(y);
        self.recompute(x);
    }
    pub fn is_empty(&self) -> bool {
        self.root == 0
    }
    pub fn insert(&mut self, id: u64, range: Range<usize>, sticky: Stickiness, collapse: bool) {
        assert!(range.start <= range.end && !self.slots.contains_key(&id));
        let node = Node {
            id,
            start: range.start as i64,
            end: range.end as i64,
            max_end: range.end as i64,
            sticky,
            collapse,
            ..Default::default()
        };
        let i = self.free.pop().unwrap_or_else(|| {
            self.nodes.push(Node::default());
            self.nodes.len() - 1
        });
        self.nodes[i] = node;
        self.slots.insert(id, i);
        self.attach(i);
        self.normalize();
    }
    fn attach(&mut self, z: usize) {
        let mut x = self.root;
        if x == 0 {
            self.root = z;
            self.nodes[z].red = false;
            return;
        }
        let n = self.nodes[z];
        let mut delta = 0;
        loop {
            let cur = self.nodes[x];
            if (n.start, n.end) < (cur.start + delta, cur.end + delta) {
                if cur.left == 0 {
                    self.nodes[x].left = z;
                    break;
                }
                x = cur.left
            } else {
                delta += cur.delta;
                if cur.right == 0 {
                    self.nodes[x].right = z;
                    break;
                }
                x = cur.right
            }
        }
        self.nodes[z].parent = x;
        self.nodes[z].start -= delta;
        self.nodes[z].end -= delta;
        self.nodes[z].max_end -= delta;
        self.nodes[z].red = true;
        self.up(x);
        let mut x = z;
        while x != self.root && self.nodes[self.nodes[x].parent].red {
            let p = self.nodes[x].parent;
            let g = self.nodes[p].parent;
            let left = p == self.nodes[g].left;
            let uncle = if left {
                self.nodes[g].right
            } else {
                self.nodes[g].left
            };
            if self.nodes[uncle].red {
                self.nodes[p].red = false;
                self.nodes[uncle].red = false;
                self.nodes[g].red = true;
                x = g;
                continue;
            }
            if left && x == self.nodes[p].right {
                x = p;
                self.rotate_left(x)
            } else if !left && x == self.nodes[p].left {
                x = p;
                self.rotate_right(x)
            }
            let p = self.nodes[x].parent;
            let g = self.nodes[p].parent;
            self.nodes[p].red = false;
            self.nodes[g].red = true;
            if left {
                self.rotate_right(g)
            } else {
                self.rotate_left(g)
            }
        }
        self.nodes[self.root].red = false;
    }
    pub fn remove(&mut self, id: u64) -> bool {
        let Some(z) = self.slots.remove(&id) else {
            return false;
        };
        self.detach(z);
        self.normalize();
        self.free.push(z);
        true
    }
    fn detach(&mut self, z: usize) {
        let nz = self.nodes[z];
        let (mut x, y) = if nz.left == 0 {
            self.displace(nz.right, nz.delta);
            (nz.right, z)
        } else if nz.right == 0 {
            (nz.left, z)
        } else {
            let mut y = nz.right;
            while self.nodes[y].left != 0 {
                y = self.nodes[y].left;
            }
            let x = self.nodes[y].right;
            self.displace(x, self.nodes[y].delta);
            self.nodes[y].start += nz.delta;
            self.nodes[y].end += nz.delta;
            self.nodes[y].delta = nz.delta;
            (x, y)
        };
        if y == self.root {
            self.root = x;
            self.nodes[x].red = false;
            self.nodes[0] = Node::default();
            self.recompute(x);
            self.nodes[x].parent = 0;
            return;
        }
        let ny = self.nodes[y];
        if self.nodes[ny.parent].left == y {
            self.nodes[ny.parent].left = x
        } else {
            self.nodes[ny.parent].right = x
        }
        if z == y {
            self.nodes[x].parent = ny.parent;
        } else {
            self.nodes[x].parent = if ny.parent == z { y } else { ny.parent };
            let nz = self.nodes[z];
            self.nodes[y].left = nz.left;
            self.nodes[y].right = nz.right;
            self.link(z, y);
            self.nodes[y].red = nz.red;
            for c in [nz.left, nz.right] {
                if c != 0 {
                    self.nodes[c].parent = y;
                }
            }
        }
        if !ny.red {
            self.up(x);
        }
        self.up(self.nodes[x].parent);
        if y != z {
            self.up(y);
            self.up(self.nodes[y].parent);
        }
        if !ny.red {
            while x != self.root && !self.nodes[x].red {
                let p = self.nodes[x].parent;
                let left = self.nodes[p].left == x;
                let sibling = |t: &Self| {
                    if left {
                        t.nodes[p].right
                    } else {
                        t.nodes[p].left
                    }
                };
                let mut w = sibling(self);
                if self.nodes[w].red {
                    self.nodes[w].red = false;
                    self.nodes[p].red = true;
                    if left {
                        self.rotate_left(p)
                    } else {
                        self.rotate_right(p)
                    }
                    w = sibling(self);
                }
                let far = |t: &Self, w: usize| {
                    if left {
                        t.nodes[w].right
                    } else {
                        t.nodes[w].left
                    }
                };
                let near = |t: &Self, w: usize| {
                    if left {
                        t.nodes[w].left
                    } else {
                        t.nodes[w].right
                    }
                };
                if !self.nodes[near(self, w)].red && !self.nodes[far(self, w)].red {
                    self.nodes[w].red = true;
                    x = p;
                } else {
                    if !self.nodes[far(self, w)].red {
                        let n = near(self, w);
                        self.nodes[n].red = false;
                        self.nodes[w].red = true;
                        if left {
                            self.rotate_right(w)
                        } else {
                            self.rotate_left(w)
                        }
                        w = sibling(self);
                    }
                    self.nodes[w].red = self.nodes[p].red;
                    self.nodes[p].red = false;
                    let n = far(self, w);
                    self.nodes[n].red = false;
                    if left {
                        self.rotate_left(p)
                    } else {
                        self.rotate_right(p)
                    }
                    x = self.root;
                }
            }
            self.nodes[x].red = false;
        }
        self.nodes[0] = Node::default();
    }
    fn normalize(&mut self) {
        if !self.needs_normalize {
            return;
        }
        self.needs_normalize = false;
        fn walk(t: &mut IntervalTree, i: usize, shift: i64) {
            if i == 0 {
                return;
            }
            let n = t.nodes[i];
            walk(t, n.left, shift);
            walk(t, n.right, shift + n.delta);
            t.nodes[i].start += shift;
            t.nodes[i].end += shift;
            t.nodes[i].delta = 0;
            t.recompute(i);
        }
        walk(self, self.root, 0)
    }
    pub fn remap_offsets(&mut self, map: impl Fn(usize) -> usize) {
        fn post(t: &mut IntervalTree, i: usize, shift: i64, map: &impl Fn(usize) -> usize) {
            if i == 0 {
                return;
            }
            let n = t.nodes[i];
            post(t, n.left, shift, map);
            post(t, n.right, shift + n.delta, map);
            t.nodes[i].start = map((n.start + shift) as usize) as i64 - shift;
            t.nodes[i].end = map((n.end + shift) as usize) as i64 - shift;
            t.recompute(i);
        }
        post(self, self.root, 0, &map);
    }
    pub fn range(&self, id: u64) -> Option<Range<usize>> {
        let mut i = *self.slots.get(&id)?;
        let n = self.nodes[i];
        let mut shift = 0;
        while i != self.root {
            let p = self.nodes[i].parent;
            if self.nodes[p].right == i {
                shift += self.nodes[p].delta;
            }
            i = p;
        }
        Some((n.start + shift) as usize..(n.end + shift) as usize)
    }
    pub fn search(&self, range: Range<usize>) -> Vec<(u64, Range<usize>)> {
        fn visit(
            t: &IntervalTree,
            i: usize,
            shift: i64,
            lo: i64,
            hi: i64,
            out: &mut Vec<(u64, Range<usize>)>,
        ) {
            if i == 0 {
                return;
            }
            let n = t.nodes[i];
            if shift + n.max_end < lo {
                return;
            }
            visit(t, n.left, shift, lo, hi, out);
            let a = shift + n.start;
            let b = shift + n.end;
            if a > hi {
                return;
            }
            if b >= lo {
                out.push((n.id, a as usize..b as usize));
            }
            visit(t, n.right, shift + n.delta, lo, hi, out);
        }
        let mut out = vec![];
        visit(
            self,
            self.root,
            0,
            range.start.min(i64::MAX as usize) as i64,
            range.end.min(i64::MAX as usize) as i64,
            &mut out,
        );
        out
    }
    fn no_overlap(&mut self, i: usize, shift: i64, lo: i64, hi: i64, delta: i64) {
        if i == 0 {
            return;
        }
        let n = self.nodes[i];
        if shift + n.max_end < lo {
            return;
        }
        self.no_overlap(n.left, shift, lo, hi, delta);
        if shift + n.start > hi {
            self.displace(i, delta);
        } else {
            self.no_overlap(n.right, shift + n.delta, lo, hi, delta);
        }
        self.recompute(i);
    }
    pub fn accept_replace(&mut self, offset: usize, removed: usize, inserted: usize, force: bool) {
        let edit = offset..offset + removed;
        let intersecting = self.search(edit.clone());
        for (id, _) in &intersecting {
            self.detach(self.slots[id]);
        }
        self.normalize();
        self.no_overlap(
            self.root,
            0,
            offset as i64,
            edit.end as i64,
            inserted as i64 - removed as i64,
        );
        self.normalize();
        for (id, range) in intersecting {
            let i = self.slots[&id];
            let n = self.nodes[i];
            let mut tracked = TrackedRange {
                range,
                stickiness: n.sticky,
                collapse_on_replace: n.collapse,
            };
            tracked.accept_edit(edit.clone(), inserted, force);
            self.nodes[i] = Node {
                id,
                start: tracked.range.start as i64,
                end: tracked.range.end as i64,
                max_end: tracked.range.end as i64,
                sticky: n.sticky,
                collapse: n.collapse,
                ..Default::default()
            };
            self.attach(i);
        }
        self.normalize();
    }
    #[cfg(test)]
    fn snapshot(&self) -> Vec<[i64; 8]> {
        fn visit(t: &IntervalTree, i: usize, d: i64, out: &mut Vec<[i64; 8]>) {
            if i == 0 {
                return;
            }
            let n = t.nodes[i];
            out.push([
                n.id as i64,
                t.nodes[n.left].id as i64,
                t.nodes[n.right].id as i64,
                i64::from(n.red),
                n.start + d,
                n.end + d,
                n.max_end,
                n.delta,
            ]);
            visit(t, n.left, d, out);
            visit(t, n.right, d + n.delta, out);
        }
        let mut out = vec![];
        visit(self, self.root, 0, &mut out);
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upstream_tree_shapes_and_offsets() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/decorations.json")).unwrap();
        for case in data["trees"].as_array().unwrap() {
            let mut tree = IntervalTree::default();
            for s in case["steps"].as_array().unwrap() {
                let a = &s[0];
                let n = |i: usize| a[i].as_u64().unwrap() as usize;
                match a[0].as_str().unwrap() {
                    "insert" => tree.insert(
                        n(1) as u64,
                        n(2)..n(3),
                        [
                            Stickiness::Always,
                            Stickiness::Never,
                            Stickiness::Before,
                            Stickiness::After,
                        ][n(4)],
                        a[5].as_bool().unwrap(),
                    ),
                    "eol" => {
                        use crate::editor::piece_tree::{normalize_eol, PieceTree};
                        let old = a[1].as_str().unwrap();
                        let before = PieceTree::new(old);
                        let after = PieceTree::new(&normalize_eol(old, a[2].as_str().unwrap()));
                        tree.remap_offsets(|offset| after.offset_at(before.position_at(offset)));
                    }
                    "delete" => assert!(tree.remove(n(1) as u64)),
                    "acceptReplace" => {
                        tree.accept_replace(n(1), n(2), n(3), a[4].as_bool().unwrap())
                    }
                    op => panic!("{op}"),
                }
                let expected: Vec<[i64; 8]> = serde_json::from_value(s[1].clone()).unwrap();
                assert_eq!(tree.snapshot(), expected, "{} {a}", case["name"]);
                for row in &expected {
                    assert_eq!(
                        tree.range(row[0] as u64),
                        Some(row[4] as usize..row[5] as usize)
                    );
                }
            }
        }
    }
}
