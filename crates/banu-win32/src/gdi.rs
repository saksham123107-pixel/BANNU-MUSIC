//! Just enough GDI to draw a real music app: a memory back buffer (no flicker),
//! rounded rectangles, gradients, clipped text and circles. All system DLLs.

#![allow(non_snake_case, non_camel_case_types)]

pub type HDC = isize;
pub type HBITMAP = isize;
pub type HBRUSH = isize;
pub type HPEN = isize;
pub type HFONT = isize;
pub type HRGN = isize;
pub type HGDIOBJ = isize;
pub type HWND = isize;
pub type COLORREF = u32;

pub const TRANSPARENT: i32 = 1;
pub const PS_SOLID: i32 = 0;
pub const DEFAULT_CHARSET: u32 = 1;
pub const FW_NORMAL: i32 = 400;
pub const FW_SEMIBOLD: i32 = 600;
pub const FW_BOLD: i32 = 700;
pub const FW_BLACK: i32 = 900;
pub const DT_LEFT: u32 = 0x0000;
pub const DT_CENTER: u32 = 0x0001;
pub const DT_RIGHT: u32 = 0x0002;
pub const DT_VCENTER: u32 = 0x0004;
pub const DT_SINGLELINE: u32 = 0x0020;
pub const DT_END_ELLIPSIS: u32 = 0x8000;
pub const DT_NOPREFIX: u32 = 0x0800;
pub const SRCCOPY: u32 = 0x00CC_0020;
pub const PS_ENDCAP_ROUND: i32 = 0x0000_0000;
pub const PS_GEOMETRIC: i32 = 0x0001_0000;
pub const PS_SOLIDPEN: i32 = 0;
pub const NULL_BRUSH: i32 = 5;
pub const UNIT_PIXEL: i32 = 0;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BITMAPINFOHEADER {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_ppm: i32,
    y_ppm: i32,
    clr_used: u32,
    clr_important: u32,
}

#[cfg(windows)]
#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn CreateCompatibleBitmap(hdc: HDC, w: i32, h: i32) -> HBITMAP;
    pub fn SelectObject(hdc: HDC, obj: HGDIOBJ) -> HGDIOBJ;
    pub fn DeleteObject(obj: HGDIOBJ) -> i32;
    pub fn DeleteDC(hdc: HDC) -> i32;
    pub fn BitBlt(dst: HDC, x: i32, y: i32, w: i32, h: i32, src: HDC, sx: i32, sy: i32, rop: u32) -> i32;
    pub fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
    pub fn CreatePen(style: i32, width: i32, color: COLORREF) -> HPEN;
    pub fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> HFONT;
    pub fn SetTextColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub fn DrawTextW(hdc: HDC, text: *const u16, len: i32, rect: *mut RECT, flags: u32) -> i32;
    pub fn RoundRect(hdc: HDC, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> i32;
    pub fn Ellipse(hdc: HDC, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub fn Rectangle(hdc: HDC, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub fn Polygon(hdc: HDC, pts: *const POINT, count: i32) -> i32;
    pub fn GetTextExtentPoint32W(hdc: HDC, s: *const u16, len: i32, size: *mut crate::gdi::SIZE) -> i32;
    pub fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> HRGN;
    pub fn SelectClipRgn(hdc: HDC, rgn: HRGN) -> i32;
    pub fn GdiFlush() -> i32;
    pub fn GetDC(hwnd: HWND) -> HDC;
    pub fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
    pub fn GetDIBits(
        hdc: HDC,
        bmp: HBITMAP,
        start: u32,
        lines: u32,
        bits: *mut u8,
        info: *mut BITMAPINFOHEADER,
        usage: u32,
    ) -> i32;
}

pub const BI_RGB: u32 = 0;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SIZE {
    pub cx: i32,
    pub cy: i32,
}

pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (b as u32) << 16 | (g as u32) << 8 | r as u32
}

pub fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)).round() as u8
}

/// A double-buffered drawing surface: draw into memory, blit once, no flicker.
#[cfg(windows)]
pub struct Canvas {
    pub hdc: HDC,
    mem: HDC,
    bmp: HBITMAP,
    old_bmp: HGDIOBJ,
    pub width: i32,
    pub height: i32,
}

#[cfg(windows)]
impl Canvas {
    pub fn new(hdc: HDC, width: i32, height: i32) -> Canvas {
        let mem = unsafe { CreateCompatibleDC(hdc) };
        let bmp = unsafe { CreateCompatibleBitmap(hdc, width.max(1), height.max(1)) };
        let old_bmp = unsafe { SelectObject(mem, bmp) };
        Canvas { hdc, mem, bmp, old_bmp, width, height }
    }

    /// Resize the back buffer (called when the window changes size).
    pub fn resize(&mut self, width: i32, height: i32) {
        if width == self.width && height == self.height {
            return;
        }
        unsafe {
            SelectObject(self.mem, self.old_bmp);
            DeleteObject(self.bmp);
            DeleteDC(self.mem);
        }
        let mem = unsafe { CreateCompatibleDC(self.hdc) };
        let bmp = unsafe { CreateCompatibleBitmap(self.hdc, width.max(1), height.max(1)) };
        let old_bmp = unsafe { SelectObject(mem, bmp) };
        self.mem = mem;
        self.bmp = bmp;
        self.old_bmp = old_bmp;
        self.width = width;
        self.height = height;
    }

    pub fn present(&self) {
        unsafe {
            BitBlt(
                self.hdc,
                0,
                0,
                self.width,
                self.height,
                self.mem,
                0,
                0,
                SRCCOPY,
            );
        }
    }

    pub fn fill(&self, color: COLORREF) {
        self.rect(0, 0, self.width, self.height, color);
    }

    pub fn rect(&self, l: i32, t: i32, r: i32, b: i32, color: COLORREF) {
        unsafe {
            let brush = CreateSolidBrush(color);
            let old = SelectObject(self.mem, brush);
            Rectangle(self.mem, l, t, r, b);
            SelectObject(self.mem, old);
            DeleteObject(brush);
        }
    }

    pub fn round_rect(&self, l: i32, t: i32, r: i32, b: i32, radius: i32, color: COLORREF) {
        unsafe {
            let brush = CreateSolidBrush(color);
            let old = SelectObject(self.mem, brush);
            let pen = CreatePen(PS_SOLID, 0, color);
            let old_pen = SelectObject(self.mem, pen);
            RoundRect(self.mem, l, t, r, b, radius * 2, radius * 2);
            SelectObject(self.mem, old_pen);
            SelectObject(self.mem, old);
            DeleteObject(brush);
            DeleteObject(pen);
        }
    }

    /// Rounded rect filled with a vertical gradient (the app's signature look).
    pub fn round_rect_gradient(
        &self,
        l: i32,
        t: i32,
        r: i32,
        b: i32,
        radius: i32,
        top: COLORREF,
        bottom: COLORREF,
    ) {
        let h = (b - t).max(1);
        // Clip to the rounded shape, then paint horizontal 1px bands.
        unsafe {
            let rgn = CreateRoundRectRgn(l, t, r + 1, b + 1, radius * 2, radius * 2);
            SelectClipRgn(self.mem, rgn);
            for y in 0..h {
                let f = y as f32 / h as f32;
                let c = rgb(
                    lerp(ch_ref(top, 0), ch_ref(bottom, 0), f),
                    lerp(ch_ref(top, 1), ch_ref(bottom, 1), f),
                    lerp(ch_ref(top, 2), ch_ref(bottom, 2), f),
                );
                self.rect(l, t + y, r, t + y + 1, c);
            }
            SelectClipRgn(self.mem, 0);
            DeleteObject(rgn);
        }
    }

    pub fn circle(&self, cx: i32, cy: i32, radius: i32, color: COLORREF) {
        unsafe {
            let brush = CreateSolidBrush(color);
            let old = SelectObject(self.mem, brush);
            let pen = CreatePen(PS_SOLID, 0, color);
            let old_pen = SelectObject(self.mem, pen);
            Ellipse(self.mem, cx - radius, cy - radius, cx + radius, cy + radius);
            SelectObject(self.mem, old_pen);
            SelectObject(self.mem, old);
            DeleteObject(brush);
            DeleteObject(pen);
        }
    }

    /// A filled triangle — the play button, without needing an icon font.
    pub fn triangle(&self, p1: POINT, p2: POINT, p3: POINT, color: COLORREF) {
        unsafe {
            let brush = CreateSolidBrush(color);
            let old = SelectObject(self.mem, brush);
            let pen = CreatePen(PS_SOLID, 0, color);
            let old_pen = SelectObject(self.mem, pen);
            let pts = [p1, p2, p3];
            Polygon(self.mem, pts.as_ptr(), 3);
            SelectObject(self.mem, old_pen);
            SelectObject(self.mem, old);
            DeleteObject(brush);
            DeleteObject(pen);
        }
    }

    pub fn bars(&self, x: i32, y: i32, w: i32, h: i32, color: COLORREF) {
        // "paused" glyph: two vertical bars
        let bar = (w / 3).max(2);
        self.round_rect(x, y, x + bar, y + h, 1, color);
        self.round_rect(x + w - bar, y, x + w, y + h, 1, color);
    }

    pub fn font(&self, size: i32, weight: i32) -> HFONT {
        let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        unsafe {
            CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                5,
                2,
                5,
                0,
                face.as_ptr(),
            )
        }
    }

    /// Draw single-line text with ellipsis, vertically centred in the box.
    pub fn text(
        &self,
        text: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        size: i32,
        weight: i32,
        color: COLORREF,
        align: u32,
    ) {
        let font = self.font(size, weight);
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        let mut rect = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        unsafe {
            let old = SelectObject(self.mem, font);
            SetBkMode(self.mem, TRANSPARENT);
            SetTextColor(self.mem, color);
            DrawTextW(
                self.mem,
                utf16.as_mut_ptr(),
                utf16.len() as i32,
                &mut rect,
                align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(self.mem, old);
            DeleteObject(font);
        }
    }

    pub fn text_width(&self, text: &str, size: i32, weight: i32) -> i32 {
        let font = self.font(size, weight);
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let mut size_out = SIZE::default();
        unsafe {
            let old = SelectObject(self.mem, font);
            GetTextExtentPoint32W(self.mem, utf16.as_ptr(), utf16.len() as i32, &mut size_out);
            SelectObject(self.mem, old);
            DeleteObject(font);
        }
        size_out.cx
    }
}

#[cfg(windows)]
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.mem, self.old_bmp);
            DeleteObject(self.bmp);
            DeleteDC(self.mem);
        }
    }
}

/// Headless canvas: the same painting API, recording calls instead of rasterising.
///
/// CI has no display, so `banu --selftest` paints a whole frame through this and
/// checks what came out. Every method mirrors the Windows implementation, so the
/// self-test exercises the real layout code.
#[derive(Clone, Copy, Debug, Default)]
pub struct Op {
    pub kind: u8,
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
    pub color: COLORREF,
    /// Second stop for gradients (the Windows canvas blends two colours).
    pub color2: COLORREF,
}

pub const OP_FILL: u8 = 1;
pub const OP_RECT: u8 = 2;
pub const OP_ROUND: u8 = 3;
pub const OP_GRAD: u8 = 4;
pub const OP_CIRCLE: u8 = 5;
pub const OP_TRI: u8 = 6;
pub const OP_TEXT: u8 = 7;

pub struct Recorder {
    pub width: i32,
    pub height: i32,
    /// Recorded drawing calls.
    pub ops: Vec<Op>,
    /// Recorded strings, in draw order.
    pub texts: Vec<String>,
    /// A per-pixel "paint here" mask at 1/8 scale: proves the frame is covered.
    pub coverage: Vec<u8>,
}

impl Recorder {
    pub fn new(width: i32, height: i32) -> Recorder {
        let (w, h) = (width.max(1), height.max(1));
        let cells = (w / 8 + 1) as usize * (h / 8 + 1) as usize;
        Recorder {
            width: w,
            height: h,
            ops: Vec::with_capacity(4096),
            texts: Vec::with_capacity(1024),
            coverage: vec![0u8; cells],
        }
    }

    pub fn resize(&mut self, width: i32, height: i32) { *self = Recorder::new(width, height); }

    pub fn present(&self) {}

    fn mark(&mut self, l: i32, t: i32, r: i32, b: i32) {
        let cw = (self.width / 8 + 1) as usize;
        let ch = (self.height / 8 + 1) as usize;
        let x0 = (l.max(0) / 8) as usize;
        let x1 = ((r.max(0)) / 8) as usize;
        let y0 = (t.max(0) / 8) as usize;
        let y1 = ((b.max(0)) / 8) as usize;
        for y in y0..=y1.min(ch - 1) {
            for x in x0..=x1.min(cw - 1) {
                self.coverage[y * cw + x] = 1;
            }
        }
    }

    fn push(&mut self, kind: u8, l: i32, t: i32, r: i32, b: i32, color: COLORREF) {
        self.ops.push(Op { kind, l, t, r, b, color, color2: color });
        self.mark(l, t, r, b);
    }

    pub fn fill(&mut self, color: COLORREF) {
        let (w, h) = (self.width, self.height);
        self.rect(0, 0, w, h, color);
    }

    pub fn rect(&mut self, l: i32, t: i32, r: i32, b: i32, color: COLORREF) {
        self.push(OP_RECT, l, t, r, b, color);
    }

    pub fn round_rect(&mut self, l: i32, t: i32, r: i32, b: i32, _radius: i32, color: COLORREF) {
        self.push(OP_ROUND, l, t, r, b, color);
    }

    pub fn round_rect_gradient(
        &mut self,
        l: i32,
        t: i32,
        r: i32,
        b: i32,
        _radius: i32,
        top: COLORREF,
        bottom: COLORREF,
    ) {
        self.push(OP_GRAD, l, t, r, b, top);
        let last = self.ops.len() - 1;
        self.ops[last].color2 = bottom;
    }

    pub fn circle(&mut self, cx: i32, cy: i32, radius: i32, color: COLORREF) {
        self.push(OP_CIRCLE, cx - radius, cy - radius, cx + radius, cy + radius, color);
    }

    pub fn triangle(&mut self, p1: POINT, p2: POINT, p3: POINT, color: COLORREF) {
        let l = p1.x.min(p2.x).min(p3.x);
        let t = p1.y.min(p2.y).min(p3.y);
        let r = p1.x.max(p2.x).max(p3.x);
        let b = p1.y.max(p2.y).max(p3.y);
        self.push(OP_TRI, l, t, r, b, color);
    }

    pub fn bars(&mut self, x: i32, y: i32, w: i32, h: i32, color: COLORREF) {
        let bar = (w / 3).max(2);
        self.round_rect(x, y, x + bar, y + h, 1, color);
        self.round_rect(x + w - bar, y, x + w, y + h, 1, color);
    }

    pub fn font(&self, _size: i32, _weight: i32) -> HFONT { 0 }

    /// Approximate advance width; good enough for layout checks off-Windows.
    pub fn text_width(&self, text: &str, size: i32, _weight: i32) -> i32 {
        (text.chars().count() as i32 * size * 53) / 100
    }

    pub fn text(
        &mut self,
        text: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        _size: i32,
        _weight: i32,
        color: COLORREF,
        _align: u32,
    ) {
        self.texts.push(text.to_string());
        self.push(OP_TEXT, x, y, x + w, y + h, color);
    }
}


#[cfg(windows)]
impl crate::app::Surface for Canvas {
    fn width(&self) -> i32 { self.width }
    fn height(&self) -> i32 { self.height }
    fn fill(&mut self, color: COLORREF) { Canvas::fill(self, color) }
    fn rect(&mut self, l: i32, t: i32, r: i32, b: i32, color: COLORREF) { Canvas::rect(self, l, t, r, b, color) }
    fn round_rect(&mut self, l: i32, t: i32, r: i32, b: i32, radius: i32, color: COLORREF) {
        Canvas::round_rect(self, l, t, r, b, radius, color)
    }
    fn round_rect_gradient(&mut self, l: i32, t: i32, r: i32, b: i32, radius: i32, top: COLORREF, bottom: COLORREF) {
        Canvas::round_rect_gradient(self, l, t, r, b, radius, top, bottom)
    }
    fn circle(&mut self, cx: i32, cy: i32, radius: i32, color: COLORREF) { Canvas::circle(self, cx, cy, radius, color) }
    fn triangle(&mut self, p1: POINT, p2: POINT, p3: POINT, color: COLORREF) { Canvas::triangle(self, p1, p2, p3, color) }
    fn bars(&mut self, x: i32, y: i32, w: i32, h: i32, color: COLORREF) { Canvas::bars(self, x, y, w, h, color) }
    fn text_width(&self, text: &str, size: i32, weight: i32) -> i32 { Canvas::text_width(self, text, size, weight) }
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, text: &str, x: i32, y: i32, w: i32, h: i32, size: i32, weight: i32, color: COLORREF, align: u32) {
        Canvas::text(self, text, x, y, w, h, size, weight, color, align)
    }
}

impl crate::app::Surface for Recorder {
    fn width(&self) -> i32 { self.width }
    fn height(&self) -> i32 { self.height }
    fn fill(&mut self, color: COLORREF) { Recorder::fill(self, color) }
    fn rect(&mut self, l: i32, t: i32, r: i32, b: i32, color: COLORREF) { Recorder::rect(self, l, t, r, b, color) }
    fn round_rect(&mut self, l: i32, t: i32, r: i32, b: i32, radius: i32, color: COLORREF) {
        Recorder::round_rect(self, l, t, r, b, radius, color)
    }
    fn round_rect_gradient(&mut self, l: i32, t: i32, r: i32, b: i32, radius: i32, top: COLORREF, bottom: COLORREF) {
        Recorder::round_rect_gradient(self, l, t, r, b, radius, top, bottom)
    }
    fn circle(&mut self, cx: i32, cy: i32, radius: i32, color: COLORREF) { Recorder::circle(self, cx, cy, radius, color) }
    fn triangle(&mut self, p1: POINT, p2: POINT, p3: POINT, color: COLORREF) { Recorder::triangle(self, p1, p2, p3, color) }
    fn bars(&mut self, x: i32, y: i32, w: i32, h: i32, color: COLORREF) { Recorder::bars(self, x, y, w, h, color) }
    fn text_width(&self, text: &str, size: i32, weight: i32) -> i32 { Recorder::text_width(self, text, size, weight) }
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, text: &str, x: i32, y: i32, w: i32, h: i32, size: i32, weight: i32, color: COLORREF, align: u32) {
        Recorder::text(self, text, x, y, w, h, size, weight, color, align)
    }
}

pub fn ch_ref(c: COLORREF, channel: usize) -> u8 {
    match channel {
        0 => (c & 0xFF) as u8,
        1 => ((c >> 8) & 0xFF) as u8,
        _ => ((c >> 16) & 0xFF) as u8,
    }
}
