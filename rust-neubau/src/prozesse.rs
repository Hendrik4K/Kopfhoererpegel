//! Laufende Programme nach Namen.

use std::path::PathBuf;
use windows::{core::*, Win32::{Foundation::*, System::{Diagnostics::ToolHelp::*, Threading::*}}};

/// Laufende Programme mit diesem Namen (ohne ".exe").
pub fn programme(name: &str) -> Vec<(u32, PathBuf)> {
    let mut v = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let gesucht = format!("{name}.exe").to_lowercase();
        let mut ok = Process32FirstW(s, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            if String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase() == gesucht { v.push((e.th32ProcessID, pfad_von(e.th32ProcessID))) }
            ok = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    v
}

pub fn pfad_von(pid: u32) -> PathBuf {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return PathBuf::new() };
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        if r.is_ok() { String::from_utf16_lossy(&b[..n as usize]).into() } else { PathBuf::new() }
    }
}
