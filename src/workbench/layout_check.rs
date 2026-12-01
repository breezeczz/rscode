//! Geometry exported by the same render pass as the on-screen workbench.
use super::*;
pub struct CheckOptions {
    pub scale: f64,
    pub scene: String,
    pub output: PathBuf,
}
pub(super) struct LayoutCheck {
    pub scale: f64,
    pub scene: String,
    pub output: PathBuf,
    pub frames: usize,
    pub before_resize: Option<serde_json::Value>,
    pub paste_trace: Option<serde_json::Value>,
}
impl App {
    pub(super) fn zone_capture_sample(&mut self) {
        use crate::editor::view_zones::Zone;
        let zones = &mut self.views[0].vertical.zones;
        zones.add(Zone {
            after_line: 0,
            height_px: Some(7.),
            ..Default::default()
        });
        zones.add(Zone {
            after_line: 1,
            height_lines: Some(1.5),
            ..Default::default()
        });
        zones.add(Zone {
            after_line: 3,
            height_px: Some(11.),
            ordinal: Some(1),
            ..Default::default()
        });
    }
    pub(super) fn height_capture_sample(&mut self) {
        use crate::editor::{
            core::{Position, Range},
            decoration_store::{Delta, Options},
        };
        let m = self.model();
        let marks=[(1,2,3,4,serde_json::json!({"description":"height sample","lineHeight":1.75})),
            (2,1,3,4,serde_json::json!({"description":"font sample","fontFamily":"Courier New","fontSize":"1.5em","fontWeight":"bold","fontStyle":"italic","lineHeight":2.25}))].map(|(a,x,b,y,o)|Delta{range:Range::new(Position::new(a,x),Position::new(b,y)),options:std::sync::Arc::new(Options::new(o))});
        m.decorations.delta(&m.buffer, 0, &[], &marks, false);
    }
    pub(super) fn advanced_injection_sample(&mut self) {
        use crate::editor::{
            core::{Position, Range},
            decoration_store::{Delta, Options},
        };
        let m = self.model();
        let d=[(1,2,"",2.0),(2,2,"inlay",3.0)].map(|(line,column,content,width)|{
            let p=Position::new(line,column);
            Delta{range:Range::new(p,p),options:std::sync::Arc::new(Options::new(serde_json::json!({"description":"layout sample","showIfCollapsed":true,"before":{"content":content,"widthInEm":width}})))}
        });
        m.decorations.delta(&m.buffer, 0, &[], &d, false);
    }
    pub(super) fn margin_capture_sample(&mut self) {
        use crate::editor::{
            core::{Position, Range},
            decoration_store::{Delta, Options},
            glyph_widgets::{Widget, WidgetPosition},
            margin::Lane,
        };
        use std::sync::Arc;
        let pos = Position::new(2, 1);
        let range = Range::new(pos, pos);
        let m = self.model();
        let marks=[(1,"codicon-close",2),(2,"codicon-edit",1),(3,"codicon-json",0)].map(|(lane,class,z)|Delta{range,options:Arc::new(Options::new(serde_json::json!({"description":"pixel comparison","glyphMargin":{"position":lane},"glyphMarginClassName":class,"zIndex":z})))});
        m.decorations.delta(&m.buffer, 0, &[], &marks, false);
        self.views[0].margin.widgets.add(Widget {
            id: "comparison".into(),
            class: "codicon-files".into(),
            position: WidgetPosition {
                range,
                lane: Lane::Right,
                z: 1,
            },
        });
    }
    fn paste_sample(&mut self) -> serde_json::Value {
        let m = self.model();
        let start = m.buffer.line_start(2);
        m.select(start, start);
        let version = m.version;
        let snap = |m: &TextModel| serde_json::json!({"text":m.buffer.text(),"cs":m.cursors.iter().map(|c|[c.anchor,c.active]).collect::<Vec<_>>()});
        self.paste_document("if ok {\r\n  x();\r\n}", None);
        let after = snap(&self.doc().model);
        let steps = self.doc().model.version - version;
        let mut undos = vec![];
        let mut redos = vec![];
        for _ in 0..steps {
            self.command(Cmd::Undo);
            undos.push(snap(&self.doc().model));
        }
        for _ in 0..steps {
            self.command(Cmd::Redo);
            redos.push(snap(&self.doc().model));
        }
        serde_json::json!({"after":after,"undos":undos,"redos":redos})
    }
    pub(super) fn check_layout(&mut self) -> bool {
        if self.layout_check.is_some()
            && (self.folding_pending() || self.views.iter().any(|v| v.projection.waiting()))
        {
            return false;
        }
        if self
            .layout_check
            .as_ref()
            .is_some_and(|c| c.scene == "indent-paste" && c.frames >= 2 && c.paste_trace.is_none())
        {
            let trace = self.paste_sample();
            self.layout_check.as_mut().unwrap().paste_trace = Some(trace);
            self.redraw();
            return false;
        }
        let Some(check) = &mut self.layout_check else {
            return false;
        };
        check.frames += 1;
        if check.scene == "wrap-scroll" && check.frames == 2 {
            let pane = self.panes[0];
            self.mouse = (pane.x + 95., pane.y + 5.);
            self.scroll(-1000., 0.);
            self.redraw();
            return false;
        }
        if check.frames < 3 {
            self.redraw();
            return false;
        }
        if check.scene == "brackets" && !self.bracket_marks.installed() {
            return false;
        }
        if check.scene.starts_with("height")
            && self.views.iter().any(|v| {
                self.docs[v.doc]
                    .as_ref()
                    .is_some_and(|d| self.fonts.pending(d.model.identity))
            })
        {
            return false;
        }
        if check.scene == "advanced-resize" {
            if check.before_resize.is_none() {
                let wrap = &self.views[0].projection.lines.wrap;
                check.before_resize = Some(
                    serde_json::json!({"columns":wrap.columns(),"breaks":wrap.data(1).map(|p|&p.breaks)}),
                );
                if let Some(window) = &self.window {
                    let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(
                        (720. * check.scale) as u32,
                        (740. * check.scale) as u32,
                    ));
                }
                return false;
            }
            if self.size.0 > 800. {
                return false;
            }
        }
        let (w, h) = self.size;
        let pane = self.panes[0];
        let rg = |x: f32, y: f32, w: f32, h: f32| [x, y, w, h];
        let groups: Vec<_> = self
            .panes
            .iter()
            .map(|r| rg(r.x, r.y - 54., r.w, r.h + 54.))
            .collect();
        let mut data = serde_json::json!({"dpi":check.scale,"viewport":[w,h],"scene":check.scene,"parts":self.part_bounds,"groups":groups,"editorBodyY":pane.y,"leftColumns":self.views[0].left,"wrapColumns":self.views[0].projection.lines.wrap.columns(),"rows":self.lines.iter().take(12).map(|l|[l.row as f64,l.text.model_offset(0) as f64,l.text.model_offset(l.len) as f64,l.x as f64,l.r.y as f64]).collect::<Vec<_>>(),"contentLeft":self.views[0].margin.geometry.content_left,"glyphWidth":self.views[0].margin.geometry.glyph_width,"digitWidth":self.views[0].metrics.digit,"halfWidth":self.views[0].metrics.half});
        if let Some(trace) = &check.paste_trace {
            data["paste"] = trace.clone();
        }
        if check.scene.starts_with("advanced") {
            let v = &self.views[0];
            let m = &self.docs[v.doc].as_ref().unwrap().model;
            data["advanced"] = serde_json::json!({"ready":v.projection.advanced(),"tabSize":m.indentation.tab_size,"indentSize":m.indentation.indent(),"insertSpaces":m.indentation.insert_spaces,"folds":v.folds.get(&v.doc).map(|f|f.model.regions.ranges().map(|r|[r.start,r.end]).collect::<Vec<_>>()),"columns":v.projection.lines.wrap.columns(),"wrapHalf":v.projection.lines.wrap.measured_half_width(),"beforeResize":check.before_resize,"font":self.lines.first().and_then(|l|renderer::font_sample(&l.layout.native,0).ok()),"half":v.metrics.half,"space":v.metrics.space,"monospace":v.metrics.monospace,
                "lines":(1..=m.buffer.line_count().min(64)).map(|n|v.projection.lines.wrap.data(n).map(|p|serde_json::json!({"breaks":p.breaks,"visible":p.columns,"indent":p.indent}))).collect::<Vec<_>>(),
                "rows":self.lines.iter().filter(|l|l.group==0).take(40).map(|l|serde_json::json!({"row":l.row,"x":l.x,"y":l.r.y,"h":l.r.h,"from":l.text.from,"to":l.text.to,"base":l.text.base,"width":l.layout.width(),
                    "samples":(0..=l.len.min(150)).map(|i| {let x=l.layout.point(i);serde_json::json!([l.text.model_offset(i),x,l.text.model_offset(l.layout.index(x+0.1).min(l.len))])}).collect::<Vec<_>>()})).collect::<Vec<_>>()});
        }
        if check.scene.starts_with("height") {
            let v = &self.views[0];
            data["scrollTop"] = v.scroll_y().into();
            data["spaces"] = serde_json::json!(v
                .vertical
                .lines()
                .space_viewport(v.scroll_y(), v.scroll_y() + pane.h as i64));
            data["otherRows"]=self.lines.iter().filter(|l|l.group>0).take(8).map(|l|serde_json::json!({"row":l.row,"height":l.r.h,"font":renderer::font_sample(&l.layout.native,0).ok()})).collect();
            data["verticalTotal"] = v.vertical.lines().total().into();
            data["fontRows"]=self.lines.iter().filter(|l|l.group==0).take(16).map(|l|serde_json::json!({"row":l.row,"top":l.r.y-pane.y,"height":l.r.h,"samples":(0..l.len.min(40)).map(|i|renderer::font_sample(&l.layout.native,l.layout.display_offset(i) as u32).ok()).collect::<Vec<_>>()})).collect();
        }
        if let Err(err) = std::fs::write(&check.output, serde_json::to_vec_pretty(&data).unwrap()) {
            eprintln!("{err}");
        }
        let scale = check.scale as f32;
        let png = check.output.with_extension("png");
        if let Err(e) = Renderer::image((w * scale) as u32, (h * scale) as u32, scale, &png, |r| {
            self.paint(r)
        }) {
            eprintln!("Capture failed: {e}");
        }
        true
    }
}
