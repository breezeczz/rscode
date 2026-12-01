// Copyright (c) Microsoft Corporation. MIT license.
// base/browser/ui/scrollbar/scrollbarState.ts
#[derive(Clone, Copy, Debug)]
pub struct Scrollbar {
    pub available: i64,
    pub thickness: i64,
    pub needed: bool,
    pub size: i64,
    pub position: i64,
    visible: i64,
    scroll: i64,
    arrow: i64,
    ratio: f64,
}
fn js_round(n: f64) -> i64 {
    (n + 0.5).floor() as i64
}
impl Scrollbar {
    pub fn new(
        arrow: i64,
        thickness: i64,
        opposite: i64,
        visible: i64,
        content: i64,
        scroll: i64,
    ) -> Self {
        let available = (visible - opposite).max(0);
        let representable = (available - 2 * arrow).max(0);
        let needed = content > 0 && content > visible;
        let size = if needed {
            ((visible as f64 * representable as f64 / content as f64).floor() as i64).max(20)
        } else {
            representable
        };
        let ratio = if needed {
            (representable - size) as f64 / (content - visible) as f64
        } else {
            0.
        };
        Self {
            available,
            thickness,
            needed,
            size,
            position: js_round(scroll as f64 * ratio),
            visible,
            scroll,
            arrow,
            ratio,
        }
    }
    pub fn from_offset(&self, offset: f64) -> i64 {
        if !self.needed {
            return 0;
        }
        js_round((offset - self.arrow as f64 - self.size as f64 / 2.) / self.ratio)
    }
    pub fn from_paged_offset(&self, offset: f64) -> i64 {
        if !self.needed {
            return 0;
        }
        if offset - (self.arrow as f64) < self.position as f64 {
            self.scroll - self.visible
        } else {
            self.scroll + self.visible
        }
    }
    pub fn from_delta(&self, delta: f64) -> i64 {
        if !self.needed {
            return 0;
        }
        js_round((self.position as f64 + delta) / self.ratio)
    }
    pub fn original(&self) -> i64 {
        self.scroll
    }
}
