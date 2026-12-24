use crate::{gdi::*, pegel::Status};
pub const GRUEN: Farbe = rgb(0x30, 0xD1, 0x58);
pub const GELB: Farbe = rgb(0xFF, 0xD6, 0x0A);
pub const ROT: Farbe = rgb(0xFF, 0x45, 0x3A);
pub const GRAU: Farbe = rgb(0x9E, 0x9E, 0x9E);
pub const DUNKEL: Farbe = rgb(0x1C, 0x1C, 0x1C);
pub const WEISS: Farbe = rgb(255, 255, 255);

pub fn farbe(s: Status) -> Farbe { match s { Status::SehrLaut => ROT, Status::Laut => GELB, Status::Ok => GRUEN, _ => GRAU } }

pub fn stufe(v: f64, stufen: i32) -> f64 { let s = (stufen - 1).max(1) as f64; (v * s).round_ties_even() / s }

pub fn mischen(a: Farbe, b: Farbe, t: f64) -> Farbe {
    let (a, b) = (teile(a), teile(b));
    let m = |i: usize| (a[i] as f64 + (b[i] as f64 - a[i] as f64) * t).round_ties_even() as u8;
    argb(m(0), m(1), m(2), m(3))
}

/// 1 = volle Farbe, darunter blasser und dunkler.
pub fn saettigen(c: Farbe, staerke: f64) -> Farbe {
    let t = teile(c);
    let l = ((0.299 * t[1] as f64 + 0.587 * t[2] as f64 + 0.114 * t[3] as f64) * 0.6).round_ties_even() as u8;
    mischen(rgb(l, l, l), c, staerke)
}
