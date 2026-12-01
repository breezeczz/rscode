// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// OverviewRulerDecorations.accept, Settings._initLanes and DecorationsOverviewRuler._render.
use std::collections::BTreeMap;

#[derive(Clone, Default)]
pub struct Groups(BTreeMap<u32, (i32, Vec<[usize; 3]>)>);
impl Groups {
    pub fn accept(&mut self, color: u32, z_index: i32, start: usize, end: usize, lane: usize) {
        if !(1..=7).contains(&lane) {
            return;
        }
        let (_, data) = self.0.entry(color).or_insert_with(|| (z_index, vec![]));
        if let Some(last) = data.last_mut() {
            if lane == last[0] && last[2] + 1 >= start {
                last[2] = last[2].max(end);
                return;
            }
        }
        data.push([lane, start, end]);
    }
}
pub struct Geometry {
    pub width: i32,
    pub height: i32,
    pub pixel_ratio: f64,
    pub line_height: f64,
    pub outer_height: f64,
    pub lanes: usize,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Strip {
    pub color: u32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
impl Geometry {
    fn lane(&self, mask: usize) -> (i32, i32) {
        let w = self.width - 1;
        let (left, center, right) = match self.lanes {
            1 => return (1, w),
            2 => {
                let l = w / 2;
                return match (mask & 3 != 0, mask & 4 != 0) {
                    (true, true) => (1, w),
                    (false, true) => (1 + l, w - l),
                    _ => (1, l),
                };
            }
            _ => {
                let l = w / 3;
                (l, w - l * 2, l)
            }
        };
        let x = if mask & 1 != 0 {
            0
        } else if mask & 2 != 0 {
            left
        } else {
            left + center
        };
        let end = if mask & 4 != 0 {
            left + center + right
        } else if mask & 2 != 0 {
            left + center
        } else {
            left
        };
        (1 + x, end - x)
    }
    pub fn render(
        &self,
        groups: &Groups,
        cursors: &[(usize, u32)],
        offset: impl Fn(usize) -> f64,
    ) -> Vec<Strip> {
        if self.lanes == 0 || self.width <= 1 || self.height <= 0 || self.outer_height <= 0. {
            return vec![];
        }
        let ratio = self.height as f64 / self.outer_height;
        let min_height = (6. * self.pixel_ratio) as i32;
        let mut result = vec![];
        let mut sorted: Vec<_> = groups.0.iter().collect();
        sorted.sort_by_key(|(&color, (z, _))| (*z, color));
        for (&color, (_, data)) in sorted {
            let mut last: Option<(usize, i32, i32)> = None;
            for &[lane, start, end] in data {
                let mut y1 = (offset(start) * ratio) as i32;
                let mut y2 = ((offset(end) + self.line_height) * ratio) as i32;
                if y2 - y1 < min_height {
                    let half = min_height / 2;
                    let center = self.center((y1 + y2) / 2, half);
                    y1 = center - half;
                    y2 = center + half;
                }
                if let Some((old_lane, _, old_end)) = &mut last {
                    if *old_lane == lane && y1 <= *old_end + 1 {
                        *old_end = (*old_end).max(y2);
                        continue;
                    }
                }
                if let Some((l, a, b)) = last {
                    result.push(self.strip(color, l, a, b))
                }
                last = Some((lane, y1, y2));
            }
            if let Some((l, a, b)) = last {
                result.push(self.strip(color, l, a, b))
            }
        }
        let height = (2. * self.pixel_ratio) as i32;
        let mut last: Option<(u32, i32, i32)> = None;
        for &(line, color) in cursors {
            let y = self.center((offset(line) * ratio) as i32, height / 2) - height / 2;
            if let Some((old_color, _, old_end)) = &mut last {
                if *old_color == color && y <= *old_end + 1 {
                    *old_end = (*old_end).max(y + height);
                    continue;
                }
            }
            if let Some((c, a, b)) = last {
                result.push(self.strip(c, 7, a, b))
            }
            last = Some((color, y, y + height));
        }
        if let Some((c, a, b)) = last {
            result.push(self.strip(c, 7, a, b))
        }
        result
    }
    fn center(&self, p: i32, half: i32) -> i32 {
        if p < half {
            half
        } else if p + half > self.height {
            self.height - half
        } else {
            p
        }
    }
    fn strip(&self, color: u32, lane: usize, from: i32, to: i32) -> Strip {
        let (x, width) = self.lane(lane);
        Strip {
            color,
            x,
            width,
            y: from,
            height: to - from,
        }
    }
}
