//! Ortszeit fuer die Protokolle: "2026-12-24 17:45:03".
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
pub fn jetzt(t: SystemTime) -> String {
    let n = t.duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64 / 100 + 116_444_736_000_000_000;
    let (f, mut u, mut l) = (FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 }, SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe { let _ = FileTimeToSystemTime(&f, &mut u); let _ = SystemTimeToTzSpecificLocalTime(None, &u, &mut l); }
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", l.wYear, l.wMonth, l.wDay, l.wHour, l.wMinute, l.wSecond)
}
