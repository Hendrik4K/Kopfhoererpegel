//! Duenne Schicht ueber GDI+. Dieselbe Bibliothek, mit der das Original Kachel und Taskleistensymbol zeichnet.

use std::{ptr::null_mut, sync::Once};
use windows::{core::*, Win32::{Graphics::GdiPlus::*, System::Com::{IStream, STREAM_SEEK_SET}, UI::Shell::SHCreateMemStream}};

pub type Farbe = u32; // ARGB
pub const fn rgb(r: u8, g: u8, b: u8) -> Farbe { argb(255, r, g, b) }
pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> Farbe { (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32 }
pub const fn mit_alpha(a: u8, f: Farbe) -> Farbe { (f & 0x00FF_FFFF) | (a as u32) << 24 }
pub fn teile(f: Farbe) -> [u8; 4] { f.to_be_bytes() } // A R G B

pub fn start() {
    static S: Once = Once::new();
    S.call_once(|| unsafe {
        let mut t = 0;
        let i = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        GdiplusStartup(&mut t, &i, null_mut());
    });
}

pub fn p(x: f32, y: f32) -> PointF { PointF { X: x, Y: y } }

pub struct Bild { pub b: *mut GpBitmap, pub breite: i32, pub hoehe: i32 }
impl Bild {
    pub fn neu(breite: i32, hoehe: i32) -> Self {
        start();
        let mut b = null_mut();
        unsafe { GdipCreateBitmapFromScan0(breite, hoehe, 0, 2498570 /* 32bppARGB */, None, &mut b); }
        Self { b, breite, hoehe }
    }
    pub fn png(&self) -> Vec<u8> {
        unsafe {
            let Some(s) = SHCreateMemStream(None) else { return vec![] };
            let png = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
            GdipSaveImageToStream(self.b as *mut GpImage, &s, &png, std::ptr::null());
            lies(&s)
        }
    }
    /// Bildpunkte als ARGB, zeilenweise.
    pub fn punkte(&self) -> Vec<u32> {
        let mut v = Vec::with_capacity((self.breite * self.hoehe) as usize);
        unsafe { for y in 0..self.hoehe { for x in 0..self.breite { let mut c = 0; GdipBitmapGetPixel(self.b, x, y, &mut c); v.push(c) } } }
        v
    }
    pub fn symbol(&self) -> windows::Win32::UI::WindowsAndMessaging::HICON {
        let mut h = Default::default();
        unsafe { GdipCreateHICONFromBitmap(self.b, &mut h); }
        h
    }
}
impl Drop for Bild { fn drop(&mut self) { unsafe { GdipDisposeImage(self.b as *mut GpImage); } } }

unsafe fn lies(s: &IStream) -> Vec<u8> {
    let _ = s.Seek(0, STREAM_SEEK_SET, None);
    let (mut v, mut buf) = (vec![], [0u8; 16384]);
    loop {
        let mut n = 0;
        let _ = s.Read(buf.as_mut_ptr() as _, buf.len() as u32, Some(&mut n));
        if n == 0 { return v }
        v.extend_from_slice(&buf[..n as usize]);
    }
}

pub struct Zeichner { pub g: *mut GpGraphics }
impl Zeichner {
    pub fn auf(b: &Bild) -> Self { let mut g = null_mut(); unsafe { GdipGetImageGraphicsContext(b.b as *mut GpImage, &mut g); } Self { g } }
    pub fn glatt(&self) { unsafe { GdipSetSmoothingMode(self.g, SmoothingMode(4)); } } // AntiAlias
    pub fn text_glatt(&self) { unsafe { GdipSetTextRenderingHint(self.g, TextRenderingHint(3)); } } // AntiAliasGridFit
    pub fn bikubisch(&self) { unsafe { GdipSetInterpolationMode(self.g, InterpolationMode(7)); } } // HighQualityBicubic
    pub fn ersetzen(&self, an: bool) { unsafe { GdipSetCompositingMode(self.g, CompositingMode(an as i32)); } } // SourceCopy / SourceOver
    pub fn skalieren(&self, x: f32, y: f32) { unsafe { GdipScaleWorldTransform(self.g, x, y, MatrixOrder(0)); } }
    pub fn schieben(&self, x: f32, y: f32) { unsafe { GdipTranslateWorldTransform(self.g, x, y, MatrixOrder(0)); } }
    pub fn merken(&self) -> u32 { let mut s = 0; unsafe { GdipSaveGraphics(self.g, &mut s); } s }
    pub fn zurueck(&self, s: u32) { unsafe { GdipRestoreGraphics(self.g, s); } }
    pub fn verlauf(&self, breite: i32, hoehe: i32, oben: Farbe, unten: Farbe) {
        unsafe {
            let r = Rect { X: 0, Y: 0, Width: breite, Height: hoehe };
            let mut b = null_mut();
            GdipCreateLineBrushFromRectWithAngleI(&r, oben, unten, 90.0, false, WrapMode(0), &mut b);
            GdipFillRectangleI(self.g, b as *mut GpBrush, 0, 0, breite, hoehe);
            GdipDeleteBrush(b as *mut GpBrush);
        }
    }
    pub fn rechteck(&self, f: &Pinsel, x: f32, y: f32, b: f32, h: f32) { unsafe { GdipFillRectangle(self.g, f.0 as _, x, y, b, h); } }
    pub fn ellipse(&self, f: &Pinsel, x: f32, y: f32, b: f32, h: f32) { unsafe { GdipFillEllipse(self.g, f.0 as _, x, y, b, h); } }
    pub fn vieleck(&self, f: &Pinsel, pt: &[PointF]) { unsafe { GdipFillPolygon(self.g, f.0 as _, pt.as_ptr(), pt.len() as i32, FillMode(0)); } }
    pub fn vieleck_rand(&self, s: &Stift, pt: &[PointF]) { unsafe { GdipDrawPolygon(self.g, s.0, pt.as_ptr(), pt.len() as i32); } }
    pub fn linie(&self, s: &Stift, a: PointF, b: PointF) { unsafe { GdipDrawLine(self.g, s.0, a.X, a.Y, b.X, b.Y); } }
    pub fn linien(&self, s: &Stift, pt: &[PointF]) { unsafe { GdipDrawLines(self.g, s.0, pt.as_ptr(), pt.len() as i32); } }
    pub fn pfad(&self, s: &Stift, w: &Pfad) { unsafe { GdipDrawPath(self.g, s.0, w.0); } }
    pub fn pfad_voll(&self, f: &Pinsel, w: &Pfad) { unsafe { GdipFillPath(self.g, f.0 as _, w.0); } }
    pub fn bild(&self, b: &Bild, breite: i32, hoehe: i32) { unsafe { GdipDrawImageRectI(self.g, b.b as *mut GpImage, 0, 0, breite, hoehe); } }
    pub fn textbreite(&self, t: &str, s: &Schrift) -> f32 {
        let w = HSTRING::from(t);
        let (l, mut r) = (RectF::default(), RectF::default());
        unsafe { GdipMeasureString(self.g, PCWSTR(w.as_ptr()), w.len() as i32, s.font, &l, format(), &mut r, null_mut(), null_mut()); }
        r.Width
    }
    pub fn text(&self, t: &str, s: &Schrift, f: &Pinsel, x: f32, y: f32) {
        let w = HSTRING::from(t);
        let l = RectF { X: x, Y: y, Width: 0.0, Height: 0.0 };
        unsafe { GdipDrawString(self.g, PCWSTR(w.as_ptr()), w.len() as i32, s.font, &l, format(), f.0 as _); }
    }
}
impl Drop for Zeichner { fn drop(&mut self) { unsafe { GdipDeleteGraphics(self.g); } } }

fn format() -> *mut GpStringFormat { let mut f = null_mut(); unsafe { GdipStringFormatGetGenericTypographic(&mut f); } f }

pub struct Pinsel(*mut GpSolidFill);
impl Pinsel { pub fn neu(f: Farbe) -> Self { let mut b = null_mut(); unsafe { GdipCreateSolidFill(f, &mut b); } Self(b) } }
impl Drop for Pinsel { fn drop(&mut self) { unsafe { GdipDeleteBrush(self.0 as _); } } }

pub struct Stift(*mut GpPen);
impl Stift {
    pub fn neu(f: Farbe, b: f32) -> Self { let mut s = null_mut(); unsafe { GdipCreatePen1(f, b, Unit(0), &mut s); } Self(s) }
    pub fn rund(f: Farbe, b: f32) -> Self { let s = Self::neu(f, b); unsafe { GdipSetPenStartCap(s.0, LineCap(2)); GdipSetPenEndCap(s.0, LineCap(2)); } s.ecken_rund() }
    pub fn ecken_rund(self) -> Self { unsafe { GdipSetPenLineJoin(self.0, LineJoin(2)); } self }
    pub fn gestrichelt(self, m: &[f32]) -> Self { unsafe { GdipSetPenDashArray(self.0, m.as_ptr(), m.len() as i32); } self }
}
impl Drop for Stift { fn drop(&mut self) { unsafe { GdipDeletePen(self.0); } } }

pub struct Pfad(*mut GpPath);
impl Pfad {
    pub fn neu() -> Self { let mut w = null_mut(); unsafe { GdipCreatePath(FillMode(0), &mut w); } Self(w) }
    pub fn linie(self, a: PointF, b: PointF) -> Self { unsafe { GdipAddPathLine(self.0, a.X, a.Y, b.X, b.Y); } self }
    pub fn bogen(self, x: f32, y: f32, b: f32, h: f32, ab: f32, weit: f32) -> Self { unsafe { GdipAddPathArc(self.0, x, y, b, h, ab, weit); } self }
    pub fn kurve(self, a: PointF, b: PointF, c: PointF, d: PointF) -> Self { unsafe { GdipAddPathBezier(self.0, a.X, a.Y, b.X, b.Y, c.X, c.Y, d.X, d.Y); } self }
    pub fn zu(self) -> Self { unsafe { GdipClosePathFigure(self.0); } self }
    pub fn gerundet(x: f32, y: f32, b: f32, h: f32, r: f32) -> Self {
        let d = 2.0 * r;
        Self::neu().bogen(x, y, d, d, 180.0, 90.0).bogen(x + b - d, y, d, d, 270.0, 90.0).bogen(x + b - d, y + h - d, d, d, 0.0, 90.0).bogen(x, y + h - d, d, d, 90.0, 90.0).zu()
    }
}
impl Drop for Pfad { fn drop(&mut self) { unsafe { GdipDeletePath(self.0); } } }

pub struct Schrift { font: *mut GpFont, familie: *mut GpFontFamily }
impl Schrift {
    /// Dieselbe Reihenfolge wie im Original: die erste installierte Schrift; nur "Segoe UI" selbst wird fett gesetzt.
    pub fn kachel(px: f32) -> Self {
        start();
        unsafe {
            for n in ["Segoe UI Variable Display Semib", "Segoe UI Variable Display", "Segoe UI Semibold", "Segoe UI"] {
                let mut f = null_mut();
                if GdipCreateFontFamilyFromName(&HSTRING::from(n), null_mut(), &mut f) == Status(0) { return Self::aus(f, px, (n == "Segoe UI") as i32) }
            }
            let mut f = null_mut();
            GdipGetGenericFontFamilySansSerif(&mut f);
            Self::aus(f, px, 0)
        }
    }
    unsafe fn aus(familie: *mut GpFontFamily, px: f32, stil: i32) -> Self { let mut font = null_mut(); GdipCreateFont(familie, px, stil, Unit(2), &mut font); Self { font, familie } }
}
impl Drop for Schrift { fn drop(&mut self) { unsafe { GdipDeleteFont(self.font); GdipDeleteFontFamily(self.familie); } } }

/// Das Ohr (64er Raster), wie in Kachel und Taskleiste.
pub fn ohr(g: &Zeichner, s: &Stift) {
    g.pfad(s, &Pfad::neu().linie(p(15.0, 30.0), p(15.0, 21.0)).bogen(15.0, 6.0, 30.0, 30.0, 180.0, 200.0)
        .kurve(p(44.1, 26.1), p(42.0, 32.0), p(36.0, 34.0), p(34.0, 40.0)).kurve(p(34.0, 40.0), p(32.0, 46.0), p(26.0, 48.0), p(21.0, 44.0)));
    g.pfad(s, &Pfad::neu().bogen(23.0, 14.0, 14.0, 14.0, 185.0, 195.0).kurve(p(36.6, 23.4), p(35.5, 27.0), p(32.0, 27.0), p(30.5, 31.0)));
}

/// PNG aus vormultiplizierten Bildpunkten (oberste Zeile zuerst).
pub fn png_aus(punkte: &[u32], breite: i32, hoehe: i32) -> Vec<u8> {
    start();
    let mut b = null_mut();
    unsafe { GdipCreateBitmapFromScan0(breite, hoehe, breite * 4, 925707 /* 32bppPARGB */, Some(punkte.as_ptr() as *const u8), &mut b); }
    Bild { b, breite, hoehe }.png()
}

/// Das App-Symbol in dieser Kantenlaenge, vormultipliziert.
pub fn app_symbol(n: i32) -> Vec<u32> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    static ICO: &[u8] = include_bytes!("../../Kopfhoererpegel.ico");
    let Some(mut f) = crate::malen::Flaeche::neu(n, n) else { return vec![0; (n * n) as usize] };
    f.punkte_mut().fill(0);
    // Groesster Eintrag des Verzeichnisses: 16 Bytes je Eintrag, Laenge bei 8, Ort bei 12.
    let zahl = |o: usize| u32::from_le_bytes(ICO[o..o + 4].try_into().unwrap()) as usize;
    let anzahl = ICO[4] as usize;
    let Some(e) = (0..anzahl).map(|i| 6 + 16 * i).max_by_key(|&o| zahl(o + 8)) else { return vec![0; (n * n) as usize] };
    unsafe {
        if let std::result::Result::Ok(i) = CreateIconFromResourceEx(&ICO[zahl(e + 12)..][..zahl(e + 8)], true, 0x30000, n, n, LR_DEFAULTCOLOR) {
            let _ = DrawIconEx(f.dc, 0, 0, i, n, n, 0, None, DI_NORMAL);
            let _ = DestroyIcon(i);
        }
    }
    f.punkte().to_vec()
}
