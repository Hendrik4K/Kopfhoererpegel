//! Das Ohr in der Taskleiste: Bild (wie RenderTray im Original, dieselbe Bibliothek) und Symbolverwaltung.

use crate::{farben::*, gdi::*, messung::Messwert, pegel::{status, Status}, register};
use std::{collections::HashMap, time::Instant};
use windows::Win32::{Foundation::*, UI::{Shell::*, WindowsAndMessaging::*}};

/// 64er Raster, vierfach gross gezeichnet und verkleinert. `punkte` 0 = matt, 1 = volle Farbe.
pub fn bild(groesse: i32, s: Status, punkte: [f64; 3], hell: bool) -> Bild {
    let gross = Bild::neu(groesse * 4, groesse * 4);
    {
        let g = Zeichner::auf(&gross);
        g.glatt();
        let u = (groesse * 4) as f32 / 64.0;
        g.skalieren(u, u);
        let mut tinte = if hell { rgb(0x1A, 0x1A, 0x1A) } else { WEISS };
        if s == Status::Aus { tinte = mit_alpha(0x8C, tinte) } // AirPods weg: ein mattes Ohr
        let m = g.merken();
        g.schieben(30.0, 26.0);
        g.skalieren(1.1, 1.1);
        g.schieben(-30.0, -26.0);
        ohr(&g, &Stift::rund(tinte, if groesse <= 20 { 6.4 } else { 5.2 }));
        g.zurueck(m);

        let c = farbe(if s == Status::Stille { Status::Ok } else { s });
        let frei = argb(0, 255, 255, 255);
        if s == Status::SehrLaut {
            // Rotes Warndreieck; ein durchsichtiger Rand trennt es vom Ohr, auf jeder Taskleiste.
            let d = [p(47.0, 26.5), p(60.0, 50.0), p(34.0, 50.0)];
            g.ersetzen(true);
            g.vieleck(&Pinsel::neu(frei), &d);
            g.vieleck_rand(&Stift::rund(frei, 9.0), &d);
            g.ersetzen(false);
            g.vieleck(&Pinsel::neu(c), &d);
            g.vieleck_rand(&Stift::rund(c, 3.0), &d);
            let k = Stift::rund(DUNKEL, 3.8);
            g.linie(&k, p(47.0, 34.5), p(47.0, 41.5));
            g.linie(&k, p(47.0, 46.0), p(47.0, 46.2));
        } else if matches!(s, Status::Ok | Status::Laut) {
            g.ersetzen(true);
            g.ellipse(&Pinsel::neu(frei), 32.0, 24.0, 30.0, 30.0);
            g.ersetzen(false);
            g.ellipse(&Pinsel::neu(c), 35.5, 27.5, 23.0, 23.0);
            let k = Stift::rund(DUNKEL, 4.2);
            if s == Status::Ok { g.linien(&k, &[p(41.5, 39.5), p(45.5, 43.5), p(52.5, 35.0)]) } else { g.linie(&k, p(47.0, 33.0), p(47.0, 40.5)); g.linie(&k, p(47.0, 45.2), p(47.0, 45.4)) }
        }
        let a = teile(c);
        for (i, v) in punkte.iter().enumerate() {
            let v = v.clamp(0.0, 1.0);
            let farbe = argb((0x55 as f64 + (255 - 0x55) as f64 * v) as u8, a[1], a[2], a[3]);
            g.ellipse(&Pinsel::neu(farbe), 9.0 + i as f32 * 17.0, 52.0, 12.0, 12.0);
        }
    }
    let klein = Bild::neu(groesse, groesse);
    let g = Zeichner::auf(&klein);
    g.bikubisch();
    g.bild(&gross, groesse, groesse);
    drop(g);
    klein
}

pub fn testbilder(dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for groesse in [16, 20, 24, 32, 64] {
        for (n, s, d) in [("Off", Status::Aus, [0.0; 3]), ("Idle", Status::Stille, [0.0; 3]), ("Ok", Status::Ok, [0.8, 0.5, 0.0]), ("Loud", Status::Laut, [1.0, 0.8, 0.4]), ("VeryLoud", Status::SehrLaut, [1.0, 1.0, 0.6])] {
            for hell in [false, true] { std::fs::write(dir.join(format!("{n}-{}-{groesse}.png", if hell { "hell" } else { "dunkel" })), bild(groesse, s, d, hell).png())? }
        }
    }
    Ok(())
}

pub const MELDUNG: u32 = WM_APP + 1;

/// Das Symbol. Jedes Bild wird einmal gezeichnet und dann wiederverwendet (es gibt nur ein paar Dutzend).
pub struct Symbol { fenster: HWND, pub sichtbar: bool, bilder: HashMap<i64, HICON>, schluessel: i64, icon: HICON, pub takt: f64, hell: Option<(Instant, bool)> }
impl Symbol {
    pub fn neu(fenster: HWND) -> Self { Self { fenster, sichtbar: false, bilder: HashMap::new(), schluessel: -1, icon: HICON::default(), takt: 0.5, hell: None } }

    fn daten(&self) -> NOTIFYICONDATAW { NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.fenster, uID: 1, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP, uCallbackMessage: MELDUNG, hIcon: self.icon, ..Default::default() } }

    /// true, wenn Windows es angenommen hat (kurz nach der Anmeldung gibt es evtl. noch keine Taskleiste).
    pub fn zeigen(&mut self, an: bool) {
        self.sichtbar = an;
        unsafe { let _ = Shell_NotifyIconW(if an { NIM_ADD } else { NIM_DELETE }, &self.daten()); }
    }
    /// Der Explorer wurde neu gestartet.
    pub fn wieder(&mut self) { if self.sichtbar { self.zeigen(true) } }

    fn helle_leiste(&mut self) -> bool {
        if let Some((t, h)) = self.hell { if t.elapsed().as_secs() < 5 { return h } }
        let h = register::lesen_zahl(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "SystemUsesLightTheme") == Some(1);
        self.hell = Some((Instant::now(), h));
        h
    }

    /// Drei Punkte unter dem Ohr; welche mit dem Takt pulsieren, haengt vom Status ab.
    pub fn bewegen(&mut self, r: &Messwert) {
        let s = status(r.verbunden, r.pegel);
        let spielt = !matches!(s, Status::Aus | Status::Stille);
        let ab = if spielt && !r.schnell.is_nan() { r.schnell - r.pegel } else { -4.0 };
        let k = (0.5 + ab / 8.0).clamp(0.0, 1.0);
        self.takt += (k - self.takt) * if k > self.takt { 0.9 } else { 0.45 };
        let (stark, sachte) = (0.25 + 0.75 * stufe(self.takt, 4), 0.6 + 0.4 * stufe(self.takt, 5));
        let d = match s { Status::Ok => [sachte, stark, 0.0], Status::Laut => [1.0, sachte, stark], Status::SehrLaut => [1.0, 1.0, stark], _ => [0.0; 3] };
        let hell = self.helle_leiste();
        let groesse = unsafe { GetSystemMetrics(SM_CXSMICON) };
        let mut key = (s as i64 * 2 + hell as i64) * 256 + groesse as i64;
        for x in d { key = key * 32 + (x * 20.0).round_ties_even() as i64 }
        if key == self.schluessel { return }
        self.schluessel = key;
        if !self.bilder.contains_key(&key) {
            if self.bilder.len() > 400 { let jetzt = self.icon; self.bilder.retain(|_, i| { let b = *i == jetzt; if !b { unsafe { let _ = DestroyIcon(*i); } } b }) }
            self.bilder.insert(key, bild(groesse, s, d, hell).symbol());
        }
        self.icon = self.bilder[&key];
        if self.sichtbar { unsafe { let _ = Shell_NotifyIconW(NIM_MODIFY, &self.daten()); } }
    }

    /// Lage des Symbols auf dem Bildschirm.
    pub fn lage(&self) -> Option<RECT> {
        let id = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: self.fenster, uID: 1, ..Default::default() };
        unsafe { Shell_NotifyIconGetRect(&id).ok() }
    }
}
impl Drop for Symbol { fn drop(&mut self) { if self.sichtbar { self.zeigen(false) } for i in self.bilder.values() { unsafe { let _ = DestroyIcon(*i); } } } }
