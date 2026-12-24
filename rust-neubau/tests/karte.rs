//! Bedienung der Karte mit nachgebildeten Klicks: jede Schaltflaeche muss genau das ausloesen, was sie im Original ausloest.
use kopfhoererpegel::{karte::*, malen::Maler, messung::Messwert, version::Version};
use std::{rc::Rc, sync::{Arc, Mutex}, thread::sleep, time::Duration};

#[derive(Default)]
struct U { log: Mutex<Vec<String>>, kalib: Mutex<f64>, raum: Mutex<Option<String>>, senken: Mutex<f64>, neu: Mutex<Option<Version>>, auto: Mutex<bool> }
impl U { fn sag(&self, t: String) { self.log.lock().unwrap().push(t) } }
impl Umfeld for U {
    fn autostart(&self) -> bool { *self.auto.lock().unwrap() }
    fn setze_autostart(&self, an: bool) { *self.auto.lock().unwrap() = an; self.sag(format!("autostart {an}")) }
    fn kalibrierung(&self) -> f64 { *self.kalib.lock().unwrap() }
    fn setze_kalibrierung(&self, v: f64) { *self.kalib.lock().unwrap() = v; self.sag(format!("kalib {v}")) }
    fn speichern(&self) { self.sag("speichern".into()) }
    fn mikrofone(&self) -> Vec<String> { vec!["Mikrofon (A)".into(), "Mikrofon (B)".into()] }
    fn raumgeraet(&self) -> Option<String> { self.raum.lock().unwrap().clone() }
    fn setze_raumgeraet(&self, n: &str) { *self.raum.lock().unwrap() = Some(n.into()); self.sag(format!("mikro {n}")) }
    fn absenken(&self) -> f64 { *self.senken.lock().unwrap() }
    fn setze_absenken(&self, v: f64) { *self.senken.lock().unwrap() = v; self.sag(format!("senken {v}")) }
    fn kann_verbinden(&self) -> bool { true }
    fn verbinden(&self, an: bool) -> bool { self.sag(format!("verbinden {an}")); true }
    fn neueste_version(&self) -> Option<Version> { *self.neu.lock().unwrap() }
    fn sucht_updates(&self) -> bool { true }
    fn einspielen(&self) -> bool { self.sag("einspielen".into()); false }
    fn beenden(&self) { self.sag("beenden".into()) }
    fn neu_starten(&self) { self.sag("neustart".into()) }
}

struct Probe { k: Karte, u: Arc<U>, r: Messwert }
impl Probe {
    fn neu(r: Messwert) -> Self {
        let u = Arc::new(U { kalib: Mutex::new(106.0), auto: Mutex::new(true), ..Default::default() });
        let mut k = Karte::neu(u.clone(), Rc::new(Maler::neu().unwrap()));
        k.sichtbar = true;
        k.deckkraft = 1.0;
        let mut p = Self { k, u, r };
        p.warte(60);
        p
    }
    /// So viele Bilder (wie 30 je Sekunde) weiterlaufen lassen.
    fn warte(&mut self, n: usize) { for _ in 0..n { self.k.auffrischen(&self.r); self.k.bewegen(&self.r); for _ in 0..3 { self.k.blasenschritt() } self.k.bauen(); } }
    fn hin(&mut self, z: Zone) { self.k.bauen(); let m = self.k.mitte(z).unwrap_or_else(|| panic!("{z:?} fehlt")); self.k.maus(Some(m)); }
    fn klick(&mut self, z: Zone) -> Vec<String> { self.hin(z); self.k.maus_ab(); self.k.maus_auf(); sleep(Duration::from_millis(60)); self.warte(60); std::mem::take(&mut self.u.log.lock().unwrap()) }
}
fn verbunden() -> Messwert { Messwert { verbunden: true, geraet: "AirPods Pro 3".into(), pegel: 54.0, schnell: 54.0, ..Default::default() } }

#[test]
fn einstellungen_bedienen() {
    let mut p = Probe::neu(verbunden());
    p.k.zeige(true, true);
    assert_eq!(p.klick(Zone::Autostart), ["autostart false"]);
    assert_eq!(p.klick(Zone::Autostart), ["autostart true"]);
    p.klick(Zone::Kalib);
    assert_eq!(p.klick(Zone::Schritt(0)), ["kalib 105", "speichern"]);
    assert_eq!(p.klick(Zone::Schritt(1)), ["kalib 106", "speichern"]);
    p.klick(Zone::Schritt(1));
    assert_eq!(p.klick(Zone::Schritt(2)), ["kalib 106", "speichern"]);
    // Die andere Blase: erst schliesst die offene, dann geht die neue auf.
    p.klick(Zone::Sprache);
    p.warte(60);
    p.hin(Zone::ReglerSprache);
    assert_eq!(p.k.zeiger(), Zeiger::Schieben);
    p.k.maus_ab();
    assert!(p.k.zieht());
    p.k.maus(Some((1.0, 1.0)));
    p.k.maus_auf();
    let l = std::mem::take(&mut *p.u.log.lock().unwrap());
    assert!(l.first().unwrap().starts_with("senken -15") && l.last().unwrap() == "speichern", "{l:?}");
    assert_eq!(*p.u.senken.lock().unwrap(), 0.0); // ganz links = aus
    p.hin(Zone::ReglerSprache);
    p.k.rad(1.0);
    assert_eq!(*p.u.log.lock().unwrap(), ["senken -1", "speichern"]);
    p.u.log.lock().unwrap().clear();
    assert_eq!(p.klick(Zone::NeuStarten), ["neustart"]);
    assert_eq!(p.klick(Zone::Beenden), ["beenden"]);
}

#[test]
fn raum_bedienen() {
    let mut p = Probe::neu(Messwert { verbunden: true, raum: true, pegel: 54.0, schnell: 54.0, roh: -40.0, ..Default::default() });
    *p.u.raum.lock().unwrap() = Some("A".into());
    *p.u.kalib.lock().unwrap() = 100.0;
    p.k.setze_raum(true);
    p.k.zeige(true, true);
    p.klick(Zone::Kalib);
    p.hin(Zone::ReglerRaum);
    p.k.rad(1.0);
    assert_eq!(*p.u.log.lock().unwrap(), ["kalib 100.5", "speichern"]);
    p.u.log.lock().unwrap().clear();
    p.klick(Zone::Mikro);
    sleep(Duration::from_millis(400));
    assert_eq!(p.klick(Zone::Eintrag(1)), ["mikro Mikrofon (B)"]);
}

#[test]
fn verbinden_und_trennen() {
    let mut p = Probe::neu(Messwert::default());
    assert_eq!(p.klick(Zone::Status), ["verbinden true"]);
    p.r = verbunden();
    p.warte(200);
    p.hin(Zone::Kreis);
    p.warte(30); // das X erscheint erst unter dem Zeiger
    assert_eq!(p.klick(Zone::Kreis), ["verbinden false"]);
}

#[test]
fn update_suchen_und_einspielen() {
    let mut p = Probe::neu(verbunden());
    *p.u.neu.lock().unwrap() = Some([99, 1, 1, 0]);
    p.k.zeige(true, true);
    p.klick(Zone::Kalib);
    sleep(Duration::from_millis(100));
    p.warte(30);
    let l = p.klick(Zone::Update);
    assert!(l.is_empty() || l == ["einspielen"], "{l:?}");
    if l.is_empty() { assert_eq!(p.klick(Zone::Update), ["einspielen"]) }
}
