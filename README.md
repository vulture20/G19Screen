# G19Screen

**Das Display der Logitech G19 als ganz normaler Windows-Monitor.**

G19Screen ist ein freier Windows-Treiber in Rust. Ziel ist, dass das
320×240-Farbdisplay der Logitech-Tastatur G19 in Windows als zusätzlicher
Bildschirm erscheint. Später lassen sich darauf Applets anzeigen, z. B.
CPU-/GPU-Last und -Temperatur oder der Druckfortschritt von OctoPrint, und die
G-, M- und L-Tasten können frei belegt werden.

> ⚠️ **Projektstatus: frühe Entwicklung.** Der Treiber ist testsigniert und
> wird noch von Hand installiert. Einen Installer gibt es mit Schritt 3.

## Inhalt

- [Funktionen und Fahrplan](#funktionen-und-fahrplan)
- [Voraussetzungen](#voraussetzungen)
- [Installation](#installation)
- [Das Display als Monitor einrichten](#das-display-als-monitor-einrichten-testversion)
- [Benutzung von g19ctl](#benutzung-von-g19ctl)
- [Aus dem Quellcode bauen](#aus-dem-quellcode-bauen)
- [Projektaufbau](#projektaufbau)
- [Technischer Hintergrund](#technischer-hintergrund)
- [Lizenz und Danksagung](#lizenz-und-danksagung)

## Funktionen und Fahrplan

| Schritt | Inhalt | Stand |
|---|---|---|
| 1 | Fundament: Protokoll-Bibliothek, Testwerkzeug `g19ctl` (Bilder senden, Tasten lesen, Helligkeit, Beleuchtung), automatischer Build | ✅ fertig |
| 2 | IddCx-Treiber (UMDF): Das Display erscheint als Monitor in Windows, Hintergrunddienst überträgt das Bild | ✅ fertig (auf echter G19 getestet, ca. 20 Bilder/s) |
| 3 | Installer mit selbst signiertem Zertifikat, Update-Funktion, automatische GitHub-Releases | ⏳ geplant |
| 4 | Tastenbelegung, Umschalten Desktop/Applets, Plugin-Schnittstelle, erste Applets | ⏳ geplant |

## Voraussetzungen

- Logitech G19 oder G19s (USB-ID `046D:C229` für den Display-Teil)
- Windows 10 oder 11, 64 Bit
- Für das Testwerkzeug: der WinUSB-Treiber für die Display-Interfaces (siehe unten)

## Installation

Einen Installer gibt es noch nicht (kommt mit Schritt 3). Bis dahin:

### 1. g19ctl herunterladen

Unter [Actions](https://github.com/vulture20/G19Screen/actions) den neuesten
erfolgreichen Lauf von **CI** öffnen und unten das Artefakt
`g19ctl-windows-x64` herunterladen und entpacken.

### 2. WinUSB einrichten

Windows bindet an die Display-Interfaces der G19 entweder keinen Treiber
oder die Logitech-Software. Damit `g19ctl` direkt mit dem Display sprechen
kann, braucht es den Microsoft-Treiber **WinUSB**. Am einfachsten geht das mit
[Zadig](https://zadig.akeo.ie/):

1. Logitech Gaming Software bzw. G HUB beenden.
2. Zadig starten, im Menü **Options → List All Devices** anhaken.
3. In der Liste den Eintrag der G19 mit **USB ID `046D C229`** und
   **Interface 0** wählen, rechts **WinUSB** einstellen und
   **Replace Driver** (bzw. **Install Driver**) klicken.
4. Dasselbe für **Interface 1** wiederholen (nötig für Tasten und
   Tastenbeleuchtung).

Die normale Tastatur (USB-ID `046D C228`) bleibt unverändert und funktioniert
weiter.

**Rückgängig machen:** Im Geräte-Manager das Gerät unter
„Universal Serial Bus devices“ öffnen, **Gerät deinstallieren** wählen und
„Treiber löschen“ anhaken. Danach die Tastatur neu einstecken.

> Hinweis: Solange WinUSB eingetragen ist, kann die Logitech-Software das
> Display und die G-Tasten nicht mehr nutzen.

## Das Display als Monitor einrichten (Testversion)

Voraussetzung: WinUSB ist eingerichtet und `g19ctl test` funktioniert (siehe oben).

### 1. Treiberpaket herunterladen

Unter [Actions](https://github.com/vulture20/G19Screen/actions) den neuesten
erfolgreichen Lauf von **CI** öffnen und das Artefakt
`g19screen-driver-windows-x64` herunterladen und entpacken. Es enthält:

| Datei | Zweck |
|---|---|
| `G19ScreenDriver.dll`, `.inf`, `.cat` | der Treiber |
| `G19ScreenTest.cer` | Testzertifikat, mit dem der Treiber signiert ist |
| `g19screen-setup.exe` | legt das Anzeigegerät an bzw. entfernt es |
| `g19screen-service.exe` | überträgt das Bild auf die G19 |
| `g19ctl.exe` | Testwerkzeug |

### 2. Zertifikat als vertrauenswürdig eintragen

Der Treiber ist mit einem selbst erstellten Zertifikat signiert. Damit Windows
ihn lädt, muss das Zertifikat einmalig eingetragen werden. In einer
**Eingabeaufforderung als Administrator** im entpackten Ordner:

```bat
certutil -addstore Root G19ScreenTest.cer
certutil -addstore TrustedPublisher G19ScreenTest.cer
```

> Hinweis: Bis zum Installer (Schritt 3) erzeugt jeder Build ein neues
> Testzertifikat. Nach einem Update also auch das neue Zertifikat eintragen.

### 3. Treiber installieren

Ebenfalls als Administrator:

```bat
.\g19screen-setup install
```

(In PowerShell ist das `.\` vor dem Programmnamen nötig, in der klassischen
Eingabeaufforderung schadet es nicht.)

In den Windows-Anzeigeeinstellungen erscheint danach ein weiterer Bildschirm
„G19 LCD“ mit 320×240 Pixeln.

### 4. Bild übertragen

`g19screen-service.exe` starten (normales Konsolenfenster genügt) und offen
lassen. Er wartet auf Treiber und Tastatur und überträgt dann alles, was auf
dem neuen Bildschirm zu sehen ist. Mit `--fps 15` lässt sich die Bildrate
begrenzen. Mit Schritt 3 wird daraus ein Windows-Dienst.

### Entfernen

```bat
.\g19screen-setup uninstall
```

### Fehlersuche Treiber

- Der Treiber schreibt Meldungen mit dem Präfix `[G19Screen]`. Sie lassen sich
  mit [DebugView](https://learn.microsoft.com/sysinternals/downloads/debugview)
  (als Administrator, Menü *Capture → Capture Global Win32*) mitlesen.
- Windows bietet 320×240 (vorausgewählt) und 640×480 an. Bei 640×480
  skaliert der Dienst das Bild automatisch auf 320×240 herunter.
- Die G19 schafft per USB etwa 20 Bilder pro Sekunde; bei ruhigem Bild
  sendet der Dienst entsprechend weniger.
- Im Geräte-Manager steht das Gerät unter *Grafikkarten* als
  „G19Screen Display“.

## Benutzung von g19ctl

`g19ctl` wird in der Eingabeaufforderung oder PowerShell gestartet:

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
- **„konnte nicht geöffnet/belegt werden“**: WinUSB ist für das Interface
  nicht eingetragen oder die Logitech-Software belegt es noch.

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
und [LLVM](https://releases.llvm.org/) (für bindgen) benötigt. Signiert wird
das Paket in der CI, siehe `.github/workflows/ci.yml`.

Tests laufen ohne angeschlossene Tastatur: `cargo test`.

## Projektaufbau

```
crates/
  g19-protocol/       Plattformunabhängiges Protokoll: Bildformat, Skalierung, Tasten, Steuerbefehle
  g19-usb/            USB-Zugriff auf die G19 (nusb/WinUSB)
  g19ctl/             Kommandozeilen-Testwerkzeug
  g19screen-driver/   IddCx-Treiber (UMDF): meldet den 320×240-Monitor an
  g19screen-ipc/      Bildübergabe Treiber → Dienst über Shared Memory
  g19screen-service/  Hintergrunddienst: Bild vom Treiber holen und an die G19 senden
  g19screen-setup/    Legt das virtuelle Anzeigegerät an und installiert den Treiber
  wdf-umdf-sys/       Rust-Bindings für UMDF und IddCx (aus virtual-display-rs)
  wdf-umdf/           Sichere Hüllen um diese Bindings (aus virtual-display-rs)
.github/workflows/ci.yml   Build, Tests und testsigniertes Treiberpaket unter Windows
```

So fließt ein Bild:

```
Windows-Desktop → G19ScreenDriver.dll (IddCx) → Shared Memory „Global\G19ScreenFrame“
               → g19screen-service.exe → USB (WinUSB) → G19-Display
```

`g19-protocol` enthält bewusst keinen USB-Code. So lässt sich die Logik ohne
Hardware testen und später unverändert im Treiber verwenden.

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

Beide Lizenzen sind mit der AGPL-3.0 vereinbar: MIT-Code darf mit Lizenzhinweis
übernommen werden, und die GPL-3.0 erlaubt in Abschnitt 13 die Kombination mit
AGPL-3.0-Code. Details und Copyright-Hinweise stehen in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Dateien mit übernommener
Logik tragen einen entsprechenden Kopfkommentar.

Logitech und G19 sind Marken von Logitech. Dieses Projekt steht in keiner
Verbindung zu Logitech.

Änderungen zwischen den Versionen stehen im [CHANGELOG](CHANGELOG.md).
