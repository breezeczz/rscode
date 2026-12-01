// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// Native rectangles and hit targets for GridView branch & leaf nodes.
use super::renderer::Rect;
use crate::editor::layout::sizes;
pub use crate::editor::layout::{Axis, Node};
#[derive(Clone)]
pub struct Sash {
    pub path: Vec<usize>,
    pub area: Rect,
    pub axis: Axis,
    pub offset: f32,
    before: usize,
    after: usize,
}
pub trait GridLayout {
    fn layout(&self, r: Rect, panes: &mut [Rect], sashes: &mut Vec<Sash>, path: &mut Vec<usize>);
    fn resize(&mut self, sash: &Sash, x: f32, y: f32);
}
impl GridLayout for Node {
    fn resize(&mut self, sash: &Sash, x: f32, y: f32) {
        let mut branch = self;
        for &i in &sash.path {
            let Node::Branch { items, .. } = branch else {
                return;
            };
            let Some(child) = items.get_mut(i) else {
                return;
            };
            branch = &mut child.node;
        }
        if let Node::Branch { items, round, .. } = branch {
            let (extent, at, min) = if sash.axis == Axis::Horizontal {
                (sash.area.w, x - sash.area.x, 220f64)
            } else {
                (sash.area.h, y - sash.area.y, 70.)
            };
            let mut values = sizes(items, extent as f64, *round);
            if sash.after >= values.len() {
                return;
            }
            let a = sash.before;
            let b = sash.after;
            let pair = values[a] + values[b];
            if pair < min * 2. {
                return;
            }
            let delta = (at - sash.offset) as f64;
            values[a] = (values[a] + delta).clamp(min, pair - min);
            values[b] = pair - values[a];
            for (child, size) in items.iter_mut().zip(values) {
                if child.visible {
                    child.weight = size;
                }
            }
            *round = true;
        }
    }
    fn layout(&self, r: Rect, panes: &mut [Rect], sashes: &mut Vec<Sash>, path: &mut Vec<usize>) {
        match self {
            Self::Leaf(group) => panes[*group] = r,
            Self::Branch { axis, items, round } => {
                let extent = if *axis == Axis::Vertical { r.h } else { r.w };
                let lengths = sizes(items, extent as f64, *round);
                let mut offset = 0.;
                let mut previous = None;
                for (i, (item, len)) in items.iter().zip(lengths).enumerate() {
                    let len = len as f32;
                    if let Some(before) = previous.filter(|_| item.visible) {
                        sashes.push(Sash {
                            path: path.clone(),
                            area: r,
                            axis: *axis,
                            offset,
                            before,
                            after: i,
                        });
                    }
                    let area = if *axis == Axis::Horizontal {
                        Rect::new(r.x + offset, r.y, len, r.h)
                    } else {
                        Rect::new(r.x, r.y + offset, r.w, len)
                    };
                    path.push(i);
                    item.node.layout(area, panes, sashes, path);
                    path.pop();
                    if item.visible {
                        offset += len;
                        previous = Some(i);
                    }
                }
            }
        }
    }
}
