<p align="center"><img src="assets/banner.png" alt="G19Screen – Das Display der Logitech G19 als Windows-Monitor" width="100%"></p>

# G19Screen

**Das Display der Logitech G19 als ganz normaler Windows-Monitor.**

G19Screen ist ein freier Windows-Treiber in Rust. Ziel ist, dass das
320×240-Farbdisplay der Logitech-Tastatur G19 in Windows als zusätzlicher
Bildschirm erscheint. Später lassen sich darauf Applets anzeigen, z. B.
CPU-/GPU-Last und -Temperatur oder der Druckfortschritt von OctoPrint, und die
G-, M- und L-Tasten können frei belegt werden.

> ⚠️ **Projektstatus: frühe Entwicklung.** Display als Monitor, Applets,
> G-Tasten, Einstellungsfenster und Plugins funktionieren. Weitere Plugins
> folgen.

## Inhalt

- [Funktionen und Fahrplan](#funktionen-und-fahrplan)
- [Voraussetzungen](#voraussetzungen)
- [Installation](#installation)
- [Applets und Display-Tasten](#applets-und-display-tasten)
- [G-Tasten belegen](#g-tasten-belegen)
- [Einstellungen](#einstellungen)
- [Fehlersuche](#fehlersuche)
- [Benutzung von g19ctl](#benutzung-von-g19ctl)
- [Aus dem Quellcode bauen](#aus-dem-quellcode-bauen)
- [Neue Version veröffentlichen](#neue-version-veröffentlichen)
- [Projektaufbau](#projektaufbau)
- [Technischer Hintergrund](#technischer-hintergrund)
- [Lizenz und Danksagung](#lizenz-und-danksagung)

## Funktionen und Fahrplan

| Schritt | Inhalt | Stand |
|---|---|---|
| 1 | Fundament: Protokoll-Bibliothek, Testwerkzeug `g19ctl` (Bilder senden, Tasten lesen, Helligkeit, Beleuchtung), automatischer Build | ✅ fertig |
| 2 | IddCx-Treiber (UMDF): Das Display erscheint als Monitor in Windows, Hintergrunddienst überträgt das Bild | ✅ fertig (auf echter G19 getestet, ca. 20 Bilder/s) |
| 3 | Windows-Dienst, Installer mit selbst signiertem Zertifikat und WinUSB-Treiber, Update-Funktion, automatische GitHub-Releases | ✅ fertig |
| 4 | Umschalten Desktop/Applets, erste Applets (4a) · Tastenbelegung und Einstellungsfenster (4b) · Einstellungen je Applet, Applets für GPU, OctoPrint und Claude-Nutzung (4c) · Plugin-Schnittstelle (4d) | 🚧 in Arbeit |

## Voraussetzungen

- Logitech G19 oder G19s (USB-ID `046D:C229` für den Display-Teil)
- Windows 10 oder 11, 64 Bit

## Installation

### 1. Installer herunterladen

Unter [Releases](https://github.com/vulture20/G19Screen/releases) die neueste
`G19Screen-Setup-<Version>.exe` herunterladen.

> Solange es noch keine Veröffentlichung gibt, liegt der Installer jedes
> CI-Laufs unter [Actions](https://github.com/vulture20/G19Screen/actions) im
> Artefakt `g19screen-installer`. Diese Testbuilds sind mit einem
> wechselnden Testzertifikat signiert.

### 2. Installer ausführen

1. Logitech Gaming Software bzw. G HUB beenden.
2. Den Installer starten und die Administratorrechte bestätigen. Weil
   G19Screen kein gekauftes Zertifikat hat, zeigt Windows SmartScreen eventuell
   „Der Computer wurde durch Windows geschützt“. Dann auf **Weitere
   Informationen → Trotzdem ausführen** klicken.
3. Den Schritten folgen. Die Option **WinUSB-Treiber für die G19 einrichten**
   angehakt lassen, außer WinUSB ist schon (z. B. mit Zadig) eingerichtet.

Der Installer erledigt dann alles Weitere:

- Er trägt das G19Screen-Zertifikat unter *Vertrauenswürdige
  Stammzertifizierungsstellen* und *Vertrauenswürdige Herausgeber* des
  Computers ein, damit Windows die selbst signierten Treiber lädt.
- Er richtet WinUSB für das Display- und das Tasten-Interface der G19 ein
  (USB-ID `046D:C229`). Die normale Tastatur (`046D:C228`) bleibt unberührt.
- Er legt das virtuelle Anzeigegerät an und installiert den Anzeigetreiber.
- Er trägt den Dienst **G19Screen** ein, der beim Hochfahren automatisch
  startet und das Bild zur G19 überträgt.

In den Windows-Anzeigeeinstellungen erscheint danach ein weiterer Bildschirm
„G19 LCD“ mit 320×240 Pixeln. Dort lässt er sich wie jeder andere Monitor
anordnen.

> Hinweis: Solange WinUSB eingetragen ist, kann die Logitech-Software das
> Display und die G-Tasten nicht nutzen.

### Updates

Im Einstellungsfenster unter **Updates** (oder im Startmenü unter
**G19Screen → Nach Updates suchen**) prüft G19Screen, ob es eine neuere
Version gibt, lädt den Installer herunter, prüft seine Prüfsumme
und startet ihn. Dasselbe geht in der Eingabeaufforderung:

```bat
"%ProgramFiles%\G19Screen\g19screen-setup.exe" update          :: suchen und installieren
"%ProgramFiles%\G19Screen\g19screen-setup.exe" update --check  :: nur nachsehen
```

Ein Update stoppt den Dienst, ersetzt die Dateien und aktualisiert die
Treiber. Einstellungen und das Gerät bleiben erhalten.

Außerdem sucht G19Screen kurz nach der Anmeldung an Windows und danach alle
4 Stunden selbst nach einer neuen Version. Findet es eine, erscheint eine
Windows-Benachrichtigung und ein G19Screen-Symbol im Infobereich der
Taskleiste; ein Klick darauf öffnet die Seite **Updates**. Abschalten lässt
sich das dort mit **Automatisch nach Updates suchen** (in `config.toml`:
`[updates] automatisch = false`).

### Deinstallation

Über **Einstellungen → Apps → G19Screen → Deinstallieren** (oder im Startmenü
**G19Screen deinstallieren**). Dabei werden Dienst, Tasten-Helfer,
Anzeigegerät, Treiberpakete und das Zertifikat wieder entfernt, ebenso
`install.log` und der dann leere Programmordner. Deine Einstellungen in
`C:\ProgramData\G19Screen` bleiben für eine spätere Installation erhalten. Danach die G19 einmal neu
einstecken, damit Windows wieder seinen Standardtreiber verwendet.

### Wo liegt was?

| Ort | Inhalt |
|---|---|
| `C:\Program Files\G19Screen\` | Programme, Treiberpaket, Zertifikat, `install.log` |
| `C:\ProgramData\G19Screen\service.log` | Protokoll des Dienstes (im Startmenü: *Dienst-Protokoll*) |
| `C:\ProgramData\G19Screen\config.toml` | Einstellungen |
| `C:\ProgramData\G19Screen\uninstall.log` | Protokoll der Deinstallation |
| `%LOCALAPPDATA%\G19Screen\agent.log` | Protokoll des Tasten-Helfers |

## Applets und Display-Tasten

Neben dem Desktop kann das Display **Applets** zeigen. Bedient wird es mit
den Tasten rund ums Display:

| Taste | Wirkung |
|---|---|
| **Home** | zwischen Desktop und Applets umschalten |
| **Menü** | Einstellungsfenster öffnen |
| **Zurück** | nächstes aktives Applet |
| **Pfeiltasten, OK** | Bedienung im Applet (Uhr: OK schaltet die Sekunden ein und aus) |

Auf Wunsch wechseln die Applets automatisch, z. B. alle 10 Sekunden. Jeder
Tastendruck startet die Wartezeit neu.

Eingebaute Applets:

| Name | Zeigt |
|---|---|
| Uhr | Uhrzeit, Fortschritt der Minute und Datum |
| System | CPU-Last gesamt und je Kern, CPU-Temperatur (falls Windows sie liefert), Arbeitsspeicher, Laufzeit |
| GPU | Name, Last mit Verlauf der letzten Minute, Grafikspeicher; bei NVIDIA zusätzlich Temperatur, Leistung und Lüfter |
| OctoPrint | Zustand des 3D-Druckers, Datei, Fortschritt, Restzeit, Uhrzeit des Druckendes, Temperatur von Düse und Bett |
| Claude | Auslastung deines Claude-Abos im 5-Stunden-Fenster und in der Woche, jeweils mit Zeitpunkt des Zurücksetzens |

Applets mit eigenen Einstellungen haben in den Einstellungen auf der Seite
**Applets** einen Knopf **Einstellungen**:

| Applet | Einstellungen |
|---|---|
| Uhr | Sekundenbalken ein/aus; Datum lang („Donnerstag, 17. Dezember 2026“), kurz („Do, 17.12.2026“) oder aus |
| System | Balken je CPU-Kern ein/aus |
| GPU | welche Grafikkarte (bei mehreren; 1 = die mit dem meisten Grafikspeicher) |
| OctoPrint | Adresse (z. B. `http://octopi.local` oder `https://…`), API-Schlüssel, Abfrageabstand, Zertifikatsprüfung |
| Claude | Abfrageabstand (Standard 5 Minuten) |

**OctoPrint einrichten:** Das Applet über **Hinzufügen** aufnehmen und unter
**Einstellungen** die Adresse und einen API-Schlüssel eintragen. Den Schlüssel
erzeugst du in OctoPrint unter *Einstellungen → Application Keys*. Abgefragt
wird nur, solange das Applet zu sehen ist. `http://` und `https://` gehen
beide. OctoPi nutzt für https ein selbst signiertes Zertifikat; dafür gibt es
die Einstellung **Zertifikat nicht prüfen** (nur im eigenen Heimnetz
verwenden). Der Schlüssel steht im Klartext in `config.toml`, die alle
Benutzer dieses PCs lesen können.

**Claude-Nutzung:** Voraussetzung ist ein Claude-Abo (Pro oder Max). Füge das
Applet hinzu und öffne seine **Einstellungen**. Dort startet **Bei Claude
anmelden** die Anmeldeseite von Claude im Browser. Nach „Autorisieren“ zeigt
Claude einen Code; kopiere ihn in das Feld und klicke **Bestätigen**. Das
funktioniert auch, wenn du nur die Claude-Desktop-App nutzt.

Die Anmeldung (Zugangs- und Erneuerungsschlüssel) liegt nur in deinem
Benutzerprofil unter `%LOCALAPPDATA%\G19Screen\claude-anmeldung.json`, nicht
in der für alle lesbaren `config.toml`. Der Tasten-Helfer erneuert den
Zugangsschlüssel selbst, fragt die Nutzung ab und legt nur die Prozentwerte in
`%ProgramData%\G19Screen\claude-nutzung.json` ab. **Abmelden** in denselben
Einstellungen löscht die Anmeldung. Ohne eigene Anmeldung nutzt G19Screen wie
bisher die Anmeldung von Claude Code (`%USERPROFILE%\.claude\.credentials.json`),
falls vorhanden.

> Hinweis: Anthropic bietet für die Abo-Nutzung keine offizielle
> Schnittstelle. Das Applet nutzt denselben Endpunkt wie `/usage` in Claude
> Code. Ändert Anthropic ihn, kann das Applet ohne Vorwarnung ausfallen.

<p align="center">
  <img src="assets/applet-uhr.png" alt="Applet Uhr" width="320">
  <img src="assets/applet-system.png" alt="Applet System" width="320">
  <img src="assets/applet-gpu.png" alt="Applet GPU" width="320">
  <img src="assets/applet-octoprint.png" alt="Applet OctoPrint" width="320">
  <img src="assets/applet-claude.png" alt="Applet Claude" width="320">
</p>

### Plugins

Plugins sind Applets als eigene Programme. Sie erscheinen in den
Einstellungen wie die eingebauten Applets und lassen sich genauso
hinzufügen und einstellen. Gestartet werden sie vom Tasten-Helfer, und zwar
nur, solange sie in der Applet-Liste stehen.

Mitgelieferte Plugins:

| Name | Zeigt | Einstellungen |
|---|---|---|
| Abfahrten | die nächsten Abfahrten an einer Haltestelle mit Linie, Ziel, Gleis (Gleiswechsel hervorgehoben), Abfahrt in Minuten und Verspätung; Ausfälle werden markiert. **Hoch/Runter** wechselt zwischen mehreren Haltestellen. Daten von [Transitous](https://transitous.org/sources/) | Haltestellen (mit Semikolon getrennt), Fußweg (blendet Unerreichbares aus), Abfrageabstand |
| Home Assistant | Zustände gewählter Entitäten (Lampen mit Helligkeit, Schalter, Sensoren mit Einheit, Rollläden, Anwesenheit …); **Hoch/Runter** wählt, **OK** schaltet Lampen, Schalter, Rollläden usw. oder löst Szenen, Skripte und Knöpfe aus. Schlösser werden bewusst nicht geschaltet | Adresse, Zugriffstoken, Entitäten, Abfrageabstand, Zertifikatsprüfung |
| Jetzt läuft | Titel, Interpret, Album und Cover der laufenden Wiedergabe mit Fortschritt; funktioniert mit allen Programmen, die Windows ihre Wiedergabe melden (Spotify, Browser, Medienwiedergabe, VLC …). **OK** pausiert, **Links/Rechts** springt zum vorigen/nächsten Titel, **Hoch/Runter** wechselt bei mehreren Programmen | Cover ein/aus, Steuerung mit den Tasten ein/aus |
| Netzwerk | Empfangen und Senden mit Verlauf der letzten Minute, Ping mit Laufzeit, lokale und auf Wunsch öffentliche IP-Adresse; **OK** wechselt den Verlauf zwischen Empfangen und Senden | Adapter (leer: der mit dem meisten Verkehr), Bit/s oder Byte/s, Ping-Ziel, öffentliche IP ein/aus (fragt dann alle 10 Minuten api.ipify.org) |
| Spritpreise | aktuelle Preise der Tankstellen im Umkreis wie an der Zapfsäule, die günstigste hervorgehoben, mit Entfernung und Straße (nur Deutschland). **Links/Rechts** wechselt die Sorte, **OK** sortiert nach Preis oder Entfernung, **Hoch/Runter** blättert. Daten von [Tankerkönig](https://creativecommons.tankerkoenig.de) (CC BY 4.0) | API-Schlüssel, Ort oder Koordinaten, Umkreis, Sorte, geschlossene zeigen, Abrufabstand (mindestens 5 Minuten) |
| Termine | die nächsten Termine nach Tagen, laufende mit Endzeit, bald beginnende hervorgehoben; mehrere Kalender in eigenen Farben. Versteht Wiederholungen, Ausnahmen, verschobene Einzeltermine und ganztägige Termine. **Hoch/Runter** blättert | Kalender-Adressen (ICS, auch `webcal://`, oder Pfad zu einer `.ics`-Datei), Zeitraum in Tagen, Abrufabstand |
| Timer | Countdown, Stoppuhr mit Zwischenzeiten und Pomodoro (Arbeiten, kurze und lange Pause). Läuft etwas ab, blinkt die Tastenbeleuchtung und das Applet kommt nach vorn. **Links/Rechts** wechselt die Betriebsart, **OK** startet und hält an, **Hoch/Runter** stellt die Countdown-Dauer, **Runter** setzt im angehaltenen Zustand zurück | Countdown-Vorgabe, Pomodoro-Zeiten, Automatik, Alarmfarbe und -dauer, Applet bei Alarm zeigen |
| Wetter | aktuelles Wetter mit Symbol, Temperatur, gefühlter Temperatur, Wind und Luftfeuchte, dazu die nächsten Stunden; **OK** wechselt zur Vorhersage der nächsten Tage. Daten von [Open-Meteo](https://open-meteo.com/), ohne Anmeldung | Ort, Grad Celsius oder Fahrenheit, Abrufabstand (Standard 15 Minuten) |

**Abfahrten:** Die Daten kommen von [Transitous](https://transitous.org),
einem freien, gemeinschaftlich betriebenen Auskunftsdienst auf Basis offener
Fahrplandaten (Quellen: [transitous.org/sources](https://transitous.org/sources/)).
Er darf nur nichtkommerziell genutzt werden. Abgefragt wird nur, solange das
Applet zu sehen ist. Echtzeitdaten gibt es, wo die Verkehrsunternehmen sie
liefern.

**Spritpreise einrichten:** Du brauchst einen kostenlosen API-Schlüssel von
[Tankerkönig](https://onboarding.tankerkoenig.de). Trage ihn zusammen mit
deinem Ort (oder Koordinaten wie `48.37, 10.89`) in den Einstellungen ein.
Tankerkönig erlaubt höchstens eine Abfrage alle 5 Minuten; das Plugin fragt
nur, solange es zu sehen ist, und holt alle Sorten mit einer Abfrage.

**Termine einrichten:** Du brauchst die Adresse deines Kalenders im
iCalendar-Format. Bei Google Kalender steht sie unter *Einstellungen → dein
Kalender → Privatadresse im iCal-Format*, bei Outlook.com unter *Einstellungen
→ Freigegebene Kalender → Kalender veröffentlichen (ICS)*, bei iCloud unter
*Kalender teilen → Öffentlicher Kalender*. Diese Adressen sind wie ein
Passwort: Wer sie kennt, sieht deine Termine. Sie stehen im Klartext in
`config.toml`. Mehrere Kalender trägst du in dasselbe Feld ein, getrennt durch
ein Semikolon, z. B. `https://…/privat.ics; https://…/arbeit.ics`. Jeder
Kalender bekommt eine eigene Farbe. **Zeigen** neben dem Feld macht den Inhalt
sichtbar.

**Home Assistant einrichten:** Ein langlebiges Zugriffstoken erzeugst du in
Home Assistant über deinen Namen unten links, Reiter *Sicherheit*, ganz unten
*Token erstellen*. Die Entitäts-IDs (z. B. `light.wohnzimmer`) stehen unter
*Einstellungen → Geräte & Dienste → Entitäten*. Das Token steht im Klartext
in `config.toml` und erlaubt vollen Zugriff auf Home Assistant.

Eigene Plugins legst du in `%LOCALAPPDATA%\G19Screen\plugins` ab; der Knopf
**Ordner für eigene Plugins** auf der Seite **Applets** öffnet ihn. Wie ein
Plugin aufgebaut ist, steht mit Beispiel in der
[Plugin-Anleitung](docs/plugins.md). Plugins laufen mit deinen Rechten;
installiere nur Plugins, denen du vertraust.

<p align="center">
  <img src="assets/applet-abfahrten.png" alt="Plugin Abfahrten" width="320">
  <img src="assets/applet-home-assistant.png" alt="Plugin Home Assistant" width="320">
  <img src="assets/applet-jetzt-laeuft.png" alt="Plugin Jetzt läuft" width="320">
  <img src="assets/applet-netzwerk.png" alt="Plugin Netzwerk" width="320">
  <img src="assets/applet-spritpreise.png" alt="Plugin Spritpreise" width="320">
  <img src="assets/applet-termine.png" alt="Plugin Termine" width="320">
  <img src="assets/applet-timer.png" alt="Plugin Timer" width="320">
  <img src="assets/applet-wetter.png" alt="Plugin Wetter" width="320">
</p>

## G-Tasten belegen

G1 bis G12 lassen sich frei belegen, und zwar dreimal: Mit **M1**, **M2** und
**M3** wählst du eine von drei Belegungen, die LED der gewählten M-Taste
leuchtet. Jede G-Taste kann

- ein **Tastenkürzel** drücken, z. B. `Strg+Umschalt+M`, `Alt+F4` oder
  Medientasten wie `Wiedergabe`, `Lauter`, `Leiser`,
- einen **Text** eintippen,
- ein **Programm, eine Datei oder eine Webseite** öffnen.

Ausgeführt werden die Belegungen vom kleinen Hintergrundprogramm
`g19screen-agent.exe`, das bei jeder Anmeldung ohne Fenster startet. Der
Dienst selbst läuft abgeschottet und könnte keine Tastendrücke an deine
Programme schicken.

> Hinweis: Windows lässt keine künstlichen Tastendrücke in Programme zu, die
> mit Administratorrechten laufen. Dort wirken Tastenkürzel und Text nicht.

## Einstellungen

Alle Einstellungen erreichst du über das Fenster **G19Screen-Einstellungen**:
im Startmenü oder mit der **Menü-Taste** neben dem Display.

| Seite | Inhalt |
|---|---|
| G-Tasten | Belegung von G1–G12 für M1, M2 und M3; Kürzel lassen sich per „Aufnehmen“ einfach drücken |
| Anzeige | Helligkeit, Startansicht (Desktop oder Applets), Farbe und Helligkeit der Tastenbeleuchtung |
| Applets | Applets hinzufügen, entfernen, ein- und ausschalten, Reihenfolge, automatischer Wechsel, Einstellungen je Applet |
| Updates | nach einer neuen Version suchen und sie installieren, automatische Suche ein- und ausschalten |
| Info | Version, Autor, Lizenz, Credits und Fremdprojekte |

Nach **Speichern** übernehmen Dienst und Tasten-Helfer die Änderungen innerhalb
weniger Sekunden, ohne Neustart.

<p align="center">
  <img src="assets/applet-einstellungen.png" alt="Einstellungen eines Applets" width="480">
</p>

<p align="center"><img src="assets/einstellungen.png" alt="Einstellungsfenster" width="720"></p>

Gespeichert wird alles in `C:\ProgramData\G19Screen\config.toml`. Die Datei
lässt sich auch von Hand bearbeiten; sie enthält Erklärungen zu jedem Wert.
Ist sie fehlerhaft, bleiben die bisherigen Einstellungen aktiv, und der Fehler
steht in `service.log` bzw. `%LOCALAPPDATA%\G19Screen\agent.log`.

## Fehlersuche

- **Kein Bild auf der G19:** Unter `services.msc` nachsehen, ob der Dienst
  *G19Screen* läuft, und `service.log` lesen. Steht dort, dass die G19 nicht
  geöffnet werden kann, fehlt meist WinUSB (siehe unten) oder die
  Logitech-Software belegt das Display.
- **Kein Monitor „G19 LCD“:** Im Geräte-Manager unter *Grafikkarten* nach
  „G19Screen Display“ sehen. Ein gelbes Warnzeichen mit Code 52 heißt, dass
  das Zertifikat nicht eingetragen ist. Den Installer dann erneut ausführen.
- Der Treiber schreibt Meldungen mit dem Präfix `[G19Screen]`. Sie lassen sich
  mit [DebugView](https://learn.microsoft.com/sysinternals/downloads/debugview)
  (als Administrator, Menü *Capture → Capture Global Win32*) mitlesen.
- Windows bietet 320×240 (vorausgewählt) und 640×480 an. Bei 640×480
  skaliert der Dienst das Bild automatisch auf 320×240 herunter.
- Die G19 schafft per USB etwa 20 Bilder pro Sekunde; bei ruhigem Bild
  sendet der Dienst entsprechend weniger.
- Zum Testen lässt sich der Dienst anhalten und das Programm im
  Konsolenfenster starten, dann zeigt es laufend die Bildrate:

  ```bat
  sc stop G19Screen
  "%ProgramFiles%\G19Screen\g19screen-service.exe" --fps 15
  sc start G19Screen
  ```

### WinUSB von Hand einrichten (Zadig)

Nur nötig, wenn die Installer-Option nicht genutzt wurde oder nicht greift.

1. Logitech Gaming Software bzw. G HUB beenden.
2. [Zadig](https://zadig.akeo.ie/) starten, im Menü **Options → List All
   Devices** anhaken.
3. In der Liste den Eintrag der G19 mit **USB ID `046D C229`** und
   **Interface 0** wählen, rechts **WinUSB** einstellen und
   **Replace Driver** (bzw. **Install Driver**) klicken.
4. Dasselbe für **Interface 1** wiederholen (nötig für Tasten und
   Tastenbeleuchtung).

**Rückgängig machen:** Im Geräte-Manager das Gerät unter
„Universal Serial Bus devices“ öffnen, **Gerät deinstallieren** wählen und
„Treiber löschen“ anhaken. Danach die Tastatur neu einstecken.

### Manuelle Installation ohne Installer

Jede Veröffentlichung enthält auch `G19Screen-<Version>-Paket.zip` mit
denselben Dateien. In einer **Eingabeaufforderung als Administrator** im
entpackten Ordner:

```bat
certutil -addstore Root G19Screen.cer
certutil -addstore TrustedPublisher G19Screen.cer
pnputil /add-driver winusb\G19WinUSB.inf /install
g19screen-setup install driver\G19ScreenDriver.inf
g19screen-service install-service
```

Entfernen mit `g19screen-service uninstall-service` und
`g19screen-setup uninstall`.

## Benutzung von g19ctl

`g19ctl` liegt im Installationsordner und wird in der Eingabeaufforderung
oder PowerShell gestartet. Weil der Dienst die G19 belegt, vorher
`sc stop G19Screen` ausführen (als Administrator) und danach
`sc start G19Screen`.

| Befehl | Wirkung |
|---|---|
| `g19ctl info` | Prüft, ob die G19 gefunden wird, und zeigt ihre USB-Interfaces |
| `g19ctl test bars` | Zeigt Farbbalken (weitere Muster: `gradient`, `grid`) |
| `g19ctl fill 255 0 0` | Füllt das Display rot |
| `g19ctl image bild.png` | Zeigt ein Bild an (mit `--stretch` verzerrt statt eingepasst) |
| `g19ctl brightness 50` | Display-Helligkeit 0–100 |
| `g19ctl backlight 0 128 255` | Farbe der Tastenbeleuchtung |
| `g19ctl keys` | Zeigt gedrückte G-, M- und L-Tasten an, Ende mit Strg+C |
| `g19ctl keys --raw` | Zusätzlich die rohen USB-Reports in Hex (zur Fehlersuche) |

Das Muster `grid` hat oben links ein rotes Quadrat und weiße Diagonalen.
Daran sieht man sofort, ob das Bild gespiegelt oder verschoben ist.

### Fehlersuche

- **„Keine G19 gefunden“**: Tastatur angeschlossen? Mit `g19ctl info` prüfen.
- **„konnte nicht geöffnet/belegt werden“**: Der Dienst G19Screen läuft noch,
  WinUSB ist für das Interface nicht eingetragen, oder die Logitech-Software
  belegt es.

## Aus dem Quellcode bauen

1. [Rust](https://rustup.rs/) installieren (Standardeinstellungen,
   inklusive „Visual Studio Build Tools“, die der Installer anbietet).
2. Repository klonen und bauen:

   ```powershell
   git clone https://github.com/vulture20/G19Screen.git
   cd G19Screen
   cargo build --release
   ```

3. Die Programme liegen danach unter `target\release\`.

Den Treiber selbst baut `cargo build -p g19screen-driver --release`. Dafür
werden zusätzlich das [Windows Driver Kit](https://learn.microsoft.com/windows-hardware/drivers/download-the-wdk)
und [LLVM](https://releases.llvm.org/) (für bindgen) benötigt. Paket und
Installer baut `packaging\build-package.ps1` (braucht zusätzlich
[Inno Setup 6](https://jrsoftware.org/isinfo.php)), so wie die CI.

Tests laufen ohne angeschlossene Tastatur: `cargo test`. Vorschaubilder der
Applets (auch unter Linux) erzeugt
`cargo run -p g19screen-applets --example preview -- <Ordner>`.

## Projektaufbau

```
crates/
  g19-protocol/       Plattformunabhängiges Protokoll: Bildformat, Skalierung, Tasten, Steuerbefehle
  g19-usb/            USB-Zugriff auf die G19 (nusb/WinUSB)
  g19ctl/             Kommandozeilen-Testwerkzeug
  g19screen-driver/   IddCx-Treiber (UMDF): meldet den 320×240-Monitor an
  g19screen-agent/    Tasten-Helfer in der Windows-Sitzung: führt die G-Tasten aus
  g19screen-applets/  Applets: Zeichenfläche, Schrift, Umschalten, Uhr und System
  g19screen-claude/   Claude-Nutzung: eigene Anmeldung (OAuth mit PKCE), Erneuerung, Abfrage
  g19screen-config/   Einstellungsdatei config.toml (lesen, prüfen, schreiben), Plugin-Verzeichnis
  g19screen-ipc/      Bildübergabe Treiber → Dienst über Shared Memory, Tasten-Kanal
  g19screen-plugin/   Protokoll und Hilfen für Plugins in Rust
  g19screen-service/  Hintergrunddienst: Bild vom Treiber holen und an die G19 senden
  g19screen-settings/ Einstellungsfenster (egui)
  g19screen-setup/    Legt das Anzeigegerät an, installiert den Treiber, sucht Updates
  g19screen-update/   Update-Suche und Download über GitHub-Releases
  wdf-umdf-sys/       Rust-Bindings für UMDF und IddCx (aus virtual-display-rs)
  wdf-umdf/           Sichere Hüllen um diese Bindings (aus virtual-display-rs)
plugins/
  abfahrten/          Plugin Abfahrten (Transitous)
  home-assistant/     Plugin Home Assistant (REST-Schnittstelle)
  jetzt-laeuft/       Plugin Jetzt läuft (Windows-Medientasten-Schnittstelle)
  netzwerk/           Plugin Netzwerk (Durchsatz, Ping, IP)
  spritpreise/        Plugin Spritpreise (Tankerkönig)
  termine/            Plugin Termine (iCalendar)
  timer/              Plugin Timer (Countdown, Stoppuhr, Pomodoro)
  wetter/             Plugin Wetter (Open-Meteo)
docs/
  plugins.md          Anleitung für eigene Plugins
packaging/
  G19Screen.iss       Inno-Setup-Skript des Installers
  G19WinUSB.inf       WinUSB für die G19 (ersetzt Zadig)
  build-package.ps1   Baut, signiert und verpackt alles (CI)
  cleanup.ps1         Aufräumen bei der Deinstallation
  New-SigningCert.ps1 Erzeugt einmalig das Signaturzertifikat
.github/workflows/ci.yml       Build, Tests und Installer
.github/workflows/release.yml  Veröffentlichungen
```

So fließt ein Bild:

```
Windows-Desktop → G19ScreenDriver.dll (IddCx) → Shared Memory „Global\G19ScreenFrame“
               → g19screen-service.exe → USB (WinUSB) → G19-Display
```

`g19-protocol` enthält bewusst keinen USB-Code. So lässt sich die Logik ohne
Hardware testen und später unverändert im Treiber verwenden.

## Neue Version veröffentlichen

Für Maintainer. Jede Version wird von GitHub Actions gebaut, signiert und als
Release veröffentlicht.

**Einmalig: Signaturzertifikat einrichten.** Alle Veröffentlichungen werden
mit demselben selbst signierten Zertifikat signiert, damit Updates ohne neues
Zertifikat auskommen.

1. Unter Windows im Ordner `packaging` ausführen:
   `powershell -ExecutionPolicy Bypass -File .\New-SigningCert.ps1`
   und ein Passwort mit mindestens 12 Zeichen vergeben.
2. Im Repository unter **Settings → Secrets and variables → Actions → New
   repository secret** zwei Secrets anlegen:
   - `SIGNING_CERT_PFX_BASE64`: Inhalt der Datei `G19Screen-Signing.pfx.txt`
   - `SIGNING_CERT_PASSWORD`: das Passwort
3. `G19Screen-Signing.pfx.txt` löschen. `G19Screen-Signing.pfx` und das
   Passwort sicher aufbewahren (z. B. im Passwortmanager). Geht beides
   verloren, braucht es ein neues Zertifikat, und alle Nutzer müssen einmal
   den neuen Installer von Hand ausführen.

Ohne diese Secrets signiert die CI mit einem kurzlebigen Testzertifikat und
verweigert Veröffentlichungen.

**Versionsnummern:** Die zweite Stelle steigt bei neuen Funktionen oder
geänderter Bedienung (0.2.0 → 0.3.0), die dritte bei Fehlerbehebungen und
kleinsten Änderungen (0.3.0 → 0.3.1). Jeder Pull Request, der ins nächste
Release soll, erhöht die Version selbst.

**Für jede Version:**

1. Version in `Cargo.toml` (`[workspace.package] version`) erhöhen.
2. Im `CHANGELOG.md` den Abschnitt `[Unveröffentlicht]` in
   `## [x.y.z] - JJJJ-MM-TT` umbenennen und einen neuen leeren
   `[Unveröffentlicht]`-Abschnitt anlegen.
3. Änderungen nach `main` bringen und warten, bis die CI dort grün ist. Sie
   baut bei jedem Stand auf `main` den fertig signierten Installer.
4. Unter
   [Actions → Veröffentlichen](https://github.com/vulture20/G19Screen/actions/workflows/release.yml)
   auf **Run workflow** klicken, Branch `main` lassen und starten.
   Alternativ ein Tag hochladen, z. B. `git tag v0.2.0` und
   `git push origin v0.2.0`.
5. Der Workflow baut nichts neu. Er übernimmt den Installer aus dem CI-Lauf
   für genau diesen Commit, prüft, dass Version und CHANGELOG zusammenpassen
   und die Version noch nicht veröffentlicht ist, legt das Tag an und
   erstellt die Veröffentlichung mit Installer, ZIP-Paket und den Notizen aus
   dem CHANGELOG. Das dauert etwa eine Minute.

## Technischer Hintergrund

Die G19 meldet sich mit zwei USB-Geräten: `046D:C228` ist die normale
Tastatur, `046D:C229` enthält Display, Sondertasten und Beleuchtung.

- **Bild:** Ein Bild ist ein Bulk-Transfer von 154 112 Bytes an Endpunkt
  `0x02`: 512 Bytes fester Kopf, danach 320×240 Pixel in RGB565
  (Little Endian), **spaltenweise** angeordnet.
- **Tasten:** G-/M-Tasten kommen über Endpunkt `0x83` (Report-ID `0x02`),
  die Tasten am Display über Endpunkt `0x81`.
- **Helligkeit:** Hersteller-Request `0x0A` mit einem Byte (0–100).
- **Beleuchtung und M-LEDs:** HID SET_REPORT (Feature-Reports 7 und 5).

Der Treiber ist ein UMDF-Treiber auf Basis von
[virtual-display-rs](https://github.com/MolotovCherry/virtual-display-rs).
Er meldet über IddCx (Indirect Display Driver) einen Monitor mit 320×240
Pixeln (Rückfallebene 640×480) an, kopiert jedes Bild (höchstens 30 pro
Sekunde) aus der Grafikkarte und legt es im Shared Memory ab. Der Dienst
liest es dort, rechnet es in das G19-Format um und sendet es per USB.

## Lizenz und Danksagung

G19Screen steht unter der
[GNU Affero General Public License 3.0 oder neuer](LICENSE)
(`AGPL-3.0-or-later`).

### Credits und Fremdprojekte

| Projekt | Lizenz | Was übernommen wurde |
|---|---|---|
| [g19daemon](https://github.com/mortendynamite/g19daemon) | GPL-3.0-or-later | USB-Protokoll der G19 (Bildformat, Endpunkte, Tasten, Steuerbefehle), in Rust neu umgesetzt |
| libg19 von James Geboski | GPL-3.0-or-later | 512-Byte-Bildkopf (über g19daemon) |
| [virtual-display-rs](https://github.com/MolotovCherry/virtual-display-rs) | MIT | Grundlage des IddCx-Treibers: Crates `wdf-umdf-sys` und `wdf-umdf`, Aufbau des Treibers, Teile von Swap-Chain-Verarbeitung, Direct3D und EDID |
| [Inter](https://github.com/rsms/inter) | OFL-1.1 | Schrift der Applets, unverändert eingebettet |
| [egui / eframe](https://github.com/emilk/egui) | MIT oder Apache-2.0 | Oberfläche des Einstellungsfensters |
| [nvml-wrapper](https://github.com/Cldfire/nvml-wrapper) | MIT oder Apache-2.0 | Zugriff auf NVML für Temperatur, Leistung und Lüfter von NVIDIA-Karten |

Beide Lizenzen sind mit der AGPL-3.0 vereinbar: MIT-Code darf mit Lizenzhinweis
übernommen werden, und die GPL-3.0 erlaubt in Abschnitt 13 die Kombination mit
AGPL-3.0-Code. Details und Copyright-Hinweise stehen in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Dateien mit übernommener
Logik tragen einen entsprechenden Kopfkommentar.

Logitech und G19 sind Marken von Logitech. Dieses Projekt steht in keiner
Verbindung zu Logitech.

Änderungen zwischen den Versionen stehen im [CHANGELOG](CHANGELOG.md).
