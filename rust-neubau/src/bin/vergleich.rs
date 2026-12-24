//! Pruefwerkzeug: liest Einstellungsdateien (eine je Argument) und schreibt sie neu nach <datei>.rust
fn main() {
    for a in std::env::args().skip(1) { let e = kopfhoererpegel::einstellungen::Einstellungen::laden(a.as_ref()); e.speichern(format!("{a}.rust").as_ref()).unwrap() }
}
