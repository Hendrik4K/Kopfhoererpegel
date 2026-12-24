//! "Bei Sprache" (Ducking.cs), Rechenteil: wer spricht, wie weit runter, was war vorher. Ohne Windows, damit es sich mit
//! nachgebildeten Sitzungen pruefen laesst. Der Windows-Teil steht in ton.rs.

use std::collections::BTreeMap;

pub const SPRECH_APPS: [&str; 15] = ["claude", "ms-teams", "teams", "msteams", "zoom", "discord", "skype", "slack", "webex", "ciscocollabhost", "whatsapp", "signal", "telegram", "facetime", "phoneexperiencehost"];
/// Mischer enthalten die Stimme selbst, die anderen hoeren nur mit.
pub const UNBERUEHRT: [&str; 6] = ["wavelink", "elgatowavelink", "voicemeeter", "steelseriessonar", "huesync", "kopfhoererpegel"];
const SCHWELLE: f32 = 0.012;
const HALTEN: f64 = 1.4;
const RUNTER: f64 = 0.25;
const HOCH: f64 = 1.6;
pub const SCHRITT: f64 = 0.04;

pub fn ist_sprech_app(p: &str) -> bool { SPRECH_APPS.iter().any(|a| a.eq_ignore_ascii_case(p)) }
pub fn ist_unberuehrt(p: &str) -> bool { let p = p.to_lowercase(); UNBERUEHRT.iter().any(|a| p.starts_with(a)) }

/// Eine Tonsitzung, wie der Absenker sie sieht.
pub trait Sitzung {
    fn schluessel(&self) -> &str;
    /// Gleich bleibende Kennung der App (die naechste Sitzung derselben App hat sie auch).
    fn kennung(&self) -> &str;
    fn prozess(&self) -> &str;
    fn sprache(&self) -> bool;
    fn system(&self) -> bool;
    fn spitze(&self) -> Option<f32>;
    fn lautstaerke(&self) -> Option<f32>;
    fn setzen(&self, v: f32);
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gesenkt { pub kennung: String, pub original: f32, zuletzt: f32 }

/// Endete, waehrend sie abgesenkt war: Windows merkt sich die leise Lautstaerke fuer die naechste Sitzung der App.
#[derive(Clone, Debug, PartialEq)]
pub struct Wartend { pub schluessel: String, pub kennung: String, pub original: f32 }

#[derive(Default)]
pub struct Absenker { pub gesenkt: BTreeMap<String, Gesenkt>, pub wartend: Vec<Wartend>, db: f64, letzte_sprache: Option<f64>, pub sprecher: Option<String>, pub geaendert: bool }

impl Absenker {
    /// Ein Schritt von 40 ms. `betrag` in dB, 0 = aus.
    pub fn schritt(&mut self, jetzt: f64, betrag: f64, sitzungen: &[&dyn Sitzung]) {
        let mut wer = None;
        for s in sitzungen.iter().filter(|s| s.sprache()) {
            if s.spitze().is_some_and(|p| p > SCHWELLE) { wer = Some(huebsch(s.prozess())); self.letzte_sprache = Some(jetzt) }
        }
        let spricht = betrag < 0.0 && self.letzte_sprache.is_some_and(|t| jetzt - t < HALTEN);
        self.sprecher = if spricht { wer.or(self.sprecher.take()).or(Some(String::new())) } else { None };
        let ziel = if spricht { betrag } else { 0.0 };
        let spanne = f64::max(3.0, (if betrag == 0.0 { self.db } else { betrag }).abs());
        if self.db > ziel { self.db = ziel.max(self.db - spanne * SCHRITT / RUNTER) }
        else if self.db < ziel { self.db = ziel.min(self.db + spanne * SCHRITT / HOCH) }
        self.anwenden(sitzungen);
    }

    /// Traegt alle Sitzungen, die der naechste Schritt absenken wird, mit ihrem jetzigen Wert ein, ohne etwas zu aendern.
    pub fn vormerken(&mut self, jetzt: f64, betrag: f64, sitzungen: &[&dyn Sitzung]) {
        let redet = sitzungen.iter().any(|s| s.sprache() && s.spitze().is_some_and(|p| p > SCHWELLE)) || self.letzte_sprache.is_some_and(|t| jetzt - t < HALTEN);
        if betrag >= 0.0 || !redet { return }
        for s in sitzungen.iter().filter(|s| !s.sprache() && !s.system() && !ist_unberuehrt(s.prozess())) {
            if self.gesenkt.contains_key(s.schluessel()) { continue }
            if let Some(v) = s.lautstaerke() { self.gesenkt.insert(s.schluessel().into(), Gesenkt { kennung: s.kennung().into(), original: v, zuletzt: v }); self.geaendert = true }
        }
    }

    pub fn ruht(&self) -> bool { self.gesenkt.is_empty() && self.wartend.is_empty() }
    pub fn spricht(&self) -> bool { self.sprecher.is_some() }

    /// Diese Sitzung gibt es nicht mehr.
    pub fn weg(&mut self, schluessel: &str) {
        if let Some(g) = self.gesenkt.remove(schluessel) { self.wartend.push(Wartend { schluessel: schluessel.into(), kennung: g.kennung, original: g.original }); self.geaendert = true }
    }

    /// Lautstaerken, die ein frueherer Lauf (Absturz) oder eine beendete Sitzung leise zurueckliess: dieselbe Sitzung oder dieselbe
    /// App bekommt sie zurueck, aber nur, wenn sie noch leiser ist und nicht leiser, als ein Absenken sie gemacht haben kann.
    pub fn nachholen(&mut self, sitzungen: &[&dyn Sitzung]) {
        let mut rest = vec![];
        for w in std::mem::take(&mut self.wartend) {
            let s = sitzungen.iter().find(|s| s.schluessel() == w.schluessel).or_else(|| sitzungen.iter().find(|s| s.kennung() == w.kennung && !self.gesenkt.contains_key(s.schluessel())));
            let Some((s, v)) = s.and_then(|s| Some((s, s.lautstaerke()?))) else { rest.push(w); continue };
            if v < w.original - 0.003 && v >= w.original * 0.03 - 0.003 { s.setzen(w.original) }
            self.geaendert = true;
        }
        self.wartend = rest;
    }

    /// absenken.txt, dasselbe Format wie im Original.
    pub fn als_text(&self) -> String {
        let g = self.gesenkt.iter().map(|(k, g)| (k, &g.kennung, g.original));
        let w = self.wartend.iter().filter(|w| !self.gesenkt.contains_key(&w.schluessel)).map(|w| (&w.schluessel, &w.kennung, w.original));
        g.chain(w).map(|(a, b, c)| format!("{a}\t{b}\t{c}\r\n")).collect()
    }

    pub fn aus_text(&mut self, t: &str) {
        let alle: Vec<_> = t.lines().filter_map(|z| { let mut f = z.split('\t'); Some(Wartend { schluessel: f.next()?.into(), kennung: f.next()?.into(), original: f.next()?.trim().parse().ok()? }) }).collect();
        self.wartend = alle[alle.len().saturating_sub(50)..].to_vec();
    }

    /// Alles zurueck auf die alten Werte (Beenden, Geraet weg).
    pub fn zurueck(&mut self, sitzungen: &[&dyn Sitzung]) { self.db = 0.0; self.anwenden(sitzungen) }

    fn anwenden(&mut self, sitzungen: &[&dyn Sitzung]) {
        let faktor = 10f64.powf(self.db / 20.0) as f32;
        for s in sitzungen {
            if s.sprache() || s.system() || ist_unberuehrt(s.prozess()) { continue }
            let da = self.gesenkt.contains_key(s.schluessel());
            if !da && self.db >= 0.0 { continue }
            let Some(jetzt) = s.lautstaerke() else { continue };
            if !da { self.gesenkt.insert(s.schluessel().into(), Gesenkt { kennung: s.kennung().into(), original: jetzt, zuletzt: jetzt }); self.geaendert = true }
            let g = self.gesenkt.get_mut(s.schluessel()).unwrap();
            // Zwischendurch vom Nutzer verstellt: das ist der neue Normalwert.
            if da && (jetzt - g.zuletzt).abs() > 0.015 { g.original = f32::min(1.0, if faktor > 0.001 { jetzt / faktor } else { jetzt }) }
            let soll = if self.db >= 0.0 { g.original } else { (g.original * faktor).clamp(0.0, 1.0) };
            if (soll - jetzt).abs() > 0.0005 { s.setzen(soll) }
            g.zuletzt = soll;
            if self.db >= 0.0 { self.gesenkt.remove(s.schluessel()); self.geaendert = true }
        }
    }
}

fn huebsch(p: &str) -> String {
    if p.eq_ignore_ascii_case("claude") { return "Claude".into() }
    let mut c = p.chars();
    c.next().map(|e| e.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}
