//! Messschleife (Meter.cs): schneidet mit, was Windows an die AirPods schickt, oder misst ohne AirPods den Raum.
//! Auf den Kopfhoerern selbst wird nichts geoeffnet.

use crate::{geraete::{self, Geraet}, pegel::{Mittelung, Probe, BLOCK_MS}};
use std::{collections::VecDeque, sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc, Mutex}, thread, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::HANDLE, Media::Audio::{Endpoints::IAudioEndpointVolume, *}, System::{Com::*, Threading::*, WindowsProgramming::QueryProcessCycleTime}}};

#[derive(Clone, Debug)]
pub struct Messwert {
    pub verbunden: bool, pub geraet: String, pub pegel: f64, pub schnell: f64, pub lautstaerke: f64, pub stumm: bool,
    pub verlauf: Arc<Vec<f64>>, pub raum: bool, pub roh: f64, pub roh_kalibrierung: f64,
}

impl Default for Messwert {
    fn default() -> Self {
        Self { verbunden: false, geraet: String::new(), pegel: f64::NAN, schnell: f64::NAN, lautstaerke: 0.0, stumm: false, verlauf: Arc::default(), raum: false, roh: f64::NAN, roh_kalibrierung: 0.0 }
    }
}

#[derive(Clone, Debug)]
pub struct Vorgabe { pub kalibrierung: f64, pub raum: Option<String>, pub raum_kalibrierung: f64 }

pub struct Messer { pub vorgabe: Arc<Mutex<Vorgabe>>, wert: Arc<Mutex<Messwert>>, laeuft: Arc<AtomicBool> }

impl Messer {
    pub fn starten(v: Vorgabe) -> Self {
        let m = Self { vorgabe: Arc::new(Mutex::new(v)), wert: Arc::default(), laeuft: Arc::new(AtomicBool::new(true)) };
        let (v, w, l) = (m.vorgabe.clone(), m.wert.clone(), m.laeuft.clone());
        thread::Builder::new().name("Messung".into()).stack_size(256 * 1024).spawn(move || { geraete::com(); schleife(&v, &w, &l) }).ok();
        m
    }
    pub fn wert(&self) -> Messwert { self.wert.lock().unwrap().clone() }
}

impl Drop for Messer { fn drop(&mut self) { self.laeuft.store(false, SeqCst) } }

struct Mitschnitt { id: String, name: String, client: IAudioClient, daten: IAudioCaptureClient, laut: IAudioEndpointVolume, mitte: Mittelung, art: Probe, schritt: usize, loopback: bool, prozent: f64, stumm: bool }

impl Mitschnitt {
    fn neu(g: &Geraet, name: String, loopback: bool) -> Result<Self> {
        unsafe {
            let client: IAudioClient = g.geraet.Activate(CLSCTX_ALL, None)?;
            let fmt = client.GetMixFormat()?;
            let f = *fmt;
            let float = f.wFormatTag == 3 || (f.wFormatTag == 0xFFFE && std::ptr::read_unaligned(std::ptr::addr_of!((*(fmt as *const WAVEFORMATEXTENSIBLE)).SubFormat)) == GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71));
            let r = client.Initialize(AUDCLNT_SHAREMODE_SHARED, if loopback { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 }, 2_000_000, 0, fmt, None);
            CoTaskMemFree(Some(fmt as _));
            r?;
            let daten: IAudioCaptureClient = client.GetService()?;
            let laut: IAudioEndpointVolume = g.geraet.Activate(CLSCTX_ALL, None)?;
            client.Start()?;
            let art = match (float, f.wBitsPerSample) { (true, _) => Probe::F32, (_, 16) => Probe::I16, (_, 24) => Probe::I24, _ => Probe::I32 };
            let (kanaele, rate, schritt) = (f.nChannels as usize, f.nSamplesPerSec, f.nBlockAlign as usize);
            Ok(Self { id: g.id.clone(), name, client, daten, laut, mitte: Mittelung::neu(kanaele, rate), art, schritt, loopback, prozent: 0.0, stumm: false })
        }
    }

    /// Liest alle wartenden Pakete. false = das Geraet ist weg.
    fn leeren(&mut self) -> bool {
        unsafe {
            loop {
                match self.daten.GetNextPacketSize() { Err(_) => return false, Ok(0) => return true, Ok(_) => {} }
                let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                if self.daten.GetBuffer(&mut p, &mut n, &mut flags, None, None).is_err() { return false }
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 && !p.is_null() {
                    let bytes = n as usize * self.schritt;
                    if self.art == Probe::F32 { self.mitte.f32(std::slice::from_raw_parts(p as *const f32, bytes / 4)) }
                    else { self.mitte.roh(std::slice::from_raw_parts(p, bytes), self.art, self.schritt) }
                }
                let _ = self.daten.ReleaseBuffer(n);
            }
        }
    }

    fn takt(&mut self, kalibrierung: f64) -> f64 {
        let (mut db, mut skala) = (0.0f32, 1.0f32);
        self.stumm = false;
        unsafe {
            if let Ok(v) = self.laut.GetMasterVolumeLevel() { db = v }
            if let Ok(v) = self.laut.GetMasterVolumeLevelScalar() { skala = v }
            if let Ok(v) = self.laut.GetMute() { self.stumm = v.as_bool() }
        }
        self.prozent = (skala as f64 * 100.0).round_ties_even();
        self.mitte.takt(kalibrierung, if self.loopback { db as f64 } else { 0.0 }, self.stumm)
    }
}

impl Drop for Mitschnitt { fn drop(&mut self) { unsafe { let _ = self.client.Stop(); } } }

fn schleife(vorgabe: &Mutex<Vorgabe>, ziel: &Mutex<Messwert>, laeuft: &AtomicBool) {
    let Ok(en) = geraete::aufzaehler() else { return };
    let mut ohren: Vec<Mitschnitt> = vec![];
    let mut raum: Option<(String, Mitschnitt)> = None;
    let (mut gesehen, mut gelesen, mut raum_fuer) = (0u64, Instant::now(), None::<String>);
    let mut verlauf: VecDeque<f64> = VecDeque::with_capacity(61);
    let mut kopie: Arc<Vec<f64>> = Arc::default();
    let (mut summe, mut bloecke) = (0.0, 0);
    let mut naechster = Instant::now();
    let mut nochmal: Option<Instant> = None;

    while laeuft.load(SeqCst) {
        let v = vorgabe.lock().unwrap().clone();
        let stand = geraete::stand();
        if gesehen != stand || raum_fuer != v.raum || gelesen.elapsed() > Duration::from_secs(60) || nochmal.is_some_and(|t| Instant::now() >= t) {
            gesehen = stand; gelesen = Instant::now(); raum_fuer = v.raum.clone(); nochmal = None;
            let da: Vec<Geraet> = geraete::liste(&en, eRender, DEVICE_STATE_ACTIVE).into_iter().filter(Geraet::ist_airpods).collect();
            ohren.retain(|m| da.iter().any(|g| g.id == m.id));
            for g in &da {
                if ohren.iter().any(|m| m.id == g.id) { continue }
                // Gerade verbundene AirPods sind manchmal noch nicht so weit: gleich noch einmal.
                match Mitschnitt::neu(g, g.kurz(), true) { Ok(m) => ohren.push(m), Err(_) => nochmal = Some(Instant::now() + Duration::from_secs(2)) }
            }
            if raum.as_ref().is_some_and(|(f, _)| Some(f) != v.raum.as_ref()) || !ohren.is_empty() { raum = None }
            if let (true, None, Some(name)) = (ohren.is_empty(), &raum, &v.raum) {
                if let Some(g) = geraete::liste(&en, eCapture, DEVICE_STATE_ACTIVE).iter().find(|g| g.enthaelt(name)) {
                    match Mitschnitt::neu(g, "Raum".into(), false) { Ok(m) => raum = Some((name.clone(), m)), Err(_) => nochmal = Some(Instant::now() + Duration::from_secs(2)) }
                }
            }
        }

        let vorher = (ohren.len(), raum.is_some());
        ohren.retain_mut(Mitschnitt::leeren);
        if raum.as_mut().is_some_and(|(_, m)| !m.leeren()) { raum = None }
        if vorher != (ohren.len(), raum.is_some()) { nochmal = Some(Instant::now() + Duration::from_secs(2)) }

        let jetzt = Instant::now();
        if jetzt >= naechster {
            naechster += Duration::from_millis(BLOCK_MS);
            if naechster < jetzt { naechster = jetzt + Duration::from_millis(BLOCK_MS) }
            let mut r = Messwert { verbunden: !ohren.is_empty() || raum.is_some(), raum: ohren.is_empty() && raum.is_some(), ..Default::default() };
            let mut best = f64::NEG_INFINITY;
            let mut lautester: Option<&Mitschnitt> = None;
            for m in ohren.iter_mut() { let db = m.takt(v.kalibrierung); if lautester.is_none() || db > best { best = db; lautester = Some(m) } }
            if let (true, Some((_, m))) = (r.raum, raum.as_mut()) { r.roh_kalibrierung = v.raum_kalibrierung; best = m.takt(v.raum_kalibrierung); lautester = Some(m) }
            if let Some(m) = lautester {
                r.geraet = m.name.clone(); r.lautstaerke = m.prozent; r.stumm = m.stumm; r.roh = best;
                if best > 20.0 { r.pegel = best }
                if m.mitte.schnell > 20.0 { r.schnell = m.mitte.schnell }
            }
            if !r.pegel.is_nan() { summe += 10f64.powf(r.pegel / 10.0) }
            bloecke += 1;
            if bloecke == 8 {
                verlauf.push_back(if summe > 0.0 { 10.0 * (summe / 8.0).log10() } else { f64::NAN });
                while verlauf.len() > 60 { verlauf.pop_front(); }
                kopie = Arc::new(verlauf.iter().copied().collect());
                (summe, bloecke) = (0.0, 0);
            }
            r.verlauf = kopie.clone();
            *ziel.lock().unwrap() = r;
        }
        // Der Puffer fasst 200 ms, einmal je Block leeren genuegt (das Original weckt alle 40 ms).
        thread::sleep(naechster.saturating_duration_since(Instant::now()).clamp(Duration::from_millis(1), Duration::from_millis(BLOCK_MS)));
    }
}

/// Rechenzeit dieses Prozesses in Takten, fuer den Vergleich mit dem Original.
pub fn takte() -> u64 { let mut c = 0; unsafe { let _ = QueryProcessCycleTime(HANDLE(GetCurrentProcess().0), &mut c); } c }
