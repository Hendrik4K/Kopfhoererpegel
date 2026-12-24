//! Dieselben Karten-Zustaende wie `--render-karte` und `--render-raum` des Originals, zum Vergleichen Bild fuer Bild.

use crate::{airpods, gdi::png_aus, karte::*, malen::*, messung::Messwert};
use std::{fmt::Write as _, fs, io, path::Path, rc::Rc, sync::{atomic::{AtomicBool, AtomicU32, Ordering::SeqCst}, Arc, Mutex}};

#[derive(Default)]
struct Nachbau { raum: bool, weg: AtomicBool, versuch: AtomicU32, hinweis: Mutex<Option<&'static str>> }
impl Umfeld for Nachbau {
    fn kalibrierung(&self) -> f64 { if self.raum { 100.0 } else { 106.0 } }
    fn absenken(&self) -> f64 { if self.raum { 0.0 } else { -12.0 } }
    fn sprecher(&self) -> Option<String> { Some("Claude".into()) }
    fn kann_verbinden(&self) -> bool { self.weg.load(SeqCst) }
    fn versuch(&self) -> u32 { self.versuch.load(SeqCst) }
    fn hinweis(&self) -> Option<&'static str> { *self.hinweis.lock().unwrap() }
    fn raumgeraet(&self) -> Option<String> { self.raum.then(|| "USB-Mikrofon".into()) }
    fn mikrofone(&self) -> Vec<String> { ["Mikrofon (USB-Mikrofon)", "Mikrofon (Realtek Audio)", "Headset-Mikrofon (Kamera)", "Line In (Realtek Audio)"].map(String::from).into() }
}

const S: f32 = 1800.0 / 1100.0;

struct Buehne { m: Rc<Maler>, k: Karte, u: Arc<Nachbau>, log: String }
impl Buehne {
    fn neu(raum: bool) -> io::Result<Self> {
        let m = Rc::new(Maler::neu().map_err(|e| io::Error::other(e.message()))?);
        let u = Arc::new(Nachbau { raum, versuch: AtomicU32::new(1), ..Default::default() });
        let mut k = Karte::neu(u.clone(), m.clone());
        k.sichtbar = true;
        k.deckkraft = 1.0;
        k.zeiger_fest = Some((false, false, false));
        Ok(Self { m, k, u, log: String::new() })
    }
    fn lauf(&mut self, r: &Messwert, n: usize) { self.k.auffrischen(r); for _ in 0..n { self.k.bewegen(r) } }
    fn bild(&mut self, dir: &Path, name: &str) -> io::Result<()> {
        let h = self.k.hoehe();
        let mut l = Leinwand::neu(&self.m, BREITE + 20.0, h + 20.0, S).ok_or(io::Error::other("Bild"))?;
        let f = self.k.bauen();
        l.malen(&self.m, &f, 10.0 * S, 10.0 * S, BREITE, h, self.k.ecke(), None, Some(0xFF506070)).map_err(|e| io::Error::other(e.message()))?;
        let _ = writeln!(self.log, "{name}: Karte {BREITE:.1} x {h:.1}");
        fs::write(dir.join(format!("{name}.png")), png_aus(l.flaeche.punkte(), l.flaeche.b, l.flaeche.h))
    }
}

pub fn karte(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut b = Buehne::neu(false)?;
    let ok = Messwert { verbunden: true, geraet: "AirPods Pro 3".into(), pegel: 54.0, schnell: 54.0, ..Default::default() };
    let aus = Messwert { verbunden: false, pegel: f64::NAN, schnell: f64::NAN, ..Default::default() };
    b.lauf(&ok, 60);
    b.bild(dir, "01-verbunden")?;
    let serie = |b: &mut Buehne, r: &Messwert, name: &str, stufen: &[usize]| -> io::Result<()> { let mut da = 0; for &f in stufen { b.lauf(r, f - da); da = f; b.bild(dir, &format!("{name}-{f:02}"))? } Ok(()) };
    b.k.zeiger_fest = Some((false, true, false));
    serie(&mut b, &ok, "02-x", &[2, 4, 6, 9, 14, 20, 30, 45])?;
    b.k.zeiger_fest = Some((false, false, false));
    serie(&mut b, &ok, "03-zurueck", &[4, 10, 20, 30, 45])?;
    b.u.weg.store(true, SeqCst);
    b.lauf(&aus, 60);
    b.bild(dir, "04-jetzt-verbinden")?;
    b.k.zeiger_fest = Some((false, false, true));
    b.lauf(&aus, 3);
    b.bild(dir, "05-jetzt-verbinden-hover")?;
    b.k.zeiger_fest = Some((false, false, false));
    b.k.verb_fuer_bild(Verb::Verbindet);
    b.lauf(&aus, 8);
    b.bild(dir, "06-spinner-a")?;
    b.lauf(&aus, 14);
    b.bild(dir, "06-spinner-b")?;
    serie(&mut b, &ok, "07-verbunden", &[2, 4, 6, 9, 15, 40])?;
    b.u.versuch.store(2, SeqCst);
    *b.u.hinweis.lock().unwrap() = Some(airpods::HINWEIS_KNOPF);
    b.k.verb_fuer_bild(Verb::Verbindet);
    b.lauf(&aus, 4);
    b.bild(dir, "07b-zweiter-versuch-a")?;
    b.lauf(&aus, 30);
    b.bild(dir, "07b-zweiter-versuch-b")?;
    *b.u.hinweis.lock().unwrap() = Some(airpods::HINWEIS_NOCHMAL);
    b.u.versuch.store(0, SeqCst);
    b.k.verb_fuer_bild(Verb::Fehler);
    b.lauf(&aus, 12);
    b.bild(dir, "08-fehlgeschlagen")?;
    b.k.verb_fuer_bild(Verb::Keine);
    b.lauf(&aus, 90);
    b.bild(dir, "08b-hinweis-danach")?;
    *b.u.hinweis.lock().unwrap() = Some(airpods::HINWEIS_FUNK);
    b.k.verb_fuer_bild(Verb::Fehler);
    b.lauf(&aus, 30);
    b.bild(dir, "08c-bluetooth-aus")?;
    b.k.verb_fuer_bild(Verb::Keine);
    *b.u.hinweis.lock().unwrap() = None;
    b.u.versuch.store(1, SeqCst);
    b.lauf(&ok, 40);
    b.bild(dir, "08d-verbunden-hinweis-weg")?;
    b.k.setze_raum(true);
    b.lauf(&Messwert { verbunden: true, raum: true, pegel: 54.0, schnell: 54.0, roh: f64::NAN, ..Default::default() }, 60);
    b.bild(dir, "09-raum-jetzt-verbinden")?;
    b.k.setze_raum(false);
    b.u.weg.store(false, SeqCst);
    b.lauf(&aus, 60);
    b.bild(dir, "10-nicht-gekoppelt")?;

    b.lauf(&ok, 30);
    b.k.zeige(true, true);
    b.bild(dir, "20-einstellungen")?;
    b.k.blase(Modus::Sprache, true, true);
    b.k.auffrischen(&ok);
    b.bild(dir, "21-bei-sprache-offen")?;
    b.k.blase(Modus::Kalib, true, true);
    b.bild(dir, "22-kalibrierung-offen")?;
    b.k.blase(Modus::Kalib, false, true);
    b.k.setze_raum(true);
    b.bild(dir, "23-einstellungen-raum")?;
    b.k.blase(Modus::Sprache, true, true);
    b.bild(dir, "24-raum-bei-sprache-offen")?;
    b.k.blase(Modus::Sprache, false, true);
    b.k.setze_raum(false);
    b.k.zeige(false, true);
    b.lauf(&ok, 60);
    b.bild(dir, "37-pegel-unveraendert")?;
    fs::write(dir.join("karte.txt"), &b.log)
}

pub fn raum(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut b = Buehne::neu(true)?;
    let r = Messwert { verbunden: true, raum: true, pegel: 72.0, schnell: f64::NAN, roh: f64::NAN, ..Default::default() };
    b.k.setze_raum(true);
    b.k.auffrischen(&r);
    b.k.zeige(true, true);
    b.k.blase(Modus::Kalib, true, true);
    b.k.auffrischen(&r);
    b.bild(dir, "raum")?;
    b.k.version = "26.12.05.4".into();
    b.k.update_fuer_bild(Update::Aktuell, None);
    b.bild(dir, "raum-version")?;
    b.k.update_fuer_bild(Update::Neu, Some([26, 12, 5, 5]));
    b.bild(dir, "raum-update")?;
    b.k.update_fuer_bild(Update::Ruhe, None);
    b.k.mikro_liste(true);
    b.bild(dir, "raum-liste")
}
