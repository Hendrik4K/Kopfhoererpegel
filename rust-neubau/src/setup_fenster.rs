//! Das Setup im Look der Karte (SetupWindow.cs): pruefen → schnell/anpassen → ausfuehren → bestaetigen → spaeter aendern,
//! reparieren, entfernen. Alle Seiten sind gleich hoch, nichts springt. Masse in DIP, Seitenbreite 500.

use crate::{airpods, app::protokoll, einstellungen, farben::*, gdi::{mit_alpha, png_aus, rgb, Farbe}, malen::{t as txt, *}, setup::{self, *}, texte::{self, en, f, sprache_setzen, t}, version::{self, DIESE}};
use std::{cell::RefCell, collections::HashMap, path::Path, rc::Rc, sync::{mpsc::*, Arc, Mutex}, thread, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::{Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

const B: f32 = 500.0;
const FENSTER: f32 = B + 2.0 * 30.0 + 2.0 * 18.0 + 2.0;
const LINKS: f32 = 49.0; // Schattenrand 18, Rand 1, Innenabstand 30
const OBEN: f32 = 41.0;
const KOPF: f32 = 52.0;
const GRUND: Farbe = rgb(0x1C, 0x1C, 0x1E);
const FELD: Farbe = rgb(0x2C, 0x2C, 0x2E);
const TEXT2: Farbe = rgb(0xC8, 0xC8, 0xC8);
const HELLROT: Farbe = rgb(0xFF, 0x63, 0x5A);
const fn weiss(a: u8) -> Farbe { (a as u32) << 24 | 0xFFFFFF }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Sch { Start, Desktop, Auto, Symbol, Raum, Plugin, RmDaten, RmPlugin }
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Akt { Zu, Flagge(bool), Seite(Seite), Installieren, Reparieren, Aktualisieren, Uebernehmen, Aendern, Portabel, Ordner, EntfernenLos, Melden, AppAuf, Schalter(Sch), Mikro }
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Seite { Arbeitet, Einrichten, Anpassen, Verwalten, Aendern, Entfernen, Schritte, Fertig(bool), Gescheitert, Entfernt(bool, bool) }

/// Verlauf von a nach b: linear oder weich auslaufend.
#[derive(Clone, Copy)]
struct Fahrt { von: f64, nach: f64, start: Instant, ms: f64, weich: bool }
impl Fahrt {
    fn fest(v: f64, ms: f64, weich: bool) -> Self { Self { von: v, nach: v, start: Instant::now(), ms, weich } }
    fn wert(&self) -> f64 { let t = (self.start.elapsed().as_secs_f64() * 1000.0 / self.ms).min(1.0); self.von + (self.nach - self.von) * if self.weich { 1.0 - (1.0 - t).powi(3) } else { t } }
    fn hin(&mut self, v: f64) { if self.nach != v { *self = Self { von: self.wert(), nach: v, start: Instant::now(), ..*self } } }
}

#[derive(Clone, Copy, PartialEq)]
enum Zeichen { Ok, Hinweis, Fehler, Weg, Dreht }
#[derive(Clone)]
struct Zeile { text: String, zeichen: Zeichen, notiz: String, seit: Instant }

type Erg = std::result::Result<Option<String>, String>;
type Tun = Box<dyn FnOnce(&dyn Fn(String)) -> Erg + Send>;
struct Schritt { text: String, tun: Tun }
fn schritt(k: &str, tun: impl FnOnce() -> std::result::Result<Option<String>, String> + Send + 'static) -> Schritt { Schritt { text: t(k).into(), tun: Box::new(move |_| tun()) } }
fn io(r: std::io::Result<()>) -> Erg { r.map(|_| None).map_err(|e| e.to_string()) }

enum Post { Geprueft(Box<Pruefung>), Neu(String), Notiz(String), Fertig(Zeichen, String), Ende(Option<String>) }
#[derive(Clone, Copy, PartialEq)]
enum Danach { Eingerichtet { plugin: bool, lief: bool }, Entfernt { daten: bool } }

#[derive(Default)]
struct Bau { f: Vec<Form>, z: Vec<(R, Akt, Option<&'static str>)>, y: f32 }
impl Bau {
    fn dazu(&mut self, b: Bau, x: f32, y: f32) {
        self.f.push(Form::Auf(Gruppe { schub: Some((x, y)), ..gruppe(1.0) }));
        self.f.extend(b.f);
        self.f.push(Form::Zu);
        self.z.extend(b.z.into_iter().map(|(q, a, t)| (r(q.x + x, q.y + y, q.b, q.h), a, t)));
    }
}

pub struct Setup {
    m: Rc<Maler>, pub fenster: HWND, skala: f32, leinwand: Option<Leinwand>, gemalt: Vec<Form>, zonen: Vec<(R, Akt, Option<&'static str>)>, symbol: Rc<Vec<u32>>,
    modus: Option<&'static str>, pub still: bool, pub ergebnis: i32,
    seite: Seite, seit: Instant, hoehe: f32, misst: bool, beschaeftigt: bool, schluss: Option<Instant>, pub fertig: bool,
    p: Pruefung, w: Wahl, rm_daten: bool, rm_plugin: bool, plugin_ordner_da: bool, fehler: Option<String>, mikro: Option<String>,
    titel: String, zeilen: Vec<Zeile>, danach: Option<Danach>, dateien_weg: Arc<Mutex<bool>>, post: (Sender<Post>, Receiver<Post>),
    warm: HashMap<Akt, Fahrt>, schalter: HashMap<Sch, Fahrt>, melden: Fahrt, maus: Option<(f32, f32)>, gedrueckt: Option<Akt>, schwebt_seit: Option<(Akt, Instant)>, roll: f32, start: Instant,
}

impl Setup {
    fn neu(m: Rc<Maler>, modus: Option<&'static str>, skala: f32) -> Self {
        Self {
            m, fenster: HWND::default(), skala, leinwand: None, gemalt: vec![], zonen: vec![], symbol: Rc::new(crate::gdi::app_symbol(104)), modus, still: false, ergebnis: 0,
            seite: Seite::Arbeitet, seit: Instant::now(), hoehe: 0.0, misst: false, beschaeftigt: false, schluss: None, fertig: false,
            p: Default::default(), w: Default::default(), rm_daten: false, rm_plugin: false, plugin_ordner_da: false, fehler: None, mikro: None,
            titel: String::new(), zeilen: vec![], danach: None, dateien_weg: Arc::new(Mutex::new(true)), post: channel(),
            warm: HashMap::new(), schalter: HashMap::new(), melden: Fahrt::fest(0.0, 240.0, true), maus: None, gedrueckt: None, schwebt_seit: None, roll: 0.0, start: Instant::now(),
        }
    }
    fn fensterhoehe(&self) -> f32 { OBEN + KOPF + 18.0 + self.hoehe + 24.0 + 1.0 + 18.0 }

    // ---- Bausteine ----

    fn h(&self, x: &T) -> f32 { self.m.mass(x).1.round() }
    fn titelzeile(&self, b: &mut Bau, text: &str, mittig: bool) { let x = txt(text, 19.0).fett(); let (br, _) = self.m.mass(&x); let h = self.h(&x); b.f.push(Form::Text(if mittig { (B - br) / 2.0 } else { 0.0 }, b.y, x, WEISS)); b.y += h + 10.0 }
    fn absatz(&self, b: &mut Bau, text: &str, mittig: bool) { let mut x = txt(text, 14.0).umbruch(B); if mittig { x.lage = Lage::Mitte } let h = self.h(&x); b.f.push(Form::Text(0.0, b.y, x, TEXT2)); b.y += h + 6.0 }

    fn zeichen(&self, f: &mut Vec<Form>, x: f32, y: f32, z: Zeichen) {
        let m = (x + 11.0, y + 11.0);
        let zug = |p: &[(f32, f32)], b: f32| Form::Zug(p.iter().map(|q| (x + q.0, y + q.1)).collect(), b, DUNKEL);
        if z == Zeichen::Dreht { let w = (self.start.elapsed().as_secs_f32() / 0.9 * 360.0) % 360.0; f.push(Form::Bogen(m, 9.0, if self.misst { 0.0 } else { w } - 90.0, 270.0, 2.2, GRAU)); return }
        f.push(Form::Kreis(m, 11.0, match z { Zeichen::Ok => GRUEN, Zeichen::Hinweis => GELB, Zeichen::Fehler => ROT, _ => rgb(0x63, 0x63, 0x66) }));
        match z {
            Zeichen::Ok => f.push(zug(&[(6.3, 11.4), (9.6, 14.6), (15.8, 7.8)], 2.3)),
            Zeichen::Hinweis => { f.push(zug(&[(11.0, 5.6), (11.0, 12.4)], 2.4)); f.push(Form::Kreis((m.0, y + 15.75), 1.5, DUNKEL)) }
            Zeichen::Fehler => { f.push(zug(&[(7.3, 7.3), (14.7, 14.7)], 2.3)); f.push(zug(&[(14.7, 7.3), (7.3, 14.7)], 2.3)) }
            _ => f.push(zug(&[(7.0, 11.0), (15.0, 11.0)], 2.3)),
        }
    }
    fn pruefzeile(&self, b: &mut Bau, z: Zeichen, text: &str) {
        let x = txt(text, 14.5).umbruch(B - 32.0);
        let h = self.h(&x);
        self.zeichen(&mut b.f, 5.0, b.y + 5.0, z);
        b.f.push(Form::Text(32.0, b.y + 4.0, x, WEISS));
        b.y += h.max(23.0) + 8.0;
    }

    fn warm(&self, a: Akt) -> f64 { self.warm.get(&a).map_or(0.0, |f| f.wert()) }

    /// art: 0 gruen (empfohlen), 1 ruhig, 2 rot, 3 nur roter Text. Breite None = so breit wie der Text.
    fn knopf(&self, b: &mut Bau, x: f32, y: f32, breite: Option<f32>, text: &str, art: u8, a: Akt) -> f32 {
        let (grund, hell, schrift) = match art { 0 => (GRUEN, rgb(0x4C, 0xDD, 0x70), rgb(0x0B, 0x0B, 0x0B)), 2 => (ROT, HELLROT, WEISS), 3 => (mit_alpha(0x2E, ROT), mit_alpha(0x5C, ROT), rgb(0xFF, 0x8A, 0x82)), _ => (weiss(0x24), weiss(0x3A), WEISS) };
        let x1 = txt(text, 15.0).fett();
        let (tb, th) = self.m.mass(&x1);
        let br = breite.unwrap_or(self.knopfbreite(text));
        let q = r(x, y, br, 46.0);
        b.f.push(Form::Voll(q, 23.0, mischen(grund, hell, self.warm(a))));
        b.f.push(Form::Text(x + (br - tb) / 2.0, y + (46.0 - th) / 2.0, x1, schrift));
        b.z.push((q, a, None));
        br
    }
    fn knopfbreite(&self, text: &str) -> f32 { self.m.mass(&txt(text, 15.0).fett()).0.ceil() + 44.0 }

    /// Unterste Reihe: links der ruhigere Weg, rechts der Weg nach vorn.
    fn reihe(&self, b: &mut Bau, links: (&str, u8, Akt), rechts: (&str, u8, Akt)) {
        self.knopf(b, 0.0, b.y, None, links.0, links.1, links.2);
        self.knopf(b, B - self.knopfbreite(rechts.0), b.y, None, rechts.0, rechts.1, rechts.2);
        b.y += 46.0;
    }
    fn verweis(&self, b: &mut Bau, x: f32, text: &str, a: Akt) {
        let s = self.warm.get(&a).is_some_and(|f| f.nach > 0.5);
        let x1 = txt(text, 13.5).unterstrichen(s);
        let (br, _) = self.m.mass(&x1);
        let h = self.h(&x1);
        b.f.push(Form::Text(x, b.y, x1, if s { WEISS } else { GRAU }));
        b.z.push((r(x, b.y, br, h), a, None));
        b.y += h;
    }

    fn an(&self, s: Sch) -> bool { match s { Sch::Start => self.w.startmenue, Sch::Desktop => self.w.desktop, Sch::Auto => self.w.autostart, Sch::Symbol => self.w.symbol, Sch::Raum => self.w.raum.is_some(), Sch::Plugin => self.w.plugin, Sch::RmDaten => self.rm_daten, Sch::RmPlugin => self.rm_plugin } }

    /// Zeile mit Schalter. `fest`: Some(Stand) = nicht zu aendern.
    fn schalterzeile(&self, b: &mut Bau, titel: &str, unter: Option<&str>, s: Sch, fest: Option<bool>) {
        const IB: f32 = B - 32.0;
        if b.y > 0.0 { b.f.push(Form::Voll(r(0.0, b.y + 2.0, IB, 1.0), 0.0, weiss(0x22))); b.y += 5.0 }
        let a = txt(titel, 15.0).umbruch(IB - 47.0);
        let u = unter.map(|u| txt(u, 12.5).umbruch(IB - 47.0 - 12.0));
        let (ha, hu) = (self.h(&a), u.as_ref().map_or(0.0, |u| self.h(u) + 2.0));
        let innen = (ha + hu).max(27.0);
        let y = b.y + 8.0;
        let deckt = if fest.is_some() { 0.5 } else { 1.0 };
        if fest.is_some() { b.f.push(Form::Auf(gruppe(deckt))) }
        let ty = y + (innen - ha - hu) / 2.0;
        b.f.push(Form::Text(0.0, ty, a, WEISS));
        if let Some(u) = u { b.f.push(Form::Text(0.0, ty + ha + 2.0, u, GRAU)) }
        let v = fest.map(|f| f as u8 as f64).unwrap_or_else(|| self.schalter.get(&s).map_or(self.an(s) as u8 as f64, |f| f.wert()));
        let q = r(IB - 47.0, y + (innen - 27.0) / 2.0, 47.0, 27.0);
        b.f.push(Form::Voll(q, 13.5, mischen(weiss(0x48), GRUEN, v)));
        let k = (q.x + 13.5 + 20.0 * v as f32, q.y + 13.5);
        b.f.push(Form::Kreis((k.0 + 0.6, k.1 + 0.8), 12.1, 0x30000000));
        b.f.push(Form::Kreis(k, 11.5, WEISS));
        if fest.is_some() { b.f.push(Form::Zu) } else { b.z.push((r(0.0, b.y, IB, innen + 16.0), Akt::Schalter(s), None)) }
        b.y += innen + 16.0;
    }

    fn feld(&self, b: &mut Bau, inhalt: Bau, sicht: f32) {
        let h = inhalt.y;
        let zeigt = h.min(sicht);
        b.f.push(Form::Voll(r(0.0, b.y, B, zeigt + 8.0), 16.0, FELD));
        if h > sicht {
            // Hoeher als ein kleiner Bildschirm: der Inhalt rollt, die Knoepfe bleiben erreichbar.
            let (y, roll) = (b.y + 4.0, self.roll.min(h - sicht));
            b.f.push(Form::Auf(Gruppe { schnitt: Some(r(0.0, y, B, zeigt)), ..gruppe(1.0) }));
            let vorher = b.z.len();
            b.dazu(inhalt, 16.0, y - roll);
            b.f.push(Form::Zu);
            for z in &mut b.z[vorher..] { let (o, u) = (z.0.y.max(y), (z.0.y + z.0.h).min(y + zeigt)); z.0.y = o; z.0.h = (u - o).max(0.0) }
            let lang = zeigt * zeigt / h;
            b.f.push(Form::Voll(r(B - 9.0, y + (zeigt - lang) * roll / (h - sicht), 4.0, lang), 2.0, weiss(0x50)));
        } else { let y = b.y + 4.0; b.dazu(inhalt, 16.0, y) }
        b.y += zeigt + 8.0;
    }

    fn pruefzeilen(&self, b: &mut Bau) {
        let p = &self.p;
        match &p.airpods { Some(a) => self.pruefzeile(b, Zeichen::Ok, &f("airpods_ok", &[a])), None => self.pruefzeile(b, Zeichen::Hinweis, t("airpods_off")) }
        if !p.streamdeck { self.pruefzeile(b, Zeichen::Hinweis, t("sd_off")) }
        else if p.plugin_aktuell() { self.pruefzeile(b, Zeichen::Ok, &f("sd_have", &[p.plugin_da.as_deref().unwrap_or("")])) }
        else if let (Some(a), Some(n)) = (&p.plugin_da, &p.plugin_neu) { self.pruefzeile(b, Zeichen::Ok, &f("sd_old", &[a, n])) }
        else { self.pruefzeile(b, Zeichen::Ok, t("sd_ok")) }
        if p.laeuft_aus.is_some() && !p.installiert { self.pruefzeile(b, Zeichen::Hinweis, t("running")) } else if p.alter_autostart { self.pruefzeile(b, Zeichen::Hinweis, t("portable_found")) }
    }

    fn passiert(&self, b: &mut Bau) {
        let x = txt(t("happen"), 15.0).fett();
        let h = self.h(&x);
        b.f.push(Form::Text(0.0, b.y, x, WEISS));
        b.y += h + 6.0;
        let w = &self.w;
        let mut l = vec![f("opt_copy", &[&ordner_kurz()])];
        for (an, k) in [(w.startmenue, "opt_start"), (w.desktop, "opt_desktop"), (w.autostart, "opt_auto"), (w.symbol, "opt_tray"), (w.raum.is_some(), "opt_room"), (w.plugin, "opt_sd"), (true, "opt_apps"), (true, "opt_startapp")] { if an { l.push(t(k).into()) } }
        for i in l {
            let x = txt(i, 14.0).umbruch(B - 20.0);
            let h = self.h(&x);
            b.f.push(Form::Kreis((5.0, b.y + 3.0 + h / 2.0), 3.0, GRUEN));
            b.f.push(Form::Text(18.0, b.y + 3.0, x, rgb(0xDD, 0xDD, 0xDD)));
            b.y += h + 6.0;
        }
    }

    fn mikros(&self) -> Vec<String> { let mut v = self.p.mikrofone.clone(); if let Some(m) = &self.w.raum { if !v.contains(m) { v.push(m.clone()) } } v }

    fn schalterliste(&self, b: &mut Bau) {
        let mut i = Bau::default();
        let p = &self.p;
        self.schalterzeile(&mut i, t("opt_start"), Some(t("opt_start_sub")), Sch::Start, None);
        self.schalterzeile(&mut i, t("opt_desktop"), None, Sch::Desktop, None);
        self.schalterzeile(&mut i, t("opt_auto"), Some(t("opt_auto_sub")), Sch::Auto, None);
        self.schalterzeile(&mut i, t("opt_tray"), Some(t("opt_tray_sub")), Sch::Symbol, None);
        let mikros = self.mikros();
        if !mikros.is_empty() {
            self.schalterzeile(&mut i, t("opt_room"), Some(t("opt_room_sub")), Sch::Raum, None);
            if let Some(m) = &self.w.raum {
                // Darunter das Mikrofon, ein Klick nimmt das naechste.
                let x = txt(f("opt_room_mic", &[m]) + &if mikros.len() > 1 { format!("  ·  {}", t("opt_room_next")) } else { String::new() }, 12.5).hoechstens(B - 32.0);
                let h = self.h(&x);
                i.f.push(Form::Text(0.0, i.y - 4.0, x, GRUEN));
                if mikros.len() > 1 { i.z.push((r(0.0, i.y - 4.0, B - 32.0, h), Akt::Mikro, None)) }
                i.y += h + 4.0;
            }
        }
        if !p.streamdeck { self.schalterzeile(&mut i, t("opt_sd"), Some(t("opt_sd_off")), Sch::Plugin, Some(false)) }
        else if p.plugin_aktuell() { self.schalterzeile(&mut i, t("opt_sd"), Some(&f("opt_sd_have", &[p.plugin_da.as_deref().unwrap_or("")])), Sch::Plugin, Some(true)) }
        else if p.plugin_neu.is_some() { self.schalterzeile(&mut i, t("opt_sd"), Some(t("opt_sd_sub")), Sch::Plugin, None) }
        let mut frei = RECT::default();
        unsafe { let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut frei as *mut RECT as _), Default::default()); }
        self.feld(b, i, ((frei.bottom - frei.top) as f32 / self.skala - 360.0).max(240.0));
    }

    fn grosses_zeichen(&self, b: &mut Bau, ok: bool) {
        let t = if self.misst { 1.0 } else { (self.seit.elapsed().as_secs_f32() / 0.26).min(1.0) };
        let u = 1.0 - t;
        let s = 0.6 + 0.4 * (1.0 - (u.powi(3) - u * 0.4 * (u * std::f32::consts::PI).sin()));
        let (x, y) = (B / 2.0 - 36.0, b.y + 6.0);
        b.f.push(Form::Auf(Gruppe { skala: Some((s, s, x + 36.0, y + 36.0)), ..gruppe(1.0) }));
        b.f.push(Form::Kreis((x + 36.0, y + 36.0), 36.0, if ok { GRUEN } else { ROT }));
        let zuege: &[&[(f32, f32)]] = if ok { &[&[(21.0, 37.0), (31.5, 47.5), (52.0, 25.0)]] } else { &[&[(25.0, 25.0), (47.0, 47.0)], &[(47.0, 25.0), (25.0, 47.0)]] };
        for z in zuege { b.f.push(Form::Zug(z.iter().map(|p| (x + p.0, y + p.1)).collect(), 6.5, DUNKEL)) }
        b.f.push(Form::Zu);
        b.y += 92.0;
    }

    /// Runder Knopf mit Warndreieck; unter dem Zeiger schiebt sich "Problem melden" nach links heraus.
    fn meldeknopf(&self, b: &mut Bau, rechts: f32, y: f32) {
        let x1 = txt(t("report"), 15.0).fett();
        let (tb, th) = self.m.mass(&x1);
        let voll = tb.ceil() + 20.0;
        let auf = voll * self.melden.wert() as f32;
        let q = r(rechts - 46.0 - auf, y, 46.0 + auf, 46.0);
        b.f.push(Form::Voll(q, 23.0, mischen(weiss(0x24), weiss(0x3A), self.warm(Akt::Melden))));
        if auf > 0.5 {
            b.f.push(Form::Auf(Gruppe { schnitt: Some(r(q.x, y, auf, 46.0)), ..gruppe(1.0) }));
            b.f.push(Form::Text(rechts - 46.0 - tb, y + (46.0 - th) / 2.0, x1, WEISS));
            b.f.push(Form::Zu);
        }
        let (x, w) = (rechts - 46.0, rgb(0xF2, 0xF2, 0xF2));
        b.f.push(Form::Zug([(23.0, 13.2), (33.6, 31.8), (12.4, 31.8), (23.0, 13.2)].iter().map(|p| (x + p.0, y + p.1)).collect(), 2.0, w));
        b.f.push(Form::Zug(vec![(x + 23.0, y + 19.6), (x + 23.0, y + 25.2)], 2.2, w));
        b.f.push(Form::Kreis((x + 23.0, y + 28.8), 1.4, w));
        b.z.push((q, Akt::Melden, None));
    }

    fn neuer(&self) -> bool { self.p.version.is_some_and(|v| DIESE > v) && !bin_installiert() }
    fn aelter(&self) -> bool { self.p.version.is_some_and(|v| DIESE < v) && !bin_installiert() }

    // ---- Seiten: Inhalt oben, Knoepfe am unteren Rand ----

    fn seite_bauen(&self, s: Seite) -> (Bau, Bau) {
        let (mut b, mut u) = (Bau::default(), Bau::default());
        match s {
            Seite::Arbeitet => { self.zeichen(&mut b.f, 0.0, 20.0, Zeichen::Dreht); let x = txt(t("working"), 15.0); let h = self.h(&x); b.f.push(Form::Text(34.0, 20.0 + (22.0 - h) / 2.0, x, GRAU)); b.y = 62.0 }
            Seite::Einrichten | Seite::Anpassen => {
                self.titelzeile(&mut b, t("check_title"), false);
                self.pruefzeilen(&mut b);
                b.y += 16.0;
                u.y = 20.0;
                if s == Seite::Anpassen { self.schalterliste(&mut b); self.reihe(&mut u, (t("back"), 1, Akt::Seite(Seite::Einrichten)), (t("install"), 0, Akt::Installieren)) }
                else {
                    self.passiert(&mut b);
                    self.verweis(&mut u, 4.0, t("portable"), Akt::Portabel);
                    u.y += 12.0;
                    self.reihe(&mut u, (t("custom"), 1, Akt::Seite(Seite::Anpassen)), (t("quick"), 0, Akt::Installieren));
                }
            }
            Seite::Verwalten => {
                self.titelzeile(&mut b, t("installed_title"), false);
                b.y -= 7.0;
                let x = txt(f("installed_ver", &[&self.p.version.map_or("?".into(), version::text), &ordner_kurz()]), 14.0).umbruch(B - 80.0);
                let h = self.h(&x);
                b.f.push(Form::Text(0.0, b.y, x, TEXT2));
                b.y += h;
                let q = r(B - b.y, 0.0, b.y, b.y);
                b.f.push(Form::Voll(q, 12.0, mischen(weiss(0x24), weiss(0x3A), self.warm(Akt::Ordner))));
                let g = txt("\u{e8b7}", 20.0).symbol();
                let (gb, gh) = self.m.mass(&g);
                b.f.push(Form::Text(q.x + (q.b - gb) / 2.0, (q.h - gh) / 2.0, g, WEISS));
                b.z.push((q, Akt::Ordner, Some(t("open_folder"))));
                b.y += 10.0;
                if self.neuer() { self.pruefzeile(&mut b, Zeichen::Ok, &f("update_hint", &[&version::text(DIESE)])) }
                if self.aelter() { self.pruefzeile(&mut b, Zeichen::Hinweis, &f("older_hint", &[&version::text(DIESE)])) }
                self.pruefzeilen(&mut b);
                u.y = 20.0;
                let d = B / 3.0;
                self.knopf(&mut u, 0.0, 20.0, Some(d - 5.0), t("remove"), 3, Akt::Seite(Seite::Entfernen));
                self.knopf(&mut u, d + 5.0, 20.0, Some(d - 10.0), t("change"), if self.neuer() { 1 } else { 0 }, Akt::Aendern);
                self.knopf(&mut u, 2.0 * d + 5.0, 20.0, Some(d - 5.0), t("repair"), 1, Akt::Reparieren);
                if let Some(z) = u.z.last_mut() { z.2 = Some(t("repair_sub")) }
                u.y += 46.0;
                if self.neuer() { let y = u.y + 10.0; self.knopf(&mut u, 0.0, y, Some(B), &f("update_to", &[&version::text(DIESE)]), 0, Akt::Aktualisieren); u.y += 56.0 }
            }
            Seite::Aendern => { self.titelzeile(&mut b, t("change_title"), false); self.schalterliste(&mut b); u.y = 20.0; self.reihe(&mut u, (t("back"), 1, Akt::Seite(Seite::Verwalten)), (t("apply"), 0, Akt::Uebernehmen)) }
            Seite::Entfernen => {
                self.titelzeile(&mut b, t("remove_title"), false);
                self.absatz(&mut b, t("remove_list"), false);
                b.y += 14.0;
                let mut i = Bau::default();
                self.schalterzeile(&mut i, t("rm_data"), Some(t("rm_data_sub")), Sch::RmDaten, None);
                if self.misst || self.plugin_ordner_da { self.schalterzeile(&mut i, t("rm_sd"), Some(t("rm_sd_sub")), Sch::RmPlugin, None) }
                self.feld(&mut b, i, f32::MAX);
                u.y = 20.0;
                let zurueck = if self.p.installiert && self.modus != Some("remove") { Akt::Seite(Seite::Verwalten) } else { Akt::Zu };
                self.reihe(&mut u, (t("cancel"), 1, zurueck), (t("remove"), 2, Akt::EntfernenLos));
            }
            Seite::Schritte => {
                self.titelzeile(&mut b, &self.titel, false);
                b.y += 6.0;
                for z in &self.zeilen {
                    let x = txt(&z.text, 14.5);
                    let (tb, _) = self.m.mass(&x);
                    let n = (!z.notiz.is_empty()).then(|| txt(&z.notiz, 13.0).umbruch((B - 32.0 - tb - 10.0).max(60.0)));
                    let hn = n.as_ref().map_or(0.0, |n| self.h(n));
                    let (h, a) = (self.h(&x).max(hn).max(22.0), if self.misst { 1.0 } else { (z.seit.elapsed().as_secs_f32() / 0.18).min(1.0) });
                    if a < 1.0 { b.f.push(Form::Auf(gruppe(a))) }
                    self.zeichen(&mut b.f, 0.0, b.y + 5.0 + (h - 22.0) / 2.0, z.zeichen);
                    let hx = self.h(&x);
                    b.f.push(Form::Text(32.0, b.y + 5.0 + (h - hx) / 2.0, x, WEISS));
                    if let Some(n) = n { b.f.push(Form::Text(42.0 + tb, b.y + 5.0 + (h - hn) / 2.0, n, if z.zeichen == Zeichen::Fehler { ROT } else { GRAU })) }
                    if a < 1.0 { b.f.push(Form::Zu) }
                    b.y += h + 10.0;
                }
            }
            Seite::Fertig(plugin) => {
                self.grosses_zeichen(&mut b, true);
                self.titelzeile(&mut b, &f("up_ver", &[&version::text(DIESE)]), true);
                self.absatz(&mut b, t("done_card"), true);
                self.absatz(&mut b, t(if self.p.airpods.is_some() { "done_airpods" } else { "done_noairpods" }), true);
                if plugin { self.absatz(&mut b, t("done_sd"), true) }
                self.absatz(&mut b, t("done_settings"), true);
                let br = self.knopfbreite(t("open_app"));
                self.meldeknopf(&mut u, B - br - 10.0, 20.0);
                self.knopf(&mut u, B - br, 20.0, None, t("open_app"), 0, Akt::AppAuf);
                u.y = 66.0;
            }
            Seite::Gescheitert => {
                self.grosses_zeichen(&mut b, false);
                self.titelzeile(&mut b, t("failed"), true);
                if let Some(e) = &self.fehler { self.absatz(&mut b, e, true) }
                b.y += 22.0;
                let (b1, b2) = (self.knopfbreite(t("report")), self.knopfbreite(t("close")));
                let x = (B - b1 - b2 - 10.0) / 2.0;
                let y = b.y;
                self.knopf(&mut b, x, y, None, t("report"), 0, Akt::Melden);
                self.knopf(&mut b, x + b1 + 10.0, y, None, t("close"), 1, Akt::Zu);
                b.y += 46.0;
            }
            Seite::Entfernt(daten, ganz) => {
                self.grosses_zeichen(&mut b, true);
                self.titelzeile(&mut b, t("removed"), true);
                self.absatz(&mut b, t("removed_sub"), true);
                if !daten { self.absatz(&mut b, t("removed_kept"), true) }
                if !ganz { self.absatz(&mut b, t("removed_later"), true) }
                b.y += 20.0;
                let (y, br) = (b.y, self.knopfbreite(t("close")));
                self.knopf(&mut b, (B - br) / 2.0, y, None, t("close"), 1, Akt::Zu);
                b.y += 46.0;
            }
        }
        (b, u)
    }

    /// Baut jede Seite in beiden Sprachen mit den laengsten Texten und nimmt die hoechste.
    fn hoehe_festlegen(&mut self) {
        let (deutsch, p, w, fe, d, l, ti, ze) = (!en(), self.p.clone(), self.w.clone(), self.fehler.take(), self.rm_daten, self.rm_plugin, std::mem::take(&mut self.titel), std::mem::take(&mut self.zeilen));
        self.misst = true;
        let mut hoch = 0f32;
        for englisch in [false, true] {
            sprache_setzen(englisch);
            let grund = Pruefung { streamdeck: true, plugin_da: Some("1.0.0.0".into()), plugin_neu: Some("99.0.0.0".into()), mikrofone: vec!["Mikrofon (USB-Mikrofon)".into(), "Mikrofon (Realtek Audio)".into()], ..Default::default() };
            for v in [Pruefung { laeuft_aus: Some("x".into()), ..grund.clone() }, Pruefung { airpods: Some("AirPods Pro 3".into()), installiert: true, version: Some([1, 0, 0, 0]), alter_autostart: true, ..grund.clone() }] {
                self.w = Wahl { raum: Some(v.mikrofone[0].clone()), ..Default::default() };
                self.p = v;
                self.titel = f("update_to", &["99.12.31.2"]);
                self.zeilen = ["step_stop", "step_copy", "step_start", "step_desktop", "step_auto", "step_tray", "step_sd", "step_apps", "step_run", "step_check"].iter().map(|k| Zeile { text: t(k).into(), zeichen: Zeichen::Dreht, notiz: String::new(), seit: Instant::now() }).collect();
                self.fehler = Some(f("failed_sub", &[t("step_check"), t("not_running")]));
                for s in [Seite::Einrichten, Seite::Anpassen, Seite::Verwalten, Seite::Aendern, Seite::Entfernen, Seite::Fertig(true), Seite::Schritte, Seite::Gescheitert] { let (b, u) = self.seite_bauen(s); hoch = hoch.max(b.y + u.y) }
            }
        }
        self.misst = false;
        sprache_setzen(!deutsch);
        (self.p, self.w, self.fehler, self.rm_daten, self.rm_plugin, self.titel, self.zeilen) = (p, w, fe, d, l, ti, ze);
        self.hoehe = hoch.ceil();
    }

    fn bauen(&mut self) -> Vec<Form> {
        let mut g = Bau::default();
        let h = self.fensterhoehe();
        let karte = r(18.0, 18.0, FENSTER - 36.0, h - 36.0);
        // Schatten: Unschaerfe 28, 6 nach rechts unten versetzt, 55 %.
        for i in -14..14 {
            let d = i as f32 + 0.5;
            let a = 0.55 * (1.0 - 1.0 / (1.0 + (-1.7 * d / (28.0 / 3.0)).exp()));
            let q = r(karte.x + 4.2, karte.y + 4.2, karte.b, karte.h).innen(-d - 0.5);
            g.f.push(Form::Rand(q, 26.0 + d + 0.5, 1.0, ((a * 255.0) as u32) << 24));
        }
        g.f.push(Form::Voll(karte, 26.0, GRUND));
        g.f.push(Form::Rand(karte, 26.0, 1.0, weiss(0x38)));

        // Kopf: Symbol, Name und Version, Flaggen, Kreuz.
        g.f.push(Form::Bild(r(LINKS, OBEN, 52.0, 52.0), 104, self.symbol.clone()));
        let (a, b) = (txt(t("name"), 22.0).fett(), txt(f("version", &[&version::text(DIESE)]), 13.5));
        let (ha, hb) = (self.h(&a), self.h(&b));
        let y = OBEN + (KOPF - ha - 2.0 - hb) / 2.0;
        g.f.push(Form::Text(LINKS + 66.0, y, a, WEISS));
        g.f.push(Form::Text(LINKS + 66.0, y + ha + 2.0, b, GRAU));
        let x = LINKS + B - 88.0;
        for (i, e) in [false, true].into_iter().enumerate() { self.flagge(&mut g, x + i as f32 * 34.0, OBEN + 2.0, e) }
        let (kx, w) = (x + 70.0, self.warm(Akt::Zu));
        g.f.push(Form::Kreis((kx + 9.0, OBEN + 11.0), 9.0, mischen(weiss(0x26), ROT, w)));
        for z in [[(6.2, 6.2), (11.8, 11.8)], [(11.8, 6.2), (6.2, 11.8)]] { g.f.push(Form::Zug(z.iter().map(|p| (kx + p.0, OBEN + 2.0 + p.1)).collect(), 1.9, mischen(ROT, WEISS, w))) }
        g.z.push((r(kx, OBEN + 2.0, 18.0, 18.0), Akt::Zu, Some(t("close"))));

        let (b, u) = self.seite_bauen(self.seite);
        let deckt = (self.seit.elapsed().as_secs_f32() / 0.2).min(1.0);
        if deckt < 1.0 { g.f.push(Form::Auf(gruppe(deckt))) }
        let oben = OBEN + KOPF + 18.0;
        let uy = oben + self.hoehe - u.y;
        g.dazu(b, LINKS, oben);
        g.dazu(u, LINKS, uy);
        if deckt < 1.0 { g.f.push(Form::Zu) }

        // Kurze Erklaerung, wenn der Zeiger eine Weile stehen bleibt.
        if let (Some((a, seit)), Some(m)) = (self.schwebt_seit, self.maus) {
            if seit.elapsed().as_millis() > 500 { if let Some(tip) = g.z.iter().find(|z| z.1 == a).and_then(|z| z.2) {
                let x1 = txt(tip, 12.5).umbruch(300.0);
                let (tb, th) = self.m.mass(&x1);
                let q = r((m.0 + 2.0).min(FENSTER - 22.0 - tb - 18.0), if m.1 + 20.0 + th + 12.0 > h - 20.0 { m.1 - th - 18.0 } else { m.1 + 20.0 }, tb + 18.0, th + 10.0);
                g.f.push(Form::Voll(q, 6.0, rgb(0x3A, 0x3A, 0x3C)));
                g.f.push(Form::Rand(q, 6.0, 1.0, weiss(0x30)));
                g.f.push(Form::Text(q.x + 9.0, q.y + 5.0, x1, WEISS));
            } }
        }
        self.zonen = g.z;
        g.f
    }

    fn flagge(&self, g: &mut Bau, x: f32, y: f32, englisch: bool) {
        let aktiv = en() == englisch;
        let a = Akt::Flagge(englisch);
        g.f.push(Form::Auf(gruppe(if aktiv { 1.0 } else if self.warm.get(&a).is_some_and(|f| f.nach > 0.5) { 0.8 } else { 0.45 })));
        let (i, rot) = (r(x + 1.0, y + 1.0, 24.0, 16.0), rgb(0xC8, 0x10, 0x2E));
        g.f.push(Form::Auf(Gruppe { schnitt: Some(i), ..gruppe(1.0) }));
        let v = |a: f32, b: f32, c: f32, d: f32, f: Farbe| Form::Voll(r(i.x + a, i.y + b, c, d), 0.0, f);
        if englisch {
            g.f.push(Form::Voll(i, 2.5, rgb(0x01, 0x21, 0x69)));
            for (br, f) in [(3.2, WEISS), (1.1, rot)] { g.f.push(Form::Zug(vec![(i.x, i.y), (i.x + 24.0, i.y + 16.0)], br, f)); g.f.push(Form::Zug(vec![(i.x + 24.0, i.y), (i.x, i.y + 16.0)], br, f)) }
            g.f.extend([v(10.0, 0.0, 4.0, 16.0, WEISS), v(0.0, 6.0, 24.0, 4.0, WEISS), v(10.8, 0.0, 2.4, 16.0, rot), v(0.0, 6.8, 24.0, 2.4, rot)]);
        } else { g.f.extend([v(0.0, 0.0, 24.0, 5.4, rgb(0, 0, 0)), v(0.0, 5.3, 24.0, 5.4, rgb(0xDD, 0, 0)), v(0.0, 10.6, 24.0, 5.4, rgb(0xFF, 0xCE, 0))]) }
        g.f.push(Form::Zu);
        g.f.push(Form::Rand(r(x, y, 26.0, 18.0), 3.0, 1.0, weiss(if aktiv { 0xCC } else { 0x30 })));
        g.f.push(Form::Zu);
        g.z.push((r(x, y, 26.0, 18.0), a, Some(t(if englisch { "lang_en" } else { "lang_de" }))));
    }

    // ---- Ablauf ----

    fn zeige(&mut self, s: Seite) {
        if s == Seite::Entfernen { self.plugin_ordner_da = plugin_ordner().is_dir(); self.rm_plugin = self.plugin_ordner_da && journal::hat("plugin") }
        self.seite = s;
        self.seit = Instant::now();
        self.roll = 0.0;
        self.schalter.clear();
        self.mikro = None;
    }

    pub fn anfangen(&mut self) {
        let p = self.post.0.clone();
        thread::spawn(move || { let c = std::panic::catch_unwind(Pruefung::machen).unwrap_or_else(|_| { log("Check failed"); Default::default() }); let _ = p.send(Post::Geprueft(Box::new(c))); });
    }

    /// Was gerade eingerichtet ist; ein geloeschtes Symbol bleibt weg.
    fn jetzige_wahl(&self) -> Wahl {
        let p = &self.p;
        Wahl { startmenue: startmenue().is_file(), desktop: desktop().is_file(), autostart: autostart_an(), symbol: journal::hat("tray"), raum: p.raum.clone(), plugin: p.streamdeck && p.plugin_da.is_some() && !p.plugin_aktuell() && p.plugin_neu.is_some() }
    }

    fn geprueft(&mut self, p: Pruefung) {
        self.w.plugin = p.streamdeck && !p.plugin_aktuell() && p.plugin_neu.is_some();
        self.p = p;
        if self.still {
            // Ein stilles Update behaelt, was der Nutzer gewaehlt hat; ein frisches stilles Einrichten laesst das Plugin weg.
            if self.p.installiert { self.w = self.jetzige_wahl() } else { self.w.plugin = false }
            if self.modus == Some("remove") { self.rm_daten = false; self.rm_plugin = false; self.entfernen() } else { self.einrichten(if !self.p.installiert { "install" } else if self.p.version.is_some_and(|v| DIESE > v) { "update" } else { "repair" }) }
            return
        }
        self.zeige(if self.modus == Some("remove") { Seite::Entfernen } else if self.p.installiert { Seite::Verwalten } else { Seite::Einrichten });
    }

    fn einrichten(&mut self, art: &'static str) {
        let (w, p) = (self.w.clone(), self.p.clone());
        let mut s: Vec<Schritt> = vec![];
        let lief = laeuft();
        if lief { s.push(schritt("step_stop", || { app_beenden(); Ok(None) })) }
        if art != "change" { s.push(schritt("step_copy", || io(selbst_kopieren()))) }
        for (k, datei, an) in [("step_start", startmenue(), w.startmenue), ("step_desktop", desktop(), w.desktop)] {
            let war = datei.is_file();
            // An = (neu) anlegen; aus = nur unsere eigene weg, und nur wenn sie hier ausgeschaltet wurde.
            if an || art == "change" && war { s.push(schritt(k, move || io(if an { verknuepfen(&datei) } else if war && zeigt_auf_uns(&datei) { std::fs::remove_file(&datei) } else { Ok(()) }))) }
        }
        if w.autostart { s.push(schritt("step_auto", || io(setze_autostart(true)))) } else if autostart_an() { s.push(schritt("step_noauto", || io(setze_autostart(false)))) }
        if w.symbol { s.push(schritt("step_tray", || io(setze_symbol(true)))) } else if art == "change" && journal::hat("tray") { s.push(schritt("step_tray", || io(setze_symbol(false)))) }
        if w.raum != p.raum { let m = w.raum.clone(); s.push(schritt("step_room", move || io(einstellung(|e| e.raum = m)))) }
        let plugin = w.plugin && p.streamdeck && !p.plugin_aktuell() && p.plugin_neu.is_some();
        if plugin { s.push(schritt("step_sd", || io(plugin_einrichten()))) }
        s.push(schritt("step_apps", || io(apps_eintrag())));
        s.push(schritt("step_run", || if laeuft() { karte_zeigen(); Ok(None) } else { io(app_starten()) }));
        s.push(schritt("step_check", || if warten_bis_laeuft(12_000) { Ok(None) } else { Err(t("not_running").into()) }));
        log(&format!("Setup {art} {}: desktop={} start={} auto={} tray={} room={} plugin={plugin} airpods={}", version::text(DIESE), w.desktop, w.startmenue, w.autostart, w.symbol, w.raum.is_some(), p.airpods.as_deref().map(airpods::ohne_besitzer).as_deref().unwrap_or("-")));
        let titel = match art { "update" => f("update_to", &[&version::text(DIESE)]), "install" => t("check_title").into(), k => t(k).into() };
        self.laufen(titel, s, Danach::Eingerichtet { plugin, lief });
    }

    fn entfernen(&mut self) {
        let (daten, plugin) = (self.rm_daten, self.rm_plugin);
        let mut s = vec![
            schritt("step_stop", || { if !laeuft() { return Ok(Some(t("skipped").into())) } app_beenden(); Ok(None) }),
            schritt("step_links", || io(verknuepfungen_entfernen())),
            schritt("step_unreg", || { abmelden(); Ok(None) }),
        ];
        if plugin { s.push(schritt("step_rmsd", || io(plugin_entfernen()))) }
        let ganz = self.dateien_weg.clone();
        s.push(schritt("step_files", move || { *ganz.lock().unwrap() = dateien_entfernen(); Ok(None) }));
        s.push(schritt(if daten { "step_data" } else { "step_tidy" }, move || io(daten_entfernen(daten))));
        log(&format!("Remove: settings={daten} plugin={plugin}"));
        self.laufen(t("remove").into(), s, Danach::Entfernt { daten });
    }

    fn laufen(&mut self, titel: String, schritte: Vec<Schritt>, danach: Danach) {
        self.beschaeftigt = true;
        self.titel = titel;
        self.zeilen.clear();
        self.danach = Some(danach);
        self.zeige(Seite::Schritte);
        let p = self.post.0.clone();
        thread::spawn(move || {
            let mut fehler = None;
            for s in schritte {
                let _ = p.send(Post::Neu(s.text.clone()));
                let start = Instant::now();
                let r = (s.tun)(&|n| { let _ = p.send(Post::Notiz(n)); });
                thread::sleep(Duration::from_millis(260).saturating_sub(start.elapsed())); // lesbar, kein Flackern
                match r {
                    Ok(n) => { log(&format!("Step ok: {}{}", s.text, n.as_ref().map(|n| format!(" ({n})")).unwrap_or_default())); let _ = p.send(Post::Fertig(if n.is_some() { Zeichen::Weg } else { Zeichen::Ok }, n.unwrap_or_default())); }
                    Err(e) => { log(&format!("Step failed: {}: {e}", s.text)); let _ = p.send(Post::Fertig(Zeichen::Fehler, e.clone())); fehler = Some(f("failed_sub", &[&s.text, &e])); break }
                }
            }
            thread::sleep(Duration::from_millis(350));
            let _ = p.send(Post::Ende(fehler));
        });
    }

    fn post_holen(&mut self) {
        while let Ok(n) = self.post.1.try_recv() {
            match n {
                Post::Geprueft(p) => self.geprueft(*p),
                Post::Neu(text) => self.zeilen.push(Zeile { text, zeichen: Zeichen::Dreht, notiz: String::new(), seit: Instant::now() }),
                Post::Notiz(n) => if let Some(z) = self.zeilen.last_mut() { z.notiz = n },
                Post::Fertig(z, n) => if let Some(l) = self.zeilen.last_mut() { l.zeichen = z; l.notiz = n },
                Post::Ende(fehler) => {
                    self.beschaeftigt = false;
                    let ok = fehler.is_none();
                    if !ok { self.fehler = fehler; self.ergebnis = 1 }
                    match self.danach.take() {
                        Some(Danach::Eingerichtet { plugin, .. }) if ok => self.zeige(Seite::Fertig(plugin)),
                        Some(Danach::Entfernt { daten }) if ok => { let g = *self.dateien_weg.lock().unwrap(); self.zeige(Seite::Entfernt(daten, g)) }
                        d => {
                            // Ein gescheitertes Update laesst den Nutzer nicht ohne App zurueck.
                            if matches!(d, Some(Danach::Eingerichtet { lief: true, .. })) && !laeuft() && installiert().is_file() { if let Err(e) = app_starten() { log(&format!("Restart after failure: {e}")) } }
                            self.zeige(Seite::Gescheitert)
                        }
                    }
                    if self.still { self.schluss = Some(Instant::now() + Duration::from_millis(1500)) }
                }
            }
        }
        if self.schluss.is_some_and(|s| Instant::now() > s) { self.fertig = true }
    }

    fn klick(&mut self, a: Akt) {
        if self.beschaeftigt { return }
        match a {
            Akt::Zu => self.fertig = true,
            Akt::Flagge(e) => if en() != e { sprache_setzen(e); let s = self.seite; let (d, p) = (self.rm_daten, self.rm_plugin); self.zeige(s); self.rm_daten = d; self.rm_plugin = p },
            Akt::Seite(s) => self.zeige(s),
            Akt::Installieren => self.einrichten("install"),
            Akt::Reparieren => { self.w = self.jetzige_wahl(); self.einrichten("repair") }
            Akt::Aktualisieren => { self.w = self.jetzige_wahl(); self.einrichten("update") }
            Akt::Aendern => { self.w = self.jetzige_wahl(); self.zeige(Seite::Aendern) }
            Akt::Uebernehmen => self.einrichten("change"),
            Akt::EntfernenLos => self.entfernen(),
            Akt::Portabel => { let _ = std::process::Command::new(selbst()).arg("--app").spawn(); self.fertig = true }
            Akt::Ordner => { setup::oeffnen(&einstellungen::programmordner().to_string_lossy(), None); }
            Akt::Melden => self.melden(),
            Akt::AppAuf => karte_zeigen(),
            Akt::Mikro => {
                let v = self.mikros();
                let i = v.iter().position(|m| Some(m) == self.w.raum.as_ref()).unwrap_or(0);
                self.w.raum = Some(v[(i + 1) % v.len()].clone());
                self.mikro.clone_from(&self.w.raum);
            }
            Akt::Schalter(s) => {
                let alt = self.an(s);
                match s {
                    Sch::Start => self.w.startmenue = !alt, Sch::Desktop => self.w.desktop = !alt, Sch::Auto => self.w.autostart = !alt, Sch::Symbol => self.w.symbol = !alt,
                    Sch::Raum => if alt { self.mikro = self.w.raum.take() } else { self.w.raum = self.mikro.clone().or(self.p.mikrofone.first().cloned()) },
                    Sch::Plugin => self.w.plugin = !alt, Sch::RmDaten => self.rm_daten = !alt, Sch::RmPlugin => self.rm_plugin = !alt,
                }
                self.schalter.entry(s).or_insert(Fahrt::fest(alt as u8 as f64, 180.0, true)).hin(!alt as u8 as f64);
            }
        }
    }

    /// Oeffnet ein GitHub-Issue mit Version, Windows und dem Ende der Protokolle.
    fn melden(&self) {
        airpods::saeubern(&setup::logdatei());
        airpods::saeubern(&airpods::protokolldatei());
        setup::oeffnen(&format!("https://github.com/{REPO}/issues/new?title={}&body={}", url("Setup: "), url(&bericht(&self.p, self.fehler.as_deref()))), None);
    }

    fn takt(&mut self) {
        self.post_holen();
        let unter = self.gedrueckt.or(self.unter());
        for (a, f) in self.warm.iter_mut() { f.hin((Some(*a) == unter && !self.beschaeftigt) as u8 as f64) }
        if let Some(a) = unter { if !self.beschaeftigt { self.warm.entry(a).or_insert(Fahrt::fest(0.0, 150.0, false)).hin(1.0) } }
        self.melden.hin((unter == Some(Akt::Melden)) as u8 as f64);
        self.schwebt_seit = match (unter, self.schwebt_seit) { (Some(a), Some((b, s))) if a == b => Some((a, s)), (Some(a), _) => Some((a, Instant::now())), _ => None };
        self.malen();
    }
    fn unter(&self) -> Option<Akt> { let p = self.maus?; self.zonen.iter().rev().find(|z| z.0.hat(p)).map(|z| z.1) }

    fn malen(&mut self) {
        let formen = self.bauen();
        if self.leinwand.is_none() { self.leinwand = Leinwand::neu(&self.m, FENSTER, self.fensterhoehe(), self.skala); self.gemalt.clear() }
        if formen == self.gemalt { return }
        let Some(l) = &mut self.leinwand else { return };
        if let Err(e) = l.malen_frei(&self.m, &formen) { protokoll(&e.message()); self.leinwand = None; return }
        self.gemalt = formen;
        if self.fenster.is_invalid() { return }
        unsafe {
            let (q, g) = (POINT::default(), SIZE { cx: l.flaeche.b, cy: l.flaeche.h });
            let m = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let _ = UpdateLayeredWindow(self.fenster, None, None, Some(&g), Some(l.flaeche.dc), Some(&q), COLORREF(0), Some(&m), ULW_ALPHA);
        }
    }
}

/// Der Text fuer "Problem melden". Er wird oeffentlich: Nutzername und Geraetename bleiben draussen.
pub fn bericht(p: &Pruefung, fehler: Option<&str>) -> String {
    let mut s = format!("{}\n\n\n---\nVersion: {}\nWindows: {}\nAirPods: {} · Stream Deck: {} · Plugin: {}\n", if en() { "**What happened?**" } else { "**Was ist passiert?**" }, version::text(DIESE), windows_version(), p.airpods.as_deref().map(airpods::ohne_besitzer).as_deref().unwrap_or("-"), if p.streamdeck { "ja/yes" } else { "-" }, p.plugin_da.as_deref().unwrap_or("-"));
    if let Some(e) = fehler { s += &format!("Fehler/Error: {}\n", ohne_namen(&airpods::neutral(e))) }
    s += &format!("\n```\n{}\n```\n", log_ende(25));
    if s.chars().count() > 5500 { s = s.chars().take(5500).collect::<String>() + "\n…\n```" }
    s
}

fn url(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
fn windows_version() -> String { let k = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"; format!("10.0.{}", crate::register::maschine_lesen(k, "CurrentBuildNumber").unwrap_or_default()) }

thread_local! { static S: RefCell<Option<Setup>> = const { RefCell::new(None) }; }
fn mit<T>(f: impl FnOnce(&mut Setup) -> T) -> Option<T> { S.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let ort = |s: f32| ((l.0 as i16) as f32 / s, ((l.0 >> 16) as i16) as f32 / s);
    match m {
        WM_TIMER => { if mit(|s| { s.takt(); s.fertig }) == Some(true) { let _ = DestroyWindow(h); } return LRESULT(0) }
        WM_MOUSEMOVE => {
            mit(|s| s.maus = Some(ort(s.skala)));
            let mut e = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut e);
            return LRESULT(0)
        }
        WM_MOUSELEAVE => { mit(|s| s.maus = None); return LRESULT(0) }
        WM_LBUTTONDOWN => {
            let a = mit(|s| { s.maus = Some(ort(s.skala)); s.gedrueckt = s.unter(); s.gedrueckt }).flatten();
            if a.is_none() { let _ = ReleaseCapture(); SendMessageW(h, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0))); } // Fenster ziehen
            return LRESULT(0)
        }
        WM_LBUTTONUP => { mit(|s| { s.maus = Some(ort(s.skala)); let a = s.gedrueckt.take(); if a.is_some() && a == s.unter() { s.klick(a.unwrap()) } }); return LRESULT(0) }
        WM_MOUSEWHEEL => { mit(|s| s.roll = (s.roll - (w.0 >> 16) as i16 as f32 / 120.0 * 48.0).clamp(0.0, 2000.0)); return LRESULT(0) }
        WM_KEYDOWN if w.0 == VK_ESCAPE.0 as usize => { mit(|s| s.klick(Akt::Zu)); return LRESULT(0) }
        WM_CLOSE => { mit(|s| s.klick(Akt::Zu)); return LRESULT(0) }
        WM_SETCURSOR => { if let Ok(c) = LoadCursorW(None, if mit(|s| s.unter().is_some() && !s.beschaeftigt) == Some(true) { IDC_HAND } else { IDC_ARROW }) { SetCursor(Some(c)); } return LRESULT(1) }
        WM_DESTROY => { PostQuitMessage(0); return LRESULT(0) }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

pub fn lauf(args: &[String]) -> i32 {
    let hat = |s: &str| args.iter().any(|a| a == s);
    texte::sprache_von_windows();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        crate::geraete::com();
        let Ok(mut m) = Maler::neu() else { return 1 };
        m.raster = Some(GetDpiForSystem() as f32 / 96.0);
        let mut s = Setup::neu(Rc::new(m), if hat("--uninstall") { Some("remove") } else if hat("--setup") { Some("setup") } else { None }, GetDpiForSystem() as f32 / 96.0);
        s.still = hat("--quiet");
        s.hoehe_festlegen();
        let (b, h) = ((FENSTER * s.skala).ceil() as i32, (s.fensterhoehe() * s.skala).ceil() as i32);
        let modul = GetModuleHandleW(None).unwrap_or_default();
        let symbol = LoadIconW(Some(modul.into()), PCWSTR(1 as _)).unwrap_or_default();
        let klasse = w!("Kopfhoererpegel.Setup");
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: modul.into(), lpszClassName: klasse, hIcon: symbol, ..Default::default() });
        let mut frei = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut frei as *mut RECT as _), Default::default());
        let Ok(f) = CreateWindowExW(WS_EX_LAYERED | WS_EX_APPWINDOW, klasse, &HSTRING::from(t("name")), WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU, (frei.left + frei.right - b) / 2, (frei.top + frei.bottom - h) / 2, b, h, None, None, Some(modul.into()), None) else { return 1 };
        s.fenster = f;
        s.anfangen();
        S.with(|a| *a.borrow_mut() = Some(s));
        mit(Setup::takt);
        let _ = ShowWindow(f, SW_SHOW);
        let _ = SetForegroundWindow(f);
        SetTimer(Some(f), 1, 15, None);
        let mut n = MSG::default();
        while GetMessageW(&mut n, None, 0, 0).as_bool() { let _ = TranslateMessage(&n); DispatchMessageW(&n); }
        S.with(|a| a.borrow_mut().take()).map_or(1, |s| s.ergebnis)
    }
}

/// --render-setup <ordner>: jede Seite als Bild mit erfundenem Pruefergebnis, wie im Original.
pub fn testbilder(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut m = Maler::neu().map_err(|e| std::io::Error::other(e.message()))?;
    m.raster = Some(1.0);
    let m = Rc::new(m);
    for e in [false, true] {
        sprache_setzen(e);
        let mut s = Setup::neu(m.clone(), None, 1.5);
        s.hoehe_festlegen();
        s.p = Pruefung { airpods: Some("AirPods Pro 3".into()), streamdeck: true, plugin_neu: Some("26.11.26.0".into()), version: Some([26, 11, 26, 0]), mikrofone: vec!["Mikrofon (USB-Mikrofon)".into(), "Mikrofon (Realtek Audio)".into()], ..Default::default() };
        for (n, seite) in [("1-pruefen", Seite::Einrichten), ("2-anpassen", Seite::Anpassen), ("3-fortschritt", Seite::Schritte), ("4-fertig", Seite::Fertig(true)), ("5-installiert", Seite::Verwalten), ("6-aendern", Seite::Aendern), ("7-entfernen", Seite::Entfernen), ("8-fehler", Seite::Gescheitert)] {
            s.titel = t("check_title").into();
            s.zeilen = ["step_stop", "step_copy", "step_start", "step_desktop", "step_auto", "step_tray", "step_sd"].iter().map(|k| Zeile { text: t(k).into(), zeichen: if *k == "step_sd" { Zeichen::Dreht } else { Zeichen::Ok }, notiz: String::new(), seit: Instant::now() - Duration::from_secs(9) }).collect();
            s.fehler = Some(f("failed_sub", &[t("step_check"), t("not_running")]));
            if n == "6-aendern" { s.w.raum = s.p.mikrofone.first().cloned() }
            if n == "7-entfernen" { s.p.installiert = true }
            s.zeige(seite);
            s.seit = Instant::now() - Duration::from_secs(9);
            s.start = Instant::now();
            s.malen();
            let l = s.leinwand.as_ref().unwrap();
            std::fs::write(dir.join(format!("{n}-{}.png", if e { "en" } else { "de" })), png_aus(l.flaeche.punkte(), l.flaeche.b, l.flaeche.h))?;
        }
    }
    Ok(())
}
