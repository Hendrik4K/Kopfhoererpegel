//! Pruefwerkzeug: spielt einen Ton auf einem bestimmten Ausgabegeraet und schreibt alle 100 ms die eigene Lautstaerke auf.
//!   tonprobe <teil des geraetenamens> <hz> <amplitude> <sekunden> [protokolldatei]
use kopfhoererpegel::geraete;
use std::{fmt::Write, time::{Duration, Instant}};
use windows::{core::*, Win32::{Media::Audio::*, System::Com::*}};

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (hz, amp, sek): (f64, f64, f64) = (a[1].parse().unwrap(), a[2].parse().unwrap(), a[3].parse().unwrap());
    geraete::com();
    let mut t = String::new();
    unsafe {
        let en = geraete::aufzaehler()?;
        // Nur das genannte Geraet, nie ersatzweise ein anderes.
        let id = geraete::liste(&en, eRender, DEVICE_STATE_ACTIVE).into_iter().find(|g| g.name.contains(&a[0])).map(|g| g.id).expect("Geraet nicht da");
        let c: IAudioClient = en.GetDevice(&HSTRING::from(id))?.Activate(CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let (kan, rate, bits) = ((*f).nChannels as usize, (*f).nSamplesPerSec as f64, (*f).wBitsPerSample);
        assert_eq!(bits, 32);
        c.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, f, None)?;
        let (r, v): (IAudioRenderClient, ISimpleAudioVolume) = (c.GetService()?, c.GetService()?);
        let gross = c.GetBufferSize()?;
        c.Start()?;
        let (start, mut n, mut takt) = (Instant::now(), 0u64, 0);
        while start.elapsed().as_secs_f64() < sek {
            let frei = gross - c.GetCurrentPadding()?;
            if frei > 0 {
                let p = r.GetBuffer(frei)? as *mut f32;
                for i in 0..frei as usize { let w = (amp * (n as f64 * hz / rate * std::f64::consts::TAU).sin()) as f32; n += 1; for k in 0..kan { *p.add(i * kan + k) = w } }
                r.ReleaseBuffer(frei, 0)?;
            }
            if start.elapsed().as_millis() / 100 >= takt { let _ = writeln!(t, "{:5.1} {:.4}", takt as f64 / 10.0, v.GetMasterVolume()?); takt += 1 }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    if let Some(d) = a.get(4) { let _ = std::fs::write(d, t); }
    Ok(())
}
