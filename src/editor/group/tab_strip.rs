// Copyright (c) Microsoft Corporation. All rights reserved. MIT license.
// MultiEditorTabsControl.doLayoutTabsNonWrapping, for the default normal pinned-tab sizing.
#[derive(Clone, Default)]
pub struct TabStrip {
    pub left: f32,
    viewport: f32,
    total: f32,
    pub reveal: bool,
}
impl TabStrip {
    pub fn layout(&mut self, viewport: f32, total: f32, active: std::ops::Range<f32>) {
        let changed = viewport != self.viewport || total != self.total;
        self.viewport = viewport;
        self.total = total;
        self.scroll_by(0.);
        let force = std::mem::take(&mut self.reveal);
        if !changed && !force {
            return;
        }
        let fits = active.end - active.start <= viewport;
        if fits && self.left + viewport < active.end {
            self.left = active.end - viewport;
        } else if !fits || self.left > active.start {
            self.left = active.start;
        }
        self.scroll_by(0.);
    }
    pub fn scroll_by(&mut self, delta: f32) {
        self.left = (self.left + delta).clamp(0., (self.total - self.viewport).max(0.));
    }
}
