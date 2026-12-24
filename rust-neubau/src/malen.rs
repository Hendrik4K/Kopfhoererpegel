//! Zeichenschicht der Karte: eine Liste einfacher Formen, gemalt mit Direct2D und DirectWrite (dieselbe Schriftdarstellung,
//! die auch WPF benutzt). Gleiche Liste = gleiches Bild, dann wird gar nicht erst gezeichnet.
//! Gerechnet wird auf dem Prozessor in ein kleines Bild: keine Grafikkarte, keine Grafiktreiber im Speicher.

use crate::gdi::{teile, Farbe};
use std::{cell::RefCell, collections::HashMap, ffi::c_void};
use windows::{core::*, Win32::{Foundation::*, Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::*, Gdi::*}}};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct R { pub x: f32, pub y: f32, pub b: f32, pub h: f32 }
pub const fn r(x: f32, y: f32, b: f32, h: f32) -> R { R { x, y, b, h } }
impl R {
    pub fn hat(&self, p: (f32, f32)) -> bool { p.0 >= self.x && p.0 < self.x + self.b && p.1 >= self.y && p.1 < self.y + self.h }
    pub fn innen(&self, d: f32) -> R { r(self.x + d, self.y + d, self.b - 2.0 * d, self.h - 2.0 * d) }
    pub fn mitte(&self) -> (f32, f32) { (self.x + self.b / 2.0, self.y + self.h / 2.0) }
    fn d2d(&self) -> D2D_RECT_F { D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.b, bottom: self.y + self.h } }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Art { Normal, Halbfett, Symbol }
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lage { Links, Mitte, Rechts }

/// Ein Text samt allem, was seine Groesse bestimmt.
#[derive(Clone, PartialEq, Debug)]
pub struct T { pub text: String, pub px: f32, pub art: Art, pub breite: Option<f32>, pub zeile: Option<f32>, pub lage: Lage, pub kuerzen: bool, pub strich: bool }
pub fn t(text: impl Into<String>, px: f32) -> T { T { text: text.into(), px, art: Art::Normal, breite: None, zeile: None, lage: Lage::Links, kuerzen: false, strich: false } }
impl T {
    pub fn fett(mut self) -> Self { self.art = Art::Halbfett; self }
    pub fn symbol(mut self) -> Self { self.art = Art::Symbol; self }
    /// Umbruch in dieser Breite, feste Zeilenhoehe.
    pub fn absatz(mut self, breite: f32, zeile: f32) -> Self { self.breite = Some(breite); self.zeile = Some(zeile); self }
    /// Eine Zeile, laenger wird mit "…" gekuerzt.
    pub fn hoechstens(mut self, breite: f32) -> Self { self.breite = Some(breite); self.kuerzen = true; self }
    pub fn in_breite(mut self, breite: f32, lage: Lage) -> Self { self.breite = Some(breite); self.lage = lage; self.kuerzen = true; self }
    /// Umbruch mit natuerlicher Zeilenhoehe.
    pub fn umbruch(mut self, breite: f32) -> Self { self.breite = Some(breite); self }
    pub fn unterstrichen(mut self, an: bool) -> Self { self.strich = an; self }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Form {
    Voll(R, f32, Farbe),
    Rand(R, f32, f32, Farbe),
    Kreis((f32, f32), f32, Farbe),
    Ring((f32, f32), f32, f32, Farbe),
    /// Offener Linienzug mit runden Enden und Ecken.
    Zug(Vec<(f32, f32)>, f32, Farbe),
    /// Bogen: Mitte, Radius, Anfang und Weite in Grad (0 = rechts, im Uhrzeigersinn), Strichbreite.
    Bogen((f32, f32), f32, f32, f32, f32, Farbe),
    Text(f32, f32, T, Farbe),
    /// Weicher Schatten eines runden Reglerknopfs.
    Schatten((f32, f32), f32),
    /// Gefuelltes Vieleck.
    Vieleck(Vec<(f32, f32)>, Farbe),
    /// Fertiges Bild (vormultipliziert, quadratisch, Kantenlaenge in Punkten).
    Bild(R, u32, std::rc::Rc<Vec<u32>>),
    /// Alles bis `Zu`: Deckkraft, Ausschnitt, Skalierung (Faktor x, y, um den Punkt), Verlaufsmaske.
    Auf(Gruppe),
    Zu,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Gruppe { pub deckkraft: f32, pub schnitt: Option<R>, pub skala: Option<(f32, f32, f32, f32)>, pub maske: Option<Maske>, pub schub: Option<(f32, f32)> }
pub fn gruppe(deckkraft: f32) -> Gruppe { Gruppe { deckkraft, schnitt: None, skala: None, maske: None, schub: None } }
/// Deckkraft-Verlauf von `von` nach `nach`, Stufen (Ort 0..1, Deckkraft).
#[derive(Clone, PartialEq, Debug)]
pub struct Maske { pub von: (f32, f32), pub nach: (f32, f32), pub stufen: Vec<(f32, f32)> }

fn c(f: Farbe) -> D2D1_COLOR_F { let [a, r, g, b] = teile(f); D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: a as f32 / 255.0 } }
fn v(p: (f32, f32)) -> Vector2 { Vector2 { X: p.0, Y: p.1 } }

type Schluessel = (String, u32, Art, u32, u32, Lage, bool, bool);

pub struct Maler {
    fabrik: ID2D1Factory, schrift: IDWriteFactory, rund: ID2D1StrokeStyle,
    formate: RefCell<HashMap<(u32, Art), IDWriteTextFormat>>, texte: RefCell<HashMap<Schluessel, (IDWriteTextLayout, f32, f32)>>,
    familie: HSTRING,
    /// Punkte je DIP: Buchstaben auf ganze Punkte gesetzt, wie WPF im Modus "Display" (nur das Setup).
    pub raster: Option<f32>,
}

impl Maler {
    pub fn neu() -> Result<Self> {
        unsafe {
            let fabrik: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let schrift: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let rund = fabrik.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, ..Default::default() }, None)?;
            let mut alle = None;
            schrift.GetSystemFontCollection(&mut alle, false)?;
            let gibt = |n: &str| { let (mut i, mut da) = (0, BOOL(0)); alle.as_ref().is_some_and(|a| a.FindFamilyName(&HSTRING::from(n), &mut i, &mut da).is_ok() && da.as_bool()) };
            let familie = ["Segoe UI Variable Display", "Segoe UI Variable", "Segoe UI"].into_iter().find(|n| gibt(n)).unwrap_or("Segoe UI");
            Ok(Self { fabrik, schrift, rund, formate: Default::default(), texte: Default::default(), familie: familie.into(), raster: None })
        }
    }
    pub fn schriftname(&self) -> String { self.familie.to_string() }

    fn format(&self, px: f32, art: Art) -> Option<IDWriteTextFormat> {
        if let Some(f) = self.formate.borrow().get(&(px.to_bits(), art)) { return Some(f.clone()) }
        let familie = if art == Art::Symbol { HSTRING::from("Segoe Fluent Icons") } else { self.familie.clone() };
        let gewicht = if art == Art::Halbfett { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        let f = unsafe { self.schrift.CreateTextFormat(&familie, None, gewicht, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, px, w!("de-de")).ok()? };
        self.formate.borrow_mut().insert((px.to_bits(), art), f.clone());
        Some(f)
    }

    fn text(&self, t: &T) -> Option<(IDWriteTextLayout, f32, f32)> {
        let k: Schluessel = (t.text.clone(), t.px.to_bits(), t.art, t.breite.unwrap_or(-1.0).to_bits(), t.zeile.unwrap_or(-1.0).to_bits(), t.lage, t.kuerzen, t.strich);
        if let Some(x) = self.texte.borrow().get(&k) { return Some(x.clone()) }
        unsafe {
            let f = self.format(t.px, t.art)?;
            let zeichen: Vec<u16> = t.text.encode_utf16().collect();
            let b = t.breite.unwrap_or(10_000.0);
            let l = match self.raster { None => self.schrift.CreateTextLayout(&zeichen, &f, b, 10_000.0), Some(p) => self.schrift.CreateGdiCompatibleTextLayout(&zeichen, &f, b, 10_000.0, p, None, false) }.ok()?;
            let mut m = DWRITE_TEXT_METRICS::default();
            if let Some(z) = t.zeile {
                l.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP).ok()?;
                // Wie WPF: die Zeile wird hoeher, der Text bleibt oben.
                let mut z1 = [DWRITE_LINE_METRICS::default(); 32];
                let mut n = 0;
                let _ = l.GetLineMetrics(Some(&mut z1), &mut n);
                if n > 0 && z1[0].height > 0.0 { let hoch = z.max(z1[0].height); l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, hoch, z1[0].baseline).ok()? }
            } else { l.SetWordWrapping(if t.breite.is_some() && !t.kuerzen { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP }).ok()? }
            if t.kuerzen {
                let punkte = self.schrift.CreateEllipsisTrimmingSign(&f).ok()?;
                l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &punkte).ok()?;
            }
            l.SetTextAlignment(match t.lage { Lage::Links => DWRITE_TEXT_ALIGNMENT_LEADING, Lage::Mitte => DWRITE_TEXT_ALIGNMENT_CENTER, Lage::Rechts => DWRITE_TEXT_ALIGNMENT_TRAILING }).ok()?;
            if t.strich { l.SetUnderline(true, DWRITE_TEXT_RANGE { startPosition: 0, length: zeichen.len() as u32 }).ok()? }
            l.GetMetrics(&mut m).ok()?;
            let x = (l, m.widthIncludingTrailingWhitespace, m.height);
            let mut c = self.texte.borrow_mut();
            if c.len() > 300 { c.clear() }
            c.insert(k, x.clone());
            Some(x)
        }
    }

    /// Breite und Hoehe eines Texts.
    pub fn mass(&self, t: &T) -> (f32, f32) { self.text(t).map_or((0.0, 0.0), |x| (x.1, x.2)) }

    fn zug(&self, p: &[(f32, f32)]) -> Option<ID2D1PathGeometry> {
        unsafe {
            let g = self.fabrik.CreatePathGeometry().ok()?;
            let s = g.Open().ok()?;
            s.BeginFigure(v(p[0]), D2D1_FIGURE_BEGIN_FILLED);
            for &q in &p[1..] { s.AddLine(v(q)) }
            s.EndFigure(D2D1_FIGURE_END_OPEN);
            s.Close().ok()?;
            Some(g)
        }
    }

    fn formen(&self, rt: &ID2D1RenderTarget, liste: &[Form], grund: Matrix3x2) -> Result<()> {
        unsafe {
            let mut lagen: Vec<(Matrix3x2, u8)> = vec![];
            let mut jetzt = grund;
            let pinsel = rt.CreateSolidColorBrush(&c(0xFFFFFFFF), None)?;
            for f in liste {
                match f {
                    Form::Voll(q, radius, farbe) => { pinsel.SetColor(&c(*farbe)); if *radius > 0.0 { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.d2d(), radiusX: *radius, radiusY: *radius }, &pinsel) } else { rt.FillRectangle(&q.d2d(), &pinsel) } }
                    Form::Rand(q, radius, b, farbe) => { pinsel.SetColor(&c(*farbe)); let i = q.innen(b / 2.0); let k = radius - b / 2.0; rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: i.d2d(), radiusX: k, radiusY: k }, &pinsel, *b, None) }
                    Form::Kreis(m, k, farbe) => { pinsel.SetColor(&c(*farbe)); rt.FillEllipse(&D2D1_ELLIPSE { point: v(*m), radiusX: *k, radiusY: *k }, &pinsel) }
                    Form::Ring(m, k, b, farbe) => { pinsel.SetColor(&c(*farbe)); rt.DrawEllipse(&D2D1_ELLIPSE { point: v(*m), radiusX: *k, radiusY: *k }, &pinsel, *b, None) }
                    Form::Vieleck(p, farbe) => { pinsel.SetColor(&c(*farbe)); if let Some(g) = self.zug(p) { rt.FillGeometry(&g, &pinsel, None) } }
                    Form::Zug(p, b, farbe) => { pinsel.SetColor(&c(*farbe)); if let Some(g) = self.zug(p) { rt.DrawGeometry(&g, &pinsel, *b, &self.rund) } }
                    Form::Bogen(m, k, ab, weite, b, farbe) => {
                        pinsel.SetColor(&c(*farbe));
                        let n = ((weite / 6.0).ceil() as usize).max(2);
                        let p: Vec<_> = (0..=n).map(|i| { let w = (ab + weite * i as f32 / n as f32).to_radians(); (m.0 + k * w.cos(), m.1 + k * w.sin()) }).collect();
                        if let Some(g) = self.zug(&p) { rt.DrawGeometry(&g, &pinsel, *b, &self.rund) }
                    }
                    Form::Text(x, y, t, farbe) => if let Some((l, ..)) = self.text(t) { pinsel.SetColor(&c(*farbe)); rt.DrawTextLayout(v((*x, *y)), &l, &pinsel, D2D1_DRAW_TEXT_OPTIONS_NONE) },
                    Form::Schatten(m, k) => {
                        // Weichzeichner von 8 mit 45 % Schwarz, 1 nach rechts unten versetzt.
                        let aussen = k + 6.0;
                        let stufen: Vec<_> = [(0.0, 0.45), ((k - 5.0) / aussen, 0.43), (k / aussen, 0.225), ((k + 3.0) / aussen, 0.05), (1.0, 0.0)].iter().map(|s: &(f32, f32)| D2D1_GRADIENT_STOP { position: s.0, color: D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: s.1 } }).collect();
                        let s = rt.CreateGradientStopCollection(&stufen, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
                        let mitte = v((m.0 + 0.7, m.1 + 0.7));
                        let b = rt.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: mitte, gradientOriginOffset: Vector2 { X: 0.0, Y: 0.0 }, radiusX: aussen, radiusY: aussen }, None, &s)?;
                        rt.FillEllipse(&D2D1_ELLIPSE { point: mitte, radiusX: aussen, radiusY: aussen }, &b);
                    }
                    Form::Auf(g) => {
                        // Der Ausschnitt gilt im Raum ausserhalb der Skalierung.
                        let mut art = 0;
                        if g.deckkraft < 1.0 || g.maske.is_some() {
                            let maske = match &g.maske {
                                None => None,
                                Some(m) => {
                                    let stufen: Vec<_> = m.stufen.iter().map(|s| D2D1_GRADIENT_STOP { position: s.0, color: D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: s.1 } }).collect();
                                    let s = rt.CreateGradientStopCollection(&stufen, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
                                    Some(rt.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(m.von), endPoint: v(m.nach) }, None, &s)?.cast::<ID2D1Brush>()?)
                                }
                            };
                            let rand = g.schnitt.map_or(D2D_RECT_F { left: -1e6, top: -1e6, right: 1e6, bottom: 1e6 }, |s| s.d2d());
                            let p = D2D1_LAYER_PARAMETERS { contentBounds: rand, geometricMask: std::mem::ManuallyDrop::new(None), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: Matrix3x2::identity(), opacity: g.deckkraft.max(0.0), opacityBrush: std::mem::ManuallyDrop::new(maske), layerOptions: D2D1_LAYER_OPTIONS_NONE };
                            rt.PushLayer(&p, None);
                            std::mem::ManuallyDrop::into_inner(p.opacityBrush);
                            art = 1;
                        } else if let Some(s) = g.schnitt { rt.PushAxisAlignedClip(&s.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE); art = 2 }
                        lagen.push((jetzt, art));
                        if let Some((sx, sy, x, y)) = g.skala { jetzt = Matrix3x2 { M11: sx, M12: 0.0, M21: 0.0, M22: sy, M31: x - x * sx, M32: y - y * sy } * jetzt; rt.SetTransform(&jetzt) }
                        if let Some((x, y)) = g.schub { jetzt = Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: x, M32: y } * jetzt; rt.SetTransform(&jetzt) }
                    }
                    Form::Bild(q, n, punkte) => {
                        let p = D2D1_BITMAP_PROPERTIES { pixelFormat: FARBFORMAT, dpiX: 96.0, dpiY: 96.0 };
                        let b = rt.CreateBitmap(D2D_SIZE_U { width: *n, height: *n }, Some(punkte.as_ptr() as _), n * 4, &p)?;
                        rt.DrawBitmap(&b, Some(&q.d2d()), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                    }
                    Form::Zu => if let Some((alt, art)) = lagen.pop() { match art { 1 => rt.PopLayer(), 2 => rt.PopAxisAlignedClip(), _ => {} } jetzt = alt; rt.SetTransform(&jetzt) },
                }
            }
            Ok(())
        }
    }
}

/// Bild im Speicher, in das Windows direkt hineinzeichnet (vormultiplizierte Farben, oberste Zeile zuerst).
pub struct Flaeche { pub dc: HDC, bild: HBITMAP, alt: HGDIOBJ, punkte: *mut u32, pub b: i32, pub h: i32 }
impl Flaeche {
    pub fn neu(b: i32, h: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: b, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut p: *mut c_void = std::ptr::null_mut();
            let bild = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut p, None, 0).ok()?;
            let alt = SelectObject(dc, bild.into());
            Some(Self { dc, bild, alt, punkte: p as *mut u32, b, h })
        }
    }
    pub fn punkte(&self) -> &[u32] { unsafe { let _ = GdiFlush(); std::slice::from_raw_parts(self.punkte, (self.b * self.h) as usize) } }
    pub fn punkte_mut(&mut self) -> &mut [u32] { unsafe { let _ = GdiFlush(); std::slice::from_raw_parts_mut(self.punkte, (self.b * self.h) as usize) } }
}
impl Drop for Flaeche { fn drop(&mut self) { unsafe { SelectObject(self.dc, self.alt); let _ = DeleteObject(self.bild.into()); let _ = DeleteDC(self.dc); } } }

/// Hintergrund der Karte: weichgezeichnetes, abgedunkeltes Bild von dem, was dahinter liegt.
/// `ecke` = Lage der linken oberen Ecke relativ zur Karte (DIP), `je_dip` = Bildpunkte je DIP.
pub struct Hintergrund { pub punkte: Vec<u32>, pub b: u32, pub h: u32, pub ecke: (f32, f32), pub je_dip: f32, nummer: u64 }

pub const UNSCHAERFE: f32 = 36.0;
/// So weit reicht das Bild ueber die Karte hinaus nach oben, weil sie dorthin waechst.
pub const WACHSRAUM: f32 = 120.0;
const TOENUNG: Farbe = 0xB41C1C1E;
const KLEINER: usize = 4;

impl Hintergrund {
    /// `roh`: Bildpunkte xRGB. Verkleinert auf ein Viertel, dann weich; beim Zeichnen wird wieder vergroessert.
    pub fn neu(roh: &[u32], b: usize, h: usize, ecke: (f32, f32), skala: f32) -> Self {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let (kb, kh) = (b.div_ceil(KLEINER), h.div_ceil(KLEINER));
        let mut bild = vec![[0f32; 4]; kb * kh]; // R G B Deckung
        for y in 0..kh { for x in 0..kb {
            let mut s = [0f32; 4];
            for yy in y * KLEINER..((y + 1) * KLEINER).min(h) { for xx in x * KLEINER..((x + 1) * KLEINER).min(b) { let p = roh[yy * b + xx]; s[0] += (p >> 16 & 255) as f32; s[1] += (p >> 8 & 255) as f32; s[2] += (p & 255) as f32; s[3] += 1.0 } }
            // Am Rand fehlende Punkte zaehlen als durchsichtig, wie bei WPF ausserhalb des Bilds.
            bild[y * kb + x] = s.map(|v| v / (KLEINER * KLEINER) as f32);
        } }
        let sigma = UNSCHAERFE * skala / 3.0 / KLEINER as f32;
        let weit = (UNSCHAERFE * skala / KLEINER as f32).ceil() as i32;
        let kern: Vec<f32> = (-weit..=weit).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
        let summe: f32 = kern.iter().sum();
        let falten = |ein: &[[f32; 4]], n: usize, m: usize, idx: &dyn Fn(usize, usize) -> usize| {
            let mut aus = vec![[0f32; 4]; ein.len()];
            for j in 0..m { for i in 0..n {
                let mut s = [0f32; 4];
                for (k, w) in kern.iter().enumerate() { let q = i as i32 + k as i32 - weit; if q >= 0 && (q as usize) < n { let p = ein[idx(q as usize, j)]; for z in 0..4 { s[z] += p[z] * w } } }
                aus[idx(i, j)] = s.map(|v| v / summe);
            } }
            aus
        };
        let bild = falten(&bild, kb, kh, &|i, j| j * kb + i);
        let bild = falten(&bild, kh, kb, &|i, j| i * kb + j);
        let [ta, tr, tg, tb] = teile(TOENUNG).map(|v| v as f32);
        let ta = ta / 255.0;
        // Bild und Toenung zusammen; wo das Bild durchsichtig wird, bleibt nur die Toenung.
        let punkte = bild.iter().map(|p| { let k = |v: f32, t: f32| (v * (1.0 - ta) + t * ta).round().clamp(0.0, 255.0) as u32; let a = ((p[3] * (1.0 - ta) + ta) * 255.0).round() as u32; a << 24 | k(p[0], tr) << 16 | k(p[1], tg) << 8 | k(p[2], tb) }).collect();
        Self { punkte, b: kb as u32, h: kh as u32, ecke, je_dip: skala / KLEINER as f32, nummer: N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) }
    }
}

const FARBFORMAT: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

/// Zeichnet die ganze Karte: runder Ausschnitt, Hintergrund, heller Rand, Inhalt.
pub struct Leinwand { rt: ID2D1DCRenderTarget, pub flaeche: Flaeche, pub skala: f32, grund: Option<(u64, ID2D1Bitmap)> }

impl Leinwand {
    pub fn neu(m: &Maler, breite: f32, hoehe: f32, skala: f32) -> Option<Self> {
        let flaeche = Flaeche::neu((breite * skala).ceil() as i32, (hoehe * skala).ceil() as i32)?;
        let p = D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: FARBFORMAT, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
        let rt = unsafe { m.fabrik.CreateDCRenderTarget(&p).ok()? };
        Some(Self { rt, flaeche, skala, grund: None })
    }

    /// Nur die Formen, auf durchsichtigem Grund (Setup).
    pub fn malen_frei(&mut self, m: &Maler, liste: &[Form]) -> Result<()> {
        unsafe {
            self.rt.BindDC(self.flaeche.dc, &RECT { left: 0, top: 0, right: self.flaeche.b, bottom: self.flaeche.h })?;
            let rt: ID2D1RenderTarget = self.rt.cast()?;
            rt.BeginDraw();
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            rt.Clear(Some(&D2D1_COLOR_F::default()));
            let lage = Matrix3x2 { M11: self.skala, M12: 0.0, M21: 0.0, M22: self.skala, M31: 0.0, M32: 0.0 };
            rt.SetTransform(&lage);
            m.formen(&rt, liste, lage)?;
            rt.EndDraw(None, None)
        }
    }

    /// Karte (DIP) mit der linken oberen Ecke bei `x`, `y` (Bildpunkte der Flaeche, darf krumm sein).
    #[allow(clippy::too_many_arguments)]
    pub fn malen(&mut self, m: &Maler, liste: &[Form], x: f32, y: f32, b: f32, h: f32, ecke: f32, grund: Option<&Hintergrund>, boden: Option<Farbe>) -> Result<()> {
        unsafe {
            let ganz = RECT { left: 0, top: 0, right: self.flaeche.b, bottom: self.flaeche.h };
            self.rt.BindDC(self.flaeche.dc, &ganz)?;
            let rt: ID2D1RenderTarget = self.rt.cast()?;
            rt.BeginDraw();
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            rt.SetTransform(&Matrix3x2::identity());
            rt.Clear(Some(&boden.map_or(D2D1_COLOR_F::default(), c)));
            let lage = Matrix3x2 { M11: self.skala, M12: 0.0, M21: 0.0, M22: self.skala, M31: x, M32: y };
            rt.SetTransform(&lage);
            let karte = r(0.0, 0.0, b, h);
            let rund = m.fabrik.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: karte.d2d(), radiusX: ecke, radiusY: ecke })?;
            match grund {
                Some(g) => {
                    if self.grund.as_ref().is_none_or(|x| x.0 != g.nummer) {
                        let p = D2D1_BITMAP_PROPERTIES { pixelFormat: FARBFORMAT, dpiX: 96.0, dpiY: 96.0 };
                        self.grund = Some((g.nummer, rt.CreateBitmap(D2D_SIZE_U { width: g.b, height: g.h }, Some(g.punkte.as_ptr() as _), g.b * 4, &p)?));
                    }
                    let bild = &self.grund.as_ref().unwrap().1;
                    let k = 1.0 / g.je_dip;
                    let q = D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR };
                    let pinsel = rt.CreateBitmapBrush(bild, Some(&q), Some(&D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: g.ecke.0, M32: g.ecke.1 } }))?;
                    rt.FillGeometry(&rund, &pinsel, None);
                }
                None => { let p = rt.CreateSolidColorBrush(&c(TOENUNG), None)?; rt.FillGeometry(&rund, &p, None) }
            }
            // Heller, duenner Rand. Der Inhalt bleibt immer innerhalb der Karte, ein Ausschnitt ist nicht noetig.
            m.formen(&rt, &[Form::Rand(karte, ecke, 1.0, 0x38FFFFFF)], lage)?;
            m.formen(&rt, liste, lage)?;
            rt.EndDraw(None, None)
        }
    }
}
