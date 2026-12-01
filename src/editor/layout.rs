// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// base/browser/ui/grid/grid.ts: ISerializedGrid, SerializableGrid.serializeNode.
// splitview.ts: proportional sizing and distribution of rounding remainder.
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Vertical,
    Horizontal,
}
impl Axis {
    pub fn orthogonal(self) -> Self {
        if self == Self::Vertical {
            Self::Horizontal
        } else {
            Self::Vertical
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SerializedGrid<T> {
    pub root: SerializedNode<T>,
    pub orientation: u8,
    pub width: f64,
    pub height: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SerializedNode<T> {
    Leaf {
        data: T,
        size: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        visible: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        maximized: Option<bool>,
    },
    Branch {
        data: Vec<Self>,
        size: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        visible: Option<bool>,
    },
}
impl<T> SerializedNode<T> {
    pub fn size(&self) -> f64 {
        match self {
            Self::Leaf { size, .. } | Self::Branch { size, .. } => *size,
        }
    }
    pub fn visible(&self) -> bool {
        match self {
            Self::Leaf { visible, .. } | Self::Branch { visible, .. } => *visible != Some(false),
        }
    }
}
#[derive(Clone, Debug)]
pub struct Item {
    pub node: Node,
    pub weight: f64,
    pub visible: bool,
    pub maximized: bool,
}
impl Item {
    pub fn new(node: Node, weight: f64) -> Self {
        Self {
            node,
            weight,
            visible: true,
            maximized: false,
        }
    }
}
#[derive(Clone, Debug)]
pub enum Node {
    Leaf(usize),
    Branch {
        axis: Axis,
        items: Vec<Item>,
        round: bool,
    },
}
pub fn sizes(items: &[Item], extent: f64, round: bool) -> Vec<f64> {
    let total: f64 = items.iter().filter(|i| i.visible).map(|i| i.weight).sum();
    let count = items.iter().filter(|i| i.visible).count();
    let mut left = extent.max(0.);
    let mut remaining = count;
    items
        .iter()
        .map(|item| {
            if !item.visible {
                return 0.;
            }
            remaining -= 1;
            let proportion = if total <= 0. {
                1. / count as f64
            } else {
                item.weight / total
            };
            let request = if remaining == 0 {
                left
            } else if round {
                (extent * proportion).round()
            } else {
                (extent * proportion).floor()
            };
            let size = request.clamp(0., left);
            left -= size;
            size
        })
        .collect()
}
impl Node {
    pub fn serialize<T>(
        &self,
        width: f64,
        height: f64,
        mut leaf: impl FnMut(usize) -> T,
    ) -> SerializedGrid<T> {
        let axis = match self {
            Self::Leaf(_) => Axis::Vertical,
            Self::Branch { axis, .. } => *axis,
        };
        let root_size = if axis == Axis::Vertical {
            width
        } else {
            height
        };
        fn visit<T>(
            node: &Node,
            w: f64,
            h: f64,
            size: f64,
            visible: bool,
            maximized: bool,
            leaf: &mut impl FnMut(usize) -> T,
        ) -> SerializedNode<T> {
            let visible = (!visible).then_some(false);
            match node {
                Node::Leaf(i) => SerializedNode::Leaf {
                    data: leaf(*i),
                    size,
                    visible,
                    maximized: maximized.then_some(true),
                },
                Node::Branch { axis, items, round } => {
                    let extent = if *axis == Axis::Vertical { h } else { w };
                    let lengths = sizes(items, extent, *round);
                    let data = items
                        .iter()
                        .zip(lengths)
                        .map(|(child, n)| {
                            let cw = if *axis == Axis::Horizontal { n } else { w };
                            let ch = if *axis == Axis::Vertical { n } else { h };
                            visit(
                                &child.node,
                                cw,
                                ch,
                                if child.visible { n } else { child.weight },
                                child.visible,
                                child.maximized,
                                leaf,
                            )
                        })
                        .collect();
                    SerializedNode::Branch {
                        data,
                        size,
                        visible,
                    }
                }
            }
        }
        let root = match self {
            Self::Leaf(_) => SerializedNode::Branch {
                data: vec![visit(self, width, height, height, true, false, &mut leaf)],
                size: root_size,
                visible: None,
            },
            Self::Branch { .. } => visit(self, width, height, root_size, true, false, &mut leaf),
        };
        SerializedGrid {
            root,
            orientation: if axis == Axis::Vertical { 0 } else { 1 },
            width,
            height,
        }
    }
    pub fn deserialize<T>(
        grid: &SerializedGrid<T>,
        mut revive: impl FnMut(&T) -> Result<usize, String>,
    ) -> Result<Self, String> {
        let axis = match grid.orientation {
            0 => Axis::Vertical,
            1 => Axis::Horizontal,
            _ => return Err("Invalid grid orientation".into()),
        };
        if !grid.width.is_finite()
            || !grid.height.is_finite()
            || grid.width < 0.
            || grid.height < 0.
        {
            return Err("Invalid grid dimensions".into());
        }
        fn visit<T>(
            n: &SerializedNode<T>,
            axis: Axis,
            revive: &mut impl FnMut(&T) -> Result<usize, String>,
        ) -> Result<Node, String> {
            if !n.size().is_finite() || n.size() < 0. {
                return Err("Invalid grid size".into());
            }
            Ok(match n {
                SerializedNode::Leaf { data, .. } => Node::Leaf(revive(data)?),
                SerializedNode::Branch { data, .. } => {
                    if data.is_empty() {
                        return Err("Empty grid branch".into());
                    }
                    let mut items = vec![];
                    for child in data {
                        items.push(Item {
                            node: visit(child, axis.orthogonal(), revive)?,
                            weight: child.size(),
                            visible: child.visible(),
                            maximized: matches!(
                                child,
                                SerializedNode::Leaf {
                                    maximized: Some(true),
                                    ..
                                }
                            ),
                        });
                    }
                    Node::Branch {
                        axis,
                        items,
                        round: true,
                    }
                }
            })
        }
        if !matches!(grid.root, SerializedNode::Branch { .. }) {
            return Err("Grid root must be a branch".into());
        }
        visit(&grid.root, axis, &mut revive)
    }
    pub fn split(&mut self, target: usize, new: usize, axis: Axis, before: bool) -> bool {
        match self {
            Self::Leaf(i) if *i == target => {
                let (a, b) = if before { (new, target) } else { (target, new) };
                *self = Self::Branch {
                    axis,
                    items: vec![Item::new(Self::Leaf(a), 1.), Item::new(Self::Leaf(b), 1.)],
                    round: false,
                };
                true
            }
            Self::Leaf(_) => false,
            Self::Branch {
                axis: parent,
                items,
                ..
            } => {
                if *parent == axis {
                    if let Some(i) = items
                        .iter()
                        .position(|item| matches!(item.node,Self::Leaf(id) if id==target))
                    {
                        let half = items[i].weight * 0.5;
                        items[i].weight = half;
                        items.insert(i + usize::from(!before), Item::new(Self::Leaf(new), half));
                        return true;
                    }
                }
                items
                    .iter_mut()
                    .any(|item| item.node.split(target, new, axis, before))
            }
        }
    }
    pub fn remove(self, target: usize) -> Option<Self> {
        match self {
            Self::Leaf(i) => (i != target).then(|| Self::Leaf(if i > target { i - 1 } else { i })),
            Self::Branch { axis, items, round } => {
                let mut kept: Vec<_> = items
                    .into_iter()
                    .filter_map(|item| item.node.remove(target).map(|node| Item { node, ..item }))
                    .collect();
                match kept.len() {
                    0 => None,
                    1 => Some(kept.pop().unwrap().node),
                    _ => {
                        // Removing a one-child branch can make two adjacent axes equal. GridView promotes its children.
                        let mut flat = vec![];
                        for item in kept {
                            match item.node {
                                Self::Branch {
                                    axis: inner,
                                    items: children,
                                    ..
                                } if inner == axis => {
                                    let total = children
                                        .iter()
                                        .map(|v| v.weight)
                                        .sum::<f64>()
                                        .max(f64::EPSILON);
                                    for mut child in children {
                                        child.weight *= item.weight / total;
                                        flat.push(child);
                                    }
                                }
                                _ => flat.push(item),
                            }
                        }
                        Some(Self::Branch {
                            axis,
                            items: flat,
                            round,
                        })
                    }
                }
            }
        }
    }
}
