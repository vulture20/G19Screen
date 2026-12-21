# Changelog

Alle nennenswerten Änderungen an G19Screen werden hier festgehalten.

Das Format folgt [Keep a Changelog](https://keepachangelog.com/de/1.1.0/),
die Versionsnummern folgen [Semantic Versioning](https://semver.org/lang/de/).

## [Unveröffentlicht]

## [0.7.1] - 2026-12-21

### Behoben

- GPU: Last und belegter Grafikspeicher blieben bei NVIDIA-Karten weiterhin
  leer. Beide Werte kommen bei NVIDIA jetzt wie Temperatur und Leistung von
  NVML, das auch im Dienst zuverlässig liefert. Liefern die
  Leistungsindikatoren keinen Speicherwert, steht dort „–“ statt 0 GB
  ([#18](https://github.com/vulture20/G19Screen/issues/18)).

## [0.7.0] - 2026-12-18

### Hinzugefügt

- Automatische Update-Suche: Der Tasten-Helfer sucht eine Minute nach der
  Anmeldung und danach alle 4 Stunden nach einer neuen Version. Findet er
  eine, zeigt er eine Windows-Benachrichtigung und ein Symbol im
  Infobereich; ein Klick öffnet die Seite „Updates“ der Einstellungen und
  sucht dort gleich. Jede Version wird je Anmeldung nur einmal gemeldet.
- Einstellungen, Seite „Updates“: Schalter „Automatisch nach Updates suchen“
  (standardmäßig an, wird sofort gespeichert). In `config.toml` steht er als
  `[updates] automatisch`.

### Behoben

- Einstellungen: „Bei Claude anmelden“ und „Seite erneut öffnen“ öffneten nur
  den Ordner „Dokumente“ statt der Anmeldeseite im Browser. Webseiten und
  Ordner werden jetzt direkt über die Windows-Shell geöffnet.
- GPU: Die Last blieb leer („–“, kein Verlauf). Die Auslastung wird jetzt aus
  Rohwerten je Engine-Instanz selbst berechnet; Instanzen von Prozessen, die
  gerade enden oder neu sind, fallen einzeln weg, statt den ganzen Zähler
  ungültig zu machen. Kommen beim Lesen Instanzen hinzu, wird mit größerem
  Puffer wiederholt ([#18](https://github.com/vulture20/G19Screen/issues/18)).

## [0.6.1] - 2026-12-17

### Geändert

- Claude-Nutzung: eigene Anmeldung bei Claude in den Einstellungen des
  Applets („Bei Claude anmelden“, Code aus dem Browser einfügen,
  „Abmelden“). Funktioniert ohne Claude Code, also auch mit der
  Claude-Desktop-App. Die Tokens liegen nur im Benutzerprofil
  (`%LOCALAPPDATA%\G19Screen\claude-anmeldung.json`) und werden vom
  Tasten-Helfer selbst erneuert. Die Anmeldung von Claude Code dient nur noch
  als Ersatz ([#19](https://github.com/vulture20/G19Screen/issues/19)).

### Behoben

- Das Einstellungsfenster zeigt in der Taskleiste das G19Screen-Symbol.
  Einstellungen, Setup und Tasten-Helfer tragen das Symbol jetzt in der EXE.
- Das Einstellungsfenster öffnet sich über die Menü-Taste der G19 im
  Vordergrund statt hinter dem aktiven Fenster. Das gilt auch für Programme,
  die eine G-Taste startet.
- Startmenü: „G19Screen-Einstellungen“ und „Nach Updates suchen“ haben das
  richtige Symbol.
- Einstellungen: Einfügen aus der Zwischenablage funktioniert wieder in allen
  Feldern, und die Links unter „Info“ öffnen sich. Hinweise zu Textfeldern
  stehen sichtbar unter dem Feld, verdeckte Felder lassen sich mit „Zeigen“
  aufdecken. „Termine“ nimmt mehrere Kalender-Adressen durch Semikolon
  getrennt ([#22](https://github.com/vulture20/G19Screen/issues/22)).
- Einstellungen: Die Seiten „Applets“, „Anzeige“, „Updates“ und „Info“ sowie
  der Dialog mit den Einstellungen eines Applets bekommen einen Scrollbalken,
  wenn der Inhalt nicht ins Fenster passt
  ([#23](https://github.com/vulture20/G19Screen/issues/23)).

## [0.6.0] - 2026-12-17

### Hinzugefügt

- Plugin-Schnittstelle: Plugins können die Tastenbeleuchtung vorübergehend
  färben (`beleuchtung`, gilt 5 Sekunden ab dem Senden) und ihr Applet nach
  vorn holen (`zeigen`), auch vom Desktop aus.
- Plugin „Timer“ (mitgeliefert): Countdown, Stoppuhr mit Zwischenzeiten und
  Pomodoro. Bei Ablauf blinkt die Tastenbeleuchtung in der eingestellten
  Farbe und das Applet kommt nach vorn; jede Taste beendet den Alarm.
- Plugin „Abfahrten“ (mitgeliefert): die nächsten Abfahrten an einer oder
  mehreren Haltestellen mit Linie, Ziel, Gleis, Verspätung und Ausfällen.
  Daten von Transitous; optionaler Fußweg blendet nicht mehr erreichbare
  Abfahrten aus.
- Plugin „Spritpreise“ (mitgeliefert): aktuelle Preise der Tankstellen im
  Umkreis über Tankerkönig, günstigste hervorgehoben; Sorte und Sortierung
  am Display umschaltbar, ohne erneute Abfrage.

## [0.5.0] - 2026-12-17

### Hinzugefügt

- Plugin „Jetzt läuft“ (mitgeliefert): Titel, Interpret, Album, Cover und
  Fortschritt der laufenden Wiedergabe aus allen Programmen, die Windows ihre
  Wiedergabe melden. OK pausiert, Links/Rechts springt zum vorigen/nächsten
  Titel, Hoch/Runter wechselt zwischen mehreren Programmen.
- Plugin „Netzwerk“ (mitgeliefert): Empfangen und Senden mit Verlauf der
  letzten Minute, Ping (ICMP, ohne Administratorrechte), lokale und auf
  Wunsch öffentliche IP-Adresse. Adapter, Einheit und Ping-Ziel einstellbar.
- Plugin „Termine“ (mitgeliefert): die nächsten Termine aus einem oder
  mehreren Kalendern im iCalendar-Format (Google, Outlook, iCloud, Nextcloud
  oder Datei), nach Tagen gruppiert, mit Wiederholungen, Ausnahmen,
  verschobenen Einzelterminen, Zeitzonen (auch Windows-Namen aus Outlook)
  und ganztägigen Terminen.
- Plugin „Home Assistant“ (mitgeliefert): Zustände gewählter Entitäten über
  die REST-Schnittstelle; Hoch/Runter wählt, OK schaltet Lampen, Schalter,
  Rollläden und mehr oder löst Szenen, Skripte und Knöpfe aus. Schlösser
  werden bewusst nicht geschaltet. Fragt nur ab, solange es zu sehen ist.

## [0.4.0] - 2026-12-17

### Hinzugefügt

- Plugin-Schnittstelle: Applets als eigene Programme in beliebiger Sprache.
  Ein Plugin beschreibt sich in `plugin.toml` (Name, Programm, Einstellungen)
  und tauscht mit G19Screen Zeilen JSON über Standardein- und -ausgabe aus:
  Start mit Einstellungen, Tasten, Sichtbarkeit hin, Bildschirminhalt aus
  Text, Werten, Balken, Verläufen, Bildern und Spalten zurück. Der
  Tasten-Helfer startet Plugins nur, solange sie in der Applet-Liste stehen,
  und startet abgestürzte mit wachsender Pause neu. Anleitung mit Beispiel
  in `docs/plugins.md`, Bibliothek für Rust in `crates/g19screen-plugin`.
- Einstellungen: Plugins erscheinen wie eingebaute Applets beim Hinzufügen
  und mit ihren Einstellungen; Knopf „Ordner für eigene Plugins“ und Anzeige
  fehlerhafter `plugin.toml`.
- Plugin „Wetter“ (mitgeliefert): aktuelles Wetter mit Symbol, gefühlter
  Temperatur, Feuchte und Wind sowie die nächsten Stunden; OK wechselt zur
  Vorhersage der nächsten Tage. Daten von Open-Meteo ohne Anmeldung; Ort,
  Einheit und Abrufabstand einstellbar.
- Installer: verpackt und signiert mitgelieferte Plugins, beendet laufende
  Plugins vor einem Update und entfernt bei der Deinstallation auch deren
  Daten.

## [0.3.0] - 2026-12-17

### Hinzugefügt

- Applet „GPU“: Name, Last mit Verlauf der letzten Minute und Grafikspeicher
  für Karten aller Hersteller (über DXGI und die Windows-Leistungsindikatoren,
  wie im Task-Manager). Bei NVIDIA zusätzlich Temperatur, Leistung und
  Lüfter über NVML. Bei mehreren Karten in den Applet-Einstellungen wählbar.
  Neu in der Standardliste.
- Applet „OctoPrint“: Zustand des 3D-Druckers, Datei, Fortschritt, Restzeit
  und Uhrzeit des Druckendes, Temperaturen von Düse und Bett. Adresse (http
  oder https), API-Schlüssel, Abfrageabstand und, für selbst signierte
  Zertifikate, „Zertifikat nicht prüfen“ in den Applet-Einstellungen. Fragt
  nur ab, solange es zu sehen ist, in einem eigenen Thread.
- Applet „Claude“: Auslastung des Claude-Abos im 5-Stunden-Fenster und in der
  Woche (bei Bedarf auch Opus) mit Zeitpunkt des Zurücksetzens. Abgefragt vom
  Tasten-Helfer mit der Anmeldung von Claude Code über den inoffiziellen
  Endpunkt, den auch `/usage` nutzt; der Dienst liest nur die Prozentwerte aus
  `%ProgramData%\G19Screen\claude-nutzung.json`. Abfrageabstand einstellbar
  (Standard 5 Minuten).

## [0.2.0] - 2026-12-17

### Hinzugefügt

- Einstellungen je Applet: Knopf „Einstellungen“ neben jedem Applet im
  Einstellungsfenster, gespeichert in `[applet.<name>]` in der config.toml.
  Uhr: Sekundenbalken und Datumsformat (lang, kurz, aus). System: Balken je
  CPU-Kern. Änderungen wirken ohne Neustart, das angezeigte Applet bleibt.
- Applets: Das Display zeigt wahlweise den Desktop oder Applets. Erste
  Applets: „Uhr“ und „System“ (CPU gesamt und je Kern, Temperatur,
  Arbeitsspeicher, Laufzeit). Auf Wunsch wechseln sie automatisch.
- Tasten am Display: Home schaltet zwischen Desktop und Applets um, Menü
  öffnet die Einstellungen, Zurück wechselt das Applet, Pfeiltasten und OK
  bedienen das Applet.
- G-Tasten frei belegbar mit Tastenkürzeln, Text oder dem Öffnen von
  Programmen, Dateien und Webseiten, in drei Profilen (M1–M3). Die M-LED
  zeigt das aktive Profil. Ausgeführt vom neuen Tasten-Helfer
  `g19screen-agent.exe`, der bei jeder Anmeldung startet.
- Einstellungsfenster `g19screen-settings.exe` mit den Seiten G-Tasten,
  Anzeige, Applets (hinzufügen, entfernen, ein-/ausschalten, Reihenfolge,
  automatischer Wechsel), Updates und Info (Autor, Lizenz, Credits).
- Tastenbeleuchtung: Farbe und Helligkeit in den Einstellungen wählbar.
- Einstellungsdatei `%ProgramData%\G19Screen\config.toml`; Änderungen wirken
  ohne Neustart. Die Gruppe „Benutzer“ darf sie bearbeiten.
- Der Dienst liest jetzt auch die Tasten der G19. Fehlt WinUSB für das
  Tasten-Interface, läuft er wie bisher nur mit Anzeige weiter.
- Zeitstempel im Dienst-Protokoll in lesbarer Ortszeit.
- Neue Crates: `g19screen-applets` (Zeichenfläche mit tiny-skia,
  eingebettete Schrift Inter unter OFL-1.1), `g19screen-config`,
  `g19screen-agent`, `g19screen-settings` (egui) und `g19screen-update`.
- Icon und Banner (`assets/`), verwendet in README, Installer und
  Deinstallationseintrag.

### Geändert

- Veröffentlichen baut nicht mehr neu: Der neue Workflow „Veröffentlichen“
  übernimmt den signierten Installer aus dem CI-Lauf auf `main`. Pull
  Requests, die nur Texte ändern, lösen keinen Windows-Build mehr aus, und
  das Testwerkzeug wird nur noch einmal gebaut.
- Die Deinstallation entfernt auch `install.log` und den dann leeren
  Programmordner sowie den Tasten-Helfer.

## [0.1.0] - 2026-12-17

### Hinzugefügt

- Installer (Inno Setup): trägt das Signaturzertifikat ein, richtet WinUSB für
  die G19 ein, installiert den Anzeigetreiber und startet den Dienst. Bei einem
  Update wird der alte Dienst vorher angehalten. Die Deinstallation räumt
  Dienst, Gerät, Treiberpakete und Zertifikat wieder ab.
- `g19screen-service` läuft als Windows-Dienst „G19Screen“ (Autostart) und
  protokolliert nach `%ProgramData%\G19Screen\service.log`. Neue Befehle
  `install-service` und `uninstall-service`.
- `G19WinUSB.inf`: eigener, signierter WinUSB-Treiber für Display- und
  Tasten-Interface der G19. Zadig ist nicht mehr nötig.
- `g19screen-setup update`: sucht bei GitHub nach einer neuen Version, lädt den
  Installer, prüft die SHA-256-Summe und startet ihn. Im Startmenü als „Nach
  Updates suchen“.
- `New-SigningCert.ps1` erzeugt das dauerhafte, selbst signierte
  Signaturzertifikat. Die CI signiert damit, sobald es als Secret hinterlegt
  ist.
- Ein Tag `v*` baut Installer und ZIP-Paket und legt automatisch eine
  GitHub-Veröffentlichung mit den Notizen aus diesem CHANGELOG an.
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

[Unveröffentlicht]: https://github.com/vulture20/G19Screen/compare/v0.7.1...HEAD
[0.7.1]: https://github.com/vulture20/G19Screen/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/vulture20/G19Screen/compare/v0.6.1...v0.7.0
[0.6.1]: https://github.com/vulture20/G19Screen/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/vulture20/G19Screen/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/vulture20/G19Screen/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/vulture20/G19Screen/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/vulture20/G19Screen/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/vulture20/G19Screen/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/vulture20/G19Screen/releases/tag/v0.1.0
