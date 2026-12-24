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
fn nur_das_modell_bleibt() {
    for (n, soll) in [
        ("Kopfhörer (AirPods Pro 3 von Max - Find My)", "AirPods Pro 3"), ("AirPods Pro von Zoë Müller-Ørsted", "AirPods Pro"), ("Max’s AirPods Pro", "AirPods Pro"),
        ("Max's AirPods", "AirPods"), ("Les AirPods 4 de 山田太郎 🎧", "AirPods 4"), ("AirPods Max von Max", "AirPods Max"), ("AirPods Pro Max", "AirPods Pro"),
        ("AirPods – Max", "AirPods"), ("AirPods-Max", "AirPods"), ("AirPods, Max", "AirPods"), ("AirPods\u{a0}Pro\u{a0}2\u{a0}von\u{a0}Max", "AirPods Pro 2"), ("AIRPODS PRO (Max)", "AirPods Pro"),
        ("AirPods 1990", "AirPods"), ("Kopfhörer (AirPods)", "AirPods"), ("Sonstiges von Max", "Gerät"), ("", "Gerät"),
    ] { assert_eq!(ohne_besitzer(n), soll, "{n}"); }
}

#[test]
fn alte_zeilen_werden_neutral() {
    // Namen, die selbst wie eine Protokollzeile aussehen, sind die schwierigsten.
    for n in ["AirPods Pro 3 von Zoe", "Zoe’s AirPods Pro 3", "Zoe & Co. (AirPods Pro 3), Bluetooth verbunden", "Zoe: 0x1 AirPods Pro 3 (Zustand 1)", "🎧 Zoe airpods=AirPods Pro 3\u{200d}Zoe", "\u{202e}eoZ Zoe AirPods"] {
        for z in [format!("  Gekoppelt: {n}, Bluetooth nicht verbunden"), format!("  Endpunkt Kopfhörer ({n}) (Zustand 8) -> Bluetooth-Filter"), format!("  Verbinden Kopfhörer ({n}): 0x00000000"), format!("  Trennen {n}: 0x80070490"),
                  format!("  Dienst einschalten {n}: 0"), format!("2026-12-05 12:00:00  Setup install 26.12.05: desktop=True airpods={n}"), format!("12:00:00.123 trennen, verbunden: {n}")] {
            let o = neutral(&format!("{z}\r\nbleibt\r\n"));
            assert!(!o.contains("Zoe") && !o.contains("eoZ") && o.ends_with("\r\nbleibt\r\n") && o.lines().count() == 2, "{z} -> {o}");
        }
    }
    assert_eq!(neutral("  Gekoppelt: AirPods Pro 3 von Zoe, Bluetooth verbunden"), "  Gekoppelt: AirPods Pro 3, Bluetooth verbunden");
    assert_eq!(neutral("  Endpunkt Kopfhörer (Zoe) (Zustand 1) -> Bluetooth-Filter"), "  Endpunkt Gerät (Zustand 1) -> Bluetooth-Filter"); // Name ohne "AirPods"
    // Eigene Saetze bleiben, und zweimal ergibt dasselbe.
    for z in ["  Keine gekoppelten AirPods in der Bluetooth-Liste", "  30.1 s: fehlgeschlagen, Ursache: die AirPods antworten nicht (in der geschlossenen Hülle, außer Reichweite oder am iPhone)", "  fehlgeschlagen, Ursache: AirPods bleiben verbunden",
              "  30.0 s: fehlgeschlagen, Ursache: keine gekoppelten AirPods gefunden", "2026-12-24 21:52:33  Setup update 26.12.24: plugin=true airpods=-", "  0.0 s: Anfrage 1", "  Gekoppelt: AirPods Pro 3, Bluetooth verbunden", ""] { assert_eq!(neutral(z), z); }
}
