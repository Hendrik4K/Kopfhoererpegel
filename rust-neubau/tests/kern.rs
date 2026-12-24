use kopfhoererpegel::{einstellungen::*, geraete::{kurz_mikro, kurzname}, pegel::*};

#[test]
fn geraetenamen() {
    assert_eq!(kurzname("AirPods Pro 3 von Max - Find My"), "AirPods Pro 3");
    assert_eq!(kurzname("AirPods Max (2)"), "AirPods Max");
    assert_eq!([kurz_mikro("Mikrofon (Wave 3 Mic)"), kurz_mikro("Wave 3 Mic (Elgato Wave:3)")], ["Wave 3 Mic", "Wave 3 Mic"]);
}

#[test]
fn schwellen() {
    assert_eq!([(false, 50.0), (true, f64::NAN), (true, 79.99), (true, 80.0), (true, 89.99), (true, 90.0)].map(|(v, p)| status(v, p)),
               [Status::Aus, Status::Stille, Status::Ok, Status::Laut, Status::Laut, Status::SehrLaut]);
}

#[test]
fn einstellungen_hin_und_zurueck() {
    let t = "Kalibrierung=106\r\nRaum=Mikro 1\r\nRaumKalibrierung=102.5\r\nAbsenken=-24\r\n";
    assert_eq!(Einstellungen::aus_text(t).als_text(), t);
    assert_eq!(Einstellungen::aus_text("kaputt\nKalibrierung=abc\nAbsenken=-99\nRaum=").als_text(), "Kalibrierung=106\r\nAbsenken=-40\r\n");
}

#[test]
fn sinus_1khz() {
    // Voller 1-kHz-Sinus: Mittelquadrat 0,5 = −3,01 dB, A-Bewertung dort 0 dB.
    let mut m = Mittelung::neu(1, 48000);
    let mut p = 0.0;
    for b in 0..16 { let d: Vec<f32> = (0..6000).map(|i| (std::f64::consts::TAU * 1000.0 * (b * 6000 + i) as f64 / 48000.0).sin() as f32).collect(); m.f32(&d); p = m.takt(106.0, 0.0, false) }
    assert!((p - 102.99).abs() < 0.01, "{p}");
}
