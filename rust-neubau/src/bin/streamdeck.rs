//! Stream-Deck-Plugin (Plugin.cs). Start durch Stream Deck: -port N -pluginUUID X -registerEvent registerPlugin -info {...}
#![windows_subsystem = "windows"]
use base64::Engine;
use kopfhoererpegel::{einstellungen::{self, Einstellungen}, kachel::{self, Ansicht, Zustand}, messung::*};
use serde_json::{json, Value};
use std::{collections::HashMap, io::{self, Read, Write}, net::TcpStream, sync::{Arc, Mutex}, thread, time::{Duration, SystemTime}};
use tungstenite::{protocol::Role, Message, WebSocket};

struct Taste { ansicht: Ansicht, zuletzt: String }
#[derive(Default)]
struct Lage { tasten: HashMap<String, Taste>, messer: Option<Messer>, datei: Option<SystemTime> }

/// Lesen und Schreiben in getrennten Threads auf derselben Verbindung; jeder Rahmen geht am Stueck hinaus.
struct Leitung { s: TcpStream, sperre: Arc<Mutex<()>> }
impl Read for Leitung { fn read(&mut self, b: &mut [u8]) -> io::Result<usize> { self.s.read(b) } }
impl Write for Leitung {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> { let _g = self.sperre.lock().unwrap(); self.s.write_all(b)?; Ok(b.len()) }
    fn flush(&mut self) -> io::Result<()> { self.s.flush() }
}
type Netz = Arc<Mutex<WebSocket<Leitung>>>;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() > 1 && a[0] == "--render" { let _ = kachel::testbilder(a[1].as_ref()); return }
    if let Err(e) = lauf(&a) { protokoll(&e.to_string()); }
}

fn lauf(a: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let arg = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned();
    let (Some(port), Some(uuid), Some(anmelden)) = (arg("-port"), arg("-pluginUUID"), arg("-registerEvent")) else { std::process::exit(1) };
    let info: Value = arg("-info").and_then(|i| serde_json::from_str(&i).ok()).unwrap_or_default();
    let deutsch = info["application"]["language"].as_str().unwrap_or("en").starts_with("de");

    let s = TcpStream::connect(format!("127.0.0.1:{port}"))?;
    s.set_nodelay(true)?;
    let (ws, _) = tungstenite::client(format!("ws://127.0.0.1:{port}/"), s).map_err(|e| e.to_string())?;
    let s = ws.into_inner();
    let sperre = Arc::new(Mutex::new(()));
    let hinaus: Netz = Arc::new(Mutex::new(WebSocket::from_raw_socket(Leitung { s: s.try_clone()?, sperre: sperre.clone() }, Role::Client, None)));
    let mut herein = WebSocket::from_raw_socket(Leitung { s, sperre }, Role::Client, None);
    senden(&hinaus, json!({ "event": anmelden, "uuid": uuid }))?;

    let lage = Arc::new(Mutex::new(Lage::default()));
    { let (l, h) = (lage.clone(), hinaus.clone()); thread::Builder::new().stack_size(512 * 1024).spawn(move || zeichnen(&l, &h, deutsch))?; }
    loop {
        match herein.read() {
            Ok(Message::Text(t)) => if let Ok(v) = serde_json::from_str::<Value>(&t) { behandeln(&v, &lage, &hinaus) },
            Ok(Message::Close(_)) => return Ok(()),
            Ok(_) => {}
            // Stream Deck beendet oder laedt neu: es startet das Plugin bei Bedarf wieder.
            Err(_) => return Ok(()),
        }
    }
}

fn senden(n: &Netz, v: Value) -> tungstenite::Result<()> { n.lock().unwrap().send(Message::text(v.to_string())) }

fn behandeln(v: &Value, lage: &Mutex<Lage>, hinaus: &Netz) {
    let (Some(ereignis), Some(ctx)) = (v["event"].as_str(), v["context"].as_str()) else { return };
    let mut l = lage.lock().unwrap();
    match ereignis {
        "willAppear" | "didReceiveSettings" => {
            let start = if v["action"].as_str().unwrap_or("").ends_with(".verlauf") { Ansicht::Verlauf } else { Ansicht::Pegel };
            let t = l.tasten.entry(ctx.into()).or_insert(Taste { ansicht: start, zuletzt: String::new() });
            if let Some(a) = v["payload"]["settings"]["ansicht"].as_str() { t.ansicht = if a == "verlauf" { Ansicht::Verlauf } else { Ansicht::Pegel } }
            t.zuletzt.clear();
            if l.messer.is_none() { l.datei = aenderung(); l.messer = Some(Messer::starten(vorgabe())) }
        }
        "willDisappear" => { l.tasten.remove(ctx); if l.tasten.is_empty() { l.messer = None } } // keine Taste sichtbar: nicht messen
        "keyDown" => if let Some(t) = l.tasten.get_mut(ctx) {
            t.ansicht = if t.ansicht == Ansicht::Verlauf { Ansicht::Pegel } else { Ansicht::Verlauf };
            t.zuletzt.clear();
            let n = if t.ansicht == Ansicht::Verlauf { "verlauf" } else { "pegel" };
            let _ = senden(hinaus, json!({ "event": "setSettings", "context": ctx, "payload": { "ansicht": n } }));
        },
        _ => {}
    }
}

fn vorgabe() -> Vorgabe { let e = Einstellungen::laden(&einstellungen::datei()); Vorgabe { kalibrierung: e.kalibrierung, raum: e.raum, raum_kalibrierung: e.raum_kalibrierung } }
fn aenderung() -> Option<SystemTime> { std::fs::metadata(einstellungen::datei()).and_then(|m| m.modified()).ok() }

/// 8 Bilder je Sekunde (so oft kommen neue Messwerte), gesendet wird nur, was sich geaendert hat.
fn zeichnen(lage: &Mutex<Lage>, hinaus: &Netz, deutsch: bool) {
    let (mut z, mut bild) = (Zustand::default(), 0u32);
    loop {
        thread::sleep(Duration::from_millis(125));
        let mut fertig: Vec<(String, String)> = vec![];
        {
            let mut l = lage.lock().unwrap();
            if l.messer.is_none() || l.tasten.is_empty() { drop(l); thread::sleep(Duration::from_millis(375)); continue }
            bild = bild.wrapping_add(1);
            if bild % 16 == 0 { let neu = aenderung(); if neu != l.datei { l.datei = neu; *l.messer.as_ref().unwrap().vorgabe.lock().unwrap() = vorgabe() } }
            z.neu(&l.messer.as_ref().unwrap().wert());
            z.blink = bild / 4 % 2 == 0;
            for a in [Ansicht::Pegel, Ansicht::Verlauf] {
                if !l.tasten.values().any(|t| t.ansicht == a) { continue }
                let k = z.kennung(a);
                let mut png = None;
                for (ctx, t) in l.tasten.iter_mut().filter(|(_, t)| t.ansicht == a && t.zuletzt != k) {
                    let b = png.get_or_insert_with(|| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(kachel::zeichnen(&z, a, deutsch, 144).png())));
                    fertig.push((ctx.clone(), b.clone()));
                    t.zuletzt.clone_from(&k);
                }
            }
        }
        for (ctx, b) in fertig { if let Err(e) = senden(hinaus, json!({ "event": "setImage", "context": ctx, "payload": { "image": b, "target": 0 } })) { protokoll(&e.to_string()); thread::sleep(Duration::from_secs(2)) } }
    }
}

fn protokoll(t: &str) {
    let d = einstellungen::ordner();
    let _ = std::fs::create_dir_all(&d);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("streamdeck.log")) { let _ = write!(f, "{t}\r\n\r\n"); }
}
