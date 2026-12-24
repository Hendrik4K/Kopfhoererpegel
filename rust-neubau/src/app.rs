//! Das laufende Programm (Program.cs): Ohr in der Taskleiste, Karte bei Mauszeiger, Linksklick heftet an, Rechtsklick zeigt
//! die Einstellungen. Ein Thread fuer Fenster und Bewegungen, je einer fuer Messung, Absenken und "gekoppelt?".

use crate::{
    airpods, einstellungen::{self, Einstellungen, TESTFASSUNG}, geraete, karte::*, malen::*, messung::*,
    pegel::{status, Status}, register, taskleiste::{self, Symbol}, ton::Absenkdienst, updates, version::Version, zeit,
};
use std::{cell::RefCell, collections::VecDeque, io::Write as _, rc::Rc, sync::{atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst}, Arc, Mutex}, thread, time::{Duration, Instant, SystemTime}};
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, Media::Audio::*, System::{LibraryLoader::GetModuleHandleW, Threading::*}, UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

const ZEIGEN: u32 = WM_APP + 2;
const ENDE: u32 = WM_APP + 3;
const NEUSTART: u32 = WM_APP + 4;
const BEENDEN: u32 = WM_APP + 5;
const TAKT: usize = 1;
const FEIN: usize = 2;

pub fn mutex_name() -> &'static str { if TESTFASSUNG { "Hendrik4K.Kopfhoererpegel.RustTest" } else { "Hendrik4K.Kopfhoererpegel" } }

pub fn protokoll(t: &str) {
    let d = einstellungen::ordner();
    let _ = std::fs::create_dir_all(&d);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("fehler.log")) { let _ = write!(f, "{}  {t}\r\n\r\n", zeit::jetzt(SystemTime::now())); }
}

/// Alles hinter der Karte: Messung, Absenken, Einstellungen.
pub struct Kern { messer: Messer, absenken: Absenkdienst, weg: AtomicBool, demo: bool, fenster: AtomicIsize, autostart_test: AtomicBool, sichern: Mutex<()> }

impl Kern {
    fn wert(&self) -> Messwert { if self.demo { demo_wert() } else { self.messer.wert() } }
    fn melden(&self, m: u32) { unsafe { let _ = PostMessageW(Some(HWND(self.fenster.load(SeqCst) as _)), m, WPARAM(0), LPARAM(0)); } }
}

/// Liedaehnlicher Pegel zwischen etwa 65 und 92 dB, zum Ansehen ohne Ton.
fn demo_wert() -> Messwert {
    let pegel = |t: f64| 78.0 + 9.0 * (t / 6.0).sin() + 3.0 * (t * 1.7).sin() + 2.0 * (t * 4.3).sin();
    let t = SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64() % 86400.0;
    Messwert { verbunden: true, geraet: "AirPods Pro 3".into(), lautstaerke: 62.0, pegel: pegel(t), schnell: pegel(t) - 3.0 + 9.0 * (t * std::f64::consts::PI * 2.1).sin().max(0.0).powi(6), ..Default::default() }
}

impl Umfeld for Kern {
    fn autostart(&self) -> bool { if TESTFASSUNG { self.autostart_test.load(SeqCst) } else { register::lesen(register::RUN, "Kopfhoererpegel").is_some() } }
    fn setze_autostart(&self, an: bool) {
        if TESTFASSUNG { self.autostart_test.store(an, SeqCst); return }
        if an { if let Ok(p) = std::env::current_exe() { register::setzen(register::RUN, "Kopfhoererpegel", &format!("\"{}\" --autostart", p.display())); } } else { register::loeschen(register::RUN, "Kopfhoererpegel"); }
    }
    fn kalibrierung(&self) -> f64 { let raum = self.wert().raum; let v = self.messer.vorgabe.lock().unwrap(); if raum { v.raum_kalibrierung } else { v.kalibrierung } }
    fn setze_kalibrierung(&self, k: f64) { let raum = self.wert().raum; let mut v = self.messer.vorgabe.lock().unwrap(); if raum { v.raum_kalibrierung = k } else { v.kalibrierung = k } }
    fn kalibrierung_standard(&self) -> f64 { if self.wert().raum { einstellungen::RAUM_KALIBRIERUNG } else { einstellungen::KALIBRIERUNG } }
    fn speichern(&self) {
        let _g = self.sichern.lock().unwrap();
        let v = self.messer.vorgabe.lock().unwrap().clone();
        let e = Einstellungen { kalibrierung: v.kalibrierung, raum: v.raum, raum_kalibrierung: v.raum_kalibrierung, absenken: self.absenken.betrag(), ..Default::default() };
        if let Err(f) = e.speichern(&einstellungen::datei()) { protokoll(&f.to_string()) }
    }
    fn mikrofone(&self) -> Vec<String> {
        geraete::aufzaehler().map(|en| mikrofone(&en)).unwrap_or_default()
    }
    fn raumgeraet(&self) -> Option<String> { self.messer.vorgabe.lock().unwrap().raum.clone() }
    fn setze_raumgeraet(&self, n: &str) { self.messer.vorgabe.lock().unwrap().raum = Some(n.into()); self.speichern() }
    fn absenken(&self) -> f64 { self.absenken.betrag() }
    fn setze_absenken(&self, v: f64) { self.absenken.setze_betrag(v) }
    fn sprecher(&self) -> Option<String> { self.absenken.sprecher() }
    fn kann_verbinden(&self) -> bool { self.weg.load(SeqCst) }
    fn versuch(&self) -> u32 { airpods::VERSUCH.load(SeqCst) }
    fn hinweis(&self) -> Option<&'static str> { airpods::hinweis() }
    fn verbinden(&self, an: bool) -> bool {
        // Die Testfassung veraendert keine echte Bluetooth-Verbindung.
        if TESTFASSUNG { thread::sleep(Duration::from_secs(3)); return false }
        if an { let ok = airpods::verbinden(); if ok { self.weg.store(false, SeqCst) } ok } else { self.weg.store(true, SeqCst); airpods::trennen() }
    }
    fn sucht_updates(&self) -> bool { !self.demo }
    fn neueste_version(&self) -> Option<Version> { updates::neueste() }
    fn einspielen(&self) -> bool { updates::einspielen().map_err(|e| protokoll(&e.to_string())).is_ok() }
    fn beenden(&self) { self.melden(BEENDEN) }
    fn neu_starten(&self) { self.melden(NEUSTART) }
}

/// Fuer die Pruefung des Setups: verbundene AirPods und die Mikrofone, das Standardmikrofon zuerst.
pub fn airpods_und_mikrofone() -> (Option<String>, Vec<String>) {
    let Ok(en) = geraete::aufzaehler() else { return (None, vec![]) };
    (geraete::liste(&en, eRender, DEVICE_STATE_ACTIVE).into_iter().find(|g| g.ist_airpods()).map(|g| g.kurz()), mikrofone(&en))
}
fn mikrofone(en: &IMMDeviceEnumerator) -> Vec<String> {
    let s = geraete::standard(en, eCapture, eConsole);
    let mut v: Vec<_> = geraete::liste(en, eCapture, DEVICE_STATE_ACTIVE).into_iter().filter(|g| !g.name.is_empty() && !g.enthaelt("airpods")).collect();
    v.sort_by_key(|g| Some(&g.id) != s.as_ref());
    v.into_iter().map(|g| g.name).collect()
}

struct App {
    kern: Arc<Kern>, maler: Rc<Maler>, karte: Karte, leinwand: Option<Leinwand>, grund: Option<Hintergrund>, grund_hoehe: f32, symbol: Symbol,
    fenster: HWND, skala: f32, mitte_x: i32, unten: i32, // Karte: linke Kante und Unterkante in Bildpunkten
    formen: Vec<Form>, gemalt: (f32, f32), gezeigt: (u8, i32, i32, i32),
    uhr: Instant, draussen: Option<f64>, bleibt: bool, klick_gehalten: bool, weg_durch_maus: bool, taste_war: bool, hinweis_bis: f64,
    bild: u32, langsam: bool, fein: bool, spur: VecDeque<POINT>, auf_symbol: Option<POINT>, doppelt: bool, neue_leiste: u32, anheben_bis: Option<Instant>, anheben_naechster: Instant,
}

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

/// Bearbeitet eine Nachricht mit der App. Kommt waehrenddessen eine weitere herein (z. B. beim Zeigen), wird sie ausgelassen.
fn mit<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> { APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }

fn maus_ort() -> POINT { let mut p = POINT::default(); unsafe { let _ = GetCursorPos(&mut p); } p }
fn maustaste() -> bool { unsafe { ((GetAsyncKeyState(1) | GetAsyncKeyState(2) | GetAsyncKeyState(4)) as u16) & 0x8000 != 0 } }

impl App {
    fn jetzt(&self) -> f64 { self.uhr.elapsed().as_secs_f64() }
    fn px(&self, v: f32) -> i32 { (v * self.skala).ceil() as i32 }

    /// Lage der Karte auf dem Bildschirm: links, oben, rechts, unten.
    fn karte_px(&self) -> (f32, f32, f32, f32) { let h = self.karte.hoehe() * self.skala; (self.mitte_x as f32, self.unten as f32 - h, self.mitte_x as f32 + BREITE * self.skala, self.unten as f32) }
    fn maus_auf_karte(&self) -> bool { let (l, o, r, u) = self.karte_px(); let p = maus_ort(); self.karte.sichtbar && p.x as f32 >= l && (p.x as f32) < r && p.y as f32 >= o && (p.y as f32) < u }
    fn maus_unter_karte(&self) -> bool { let (l, _, r, u) = self.karte_px(); let p = maus_ort(); self.karte.sichtbar && p.x as f32 >= l && (p.x as f32) < r && p.y as f32 >= u }

    /// Windows nennt manchmal kurz eine andere Stelle fuer das Symbol. Eine Maus, die sich seither nicht bewegt hat, hat es nicht verlassen.
    fn maus_auf_symbol(&mut self) -> bool {
        let p = maus_ort();
        if self.symbol.lage().is_some_and(|r| p.x > r.left - 2 && p.x < r.right + 2 && p.y > r.top - 2 && p.y < r.bottom + 2) { self.auf_symbol = Some(p); return true }
        self.auf_symbol == Some(p)
    }
    fn auf_dem_weg(&self) -> bool { self.symbol.lage().is_none_or(|r| maus_ort().y < r.top && self.maus_unter_karte()) }
    /// Seitlich abgerutscht, aber auf dem Weg nach oben zur Karte.
    fn zur_karte(&mut self) -> bool {
        let p = maus_ort();
        self.spur.push_back(p);
        while self.spur.len() > 4 { self.spur.pop_front(); }
        let von = self.spur[0];
        let hoch = von.y - p.y;
        hoch >= 4 && hoch * 4 >= (p.x - von.x).abs() && self.maus_unter_karte()
    }

    fn oeffnen(&mut self) {
        self.weg_durch_maus = false;
        match self.symbol.lage() { Some(r) => self.zeigen_bei(r.left, r.right, r.top), None => { let p = maus_ort(); self.zeigen_bei(p.x - 8, p.x + 8, p.y - 8) } }
    }

    fn zeigen_bei(&mut self, links: i32, rechts: i32, oben: i32) {
        let r = self.kern.wert();
        self.karte.auffrischen(&r);
        self.karte.bewegen(&r);
        let frisch = !self.karte.sichtbar || self.karte.deckkraft < 0.05;
        if !self.karte.sichtbar { self.karte.deckkraft = 0.0; self.karte.sofort() }
        let mut frei = RECT::default();
        unsafe { let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut frei as *mut RECT as _), Default::default()); }
        let (b, a) = (BREITE * self.skala, 8.0 * self.skala);
        let x = ((links + rechts) as f32 / 2.0 - b / 2.0).min(frei.right as f32 - b - a).max(frei.left as f32 + a);
        self.mitte_x = x.round() as i32;
        self.unten = (frei.bottom.min(oben) as f32 - 12.0 * self.skala).round() as i32;
        self.karte.sichtbar = true;
        if frisch { self.dahinter(); self.karte.intro_neu() }
        self.karte.einblenden();
        self.karte.blendschritt();
        self.malen();
        unsafe { let _ = ShowWindow(self.fenster, SW_SHOWNOACTIVATE); let _ = SetWindowPos(self.fenster, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        self.fein_an();
    }

    /// Bild von dem, was hinter der Karte liegt, solange sie noch unsichtbar ist.
    fn dahinter(&mut self) {
        let (l, o, ..) = self.karte_px();
        let (rand, hoch) = (self.px(UNSCHAERFE), self.px(WACHSRAUM));
        let (b, h) = (self.px(BREITE) + 2 * rand, self.px(self.karte.hoehe()) + 2 * rand + hoch);
        let Some(f) = Flaeche::neu(b, h) else { return };
        unsafe {
            let s = GetDC(None);
            let ok = BitBlt(f.dc, 0, 0, b, h, Some(s), l as i32 - rand, o as i32 - rand - hoch, SRCCOPY).is_ok();
            ReleaseDC(None, s);
            if !ok { return }
        }
        self.grund = Some(Hintergrund::neu(f.punkte(), b as usize, h as usize, (-rand as f32 / self.skala, -(rand + hoch) as f32 / self.skala), self.skala));
        self.grund_hoehe = self.karte.hoehe();
        self.formen.clear();
    }

    fn malen(&mut self) {
        if !self.karte.sichtbar { return }
        let formen = self.karte.bauen();
        let h = self.karte.hoehe();
        if self.leinwand.is_none() { self.leinwand = Leinwand::neu(&self.maler, BREITE, Karte::HOECHSTENS, self.skala) }
        let Some(l) = &mut self.leinwand else { return };
        let (hp, bp) = ((h * self.skala).ceil(), (BREITE * self.skala).ceil() as i32);
        let neu = self.formen != formen || self.gemalt != (h, 1.0);
        if neu {
            // Die Karte waechst an ihrer Oberkante, das Bild dahinter wandert mit ihr.
            if let Some(g) = &mut self.grund { g.ecke.1 += h - self.grund_hoehe; self.grund_hoehe = h }
            // Die Karte steht am unteren Rand der Flaeche.
            let y = l.flaeche.h as f32 - h * self.skala;
            if let Err(e) = l.malen(&self.maler, &formen, 0.0, y, BREITE, h, self.karte.ecke(), self.grund.as_ref(), None) { protokoll(&e.message()); self.leinwand = None; return }
            self.formen = formen;
            self.gemalt = (h, 1.0);
        }
        let a = (self.karte.deckkraft * 255.0).round() as u8;
        let lage = (a, self.mitte_x, self.unten, hp as i32);
        if !neu && lage == self.gezeigt { return }
        self.gezeigt = lage;
        unsafe {
            let ziel = POINT { x: self.mitte_x, y: self.unten - hp as i32 };
            let quelle = POINT { x: 0, y: l.flaeche.h - hp as i32 };
            let gross = SIZE { cx: bp, cy: hp as i32 };
            let m = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: a, AlphaFormat: AC_SRC_ALPHA as u8 };
            let _ = UpdateLayeredWindow(self.fenster, None, Some(&ziel), Some(&gross), Some(l.flaeche.dc), Some(&quelle), COLORREF(0), Some(&m), ULW_ALPHA);
        }
    }

    fn fein_an(&mut self) { if !self.fein && self.karte.in_bewegung() { self.fein = true; unsafe { SetTimer(Some(self.fenster), FEIN, 15, None); } } }
    fn fein_schritt(&mut self) {
        self.karte.blasenschritt();
        self.karte.blendschritt();
        if !self.karte.sichtbar { self.verstecken() } else { self.malen() }
        if !self.karte.in_bewegung() { self.fein = false; unsafe { let _ = KillTimer(Some(self.fenster), FEIN); } }
    }
    fn verstecken(&mut self) {
        unsafe { let _ = ShowWindow(self.fenster, SW_HIDE); }
        // Zu: das grosse Bild und der Hintergrund werden nicht gebraucht.
        self.leinwand = None;
        self.grund = None;
        self.formen.clear();
        self.gezeigt = Default::default();
    }

    /// Vier Sekunden Karte: mit AirPods ueber dem Ohr, ohne unten rechts mit "Kopfhoererpegel laeuft".
    fn kurz_zeigen(&mut self) {
        if self.karte.sichtbar && !self.karte.blendet_aus { return }
        self.karte.zeige(false, true);
        self.karte.setze_startet(true);
        self.hinweis_bis = self.jetzt() + 4.0;
        self.draussen = None;
        if self.symbol.sichtbar { self.oeffnen(); return }
        let mut frei = RECT::default();
        unsafe { let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut frei as *mut RECT as _), Default::default()); }
        self.zeigen_bei(frei.right - 160, frei.right - 160, frei.bottom);
    }

    fn symbol_bewegen(&mut self, r: &Messwert) {
        // Nicht verbunden: gar kein Symbol. Gekoppelte, die nur gerade weg sind, behalten ein mattes Ohr zum Verbinden.
        let zeigen = status(r.verbunden, r.pegel) != Status::Aus || self.kern.weg.load(SeqCst);
        self.symbol.bewegen(r);
        if self.symbol.sichtbar != zeigen {
            self.symbol.zeigen(zeigen);
            if !zeigen { self.karte.ausblenden(false); self.fein_an() }
            if zeigen && crate::setup::symbol_offen() { self.anheben_bis = Some(Instant::now() + Duration::from_secs(30)) }
        }
        if let Some(bis) = self.anheben_bis {
            if Instant::now() >= self.anheben_naechster {
                self.anheben_naechster = Instant::now() + Duration::from_secs(1);
                // Windows kennt das Symbol erst, nachdem es einmal da war; danach neu hinzufuegen, damit es die Einstellung liest.
                if crate::setup::symbol_anheben() { self.symbol.zeigen(false); self.symbol.zeigen(true); self.anheben_bis = None } else if Instant::now() > bis { self.anheben_bis = None }
            }
        }
    }

    fn takt(&mut self) {
        let r = self.kern.wert();
        let dt = if self.langsam { 0.25 } else { 0.033 };
        self.karte.setze_raum(r.raum);
        self.symbol_bewegen(&r);
        // Karte zu und nichts spielt: es bewegt sich nichts, vier Blicke je Sekunde genuegen.
        let ruhe = !self.karte.sichtbar && (!self.symbol.sichtbar || r.pegel.is_nan()) && self.symbol.takt < 0.02;
        if ruhe != self.langsam { self.langsam = ruhe; unsafe { SetTimer(Some(self.fenster), TAKT, if ruhe { 250 } else { 33 }, None); } }
        if !self.karte.sichtbar { self.karte.beobachten(&r, dt); self.taste_war = maustaste(); self.klick_gehalten = self.taste_war; return }

        self.maus_melden();
        self.karte.bewegen(&r);
        if self.bild % 8 == 0 { self.karte.auffrischen(&r) }
        self.bild = self.bild.wrapping_add(1);
        self.verhalten();
        self.malen();
        self.fein_an();
    }

    fn verhalten(&mut self) {
        let jetzt = self.jetzt();
        let auf_karte = self.maus_auf_karte();
        let drauf = self.maus_auf_symbol() || auf_karte || self.karte.zieht();
        let unterwegs = self.zur_karte() && self.draussen.is_none_or(|t| jetzt - t < 1.0);
        // Eine angeheftete Karte geht mit einem Klick irgendwo anders hin, wie die Flyouts von Windows.
        let taste = maustaste();
        let daneben = taste && !self.taste_war && !drauf;
        self.taste_war = taste;
        if self.karte.angeheftet && daneben && !self.karte.blendet_aus { self.karte.ausblenden(false); return }
        if self.karte.blendet_aus && self.weg_durch_maus && (drauf || unterwegs) { self.oeffnen(); if drauf { self.draussen = None } return }
        // Ein Klick auf die Karte zaehlt wie einer auf das Ohr.
        if taste && !self.klick_gehalten && auf_karte && !self.karte.einstellungen && !self.karte.blendet_aus { self.karte.angeheftet = true }
        self.klick_gehalten = taste;
        if self.bleibt || self.karte.blendet_aus || jetzt < self.hinweis_bis { return }
        if drauf { self.draussen = None; return }
        let seit = *self.draussen.get_or_insert(jetzt);
        if unterwegs { return }
        // Vom Symbol weg geht der Pegel sofort; nur der Weg zur Karte und die Einstellungen bekommen einen Moment.
        let frist = if self.karte.angeheftet { 3.0 } else if self.karte.einstellungen { 0.5 } else if self.auf_dem_weg() { 0.3 } else { 0.0 };
        if jetzt - seit >= frist { self.weg_durch_maus = true; let s = !self.karte.einstellungen; self.karte.ausblenden(s) }
    }

    fn maus_melden(&mut self) {
        let (l, o, ..) = self.karte_px();
        let p = maus_ort();
        let drin = self.maus_auf_karte() || self.karte.zieht();
        self.karte.maus(drin.then_some(((p.x as f32 - l) / self.skala, (p.y as f32 - o) / self.skala)));
    }

    fn symbol_maus(&mut self, m: u32) {
        match m {
            WM_MOUSEMOVE => {
                // Eine spaete Nachricht, nachdem die Maus schon weg ist, holt die verschwindende Karte nicht zurueck.
                if self.karte.blendet_aus && self.symbol.lage().is_some() && !self.maus_auf_symbol() { return }
                if !self.karte.sichtbar || self.karte.blendet_aus { self.oeffnen() }
                self.draussen = None;
            }
            WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK => self.doppelt = true,
            WM_RBUTTONUP | WM_LBUTTONUP => {
                if std::mem::take(&mut self.doppelt) { return }
                let sofort = !self.karte.sichtbar || self.karte.blendet_aus;
                if m == WM_RBUTTONUP { self.karte.angeheftet = false; self.karte.zeige(true, sofort); self.oeffnen(); return }
                if self.karte.angeheftet && !self.karte.einstellungen { self.karte.ausblenden(false); self.fein_an(); return }
                self.karte.zeige(false, sofort);
                self.oeffnen();
                self.karte.angeheftet = true;
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn fensterproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_TIMER => { if w.0 == TAKT { mit(App::takt); } else { mit(App::fein_schritt); } return LRESULT(0) }
        taskleiste::MELDUNG => { mit(|a| a.symbol_maus(l.0 as u32)); return LRESULT(0) }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize), // Klicks nehmen dem Fenster, in dem man arbeitet, nie den Fokus
        WM_MOUSEMOVE => { mit(|a| { a.maus_melden(); a.malen() }); return LRESULT(0) }
        WM_LBUTTONDOWN => { mit(|a| { a.maus_melden(); a.karte.maus_ab(); if a.karte.zieht() { SetCapture(h); } a.malen() }); return LRESULT(0) }
        WM_LBUTTONUP => { mit(|a| { a.maus_melden(); let _ = ReleaseCapture(); a.karte.maus_auf(); a.malen(); a.fein_an() }); return LRESULT(0) }
        WM_MOUSEWHEEL => { mit(|a| { a.maus_melden(); a.karte.rad((w.0 >> 16) as i16 as f32 / 120.0); a.malen() }); return LRESULT(0) }
        WM_SETCURSOR => {
            let z = mit(|a| a.karte.zeiger()).unwrap_or(Zeiger::Pfeil);
            if let Ok(c) = LoadCursorW(None, match z { Zeiger::Hand => IDC_HAND, Zeiger::Schieben => IDC_SIZEWE, Zeiger::Pfeil => IDC_ARROW }) { SetCursor(Some(c)); }
            return LRESULT(1)
        }
        ZEIGEN => { mit(App::kurz_zeigen); return LRESULT(0) }
        BEENDEN | NEUSTART | ENDE => {
            mit(|a| {
                if a.symbol.sichtbar { a.symbol.zeigen(false) }
                if m == NEUSTART { a.kern.absenken.beenden(); if let Ok(p) = std::env::current_exe() { let mut c = std::process::Command::new(p); c.arg("--restart"); if a.kern.demo { c.arg("--demo"); } let _ = c.spawn(); } }
            });
            PostQuitMessage(0);
            return LRESULT(0)
        }
        WM_ENDSESSION if w.0 != 0 => { mit(|a| a.kern.absenken.beenden()); return LRESULT(0) }
        _ => {}
    }
    if mit(|a| a.neue_leiste == m && m != 0) == Some(true) { mit(|a| a.symbol.wieder()); return LRESULT(0) }
    DefWindowProcW(h, m, w, l)
}

fn ereignis(n: &str) -> HANDLE { unsafe { CreateEventW(None, false, false, &HSTRING::from(format!("{}.{n}", mutex_name()))).unwrap_or_default() } }

pub fn lauf(args: &[String]) -> i32 {
    let hat = |s: &str| args.iter().any(|a| a == s);
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let Ok(einmal) = CreateMutexW(None, false, &HSTRING::from(mutex_name())) else { return 1 };
        // Nach "Neu starten" wartet die neue Instanz auf die alte. Ein zweiter Start bittet nur die laufende, sich zu zeigen.
        let (zeigen, ende) = (ereignis("Zeigen"), ereignis("Beenden"));
        let w = WaitForSingleObject(einmal, if hat("--restart") { 10_000 } else { 0 });
        if w != WAIT_OBJECT_0 && w != WAIT_ABANDONED { let _ = SetEvent(zeigen); return 0 }
        geraete::com();
        std::panic::set_hook(Box::new(|i| protokoll(&i.to_string())));

        let e = Einstellungen::laden(&einstellungen::datei());
        let demo = hat("--demo");
        let kern = Arc::new(Kern {
            messer: Messer::starten(Vorgabe { kalibrierung: e.kalibrierung, raum: e.raum.clone().filter(|_| !demo), raum_kalibrierung: e.raum_kalibrierung }),
            // Laeuft auch ausgeschaltet kurz an, falls ein frueherer Lauf leise Lautstaerken hinterliess (absenken.txt).
            absenken: Absenkdienst::starten(e.absenken, einstellungen::ordner().join("absenken.txt"), demo),
            weg: AtomicBool::new(false), demo, fenster: AtomicIsize::new(0), autostart_test: AtomicBool::new(true), sichern: Mutex::new(()),
        });
        // Aeltere Autostart-Eintraege hatten noch kein --autostart.
        if !TESTFASSUNG && kern.autostart() { kern.setze_autostart(true) }

        let modul = GetModuleHandleW(None).unwrap_or_default();
        let klasse = w!("Kopfhoererpegel.Karte");
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DBLCLKS, lpfnWndProc: Some(fensterproc), hInstance: modul.into(), lpszClassName: klasse, ..Default::default() });
        let Ok(fenster) = CreateWindowExW(WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, klasse, w!("Kopfhörerpegel"), WS_POPUP, 0, 0, 1, 1, None, None, Some(modul.into()), None) else { return 1 };
        kern.fenster.store(fenster.0 as isize, SeqCst);
        let maler = match Maler::neu() { Ok(m) => Rc::new(m), Err(e) => { protokoll(&e.message()); return 1 } };
        let app = App {
            karte: Karte::neu(kern.clone(), maler.clone()), kern: kern.clone(), maler, leinwand: None, grund: None, grund_hoehe: 0.0, symbol: Symbol::neu(fenster), fenster,
            skala: GetDpiForSystem() as f32 / 96.0, mitte_x: 0, unten: 0, formen: vec![], gemalt: (0.0, 0.0), gezeigt: Default::default(), uhr: Instant::now(), draussen: None,
            bleibt: hat("--show"), klick_gehalten: false, weg_durch_maus: false, taste_war: false, hinweis_bis: f64::NEG_INFINITY, bild: 0, langsam: false, fein: false,
            spur: VecDeque::new(), auf_symbol: None, doppelt: false, neue_leiste: RegisterWindowMessageW(w!("TaskbarCreated")), anheben_bis: None, anheben_naechster: Instant::now(),
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        if TESTFASSUNG { startzeit() }

        if !demo {
            airpods::saeubern(&airpods::protokolldatei()); // Zeilen aelterer Fassungen
            let k = kern.clone();
            let _ = thread::Builder::new().name("Gekoppelt".into()).stack_size(256 * 1024).spawn(move || gekoppelt(&k));
        }
        SetTimer(Some(fenster), TAKT, 33, None);
        if hat("--show") { mit(|a| { a.oeffnen(); a.karte.angeheftet = true }); }
        // Von Hand gestartet (nicht durch Windows oder "Neu starten"): die Karte kurz zeigen.
        else if !hat("--autostart") && !hat("--restart") { let _ = PostMessageW(Some(fenster), ZEIGEN, WPARAM(0), LPARAM(0)); }
        let (z, e, f) = (zeigen.0 as isize, ende.0 as isize, fenster.0 as isize);
        thread::spawn(move || loop {
            let (z, e, f) = (HANDLE(z as _), HANDLE(e as _), HWND(f as _));
            let w = WaitForMultipleObjects(&[z, e], false, INFINITE);
            let _ = PostMessageW(Some(f), if w == WAIT_OBJECT_0 { ZEIGEN } else { ENDE }, WPARAM(0), LPARAM(0));
            if w != WAIT_OBJECT_0 { return }
        });

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
        APP.with(|a| drop(a.borrow_mut().take()));
        kern.absenken.beenden(); // jede abgesenkte Lautstaerke zurueck
        let _ = ReleaseMutex(einmal);
    }
    0
}

/// Gibt es gekoppelte AirPods, die gerade nicht verbunden sind? Dann bleibt das Ohr stehen und bietet "Jetzt verbinden" an.
fn gekoppelt(k: &Kern) {
    geraete::com();
    let (mut gesehen, mut wann, mut da) = (0, Instant::now(), false);
    loop {
        if gesehen != geraete::stand() || wann.elapsed() > Duration::from_secs(60) { gesehen = geraete::stand(); wann = Instant::now(); da = airpods::gekoppelt_aber_weg() }
        let r = k.messer.wert();
        k.weg.store(da && !(r.verbunden && !r.raum), SeqCst);
        thread::sleep(Duration::from_secs(3));
    }
}

/// Nur Testfassung: wie lange der Start bis zum Symbol gedauert hat, in start.txt.
fn startzeit() {
    use std::io::Write;
    unsafe {
        let (mut a, mut b, mut c, mut d) = Default::default();
        if windows::Win32::System::Threading::GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut c, &mut d).is_err() { return }
        let jetzt = windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime();
        let z = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(einstellungen::ordner().join("start.txt")) { let _ = writeln!(f, "{}", (z(jetzt) - z(a)) / 10_000); }
    }
}
