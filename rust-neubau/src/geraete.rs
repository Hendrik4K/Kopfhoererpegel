//! Tongeraete. Das Original fragt alle 2 bis 3 Sekunden saemtliche Geraete mit Namen neu ab (der groesste Teil seines
//! Verbrauchs). Hier meldet Windows Aenderungen, erst dann wird neu gelesen; zur Sicherheit zusaetzlich einmal je Minute.

use std::sync::{atomic::{AtomicU64, Ordering::SeqCst}, OnceLock};
use windows::{core::*, Win32::{Devices::FunctionDiscovery::*, Foundation::PROPERTYKEY, Media::Audio::*, System::Com::*}};

static STAND: AtomicU64 = AtomicU64::new(1);

/// Zaehler, der bei jeder Aenderung an den Geraeten steigt.
pub fn stand() -> u64 { STAND.load(SeqCst) }

#[implement(IMMNotificationClient)]
struct Meldung;

#[allow(non_snake_case)]
impl IMMNotificationClient_Impl for Meldung_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> { STAND.fetch_add(1, SeqCst); Ok(()) }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> { STAND.fetch_add(1, SeqCst); Ok(()) }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> { STAND.fetch_add(1, SeqCst); Ok(()) }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> { STAND.fetch_add(1, SeqCst); Ok(()) }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        // Umbenannt (z. B. AirPods neu gekoppelt). Andere Eigenschaften aendern sich staendig und sind egal.
        if *key == PKEY_Device_FriendlyName || *key == PKEY_DeviceInterface_FriendlyName { STAND.fetch_add(1, SeqCst); }
        Ok(())
    }
}

/// COM fuer diesen Thread (MTA), so lange er lebt.
pub fn com() { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } }

struct Halter(#[allow(dead_code)] IMMDeviceEnumerator, #[allow(dead_code)] IMMNotificationClient);
// Beide Objekte sind freigebunden (MTA) und werden nur festgehalten.
unsafe impl Send for Halter {}
unsafe impl Sync for Halter {}

pub fn aufzaehler() -> Result<IMMDeviceEnumerator> {
    static ANGEMELDET: OnceLock<Option<Halter>> = OnceLock::new();
    ANGEMELDET.get_or_init(|| unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let m: IMMNotificationClient = Meldung.into();
        en.RegisterEndpointNotificationCallback(&m).ok()?;
        Some(Halter(en, m))
    });
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

#[derive(Clone)]
pub struct Geraet { pub id: String, pub name: String, pub schnittstelle: String, pub zustand: u32, pub geraet: IMMDevice }

impl Geraet {
    fn voll(&self) -> String { format!("{} {}", self.name, self.schnittstelle).to_lowercase() }
    /// Nur das Stereo-Ende. Das Freisprech-Ende bleibt zu: es koennte die AirPods in den Telefonmodus ziehen.
    pub fn ist_airpods(&self) -> bool { let v = self.voll(); v.contains(gesucht()) && !v.contains("hands-free") }
    pub fn enthaelt(&self, teil: &str) -> bool { self.voll().contains(&teil.to_lowercase()) }
    pub fn kurz(&self) -> String { kurzname(if self.schnittstelle.is_empty() { &self.name } else { &self.schnittstelle }) }
}

/// "airpods"; fuer Tests ohne Kopfhoerer ein anderes Geraet (KP_OHREN).
fn gesucht() -> &'static str {
    static N: OnceLock<String> = OnceLock::new();
    N.get_or_init(|| std::env::var("KP_OHREN").map(|s| s.to_lowercase()).unwrap_or("airpods".into()))
}

/// "AirPods Pro 3 von Max - Find My" -> "AirPods Pro 3"
pub fn kurzname(name: &str) -> String {
    let mut n = name;
    for schnitt in [" von ", " - ", " ("] { if let Some(i) = n.find(schnitt) { if i > 0 { n = &n[..i] } } }
    n.trim().to_string()
}

unsafe fn text(g: &IMMDevice, key: &PROPERTYKEY) -> String {
    let Ok(st) = g.OpenPropertyStore(STGM_READ) else { return String::new() };
    let Ok(v) = st.GetValue(key) else { return String::new() };
    if v.vt() == windows::Win32::System::Variant::VT_LPWSTR { v.to_string() } else { String::new() }
}

pub fn id_von(g: &IMMDevice) -> String {
    unsafe { g.GetId().map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }).unwrap_or_default() }
}

pub fn liste(en: &IMMDeviceEnumerator, fluss: EDataFlow, maske: DEVICE_STATE) -> Vec<Geraet> {
    unsafe {
        let Ok(c) = en.EnumAudioEndpoints(fluss, maske) else { return vec![] };
        (0..c.GetCount().unwrap_or(0)).filter_map(|i| {
            let g = c.Item(i).ok()?;
            Some(Geraet { id: id_von(&g), name: text(&g, &PKEY_Device_FriendlyName), schnittstelle: text(&g, &PKEY_DeviceInterface_FriendlyName), zustand: g.GetState().map(|s| s.0).unwrap_or(0), geraet: g })
        }).collect()
    }
}

pub fn standard(en: &IMMDeviceEnumerator, fluss: EDataFlow, rolle: ERole) -> Option<String> {
    unsafe { en.GetDefaultAudioEndpoint(fluss, rolle).ok().map(|g| id_von(&g)) }
}

const ALLGEMEIN: [&str; 9] = ["mikrofon", "microphone", "mikrofonarray", "microphone array", "headset", "line", "line in", "eingang", "input"];

/// "Mikrofon (Wave 3 Mic)" -> "Wave 3 Mic", "Wave 3 Mic (Elgato Wave:3)" -> "Wave 3 Mic"
pub fn kurz_mikro(name: &str) -> &str {
    let Some(auf) = name.find(" (") else { return name };
    if !name.ends_with(')') { return name }
    let (aussen, innen) = (&name[..auf], &name[auf + 2..name.len() - 1]);
    if ALLGEMEIN.contains(&aussen.to_lowercase().as_str()) { innen } else { aussen }
}
