//! Tonsitzungen von Windows fuer das Absenken. Neue Sitzungen und Geraete meldet Windows, beendete findet ein Blick alle 5 s.

use crate::{absenken::*, einstellungen::TESTFASSUNG, geraete};
use std::{fs, path::PathBuf, sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc, Mutex}, thread::{self, JoinHandle}, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, Media::Audio::{Endpoints::IAudioMeterInformation, *}, System::{Com::*, Threading::*}}};

const KONTEXT: GUID = GUID::from_u128(0x6B1E4C21_8C2F_4A57_9A0E_4B7D2B4A1D11);

pub struct EchteSitzung { schluessel: String, kennung: String, pub prozess: String, pub pid: u32, sprache: bool, system: bool, steuerung: IAudioSessionControl2, laut: Option<ISimpleAudioVolume>, spitze: Option<IAudioMeterInformation> }

impl Sitzung for EchteSitzung {
    fn schluessel(&self) -> &str { &self.schluessel }
    fn kennung(&self) -> &str { &self.kennung }
    fn prozess(&self) -> &str { &self.prozess }
    fn sprache(&self) -> bool { self.sprache }
    fn system(&self) -> bool { self.system }
    fn spitze(&self) -> Option<f32> { unsafe { self.spitze.as_ref()?.GetPeakValue().ok() } }
    fn lautstaerke(&self) -> Option<f32> { unsafe { self.laut.as_ref()?.GetMasterVolume().ok() } }
    fn setzen(&self, v: f32) { unsafe { if let Some(l) = &self.laut { let _ = l.SetMasterVolume(v, &KONTEXT); } } }
}

#[implement(IAudioSessionNotification)]
struct Neue(Arc<AtomicBool>);
impl IAudioSessionNotification_Impl for Neue_Impl { #[allow(non_snake_case)] fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> { self.0.store(true, SeqCst); Ok(()) } }

struct Tongeraet { id: String, komm: bool, verwalter: IAudioSessionManager2, meldung: IAudioSessionNotification, neu: Arc<AtomicBool>, gesucht: Option<Instant>, sitzungen: Vec<EchteSitzung> }
impl Drop for Tongeraet { fn drop(&mut self) { unsafe { let _ = self.verwalter.UnregisterSessionNotification(&self.meldung); } } }

unsafe fn text(p: Result<PWSTR>) -> Option<String> { let p = p.ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s }

pub fn prozessname(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        if r.is_err() { return String::new() }
        let voll = String::from_utf16_lossy(&b[..n as usize]);
        let datei = voll.rsplit('\\').next().unwrap_or("");
        datei.strip_suffix(".exe").or(datei.strip_suffix(".EXE")).unwrap_or(datei).into()
    }
}

impl Tongeraet {
    /// Liest die Sitzungen neu; gibt die Schluessel der verschwundenen zurueck.
    fn suchen(&mut self) -> Vec<String> {
        self.gesucht = Some(Instant::now());
        let mut da: Vec<String> = vec![];
        unsafe {
            let Ok(liste) = self.verwalter.GetSessionEnumerator() else { return vec![] };
            for i in 0..liste.GetCount().unwrap_or(0) {
                let Ok(c) = liste.GetSession(i).and_then(|c| c.cast::<IAudioSessionControl2>()) else { continue };
                if !c.GetState().is_ok_and(|s| s != AudioSessionStateExpired) { continue }
                let Some(schluessel) = text(c.GetSessionInstanceIdentifier()) else { continue };
                da.push(schluessel.clone());
                if self.sitzungen.iter().any(|s| s.schluessel == schluessel) { continue }
                let pid = c.GetProcessId().unwrap_or(0);
                let (prozess, mut system) = (prozessname(pid), c.IsSystemSoundsSession() == S_OK);
                let probe = TESTFASSUNG && prozess == "kp-sprache";
                // Die Testfassung fasst nur die eigenen Probetoene an, nie den Ton des Nutzers.
                system |= TESTFASSUNG && !prozess.starts_with("kp-") && !ist_sprech_app(&prozess);
                self.sitzungen.push(EchteSitzung { schluessel, kennung: text(c.GetSessionIdentifier()).unwrap_or_default(), sprache: !system && (self.komm && !TESTFASSUNG || probe || ist_sprech_app(&prozess)), prozess, pid, system, laut: c.cast().ok(), spitze: c.cast().ok(), steuerung: c });
            }
        }
        let weg = self.sitzungen.iter().filter(|s| !da.contains(&s.schluessel)).map(|s| s.schluessel.clone()).collect();
        self.sitzungen.retain(|s| da.contains(&s.schluessel));
        weg
    }
}

#[derive(Default)]
struct Wunsch { betrag: f64 }

/// Der laufende Dienst. Beim Beenden stellt er alles zurueck.
pub struct Absenkdienst { wunsch: Arc<Mutex<Wunsch>>, sprecher: Arc<Mutex<Option<String>>>, laeuft: Arc<AtomicBool>, thread: Mutex<Option<JoinHandle<()>>> }

impl Absenkdienst {
    /// `probelauf`: beobachtet alles, setzt aber nie eine Lautstaerke (Messungen neben der laufenden App).
    pub fn starten(betrag: f64, datei: PathBuf, probelauf: bool) -> Self {
        let d = Self { wunsch: Arc::new(Mutex::new(Wunsch { betrag })), sprecher: Arc::default(), laeuft: Arc::new(AtomicBool::new(true)), thread: Mutex::new(None) };
        let (w, s, l) = (d.wunsch.clone(), d.sprecher.clone(), d.laeuft.clone());
        *d.thread.lock().unwrap() = thread::Builder::new().name("Absenken".into()).stack_size(256 * 1024).spawn(move || { geraete::com(); dienst(&w, &s, &l, datei, probelauf) }).ok();
        d
    }
    pub fn betrag(&self) -> f64 { self.wunsch.lock().unwrap().betrag }
    pub fn setze_betrag(&self, v: f64) { self.wunsch.lock().unwrap().betrag = v.clamp(-40.0, 0.0) }
    pub fn sprecher(&self) -> Option<String> { self.sprecher.lock().unwrap().clone() }
    /// Haelt an und wartet, bis jede Lautstaerke zurueckgestellt ist.
    pub fn beenden(&self) { self.laeuft.store(false, SeqCst); let t = self.thread.lock().unwrap().take(); if let Some(t) = t { t.thread().unpark(); let _ = t.join(); } }
}
impl Drop for Absenkdienst { fn drop(&mut self) { self.beenden() } }

fn sichern(a: &mut Absenker, datei: &PathBuf) {
    if !std::mem::take(&mut a.geaendert) { return }
    if a.ruht() { let _ = fs::remove_file(datei); return }
    if let Some(d) = datei.parent() { let _ = fs::create_dir_all(d); }
    let _ = fs::write(datei, a.als_text());
}

/// Sitzung, deren Lautstaerke nur gelesen wird.
struct NurLesen<'a>(&'a EchteSitzung);
impl Sitzung for NurLesen<'_> {
    fn schluessel(&self) -> &str { self.0.schluessel() } fn kennung(&self) -> &str { self.0.kennung() } fn prozess(&self) -> &str { "huesync" }
    fn sprache(&self) -> bool { self.0.sprache } fn system(&self) -> bool { self.0.system } fn spitze(&self) -> Option<f32> { self.0.spitze() } fn lautstaerke(&self) -> Option<f32> { self.0.lautstaerke() } fn setzen(&self, _: f32) {}
}

fn dienst(wunsch: &Mutex<Wunsch>, sprecher: &Mutex<Option<String>>, laeuft: &AtomicBool, datei: PathBuf, probelauf: bool) {
    let Ok(en) = geraete::aufzaehler() else { return };
    let mut a = Absenker::default();
    if let Ok(t) = fs::read_to_string(&datei) { a.aus_text(&t) }
    let mut geraete: Vec<Tongeraet> = vec![];
    let (mut gesehen, mut gelesen) = (0u64, Instant::now());
    let start = Instant::now();
    while laeuft.load(SeqCst) {
        let betrag = wunsch.lock().unwrap().betrag;
        if betrag >= 0.0 && a.ruht() { *sprecher.lock().unwrap() = None; thread::park_timeout(Duration::from_millis(500)); continue }
        if gesehen != geraete::stand() || gelesen.elapsed() > Duration::from_secs(60) {
            gesehen = geraete::stand(); gelesen = Instant::now();
            folgen(&en, &mut geraete, &mut a);
        }
        for g in geraete.iter_mut() {
            if g.neu.swap(false, SeqCst) || g.gesucht.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
                for w in g.suchen() { a.weg(&w) }
                if !probelauf { a.nachholen(&g.sitzungen.iter().map(|s| s as &dyn Sitzung).collect::<Vec<_>>()) }
            }
        }
        let echte = || geraete.iter().flat_map(|g| g.sitzungen.iter());
        if probelauf {
            let nur: Vec<_> = echte().map(NurLesen).collect();
            a.schritt(start.elapsed().as_secs_f64(), betrag, &nur.iter().map(|s| s as &dyn Sitzung).collect::<Vec<_>>());
        } else {
            let alle: Vec<&dyn Sitzung> = echte().map(|s| s as &dyn Sitzung).collect();
            // Vor der ersten Aenderung muss der alte Wert auf der Platte stehen.
            a.vormerken(start.elapsed().as_secs_f64(), betrag, &alle);
            sichern(&mut a, &datei);
            a.schritt(start.elapsed().as_secs_f64(), betrag, &alle);
            sichern(&mut a, &datei);
        }
        sprecher.lock().unwrap().clone_from(&a.sprecher);
        let redet_wer = echte().any(|s| s.sprache);
        thread::park_timeout(Duration::from_millis(if !a.gesenkt.is_empty() || a.spricht() { 40 } else if redet_wer { 100 } else { 250 }));
    }
    let alle: Vec<&dyn Sitzung> = geraete.iter().flat_map(|g| g.sitzungen.iter()).map(|s| s as &dyn Sitzung).collect();
    if !probelauf { a.zurueck(&alle); a.geaendert = true; sichern(&mut a, &datei) }
}

fn folgen(en: &IMMDeviceEnumerator, geraete: &mut Vec<Tongeraet>, a: &mut Absenker) {
    let (haupt, komm) = (geraete::standard(en, eRender, eConsole), geraete::standard(en, eRender, eCommunications));
    let da: Vec<(String, IMMDevice)> = unsafe { en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).map(|c| (0..c.GetCount().unwrap_or(0)).filter_map(|i| c.Item(i).ok()).map(|d| (geraete::id_von(&d), d)).collect()).unwrap_or_default() };
    let ist_komm = |id: &str| komm.as_deref() == Some(id) && komm != haupt;
    // Weg oder andere Rolle: erst zuruecksetzen, dann loslassen.
    geraete.retain(|g| {
        let bleibt = da.iter().any(|(id, _)| *id == g.id) && g.komm == ist_komm(&g.id);
        if !bleibt { for s in &g.sitzungen { if let Some(x) = a.gesenkt.remove(&s.schluessel) { s.setzen(x.original); a.geaendert = true } } }
        bleibt
    });
    for (id, d) in da {
        if geraete.iter().any(|g| g.id == id) { continue }
        unsafe {
            let Ok(verwalter) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let neu = Arc::new(AtomicBool::new(true));
            let meldung: IAudioSessionNotification = Neue(neu.clone()).into();
            let _ = verwalter.RegisterSessionNotification(&meldung);
            geraete.push(Tongeraet { komm: ist_komm(&id), id, verwalter, meldung, neu, gesucht: None, sitzungen: vec![] });
        }
    }
}

/// Alle Sitzungen auf allen Ausgabegeraeten (Pruefschalter "liste").
pub fn liste() -> String {
    let Ok(en) = geraete::aufzaehler() else { return String::new() };
    let mut t = String::new();
    for g in geraete::liste(&en, eRender, DEVICE_STATE_ACTIVE) {
        let mut v = vec![];
        folgen(&en, &mut v, &mut Absenker::default());
        let Some(x) = v.iter_mut().find(|x| x.id == g.id) else { continue };
        x.suchen();
        for s in &x.sitzungen { let zustand = unsafe { s.steuerung.GetState().map(|z| z.0).unwrap_or(-1) }; t += &format!("{:<46} {:<28} pid {:<7} Lautstärke {:.3}  Spitze {:.3}  Zustand {zustand}\r\n", g.name, if s.system { "(Systemsounds)" } else { &s.prozess }, s.pid, s.lautstaerke().unwrap_or(-1.0), s.spitze().unwrap_or(-1.0)) }
    }
    t
}

/// Ton einer einzelnen App ueber alle Geraete. Haelt die Sitzungen offen und liest nur bei Meldungen neu.
#[derive(Default)]
pub struct Blick { geraete: Vec<Tongeraet>, gesehen: u64 }
#[derive(Default)]
pub struct AppTon { pub schluessel: Vec<String>, pub lautstaerke: Option<f32>, pub spitze: f32 }

impl Blick {
    pub fn loslassen(&mut self) { self.geraete.clear(); self.gesehen = 0 }
    pub fn app(&mut self, pid: u32) -> AppTon {
        let mut r = AppTon::default();
        if self.gesehen != geraete::stand() {
            if let Ok(en) = geraete::aufzaehler() { self.gesehen = geraete::stand(); folgen(&en, &mut self.geraete, &mut Absenker::default()) }
        }
        for g in self.geraete.iter_mut() {
            if g.neu.swap(false, SeqCst) || g.gesucht.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) { g.suchen(); }
        }
        for s in self.geraete.iter().flat_map(|g| g.sitzungen.iter()).filter(|s| s.pid == pid) {
            r.schluessel.push(s.schluessel.clone());
            let aktiv = unsafe { s.steuerung.GetState().is_ok_and(|z| z == AudioSessionStateActive) };
            if r.lautstaerke.is_none() || aktiv { if let Some(v) = s.lautstaerke() { r.lautstaerke = Some(v) } }
            r.spitze = r.spitze.max(s.spitze().unwrap_or(0.0));
        }
        r
    }
}
