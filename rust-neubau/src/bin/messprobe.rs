//! Pruefwerkzeug: messprobe raum <mikro> <kalibrierung> | takte <mikro|-> <sekunden> | rechnen <pcm f32> <kanaele> <rate>
use kopfhoererpegel::{messung::*, pegel::Mittelung};
use std::{thread::sleep, time::{Duration, Instant}};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("raum") => {
            let m = Messer::starten(Vorgabe { kalibrierung: 106.0, raum: Some(a[1].clone()), raum_kalibrierung: a[2].parse().unwrap() });
            for i in 1..=a.get(3).and_then(|s| s.parse().ok()).unwrap_or(15) { sleep(Duration::from_secs(1)); let r = m.wert(); println!("{i:3} s  raum={}  verbunden={}  Pegel={:.1}  schnell={:.1}  roh={:.1} stumm={} Lautstaerke={} Verlauf {}", r.raum, r.verbunden, r.pegel, r.schnell, r.roh, r.stumm, r.lautstaerke, r.verlauf.len()) }
        }
        Some("takte") => {
            let _m = Messer::starten(Vorgabe { kalibrierung: 106.0, raum: (a[1] != "-").then(|| a[1].clone()), raum_kalibrierung: 100.0 });
            sleep(Duration::from_secs(4));
            let (c, t) = (takte(), Instant::now());
            sleep(Duration::from_secs(a[2].parse().unwrap()));
            println!("{:.3} % eines Kerns", (takte() - c) as f64 / t.elapsed().as_secs_f64() / 3.8e9 * 100.0);
        }
        Some("absenken") => { // nur beobachten, setzt nie eine Lautstaerke
            let d = kopfhoererpegel::ton::Absenkdienst::starten(-24.0, kopfhoererpegel::einstellungen::ordner().join("absenken-probe.txt"), true);
            sleep(Duration::from_secs(4));
            let (c, t) = (takte(), Instant::now());
            for _ in 0..a[1].parse::<u32>().unwrap() { sleep(Duration::from_secs(1)); if let Some(s) = d.sprecher() { println!("spricht: {s}") } }
            println!("{:.3} % eines Kerns", (takte() - c) as f64 / t.elapsed().as_secs_f64() / 3.8e9 * 100.0);
        }
        Some("senken") => { // echtes Absenken; die Testfassung fasst nur Sitzungen von kp-*.exe an
            let d = kopfhoererpegel::ton::Absenkdienst::starten(a[1].parse().unwrap(), kopfhoererpegel::einstellungen::ordner().join("absenken-probe.txt"), false);
            sleep(Duration::from_secs(a[2].parse().unwrap()));
            d.beenden();
        }
        Some("liste") => { kopfhoererpegel::geraete::com(); print!("{}", kopfhoererpegel::ton::liste()) }
        Some("rechnen") => {
            let b = std::fs::read(&a[1]).unwrap();
            let f: Vec<f32> = b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
            let (ch, rate): (usize, u32) = (a[2].parse().unwrap(), a[3].parse().unwrap());
            let mut m = Mittelung::neu(ch, rate);
            for block in f.chunks_exact(rate as usize / 8 * ch) { m.f32(block); let p = m.takt(106.0, -12.5, false); println!("{p:.9} {:.9}", m.schnell) }
        }
        _ => eprintln!("messprobe raum|takte|rechnen"),
    }
}
