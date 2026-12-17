# Changelog

Alle nennenswerten Änderungen an G19Screen werden hier festgehalten.

Das Format folgt [Keep a Changelog](https://keepachangelog.com/de/1.1.0/),
die Versionsnummern folgen [Semantic Versioning](https://semver.org/lang/de/).

## [Unveröffentlicht]

### Hinzugefügt

- IddCx-Treiber `G19ScreenDriver` (UMDF): meldet einen Monitor „G19 LCD“ mit
  320×240 Pixeln (Rückfallebene 640×480) an und übergibt höchstens 30 Bilder
  pro Sekunde über Shared Memory.
- `g19screen-service`: holt die Bilder und schickt sie an die G19, skaliert bei
  Bedarf und verbindet sich nach Trennung automatisch neu.
- `g19screen-setup`: legt das virtuelle Anzeigegerät an bzw. entfernt es.
- Crate `g19screen-ipc` (Bildübergabe mit Seqlock, getestet) und `g19-usb`
  (USB-Code aus `g19ctl` ausgelagert).
- Skalierung beliebiger Bildgrößen auf 320×240 in `g19-protocol`.
- CI baut ein testsigniertes Treiberpaket.

- Crate `g19-protocol`: Bildformat (RGB565, spaltenweise, 512-Byte-Kopf),
  Auswertung der G-, M- und L-Tasten, Steuerbefehle für Display-Helligkeit,
  Tastenbeleuchtung und M-LEDs, mit Unit-Tests.
- Testwerkzeug `g19ctl` mit den Befehlen `info`, `test`, `fill`, `image`,
  `brightness`, `backlight` und `keys`.
- Automatischer Build, Clippy, Formatprüfung und Tests unter Windows per
  GitHub Actions.
- README mit Einrichtung von WinUSB, Bedienungsanleitung und technischem
  Hintergrund.
- `g19ctl keys --raw` gibt die rohen Tasten-Reports zur Fehlersuche aus.
- Lizenz: AGPL-3.0-or-later.

### Behoben

- Die Beleuchtungstaste wurde nach dem ersten G-/M-Tastendruck dauerhaft als
  gedrückt gemeldet. Ursache: Das Statusbit `0x40` ist im Ruhezustand immer
  gesetzt; erkannt wird jetzt nur noch Bit `0x08`.
- `THIRD_PARTY_NOTICES.md`, Abschnitt „Credits und Fremdprojekte“ in der
  README sowie SPDX- und Herkunftshinweise in allen Quelldateien.

[Unveröffentlicht]: https://github.com/vulture20/G19Screen/commits/main
