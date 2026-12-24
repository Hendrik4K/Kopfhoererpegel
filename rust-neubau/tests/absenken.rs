//! Nachgebildete Tonsitzungen, nichts davon beruehrt echte Lautstaerken.
use kopfhoererpegel::absenken::*;
use std::cell::Cell;

struct S { k: String, p: &'static str, sprache: bool, system: bool, spitze: Cell<f32>, v: Cell<f32>, gesetzt: Cell<u32> }
impl S { fn neu(p: &'static str, v: f32) -> Self { S { k: format!("sitzung-{p}"), p, sprache: ist_sprech_app(p), system: false, spitze: Cell::new(0.0), v: Cell::new(v), gesetzt: Cell::new(0) } } }
impl Sitzung for S {
    fn schluessel(&self) -> &str { &self.k }
    fn kennung(&self) -> &str { self.p }
    fn prozess(&self) -> &str { self.p }
    fn sprache(&self) -> bool { self.sprache }
    fn system(&self) -> bool { self.system }
    fn spitze(&self) -> Option<f32> { Some(self.spitze.get()) }
    fn lautstaerke(&self) -> Option<f32> { Some(self.v.get()) }
    fn setzen(&self, v: f32) { self.v.set(v); self.gesetzt.set(self.gesetzt.get() + 1) }
}
fn lauf(a: &mut Absenker, t: &mut f64, sek: f64, db: f64, s: &[&dyn Sitzung]) { for _ in 0..(sek / SCHRITT).round() as i32 { a.schritt(*t, db, s); *t += SCHRITT } }

#[test]
fn musik_geht_runter_und_kommt_zurueck() {
    let (c, m, w) = (S::neu("claude", 1.0), S::neu("chrome", 0.8), S::neu("WaveLink", 1.0));
    let s: [&dyn Sitzung; 3] = [&c, &m, &w];
    let (mut a, mut t) = (Absenker::default(), 0.0);
    lauf(&mut a, &mut t, 2.0, -24.0, &s);
    assert_eq!((m.v.get(), m.gesetzt.get()), (0.8, 0), "ohne Sprache wird nichts angefasst");
    c.spitze.set(0.5);
    lauf(&mut a, &mut t, 0.32, -24.0, &s);
    assert!((m.v.get() - 0.8 * 0.0630957).abs() < 0.001, "−24 dB nach 0,3 s: {}", m.v.get());
    assert_eq!(a.sprecher.as_deref(), Some("Claude"));
    assert_eq!((c.v.get(), w.v.get()), (1.0, 1.0), "Sprecher und Mischer bleiben");
    c.spitze.set(0.0);
    lauf(&mut a, &mut t, 1.2, -24.0, &s);
    assert!(m.v.get() < 0.06, "haelt 1,4 s nach");
    lauf(&mut a, &mut t, 2.2, -24.0, &s);
    assert!((m.v.get() - 0.8).abs() < 0.001 && a.ruht() && a.sprecher.is_none());
}

#[test]
fn verstellen_waehrend_abgesenkt() {
    let (c, m) = (S::neu("Discord", 1.0), S::neu("spotify", 1.0));
    let s: [&dyn Sitzung; 2] = [&c, &m];
    let (mut a, mut t) = (Absenker::default(), 0.0);
    c.spitze.set(0.5);
    lauf(&mut a, &mut t, 1.0, -12.0, &s);
    m.v.set(0.1); // Nutzer dreht im Mixer leiser
    lauf(&mut a, &mut t, 0.2, -12.0, &s);
    c.spitze.set(0.0);
    lauf(&mut a, &mut t, 4.0, -12.0, &s);
    assert!((m.v.get() - 0.398).abs() < 0.002); // 0,1 bei -12 dB sind ohne Absenken rund 0,4
}

#[test]
fn beenden_und_ausschalten_stellen_zurueck() {
    let (c, m) = (S::neu("zoom", 1.0), S::neu("vlc", 0.7));
    let s: [&dyn Sitzung; 2] = [&c, &m];
    let (mut a, mut t) = (Absenker::default(), 0.0);
    c.spitze.set(0.5);
    lauf(&mut a, &mut t, 1.0, -30.0, &s);
    a.zurueck(&s);
    assert!((m.v.get() - 0.7).abs() < 0.0006 && a.ruht());
    lauf(&mut a, &mut t, 1.0, -30.0, &s);
    lauf(&mut a, &mut t, 6.0, 0.0, &s); // wie im Original wird das Zurueckgehen zum Ende hin langsamer (rund 5 s)
    assert!((m.v.get() - 0.7).abs() < 0.0006 && a.ruht());
}

#[test]
fn absturz_und_beendete_sitzung() {
    let (c, m) = (S::neu("claude", 1.0), S::neu("vlc", 0.7));
    let s: [&dyn Sitzung; 2] = [&c, &m];
    let (mut a, mut t) = (Absenker::default(), 0.0);
    c.spitze.set(0.5);
    lauf(&mut a, &mut t, 1.0, -24.0, &s);
    let datei = a.als_text();
    let leise = m.v.get();
    assert_eq!(datei, "sitzung-vlc\tvlc\t0.7\r\n");
    // Absturz: der naechste Lauf liest die Datei und stellt zurueck.
    let mut b = Absenker::default();
    b.aus_text(&datei);
    b.nachholen(&s);
    assert!(m.v.get() == 0.7 && b.ruht());
    // Player beendet, waehrend er leise war; seine naechste Sitzung startet leise und bekommt den alten Wert.
    m.v.set(leise);
    lauf(&mut a, &mut t, 0.5, -24.0, &s);
    a.weg("sitzung-vlc");
    let neu = S { k: "sitzung-neu".into(), ..S::neu("vlc", 0.044) };
    a.nachholen(&[&neu]);
    assert!(neu.v.get() == 0.7 && a.wartend.is_empty());
    // Vom Nutzer absichtlich ganz leise gestellt: bleibt.
    let mut d = Absenker::default();
    d.aus_text("x\tvlc\t0.7\r\nkaputt\r\n");
    let leise = S::neu("vlc", 0.001);
    d.nachholen(&[&leise]);
    assert!(leise.v.get() == 0.001);
}
