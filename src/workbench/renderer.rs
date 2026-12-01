use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::core::Interface;
use windows::{
    core::{w, Result as WinResult, PCWSTR},
    Win32::{
        Foundation::{BOOL, HWND},
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
        },
    },
};
use winit::window::Window;
#[derive(Copy, Clone, Default, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            x,
            y,
            w: w.max(0.),
            h: h.max(0.),
        }
    }
    pub fn hit(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}
fn color(c: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((c >> 16) & 255) as f32 / 255.,
        g: ((c >> 8) & 255) as f32 / 255.,
        b: (c & 255) as f32 / 255.,
        a: 1.,
    }
}
mod fonts;
pub(super) use fonts::{font_runs, RowLayout, TextRun};
type MinimapCacheKey = (u64, u64, u64, u64, usize, usize, usize, usize);
pub struct Renderer {
    maps: std::cell::RefCell<std::collections::HashMap<MinimapCacheKey, ID2D1Bitmap>>,
    app_icon: Option<ID2D1Bitmap>,
    icons: std::collections::HashMap<String, ID2D1PathGeometry>,
    inks: std::cell::RefCell<std::collections::HashMap<u32, windows::core::IUnknown>>,
    text_cache: fonts::TextCache,
    hwnd: Option<ID2D1HwndRenderTarget>,
    target: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    write: IDWriteFactory,
    ui: IDWriteTextFormat,
    italic: IDWriteTextFormat,
    small: IDWriteTextFormat,
    code: IDWriteTextFormat,
}
impl Renderer {
    pub fn new(window: &Window) -> WinResult<Self> {
        unsafe {
            let RawWindowHandle::Win32(h) = window.window_handle().unwrap().as_raw() else {
                unreachable!()
            };
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let size = window.inner_size();
            let dpi = (window.scale_factor() * 96.) as f32;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                dpiX: dpi,
                dpiY: dpi,
                ..Default::default()
            };
            let target = factory.CreateHwndRenderTarget(
                &props,
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd: HWND(h.hwnd.get() as _),
                    presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
                    pixelSize: D2D_SIZE_U {
                        width: size.width.max(1),
                        height: size.height.max(1),
                    },
                },
            )?;
            let canvas = target.cast()?;
            Self::from_target(&factory, canvas, Some(target))
        }
    }
    unsafe fn from_target(
        factory: &ID2D1Factory,
        target: ID2D1RenderTarget,
        hwnd: Option<ID2D1HwndRenderTarget>,
    ) -> WinResult<Self> {
        let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let font =
            |family: PCWSTR, size: f32, style: DWRITE_FONT_STYLE| -> WinResult<IDWriteTextFormat> {
                let f = write.CreateTextFormat(
                    family,
                    None,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    style,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-US"),
                )?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                Ok(f)
            };
        let ui = font(w!("Segoe UI"), 13., DWRITE_FONT_STYLE_NORMAL)?;
        let italic = font(w!("Segoe UI"), 13., DWRITE_FONT_STYLE_ITALIC)?;
        let small = font(w!("Segoe UI"), 11., DWRITE_FONT_STYLE_NORMAL)?;
        let code = font(w!("Consolas"), 14., DWRITE_FONT_STYLE_NORMAL)?;
        let space = write.CreateTextLayout(&[32], &code, 1_000_000., 1000.)?;
        code.SetIncrementalTabStop(4. * point(&space, 1).max(1.))?;
        let brush = target.CreateSolidColorBrush(&color(0xffffff), None)?;
        let icons = load_icons(factory)?;
        let app_icon = load_app_icon_bitmap(&target);
        Ok(Self {
            maps: Default::default(),
            app_icon,
            icons,
            inks: Default::default(),
            text_cache: Default::default(),
            hwnd,
            target,
            brush,
            write,
            ui,
            small,
            italic,
            code,
        })
    }
    pub fn resize(&self, w: u32, h: u32, scale: f64) {
        unsafe {
            self.target.SetDpi((scale * 96.) as _, (scale * 96.) as _);
            if let Some(target) = &self.hwnd {
                let _ = target.Resize(&D2D_SIZE_U {
                    width: w.max(1),
                    height: h.max(1),
                });
            }
        }
    }
    pub fn begin(&self) {
        unsafe {
            self.target.BeginDraw();
            self.target.Clear(Some(&color(0x191a1b)));
        }
    }
    pub fn end(&self) -> WinResult<()> {
        unsafe { self.target.EndDraw(None, None) }
    }
    pub fn fill(&self, r: Rect, c: u32) {
        unsafe {
            self.brush.SetColor(&color(c));
            self.target.FillRectangle(&r.d2d(), &self.brush);
        }
    }
    pub fn fill_rgba(&self, r: Rect, rgba: u32) {
        unsafe {
            self.brush.SetColor(&D2D1_COLOR_F {
                a: (rgba & 255) as f32 / 255.,
                ..color(rgba >> 8)
            });
            self.target.FillRectangle(&r.d2d(), &self.brush);
        }
    }
    pub fn bracket_box(&self, r: Rect) {
        self.fill_rgba(r, 0x0064001a);
        let outline = Rect::new(r.x + 0.5, r.y + 0.5, (r.w - 1.).max(0.), (r.h - 1.).max(0.));
        unsafe {
            self.brush.SetColor(&color(0x888888));
            self.target
                .DrawRectangle(&outline.d2d(), &self.brush, 1., None);
        }
    }
    pub fn minimap(
        &self,
        map: &super::minimap::Map,
        model: &crate::editor::model::TextModel,
        tokens: &super::syntax::Tokens,
    ) {
        unsafe {
            let w = map.rect.w as usize;
            let h = map.lines * 2;
            if w == 0 || h == 0 {
                return;
            }
            let key = (
                model.identity,
                model.version,
                map.generation,
                tokens.theme_version,
                tokens.cached_lines(model.identity),
                map.first,
                w,
                h,
            );
            let mut cache = self.maps.borrow_mut();
            if !cache.contains_key(&key) {
                let pixels = map.pixels(model, tokens);
                let props = D2D1_BITMAP_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    },
                    dpiX: 96.,
                    dpiY: 96.,
                };
                let Ok(bitmap) = self.target.CreateBitmap(
                    D2D_SIZE_U {
                        width: w as _,
                        height: h as _,
                    },
                    Some(pixels.as_ptr().cast()),
                    (w * 4) as _,
                    &props,
                ) else {
                    return;
                };
                if cache.len() >= 4 {
                    cache.clear()
                }
                cache.insert(key, bitmap);
            }
            let to = Rect::new(map.rect.x, map.rect.y, w as f32, h as f32).d2d();
            self.target.DrawBitmap(
                &cache[&key],
                Some(&to),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                None,
            );
        }
    }
    pub fn app_icon(&self, r: Rect) {
        let Some(bitmap) = &self.app_icon else {
            return;
        };
        unsafe {
            let to = r.d2d();
            self.target.DrawBitmap(
                bitmap,
                Some(&to),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    }
    pub fn rounded(&self, r: Rect, radius: f32, c: u32) {
        unsafe {
            self.brush.SetColor(&color(c));
            self.target.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: r.d2d(),
                    radiusX: radius,
                    radiusY: radius,
                },
                &self.brush,
            );
        }
    }
    pub fn margin_icon(&self, class: &str, x: f32, y: f32, size: f32, color: u32) {
        for token in class.split_whitespace() {
            if let Some(name) = token.strip_prefix("codicon-") {
                let icon = match name {
                    "folding-manual-collapsed" | "folding-collapsed" => "chevron-right",
                    "folding-manual-expanded" | "folding-expanded" => "chevron-down",
                    "settings-edit" => "edit",
                    other => other,
                };
                self.icon(icon, x, y, size, color);
            }
        }
    }
    pub fn icon(&self, name: &str, x: f32, y: f32, size: f32, c: u32) {
        use windows::Foundation::Numerics::Matrix3x2;
        if let Some(g) = self.icons.get(name) {
            unsafe {
                let transform = Matrix3x2 {
                    M11: size,
                    M12: 0.,
                    M21: 0.,
                    M22: size,
                    M31: x,
                    M32: y,
                };
                self.target.SetTransform(&transform);
                self.brush.SetColor(&color(c));
                self.target.FillGeometry(g, &self.brush, None);
                self.target.SetTransform(&Matrix3x2 {
                    M11: 1.,
                    M12: 0.,
                    M21: 0.,
                    M22: 1.,
                    M31: 0.,
                    M32: 0.,
                });
            }
        }
    }
    pub fn image(
        width: u32,
        height: u32,
        scale: f32,
        path: &std::path::Path,
        paint: impl FnOnce(&Renderer),
    ) -> Result<(), Box<dyn std::error::Error>> {
        unsafe {
            use windows::Win32::{Graphics::Imaging::*, System::Com::*};
            let _initialization = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let bitmap = wic.CreateBitmap(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                dpiX: scale * 96.,
                dpiY: scale * 96.,
                ..Default::default()
            };
            let target = factory.CreateWicBitmapRenderTarget(&bitmap, &props)?;
            let canvas = Self::from_target(&factory, target, None)?;
            paint(&canvas);
            canvas.end()?;
            let mut bytes = vec![0; width as usize * height as usize * 4];
            bitmap.CopyPixels(std::ptr::null(), width * 4, &mut bytes)?;
            for p in bytes.chunks_exact_mut(4) {
                p.swap(0, 2);
            }
            let mut enc = png::Encoder::new(
                std::io::BufWriter::new(std::fs::File::create(path)?),
                width,
                height,
            );
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()?.write_image_data(&bytes)?;
            Ok(())
        }
    }
    pub fn label(&self, r: Rect, text: &str, c: u32, small: bool) {
        self.text(r, text, c, if small { &self.small } else { &self.ui });
    }
    pub fn measure_ui(&self, text: &str) -> f32 {
        let units: Vec<_> = text.encode_utf16().collect();
        unsafe {
            let Ok(layout) = self.write.CreateTextLayout(&units, &self.ui, 10_000., 100.) else {
                return text.chars().count() as f32 * 7.;
            };
            let mut metrics = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut metrics).is_ok() {
                metrics.widthIncludingTrailingWhitespace.ceil()
            } else {
                text.chars().count() as f32 * 7.
            }
        }
    }
    pub fn caption_icon(&self, kind: u8, b: Rect, c: u32) {
        let cx = (b.x + b.w / 2.).floor();
        let cy = (b.y + b.h / 2.).floor();
        unsafe {
            self.brush.SetColor(&color(c));
            match kind {
                0 => {
                    // Minimize: crisp 10px horizontal rule
                    self.target.DrawLine(
                        D2D_POINT_2F {
                            x: cx - 5.,
                            y: cy + 0.5,
                        },
                        D2D_POINT_2F {
                            x: cx + 5.,
                            y: cy + 0.5,
                        },
                        &self.brush,
                        1.,
                        None,
                    );
                }
                1 => {
                    // Maximize: crisp 10x10 square
                    let sq = Rect::new(cx - 4.5, cy - 4.5, 9., 9.);
                    self.target.DrawRectangle(&sq.d2d(), &self.brush, 1., None);
                }
                2 => {
                    // Restore: overlapping 8x8 front square + back top/right edges
                    let front = Rect::new(cx - 4.5, cy - 2.5, 7., 7.);
                    self.target
                        .DrawRectangle(&front.d2d(), &self.brush, 1., None);
                    self.target.DrawLine(
                        D2D_POINT_2F {
                            x: cx - 2.5,
                            y: cy - 4.5,
                        },
                        D2D_POINT_2F {
                            x: cx + 4.5,
                            y: cy - 4.5,
                        },
                        &self.brush,
                        1.,
                        None,
                    );
                    self.target.DrawLine(
                        D2D_POINT_2F {
                            x: cx + 4.5,
                            y: cy - 4.5,
                        },
                        D2D_POINT_2F {
                            x: cx + 4.5,
                            y: cy + 2.5,
                        },
                        &self.brush,
                        1.,
                        None,
                    );
                    self.target.DrawLine(
                        D2D_POINT_2F {
                            x: cx - 2.5,
                            y: cy - 4.5,
                        },
                        D2D_POINT_2F {
                            x: cx - 2.5,
                            y: cy - 2.5,
                        },
                        &self.brush,
                        1.,
                        None,
                    );
                    self.target.DrawLine(
                        D2D_POINT_2F {
                            x: cx + 2.5,
                            y: cy + 2.5,
                        },
                        D2D_POINT_2F {
                            x: cx + 4.5,
                            y: cy + 2.5,
                        },
                        &self.brush,
                        1.,
                        None,
                    );
                }
                _ => {
                    // Close: crisp 10x10 diagonal cross
                    self.target.DrawLine(
                        D2D_POINT_2F {
                            x: cx - 4.5,
                            y: cy - 4.5,
                        },
                        D2D_POINT_2F {
                            x: cx + 4.5,
                            y: cy + 4.5,
                        },
                        &self.brush,
                        1.05,
                        None,
                    );
                    self.target.DrawLine(
                        D2D_POINT_2F {
                            x: cx + 4.5,
                            y: cy - 4.5,
                        },
                        D2D_POINT_2F {
                            x: cx - 4.5,
                            y: cy + 4.5,
                        },
                        &self.brush,
                        1.05,
                        None,
                    );
                }
            }
        }
    }
    pub fn code_glyph(&self, r: Rect, glyph: u16, rgba: u32, font: &crate::editor::font::BaseFont) {
        let Ok(format) = self.format_for(font) else {
            return;
        };
        unsafe {
            self.brush.SetColor(&D2D1_COLOR_F {
                a: (rgba & 255) as f32 / 255.,
                ..color(rgba >> 8)
            });
            self.target.DrawText(
                &[glyph],
                &format,
                &r.d2d(),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    pub fn tab_label(&self, r: Rect, text: &str, c: u32, preview: bool) {
        self.text(r, text, c, if preview { &self.italic } else { &self.ui });
    }
    fn text(&self, r: Rect, text: &str, c: u32, format: &IDWriteTextFormat) {
        unsafe {
            let value: Vec<_> = text.encode_utf16().collect();
            self.brush.SetColor(&color(c));
            self.target.DrawText(
                &value,
                format,
                &r.d2d(),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    pub fn draw_layout(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: u32) {
        unsafe {
            self.brush.SetColor(&color(c));
            self.target.DrawTextLayout(
                D2D_POINT_2F { x, y },
                l,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }
    pub fn clip(&self, r: Rect) {
        unsafe {
            self.target
                .PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
        }
    }
    pub fn pop(&self) {
        unsafe { self.target.PopAxisAlignedClip() }
    }
}
fn load_icons(
    factory: &ID2D1Factory,
) -> WinResult<std::collections::HashMap<String, ID2D1PathGeometry>> {
    unsafe {
        let paths: std::collections::HashMap<String, Vec<Vec<f32>>> =
            serde_json::from_str(include_str!("../../assets/icons.json")).expect("codicon paths");
        let mut out = std::collections::HashMap::new();
        for (name, commands) in paths {
            let g = factory.CreatePathGeometry()?;
            let sink = g.Open()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            let mut open = false;
            for cmd in commands {
                let p = |i: usize| D2D_POINT_2F {
                    x: cmd[i],
                    y: cmd[i + 1],
                };
                match cmd[0] as u8 {
                    0 => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        sink.BeginFigure(p(1), D2D1_FIGURE_BEGIN_FILLED);
                        open = true;
                    }
                    1 => sink.AddLine(p(1)),
                    2 => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: p(1),
                        point2: p(3),
                        point3: p(5),
                    }),
                    3 => sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                        point1: p(1),
                        point2: p(3),
                    }),
                    _ => {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        open = false;
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            out.insert(name, g);
        }
        Ok(out)
    }
}
pub(super) fn font_sample(l: &IDWriteTextLayout, at: u32) -> WinResult<serde_json::Value> {
    unsafe {
        let mut n = 0;
        l.GetFontFamilyNameLength(at, &mut n, None)?;
        let mut family = vec![0; n as usize + 1];
        l.GetFontFamilyName(at, &mut family, None)?;
        let mut size = 0.;
        let mut weight = DWRITE_FONT_WEIGHT_NORMAL;
        let mut style = DWRITE_FONT_STYLE_NORMAL;
        let mut underline = BOOL(0);
        let mut strike = BOOL(0);
        l.GetFontSize(at, &mut size, None)?;
        l.GetFontWeight(at, &mut weight, None)?;
        l.GetFontStyle(at, &mut style, None)?;
        l.GetUnderline(at, &mut underline, None)?;
        l.GetStrikethrough(at, &mut strike, None)?;
        let mut typography = None;
        let mut features = std::collections::BTreeMap::new();
        l.GetTypography(at, &mut typography, None)?;
        if let Some(t) = typography {
            for i in 0..t.GetFontFeatureCount() {
                let f = t.GetFontFeature(i)?;
                features.insert(
                    String::from_utf8_lossy(&f.nameTag.0.to_le_bytes()).into_owned(),
                    f.parameter,
                );
            }
        }
        let (mut leading, mut trailing, mut min) = (0., 0., 0.);
        l.cast::<IDWriteTextLayout1>()?.GetCharacterSpacing(
            at,
            &mut leading,
            &mut trailing,
            &mut min,
            None,
        )?;
        let mut axes = std::collections::BTreeMap::new();
        if let Ok(l) = l.cast::<IDWriteTextLayout4>() {
            let mut values =
                vec![DWRITE_FONT_AXIS_VALUE::default(); l.GetFontAxisValueCount(at) as usize];
            if !values.is_empty() {
                l.GetFontAxisValues(at, &mut values, None)?;
                for v in values {
                    axes.insert(
                        String::from_utf8_lossy(&v.axisTag.0.to_le_bytes()).into_owned(),
                        v.value,
                    );
                }
            }
        }
        Ok(
            serde_json::json!({"leading":leading,"trailing":trailing,"features":features,"axes":axes,"family":String::from_utf16_lossy(&family[..n as usize]),"size":size,"weight":weight.0,"style":style.0,"underline":underline.as_bool(),"strike":strike.as_bool(),"x":point(l,at as usize)}),
        )
    }
}
pub fn text_top(layout: &IDWriteTextLayout, top: f32, height: f32) -> f32 {
    let mut metrics = DWRITE_TEXT_METRICS::default();
    unsafe {
        if layout.GetMetrics(&mut metrics).is_ok() {
            return top + (height - metrics.height) * 0.5;
        }
    }
    top
}
pub fn point(l: &IDWriteTextLayout, offset: usize) -> f32 {
    unsafe {
        let (mut x, mut y, mut m) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
        let _ = l.HitTestTextPosition(offset as _, false, &mut x, &mut y, &mut m);
        x
    }
}
pub fn index(l: &IDWriteTextLayout, x: f32) -> usize {
    unsafe {
        let (mut trail, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        let _ = l.HitTestPoint(x, 5., &mut trail, &mut inside, &mut m);
        m.textPosition as usize
            + if trail.as_bool() {
                m.length as usize
            } else {
                0
            }
    }
}

unsafe fn load_app_icon_bitmap(target: &ID2D1RenderTarget) -> Option<ID2D1Bitmap> {
    let mut decoder = png::Decoder::new(include_bytes!("../../assets/app-icon-64.png").as_slice());
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let bytes = &buf[..info.buffer_size()];
    let mut bgra = Vec::with_capacity((info.width * info.height * 4) as usize);
    match info.color_type {
        png::ColorType::Rgba => {
            for px in bytes.chunks_exact(4) {
                let a = px[3] as u16;
                bgra.push(((px[2] as u16 * a + 127) / 255) as u8);
                bgra.push(((px[1] as u16 * a + 127) / 255) as u8);
                bgra.push(((px[0] as u16 * a + 127) / 255) as u8);
                bgra.push(px[3]);
            }
        }
        png::ColorType::Rgb => {
            for px in bytes.chunks_exact(3) {
                bgra.extend_from_slice(&[px[2], px[1], px[0], 255]);
            }
        }
        _ => return None,
    }
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.,
        dpiY: 96.,
    };
    target
        .CreateBitmap(
            D2D_SIZE_U {
                width: info.width,
                height: info.height,
            },
            Some(bgra.as_ptr().cast()),
            info.width * 4,
            &props,
        )
        .ok()
}
