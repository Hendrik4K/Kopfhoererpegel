//! Setup-Kern (SetupCore.cs): Orte, Protokoll der Aenderungen, Pruefung am Anfang, die einzelnen Schritte.
//! Die Testfassung hat fuer alles eigene Orte (eigener Ordner, eigener Zweig in der Registrierung), damit sich der ganze
//! Ablauf echt durchspielen laesst, ohne die eingerichtete App zu beruehren.

use crate::{airpods, app, einstellungen::{self, Einstellungen, TESTFASSUNG}, geraete, prozesse, register, texte::t, version::{self, Version}};
use std::{fs, io, path::{Path, PathBuf}, process::Command, thread::sleep, time::{Duration, Instant, SystemTime}};
use windows::{core::*, Win32::{Foundation::*, Storage::FileSystem::*, System::{Com::*, Threading::*}, UI::Shell::*, UI::WindowsAndMessaging::SW_SHOWNORMAL}};

pub const REPO: &str = "Hendrik4K/Kopfhoererpegel";
pub const APPNAME: &str = if TESTFASSUNG { "Kopfhoererpegel-Rust-Test" } else { "Kopfhoererpegel" };
pub const ANZEIGENAME: &str = if TESTFASSUNG { "Kopfhörerpegel Rust-Test" } else { "Kopfhörerpegel" };
const PLUGIN: &str = "de.hendrik4k.kopfhoererpegel.sdPlugin";
static PLUGIN_PAKET: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/plugin.streamDeckPlugin"));

/// Alle Eintraege liegen unter HKCU; die Testfassung bekommt ihren eigenen Zweig.
fn zweig(p: &str) -> String { if TESTFASSUNG { format!(r"Software\Kopfhoererpegel-Rust-Test\{p}") } else { p.into() } }
fn run() -> String { zweig(register::RUN) }
fn eintrag() -> String { zweig(&format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{APPNAME}")) }

pub fn bekannt(id: &GUID) -> PathBuf {
    unsafe {
        let Ok(p) = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) else { return PathBuf::new() };
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s.into()
    }
}

pub fn installiert() -> PathBuf { einstellungen::programmordner().join(format!("{APPNAME}.exe")) }
pub fn ordner_kurz() -> String { if TESTFASSUNG { r"%LOCALAPPDATA%\Kopfhoererpegel-Rust-Test\programm".into() } else { r"%LOCALAPPDATA%\Programs\Kopfhoererpegel".into() } }
fn testort(n: &str) -> PathBuf { einstellungen::ordner().join(n) }
pub fn startmenue() -> PathBuf { if TESTFASSUNG { testort("Startmenue") } else { bekannt(&FOLDERID_Programs) }.join(format!("{ANZEIGENAME}.lnk")) }
pub fn desktop() -> PathBuf { if TESTFASSUNG { testort("Desktop") } else { bekannt(&FOLDERID_Desktop) }.join(format!("{ANZEIGENAME}.lnk")) }
fn elgato() -> PathBuf { if TESTFASSUNG { testort("StreamDeck") } else { PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Elgato\StreamDeck") } }
pub fn plugin_ordner() -> PathBuf { elgato().join("Plugins").join(PLUGIN) }
fn marke() -> PathBuf { einstellungen::ordner().join("tray-anzeigen.txt") }
pub fn selbst() -> PathBuf { std::env::current_exe().unwrap_or_default() }

pub fn gleicher_pfad(a: &Path, b: &Path) -> bool {
    let v = |p: &Path| std::path::absolute(p).map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
    !v(a).is_empty() && v(a) == v(b)
}
pub fn bin_installiert() -> bool { gleicher_pfad(&selbst(), &installiert()) }

/// Die Version einer exe aus ihren Dateieigenschaften.
pub fn dateiversion(p: &Path) -> Option<Version> {
    unsafe {
        let w = HSTRING::from(p);
        let n = GetFileVersionInfoSizeW(&w, None);
        if n == 0 { return None }
        let mut b = vec![0u8; n as usize];
        GetFileVersionInfoW(&w, None, n, b.as_mut_ptr() as _).ok()?;
        let (mut z, mut l) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(b.as_ptr() as _, w!("\\"), &mut z, &mut l).as_bool() || z.is_null() { return None }
        let f = &*(z as *const VS_FIXEDFILEINFO);
        Some([f.dwFileVersionMS >> 16, f.dwFileVersionMS & 0xFFFF, f.dwFileVersionLS >> 16, f.dwFileVersionLS & 0xFFFF])
    }
}

// ---- journal.log: jede Aenderung einmal (Art, Ort, alter Wert), damit "Entfernen" weiss, was es eingerichtet hat ----

pub mod journal {
    use super::*;
    fn datei() -> PathBuf { einstellungen::ordner().join("journal.log") }
    fn zeilen() -> Vec<String> { fs::read_to_string(datei()).unwrap_or_default().trim_start_matches('\u{feff}').lines().filter(|l| !l.is_empty()).map(String::from).collect() }
    fn schreiben(z: &[String]) -> io::Result<()> { fs::write(datei(), z.iter().map(|l| format!("{l}\r\n")).collect::<String>()) }

    pub fn dazu(felder: &[&str]) -> io::Result<()> {
        fs::create_dir_all(einstellungen::ordner())?;
        let neu = felder.iter().map(|f| f.replace('\t', " ")).collect::<Vec<_>>().join("\t");
        let alt = zeilen();
        // Doppelte Zeilen aelterer Fassungen fallen beim naechsten Schreiben weg, die Reihenfolge bleibt.
        let mut z: Vec<String> = vec![];
        for l in alt.iter().chain([&neu]) { if !z.contains(l) { z.push(l.clone()) } }
        if z != alt { schreiben(&z)? }
        Ok(())
    }
    pub fn lesen() -> Vec<Vec<String>> { zeilen().iter().map(|l| l.split('\t').map(String::from).collect()).collect() }
    pub fn hat(art: &str) -> bool { lesen().iter().any(|e| e[0] == art) }
    pub fn erste(art: &str, felder: usize) -> Option<Vec<String>> { lesen().into_iter().find(|e| e[0] == art && e.len() >= felder) }
    pub fn weg(art: &str) -> io::Result<()> {
        if !datei().is_file() { return Ok(()) }
        let alt = zeilen();
        let z: Vec<_> = alt.iter().filter(|l| l.split('\t').next() != Some(art)).cloned().collect();
        if z.len() != alt.len() { schreiben(&z)? }
        Ok(())
    }
    pub fn loeschen() { let _ = fs::remove_file(datei()); }
}

// ---- setup.log ----

static LOG_AUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn logdatei() -> PathBuf { einstellungen::ordner().join("setup.log") }

pub fn log(text: &str) {
    use io::Write;
    static EINMAL: std::sync::Once = std::sync::Once::new();
    // Nach "Einstellungen auch löschen" wuerde Schreiben den Ordner neu anlegen.
    if LOG_AUS.load(std::sync::atomic::Ordering::SeqCst) { return }
    let _ = fs::create_dir_all(einstellungen::ordner());
    EINMAL.call_once(|| airpods::saeubern(&logdatei())); // Zeilen aelterer Fassungen
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(logdatei()) { let _ = write!(f, "{}  {}\r\n", crate::zeit::jetzt(SystemTime::now()), airpods::neutral(text)); }
}

/// Nutzerordner und Nutzername unkenntlich, ohne auf Gross/klein zu achten.
pub fn ohne_namen(s: &str) -> String {
    let mut s = s.to_string();
    if let Some(p) = std::env::var("USERPROFILE").ok().filter(|p| !p.is_empty()) { s = s.replace(&p, "%USERPROFILE%") }
    if let Some(n) = std::env::var("USERNAME").ok().filter(|n| n.chars().count() > 2) { s = ersetzen(&s, &n, "<user>") }
    s
}
fn ersetzen(s: &str, suche: &str, neu: &str) -> String {
    let (z, q): (Vec<char>, Vec<char>) = (s.chars().collect(), suche.chars().collect());
    let gleich = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let (mut o, mut i) = (String::new(), 0);
    while i < z.len() {
        if z.len() - i >= q.len() && q.iter().enumerate().all(|(k, c)| gleich(z[i + k], *c)) { o += neu; i += q.len() } else { o.push(z[i]); i += 1 }
    }
    o
}

/// Die letzten Zeilen der Protokolle fuer "Problem melden", ohne Nutzer- und Geraetenamen.
pub fn log_ende(anzahl: usize) -> String {
    let mut o = String::new();
    for n in ["setup.log", "fehler.log", "verbinden.log"] {
        let Ok(b) = fs::read(einstellungen::ordner().join(n)) else { continue };
        let s = ohne_namen(&airpods::neutral(&String::from_utf8_lossy(&b))); // vor dem Kuerzen, sonst bliebe ein halber Name stehen
        let z: Vec<_> = s.lines().collect();
        o += &format!("--- {n}\n");
        for l in &z[z.len().saturating_sub(anzahl)..] { o += &if l.chars().count() > 300 { l.chars().take(300).collect::<String>() + " …" } else { l.to_string() }; o.push('\n') }
    }
    o
}

// ---- Pruefung: liest nur, aendert nichts ----

#[derive(Clone, Default, Debug)]
pub struct Pruefung {
    pub airpods: Option<String>, pub streamdeck: bool, pub plugin_da: Option<String>, pub plugin_neu: Option<String>,
    pub installiert: bool, pub version: Option<Version>, pub laeuft_aus: Option<String>, pub alter_autostart: bool,
    pub mikrofone: Vec<String>, pub raum: Option<String>,
}

pub fn version_im_manifest(json: &str) -> Option<String> { serde_json::from_str::<serde_json::Value>(json.trim_start_matches('\u{feff}')).ok()?["Version"].as_str().map(Into::into) }

pub fn plugin_version() -> Option<String> {
    let mut z = zip::ZipArchive::new(io::Cursor::new(PLUGIN_PAKET)).ok()?;
    let n = z.file_names().find(|n| n.ends_with("/manifest.json"))?.to_string();
    let mut s = String::new();
    io::Read::read_to_string(&mut z.by_name(&n).ok()?, &mut s).ok()?;
    version_im_manifest(&s)
}

impl Pruefung {
    pub fn plugin_aktuell(&self) -> bool { let v = |s: &Option<String>| s.as_deref().and_then(version::lesen); matches!((v(&self.plugin_da), v(&self.plugin_neu)), (Some(a), Some(b)) if a >= b) }

    pub fn machen() -> Self {
        geraete::com();
        let e = Einstellungen::laden(&einstellungen::datei());
        let mut c = Self { raum: e.raum.clone(), plugin_neu: plugin_version(), installiert: eingerichtet(), ..Default::default() };
        (c.airpods, c.mikrofone) = app::airpods_und_mikrofone();
        c.streamdeck = elgato().is_dir() || !TESTFASSUNG && bekannt(&FOLDERID_ProgramFiles).join(r"Elgato\StreamDeck\StreamDeck.exe").is_file();
        if let Ok(m) = fs::read_to_string(plugin_ordner().join("manifest.json")) { c.plugin_da = Some(version_im_manifest(&m).unwrap_or("?".into())) }
        if c.installiert { c.version = dateiversion(&installiert()) }
        c.laeuft_aus = andere().first().map(|p| p.1.to_string_lossy().into_owned());
        c.alter_autostart = register::lesen(&run(), APPNAME).is_some_and(|v| !zeigt_auf_installierte(&v));
        c
    }
}

/// Nach dem Entfernen bleibt die Programmdatei liegen; eingerichtet ist die App nur mit ihrem Eintrag unter "Apps".
fn eingerichtet() -> bool { installiert().is_file() && register::lesen(&eintrag(), "UninstallString").is_some() }

fn zeigt_auf_installierte(v: &str) -> bool { v.to_lowercase().contains(&installiert().to_string_lossy().to_lowercase()) }

#[derive(Clone, Debug)]
pub struct Wahl { pub desktop: bool, pub startmenue: bool, pub autostart: bool, pub symbol: bool, pub plugin: bool, pub raum: Option<String> }
impl Default for Wahl { fn default() -> Self { Self { desktop: true, startmenue: true, autostart: true, symbol: true, plugin: true, raum: None } } }

// ---- laufende App ----

/// Laufende Exemplare der App ausser diesem Setup.
fn andere() -> Vec<(u32, PathBuf)> { prozesse::programme(APPNAME).into_iter().filter(|p| p.0 != std::process::id()).collect() }
pub fn laeuft() -> bool { !andere().is_empty() }

fn signal(name: &str) -> bool {
    unsafe {
        let Ok(h) = OpenEventW(EVENT_MODIFY_STATE, false, &HSTRING::from(format!("{}.{name}", app::mutex_name()))) else { return false };
        let ok = SetEvent(h).is_ok();
        let _ = CloseHandle(h);
        ok
    }
}
fn signal_gibt_es(name: &str) -> bool { unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &HSTRING::from(format!("{}.{name}", app::mutex_name()))).map(|h| { let _ = CloseHandle(h); }).is_ok() } }

/// Bittet die App, sich zu beenden; nur wenn sie nicht reagiert, wird sie beendet.
pub fn app_beenden() {
    if !laeuft() { return }
    signal("Beenden");
    for _ in 0..25 { if !laeuft() { return } sleep(Duration::from_millis(200)) }
    for (pid, _) in andere() {
        log(&format!("App did not quit by itself, ending it ({pid})."));
        unsafe { if let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) { let _ = TerminateProcess(h, 1); WaitForSingleObject(h, 5000); let _ = CloseHandle(h); } }
    }
}
pub fn app_starten() -> io::Result<()> { Command::new(installiert()).current_dir(einstellungen::programmordner()).spawn().map(|_| ()) }
pub fn karte_zeigen() { if !signal("Zeigen") && installiert().is_file() { let _ = app_starten(); } }
pub fn warten_bis_laeuft(ms: u64) -> bool {
    let bis = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < bis { if laeuft() && signal_gibt_es("Zeigen") { return true } sleep(Duration::from_millis(250)) }
    false
}

// ---- einrichten ----

pub fn selbst_kopieren() -> io::Result<()> {
    fs::create_dir_all(einstellungen::programmordner())?;
    let ziel = installiert();
    if !bin_installiert() {
        let mut letzter = Ok(());
        for _ in 0..10 { letzter = fs::copy(selbst(), &ziel).map(|_| ()); if letzter.is_ok() { break } sleep(Duration::from_millis(500)) }
        letzter?;
    }
    let mut s = ziel.clone().into_os_string();
    s.push(":Zone.Identifier");
    let _ = fs::remove_file(s); // wie "Zulassen" in den Eigenschaften
    if !journal::hat("file") { journal::dazu(&["file", &ziel.to_string_lossy()])? }
    Ok(())
}

pub fn verknuepfen(datei: &Path) -> io::Result<()> {
    let e = |e: Error| io::Error::other(e.message());
    if let Some(d) = datei.parent() { fs::create_dir_all(d)? }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(e)?;
        let exe = HSTRING::from(installiert().as_path());
        l.SetPath(&exe).map_err(e)?;
        l.SetWorkingDirectory(&HSTRING::from(einstellungen::programmordner().as_path())).map_err(e)?;
        l.SetDescription(&HSTRING::from(t("tagline"))).map_err(e)?;
        l.SetIconLocation(&exe, 0).map_err(e)?;
        l.cast::<IPersistFile>().and_then(|f| f.Save(&HSTRING::from(datei), true)).map_err(e)?;
    }
    journal::dazu(&["link", &datei.to_string_lossy()])
}

/// Zeigt diese Verknuepfung auf die installierte App? Die einer portablen Kopie bleibt unangetastet.
pub fn zeigt_auf_uns(datei: &Path) -> bool {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(l) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { return false };
        if l.cast::<IPersistFile>().and_then(|f| f.Load(&HSTRING::from(datei), STGM_READ)).is_err() { return false }
        let mut b = [0u16; 1024];
        if l.GetPath(&mut b, std::ptr::null_mut(), 0).is_err() { return false }
        let n = b.iter().position(|&c| c == 0).unwrap_or(0);
        gleicher_pfad(Path::new(&String::from_utf16_lossy(&b[..n])), &installiert())
    }
}

pub fn autostart_an() -> bool { register::lesen(&run(), APPNAME).is_some_and(|v| zeigt_auf_installierte(&v)) }
pub fn setze_autostart(an: bool) -> io::Result<()> {
    let alt = register::lesen(&run(), APPNAME);
    if !an { if alt.is_some() { register::loeschen(&run(), APPNAME); } return Ok(()) }
    journal::dazu(&["reg", &format!(r"HKCU\{}", run()), APPNAME, alt.as_deref().unwrap_or("-")])?;
    if register::setzen(&run(), APPNAME, &format!("\"{}\" --autostart", installiert().display())) { Ok(()) } else { Err(io::Error::other("Autostart")) }
}

/// "Immer in der Taskleiste": Windows legt den Eintrag erst an, wenn das Symbol einmal da war. Das erledigt die App selbst.
pub fn setze_symbol(an: bool) -> io::Result<()> {
    if !an { return if marke().is_file() { fs::remove_file(marke()) } else { Ok(()) } }
    fs::create_dir_all(einstellungen::ordner())?;
    fs::write(marke(), "1")?;
    journal::dazu(&["tray", &marke().to_string_lossy()])
}
pub fn symbol_offen() -> bool { marke().is_file() }

/// Setzt IsPromoted=1 beim Eintrag dieser exe. false, solange Windows noch keinen hat.
pub fn symbol_anheben() -> bool {
    if TESTFASSUNG { return false }
    const ORT: &str = r"Control Panel\NotifyIconSettings";
    for n in register::unterschluessel(ORT) {
        let k = format!(r"{ORT}\{n}");
        let Some(p) = register::lesen(&k, "ExecutablePath") else { continue };
        if !gleicher_pfad(&ausschreiben(&p), &selbst()) { continue }
        if register::lesen_zahl(&k, "IsPromoted") != Some(1) { register::setzen_zahl(&k, "IsPromoted", 1); }
        let _ = fs::remove_file(marke());
        return true
    }
    false
}

/// Dort stehen Pfade wie "{F1B32785-…}\Programs\Kopfhoererpegel\Kopfhoererpegel.exe".
pub fn ausschreiben(p: &str) -> PathBuf {
    let Some((id, rest)) = p.strip_prefix('{').and_then(|r| r.split_once('}')) else { return p.into() };
    if id.len() != 36 || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') { return p.into() }
    let Ok(z) = u128::from_str_radix(&id.replace('-', ""), 16) else { return p.into() };
    let d = bekannt(&GUID::from_u128(z));
    if d.as_os_str().is_empty() { p.into() } else { PathBuf::from(format!("{}{rest}", d.display())) }
}

pub fn oeffnen(was: &str, wie: Option<&str>) -> bool { unsafe { let v = HSTRING::from(wie.unwrap_or_default()); ShellExecuteW(None, w!("open"), &HSTRING::from(was), if wie.is_some() { PCWSTR(v.as_ptr()) } else { PCWSTR::null() }, None, SW_SHOWNORMAL).0 as usize > 32 } }

/// Uebergibt das Plugin an Stream Deck wie ein Doppelklick auf die Datei.
pub fn plugin_einrichten() -> io::Result<()> {
    let f = if TESTFASSUNG { testort("Headphone-Level.streamDeckPlugin") } else { std::env::temp_dir().join("Headphone-Level.streamDeckPlugin") };
    fs::write(&f, PLUGIN_PAKET)?;
    if !TESTFASSUNG && !oeffnen(&f.to_string_lossy(), None) { return Err(io::Error::other("Stream Deck")) }
    journal::dazu(&["plugin", &plugin_ordner().to_string_lossy()])
}

/// Stream Deck haelt das Plugin offen: beenden, Ordner loeschen, wieder starten.
pub fn plugin_entfernen() -> io::Result<()> {
    let d = plugin_ordner();
    if !d.is_dir() { return Ok(()) }
    let mut sd = None;
    if !TESTFASSUNG {
        for n in ["StreamDeck", "kopfhoererpegel-streamdeck"] { for (pid, exe) in prozesse::programme(n) {
            unsafe { if let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) { let _ = TerminateProcess(h, 0); WaitForSingleObject(h, 5000); let _ = CloseHandle(h); } }
            if n == "StreamDeck" { sd = Some(exe) }
        } }
    }
    let mut r = Ok(());
    for _ in 0..10 { r = fs::remove_dir_all(&d); if !d.is_dir() { r = Ok(()); break } sleep(Duration::from_millis(500)) }
    if let Some(exe) = sd { let _ = Command::new(exe).spawn(); }
    r
}

pub fn apps_eintrag() -> io::Result<()> {
    let (k, exe) = (eintrag(), installiert());
    let q = format!("\"{}\"", exe.display());
    let heute = crate::zeit::jetzt(SystemTime::now())[..10].replace('-', "");
    let mut ok = true;
    for (n, v) in [("DisplayName", ANZEIGENAME.to_string()), ("DisplayVersion", version::text(version::DIESE)), ("Publisher", "Hendrik4K".into()), ("DisplayIcon", format!("{},0", exe.display())),
        ("InstallLocation", einstellungen::programmordner().display().to_string()), ("UninstallString", format!("{q} --uninstall")), ("QuietUninstallString", format!("{q} --uninstall --quiet")), ("ModifyPath", format!("{q} --setup")),
        ("URLInfoAbout", format!("https://github.com/{REPO}")), ("HelpLink", format!("https://github.com/{REPO}/issues")), ("InstallDate", heute)] { ok &= register::setzen(&k, n, &v) }
    ok &= register::setzen_zahl(&k, "NoRepair", 1);
    ok &= register::setzen_zahl(&k, "EstimatedSize", (fs::metadata(&exe)?.len() / 1024).max(1) as u32);
    if !ok { return Err(io::Error::other("Apps")) }
    if !journal::hat("regkey") { journal::dazu(&["regkey", &format!(r"HKCU\{k}")])? }
    Ok(())
}

/// Die App laeuft hier nicht, sie kann die Datei also nicht ueberschreiben.
pub fn einstellung(f: impl FnOnce(&mut Einstellungen)) -> io::Result<()> { let d = einstellungen::datei(); let mut e = Einstellungen::laden(&d); f(&mut e); e.speichern(&d) }

// ---- entfernen ----

pub fn abmelden() {
    if autostart_an() {
        register::loeschen(&run(), APPNAME);
        // Was vor dem ersten Einrichten dort stand (Autostart einer portablen Kopie), kommt zurueck, wenn es die exe noch gibt.
        if let Some(e) = journal::lesen().into_iter().find(|e| e[0] == "reg" && e.len() > 3 && e[2] == APPNAME) {
            let alt = &e[3];
            if alt != "-" && !zeigt_auf_installierte(alt) && Path::new(&exe_aus(alt)).is_file() { register::setzen(&run(), APPNAME, alt); log(&format!("Autostart restored: {}", ohne_namen(alt))) }
        }
    }
    register::baum_loeschen(&eintrag());
}
pub fn exe_aus(zeile: &str) -> String { let z = zeile.trim_start(); match z.strip_prefix('"').and_then(|r| r.split_once('"')) { Some((p, _)) => p.into(), None => z.split(' ').next().unwrap_or("").into() } }

pub fn verknuepfungen_entfernen() -> io::Result<()> {
    let mut l: Vec<PathBuf> = journal::lesen().into_iter().filter(|e| e[0] == "link" && e.len() > 1).map(|e| e[1].clone().into()).collect();
    l.extend([startmenue(), desktop()]);
    for f in l { if f.is_file() && zeigt_auf_uns(&f) { fs::remove_file(&f)? } }
    Ok(())
}

/// false, wenn etwas liegen bleiben musste. Windows loescht keine laufende exe: entfernt sich die installierte Kopie selbst,
/// bleibt nur diese eine Datei liegen. Sich nach Temp zu verschieben waere moeglich, faellt aber Virenscannern auf.
pub fn dateien_entfernen() -> bool {
    let (d, selbst) = (einstellungen::programmordner(), bin_installiert().then(selbst));
    for i in 0..10 { if i > 0 { sleep(Duration::from_millis(300)) } if ordner_leeren(&d, selbst.as_deref()) { break } }
    !d.is_dir()
}

/// Loescht den Ordner, bis auf `bleibt`. true = alles andere ist weg.
fn ordner_leeren(d: &Path, bleibt: Option<&Path>) -> bool {
    let Some(b) = bleibt else { let _ = fs::remove_dir_all(d); return !d.is_dir() };
    let mut ok = true;
    for f in fs::read_dir(d).into_iter().flatten().flatten() {
        let p = f.path();
        if gleicher_pfad(&p, b) { continue }
        ok &= if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) }.is_ok();
    }
    ok
}

/// Behaelt einstellungen.txt (Kalibrierung), wenn der Nutzer es nicht anders will; das Protokoll geht immer.
pub fn daten_entfernen(alles: bool) -> io::Result<()> {
    let d = einstellungen::ordner();
    if !d.is_dir() { return Ok(()) }
    if alles { LOG_AUS.store(true, std::sync::atomic::Ordering::SeqCst); return fs::remove_dir_all(d) }
    journal::loeschen();
    let _ = fs::remove_file(marke());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordner_leeren_behaelt_nur_die_laufende() {
        let d = std::env::temp_dir().join(format!("kopfhoererpegel-test-{}", std::process::id()));
        fs::create_dir_all(d.join("sub")).unwrap();
        for f in ["App.exe", "a.txt", "sub/b.txt"] { fs::write(d.join(f), "x").unwrap() }
        assert!(ordner_leeren(&d, Some(&d.join("app.EXE"))));
        assert_eq!(fs::read_dir(&d).unwrap().flatten().map(|f| f.file_name()).collect::<Vec<_>>(), ["App.exe"]);
        assert!(ordner_leeren(&d, None) && !d.exists());
        assert!(ordner_leeren(&d, None)); // war schon weg
    }
    #[test]
    fn kleinigkeiten() {
        assert_eq!(exe_aus("\"C:\\A B\\x.exe\" --autostart"), "C:\\A B\\x.exe");
        assert_eq!(exe_aus("C:\\x.exe --a"), "C:\\x.exe");
        assert_eq!(ersetzen("C:\\Users\\Max\\max.txt", "MAX", "<user>"), "C:\\Users\\<user>\\<user>.txt");
        assert!(ausschreiben("{F1B32785-6FBA-4FCF-9D55-7B8E7F157091}\\x.exe").to_string_lossy().ends_with("Local\\x.exe"));
        assert_eq!(ausschreiben("C:\\x.exe"), PathBuf::from("C:\\x.exe"));
        assert!(PLUGIN_PAKET.is_empty() || plugin_version().is_some()); // leer: ohne Paket gebaut
        let mut p = Pruefung { plugin_da: Some("1.0.0.0".into()), plugin_neu: Some("26.12.6.0".into()), ..Default::default() };
        assert!(!p.plugin_aktuell());
        p.plugin_da = Some("26.12.06.0".into());
        assert!(p.plugin_aktuell());
    }
}
