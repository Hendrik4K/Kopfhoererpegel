//! Die Karte ueber der Taskleiste (Popup.cs): Pegelansicht und Einstellungen. Hier steckt alles ausser dem
//! Fenster selbst: Zustand, Bewegungen, Anordnung, Mausbereiche. Masse in DIP, Ursprung = linke obere Ecke der Karte.

use crate::{airpods, farben::*, gdi::{mit_alpha, teile, Farbe}, geraete::kurz_mikro, malen::*, messung::Messwert, pegel::{status, Status}, version::{self, Version}};
use std::{rc::Rc, sync::{mpsc::*, Arc}, thread, time::{Duration, Instant}};

pub const BALKEN: f32 = 316.0; // 18 Segmente a 10 mit 8 Abstand
pub const BREITE: f32 = BALKEN + 56.0;
pub const ECKE: f32 = 49.0;
const RAND: f32 = 28.0;
const SEGMENTE: i32 = 18;
const MIN: f64 = 20.0;
const INHALT: f32 = BALKEN - 28.0; // Breite in der Blase
const KNOPF: f32 = 22.0;
const BEENDEN_H: f32 = 66.0;
const HELLGRAU: Farbe = 0xFFC8C8C8;
const BLAU: Farbe = 0xFF0A84FF;
const fn weiss(a: u8) -> Farbe { (a as u32) << 24 | 0xFFFFFF }

const TEXT_KOPFHOERER: &str = "Der Pegel wird aus dem Ton berechnet, nicht im Ohr gemessen. Zeigt die Karte mehr oder weniger als dein iPhone, gleichst du das hier Schritt für Schritt an.";
const TEXT_RAUM: &str = "Halte dein Handy mit einer Dezibel-Mess-App\nan dein Mikrofon.";
const TEXT_SPRACHE: &str = "Spricht eine App wie Claude oder läuft ein Anruf, wird alles andere so viel leiser und danach sanft wieder lauter.";
const TSCHUESS: &str = "Verbindung beenden";

/// Alles, was die Karte von der App braucht. Im Testbild-Modus nachgebildet.
#[allow(unused_variables)]
pub trait Umfeld: Send + Sync {
    fn autostart(&self) -> bool { true }
    fn setze_autostart(&self, an: bool) {}
    fn kalibrierung(&self) -> f64 { 106.0 }
    fn setze_kalibrierung(&self, v: f64) {}
    fn kalibrierung_standard(&self) -> f64 { 106.0 }
    fn speichern(&self) {}
    fn mikrofone(&self) -> Vec<String> { vec![] }
    fn raumgeraet(&self) -> Option<String> { None }
    fn setze_raumgeraet(&self, name: &str) {}
    fn absenken(&self) -> f64 { 0.0 }
    fn setze_absenken(&self, v: f64) {}
    fn sprecher(&self) -> Option<String> { None }
    fn kann_verbinden(&self) -> bool { false }
    fn versuch(&self) -> u32 { 1 }
    fn hinweis(&self) -> Option<&'static str> { None }
    fn verbinden(&self, an: bool) -> bool { false }
    fn neueste_version(&self) -> Option<Version> { None }
    fn sucht_updates(&self) -> bool { false }
    fn einspielen(&self) -> bool { false }
    fn beenden(&self) {}
    fn neu_starten(&self) {}
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Zone { Kreis, Status, Autostart, Kalib, Sprache, Schritt(u8), RadRaum, RadSprache, ReglerRaum, ReglerSprache, Mikro, Beenden, NeuStarten, Update, ListeFlaeche, Eintrag(usize) }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Zeiger { Pfeil, Hand, Schieben }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Modus { Kalib, Sprache }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Verb { Keine, Verbindet, Trennt, Fehler }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Update { Ruhe, Sucht, Aktuell, Neu, Laedt, SucheFehler, Fehler }
enum Ereignis { Verb(bool), Gefunden(Option<Version>), Eingespielt }

fn sanft(t: f64) -> f64 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn hin(v: f64, ziel: f64, schritt: f64) -> f64 { if v < ziel { ziel.min(v + schritt) } else { ziel.max(v - schritt) } }
fn deck(f: Farbe, a: f64) -> Farbe { mit_alpha((teile(f)[0] as f64 * a.clamp(0.0, 1.0)).round() as u8, f) }
fn p2(a: (f64, f64), b: (f64, f64), t: f64) -> (f64, f64) { (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t) }

/// Text, der durch Aus- und Einblenden wechselt. Ein neuer Wunsch waehrenddessen aendert nur das Ziel.
#[derive(Clone)]
struct Weich { text: String, ziel: String, stand: f64, deckkraft: f64 }
impl Weich {
    fn neu() -> Self { Self { text: String::new(), ziel: String::new(), stand: 1.0, deckkraft: 1.0 } }
    fn setze(&mut self, t: &str, sofort: bool) { if self.ziel != t { self.ziel = t.into() } if sofort { self.text.clone_from(&self.ziel); self.stand = 1.0; self.deckkraft = 1.0 } }
    fn schritt(&mut self) {
        if self.text != self.ziel { self.stand = (self.stand - 1.0 / 6.0).max(0.0); if self.stand <= 0.0 { self.text.clone_from(&self.ziel) } } else { self.stand = (self.stand + 1.0 / 7.8).min(1.0) }
        self.deckkraft = sanft(self.stand);
    }
}

/// 200 ms weicher Uebergang der Liste in der Blase.
#[derive(Clone, Copy)]
struct Blende { von: f64, nach: f64, start: Instant, ms: f64 }
impl Blende {
    fn fest(v: f64) -> Self { Self { von: v, nach: v, start: Instant::now(), ms: 0.0 } }
    fn wert(&self) -> f64 { let t = if self.ms <= 0.0 { 1.0 } else { (self.start.elapsed().as_secs_f64() * 1000.0 / self.ms).min(1.0) }; self.von + (self.nach - self.von) * t * (2.0 - t) }
    fn nach(&mut self, v: f64) { *self = Self { von: self.wert(), nach: v, start: Instant::now(), ms: 200.0 } }
    fn laeuft(&self) -> bool { self.von != self.nach && self.start.elapsed().as_secs_f64() * 1000.0 < self.ms }
}

type Marke = [(f64, f64); 4];
const HAKEN: Marke = [(6.4, 11.4), (9.6, 14.4), (9.6, 14.4), (15.6, 7.8)];
const AUSRUF: Marke = [(11.0, 5.8), (11.0, 9.0), (11.0, 9.0), (11.0, 12.2)];
const STRICH: Marke = [(7.0, 11.0), (11.0, 11.0), (11.0, 11.0), (15.0, 11.0)];
const KREUZ: Marke = [(7.3, 7.3), (14.7, 14.7), (14.7, 7.3), (7.3, 14.7)];

#[derive(Clone)]
enum Wahl { Mikro(String), Nichts }
#[derive(Clone)]
struct Eintrag { titel: String, unter: Option<String>, an: bool, wahl: Wahl }

pub struct Karte {
    pub u: Arc<dyn Umfeld>, m: Rc<Maler>, post: (Sender<Ereignis>, Receiver<Ereignis>),
    // Fenster
    pub sichtbar: bool, pub angeheftet: bool, pub blendet_aus: bool, pub deckkraft: f64,
    blende: Option<(f64, f64, f64, Instant)>, blende_schnell: bool,
    // Pegelansicht
    startet: bool, raum: bool, gezeigt: f64, vorn: i32, takt: f64, an: [f64; 18],
    uhr: f64, letzter_ton: f64, letzter: Status, wert: Messwert, zahl: f64, zahl_ziel: f64, zahl_bild: u32, falte: f64,
    punktfarbe: Farbe, wertfarbe: Farbe, marke: Marke, ausruf: f64, status: Weich, statusfarbe: Farbe, bereich: Weich, intro: f64,
    // Verbinden
    verb: Verb, verb_seit: f64, verb_fertig: Option<(bool, f64)>, ok_bis: f64, angeboten: bool, x: f64, getippt: f64,
    kreisel_rot: bool, kreisel: f64, kreisel_winkel: f64, kreisel_phase: f64, hinweis: Option<String>, hinweis_bis: f64, hinweis_stand: f64, hinweis_text: Weich,
    // Einstellungen
    pub einstellungen: bool, auf: f64, auf_ziel: f64, modus: Modus, danach: Option<Modus>, mix: f64, hoehe: f64, bewegt: bool,
    autostart: bool, leuchtet: Option<(Modus, Instant)>, regler_start: f64, regler: f64, sprache: f64, sprecher: Option<String>, raumkraft: f64,
    mikro: String, liste: Vec<Eintrag>, liste_auf: bool, liste_deck: Blende, inhalt_deck: Blende, liste_roll: f32,
    update: Update, update_version: Option<Version>, update_wann: Option<Instant>, pub version: String,
    // Maus
    maus: Option<(f32, f32)>, zieht: Option<Zone>, zonen: Vec<(R, Zone)>, pegelhoehe: f32,
    /// Fuer Testbilder: Bereich, Kreis, Verbinden-Text unter dem Zeiger.
    pub zeiger_fest: Option<(bool, bool, bool)>,
}

impl Karte {
    pub fn neu(u: Arc<dyn Umfeld>, m: Rc<Maler>) -> Self {
        let zeile = m.mass(&t("0", 21.0).fett()).1;
        let pegelhoehe = 18.0 + zeile.max(23.0) + 12.0 + 58.0 + 16.0;
        Self {
            u, m, post: channel(), sichtbar: false, angeheftet: false, blendet_aus: false, deckkraft: 0.0, blende: None, blende_schnell: false,
            startet: false, raum: false, gezeigt: MIN, vorn: -1, takt: 0.5, an: [0.0; 18], uhr: 0.0, letzter_ton: -100.0, letzter: Status::Ok, wert: Default::default(),
            zahl: 0.0, zahl_ziel: 0.0, zahl_bild: 0, falte: 1.0, punktfarbe: GRAU, wertfarbe: WEISS, marke: STRICH, ausruf: 0.0, status: Weich::neu(), statusfarbe: WEISS, bereich: Weich::neu(), intro: 99.0,
            verb: Verb::Keine, verb_seit: 0.0, verb_fertig: None, ok_bis: -1.0, angeboten: false, x: 0.0, getippt: 0.0, kreisel_rot: false, kreisel: 0.0, kreisel_winkel: 0.0, kreisel_phase: 0.0,
            hinweis: None, hinweis_bis: 0.0, hinweis_stand: 0.0, hinweis_text: Weich { deckkraft: 0.0, ..Weich::neu() },
            einstellungen: false, auf: 0.0, auf_ziel: 0.0, modus: Modus::Kalib, danach: None, mix: 1.0, hoehe: pegelhoehe as f64, bewegt: false,
            autostart: false, leuchtet: None, regler_start: 0.0, regler: 0.0, sprache: 0.0, sprecher: None, raumkraft: f64::NAN, mikro: "–".into(),
            liste: vec![], liste_auf: false, liste_deck: Blende::fest(0.0), inhalt_deck: Blende::fest(1.0), liste_roll: 0.0,
            update: Update::Ruhe, update_version: None, update_wann: None, version: version::text(version::DIESE),
            maus: None, zieht: None, zonen: vec![], pegelhoehe, zeiger_fest: None,
        }
    }

    pub fn hoehe(&self) -> f32 { self.hoehe as f32 }
    /// So hoch kann die Karte hoechstens werden (Blase offen, mit etwas Luft).
    pub const HOECHSTENS: f32 = 480.0;
    pub fn ecke(&self) -> f32 { ECKE.min(self.hoehe as f32 / 2.0) }
    fn airpods_an(&self) -> bool { self.wert.verbunden && !self.wert.raum }

    pub fn setze_startet(&mut self, an: bool) { self.startet = an; if an && self.intro > 4.0 { self.intro = 0.0 } }
    pub fn intro_neu(&mut self) { self.intro = 0.0 }

    pub fn setze_raum(&mut self, an: bool) {
        if self.raum == an { return }
        self.raum = an;
        if an && self.auf_ziel > 0.5 && self.modus == Modus::Kalib { self.regler_beginnt() }
        if !self.mikro_darf() { self.liste_zu() }
        if self.einstellungen { self.hoehe_folgt(true) }
    }

    // ---- Ein- und Ausblenden des Fensters ----

    pub fn einblenden(&mut self) { self.blendet_aus = false; self.blende = Some((self.deckkraft, 1.0, 420.0, Instant::now())) }
    pub fn ausblenden(&mut self, schnell: bool) {
        if !self.sichtbar || self.blendet_aus { return }
        self.blendet_aus = true;
        self.angeheftet = false;
        self.blende_schnell = schnell;
        self.blende = Some((self.deckkraft, 0.0, if schnell { 250.0 } else { 450.0 }, Instant::now()));
        self.blendschritt();
    }
    pub fn blendschritt(&mut self) {
        let Some((von, nach, ms, start)) = self.blende else { return };
        let t = (start.elapsed().as_secs_f64() * 1000.0 / ms).min(1.0);
        // Beim Zeigen weich auslaufend, beim Verschwinden weich anlaufend; der schnelle Weg ist vom ersten Bild an sichtbar.
        let e = if nach > von { 1.0 - (1.0 - t).powi(3) } else if self.blende_schnell { t * (2.0 - t) } else { t * t * t };
        self.deckkraft = von + (nach - von) * e;
        if t < 1.0 { return }
        self.blende = None;
        if self.blendet_aus { self.sichtbar = false; self.blendet_aus = false; self.zeige(false, true); self.setze_startet(false) }
    }

    /// Muss gerade oefter als 30-mal je Sekunde gezeichnet werden?
    pub fn in_bewegung(&self) -> bool { self.blende.is_some() || self.bewegt || self.liste_deck.laeuft() || self.inhalt_deck.laeuft() }

    // ---- Takt ----

    /// Jeder Takt, auch unsichtbar: merkt sich, wie lange es schon still ist.
    pub fn beobachten(&mut self, r: &Messwert, dt: f64) {
        while let Ok(e) = self.post.1.try_recv() { self.ereignis(e) }
        self.uhr += dt;
        self.wert = r.clone();
        if r.verbunden && !r.pegel.is_nan() { self.letzter_ton = self.uhr; self.letzter = status(r.verbunden, r.pegel) }
    }

    fn ereignis(&mut self, e: Ereignis) {
        match e {
            Ereignis::Verb(ok) => self.verb_fertig = Some((ok, self.uhr)),
            Ereignis::Gefunden(v) => {
                self.update_wann = Some(Instant::now());
                (self.update, self.update_version) = match v { None => (Update::SucheFehler, None), Some(v) if v > version::DIESE => (Update::Neu, Some(v)), _ => (Update::Aktuell, None) };
            }
            Ereignis::Eingespielt => if self.update == Update::Laedt { self.update = Update::Fehler },
        }
    }

    /// Viermal je Sekunde.
    pub fn auffrischen(&mut self, r: &Messwert) {
        self.wert = r.clone();
        if self.raum && self.einstellungen && self.auf_ziel > 0.5 && self.modus == Modus::Kalib && !r.stumm && r.roh.is_finite() {
            let p = 10f64.powf((r.roh - r.roh_kalibrierung) / 10.0);
            self.raumkraft = if self.raumkraft.is_nan() { p } else { self.raumkraft * 0.7 + p * 0.3 }; // etwa 1 s
        }
        if self.einstellungen && self.auf_ziel > 0.5 && self.modus == Modus::Sprache { self.sprecher = if self.sprache < 0.0 { self.u.sprecher() } else { None } }
    }

    /// 30-mal je Sekunde, solange die Karte zu sehen ist.
    pub fn bewegen(&mut self, r: &Messwert) {
        self.beobachten(r, 1.0 / 30.0);
        let sofort = !self.sichtbar || self.deckkraft < 0.05;
        self.texte(r, sofort);
        if self.intro <= 90.0 {
            self.intro += 1.0 / 30.0;
            if self.startet && self.intro > 4.0 { self.intro = 4.0 }
            if self.intro > 5.0 { self.intro = 99.0 }
        }
        self.hoehe_folgt(sofort);
        let s = status(r.verbunden, r.pegel);
        let spielt = !matches!(s, Status::Aus | Status::Stille);
        let ziel = if spielt { r.pegel } else { MIN - 10.0 };
        self.gezeigt += (ziel - self.gezeigt) * if ziel > self.gezeigt { 0.25 } else { 0.10 };
        if !spielt && self.gezeigt < MIN { self.vorn = -1 } else {
            self.vorn = self.vorn.max(0);
            while self.vorn < SEGMENTE - 1 && self.gezeigt > MIN + (self.vorn + 1) as f64 * 5.0 + 1.0 { self.vorn += 1 }
            while self.vorn > 0 && self.gezeigt < MIN + self.vorn as f64 * 5.0 - 1.0 { self.vorn -= 1 }
        }
        let ab = if spielt && !r.schnell.is_nan() { r.schnell - r.pegel } else { -4.0 };
        let k = (0.5 + ab / 8.0).clamp(0.0, 1.0);
        self.takt += (k - self.takt) * if k > self.takt { 0.9 } else { 0.45 };
        for (i, a) in self.an.iter_mut().enumerate() {
            *a += (if i as i32 <= self.vorn { 1.0 } else { 0.0 } - *a) * 0.3;
        }
    }

    /// Fuer Testbilder und das Oeffnen: der Zustand ohne Uebergaenge.
    pub fn sofort(&mut self) { let r = self.wert.clone(); self.texte(&r, true); self.hoehe_folgt(true) }

    fn texte(&mut self, r: &Messwert, sofort: bool) {
        let s = status(r.verbunden, r.pegel);
        let spielt = !matches!(s, Status::Aus | Status::Stille);
        let still = self.uhr - self.letzter_ton;
        // Musik gestoppt: erst faellt die Zahl auf 0 und der Status bleibt, nach einigen Sekunden "Keine Wiedergabe".
        let pausiert = !spielt && r.verbunden && still < 5.0;
        let airpods = self.airpods_an();
        let mut zeigt = if spielt { s } else if pausiert { self.letzter } else { s };
        if !spielt && airpods && self.uhr < self.ok_bis { zeigt = Status::Ok }
        self.verb_folgt(airpods);
        self.hinweis_folgt(airpods, sofort);

        let angebot = !airpods && self.verb == Verb::Keine && self.u.kann_verbinden();
        self.angeboten = angebot;
        let text = match self.verb {
            Verb::Verbindet => if self.u.versuch() >= 2 { "Zweiter Versuch …" } else { "Verbinde …" },
            Verb::Trennt => "Trenne …",
            Verb::Fehler => "Fehlgeschlagen",
            Verb::Keine if angebot => "Jetzt verbinden",
            _ => match zeigt { Status::Aus => "Nicht verbunden", Status::Stille => if r.stumm { "Stumm" } else { "Keine Wiedergabe" }, Status::Ok => "OK", Status::Laut => "Laut", Status::SehrLaut => "Sehr laut" },
        };
        let farbe_text = match self.verb { Verb::Fehler => ROT, Verb::Keine => WEISS, _ => GRAU };

        // Zeiger auf dem Kreis verbundener AirPods: er wird zum roten X, der Text tippt "Verbindung beenden".
        let will_x = airpods && self.verb == Verb::Keine && self.kreis_unter_zeiger();
        let dt = if sofort { 1.0 } else { 1.0 / 30.0 };
        self.x = if sofort { will_x as u8 as f64 } else { hin(self.x, will_x as u8 as f64, dt / 0.34) };
        let laenge = text.chars().count();
        let ende = (laenge + TSCHUESS.chars().count()) as f64;
        self.getippt = self.getippt.min(ende);
        let ziel = if will_x { ende } else { 0.0 };
        self.getippt = if sofort { ziel } else { hin(self.getippt, ziel, dt * 46.0) };

        self.status.setze(text, sofort);
        let bereich = if self.bereich_unter_zeiger() && (spielt || pausiert) && !angebot && !will_x && self.getippt < 0.01 { match zeigt { Status::Ok => "20–79 dB", Status::Laut => "80–89 dB", Status::SehrLaut => "ab 90 dB", _ => "" } } else { "" };
        self.bereich.setze(bereich, sofort);
        if self.getippt > 0.01 {
            // Buchstabe fuer Buchstabe: der alte Text geht von rechts, dann baut sich der rote von links auf (und zurueck).
            let n = self.getippt.round_ties_even() as usize;
            self.status.text = if n <= laenge { text.chars().take(laenge - n).collect() } else { TSCHUESS.chars().take(n - laenge).collect() };
            self.status.deckkraft = 1.0;
            self.statusfarbe = if n <= laenge { farbe_text } else { ROT };
        } else {
            self.status.schritt();
            self.statusfarbe = mischen(self.statusfarbe, farbe_text, if sofort { 1.0 } else { 0.2 });
        }
        self.bereich.schritt();

        let form = match zeigt { Status::Ok => HAKEN, Status::Laut | Status::SehrLaut => AUSRUF, _ => STRICH };
        let k = if sofort { 1.0 } else { 0.2 };
        for (m, z) in self.marke.iter_mut().zip(form) { *m = if (z.0 - m.0).abs() + (z.1 - m.1).abs() < 0.01 { z } else { p2(*m, z, k) } }
        let z = (form == AUSRUF) as u8 as f64;
        self.ausruf = if (z - self.ausruf).abs() < 0.002 { z } else { self.ausruf + (z - self.ausruf) * k };
        self.punktfarbe = mischen(self.punktfarbe, farbe(zeigt), if sofort { 1.0 } else { 0.16 });

        let beschaeftigt = matches!(self.verb, Verb::Verbindet | Verb::Trennt) as u8 as f64;
        self.kreisel = if sofort { beschaeftigt } else { hin(self.kreisel, beschaeftigt, 1.0 / 9.0) };
        if self.kreisel > 0.0 { self.kreisel_winkel = (self.kreisel_winkel + 360.0 / 0.95 / 30.0) % 360.0; self.kreisel_phase += 1.0 / 1.4 / 30.0 }

        // Die Zahl: viermal je Sekunde, zaehlt beim Stoppen auf 0 und klappt dann zu einem Strich zusammen.
        if spielt { if sofort || self.zahl_bild % 8 == 0 { self.zahl_ziel = r.pegel } if !sofort { self.zahl_bild = self.zahl_bild.wrapping_add(1) } } else { self.zahl_ziel = 0.0 }
        self.zahl = if sofort || (self.zahl_ziel - self.zahl).abs() < 1.5 { self.zahl_ziel } else { self.zahl + (self.zahl_ziel - self.zahl) * 0.18 };
        let fz = if !r.verbunden || (!spielt && still >= 6.2) { 1.0 } else { 0.0 };
        self.falte = if sofort { fz } else { hin(self.falte, fz, 1.0 / (0.45 * 30.0)) };
        self.wertfarbe = mischen(self.wertfarbe, if spielt && matches!(s, Status::Laut | Status::SehrLaut) { farbe(s) } else { WEISS }, if sofort { 1.0 } else { 0.2 });
    }

    // ---- Verbinden und Trennen ----

    fn verb_starten(&mut self, an: bool) {
        self.verb = if an { Verb::Verbindet } else { Verb::Trennt };
        self.verb_seit = self.uhr;
        self.verb_fertig = None;
        self.kreisel_rot = !an;
        let (u, p) = (self.u.clone(), self.post.0.clone());
        thread::spawn(move || { let ok = u.verbinden(an); let _ = p.send(Ereignis::Verb(ok)); });
    }

    fn verb_folgt(&mut self, airpods: bool) {
        match self.verb {
            Verb::Verbindet if airpods => { self.verb = Verb::Keine; self.ok_bis = self.uhr + 4.0 }
            Verb::Trennt if !airpods => self.verb = Verb::Keine,
            Verb::Verbindet | Verb::Trennt => if self.verb_fertig.is_some_and(|(ok, wann)| !ok || self.uhr - wann > 6.0) { self.verb = Verb::Fehler; self.verb_seit = self.uhr },
            Verb::Fehler if self.uhr - self.verb_seit > 2.5 => self.verb = Verb::Keine,
            _ => {}
        }
    }

    /// Der naechste Schritt in einfachen Worten an der Stelle des Balkens, bis sie da sind oder eine Minute vergangen ist.
    fn hinweis_folgt(&mut self, airpods: bool, sofort: bool) {
        let naechster = self.u.hinweis();
        if airpods { self.hinweis = None }
        else if self.verb == Verb::Verbindet { self.hinweis = if self.u.versuch() >= 2 { naechster.map(Into::into) } else { None }; if self.hinweis.is_some() { self.hinweis_bis = self.uhr + 60.0 } }
        else if self.verb == Verb::Fehler { self.hinweis = Some(naechster.unwrap_or(airpods::HINWEIS_NOCHMAL).into()); self.hinweis_bis = self.uhr + 60.0 }
        else if self.uhr > self.hinweis_bis { self.hinweis = None }
        if let Some(h) = &self.hinweis { self.hinweis_text.setze(h, sofort || self.hinweis_stand < 0.01) }
        let z = self.hinweis.is_some() as u8 as f64;
        self.hinweis_stand = if sofort { z } else { hin(self.hinweis_stand, z, 1.0 / (0.35 * 30.0)) };
        if self.hinweis_stand > 0.0 { self.hinweis_text.schritt() }
        self.hinweis_text.deckkraft = self.hinweis_text.deckkraft.min(sanft(self.hinweis_stand));
    }

    pub fn verb_fuer_bild(&mut self, v: Verb) { self.verb = v; self.verb_seit = self.uhr; self.verb_fertig = None; self.kreisel_rot = v == Verb::Trennt }
    pub fn update_fuer_bild(&mut self, u: Update, v: Option<Version>) { self.update = u; self.update_version = v }

    // ---- Einstellungen: Ansicht und Blase ----

    pub fn zeige(&mut self, einstellungen: bool, sofort: bool) {
        if einstellungen == self.einstellungen && !sofort { return }
        self.einstellungen = einstellungen;
        if einstellungen { self.autostart = self.u.autostart() }
        self.blase(Modus::Kalib, false, true);
        self.zieht = None;
        if sofort { self.hoehe_folgt(true) }
        self.mix = if sofort { 1.0 } else { 0.0 };
        if !sofort { self.bewegt = true }
    }

    /// Oeffnet oder schliesst eine Blase. Ist gerade eine andere offen, schliesst die zuerst.
    pub fn blase(&mut self, modus: Modus, auf: bool, sofort: bool) {
        self.danach = None;
        if auf && modus != self.modus {
            if self.auf > 0.0 && !sofort { self.danach = Some(modus); self.auf_ziel = 0.0; self.bewegt = true; return }
            self.modus = modus;
        }
        if auf && self.auf_ziel < 0.5 { self.oeffnet() }
        self.auf_ziel = auf as u8 as f64;
        if sofort { self.auf = self.auf_ziel; self.liste_pruefen(); self.hoehe_folgt(true) } else { self.bewegt = true }
    }

    fn oeffnet(&mut self) {
        match self.modus {
            Modus::Sprache => { self.sprache = self.u.absenken(); self.sprecher = if self.sprache < 0.0 { self.u.sprecher() } else { None } }
            Modus::Kalib => { self.update_von_selbst(); if self.raum { self.regler_beginnt() } }
        }
    }

    /// Alle 15 ms, solange sich die Blase oder der Ansichtswechsel bewegt.
    pub fn blasenschritt(&mut self) {
        if !self.bewegt { return }
        let tempo = 0.015 / if self.auf_ziel > self.auf { 0.38 } else { 0.3 };
        self.auf = hin(self.auf, self.auf_ziel, tempo);
        if self.auf == 0.0 { if let Some(m) = self.danach.take() { self.modus = m; self.oeffnet(); self.auf_ziel = 1.0 } }
        self.mix = (self.mix + 0.12).min(1.0);
        self.liste_pruefen();
        if self.einstellungen && self.mix >= 1.0 { self.hoehe_folgt(true) } // die Karte folgt der Blase genau
        if self.auf == self.auf_ziel && self.mix >= 1.0 { self.bewegt = false }
    }

    fn mikro_mix(&self) -> f64 { if self.raum && self.modus == Modus::Kalib { sanft((self.auf - 0.2) / 0.6) } else { 0.0 } }
    fn mikro_darf(&self) -> bool { self.mikro_mix() >= 0.5 }
    fn liste_pruefen(&mut self) { if self.liste_auf && !self.mikro_darf() { self.liste_zu() } }

    fn inhalt_hoehe(&self) -> f32 {
        if self.einstellungen { 34.0 + self.blase_hoehe().1 * sanft(self.auf) as f32 + self.pegelhoehe - 34.0 } else { self.pegelhoehe }
    }
    fn hoehe_folgt(&mut self, sofort: bool) {
        let ziel = self.inhalt_hoehe() as f64;
        self.hoehe = if sofort || (ziel - self.hoehe).abs() < 0.3 { ziel } else { self.hoehe + (ziel - self.hoehe) * 0.32 };
    }

    /// Hoehe des Inhalts der Blase und Platz, den sie braucht.
    fn blase_hoehe(&self) -> (f32, f32) {
        let h = |x: &T| self.m.mass(x).1;
        let kopf = h(&t("0", 20.0).fett()).max(h(&t("0", 13.0)) + 3.0);
        let inhalt = match self.modus {
            Modus::Kalib if self.raum => h(&t(TEXT_RAUM, 13.0).absatz(INHALT, 18.0)) + 10.0 + kopf + 6.0 + 36.0,
            Modus::Kalib => h(&t(TEXT_KOPFHOERER, 13.0).absatz(INHALT, 18.0)) + 40.0,
            Modus::Sprache => h(&t(TEXT_SPRACHE, 13.0).absatz(INHALT, 18.0)) + 10.0 + kopf + 6.0 + 36.0,
        };
        (inhalt, (inhalt + 25.0).ceil() + 12.0)
    }

    // ---- Regler ----

    fn regler_beginnt(&mut self) {
        self.regler = self.u.kalibrierung();
        self.regler_start = self.regler;
        self.mikro = kurz_mikro(&self.u.raumgeraet().unwrap_or("–".into())).to_string();
    }
    fn regler_setzen(&mut self, v: f64) {
        let v = (v.clamp(self.regler_start - 15.0, self.regler_start + 15.0) / 0.5).round_ties_even() * 0.5;
        if v == self.regler { return }
        self.regler = v;
        self.u.setze_kalibrierung(v);
        self.leuchtet = Some((Modus::Kalib, Instant::now()));
    }
    fn sprache_setzen(&mut self, v: f64) {
        let v = v.clamp(-30.0, 0.0).round_ties_even();
        if v == self.sprache { return }
        self.sprache = v;
        self.u.setze_absenken(v);
        self.leuchtet = Some((Modus::Sprache, Instant::now()));
    }
    // ---- Updates ----

    fn update_von_selbst(&mut self) {
        let alt = self.update_wann.is_none_or(|w| w.elapsed() > Duration::from_secs(600));
        if matches!(self.update, Update::Ruhe | Update::SucheFehler) || (matches!(self.update, Update::Aktuell | Update::Neu) && alt) { self.update_suchen() }
    }
    fn update_suchen(&mut self) {
        if !self.u.sucht_updates() { return }
        self.update = Update::Sucht;
        let (u, p) = (self.u.clone(), self.post.0.clone());
        thread::spawn(move || { let _ = p.send(Ereignis::Gefunden(u.neueste_version())); });
    }
    fn update_klick(&mut self) {
        match self.update {
            Update::Sucht | Update::Laedt => {}
            Update::Neu | Update::Fehler => {
                if !self.u.sucht_updates() { return }
                self.update = Update::Laedt;
                let (u, p) = (self.u.clone(), self.post.0.clone());
                // Bei Erfolg beendet das Setup diese App gleich. Laeuft sie nach 90 s noch, bietet die Zeile es wieder an.
                thread::spawn(move || { if u.einspielen() { thread::sleep(Duration::from_secs(90)) } let _ = p.send(Ereignis::Eingespielt); });
            }
            _ => self.update_suchen(),
        }
    }

    // ---- Liste in der Blase ----

    pub fn mikro_liste(&mut self, sofort: bool) {
        let (alle, wahl) = (self.u.mikrofone(), self.u.raumgeraet());
        let ist = |n: &str| wahl.as_ref().is_some_and(|w| n.to_lowercase().contains(&w.to_lowercase()));
        self.mikro = kurz_mikro(alle.iter().find(|n| ist(n)).unwrap_or(&wahl.clone().unwrap_or("–".into()))).to_string();
        let l = alle.iter().map(|n| Eintrag { titel: kurz_mikro(n).into(), unter: (kurz_mikro(n) != n).then(|| n.clone()), an: ist(n), wahl: if ist(n) { Wahl::Nichts } else { Wahl::Mikro(n.clone()) } }).collect();
        self.liste_oeffnen(l, sofort);
    }

    fn liste_oeffnen(&mut self, l: Vec<Eintrag>, sofort: bool) {
        self.liste = l;
        self.liste_roll = 0.0;
        self.liste_auf = true;
        if sofort { self.inhalt_deck = Blende::fest(0.0); self.liste_deck = Blende::fest(1.0) } else { self.inhalt_deck.nach(0.0); self.liste_deck.nach(1.0) }
    }
    fn liste_zu(&mut self) { if !self.liste_auf { return } self.liste_auf = false; self.inhalt_deck.nach(1.0); self.liste_deck.nach(0.0) }

    fn waehlen(&mut self, i: usize) {
        let Some(e) = self.liste.get(i).cloned() else { return };
        self.liste_zu();
        match e.wahl {
            Wahl::Mikro(n) => { self.u.setze_raumgeraet(&n); self.mikro = e.titel }
            Wahl::Nichts => {}
        }
    }

    // ---- Maus ----

    pub fn maus(&mut self, p: Option<(f32, f32)>) {
        self.maus = p;
        if let (Some(z), Some((x, _))) = (self.zieht, p) { self.schieben(z, x) }
    }
    fn unter(&self) -> Option<Zone> { let p = self.maus?; self.zonen.iter().rev().find(|(q, _)| q.hat(p)).map(|x| x.1) }
    fn schwebt(&self, z: Zone) -> bool { self.zieht.is_none() && self.unter() == Some(z) }
    /// Mitte eines Klickfelds der zuletzt gebauten Ansicht (Tests).
    pub fn mitte(&self, z: Zone) -> Option<(f32, f32)> { self.zonen.iter().find(|x| x.1 == z).map(|x| (x.0.x + x.0.b / 2.0, x.0.y + x.0.h / 2.0)) }
    pub fn zieht(&self) -> bool { self.zieht.is_some() }

    pub fn zeiger(&self) -> Zeiger {
        match self.zieht.or(self.unter()) {
            Some(Zone::ReglerRaum | Zone::ReglerSprache) => Zeiger::Schieben,
            Some(Zone::Kreis) => if self.airpods_an() && self.verb == Verb::Keine { Zeiger::Hand } else { Zeiger::Pfeil },
            Some(Zone::Status) => if self.angeboten { Zeiger::Hand } else { Zeiger::Pfeil },
            Some(Zone::Update) => if matches!(self.update, Update::Sucht | Update::Laedt) { Zeiger::Pfeil } else { Zeiger::Hand },
            None | Some(Zone::RadRaum | Zone::RadSprache | Zone::ListeFlaeche) => Zeiger::Pfeil,
            _ => Zeiger::Hand,
        }
    }

    fn schieben(&mut self, z: Zone, x: f32) {
        let anteil = (((x - RAND - 15.0) - KNOPF / 2.0) / (INHALT - KNOPF)).clamp(0.0, 1.0) as f64;
        match z {
            Zone::ReglerRaum => self.regler_setzen(self.regler_start - 15.0 + anteil * 30.0),
            Zone::ReglerSprache => self.sprache_setzen(-anteil * 30.0),
            _ => {}
        }
    }

    pub fn maus_ab(&mut self) {
        if let Some(z @ (Zone::ReglerRaum | Zone::ReglerSprache)) = self.unter() { self.zieht = Some(z); if let Some((x, _)) = self.maus { self.schieben(z, x) } }
    }

    pub fn maus_auf(&mut self) {
        if self.zieht.take().is_some() { self.u.speichern(); return }
        let Some(z) = self.unter() else { return };
        match z {
            Zone::Kreis => if self.x > 0.5 && self.verb == Verb::Keine && self.airpods_an() { self.verb_starten(false) },
            Zone::Status => if self.angeboten && self.verb == Verb::Keine { self.verb_starten(true) },
            Zone::Autostart => { self.u.setze_autostart(!self.autostart); self.autostart = self.u.autostart() }
            Zone::Kalib => { let a = !(self.modus == Modus::Kalib && self.auf_ziel > 0.5); self.blase(Modus::Kalib, a, false) }
            Zone::Sprache => { let a = !(self.modus == Modus::Sprache && self.auf_ziel > 0.5); self.blase(Modus::Sprache, a, false) }
            Zone::Schritt(i) => { let k = self.u.kalibrierung(); self.u.setze_kalibrierung(match i { 0 => k - 1.0, 1 => k + 1.0, _ => self.u.kalibrierung_standard() }); self.u.speichern() }
            Zone::Mikro => if self.liste_auf { self.liste_zu() } else { self.mikro_liste(false) },
            Zone::Beenden => self.u.beenden(),
            Zone::NeuStarten => self.u.neu_starten(),
            Zone::Update => self.update_klick(),
            Zone::Eintrag(i) => self.waehlen(i),
            _ => {}
        }
    }

    /// Mausrad, eine Raste nach oben = 1.
    pub fn rad(&mut self, rasten: f32) {
        let hoch = if rasten > 0.0 { 1.0 } else { -1.0 };
        match self.unter() {
            Some(Zone::ReglerRaum | Zone::RadRaum) => { self.regler_setzen(self.regler + hoch * 0.5); self.u.speichern() }
            Some(Zone::ReglerSprache | Zone::RadSprache) => { self.sprache_setzen(self.sprache - hoch); self.u.speichern() }
            Some(Zone::Eintrag(_) | Zone::ListeFlaeche) => self.liste_roll = (self.liste_roll - rasten * 48.0).max(0.0),
            _ => {}
        }
    }

    // Lage der Statuszeile in der Pegelansicht.
    fn zeile(&self) -> (f32, f32) { (self.hoehe as f32 - self.pegelhoehe + 18.0, self.pegelhoehe - 104.0) }
    fn kreis_unter_zeiger(&self) -> bool {
        if let Some(f) = self.zeiger_fest { return f.1 }
        let (y, h) = self.zeile();
        !self.einstellungen && self.maus.is_some_and(|p| { let (dx, dy) = (p.0 - RAND - 11.0, p.1 - (y + (h - 23.0) / 2.0 + 12.0)); dx * dx + dy * dy <= 169.0 })
    }
    fn bereich_unter_zeiger(&self) -> bool {
        if let Some(f) = self.zeiger_fest { return f.0 }
        let (y, h) = self.zeile();
        !self.einstellungen && self.maus.is_some_and(|p| p.0 >= RAND - 14.0 && p.0 < RAND + BALKEN * 0.62 && p.1 >= y - 10.0 && p.1 < y + h + 4.0)
    }
    fn verbinden_unter_zeiger(&self) -> bool {
        if let Some(f) = self.zeiger_fest { return f.2 }
        let (y, _) = self.zeile();
        let (b, h) = self.m.mass(&t(&self.status.text, 21.0).fett());
        !self.einstellungen && self.maus.is_some_and(|p| p.0 >= 57.0 && p.0 < 61.0 + b && p.1 >= y - 2.0 && p.1 < y + h + 2.0)
    }

    // ---- Zeichnen ----

    pub fn bauen(&mut self) -> Vec<Form> {
        let mut f = Vec::with_capacity(96);
        let mut z = vec![];
        let deckt = 1.0 - (1.0 - self.mix).powi(3);
        if deckt < 1.0 { f.push(Form::Auf(gruppe(deckt as f32))) }
        if self.einstellungen { self.bau_einstellungen(&mut f, &mut z) } else { self.bau_pegel(&mut f, &mut z) }
        if deckt < 1.0 { f.push(Form::Zu) }
        self.zonen = z;
        f
    }

    fn bau_pegel(&self, f: &mut Vec<Form>, z: &mut Vec<(R, Zone)>) {
        let (y, h) = self.zeile();
        let (ix, iy) = (RAND, y + (h - 23.0) / 2.0 + 1.0);
        let punkt = |p: (f64, f64)| (ix + p.0 as f32, iy + p.1 as f32);
        let k = 1.0 - self.kreisel;
        f.push(Form::Kreis(punkt((11.0, 11.0)), 11.0, deck(self.punktfarbe, k)));
        // Die rote Scheibe laeuft den Strichen etwas voraus, mit leichtem Ueberschwung.
        let v = sanft((self.x * 1.5).min(1.0));
        if v > 0.0 { let g = (v * (1.0 + 0.12 * (std::f64::consts::PI * (self.x * 1.5).min(1.0)).sin())).min(1.1); f.push(Form::Kreis(punkt((11.0, 11.0)), 11.0 * g as f32, deck(ROT, k))) }
        // Die Striche gleiten zum X, waehrend sich das Zeichen eine Vierteldrehung dreht.
        let ex = sanft(self.x);
        let (si, co) = (ex * std::f64::consts::FRAC_PI_2).sin_cos();
        if k > 0.0 { for i in [0, 2] {
            let q: Vec<_> = (i..i + 2).map(|j| { let p = p2(self.marke[j], KREUZ[j], ex); let (dx, dy) = (p.0 - 11.0, p.1 - 11.0); punkt((11.0 + dx * co - dy * si, 11.0 + dx * si + dy * co)) }).collect();
            f.push(Form::Zug(q, 2.2, deck(DUNKEL, k)));
        } }
        let a = sanft(self.ausruf) * (1.0 - ex) * k;
        if a > 0.0 { f.push(Form::Kreis(punkt((11.0, 16.1)), 1.4, deck(DUNKEL, a))) }
        if self.kreisel > 0.0 {
            let mut w = 60.0 + 220.0 * (0.5 - 0.5 * (self.kreisel_phase * std::f64::consts::TAU).cos());
            if !matches!(self.verb, Verb::Verbindet | Verb::Trennt) { w += (360.0 - w) * (1.0 - self.kreisel) }
            let c = deck(if self.kreisel_rot { ROT } else { GRUEN }, self.kreisel.sqrt());
            f.push(if w >= 359.5 { Form::Ring(punkt((11.0, 11.0)), 9.6, 2.4, c) } else { Form::Bogen(punkt((11.0, 11.0)), 9.6, self.kreisel_winkel as f32 - 90.0, w as f32, 2.4, c) });
        }
        z.push((r(ix, iy, 22.0, 22.0), Zone::Kreis));

        let st = t(&self.status.text, 21.0).fett().unterstrichen(self.angeboten && self.verbinden_unter_zeiger());
        let (sb, sh) = self.m.mass(&st);
        z.push((r(RAND + 31.0, y, sb, sh), Zone::Status));
        f.push(Form::Text(RAND + 31.0, y, st, deck(self.statusfarbe, self.status.deckkraft)));
        if !self.bereich.text.is_empty() && self.bereich.deckkraft > 0.0 {
            let b = t(&self.bereich.text, 15.0);
            let bh = self.m.mass(&b).1;
            f.push(Form::Text(RAND + 41.0 + sb, y + (h - bh - 3.0) / 2.0 + 3.0, b, deck(GRAU, self.bereich.deckkraft)));
        }

        // Rechts: Zahl (klappt zum Strich zusammen) und "dB".
        let einheit = t("dB", 21.0).fett();
        let xe = RAND + BALKEN - self.m.mass(&einheit).0;
        let zahl = t(format!("{}", self.zahl.round_ties_even().max(0.0) as i64), 21.0).fett();
        let (zb, zh) = self.m.mass(&zahl);
        let xz = xe - 5.0 - zb;
        let (skala, za) = ((1.0 - sanft(self.falte / 0.8)).max(0.001), 1.0 - sanft((self.falte - 0.7) / 0.3));
        if za > 0.0 {
            let falten = skala < 1.0;
            if falten { f.push(Form::Auf(Gruppe { skala: Some((1.0, skala as f32, xz, y + zh * 0.56)), ..gruppe(1.0) })) }
            f.push(Form::Text(xz, y, zahl, deck(self.wertfarbe, za)));
            if falten { f.push(Form::Zu) }
        }
        let la = sanft((self.falte - 0.5) / 0.5);
        if la > 0.0 { f.push(Form::Voll(r(xz + 1.0, y + (h - 5.6) / 2.0 + 3.0, zb - 2.0, 2.6), 1.3, deck(self.wertfarbe, la))) }
        f.push(Form::Text(xe, y, einheit, self.wertfarbe));

        // Balken und Beschriftung teilen sich den Platz mit dem Hinweis.
        let by = y + h + 12.0;
        let e = sanft(self.hinweis_stand);
        if e < 1.0 {
            if e > 0.0 { f.push(Form::Auf(gruppe(1.0 - e as f32))) }
            let s = status(self.wert.verbunden, self.wert.pegel);
            let c = farbe(if matches!(s, Status::Aus | Status::Stille) { Status::Ok } else { s });
            for i in 0..SEGMENTE {
                let hs = if i == 12 { 34.0 } else { 26.0 };
                let st = if i == self.vorn { 0.30 + 0.70 * stufe(self.takt, 4) } else if i == self.vorn - 1 { 0.72 + 0.28 * stufe(self.takt, 5) } else { 1.0 };
                f.push(Form::Voll(r(RAND + i as f32 * 18.0, by + (34.0 - hs) / 2.0, 10.0, hs), 2.0, mischen(weiss(0x24), saettigen(c, st), self.an[i as usize])));
            }
            let ty = by + 40.0;
            let (mut ta, mut ma) = (0.0, 1.0);
            if self.intro <= 90.0 { ta = 1.0 - sanft((self.intro - 4.0) / 0.4); ma = sanft((self.intro - 4.25) / 0.45) }
            if ma > 0.0 { f.push(Form::Text(RAND, ty, t("20", 13.0), deck(GRAU, ma))) }
            if ta > 0.0 {
                let titel = t(format!("{}{}", if self.raum { "Raumpegel" } else { "Kopfhörerpegel" }, if self.startet { " läuft" } else { "" }), 13.0).fett();
                let (b, th) = self.m.mass(&titel);
                let a = (sanft((self.intro - 0.3) / 0.9) * 1.2 - 0.2) as f32;
                let maske = Maske { von: (RAND, ty), nach: (RAND + b, ty), stufen: vec![(a, 1.0), (a + 0.2, 0.0)] };
                let ganz = a >= 1.0;
                if !ganz { f.push(Form::Auf(Gruppe { maske: Some(maske), schnitt: Some(r(RAND - 2.0, ty - 2.0, b + 4.0, th + 4.0)), ..gruppe(1.0) })) }
                f.push(Form::Text(RAND, ty, titel, deck(GRAU, ta)));
                if !ganz { f.push(Form::Zu) }
            }
            f.push(Form::Text(RAND + 201.0, ty, t("80", 13.0).in_breite(40.0, Lage::Mitte), GRAU));
            f.push(Form::Text(RAND + BALKEN - 40.0, ty, t("110", 13.0).in_breite(40.0, Lage::Rechts), GRAU));
            if e > 0.0 { f.push(Form::Zu) }
        }
        if self.hinweis_text.deckkraft > 0.0 && !self.hinweis_text.text.is_empty() {
            let h = t(&self.hinweis_text.text, 13.0).absatz(BALKEN, 18.0);
            let hh = self.m.mass(&h).1;
            f.push(Form::Text(RAND, by + (58.0 - hh) / 2.0, h, deck(HELLGRAU, self.hinweis_text.deckkraft)));
        }
    }

    fn haken(&self, f: &mut Vec<Form>, x: f32, y: f32, an: bool, schwebt: bool) {
        let s = 17.0 / 22.0;
        let m = (x + 8.5, y + 8.5);
        if !an { f.push(Form::Ring(m, (20.4 - 1.8) / 2.0 * s, 1.8 * s, weiss(if schwebt { 0xB0 } else { 0x70 }))); return }
        f.push(Form::Kreis(m, 8.5, GRUEN));
        f.push(Form::Zug([(6.4, 11.4), (9.6, 14.4), (15.6, 7.8)].iter().map(|p| (x + p.0 * s, y + p.1 * s)).collect(), 2.4 * s, DUNKEL));
    }

    /// Winkel nach oben, dreht sich beim Oeffnen nach unten.
    fn pfeil(&self, f: &mut Vec<Form>, x: f32, y: f32, modus: Modus, schwebt: bool) {
        let e = if self.modus == modus { sanft(self.auf) } else { 0.0 };
        let (s, c) = ((e * std::f64::consts::PI).sin() as f32, (e * std::f64::consts::PI).cos() as f32);
        // Wie im Original: der Strich endet an seinem Feld von 10 x 5.
        let p = [(-5.0, 1.23), (-1.27, -2.5), (1.27, -2.5), (5.0, 1.23), (5.0, 2.5), (3.73, 2.5), (0.0, -1.23), (-3.73, 2.5), (-5.0, 2.5)].iter().map(|q: &(f32, f32)| (x + 5.0 + q.0 * c - q.1 * s, y + 2.5 + q.0 * s + q.1 * c)).collect();
        f.push(Form::Vieleck(p, if schwebt || (self.auf_ziel > 0.5 && self.modus == modus) { WEISS } else { GRAU }));
    }

    fn wert_farbe(&self, m: Modus) -> Farbe {
        // Ein neuer Wert leuchtet kurz gruen und wird wieder grau.
        let Some((k, s)) = self.leuchtet else { return GRAU };
        let ms = s.elapsed().as_secs_f64() * 1000.0;
        if k != m || ms > 1150.0 { return GRAU }
        let x = ((ms - 250.0) / 900.0).clamp(0.0, 1.0);
        mischen(GRUEN, GRAU, x * x)
    }

    fn bau_einstellungen(&self, f: &mut Vec<Form>, z: &mut Vec<(R, Zone)>) {
        let oben = self.hoehe as f32 - self.inhalt_hoehe() + 18.0;
        let e = sanft(self.auf) as f32;
        let (inhalt, platz) = self.blase_hoehe();
        let ry = oben + platz * e;
        let rh = self.pegelhoehe - 34.0;

        // Links: drei Zeilen, gleichmaessig verteilt; jede ist so hoch wie ihr Anteil.
        let zh = rh / 3.0;
        let th = self.m.mass(&t("0", 16.0)).1;
        let mut y = ry;
        let kalib = if self.raum { let v = self.u.kalibrierung(); format!("{v:.1}").replace('.', ",") + " dB" } else { format!("{:.0} dB", self.u.kalibrierung()) };
        let ab = if self.zieht == Some(Zone::ReglerSprache) { self.sprache } else { self.u.absenken() };
        for (name, wert, zone, modus) in [("Bei Sprache", ab_text(ab), Zone::Sprache, Modus::Sprache), ("Kalibrierung", kalib, Zone::Kalib, Modus::Kalib)] {
            let (a, b) = (t(name, 16.0), t(wert, 16.0));
            let (wa, wb) = (self.m.mass(&a).0, self.m.mass(&b).0);
            let x = RAND + 1.0;
            z.push((r(x, y, wa + wb + 27.0, zh), zone));
            f.push(Form::Text(x, y + (zh - th) / 2.0, a, WEISS));
            f.push(Form::Text(x + wa + 8.0, y + (zh - th) / 2.0, b, self.wert_farbe(modus)));
            self.pfeil(f, x + wa + wb + 17.0, y + (zh - 7.0) / 2.0 + 2.0, modus, self.schwebt(zone));
            y += zh;
        }
        let a = t("Mit Windows starten", 16.0);
        z.push((r(RAND, y, self.m.mass(&a).0 + 25.0, zh), Zone::Autostart));
        self.haken(f, RAND, y + (zh - 17.0) / 2.0, self.autostart, self.schwebt(Zone::Autostart));
        f.push(Form::Text(RAND + 25.0, y + (zh - th - 1.0) / 2.0, a, WEISS));

        // Rechts: "Beenden" und darunter "Neu starten"; bei offener Kalibrierung Mikrofonwahl und Update-Zeile.
        let (qx, qy) = (RAND + BALKEN - 112.0, ry + (rh - 92.0) / 2.0);
        let m = self.mikro_mix();
        if m < 1.0 {
            let q = r(qx, qy, 112.0, BEENDEN_H);
            if m < 0.5 { z.push((q, Zone::Beenden)) }
            f.push(Form::Voll(q, 28.0, deck(mit_alpha(if self.schwebt(Zone::Beenden) { 0x5C } else { 0x2E }, ROT), 1.0 - m)));
            let a = t("Beenden", 20.0).fett();
            let (b, h) = self.m.mass(&a);
            f.push(Form::Text(qx + (112.0 - b) / 2.0, qy + (BEENDEN_H - h - 2.0) / 2.0, a, deck(ROT, 1.0 - m)));
        }
        if m > 0.0 {
            let q = r(qx - 28.0, qy, 140.0, BEENDEN_H);
            if m >= 0.5 { z.push((q, Zone::Mikro)) }
            f.push(Form::Voll(q.innen(1.0), 27.0, deck(weiss(if self.schwebt(Zone::Mikro) { 0x30 } else { 0x1E }), m)));
            f.push(Form::Rand(q, 28.0, 1.0, deck(weiss(0x26), m)));
            let (a, b) = (t("Mikrofon", 11.5), t(&self.mikro, 14.0).fett().hoechstens(140.0 - 27.0 - 14.0));
            let (ha, hb) = (self.m.mass(&a).1, self.m.mass(&b).1);
            let (x, y) = (q.x + 15.0, qy + (BEENDEN_H - ha - hb) / 2.0);
            f.push(Form::Text(x, y, a, deck(GRAU, m)));
            f.push(Form::Text(x, y + ha, b, deck(WEISS, m)));
            let (px, py) = (q.x + 140.0 - 21.0, qy + 1.0 + (64.0 - 17.0) / 2.0 + 12.0);
            im_feld(f, r(px, py, 9.0, 5.0), Form::Zug(vec![(px, py), (px + 4.5, py + 4.5), (px + 9.0, py)], 1.7, deck(GRAU, m)));
        }
        let u = if self.modus == Modus::Kalib { sanft((self.auf - 0.2) / 0.6) } else { 0.0 };
        let uy = qy + BEENDEN_H + 7.0;
        if u < 1.0 {
            let s = self.schwebt(Zone::NeuStarten);
            let a = t("Neu starten", 14.0).unterstrichen(s);
            let (b, h) = self.m.mass(&a);
            if u < 0.5 { z.push((r(qx + 50.0 - b / 2.0, uy, b + 12.0, h), Zone::NeuStarten)) }
            f.push(Form::Text(qx + (112.0 - b) / 2.0, uy, a, deck(if s { WEISS } else { GRAU }, 1.0 - u)));
        }
        if u > 0.0 {
            let v = self.update_version.map(version::text).unwrap_or_default();
            let (text, c) = match self.update {
                Update::Ruhe => ("Updates suchen".into(), GRAU), Update::Sucht => ("Suche Updates …".into(), GRAU), Update::Aktuell => (format!("Version {}", self.version), GRUEN),
                Update::Neu => (format!("Update {v}"), BLAU), Update::Laedt => ("Lade Update …".into(), GRAU), Update::SucheFehler => ("Erneut suchen".into(), GRAU), Update::Fehler => ("Update fehlgeschlagen".into(), ROT),
            };
            let s = self.schwebt(Zone::Update) && !matches!(self.update, Update::Sucht | Update::Laedt);
            let a = t(text, 14.0).unterstrichen(s);
            let (b, h) = self.m.mass(&a);
            if u >= 0.5 { z.push((r(qx - 29.0, uy, 170.0, h), Zone::Update)) }
            f.push(Form::Text(qx + (112.0 - b) / 2.0, uy, a, deck(if s && c == GRAU { WEISS } else { c }, u)));
        }

        if e > 0.0 { self.bau_blase(f, z, oben, inhalt, platz, e) }
    }

    fn bau_blase(&self, f: &mut Vec<Form>, zonen: &mut Vec<(R, Zone)>, oben: f32, inhalt: f32, platz: f32, e: f32) {
        let q = r(RAND, oben, BALKEN, inhalt + 25.0);
        let a = sanft((self.auf - 0.15) / 0.75) as f32;
        if a <= 0.0 { return }
        let s = 0.94 + 0.06 * e;
        // Sie steigt hinter den Zeilen darunter hervor.
        f.push(Form::Auf(Gruppe { schnitt: Some(r(RAND, oben, BALKEN, platz * e)), skala: (s < 1.0).then_some((s, s, q.x + 0.2 * q.b, q.y + q.h)), ..gruppe(a) }));
        f.push(Form::Voll(q.innen(1.0), 17.0, weiss(0x1E)));
        f.push(Form::Rand(q, 18.0, 1.0, weiss(0x26)));
        let (x, y) = (q.x + 15.0, q.y + 12.0);
        let mut z = vec![];
        let ia = self.inhalt_deck.wert();
        if ia > 0.0 {
            if ia < 1.0 { f.push(Form::Auf(gruppe(ia as f32))) }
            match self.modus { Modus::Kalib => self.bau_kalib(f, &mut z, x, y), Modus::Sprache => self.bau_sprache(f, &mut z, x, y) }
            if ia < 1.0 { f.push(Form::Zu) }
        }
        if self.liste_auf { z.clear() }
        let la = self.liste_deck.wert();
        if la > 0.0 { self.bau_liste(f, &mut z, x, y - 11.0, inhalt.max(60.0) + 23.0, la) }
        f.push(Form::Zu);
        if self.auf > 0.5 { zonen.extend(z) }
    }

    /// Kopfzeile ueber einem Regler: links der Wert, rechts klein der Zustand. Gibt die Hoehe zurueck.
    fn kopf(&self, f: &mut Vec<Form>, x: f32, y: f32, wert: &str, zustand: &str, farbe: Farbe, deckt: f64) -> f32 {
        let (a, b) = (t(wert, 20.0).fett(), t(zustand, 13.0));
        let (ha, (bb, hb)) = (self.m.mass(&a).1, self.m.mass(&b));
        let h = ha.max(self.m.mass(&t("0", 13.0)).1 + 3.0);
        f.push(Form::Text(x, y, a, deck(WEISS, deckt)));
        if !zustand.is_empty() { f.push(Form::Text(x + INHALT - bb, y + h - 3.0 - hb, b, deck(farbe, deckt))) }
        h
    }

    /// Schiene, Striche, Fuellung und Knopf. `von`/`bis`: gefuellter Teil, Knopf bei `knopf` (alles 0..1).
    #[allow(clippy::too_many_arguments)]
    fn schiene(&self, f: &mut Vec<Form>, x: f32, y: f32, hoehe: f32, striche: &[(f32, bool)], von: f32, bis: f32, knopf: f32, deckt: f64) {
        let weg = INHALT - KNOPF;
        let (x0, my) = (x + KNOPF / 2.0, y + hoehe / 2.0);
        f.push(Form::Voll(r(x0, my - 3.0, weg, 6.0), 3.0, deck(weiss(0x30), deckt)));
        for &(p, gross) in striche { let h = if gross { 10.0 } else { 6.0 }; f.push(Form::Voll(r(x0 + p * weg - 0.75, y + hoehe - h, 1.5, h), 0.0, deck(weiss(0x60), deckt))) }
        if bis > von { f.push(Form::Voll(r(x0 + von * weg, my - 3.0, (bis - von) * weg, 6.0), 3.0f32.min((bis - von) * weg / 2.0), deck(GRUEN, deckt))) }
        let m = (x0 + knopf * weg, my);
        if deckt >= 1.0 { f.push(Form::Schatten(m, KNOPF / 2.0)) }
        f.push(Form::Kreis(m, KNOPF / 2.0, deck(WEISS, deckt)));
    }

    fn bau_kalib(&self, f: &mut Vec<Form>, z: &mut Vec<(R, Zone)>, x: f32, y: f32) {
        let a = t(if self.raum { TEXT_RAUM } else { TEXT_KOPFHOERER }, 13.0).absatz(INHALT, 18.0);
        let mut y = y + self.m.mass(&a).1 + 10.0;
        f.push(Form::Text(x, y - 10.0 - self.m.mass(&a).1, a, HELLGRAU));
        if !self.raum {
            let mut px = x;
            for (i, text) in ["−1 dB", "+1 dB", "\u{e72c}"].into_iter().enumerate() {
                let a = if i == 2 { t(text, 13.0).symbol() } else { t(text, 14.0) };
                let (b, h) = self.m.mass(&a);
                let breit = if i == 2 { 30.0 } else { b + 24.0 };
                let q = r(px, y, breit, 30.0);
                let zone = Zone::Schritt(i as u8);
                f.push(Form::Voll(q, 15.0, weiss(if self.schwebt(zone) { 0x48 } else { 0x24 })));
                f.push(Form::Text(px + (breit - b) / 2.0, y + if i == 2 { 1.0 + (29.0 - h) / 2.0 } else { (29.0 - h) / 2.0 }, a, WEISS));
                z.push((q, zone));
                px += breit + 7.0;
            }
            return
        }
        let d = self.regler - self.regler_start;
        let ab = format!("Abgleich {}{} dB", if d > 0.0 { "+" } else if d < 0.0 { "−" } else { "±" }, format!("{:.1}", d.abs()).replace('.', ","));
        // Beim Abgleichen nie nur ein Strich: ein stummes Mikrofon wird genannt, eine Luecke in der Musik behaelt den letzten Wert.
        let live = if self.wert.stumm { "Mikro stumm".into() } else if !self.raumkraft.is_nan() { format!("Live {} dB", (10.0 * self.raumkraft.log10() + self.regler).round_ties_even()) } else { "Kein Ton am Mikro".to_string() };
        let oben = y;
        y += self.kopf(f, x, y, &live, &ab, GRAU, 1.0) + 6.0;
        let k = ((d + 15.0) / 30.0) as f32;
        let striche: Vec<_> = (0..7).map(|i| (i as f32 / 6.0, i == 3)).collect();
        self.schiene(f, x, y, 36.0, &striche, k.min(0.5), k.max(0.5), k, 1.0);
        z.push((r(x, oben, INHALT, y + 36.0 - oben), Zone::RadRaum));
        z.push((r(x, y, INHALT, 36.0), Zone::ReglerRaum));
    }

    fn bau_sprache(&self, f: &mut Vec<Form>, z: &mut Vec<(R, Zone)>, x: f32, y: f32) {
        let a = t(TEXT_SPRACHE, 13.0).absatz(INHALT, 18.0);
        let ha = self.m.mass(&a).1;
        f.push(Form::Text(x, y, a, HELLGRAU));
        let oben = y + ha + 10.0;
        let aus = self.sprache >= 0.0;
        let zustand = if aus { String::new() } else { match &self.sprecher { Some(s) => format!("{} spricht", if s.is_empty() { "App" } else { s }), None => "Wartet auf Sprache".into() } };
        let wert = if aus { "Aus".into() } else { format!("Leiser um {:.0} dB", self.sprache.abs()) };
        let y = oben + self.kopf(f, x, oben, &wert, &zustand, if self.sprecher.is_some() && !aus { GRUEN } else { GRAU }, 1.0) + 6.0;
        let k = (-self.sprache / 30.0) as f32;
        let striche: Vec<_> = (0..7).map(|i| (i as f32 / 6.0, i == 0)).collect();
        self.schiene(f, x, y, 36.0, &striche, 0.0, k, k, 1.0);
        z.push((r(x, oben, INHALT, y + 36.0 - oben), Zone::RadSprache));
        z.push((r(x, y, INHALT, 36.0), Zone::ReglerSprache));
    }

    fn bau_liste(&self, f: &mut Vec<Form>, z: &mut Vec<(R, Zone)>, x: f32, y: f32, hoehe: f32, deckt: f64) {
        let sicht = r(x, y, INHALT, hoehe);
        let maske = Maske { von: (x, y), nach: (x, y + hoehe), stufen: vec![(0.0, 0.0), (0.09, 1.0), (0.91, 1.0), (1.0, 0.0)] };
        f.push(Form::Auf(Gruppe { schnitt: Some(sicht), maske: Some(maske), ..gruppe(deckt as f32) }));
        if self.liste_auf { z.push((sicht, Zone::ListeFlaeche)) }
        let zeilen: Vec<_> = self.liste.iter().map(|e| {
            let a = t(&e.titel, 14.5).hoechstens(INHALT - 2.0 - 22.0 + 2.0);
            let b = e.unter.as_ref().map(|u| t(u, 11.5).hoechstens(INHALT - 24.0));
            let (ha, hb) = (self.m.mass(&a).1, b.as_ref().map_or(0.0, |b| self.m.mass(b).1));
            (a, b, ha, 12.0 + ha + hb)
        }).collect();
        let ganz: f32 = 28.0 + if zeilen.is_empty() { 16.0 + self.m.mass(&t("0", 14.0)).1 } else { zeilen.iter().map(|q| q.3).sum::<f32>() };
        let mut y = y + 14.0 - self.liste_roll.min((ganz - hoehe).max(0.0));
        if zeilen.is_empty() { f.push(Form::Text(x + 10.0, y + 8.0, t("Kein Mikrofon gefunden", 14.0), GRAU)) }
        for (i, (a, b, ha, h)) in zeilen.into_iter().enumerate() {
            let e = &self.liste[i];
            let q = r(x - 8.0, y, INHALT + 14.0, h);
            if self.schwebt(Zone::Eintrag(i)) { f.push(Form::Voll(q, 10.0, weiss(0x22))) }
            f.push(Form::Text(x, y + 6.0, a, if e.an { GRUEN } else { WEISS }));
            if let Some(b) = b { f.push(Form::Text(x, y + 6.0 + ha, b, GRAU)) }
            if e.an { let (px, py) = (x + INHALT - 14.0, y + (h - 9.0) / 2.0); im_feld(f, r(px, py, 12.0, 9.0), Form::Zug(vec![(px, py + 5.0), (px + 4.0, py + 9.0), (px + 12.0, py)], 2.0, GRUEN)) }
            // Nur der sichtbare Teil nimmt Klicks an.
            let (o, u) = (y.max(sicht.y), (y + h).min(sicht.y + sicht.h));
            if self.liste_auf && u > o { z.push((r(x, o, INHALT, u - o), Zone::Eintrag(i))) }
            y += h;
        }
        f.push(Form::Zu);
    }
}

fn ab_text(v: f64) -> String { if v >= 0.0 { "Aus".into() } else { format!("−{:.0} dB", v.abs()) } }

/// Eine Form, abgeschnitten an ihrem Feld.
fn im_feld(f: &mut Vec<Form>, feld: R, form: Form) { f.push(Form::Auf(Gruppe { schnitt: Some(feld), ..gruppe(1.0) })); f.push(form); f.push(Form::Zu) }
