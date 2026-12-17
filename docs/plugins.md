# Eigene Plugins für G19Screen

Ein Plugin ist ein eigenständiges Programm, das ein Applet auf dem
G19-Display füllt. Es kann in jeder Sprache geschrieben sein: G19Screen
startet es, schickt ihm Nachrichten über die **Standardeingabe** und liest
den Bildschirminhalt von seiner **Standardausgabe**. Jede Nachricht ist eine
Zeile JSON.

Das Plugin zeichnet nicht selbst. Es beschreibt den Inhalt mit wenigen
Bausteinen (Text, Wert, Balken, Verlauf, Bild, Spalten), und G19Screen
zeichnet ihn im Stil der eingebauten Applets.

## Wo Plugins liegen

| Ordner | Inhalt |
|---|---|
| `C:\Program Files\G19Screen\plugins\<kennung>\` | mitgelieferte Plugins (werden bei Updates ersetzt) |
| `%LOCALAPPDATA%\G19Screen\plugins\<kennung>\` | eigene Plugins |

Den Ordner für eigene Plugins öffnet der Knopf **Ordner für eigene Plugins**
auf der Seite **Applets** der Einstellungen. Neue Plugins erscheinen nach dem
nächsten Öffnen des Einstellungsfensters und lassen sich dort wie jedes
Applet über **Hinzufügen** aufnehmen. Fehler in einer `plugin.toml` stehen
rot auf derselben Seite.

Ein Plugin läuft nur, solange es in der Applet-Liste steht. Gestartet wird
es vom Tasten-Helfer in deiner Windows-Sitzung, also mit deinen Rechten.
Stürzt es ab, startet der Tasten-Helfer es nach 5 Sekunden neu, bei
wiederholten Abstürzen mit wachsender Pause bis zu 5 Minuten. Ändern sich
seine Einstellungen, wird es neu gestartet. Meldungen auf der
Fehlerausgabe (stderr) landen mit `[kennung]` davor im Protokoll des
Tasten-Helfers.

## plugin.toml

Jeder Plugin-Ordner enthält eine `plugin.toml`:

```toml
id = "zaehler"                      # Kennung: a–z, 0–9 und -, eindeutig
name = "Zähler"                     # Anzeigename
beschreibung = "Zählt Tastendrücke" # erscheint beim Hinzufügen
befehl = "powershell.exe"           # Programm; zuerst im Plugin-Ordner gesucht, sonst im PATH
argumente = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "zaehler.ps1"]

[[einstellung]]
schluessel = "schritt"
bezeichnung = "Schrittweite"
hilfe = "Um wie viel OK den Zähler erhöht."
typ = "zahl"         # schalter, zahl, text oder auswahl
standard = 1
min = 1
max = 100
einheit = ""
```

Arbeitsverzeichnis ist der Plugin-Ordner. Felder einer Einstellung:

| Feld | Bedeutung |
|---|---|
| `schluessel` | Name in `config.toml` unter `[applet.<kennung>]` |
| `bezeichnung`, `hilfe` | Text im Einstellungsfenster |
| `typ` | `schalter` (ja/nein), `zahl`, `text` oder `auswahl` |
| `standard` | Vorgabewert |
| `min`, `max`, `einheit` | nur für `zahl` |
| `platzhalter`, `geheim` | nur für `text`; `geheim = true` zeigt Punkte statt Zeichen |
| `optionen` | nur für `auswahl`: Liste aus `["wert", "Anzeige"]` |

> Einstellungen stehen im Klartext in `config.toml`, die alle Benutzer des
> PCs lesen können. Das gilt auch für `geheim`.

## Nachrichten an das Plugin

Jede Zeile auf der Standardeingabe ist ein JSON-Objekt mit dem Feld `typ`:

```json
{"typ":"start","version":1,"einstellungen":{"schritt":1}}
{"typ":"sichtbar","sichtbar":true}
{"typ":"taste","taste":"ok"}
```

| `typ` | Bedeutung |
|---|---|
| `start` | immer die erste Nachricht; `version` ist die Protokollversion (1), `einstellungen` alle Einstellungen mit Vorgaben aufgefüllt |
| `sichtbar` | das Applet wird gezeigt (`true`) oder verlassen (`false`); teure Abfragen nur machen, solange es sichtbar ist |
| `taste` | Taste am Display, während das Applet zu sehen ist: `hoch`, `runter`, `links`, `rechts` oder `ok` |

Unbekannte Nachrichten soll ein Plugin überspringen; spätere Versionen
können neue hinzufügen.

**Wichtig:** Wird die Standardeingabe geschlossen (Ende der Datei), muss sich
das Plugin sofort beenden. Sonst wird es nach einer halben Sekunde hart
beendet.

## Bildschirminhalt vom Plugin

Jede Zeile auf der Standardausgabe ist ein vollständiger Bildschirminhalt.
Es zählt immer die zuletzt gesendete Zeile; eine Zeile darf höchstens 4 MB
groß sein. Ungültige Zeilen werden mit einer Meldung im Protokoll verworfen.
Wichtig ist, die Ausgabe nach jeder Zeile zu leeren (flush).

```json
{"titel":"Zähler","inhalt":[
  {"art":"text","text":"42","groesse":48,"fett":true,"ausrichtung":"mitte"},
  {"art":"wert","name":"Schritt","wert":"1"},
  {"art":"balken","anteil":0.42,"farbe":"akzent"}
]}
```

Das Display ist 320 × 240 Pixel groß; die Kopfzeile mit dem Titel belegt
den oberen Rand. Die Elemente stehen von oben nach unten:

| `art` | Felder | Darstellung |
|---|---|---|
| `text` | `text`, `groesse` (14), `fett` (false), `farbe`, `ausrichtung` (`links`, `mitte`, `rechts`) | eine Zeile, zu lang wird mit … gekürzt |
| `wert` | `name`, `wert`, `farbe` | Bezeichnung links, Wert rechts |
| `balken` | `anteil` (0 bis 1), `farbe` | Fortschrittsbalken |
| `verlauf` | `werte` (je 0 bis 1, neuester rechts), `hoehe` (40), `farbe` | Säulendiagramm |
| `bild` | `png` (Base64), `breite`, `hoehe`, `ausrichtung` | PNG, eingepasst in breite × hoehe |
| `abstand` | `hoehe` | freier Platz |
| `spalten` | `spalten`: Liste aus `{"breite": Anteil, "inhalt": [Elemente]}` | Spalten nebeneinander |

Farben: `text`, `grau`, `akzent`, `akzent2`, `warnung`, `heiss`,
`last:0.7` (von grün nach rot je nach Anteil) oder `#rrggbb`.

Zwei weitere, freiwillige Felder neben `titel` und `inhalt` sind für
Hinweise gedacht, etwa einen abgelaufenen Timer:

| Feld | Wirkung |
|---|---|
| `beleuchtung` | Farbe der Tastenbeleuchtung (wie oben, z. B. `"#ff0000"`). Gilt 5 Sekunden ab dem Senden; zum Halten oder Blinken den Inhalt regelmäßig neu senden. Danach kehrt die eingestellte Farbe zurück. |
| `zeigen` | `true` holt das Applet nach vorn, auch vom Desktop aus. Wirkt einmal je gesendetem Inhalt. |

```json
{"titel":"Timer","inhalt":[{"art":"text","text":"Zeit ist um!"}],"beleuchtung":"#ff0000","zeigen":true}
```

## Beispiel in PowerShell

`zaehler.ps1` zur `plugin.toml` oben. OK zählt hoch, Runter setzt zurück:

```powershell
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$zahl = 0
$schritt = 1

function Zeige {
    $screen = @{
        titel  = "Zähler"
        inhalt = @(
            @{ art = "text"; text = "$zahl"; groesse = 48; fett = $true; ausrichtung = "mitte" },
            @{ art = "wert"; name = "Schritt"; wert = "$schritt" },
            @{ art = "text"; text = "OK zählt, Runter setzt zurück"; farbe = "grau" }
        )
    }
    [Console]::Out.WriteLine(($screen | ConvertTo-Json -Depth 10 -Compress))
    [Console]::Out.Flush()
}

while ($null -ne ($zeile = [Console]::In.ReadLine())) {
    $nachricht = $zeile | ConvertFrom-Json
    switch ($nachricht.typ) {
        "start" { $schritt = [int]$nachricht.einstellungen.schritt }
        "taste" {
            if ($nachricht.taste -eq "ok") { $zahl += $schritt }
            if ($nachricht.taste -eq "runter") { $zahl = 0 }
        }
    }
    Zeige
}
# Standardeingabe geschlossen: Ende.
```

Ein Plugin, das sich auch ohne Nachrichten regelmäßig aktualisieren soll
(z. B. jede Minute), liest die Standardeingabe in einem eigenen Thread.

## Plugins in Rust

Für Rust gibt es die Bibliothek `g19screen-plugin` im Ordner
`crates/g19screen-plugin`. Sie enthält die Nachrichten als Typen, Hilfen für
die Bausteine und eine fertige Schleife mit Zeitgeber:

```rust
use g19screen_plugin::{run, Call, Element, Event, Screen};
use std::time::Duration;

fn main() {
    // Gleich nach dem Start und danach jede Minute anzeigen.
    run(Duration::from_secs(60), |ctx, call| {
        if matches!(call, Call::Tick | Call::Event(Event::Start { .. })) {
            let screen = Screen {
                titel: "Hallo".into(),
                inhalt: vec![Element::text(ctx.text("gruss", "Hallo Welt"))],
            };
            ctx.show(&screen);
        }
    });
}
```

Das mitgelieferte Plugin [Wetter](../plugins/wetter) ist ein vollständiges
Beispiel mit Einstellungen, Tasten, Spalten und Bildern. Mit
`wetter --beispiel` gibt es einen Beispielinhalt aus. Eine Vorschau als PNG
liefert:

```
wetter --beispiel | cargo run -p g19screen-applets --example plugin_preview -- vorschau.png
```
