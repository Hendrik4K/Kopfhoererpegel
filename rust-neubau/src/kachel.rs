//! Taste des Stream Decks (Kachel.cs): 144 x 144, Pegel mit Balken oder die letzten 60 Sekunden.

use crate::{farben::*, gdi::*, messung::Messwert, pegel::{status, Status}};

const MIN: f64 = 20.0;
const MAX: f64 = 110.0;
const SEGMENTE: i32 = 18;
const UNBELEUCHTET: Farbe = rgb(0x2E, 0x2E, 0x31);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ansicht { Pegel, Verlauf }

#[derive(Clone)]
pub struct Zustand { pub status: Status, pub pegel: f64, pub gezeigt: f64, pub takt: f64, pub vorn: i32, pub stumm: bool, pub blink: bool, pub verlauf: Vec<f64> }
impl Default for Zustand { fn default() -> Self { Self { status: Status::Aus, pegel: f64::NAN, gezeigt: MIN - 10.0, takt: 0.5, vorn: -1, stumm: false, blink: false, verlauf: vec![] } } }

impl Zustand {
    pub fn neu(&mut self, r: &Messwert) {
        self.stumm = r.stumm;
        self.verlauf.clone_from(&r.verlauf);
        self.pegel = r.pegel;
        self.status = status(r.verbunden, r.pegel);
        let spielt = !matches!(self.status, Status::Aus | Status::Stille);
        let ziel = if spielt { r.pegel } else { MIN - 10.0 };
        self.gezeigt += (ziel - self.gezeigt) * if ziel > self.gezeigt { 0.65 } else { 0.35 };
        if !spielt && self.gezeigt < MIN { self.vorn = -1 } else {
            self.vorn = self.vorn.max(0);
            while self.vorn < SEGMENTE - 1 && self.gezeigt > MIN + (self.vorn + 1) as f64 * 5.0 + 1.0 { self.vorn += 1 }
            while self.vorn > 0 && self.gezeigt < MIN + self.vorn as f64 * 5.0 - 1.0 { self.vorn -= 1 }
        }
        let ab = if spielt && !r.schnell.is_nan() { r.schnell - r.pegel } else { -4.0 };
        let k = (0.5 + ab / 8.0).clamp(0.0, 1.0);
        self.takt += (k - self.takt) * if k > self.takt { 1.0 } else { 0.85 };
    }

    /// Alles, wovon das Bild abhaengt: gleich = nichts zu senden.
    pub fn kennung(&self, a: Ansicht) -> String {
        let r = |v: f64| if v.is_nan() { "-".to_string() } else { format!("{}", v.round_ties_even()) };
        let kopf = format!("{a:?}|{}|{:?}|{}|{}", self.status == Status::SehrLaut && self.blink, self.status, self.stumm, r(self.pegel));
        match a {
            Ansicht::Verlauf => format!("{kopf}|{}", self.verlauf.iter().map(|&h| r(h)).collect::<Vec<_>>().join(",")),
            Ansicht::Pegel => format!("{kopf}|{}|{}|{}", self.vorn, stufe(self.takt, 4), stufe(self.takt, 5)),
        }
    }
}

pub fn zeichnen(z: &Zustand, a: Ansicht, deutsch: bool, groesse: i32) -> Bild {
    let bild = Bild::neu(groesse, groesse);
    let g = Zeichner::auf(&bild);
    let t = |de, en| if deutsch { de } else { en };
    g.skalieren(groesse as f32 / 144.0, groesse as f32 / 144.0);
    g.glatt();
    g.text_glatt();
    g.verlauf(144, 144, rgb(0x2A, 0x2A, 0x2E), rgb(0x14, 0x14, 0x16));
    let blitz = z.status == Status::SehrLaut && z.blink;
    if blitz { g.verlauf(144, 144, mit_alpha(0x8C, ROT), mit_alpha(0x40, ROT)) }
    if z.status == Status::Aus {
        let s = g.merken();
        g.schieben(40.0, 22.0);
        g.skalieren(1.0, 1.0);
        ohr(&g, &Stift::rund(GRAU, 5.2));
        g.zurueck(s);
        for (text, y) in [(t("Nicht", "Not"), 96.0), (t("verbunden", "connected"), 118.0)] {
            let f = Schrift::kachel(19.0);
            g.text(text, &f, &Pinsel::neu(GRAU), (144.0 - g.textbreite(text, &f)) / 2.0, y);
        }
    } else if a == Ansicht::Verlauf { verlauf(&g, z, blitz) } else { pegel(&g, z, blitz, &t) }
    bild
}

fn tinte(z: &Zustand, blitz: bool) -> Farbe {
    if blitz { WEISS } else { match z.status { Status::Laut | Status::SehrLaut => farbe(z.status), Status::Stille => GRAU, _ => WEISS } }
}

fn pegel<'a>(g: &Zeichner, z: &Zustand, blitz: bool, t: &dyn Fn(&'a str, &'a str) -> &'a str) {
    let spielt = z.status != Status::Stille;
    let c = farbe(z.status);
    let text = match z.status { Status::Stille => if z.stumm { t("Stumm", "Muted") } else { "Pause" }, Status::Ok => "OK", Status::Laut => t("Laut", "Loud"), _ => t("Sehr laut", "Very loud") };
    let f = Schrift::kachel(21.0);
    let x = (144.0 - (22.0 + 7.0 + g.textbreite(text, &f))) / 2.0;
    abzeichen(g, z.status, x, 13.0, 22.0, if blitz { WEISS } else { c });
    g.text(text, &f, &Pinsel::neu(if blitz { WEISS } else if spielt { c } else { GRAU }), x + 29.0, 12.0);

    let zahl = if spielt { format!("{}", z.pegel.round_ties_even()) } else { "–".into() };
    let (gross, einheit, b) = (Schrift::kachel(62.0), Schrift::kachel(22.0), Pinsel::neu(tinte(z, blitz)));
    let wn = g.textbreite(&zahl, &gross);
    let x = (144.0 - (wn + 4.0 + g.textbreite("dB", &einheit))) / 2.0;
    g.text(&zahl, &gross, &b, x, 40.0);
    g.text("dB", &einheit, &b, x + wn + 4.0, 40.0 + 62.0 * 0.93 - 22.0 * 0.93);

    let seg = if spielt { c } else { GRUEN };
    for i in 0..SEGMENTE {
        let h: f32 = if i == 12 { 22.0 } else { 15.0 };
        let (x, y) = (10.0 + i as f32 * (124.0 - 5.0) / (SEGMENTE - 1) as f32, 130.0 - h);
        let s = if i == z.vorn { 0.30 + 0.70 * stufe(z.takt, 4) } else if i == z.vorn - 1 { 0.72 + 0.28 * stufe(z.takt, 5) } else { 1.0 };
        g.pfad_voll(&Pinsel::neu(if i <= z.vorn { saettigen(seg, s) } else { UNBELEUCHTET }), &Pfad::gerundet(x, y, 5.0, h, 2.0));
    }
}

fn verlauf(g: &Zeichner, z: &Zustand, blitz: bool) {
    g.text("60 s", &Schrift::kachel(19.0), &Pinsel::neu(GRAU), 10.0, 12.0);
    let wert = if z.status != Status::Stille { format!("{} dB", z.pegel.round_ties_even()) } else { "– dB".into() };
    let f = Schrift::kachel(25.0);
    g.text(&wert, &f, &Pinsel::neu(tinte(z, blitz)), 134.0 - g.textbreite(&wert, &f), 9.0);
    let (oben, unten, links, breit) = (48.0f32, 132.0f32, 10.0f32, 124.0f32);
    let y = |db: f64| unten - ((db.clamp(MIN, MAX) - MIN) / (MAX - MIN)) as f32 * (unten - oben);
    g.linie(&Stift::neu(mit_alpha(0x55, GELB), 1.0).gestrichelt(&[3.0, 3.0]), p(links, y(80.0)), p(links + breit, y(80.0)));
    let schritt = breit / 60.0;
    for (i, &v) in z.verlauf.iter().rev().take(60).enumerate() {
        let x = links + breit - (i + 1) as f32 * schritt;
        if v.is_nan() { g.rechteck(&Pinsel::neu(UNBELEUCHTET), x + 0.3, unten - 2.0, schritt - 0.6, 2.0) }
        else { g.rechteck(&Pinsel::neu(farbe(status(true, v))), x + 0.3, y(v), schritt - 0.6, unten - y(v)) }
    }
}

fn abzeichen(g: &Zeichner, s: Status, x: f32, y: f32, d: f32, c: Farbe) {
    let (marke, voll) = (Stift::rund(DUNKEL, d * 0.16), Pinsel::neu(c));
    let (cx, cy) = (x + d / 2.0, y + d / 2.0);
    if s == Status::SehrLaut {
        let dreieck = [p(cx, y), p(x + d, y + d * 0.92), p(x, y + d * 0.92)];
        g.vieleck(&voll, &dreieck);
        g.vieleck_rand(&Stift::neu(c, d * 0.12).ecken_rund(), &dreieck);
        g.linie(&marke, p(cx, y + d * 0.34), p(cx, y + d * 0.58));
        g.linie(&marke, p(cx, y + d * 0.76), p(cx, y + d * 0.77));
        return;
    }
    g.ellipse(&voll, x, y, d, d);
    match s {
        Status::Ok => g.linien(&marke, &[p(x + d * 0.28, y + d * 0.52), p(x + d * 0.44, y + d * 0.68), p(x + d * 0.73, y + d * 0.34)]),
        Status::Laut => { g.linie(&marke, p(cx, y + d * 0.24), p(cx, y + d * 0.56)); g.linie(&marke, p(cx, y + d * 0.76), p(cx, y + d * 0.77)) }
        _ => g.linie(&marke, p(x + d * 0.3, cy), p(x + d * 0.7, cy)),
    }
}

/// Dieselben Testbilder wie "--render" im Original.
pub fn testbilder(dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let verlauf: Vec<f64> = (0..60).map(|i| if i < 8 { f64::NAN } else { 62.0 + 18.0 * (i as f64 / 6.0).sin() + (i % 7) as f64 }).collect();
    for (n, s, l, vorn, takt, blink) in [("ok", Status::Ok, 72.0, 10, 1.0, false), ("laut", Status::Laut, 84.0, 12, 0.3, false), ("sehr-laut", Status::SehrLaut, 93.0, 14, 0.7, false),
                                         ("sehr-laut-blink", Status::SehrLaut, 93.0, 14, 0.7, true), ("pause", Status::Stille, f64::NAN, -1, 0.5, false), ("aus", Status::Aus, f64::NAN, -1, 0.5, false)] {
        let z = Zustand { status: s, pegel: l, vorn, takt, blink, verlauf: verlauf.clone(), ..Default::default() };
        for (a, e) in [(Ansicht::Pegel, "pegel"), (Ansicht::Verlauf, "verlauf")] { std::fs::write(dir.join(format!("{n}-{e}.png")), zeichnen(&z, a, true, 144).png())? }
    }
    Ok(())
}
