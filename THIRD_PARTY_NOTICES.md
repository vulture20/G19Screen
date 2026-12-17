# Hinweise zu Fremdprojekten (Third-Party Notices)

G19Screen steht als Gesamtwerk unter der
[GNU Affero General Public License 3.0 oder neuer](LICENSE) (`AGPL-3.0-or-later`).
Es baut auf den folgenden Projekten auf. Deren Lizenzen sind mit der AGPL-3.0
vereinbar:

- **MIT** ist eine freizügige Lizenz. MIT-Code darf in ein AGPL-Projekt
  übernommen werden, solange der Copyright- und Lizenzhinweis erhalten bleibt.
- **GPL-3.0** erlaubt in Abschnitt 13 ausdrücklich die Kombination mit Code
  unter AGPL-3.0. Übernommene GPL-Teile behalten ihre GPL-3.0, für das
  Gesamtwerk gilt zusätzlich die AGPL-3.0.

## g19daemon

- Quelle: https://github.com/mortendynamite/g19daemon
- Lizenz: GNU General Public License 3.0 oder neuer (`GPL-3.0-or-later`)
- Copyright (C) 2014 die g19daemon-Mitwirkenden
- Übernommen: das USB-Protokoll der G19 (Bildkopf und Bildformat, Endpunkte,
  Auswertung der G-, M- und L-Tasten, Steuerbefehle für Helligkeit,
  Tastenbeleuchtung und M-LEDs), neu umgesetzt in Rust in
  `crates/g19-protocol` und `crates/g19ctl/src/device.rs`.

## libg19

- Autor: James Geboski
- Lizenz: GNU General Public License 3.0 oder neuer (`GPL-3.0-or-later`)
- Copyright (C) 2010-2012 James Geboski
- Übernommen (über g19daemon): der 512-Byte-Bildkopf (`hdata`), in
  `crates/g19-protocol/src/frame.rs`.

Der vollständige Text der GPL-3.0 steht unter
https://www.gnu.org/licenses/gpl-3.0.html. Die AGPL-3.0 in [LICENSE](LICENSE)
enthält in Abschnitt 13 die Regelung zur Kombination.

## virtual-display-rs

- Quelle: https://github.com/MolotovCherry/virtual-display-rs
- Lizenz: MIT
- Copyright (c) 2024 Cherry
- Übernommen:
  - `crates/wdf-umdf-sys` und `crates/wdf-umdf` unverändert bis auf Formatierung, Lint-Ausnahmen, eine bindgen-Sperrliste für C-Laufzeitfunktionen und die
    Cargo-Manifeste (weiterhin MIT, siehe `LICENSE-MIT` in den Ordnern)
  - `crates/g19screen-driver/src/helpers.rs`, `direct_3d_device.rs` und
    `swap_chain_processor.rs` (MIT, ergänzt um die Bildübergabe)
  - Aufbau von `entry.rs`, `callbacks.rs`, `context.rs`, der Basis-EDID in
    `edid.rs` und der INF-Datei

Lizenztext:

```
MIT License

Copyright (c) 2024 Cherry

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Inter (Schrift)

- Quelle: https://github.com/rsms/inter
- Lizenz: SIL Open Font License 1.1 (`OFL-1.1`)
- Copyright (c) 2016-2023 The Inter Project Authors
- Übernommen: die Schriftschnitte Regular und SemiBold, unverändert in
  `crates/g19screen-applets/fonts/` und in `g19screen-service.exe`
  eingebettet. Der vollständige Lizenztext liegt in
  `crates/g19screen-applets/fonts/OFL.txt`. Die OFL erlaubt das Einbetten in
  Software unter beliebiger Lizenz; die Schrift selbst bleibt unter der OFL.
