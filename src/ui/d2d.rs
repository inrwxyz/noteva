use crate::ui::state::Rect;
use crate::ui::theme::{extract_dominant_color, Rgba};

#[derive(Debug, Clone, Copy)]
pub struct TextStyle {
    pub bold: bool,
    pub align: TextAlign,
    pub vcenter: bool,
}

impl TextStyle {
    pub const fn new(bold: bool, align: TextAlign, vcenter: bool) -> Self {
        Self { bold, align, vcenter }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FontSpec {
    pub bold: bool,
    pub italic: bool,
    pub wrap: bool,
    pub align: TextAlign,
    pub vcenter: bool,
}

impl FontSpec {
    pub const fn new(bold: bool, italic: bool, wrap: bool, align: TextAlign, vcenter: bool) -> Self {
        Self { bold, italic, wrap, align, vcenter }
    }
}
use std::collections::HashMap;
use windows::core::HSTRING;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES,
    D2D1_BRUSH_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
    D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_READING_DIRECTION_LEFT_TO_RIGHT,
    DWRITE_READING_DIRECTION_RIGHT_TO_LEFT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    GUID_WICPixelFormat32bppPBGRA, IWICBitmap, IWICImagingFactory, WICBitmapCacheOnLoad,
    WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

fn wide_starts_rtl(wide: &[u16]) -> bool {
    for &u in wide {
        if u > 0x007F {
            return matches!(u, 0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF);
        }
        if (u as u8).is_ascii_alphabetic() {
            return false;
        }
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct FormatKey {
    family: &'static str,
    size_px_x10: u32,
    bold: bool,
    italic: bool,
    wrap: bool,
    align: u8,
    vcenter: bool,
}

pub struct D2d {
    _d2d_factory: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    wic: IWICImagingFactory,
    pub rt: ID2D1RenderTarget,
    hwnd_rt: Option<ID2D1HwndRenderTarget>,
    offscreen_bmp: Option<IWICBitmap>,
    pub brush: ID2D1SolidColorBrush,
    formats: HashMap<FormatKey, IDWriteTextFormat>,
    pub font_family: &'static str,
}

impl D2d {
    pub fn new(hwnd: HWND, w: u32, h: u32) -> Result<Self, String> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory: {e}"))?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory: {e}"))?;
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("WIC factory: {e}"))?;

            let rt_props = D2D1_RENDER_TARGET_PROPERTIES::default();
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U {
                    width: w.max(1),
                    height: h.max(1),
                },
                ..Default::default()
            };
            let hwnd_rt = d2d_factory
                .CreateHwndRenderTarget(&rt_props, &hwnd_props)
                .map_err(|e| format!("CreateHwndRenderTarget: {e}"))?;
            let rt: ID2D1RenderTarget = hwnd_rt.clone().into();
            let brush = rt
                .CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)
                .map_err(|e| format!("CreateSolidColorBrush: {e}"))?;

            Ok(Self {
                _d2d_factory: d2d_factory,
                dwrite,
                wic,
                rt,
                hwnd_rt: Some(hwnd_rt),
                offscreen_bmp: None,
                brush,
                formats: HashMap::new(),
                font_family: "Georgia",
            })
        }
    }

    /// Creates a software-rendered offscreen WIC render target for deterministic UI captures.
    pub fn new_offscreen(w: u32, h: u32) -> Result<Self, String> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory: {e}"))?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory: {e}"))?;
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("WIC factory: {e}"))?;
            let bmp = wic
                .CreateBitmap(w.max(1), h.max(1), &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)
                .map_err(|e| format!("WIC CreateBitmap: {e}"))?;
            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = d2d_factory
                .CreateWicBitmapRenderTarget(&bmp, &rt_props)
                .map_err(|e| format!("CreateWicBitmapRenderTarget: {e}"))?;
            let brush = rt
                .CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)
                .map_err(|e| format!("CreateSolidColorBrush: {e}"))?;
            Ok(Self {
                _d2d_factory: d2d_factory,
                dwrite,
                wic,
                rt,
                hwnd_rt: None,
                offscreen_bmp: Some(bmp),
                brush,
                formats: HashMap::new(),
                font_family: "Georgia",
            })
        }
    }

    pub fn read_offscreen_bgra(&self) -> Result<(u32, u32, Vec<u8>), String> {
        let bmp = self.offscreen_bmp.as_ref().ok_or("Not an offscreen render target")?;
        unsafe {
            let mut w = 0u32;
            let mut h = 0u32;
            bmp.GetSize(&mut w, &mut h).map_err(|e| format!("GetSize: {e}"))?;
            let stride = w * 4;
            let mut pixels = vec![0u8; (stride * h) as usize];
            bmp.CopyPixels(std::ptr::null(), stride, &mut pixels)
                .map_err(|e| format!("CopyPixels: {e}"))?;
            Ok((w, h, pixels))
        }
    }

    pub fn write_bgra_png(&self, path: &std::path::Path, w: u32, h: u32, bgra: &[u8]) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        unsafe {
            let stream = self.wic.CreateStream().map_err(|e| format!("CreateStream: {e}"))?;
            let wide = HSTRING::from(path.to_string_lossy().as_ref());
            stream
                .InitializeFromFilename(&wide, GENERIC_WRITE.0)
                .map_err(|e| format!("InitializeFromFilename: {e}"))?;
            let encoder = self
                .wic
                .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
                .map_err(|e| format!("CreateEncoder: {e}"))?;
            encoder
                .Initialize(&stream, WICBitmapEncoderNoCache)
                .map_err(|e| format!("encoder.Initialize: {e}"))?;
            let mut frame = None;
            encoder
                .CreateNewFrame(&mut frame, std::ptr::null_mut())
                .map_err(|e| format!("CreateNewFrame: {e}"))?;
            let frame = frame.ok_or("Missing PNG frame")?;
            frame.Initialize(None).map_err(|e| format!("frame.Initialize: {e}"))?;
            frame.SetSize(w, h).map_err(|e| format!("frame.SetSize: {e}"))?;
            let mut fmt = GUID_WICPixelFormat32bppBGRA;
            frame.SetPixelFormat(&mut fmt).map_err(|e| format!("frame.SetPixelFormat: {e}"))?;
            frame
                .WritePixels(h, w * 4, bgra)
                .map_err(|e| format!("frame.WritePixels: {e}"))?;
            frame.Commit().map_err(|e| format!("frame.Commit: {e}"))?;
            encoder.Commit().map_err(|e| format!("encoder.Commit: {e}"))?;
            Ok(())
        }
    }

    pub fn save_offscreen_png(&self, path: &std::path::Path) -> Result<(u32, u32, Vec<u8>), String> {
        let (w, h, pixels) = self.read_offscreen_bgra()?;
        self.write_bgra_png(path, w, h, &pixels)?;
        Ok((w, h, pixels))
    }

    pub fn set_font_family(&mut self, name: &str) {
        let chosen = match name {
            "Palatino Linotype" => "Palatino Linotype",
            "Garamond" => "Garamond",
            "Times New Roman" => "Times New Roman",
            "Segoe UI" => "Segoe UI",
            "Bahnschrift" => "Bahnschrift",
            "Calibri" => "Calibri",
            "Verdana" => "Verdana",
            "Trebuchet MS" => "Trebuchet MS",
            "Segoe Print" => "Segoe Print",
            "Cascadia Mono" => "Cascadia Mono",
            "Consolas" => "Consolas",
            "Arial" => "Arial",
            _ => "Georgia",
        };
        if chosen != self.font_family {
            self.font_family = chosen;
            self.formats.clear();
        }
    }

    pub fn set_scale(&self, scale: f32) {
        let s = scale.clamp(0.85, 1.35);
        let m = Matrix3x2 {
            M11: s,
            M12: 0.0,
            M21: 0.0,
            M22: s,
            M31: 0.0,
            M32: 0.0,
        };
        unsafe {
            self.rt.SetTransform(&m);
        }
    }

    pub fn resize(&self, w: u32, h: u32) {
        if let Some(ref hrt) = self.hwnd_rt {
            unsafe {
                let _ = hrt.Resize(&D2D_SIZE_U {
                    width: w.max(1),
                    height: h.max(1),
                });
            }
        }
    }

    pub fn begin(&self, clear: Rgba) {
        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&clear.d2d()));
        }
    }

    pub fn end(&self) -> bool {
        unsafe { self.rt.EndDraw(None, None).is_ok() }
    }

    pub fn fill_rect(&self, x: f32, y: f32, w: f32, h: f32, col: Rgba) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.FillRectangle(
                &D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                &self.brush,
            );
        }
    }

    pub fn stroke_rect(&self, x: f32, y: f32, w: f32, h: f32, col: Rgba, sw: f32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&col.d2d());
            let o = sw * 0.5;
            self.rt.DrawRectangle(
                &D2D_RECT_F {
                    left: x + o,
                    top: y + o,
                    right: x + w - o,
                    bottom: y + h - o,
                },
                &self.brush,
                sw,
                None,
            );
        }
    }

    pub fn fill_rounded(&self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Rgba) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x,
                        top: y,
                        right: x + w,
                        bottom: y + h,
                    },
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
            );
        }
    }

    pub fn stroke_rounded(&self, rect: Rect, r: f32, col: Rgba, sw: f32) {
        let Rect { x, y, w, h } = rect;
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&col.d2d());
            let o = sw * 0.5;
            self.rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x + o,
                        top: y + o,
                        right: x + w - o,
                        bottom: y + h - o,
                    },
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
                sw,
                None,
            );
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, r: f32, col: Rgba) {
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
            );
        }
    }

    pub fn stroke_circle(&self, cx: f32, cy: f32, r: f32, col: Rgba, sw: f32) {
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
                sw,
                None,
            );
        }
    }

    pub fn stroke_arc(
        &self,
        center: (f32, f32),
        r: f32,
        start_deg: f32,
        sweep_deg: f32,
        col: Rgba,
        sw: f32,
    ) {
        let (cx, cy) = center;
        unsafe {
            let Ok(geo) = self._d2d_factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geo.Open() else {
                return;
            };
            let a0 = start_deg.to_radians();
            let a1 = (start_deg + sweep_deg).to_radians();
            sink.BeginFigure(
                D2D_POINT_2F { x: cx + r * a0.cos(), y: cy + r * a0.sin() },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: cx + r * a1.cos(), y: cy + r * a1.sin() },
                size: D2D_SIZE_F { width: r, height: r },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if sweep_deg.abs() > 180.0 {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_ok() {
                self.brush.SetColor(&col.d2d());
                self.rt.DrawGeometry(&geo, &self.brush, sw, None);
            }
        }
    }

    pub fn fill_linear_gradient(
        &self,
        rect: Rect,
        c0: Rgba,
        c1: Rgba,
        diag: bool,
    ) {
        let Rect { x, y, w, h } = rect;
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: c0.d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: c1.d2d() },
            ];
            let Ok(coll) = self
                .rt
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            else {
                return;
            };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F { x, y },
                endPoint: D2D_POINT_2F {
                    x: if diag { x + w } else { x },
                    y: y + h,
                },
            };
            let bp = D2D1_BRUSH_PROPERTIES {
                opacity: 1.0,
                transform: Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() },
            };
            let Ok(brush) = self.rt.CreateLinearGradientBrush(&props, Some(&bp), &coll) else {
                return;
            };
            self.rt.FillRectangle(
                &D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h },
                &brush,
            );
        }
    }

    pub fn fill_vertical_gradient_stops(&self, x: f32, y: f32, w: f32, h: f32, stops: &[(f32, Rgba)]) {
        if w <= 0.0 || h <= 0.0 || stops.len() < 2 {
            return;
        }
        unsafe {
            let d2d_stops: Vec<D2D1_GRADIENT_STOP> = stops
                .iter()
                .map(|(pos, col)| D2D1_GRADIENT_STOP {
                    position: pos.clamp(0.0, 1.0),
                    color: col.d2d(),
                })
                .collect();
            let Ok(coll) = self
                .rt
                .CreateGradientStopCollection(&d2d_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            else {
                return;
            };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F { x, y },
                endPoint: D2D_POINT_2F { x, y: y + h },
            };
            let bp = D2D1_BRUSH_PROPERTIES {
                opacity: 1.0,
                transform: Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() },
            };
            let Ok(brush) = self.rt.CreateLinearGradientBrush(&props, Some(&bp), &coll) else {
                return;
            };
            self.rt.FillRectangle(
                &D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h },
                &brush,
            );
        }
    }

    pub fn fill_radial_glow(&self, center: (f32, f32), radii: (f32, f32), inner: Rgba, rect: Rect) {
        let (cx, cy) = center;
        let (rx, ry) = radii;
        let Rect { x, y, w, h } = rect;
        unsafe {
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: inner.d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: inner.with_alpha(0.0).d2d() },
            ];
            let Ok(coll) = self
                .rt
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            else {
                return;
            };
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F { x: cx, y: cy },
                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                radiusX: rx.max(1.0),
                radiusY: ry.max(1.0),
            };
            let bp = D2D1_BRUSH_PROPERTIES {
                opacity: 1.0,
                transform: Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() },
            };
            let Ok(brush) = self.rt.CreateRadialGradientBrush(&props, Some(&bp), &coll) else {
                return;
            };
            self.rt.FillRectangle(
                &D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h },
                &brush,
            );
        }
    }

    pub fn draw_line(&self, x0: f32, y0: f32, x1: f32, y1: f32, col: Rgba, sw: f32) {
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.DrawLine(
                D2D_POINT_2F { x: x0, y: y0 },
                D2D_POINT_2F { x: x1, y: y1 },
                &self.brush,
                sw,
                None,
            );
        }
    }

    pub fn push_clip(&self, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            self.rt.PushAxisAlignedClip(
                &D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
    }

    pub fn pop_clip(&self) {
        unsafe {
            self.rt.PopAxisAlignedClip();
        }
    }

    pub fn format_with_family(
        &mut self,
        family: &'static str,
        size: f32,
        spec: FontSpec,
    ) -> Option<IDWriteTextFormat> {
        let FontSpec { bold, italic, wrap, align, vcenter } = spec;
        let key = FormatKey {
            family,
            size_px_x10: (size * 10.0).round() as u32,
            bold,
            italic,
            wrap,
            align: match align {
                TextAlign::Left => 0,
                TextAlign::Center => 1,
                TextAlign::Right => 2,
            },
            vcenter,
        };
        if let Some(f) = self.formats.get(&key) {
            return Some(f.clone());
        }
        unsafe {
            let fam = HSTRING::from(family);
            let loc = HSTRING::from("en-us");
            let fmt = self
                .dwrite
                .CreateTextFormat(
                    &fam,
                    None,
                    if bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL },
                    if italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL },
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    &loc,
                )
                .ok()?;
            let _ = fmt.SetReadingDirection(DWRITE_READING_DIRECTION_LEFT_TO_RIGHT);
            let _ = fmt.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            let _ = fmt.SetTextAlignment(match align {
                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = fmt.SetParagraphAlignment(if vcenter {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            });
            if !wrap {
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                if let Ok(ellipsis) = self.dwrite.CreateEllipsisTrimmingSign(&fmt) {
                    let _ = fmt.SetTrimming(&trim, &ellipsis);
                }
            }
            self.formats.insert(key, fmt.clone());
            Some(fmt)
        }
    }

    pub fn draw_text(
        &mut self,
        text: &str,
        rect: Rect,
        size: f32,
        col: Rgba,
        style: TextStyle,
    ) {
        let Rect { x, y, w, h } = rect;
        let TextStyle { bold, align, vcenter } = style;
        if w <= 1.0 || h <= 1.0 || text.is_empty() {
            return;
        }
        let fam = self.font_family;
        let Some(fmt) = self.format_with_family(fam, size, FontSpec::new(bold, false, false, align, vcenter)) else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.DrawText(
                &wide,
                &fmt,
                &D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h },
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    pub fn draw_ui_text(
        &mut self,
        text: &str,
        rect: Rect,
        size: f32,
        col: Rgba,
        style: TextStyle,
    ) {
        let Rect { x, y, w, h } = rect;
        let TextStyle { bold, align, vcenter } = style;
        if w <= 1.0 || h <= 1.0 || text.is_empty() {
            return;
        }
        let Some(fmt) = self.format_with_family("Segoe UI", size, FontSpec::new(bold, false, false, align, vcenter)) else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.DrawText(
                &wide,
                &fmt,
                &D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h },
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    pub fn create_layout(
        &mut self,
        wide: &[u16],
        max_w: f32,
        max_h: f32,
        size: f32,
        bold: bool,
        italic: bool,
    ) -> Option<IDWriteTextLayout> {
        let rtl = wide_starts_rtl(wide);
        self.create_layout_dir(wide, (max_w, max_h), size, (bold, italic, rtl))
    }

    pub fn create_layout_dir(
        &mut self,
        wide: &[u16],
        max_size: (f32, f32),
        size: f32,
        flags: (bool, bool, bool),
    ) -> Option<IDWriteTextLayout> {
        let (max_w, max_h) = max_size;
        let (bold, italic, rtl) = flags;
        let fam = self.font_family;
        let fmt = self.format_with_family(fam, size, FontSpec::new(bold, italic, true, TextAlign::Left, false))?;
        unsafe {
            let layout = self
                .dwrite
                .CreateTextLayout(wide, &fmt, max_w.max(10.0), max_h.max(10.0))
                .ok()?;
            if rtl {
                let _ = layout.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT);
                let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
            }
            Some(layout)
        }
    }

    pub fn draw_squiggly_underline(&self, x: f32, y: f32, w: f32, col: Rgba) {
        if w < 2.0 {
            return;
        }
        let step = 3.0_f32;
        let amp = 1.4_f32;
        let mut px = x;
        let mut up = true;
        while px < x + w {
            let nx = (px + step).min(x + w);
            let y0 = if up { y } else { y + amp };
            let y1 = if up { y + amp } else { y };
            self.draw_line(px, y0, nx, y1, col, 1.0);
            px = nx;
            up = !up;
        }
    }

    pub fn draw_lock_icon(&self, cx: f32, cy: f32, locked: bool, col: Rgba) {
        // Minimal padlock body + closed/open shackle
        self.fill_rounded(cx - 4.0, cy - 1.0, 8.0, 6.0, 1.0, col);
        if locked {
            self.stroke_arc((cx, cy - 1.5), 2.7, 180.0, 180.0, col, 1.25);
        } else {
            self.stroke_arc((cx + 1.5, cy - 2.2), 2.7, 180.0, 160.0, col, 1.25);
        }
    }

    pub fn draw_dots_icon(&self, cx: f32, cy: f32, col: Rgba) {
        self.fill_circle(cx, cy - 4.0, 1.15, col);
        self.fill_circle(cx, cy, 1.15, col);
        self.fill_circle(cx, cy + 4.0, 1.15, col);
    }

    pub fn draw_eye_icon(&self, cx: f32, cy: f32, visible: bool, col: Rgba) {
        // Minimal symmetric eye contour drawn from two opposing arcs.
        self.stroke_arc((cx, cy + 4.2), 8.2, 222.0, 96.0, col, 1.25);
        self.stroke_arc((cx, cy - 4.2), 8.2, 42.0, 96.0, col, 1.25);
        if visible {
            self.fill_circle(cx, cy, 2.0, col);
        } else {
            self.stroke_circle(cx, cy, 1.8, col.with_alpha(0.6), 1.0);
            self.draw_line(cx - 5.5, cy + 4.5, cx + 5.5, cy - 4.5, col, 1.3);
        }
    }

    pub fn draw_layout(&self, layout: &IDWriteTextLayout, x: f32, y: f32, col: Rgba) {
        unsafe {
            self.brush.SetColor(&col.d2d());
            self.rt.DrawTextLayout(
                D2D_POINT_2F { x, y },
                layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }

    pub fn decode_bitmap(&self, bytes: &[u8], max_w: u32, max_h: u32) -> Option<ID2D1Bitmap> {
        if bytes.is_empty() {
            return None;
        }
        unsafe {
            let stream = self.wic.CreateStream().ok()?;
            stream.InitializeFromMemory(bytes).ok()?;
            let decoder = self
                .wic
                .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let mut iw = 0u32;
            let mut ih = 0u32;
            frame.GetSize(&mut iw, &mut ih).ok()?;
            if iw == 0 || ih == 0 {
                return None;
            }
            let scale = (max_w as f32 / iw as f32).min(max_h as f32 / ih as f32).min(1.0);
            let tw = ((iw as f32 * scale).round() as u32).max(1);
            let th = ((ih as f32 * scale).round() as u32).max(1);
            let scaler = self.wic.CreateBitmapScaler().ok()?;
            scaler.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant).ok()?;
            let conv = self.wic.CreateFormatConverter().ok()?;
            conv.Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
            let stride = tw * 4;
            let mut pixels = vec![0u8; (stride * th) as usize];
            conv.CopyPixels(std::ptr::null(), stride, &mut pixels).ok()?;
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            self.rt
                .CreateBitmap(D2D_SIZE_U { width: tw, height: th }, Some(pixels.as_ptr() as *const _), stride, &props)
                .ok()
        }
    }

    pub fn decode_ambient_and_palette(&self, bytes: &[u8]) -> Option<(ID2D1Bitmap, Rgba)> {
        if bytes.is_empty() {
            return None;
        }
        unsafe {
            let stream = self.wic.CreateStream().ok()?;
            stream.InitializeFromMemory(bytes).ok()?;
            let decoder = self
                .wic
                .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let (tw, th) = (18u32, 18u32);
            let scaler = self.wic.CreateBitmapScaler().ok()?;
            scaler.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant).ok()?;
            let conv = self.wic.CreateFormatConverter().ok()?;
            conv.Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
            let stride = tw * 4;
            let mut pixels = vec![0u8; (stride * th) as usize];
            conv.CopyPixels(std::ptr::null(), stride, &mut pixels).ok()?;
            let palette = extract_dominant_color(&pixels);
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let bmp = self
                .rt
                .CreateBitmap(D2D_SIZE_U { width: tw, height: th }, Some(pixels.as_ptr() as *const _), stride, &props)
                .ok()?;
            Some((bmp, palette))
        }
    }

    pub fn draw_bitmap(&self, bmp: &ID2D1Bitmap, x: f32, y: f32, w: f32, h: f32, opacity: f32) {
        unsafe {
            self.rt.DrawBitmap(
                bmp,
                Some(&D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }),
                opacity.clamp(0.0, 1.0),
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    }
}
