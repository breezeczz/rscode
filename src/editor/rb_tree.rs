// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// Port of src/vs/editor/common/model/pieceTreeTextBuffer/rbTreeBase.ts.
// Arena indices replace JavaScript object references. Index zero is SENTINEL.
#[derive(Copy, Clone, Debug, Default)]
pub(super) struct Piece {
    pub buffer: usize,
    pub start: usize,
    pub len: usize,
    pub lf: usize,
}
#[derive(Copy, Clone, Default)]
pub(super) struct Node {
    pub piece: Piece,
    pub parent: usize,
    pub left: usize,
    pub right: usize,
    pub red: bool,
    pub size_left: usize,
    pub lf_left: usize,
}
#[derive(Clone)]
pub(super) struct Tree {
    pub nodes: Vec<Node>,
    pub root: usize,
    free: Vec<usize>,
}
impl Default for Tree {
    fn default() -> Self {
        Self {
            nodes: vec![Node::default()],
            root: 0,
            free: Vec::new(),
        }
    }
}
impl Tree {
    pub fn leftmost(&self, mut x: usize) -> usize {
        while self.nodes[x].left != 0 {
            x = self.nodes[x].left;
        }
        x
    }
    pub fn next(&self, mut x: usize) -> usize {
        if self.nodes[x].right != 0 {
            return self.leftmost(self.nodes[x].right);
        }
        while self.nodes[x].parent != 0 && self.nodes[self.nodes[x].parent].right == x {
            x = self.nodes[x].parent;
        }
        self.nodes[x].parent
    }
    pub fn totals(&self, mut x: usize) -> (usize, usize) {
        let (mut len, mut lf) = (0, 0);
        while x != 0 {
            let n = self.nodes[x];
            len += n.size_left + n.piece.len;
            lf += n.lf_left + n.piece.lf;
            x = n.right;
        }
        (len, lf)
    }
    fn link_parent(&mut self, old: usize, new: usize) {
        let p = self.nodes[old].parent;
        if p == 0 {
            self.root = new;
        } else if self.nodes[p].left == old {
            self.nodes[p].left = new;
        } else {
            self.nodes[p].right = new;
        }
        self.nodes[new].parent = p;
    }
    fn left_rotate(&mut self, x: usize) {
        let y = self.nodes[x].right;
        self.nodes[y].size_left += self.nodes[x].size_left + self.nodes[x].piece.len;
        self.nodes[y].lf_left += self.nodes[x].lf_left + self.nodes[x].piece.lf;
        let child = self.nodes[y].left;
        self.nodes[x].right = child;
        if child != 0 {
            self.nodes[child].parent = x;
        }
        self.link_parent(x, y);
        self.nodes[y].left = x;
        self.nodes[x].parent = y;
    }
    fn right_rotate(&mut self, y: usize) {
        let x = self.nodes[y].left;
        let child = self.nodes[x].right;
        self.nodes[y].left = child;
        if child != 0 {
            self.nodes[child].parent = y;
        }
        self.nodes[y].size_left -= self.nodes[x].size_left + self.nodes[x].piece.len;
        self.nodes[y].lf_left -= self.nodes[x].lf_left + self.nodes[x].piece.lf;
        self.link_parent(y, x);
        self.nodes[x].right = y;
        self.nodes[y].parent = x;
    }
    pub fn update_metadata(&mut self, mut x: usize, size: isize, lf: isize) {
        while x != self.root && x != 0 {
            let p = self.nodes[x].parent;
            if self.nodes[p].left == x {
                self.nodes[p].size_left = self.nodes[p].size_left.checked_add_signed(size).unwrap();
                self.nodes[p].lf_left = self.nodes[p].lf_left.checked_add_signed(lf).unwrap();
            }
            x = p;
        }
    }
    fn recompute(&mut self, mut x: usize) {
        while x != self.root && x == self.nodes[self.nodes[x].parent].right {
            x = self.nodes[x].parent;
        }
        if x == self.root {
            return;
        }
        x = self.nodes[x].parent;
        let (s, l) = self.totals(self.nodes[x].left);
        let ds = s as isize - self.nodes[x].size_left as isize;
        let dl = l as isize - self.nodes[x].lf_left as isize;
        self.nodes[x].size_left = s;
        self.nodes[x].lf_left = l;
        self.update_metadata(x, ds, dl);
    }
    pub fn set_piece(&mut self, x: usize, p: Piece) {
        let old = self.nodes[x].piece;
        self.nodes[x].piece = p;
        self.update_metadata(
            x,
            p.len as isize - old.len as isize,
            p.lf as isize - old.lf as isize,
        );
    }
    // rbInsertRight from pieceTreeBase. after=0 inserts at the beginning.
    pub fn insert_after(&mut self, after: usize, piece: Piece) -> usize {
        let node = Node {
            piece,
            red: true,
            ..Node::default()
        };
        let z = if let Some(i) = self.free.pop() {
            self.nodes[i] = node;
            i
        } else {
            self.nodes.push(node);
            self.nodes.len() - 1
        };
        if self.root == 0 {
            self.root = z;
            self.nodes[z].red = false;
            return z;
        }
        let (p, left) = if after == 0 {
            (self.leftmost(self.root), true)
        } else if self.nodes[after].right == 0 {
            (after, false)
        } else {
            (self.leftmost(self.nodes[after].right), true)
        };
        self.nodes[z].parent = p;
        if left {
            self.nodes[p].left = z;
        } else {
            self.nodes[p].right = z;
        }
        self.recompute(z);
        let mut x = z;
        while x != self.root && self.nodes[self.nodes[x].parent].red {
            let mut p = self.nodes[x].parent;
            let mut g = self.nodes[p].parent;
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
            } else {
                if left && x == self.nodes[p].right {
                    x = p;
                    self.left_rotate(x);
                }
                if !left && x == self.nodes[p].left {
                    x = p;
                    self.right_rotate(x);
                }
                p = self.nodes[x].parent;
                g = self.nodes[p].parent;
                self.nodes[p].red = false;
                self.nodes[g].red = true;
                if left {
                    self.right_rotate(g)
                } else {
                    self.left_rotate(g)
                }
            }
        }
        self.nodes[self.root].red = false;
        z
    }
    pub fn delete(&mut self, z: usize) {
        let nz = self.nodes[z];
        let y = if nz.left != 0 && nz.right != 0 {
            self.leftmost(nz.right)
        } else {
            z
        };
        let ny = self.nodes[y];
        let mut x = if ny.left != 0 { ny.left } else { ny.right };
        if y == self.root {
            self.root = x;
            self.nodes[x].parent = 0;
            self.nodes[x].red = false;
            self.free.push(z);
            return;
        }
        if ny.parent != 0 && self.nodes[ny.parent].left == y {
            self.nodes[ny.parent].left = x;
        } else {
            self.nodes[ny.parent].right = x;
        }
        if y == z {
            self.nodes[x].parent = ny.parent;
            self.recompute(x);
        } else {
            self.nodes[x].parent = if ny.parent == z { y } else { ny.parent };
            self.recompute(x);
            let current = self.nodes[z];
            self.nodes[y].left = current.left;
            self.nodes[y].right = current.right;
            self.link_parent(z, y);
            self.nodes[y].red = current.red;
            for c in [current.left, current.right] {
                if c != 0 {
                    self.nodes[c].parent = y;
                }
            }
            self.nodes[y].size_left = current.size_left;
            self.nodes[y].lf_left = current.lf_left;
            self.recompute(y);
        }
        let p = self.nodes[x].parent;
        if self.nodes[p].left == x {
            let (s, l) = self.totals(x);
            let ds = s as isize - self.nodes[p].size_left as isize;
            let dl = l as isize - self.nodes[p].lf_left as isize;
            self.nodes[p].size_left = s;
            self.nodes[p].lf_left = l;
            self.update_metadata(p, ds, dl);
        }
        self.recompute(p);
        if !ny.red {
            while x != self.root && !self.nodes[x].red {
                let p = self.nodes[x].parent;
                let left = self.nodes[p].left == x;
                let sibling = |tree: &Tree| {
                    if left {
                        tree.nodes[p].right
                    } else {
                        tree.nodes[p].left
                    }
                };
                let mut w = sibling(self);
                if self.nodes[w].red {
                    self.nodes[w].red = false;
                    self.nodes[p].red = true;
                    if left {
                        self.left_rotate(p)
                    } else {
                        self.right_rotate(p)
                    }
                    w = sibling(self);
                }
                let far = |tree: &Tree, i: usize| {
                    if left {
                        tree.nodes[i].right
                    } else {
                        tree.nodes[i].left
                    }
                };
                let near = |tree: &Tree, i: usize| {
                    if left {
                        tree.nodes[i].left
                    } else {
                        tree.nodes[i].right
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
                            self.right_rotate(w)
                        } else {
                            self.left_rotate(w)
                        }
                        w = sibling(self);
                    }
                    self.nodes[w].red = self.nodes[p].red;
                    self.nodes[p].red = false;
                    let f = far(self, w);
                    self.nodes[f].red = false;
                    if left {
                        self.left_rotate(p)
                    } else {
                        self.right_rotate(p)
                    }
                    x = self.root;
                }
            }
            self.nodes[x].red = false;
        }
        self.nodes[0] = Node::default();
        self.free.push(z);
    }
}
