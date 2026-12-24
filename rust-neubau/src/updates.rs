//! Neuere Version bei GitHub suchen und einspielen (Updates.cs): exe laden, mit der veroeffentlichten SHA-256 vergleichen,
//! dann als stilles Setup starten. Uebertragen wird nur eine schlichte Anfrage mit allgemeiner Kennung.

use crate::{einstellungen::TESTFASSUNG, version::{self, Version}};
use std::{fs, io, path::Path, process::Command};
use windows::{core::*, Win32::{Networking::WinHttp::*, Security::Cryptography::*}};

const REPO: &str = "Hendrik4K/Kopfhoererpegel";

struct Griff(*mut std::ffi::c_void);
impl Drop for Griff { fn drop(&mut self) { unsafe { let _ = WinHttpCloseHandle(self.0); } } }
fn griff(h: *mut std::ffi::c_void) -> Result<Griff> { if h.is_null() { Err(Error::from_thread()) } else { Ok(Griff(h)) } }

/// Laedt `https://<host><pfad>` und gibt jeden Block weiter. Fehler, wenn die Antwort nicht 200 ist.
pub fn laden(host: &str, pfad: &str, kopf: &str, mut block: impl FnMut(&[u8]) -> io::Result<()>) -> io::Result<()> {
    let e = |e: Error| io::Error::other(e.message());
    unsafe {
        let s = griff(WinHttpOpen(w!("Kopfhoererpegel"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0)).map_err(e)?;
        WinHttpSetTimeouts(s.0, 15_000, 15_000, 30_000, 60_000).map_err(e)?;
        let c = griff(WinHttpConnect(s.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0)).map_err(e)?;
        let a = griff(WinHttpOpenRequest(c.0, w!("GET"), &HSTRING::from(pfad), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE)).map_err(e)?;
        let k: Vec<u16> = kopf.encode_utf16().collect();
        WinHttpSendRequest(a.0, (!k.is_empty()).then_some(&k[..]), None, 0, 0, 0).map_err(e)?;
        WinHttpReceiveResponse(a.0, std::ptr::null_mut()).map_err(e)?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(a.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut u32 as _), &mut n, std::ptr::null_mut()).map_err(e)?;
        if code != 200 { return Err(io::Error::other(format!("HTTP {code}"))) }
        let mut b = vec![0u8; 64 * 1024];
        loop {
            let mut n = 0;
            WinHttpReadData(a.0, b.as_mut_ptr() as _, b.len() as u32, &mut n).map_err(e)?;
            if n == 0 { return Ok(()) }
            block(&b[..n as usize])?;
        }
    }
}

fn laden_text(host: &str, pfad: &str, kopf: &str) -> io::Result<String> {
    let mut v = vec![];
    laden(host, pfad, kopf, |b| { v.extend_from_slice(b); if v.len() > 4 << 20 { Err(io::Error::other("zu gross")) } else { Ok(()) } })?;
    Ok(String::from_utf8_lossy(&v).into_owned())
}

/// Laufende SHA-256 (Windows rechnet).
pub struct Sha256(BCRYPT_HASH_HANDLE);
impl Sha256 {
    pub fn neu() -> io::Result<Self> { let mut h = BCRYPT_HASH_HANDLE::default(); unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0).ok().map_err(|e| io::Error::other(e.message()))? } Ok(Self(h)) }
    pub fn dazu(&mut self, b: &[u8]) { unsafe { let _ = BCryptHashData(self.0, b, 0); } }
    pub fn fertig(self) -> String { let mut o = [0u8; 32]; unsafe { let _ = BCryptFinishHash(self.0, &mut o, 0); } o.iter().map(|b| format!("{b:02x}")).collect() }
}
impl Drop for Sha256 { fn drop(&mut self) { unsafe { let _ = BCryptDestroyHash(self.0); } } }

pub fn sha256_datei(p: &Path) -> io::Result<String> {
    use io::Read;
    let (mut f, mut h, mut b) = (fs::File::open(p)?, Sha256::neu()?, vec![0u8; 1 << 20]);
    loop { let n = f.read(&mut b)?; if n == 0 { return Ok(h.fertig()) } h.dazu(&b[..n]) }
}

/// "tag_name" aus der Antwort von GitHub.
pub fn version_aus(json: &str) -> Option<Version> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    version::lesen(v["tag_name"].as_str()?)
}

pub fn neueste() -> Option<Version> {
    version_aus(&laden_text("api.github.com", &format!("/repos/{REPO}/releases/latest"), "Accept: application/vnd.github+json").ok()?)
}

/// Laedt nach `ziel` und prueft die Summe. Bei falscher Summe bleibt nichts liegen.
pub fn laden_geprueft(host: &str, pfad: &str, summe: &str, ziel: &Path) -> io::Result<()> {
    use io::Write;
    let (mut f, mut h) = (fs::File::create(ziel)?, Sha256::neu()?);
    let r = laden(host, pfad, "", |b| { h.dazu(b); f.write_all(b) });
    drop(f);
    let ist = h.fertig();
    if r.is_err() || ist != summe { let _ = fs::remove_file(ziel); r?; return Err(io::Error::other("Prüfsumme falsch")) }
    Ok(())
}

pub fn einspielen() -> io::Result<()> {
    if TESTFASSUNG { return Err(io::Error::other("Testfassung spielt nichts ein")) }
    let dir = std::env::temp_dir().join("Kopfhoererpegel-Update");
    fs::create_dir_all(&dir)?;
    let exe = dir.join("Kopfhoererpegel.exe");
    let pfad = format!("/{REPO}/releases/latest/download/Kopfhoererpegel.exe");
    let summe = laden_text("github.com", &format!("{pfad}.sha256"), "")?;
    let summe = summe.trim().trim_start_matches('\u{feff}').split([' ', '\t']).next().unwrap_or("").to_lowercase();
    laden_geprueft("github.com", &pfad, &summe, &exe)?;
    Command::new(&exe).arg("--quiet").current_dir(&dir).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn antwort_und_summe() {
        assert_eq!(version_aus(r#"{"a":1,"tag_name":"v26.12.22.9"}"#), Some([26, 12, 22, 9]));
        assert!(version_aus("kaputt").is_none() && version_aus("{}").is_none());
        let mut h = Sha256::neu().unwrap();
        h.dazu(b"ab");
        h.dazu(b"c");
        assert_eq!(h.fertig(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
