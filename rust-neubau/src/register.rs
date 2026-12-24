//! Werte in der Registrierung des Nutzers (HKCU). Schreiben tun nur Setup und Autostart.
use windows::{core::*, Win32::{Foundation::*, System::Registry::*}};

pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn lesen(pfad: &str, wert: &str) -> Option<String> {
    unsafe {
        let (p, w) = (HSTRING::from(pfad), HSTRING::from(wert));
        let mut n = 0u32;
        if RegGetValueW(HKEY_CURRENT_USER, &p, &w, RRF_RT_REG_SZ, None, None, Some(&mut n)) != ERROR_SUCCESS { return None }
        let mut b = vec![0u16; n as usize / 2 + 1];
        if RegGetValueW(HKEY_CURRENT_USER, &p, &w, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) != ERROR_SUCCESS { return None }
        let l = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        Some(String::from_utf16_lossy(&b[..l]))
    }
}

pub fn lesen_zahl(pfad: &str, wert: &str) -> Option<u32> {
    unsafe {
        let (mut v, mut n) = (0u32, 4u32);
        (RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(pfad), &HSTRING::from(wert), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as _), Some(&mut n)) == ERROR_SUCCESS).then_some(v)
    }
}

pub fn setzen(pfad: &str, wert: &str, inhalt: &str) -> bool {
    let v: Vec<u16> = inhalt.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(pfad), &HSTRING::from(wert), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2) == ERROR_SUCCESS }
}

pub fn setzen_zahl(pfad: &str, wert: &str, v: u32) -> bool {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(pfad), &HSTRING::from(wert), REG_DWORD.0, Some(&v as *const u32 as _), 4) == ERROR_SUCCESS }
}

pub fn loeschen(pfad: &str, wert: &str) -> bool { unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(pfad), &HSTRING::from(wert)) == ERROR_SUCCESS } }

pub fn baum_loeschen(pfad: &str) -> bool { unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(pfad)) == ERROR_SUCCESS } }

pub fn unterschluessel(pfad: &str) -> Vec<String> {
    let mut v = vec![];
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(pfad), None, KEY_READ, &mut k) != ERROR_SUCCESS { return v }
        for i in 0.. {
            let (mut b, mut n) = ([0u16; 256], 256u32);
            if RegEnumKeyExW(k, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) != ERROR_SUCCESS { break }
            v.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        let _ = RegCloseKey(k);
    }
    v
}

// Nur lesen: Werte des PCs (HKLM).
pub fn maschine_gibt_es(pfad: &str) -> bool { unsafe { let mut k = HKEY::default(); let ja = RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(pfad), None, KEY_READ, &mut k) == ERROR_SUCCESS; if ja { let _ = RegCloseKey(k); } ja } }
pub fn maschine_lesen(pfad: &str, wert: &str) -> Option<String> {
    unsafe {
        let (mut b, mut n) = ([0u16; 1024], 2048u32);
        if RegGetValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(pfad), &HSTRING::from(wert), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, None, Some(b.as_mut_ptr() as _), Some(&mut n)) != ERROR_SUCCESS { return None }
        Some(String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(0)]))
    }
}
pub fn maschine_zahl(pfad: &str, wert: &str) -> Option<u32> {
    unsafe {
        let (mut v, mut n) = (0u32, 4u32);
        (RegGetValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(pfad), &HSTRING::from(wert), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as _), Some(&mut n)) == ERROR_SUCCESS).then_some(v)
    }
}
