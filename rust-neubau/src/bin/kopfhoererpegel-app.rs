//! Eine exe fuer beides: die installierte Kopie ist die App, jede andere das Setup.
//!   --app  App von ueberall starten · --setup, --uninstall, --quiet  Setup · --autostart, --restart, --show, --demo  App
#![windows_subsystem = "windows"]
use kopfhoererpegel::{app, setup, setup_fenster, taskleiste, testbilder};
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let hat = |s: &str| a.iter().any(|x| x == s);
    let bild = |r: std::io::Result<()>| r.map_or(1, |_| 0);
    let code = match (a.first().map(String::as_str), a.len()) {
        (Some("--render-tray"), 2) => bild(taskleiste::testbilder(Path::new(&a[1]))),
        (Some("--render-karte"), 2) => bild(testbilder::karte(Path::new(&a[1]))),
        (Some("--render-raum"), 2) => bild(testbilder::raum(Path::new(&a[1]))),
        (Some("--render-setup"), 2) => bild(setup_fenster::testbilder(Path::new(&a[1]))),
        _ if hat("--setup") || hat("--uninstall") || hat("--quiet") => setup_fenster::lauf(&a),
        _ if ["--app", "--autostart", "--restart", "--show", "--demo"].iter().any(|s| hat(s)) || setup::bin_installiert() => app::lauf(&a),
        _ => setup_fenster::lauf(&a),
    };
    std::process::exit(code);
}
