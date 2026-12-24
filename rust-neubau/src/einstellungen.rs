//! einstellungen.txt, dasselbe Format wie Settings.cs: gleiche Zeilen, gleiche Reihenfolge, gleiche Zahlen.
//! Zeilen, die sich nicht lesen lassen, werden einzeln uebersprungen.

use std::{fs, io, path::{Path, PathBuf}};

pub const KALIBRIERUNG: f64 = 106.0;
pub const RAUM_KALIBRIERUNG: f64 = 100.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Einstellungen {
    pub kalibrierung: f64,
    pub raum_kalibrierung: f64,
    pub raum: Option<String>,
    pub absenken: f64,
}

impl Default for Einstellungen {
    fn default() -> Self {
        Self { kalibrierung: KALIBRIERUNG, raum_kalibrierung: RAUM_KALIBRIERUNG, raum: None, absenken: 0.0 }
    }
}

/// Wie double.ToString(InvariantCulture) unter .NET Framework: hoechstens 15 gueltige Stellen.
pub fn zahl(v: f64) -> String {
    let g: f64 = format!("{v:.14e}").parse().unwrap_or(v);
    if g == 0.0 { "0".into() } else { format!("{g}") }
}

fn lies_zahl(t: &str) -> Option<f64> {
    if !t.bytes().any(|b| b.is_ascii_digit()) { return None }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}


impl Einstellungen {
    pub fn aus_text(text: &str) -> Self {
        let mut s = Self::default();
        for zeile in text.trim_start_matches('\u{feff}').split(['\r', '\n']) {
            let Some((key, wert)) = zeile.split_once('=') else { continue };
            let wert = wert.trim();
            let z = lies_zahl(wert);
            match key {
                "Kalibrierung" => if let Some(z) = z { s.kalibrierung = z },
                "RaumKalibrierung" => if let Some(z) = z { s.raum_kalibrierung = z },
                "Raum" if !wert.is_empty() => s.raum = Some(wert.into()),
                "Absenken" => if let Some(z) = z { s.absenken = z.clamp(-40.0, 0.0) },
                _ => {}
            }
        }
        s
    }

    pub fn als_text(&self) -> String {
        let mut t = format!("Kalibrierung={}\r\n", zahl(self.kalibrierung));
        if let Some(r) = &self.raum { t += &format!("Raum={r}\r\n") }
        // Bleibt auch bei ausgeschaltetem Raumpegel stehen, damit Wiedereinschalten sie behaelt.
        if self.raum.is_some() || self.raum_kalibrierung != RAUM_KALIBRIERUNG { t += &format!("RaumKalibrierung={}\r\n", zahl(self.raum_kalibrierung)) }
        if self.absenken < 0.0 { t += &format!("Absenken={}\r\n", zahl(self.absenken)) }
        t
    }

    pub fn laden(datei: &Path) -> Self {
        fs::read(datei).map(|b| Self::aus_text(&String::from_utf8_lossy(&b))).unwrap_or_default()
    }

    pub fn speichern(&self, datei: &Path) -> io::Result<()> {
        if let Some(d) = datei.parent() { fs::create_dir_all(d)? }
        fs::write(datei, self.als_text())
    }
}

/// Ohne KP_ECHT entsteht immer die Testfassung: eigener Daten- und Programmordner, kein Autostart, kein Setup am echten Ort. Nur Paket.ps1 setzt KP_ECHT.
pub const TESTFASSUNG: bool = option_env!("KP_ECHT").is_none();
const NAME: &str = if TESTFASSUNG { "Kopfhoererpegel-Rust-Test" } else { "Kopfhoererpegel" };

pub fn ordner() -> PathBuf {
    if let Some(p) = std::env::var_os("KP_ORDNER") { return p.into() }
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(NAME)
}

pub fn programmordner() -> PathBuf {
    if TESTFASSUNG { return ordner().join("programm") }
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs").join(NAME)
}

pub fn datei() -> PathBuf { ordner().join("einstellungen.txt") }
