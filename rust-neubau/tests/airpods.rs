//! Verbinden gegen ein nachgebildetes Bluetooth mit eigener Uhr. Beruehrt keine echten AirPods.
use kopfhoererpegel::airpods::*;
use std::{cell::{Cell, RefCell}, time::Duration};

struct Nachbau { uhr: Cell<f64>, funk: bool, gekoppelt: bool, nimmt_an: bool, leitung_ab: Option<f64>, ton_ab: Option<f64>, luegt: bool, anfragen: RefCell<Vec<f64>> }
impl Default for Nachbau { fn default() -> Self { Self { uhr: Cell::new(0.0), funk: true, gekoppelt: true, nimmt_an: true, leitung_ab: None, ton_ab: None, luegt: false, anfragen: RefCell::default() } } }
impl Funk for Nachbau {
    fn an(&self, _: &mut String) -> bool { self.funk }
    fn leitung(&self, _: Option<&mut String>) -> Option<bool> { self.gekoppelt.then(|| self.luegt || self.leitung_ab.is_some_and(|t| self.uhr.get() >= t)) }
    fn befehl(&self, _: bool, _: Option<&mut String>) -> Antwort { self.anfragen.borrow_mut().push(self.uhr.get()); if self.nimmt_an { Antwort::Angenommen } else { Antwort::Abgelehnt } }
    fn dienst_an(&self, _: &mut String) -> Antwort { Antwort::Abgelehnt }
    fn ton_da(&self) -> bool { self.ton_ab.is_some_and(|t| self.uhr.get() >= t) }
    fn jetzt(&self) -> Duration { Duration::from_secs_f64(self.uhr.get()) }
    fn warten(&self, d: Duration) { self.uhr.set(self.uhr.get() + d.as_secs_f64()) }
}

// Ein Test, weil Versuch und Hinweis fuer die ganze App gemeinsam sind.
#[test]
fn verbinden_wie_im_original() {
    let n = Nachbau { leitung_ab: Some(1.0), ton_ab: Some(2.0), ..Default::default() };
    assert!(verbinden_mit(&n).0 && n.anfragen.borrow().len() == 1 && hinweis().is_none());

    // Antworten erst, nachdem der Knopf an der Huelle gehalten wurde.
    let n = Nachbau { leitung_ab: Some(15.0), ton_ab: Some(17.0), ..Default::default() };
    let (ok, log) = verbinden_mit(&n);
    assert!(ok && log.contains("nach 3 Anfragen"), "{log}");

    let n = Nachbau::default();
    let (ok, log) = verbinden_mit(&n);
    let a = n.anfragen.borrow();
    assert!(!ok && log.contains("antworten nicht") && hinweis() == Some(HINWEIS_NOCHMAL));
    assert!(a.len() == 5 && a[0] == 0.0 && (8.0..8.6).contains(&a[1]) && (14.0..15.2).contains(&a[2]), "{a:?}");
    assert!((30.0..30.6).contains(&n.uhr.get()));

    // Leitung steht spaet, Ton kommt nie: 12 s Zugabe.
    let n = Nachbau { leitung_ab: Some(25.0), ..Default::default() };
    let (ok, log) = verbinden_mit(&n);
    assert!(!ok && log.contains("Ton kommt nicht") && (37.0..37.9).contains(&n.uhr.get()), "{} {log}", n.uhr.get());

    // Windows meldet faelschlich "verbunden": die Anfragen gehen trotzdem weiter.
    let n = Nachbau { luegt: true, ton_ab: Some(10.0), ..Default::default() };
    assert!(verbinden_mit(&n).0 && n.anfragen.borrow().len() == 2);

    let n = Nachbau { funk: false, ..Default::default() };
    assert!(!verbinden_mit(&n).0 && hinweis() == Some(HINWEIS_FUNK) && n.anfragen.borrow().is_empty());
    assert!(verbinden_mit(&Nachbau { nimmt_an: false, ..Default::default() }).1.contains("Treiber nimmt"));
    assert!(verbinden_mit(&Nachbau { nimmt_an: false, gekoppelt: false, ..Default::default() }).1.contains("keine gekoppelten"));
    assert!(!trennen_mit(&Nachbau { ton_ab: Some(0.0), ..Default::default() }).0);
}

#[test]
fn keine_adressen_im_protokoll() {
    assert_eq!(ohne_adressen("dev_a1b2c3d4e5f6 und 0011223344556677 und x-001122334455"), "dev_<adresse> und 0011223344556677 und x-001122334455");
}

#[test]
fn kein_besitzer_im_protokoll() {
    for (n, soll) in [("Kopfhörer (AirPods Pro 3 von Max - Find My)", "AirPods Pro 3"), ("Max’s AirPods Pro", "AirPods Pro"), ("AirPods Max von Max", "AirPods Max"), ("AirPods – Max", "AirPods"), ("Kopfhörer (AirPods)", "AirPods"), ("Sonstiges von Max", "Gerät")] {
        assert_eq!(ohne_besitzer(n), soll);
    }
}
