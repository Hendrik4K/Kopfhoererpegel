//! "Problem melden": der ganze Bericht aus alten Protokollen mit Namen, in einem eigenen Ordner.
use kopfhoererpegel::{airpods, setup::{self, Pruefung}, setup_fenster::bericht};

#[test]
fn bericht_ohne_namen() {
    let d = std::env::temp_dir().join(format!("kopfhoererpegel-bericht-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::env::set_var("KP_ORDNER", &d);
    let n = "Zoë’s AirPods Pro 3 (Müller), Bluetooth";
    let lang = "x".repeat(270);
    std::fs::write(d.join("setup.log"), format!("\u{feff}2026-12-05 12:00:00  Setup install 26.12.05: desktop=True {lang} airpods={n}\r\n")).unwrap();
    std::fs::write(d.join("verbinden.log"), format!("\u{feff}2026-12-05 12:00:00  Verbinden\r\n  Gekoppelt: {n}, Bluetooth verbunden\r\n  Endpunkt Kopfhörer ({n}) (Zustand 1) -> Bluetooth-Filter\r\n  Verbinden Kopfhörer ({n}): 0x00000000\r\n")).unwrap();
    let p = Pruefung { airpods: Some("Zoë’s AirPods Pro 3".into()), ..Default::default() };
    let sauber = |t: &str| !["Zo", "ller"].iter().any(|x| t.contains(x));

    let b = bericht(&p, Some(&format!("  Verbinden {n}: 0x1")));
    assert!(sauber(&b) && b.contains("AirPods: AirPods Pro 3 ·") && b.contains("Gekoppelt: AirPods Pro 3, Bluetooth verbunden"), "{b}");

    // Die Dateien selbst: nach dem naechsten Eintrag steht auch in den alten Zeilen kein Name mehr.
    setup::log(&format!("Setup repair: airpods={n}"));
    airpods::protokollieren(&format!("Trennen\r\n  Trennen {n}: 0x00000000\r\n"));
    for (f, zeilen) in [("setup.log", 2), ("verbinden.log", 7)] {
        let t = std::fs::read_to_string(d.join(f)).unwrap();
        assert!(sauber(&t) && t.contains("AirPods Pro 3") && t.starts_with("\u{feff}2026-12-05") && t.lines().count() == zeilen, "{f}: {t}");
    }
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2); // keine Zwischendatei
    std::fs::remove_dir_all(&d).unwrap();
}
