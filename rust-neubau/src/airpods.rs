//! AirPods verbinden und trennen (Bluetooth.cs), ohne Bluetooth-Menue und ohne Adminrechte: der Tontreiber nimmt zwei
//! Einmal-Befehle an. Trennen entkoppelt nie.

use crate::{einstellungen, geraete};
use std::{fmt::Write as _, fs, io::Write as _, sync::{atomic::{AtomicU32, Ordering::SeqCst}, Mutex}, thread::sleep, time::{Duration, Instant, SystemTime}};
use windows::{core::*, Win32::{Devices::Bluetooth::*, Foundation::*, Media::{Audio::*, KernelStreaming::*}, System::Com::*}};

const KSPROPSETID_BT_AUDIO: GUID = GUID::from_u128(0x7FA06C40_B8F6_4C7E_8556_E8C33A12E54D);
const VERBINDEN: u32 = 0;
const TRENNEN: u32 = 1;

pub const HINWEIS_KNOPF: &str = "AirPods in die Hülle, Deckel offen, Knopf hinten halten, bis es weiß blinkt.";
pub const HINWEIS_NOCHMAL: &str = "Hat nicht geklappt. AirPods in die Hülle, Deckel offen, Knopf hinten halten, bis es weiß blinkt, dann nochmal.";
pub const HINWEIS_FUNK: &str = "Bluetooth ist aus. Schalte es in Windows ein, dann nochmal.";

/// Was die Karte waehrend des Verbindens zeigt: Versuch (0 = keiner laeuft) und naechster Schritt in einfachen Worten.
pub static VERSUCH: AtomicU32 = AtomicU32::new(0);
static HINWEIS: Mutex<Option<&str>> = Mutex::new(None);
pub fn hinweis() -> Option<&'static str> { *HINWEIS.lock().unwrap() }
fn setze_hinweis(h: Option<&'static str>) { *HINWEIS.lock().unwrap() = h }

#[derive(Clone, Copy, PartialEq)]
pub enum Antwort { Angenommen, Abgelehnt }

/// Alles, was wirklich ans Bluetooth geht. In Tests nachgebildet.
pub trait Funk {
    fn an(&self, log: &mut String) -> bool;
    /// None = keine AirPods gekoppelt.
    fn leitung(&self, log: Option<&mut String>) -> Option<bool>;
    fn befehl(&self, verbinden: bool, log: Option<&mut String>) -> Antwort;
    fn dienst_an(&self, log: &mut String) -> Antwort;
    fn ton_da(&self) -> bool;
    fn jetzt(&self) -> Duration;
    fn warten(&self, d: Duration);
}

const ERSTER: Duration = Duration::from_secs(8);
const WIEDER: Duration = Duration::from_secs(6);
const AUFGEBEN: Duration = Duration::from_secs(30);
const TON_NACH_LEITUNG: Duration = Duration::from_secs(12);
const SPAETESTENS: Duration = Duration::from_secs(45);

/// Fragt immer wieder an, bis der Ton da ist oder nichts mehr zu erwarten ist. Gibt Ergebnis und Protokoll zurueck.
pub fn verbinden_mit(f: &dyn Funk) -> (bool, String) {
    let mut log = String::from("Verbinden\r\n");
    VERSUCH.store(1, SeqCst);
    setze_hinweis(None);
    let (ok, ursache, anfragen) = versuchen(f, &mut log);
    if ok { setze_hinweis(None) }
    VERSUCH.store(0, SeqCst);
    let t = f.jetzt().as_secs_f64();
    let _ = if ok { write!(log, "  {t:.1} s: verbunden{}\r\n", if anfragen > 1 { format!(" (nach {anfragen} Anfragen)") } else { String::new() }) } else { write!(log, "  {t:.1} s: fehlgeschlagen, Ursache: {ursache}\r\n") };
    (ok, log)
}

fn versuchen(f: &dyn Funk, log: &mut String) -> (bool, &'static str, u32) {
    if !f.an(log) { setze_hinweis(Some(HINWEIS_FUNK)); return (false, "Bluetooth ist aus", 0) }
    let anfangs = f.leitung(Some(log));
    if anfangs.is_none() { log.push_str("  Keine gekoppelten AirPods in der Bluetooth-Liste\r\n") }
    // Schon "verbunden" ohne Ton: dann sagt diese Angabe nichts und darf die Anfragen nicht aufhalten.
    let glaubhaft = anfangs != Some(true);
    if !glaubhaft { log.push_str("  Bluetooth meldet schon verbunden, aber ohne Ton\r\n") }
    let (mut anfragen, mut angenommen, mut naechste, mut seit) = (0, 0, Duration::ZERO, None::<Duration>);
    loop {
        let jetzt = f.jetzt();
        if f.ton_da() { return (true, "", anfragen) }
        let steht = glaubhaft && f.leitung(None) == Some(true);
        if steht && seit.is_none() { seit = Some(jetzt); let _ = write!(log, "  {:.1} s: Bluetooth steht, warte auf den Ton\r\n", jetzt.as_secs_f64()); }
        if !steht && seit.is_some() { seit = None; let _ = write!(log, "  {:.1} s: Bluetooth wieder weg\r\n", jetzt.as_secs_f64()); }
        let grenze = seit.map_or(AUFGEBEN, |s| AUFGEBEN.max(s + TON_NACH_LEITUNG)).min(SPAETESTENS);
        if jetzt >= grenze { break }
        if !steht && jetzt >= naechste {
            anfragen += 1;
            if anfragen == 2 { VERSUCH.store(2, SeqCst); setze_hinweis(Some(HINWEIS_KNOPF)) }
            let _ = write!(log, "  {:.1} s: Anfrage {anfragen}\r\n", jetzt.as_secs_f64());
            let mut a = f.befehl(true, (anfragen == 1).then_some(&mut *log));
            if a == Antwort::Abgelehnt { a = f.dienst_an(log) }
            if a == Antwort::Angenommen { angenommen += 1 } else { log.push_str("    vom Treiber nicht angenommen\r\n") }
            naechste = f.jetzt() + if anfragen == 1 { ERSTER } else { WIEDER };
        }
        f.warten(Duration::from_millis(300));
    }
    setze_hinweis(Some(HINWEIS_NOCHMAL));
    let ursache = if angenommen == 0 { if anfangs.is_none() { "keine gekoppelten AirPods gefunden" } else { "der Bluetooth-Treiber nimmt den Verbindungswunsch nicht an" } }
        else if seit.is_some() { "Bluetooth steht, aber der Ton kommt nicht (Audio-Endpunkt bleibt inaktiv)" }
        else { "die AirPods antworten nicht (in der geschlossenen Hülle, außer Reichweite oder am iPhone)" };
    (false, ursache, anfragen)
}

pub fn trennen_mit(f: &dyn Funk) -> (bool, String) {
    let mut log = String::from("Trennen\r\n");
    let gesendet = f.befehl(false, Some(&mut log)) == Antwort::Angenommen;
    let start = f.jetzt();
    let mut ok = false;
    while gesendet && f.jetzt() - start < Duration::from_secs(8) { if !f.ton_da() { ok = true; break } f.warten(Duration::from_millis(300)) }
    log.push_str(if ok { "  getrennt\r\n" } else if gesendet { "  fehlgeschlagen, Ursache: AirPods bleiben verbunden\r\n" } else { "  fehlgeschlagen, Ursache: der Treiber nimmt den Wunsch nicht an\r\n" });
    (ok, log)
}

/// Bluetooth-Adressen haben im Protokoll nichts zu suchen (es landet in Fehlerberichten).
pub fn ohne_adressen(t: &str) -> String {
    let c: Vec<char> = t.chars().collect();
    let (mut aus, mut i) = (String::new(), 0);
    while i < c.len() {
        let n = c[i..].iter().take_while(|x| x.is_ascii_hexdigit()).count();
        let vor_strich = i > 0 && c[i - 1] == '-';
        if n == 12 && !vor_strich { aus.push_str("<adresse>") } else { aus.extend(&c[i..i + n]) }
        i += n;
        if i < c.len() { aus.push(c[i]); i += 1 }
    }
    aus
}

// ---- Namen: "AirPods Pro 3 von Max" verraet, wem sie gehoeren. In Protokollen und Berichten steht nur das Modell. ----

/// "Kopfhörer (AirPods Pro 3 von Max - Find My)" -> "AirPods Pro 3". Nur, was sicher zum Modell gehoert, bleibt.
pub fn ohne_besitzer(name: &str) -> String {
    let Some(i) = name.to_ascii_lowercase().find("airpods") else { return "Gerät".into() };
    let mut w = name[i..].split(|c: char| c.is_whitespace() || c == '(' || c == ')');
    let mut aus = String::from("AirPods");
    if w.next().is_none_or(|e| e.len() != 7) { return aus } // "AirPods-Max", "AirPods’"
    let mut n = w.next().unwrap_or_default();
    for m in ["Pro", "Max"] { if n.eq_ignore_ascii_case(m) { aus = format!("{aus} {m}"); n = w.next().unwrap_or_default(); break } }
    if n.len() == 1 && n.as_bytes()[0].is_ascii_digit() { aus = format!("{aus} {n}") }
    aus
}

/// Nimmt Geraetenamen aus Protokollzeilen, auch aus denen aelterer Fassungen.
pub fn neutral(text: &str) -> String {
    text.split_inclusive('\n').map(|z| { let i = z.trim_end_matches(['\r', '\n']); neutrale_zeile(i) + &z[i.len()..] }).collect()
}
fn neutrale_zeile(z: &str) -> String {
    for (anfang, ende) in [("  Gekoppelt: ", ", Bluetooth "), ("  Endpunkt ", " (Zustand "), ("  Dienst einschalten ", ": "), ("  Verbinden ", ": 0x"), ("  Trennen ", ": 0x")] {
        // Das letzte Vorkommen: im Namen selbst darf alles stehen.
        if let Some((r, i)) = z.strip_prefix(anfang).and_then(|r| Some((r, r.rfind(ende)?))) { return format!("{anfang}{}{}", ohne_besitzer(&r[..i]), &r[i..]) }
    }
    // Nur Setup-Zeilen: davor steht dort allein eigener Text.
    if z.trim_start_matches(|c: char| c == '\u{feff}' || c.is_ascii_digit() || "-: ".contains(c)).starts_with("Setup ") {
        if let Some(i) = z.find(" airpods=") { let (a, n) = z.split_at(i + 9); return if n == "-" { z.into() } else { format!("{a}{}", ohne_besitzer(n)) } }
    }
    let mut rest = z.to_string();
    for fest in ["Keine gekoppelten AirPods in der Bluetooth-Liste", "keine gekoppelten AirPods gefunden", "die AirPods antworten nicht", "AirPods bleiben verbunden"] { rest = rest.replace(fest, "") }
    if rest.to_lowercase().contains("airpods") { "  (Zeile mit Gerätename entfernt)".into() } else { z.into() }
}

/// Schreibt ein vorhandenes Protokoll ohne Namen neu, falls welche darin stehen (auch wer die Datei selbst weitergibt, verraet nichts).
pub fn saeubern(datei: &std::path::Path) {
    let Ok(b) = fs::read(datei) else { return };
    let alt = String::from_utf8_lossy(&b);
    let neu = neutral(&alt);
    if neu == alt { return }
    let t = datei.with_extension("neu");
    if fs::write(&t, neu).is_err() || fs::rename(&t, datei).is_err() { let _ = fs::remove_file(&t); }
}
pub fn protokolldatei() -> std::path::PathBuf { einstellungen::ordner().join("verbinden.log") }

pub fn protokollieren(log: &str) {
    let datei = protokolldatei();
    let _ = fs::create_dir_all(einstellungen::ordner());
    saeubern(&datei);
    if fs::metadata(&datei).is_ok_and(|m| m.len() > 64 * 1024) { if let Ok(t) = fs::read_to_string(&datei) { let mut h = t.len() / 2; while !t.is_char_boundary(h) { h += 1 } h += t[h..].find('\n').map_or(0, |n| n + 1); let _ = fs::write(&datei, &t[h..]); } }
    if let Ok(mut d) = fs::OpenOptions::new().create(true).append(true).open(datei) { let _ = write!(d, "{}  {}\r\n", crate::zeit::jetzt(SystemTime::now()), neutral(&ohne_adressen(log))); }
}

/// Echtes Windows-Bluetooth.
pub struct Echt(Instant);
impl Echt { pub fn neu() -> Self { geraete::com(); Self(Instant::now()) } }

fn je_airpods(mut tu: impl FnMut(&mut BLUETOOTH_DEVICE_INFO)) {
    unsafe {
        let p = BLUETOOTH_DEVICE_SEARCH_PARAMS { dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32, fReturnAuthenticated: true.into(), fReturnRemembered: true.into(), fReturnConnected: true.into(), ..Default::default() };
        let mut i = BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
        let Ok(suche) = BluetoothFindFirstDevice(&p, &mut i) else { return };
        loop {
            if String::from_utf16_lossy(&i.szName).to_lowercase().contains("airpods") { tu(&mut i) }
            i.dwSize = size_of::<BLUETOOTH_DEVICE_INFO>() as u32;
            if BluetoothFindNextDevice(suche, &mut i).is_err() { break }
        }
        let _ = BluetoothFindDeviceClose(suche);
    }
}

fn name(i: &BLUETOOTH_DEVICE_INFO) -> String { let n = i.szName.iter().position(|&c| c == 0).unwrap_or(i.szName.len()); String::from_utf16_lossy(&i.szName[..n]) }

/// Tonfilter aller AirPods-Enden (auch getrennter): Kennung, Name, aktiv.
fn filter(log: Option<&mut String>) -> Vec<(String, String, bool)> {
    let mut l = log;
    let mut v: Vec<(String, String, bool)> = vec![];
    let Ok(en) = geraete::aufzaehler() else { return v };
    for g in geraete::liste(&en, eRender, DEVICE_STATE(0xF)) {
        if !g.enthaelt("airpods") { continue }
        let id = unsafe { g.geraet.Activate::<IDeviceTopology>(CLSCTX_ALL, None).and_then(|t| t.GetConnector(0)).and_then(|c| c.GetDeviceIdConnectedTo()).ok().and_then(|p| { let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s }) };
        let Some(id) = id else { continue };
        if let Some(l) = l.as_deref_mut() { let _ = write!(l, "  Endpunkt {} (Zustand {}) -> Bluetooth-Filter\r\n", ohne_besitzer(&g.name), g.zustand); }
        if !v.iter().any(|f| f.0 == id) { v.push((id, g.name, g.zustand == DEVICE_STATE_ACTIVE.0)) }
    }
    v
}

/// Gekoppelte AirPods, die gerade nicht verbunden sind.
pub fn gekoppelt_aber_weg() -> bool { let f = filter(None); !f.is_empty() && f.iter().all(|f| !f.2) }

impl Funk for Echt {
    fn an(&self, log: &mut String) -> bool {
        unsafe {
            let p = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
            let mut radio = HANDLE::default();
            match BluetoothFindFirstRadio(&p, &mut radio) {
                Ok(s) => { log.push_str(if BluetoothIsConnectable(Some(radio)).as_bool() { "  Bluetooth-Funk: an\r\n" } else { "  Bluetooth-Funk: an, nimmt keine Verbindungen an\r\n" }); let _ = CloseHandle(radio); let _ = BluetoothFindRadioClose(s); true }
                Err(e) => { let _ = write!(log, "  Bluetooth-Funk: keiner gefunden (aus oder Flugmodus), Fehler {}\r\n", e.code().0 & 0xFFFF); false }
            }
        }
    }
    fn leitung(&self, log: Option<&mut String>) -> Option<bool> {
        let (mut r, mut l) = (None, log);
        je_airpods(|i| { let v = i.fConnected.as_bool(); if let Some(l) = l.as_deref_mut() { let _ = write!(l, "  Gekoppelt: {}, Bluetooth {}\r\n", ohne_besitzer(&name(i)), if v { "verbunden" } else { "nicht verbunden" }); } r = Some(r.unwrap_or(false) || v) });
        r
    }
    fn befehl(&self, verbinden: bool, log: Option<&mut String>) -> Antwort {
        let mut l = log;
        let mut ok = Antwort::Abgelehnt;
        let Ok(en) = geraete::aufzaehler() else { return ok };
        for (id, n, _) in filter(l.as_deref_mut()) {
            unsafe {
                let Ok(ks) = en.GetDevice(&HSTRING::from(id)).and_then(|d| d.Activate::<IKsControl>(CLSCTX_ALL, None)) else { continue };
                let mut p = KSIDENTIFIER::default();
                p.Anonymous.Anonymous = KSIDENTIFIER_0_0 { Set: KSPROPSETID_BT_AUDIO, Id: if verbinden { VERBINDEN } else { TRENNEN }, Flags: 1 };
                let mut z = 0;
                let r = ks.KsProperty(&p, size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut z);
                if let Some(l) = l.as_deref_mut() { let _ = write!(l, "  {} {}: 0x{:08X}\r\n", if verbinden { "Verbinden" } else { "Trennen" }, ohne_besitzer(&n), r.as_ref().err().map_or(0, |e| e.code().0)); }
                if r.is_ok() { ok = Antwort::Angenommen }
            }
        }
        ok
    }
    fn dienst_an(&self, log: &mut String) -> Antwort {
        let mut ok = Antwort::Abgelehnt;
        let senke = GUID::from_u128(0x0000110B_0000_1000_8000_00805F9B34FB);
        je_airpods(|i| if !i.fConnected.as_bool() { let r = unsafe { BluetoothSetServiceState(None, i, &senke, BLUETOOTH_SERVICE_ENABLE) }; let _ = write!(log, "  Dienst einschalten {}: {r}\r\n", ohne_besitzer(&name(i))); if r == 0 { ok = Antwort::Angenommen } });
        ok
    }
    fn ton_da(&self) -> bool { geraete::aufzaehler().is_ok_and(|en| geraete::liste(&en, eRender, DEVICE_STATE_ACTIVE).iter().any(|g| g.ist_airpods())) }
    fn jetzt(&self) -> Duration { self.0.elapsed() }
    fn warten(&self, d: Duration) { sleep(d) }
}

pub fn verbinden() -> bool { let (ok, l) = verbinden_mit(&Echt::neu()); protokollieren(&l); ok }
pub fn trennen() -> bool { let (ok, l) = trennen_mit(&Echt::neu()); protokollieren(&l); ok }
