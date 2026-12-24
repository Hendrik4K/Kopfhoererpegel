//! Rechenteil der Messung, ohne Windows: A-Bewertung, Mittelung, Status. Zahlengleich mit Meter.cs.

use std::f64::consts::PI;

pub const BLOCK_MS: u64 = 125;
pub const FENSTER: usize = 8; // 8 x 125 ms = 1 s
pub const LAUT_AB: f64 = 80.0;
pub const SEHR_LAUT_AB: f64 = 90.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status { Aus, Stille, Ok, Laut, SehrLaut }

pub fn status(verbunden: bool, pegel: f64) -> Status {
    if !verbunden { Status::Aus }
    else if pegel.is_nan() { Status::Stille }
    else if pegel >= SEHR_LAUT_AB { Status::SehrLaut }
    else if pegel >= LAUT_AB { Status::Laut }
    else { Status::Ok }
}

/// A-Bewertung nach IEC 61672, sechs Glieder erster Ordnung, 0 dB bei 1 kHz.
pub struct ABewertung { b0: [f64; 6], b1: [f64; 6], a1: [f64; 6], x1: [f64; 6], y1: [f64; 6], gain: f64 }

impl ABewertung {
    pub fn neu(rate: u32) -> Self {
        let r = rate as f64;
        let poles = [20.598997, 20.598997, 107.65265, 737.86223, 12194.217, 12194.217];
        let (k, omega) = (2.0 * r, 2.0 * PI * 1000.0 / r);
        let (mut b0, mut b1, mut a1, mut at1k) = ([0.0; 6], [0.0; 6], [0.0; 6], 1.0);
        for i in 0..6 {
            let w = k * (PI * f64::min(poles[i], r * 0.45) / r).tan();
            let hoch = i < 4;
            b0[i] = (if hoch { k } else { w }) / (k + w);
            b1[i] = if hoch { -b0[i] } else { b0[i] };
            a1[i] = (w - k) / (k + w);
            let (nr, ni) = (b0[i] + b1[i] * omega.cos(), -b1[i] * omega.sin());
            let (dr, di) = (1.0 + a1[i] * omega.cos(), -a1[i] * omega.sin());
            at1k *= ((nr * nr + ni * ni) / (dr * dr + di * di)).sqrt();
        }
        Self { b0, b1, a1, x1: [0.0; 6], y1: [0.0; 6], gain: 1.0 / at1k }
    }

    #[inline]
    pub fn schritt(&mut self, mut x: f64) -> f64 {
        for i in 0..6 {
            let y = self.b0[i] * x + self.b1[i] * self.x1[i] - self.a1[i] * self.y1[i];
            self.x1[i] = x;
            self.y1[i] = y;
            x = y;
        }
        // In langer Stille klingen die Werte ins Denormale aus, das kostet auf manchen Prozessoren ein Vielfaches.
        x * self.gain
    }

    /// Nach einem Block: Reste unter jeder Hoerbarkeit auf null.
    pub fn aufraeumen(&mut self) {
        for v in self.x1.iter_mut().chain(self.y1.iter_mut()) { if v.abs() < 1e-30 { *v = 0.0 } }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Probe { F32, I16, I24, I32 }

/// Sammelt bewertete Energie und rechnet alle 125 ms den Pegel aus.
pub struct Mittelung { filter: Vec<ABewertung>, rate: u32, ring: [f64; FENSTER], pos: usize, energie: f64, pub schnell: f64 }

impl Mittelung {
    pub fn neu(kanaele: usize, rate: u32) -> Self {
        Self { filter: (0..kanaele).map(|_| ABewertung::neu(rate)).collect(), rate, ring: [0.0; FENSTER], pos: 0, energie: 0.0, schnell: f64::NEG_INFINITY }
    }

    pub fn f32(&mut self, daten: &[f32]) {
        let ch = self.filter.len();
        let mut summe = 0.0;
        for frame in daten.chunks_exact(ch) {
            let mut e = 0.0;
            for (f, &s) in self.filter.iter_mut().zip(frame) { let w = f.schritt(s as f64); e += w * w }
            summe += e / ch as f64;
        }
        self.energie += summe;
        self.filter.iter_mut().for_each(ABewertung::aufraeumen);
    }

    /// Andere Formate; `schritt` = Bytes je Frame (kann groesser sein als Kanaele x Bytes).
    pub fn roh(&mut self, daten: &[u8], art: Probe, schritt: usize) {
        let ch = self.filter.len();
        let b = match art { Probe::I16 => 2, Probe::I24 => 3, _ => 4 };
        let mut summe = 0.0;
        for frame in daten.chunks_exact(schritt) {
            let mut e = 0.0;
            for (c, f) in self.filter.iter_mut().enumerate() {
                let p = &frame[c * b..c * b + b];
                let s = match art {
                    Probe::F32 => f32::from_le_bytes([p[0], p[1], p[2], p[3]]) as f64,
                    Probe::I16 => i16::from_le_bytes([p[0], p[1]]) as f64 / 32768.0,
                    Probe::I24 => (i32::from_le_bytes([0, p[0], p[1], p[2]]) >> 8) as f64 / 8388608.0,
                    Probe::I32 => i32::from_le_bytes([p[0], p[1], p[2], p[3]]) as f64 / 2147483648.0,
                };
                let w = f.schritt(s);
                e += w * w;
            }
            summe += e / ch as f64;
        }
        self.energie += summe;
        self.filter.iter_mut().for_each(ABewertung::aufraeumen);
    }

    /// Pegel der letzten Sekunde in dB SPL (geschaetzt); `schnell` bekommt die letzten 125 ms.
    /// `lautstaerke_db`: Geraetelautstaerke, die der Mitschnitt noch nicht enthaelt (Mikrofon: 0).
    pub fn takt(&mut self, kalibrierung: f64, lautstaerke_db: f64, stumm: bool) -> f64 {
        let block = self.energie;
        self.ring[self.pos] = block;
        self.pos = (self.pos + 1) % FENSTER;
        self.energie = 0.0;
        self.schnell = f64::NEG_INFINITY;
        if stumm { return f64::NEG_INFINITY }
        let je_block = self.rate as f64 * BLOCK_MS as f64 / 1000.0;
        let q = block / je_block;
        if q > 1e-12 { self.schnell = 10.0 * q.log10() + lautstaerke_db + kalibrierung }
        let q = self.ring.iter().sum::<f64>() / (self.rate as f64 * BLOCK_MS as f64 * FENSTER as f64 / 1000.0);
        if q <= 1e-12 { return f64::NEG_INFINITY }
        10.0 * q.log10() + lautstaerke_db + kalibrierung
    }
}
