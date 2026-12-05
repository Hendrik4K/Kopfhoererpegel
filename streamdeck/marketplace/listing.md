# Elgato Marketplace listing (copy into Maker Console)

Pictures in this folder are generated: `kopfhoererpegel-streamdeck.exe --store marketplace`
(thumbnail.png + galerie-1..3.png, 1920 x 960). App icon: `bilder/plugin.png` / `plugin@2x.png` (256 / 512).

## Name
Headphone Level

## Description (max. 1,500 characters)
Plain text, no repeats of what has its own field (links, price, release notes). Review 05.12.2026 asked to remove
redundant information: the GitHub/price paragraph and the second iPhone comparison went out.

See how loud your AirPods are, live on your Stream Deck. The key shows the current level in dB(A) with a clear status and flashes red when it gets very loud, so you notice it even while gaming or streaming. Press the key to see the last 60 seconds at a glance.

- Live level in dB(A) with status: OK, Loud (from 80 dB), Very loud (from 90 dB)
- 18-segment bar from 20 to 110 dB, the front segments pulse with the beat
- History: one bar per second in the status colour, with a dashed line at 80 dB

How it works: the plugin reads the audio Windows sends to your AirPods (passive loopback, so they stay in music mode), applies A-weighting, averages over one second and adds the AirPods volume. The level is calculated from the signal, not measured in the ear, so treat it as a guide, not a medical measurement.

Requirements: Windows 10 or 11 and AirPods (any model) connected via Bluetooth.

AirPods is a trademark of Apple Inc. This plugin is not affiliated with or endorsed by Apple.

## Additional links
- Source & free download: https://github.com/Hendrik4K/Kopfhoererpegel
- Support / issues: https://github.com/Hendrik4K/Kopfhoererpegel/issues

## Price
0.99 EUR. Maker Console asks for the net price: check in the preview what buyers will pay incl. VAT
(roughly 0.83 EUR net gives 0.99 EUR with 19 % VAT).

## Keywords
AirPods, headphones, hearing, volume, dB, decibel, sound level, loudness, audio, health

## Category
Audio

## Release notes 1.0.0
First release: live dB level of your AirPods with status, beat bar, red warning flash and 60-second history.
