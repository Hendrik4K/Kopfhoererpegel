# Kopfhörerpegel in Rust / Headphone Level in Rust

The current Windows app and Stream Deck plugin (26.12.24). Same look as the C# version in `../src` (26.12.09), but lighter, with connecting and lowering added.
Die aktuelle Windows-App samt Stream-Deck-Plugin (26.12.24). Gleiches Aussehen wie die C#-Version in `../src` (26.12.09), nur sparsamer, dazu Verbinden und Absenken.

| | C#, letzter Stand / last build | Rust 26.12.24 |
|---|---|---|
| App, Karte zu / card closed | 1.25 % | 0.20 % |
| App, Karte offen / card open | 1.69 % | 0.45 % |
| Eigener Speicher / own memory | 101 MB | 3 MB (12 MB nach dem ersten Öffnen / after first opening) |
| Start | 0.31 s | 0.03 s |
| Stream-Deck-Plugin | 0.62 %, 28 MB | 0.28 %, 4 MB |

Prozent eines Prozessorkerns, Raumpegel an, ohne AirPods. / Percent of one core, room level on, no AirPods.

## Bauen / Build

Rust (`x86_64-pc-windows-gnullvm`) und LLVM-MinGW (`windres`). / Rust (`x86_64-pc-windows-gnullvm`) and LLVM-MinGW (`windres`).

- `Paket.ps1` → `fertig\Kopfhoererpegel.exe`, `fertig\Headphone-Level.streamDeckPlugin`
- `Paket.ps1 -Test`: Testfassung mit eigenem Ordner / test version with its own folder. `cargo build` allein baut immer diese / on its own always builds this one.
- `cargo test --release`
- `--render-karte|-raum|-tray|-setup <ordner>`: Bilder aller Zustände / pictures of all states

## Aufbau / Layout

`pegel.rs` Rechnung / maths · `messung.rs` Messschleife / measuring · `absenken.rs`, `ton.rs` Bei Sprache / lowering · `airpods.rs` verbinden / connecting ·
`karte.rs`, `malen.rs` Karte / card · `taskleiste.rs` Symbol / icon · `setup*.rs`, `updates.rs` · `bin/streamdeck.rs`, `kachel.rs` Plugin

## Geprüft und offen / Tested and open

Geprüft: Pegel gegen die C#-Version, auch an AirPods; Bilder; Bedienung der Karte; Absenken; Plugin; Einrichten, Reparieren, Entfernen.
AirPods verbinden und trennen klappt, bisher aber nur an einem PC mit einem Paar AirPods geprüft.

Tested: levels against the C# version, also on AirPods; pictures; card controls; lowering; plugin; setup, repair, remove.
Connecting and disconnecting AirPods works, but so far on one PC with one pair only.

## Lizenz / License

[LICENSE.md](../LICENSE.md). Bausteine / crates: `windows`, `windows-core`, `windows-numerics`, `serde_json`, `base64`, `tungstenite`, `zip`
(MIT oder/or Apache-2.0), alle weiteren in / all others in `Cargo.lock`.
