// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Startet und überwacht die Plugins in der Sitzung des Benutzers.
//!
//! Für jedes aktive Plugin-Applet läuft ein Prozess. Er bekommt die
//! Einstellungen, Tasten und Sichtbarkeit als JSON-Zeilen auf die
//! Standardeingabe; jede gültige Zeile auf seiner Standardausgabe landet als
//! Bildschirm in `%ProgramData%\G19Screen\plugins\<kennung>.json`, wo der
//! Dienst sie liest. Stürzt ein Plugin ab, wird es mit wachsender Pause neu
//! gestartet. Geänderte Einstellungen starten es neu.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use g19screen_config::{plugins, Config};
use g19screen_plugin::{Event, Key, Screen, PROTOCOL_VERSION};

/// Größte erlaubte Zeile eines Plugins (Bilder als Base64 eingeschlossen).
const MAX_LINE: usize = 4 * 1024 * 1024;

/// Wohin Meldungen gehen.
pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// Sucht ein installiertes Plugin.
pub type Finder = Box<dyn Fn(&str) -> Option<&'static plugins::Plugin> + Send>;

struct Running {
    child: Child,
    stdin: ChildStdin,
    settings: serde_json::Value,
}

/// Wartezeit nach einem Absturz.
struct Backoff {
    until: Instant,
    delay: Duration,
}

pub struct PluginHost {
    running: HashMap<String, Running>,
    backoff: HashMap<String, Backoff>,
    log: Log,
    /// Wo die Plugins gesucht werden (Tests setzen eigene Ordner).
    find: Finder,
}

impl PluginHost {
    pub fn new(log: Log) -> Self {
        Self::with_finder(log, Box::new(plugins::find))
    }

    pub fn with_finder(log: Log, find: Finder) -> Self {
        Self {
            running: HashMap::new(),
            backoff: HashMap::new(),
            log,
            find,
        }
    }

    /// Bringt die laufenden Plugins in Einklang mit den Einstellungen.
    /// `allowed = false` (z. B. nicht die Sitzung am Bildschirm) beendet alle.
    pub fn sync(&mut self, cfg: &Config, allowed: bool) {
        // Abgestürzte einsammeln
        let ids: Vec<String> = self.running.keys().cloned().collect();
        for id in ids {
            let exited = self
                .running
                .get_mut(&id)
                .and_then(|r| r.child.try_wait().ok().flatten());
            if let Some(status) = exited {
                (self.log)(&format!("Plugin „{id}“ beendet ({status})."));
                self.running.remove(&id);
                let delay = self.backoff.get(&id).map_or(Duration::from_secs(5), |b| {
                    (b.delay * 2).min(Duration::from_secs(300))
                });
                self.backoff.insert(
                    id,
                    Backoff {
                        until: Instant::now() + delay,
                        delay,
                    },
                );
            }
        }

        // Gewünschte Plugins mit ihren Einstellungen
        let wanted: HashMap<String, serde_json::Value> = if allowed {
            cfg.applets
                .active()
                .map(str::to_lowercase)
                .filter(|id| g19screen_config::catalog::is_plugin(id))
                .filter_map(|id| {
                    let plugin = (self.find)(&id)?;
                    let settings = g19screen_config::AppletSettings::resolve(
                        plugin.info,
                        cfg.applet
                            .iter()
                            .find(|(k, _)| k.eq_ignore_ascii_case(&id))
                            .map(|(_, t)| t),
                    );
                    let json = serde_json::to_value(settings.table()).ok()?;
                    Some((id, json))
                })
                .collect()
        } else {
            HashMap::new()
        };

        // Nicht mehr gewünschte oder geänderte beenden
        let stale: Vec<String> = self
            .running
            .iter()
            .filter(|(id, r)| wanted.get(*id) != Some(&r.settings))
            .map(|(id, _)| id.clone())
            .collect();
        for id in stale {
            self.stop(&id);
            self.backoff.remove(&id);
        }

        // Fehlende starten
        for (id, settings) in wanted {
            if self.running.contains_key(&id)
                || self
                    .backoff
                    .get(&id)
                    .is_some_and(|b| Instant::now() < b.until)
            {
                continue;
            }
            let Some(plugin) = (self.find)(&id) else {
                continue;
            };
            match self.spawn(&id, plugin, settings) {
                Ok(r) => {
                    (self.log)(&format!("Plugin „{id}“ gestartet."));
                    self.running.insert(id, r);
                }
                Err(e) => {
                    (self.log)(&format!("Plugin „{id}“ startet nicht: {e}"));
                    self.backoff.insert(
                        id,
                        Backoff {
                            until: Instant::now() + Duration::from_secs(60),
                            delay: Duration::from_secs(60),
                        },
                    );
                }
            }
        }
    }

    fn spawn(
        &self,
        id: &str,
        plugin: &plugins::Plugin,
        settings: serde_json::Value,
    ) -> std::io::Result<Running> {
        let mut cmd = Command::new(plugin.program());
        cmd.args(&plugin.args)
            .current_dir(&plugin.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn()?;
        let mut stdin = child.stdin.take().expect("piped");
        let stdout = child.stdout.take().expect("piped");
        let stderr = child.stderr.take().expect("piped");

        let start = Event::Start {
            version: PROTOCOL_VERSION,
            einstellungen: serde_json::from_value(settings.clone()).unwrap_or_default(),
        };
        writeln!(stdin, "{}", serde_json::to_string(&start)?)?;
        stdin.flush()?;

        let (out_id, out_log) = (id.to_string(), self.log.clone());
        thread::Builder::new()
            .name(format!("plugin-{id}-out"))
            .spawn(move || read_screens(&out_id, stdout, &out_log))?;
        let (err_id, err_log) = (id.to_string(), self.log.clone());
        thread::Builder::new()
            .name(format!("plugin-{id}-err"))
            .spawn(move || {
                for line in BufReader::new(stderr)
                    .lines()
                    .map_while(Result::ok)
                    .take(1000)
                {
                    err_log(&format!("[{err_id}] {line}"));
                }
            })?;
        Ok(Running {
            child,
            stdin,
            settings,
        })
    }

    fn send(&mut self, id: &str, ev: &Event) {
        let failed = match self.running.get_mut(id) {
            Some(r) => serde_json::to_string(ev)
                .ok()
                .map(|l| writeln!(r.stdin, "{l}").and_then(|_| r.stdin.flush()))
                .is_some_and(|res| res.is_err()),
            None => false,
        };
        if failed {
            (self.log)(&format!("Plugin „{id}“ nimmt keine Nachrichten mehr an."));
        }
    }

    /// Taste 0 hoch … 4 OK.
    pub fn key(&mut self, id: &str, key: u8) {
        if let Some(k) = Key::from_index(key) {
            self.send(id, &Event::Taste { taste: k });
        }
    }

    pub fn visible(&mut self, id: &str, visible: bool) {
        self.send(id, &Event::Sichtbar { sichtbar: visible });
    }

    fn stop(&mut self, id: &str) {
        if let Some(mut r) = self.running.remove(id) {
            // Standardeingabe schließen; gut erzogene Plugins enden dann selbst.
            drop(r.stdin);
            let deadline = Instant::now() + Duration::from_millis(500);
            while Instant::now() < deadline {
                if matches!(r.child.try_wait(), Ok(Some(_))) {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            let _ = r.child.kill();
            let _ = r.child.wait();
            let _ = std::fs::remove_file(plugins::screen_file(id));
            (self.log)(&format!("Plugin „{id}“ beendet."));
        }
    }

    pub fn stop_all(&mut self) {
        let ids: Vec<String> = self.running.keys().cloned().collect();
        for id in ids {
            self.stop(&id);
        }
    }

    #[cfg(all(test, unix))]
    fn is_running(&self, id: &str) -> bool {
        self.running.contains_key(id)
    }
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        self.stop_all();
    }
}

/// Liest Bildschirme des Plugins und legt jeden gültigen für den Dienst ab.
fn read_screens(id: &str, stdout: impl Read, log: &Log) {
    let mut reader = BufReader::new(stdout);
    let target = plugins::screen_file(id);
    if let Some(dir) = target.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut warned = false;
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut reader)
            .take(MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut line)
        {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if line.len() > MAX_LINE {
            log(&format!(
                "[{id}] Ausgabe zu groß (über {} MB), verworfen.",
                MAX_LINE / 1024 / 1024
            ));
            // Rest der Zeile überspringen
            let mut rest = Vec::new();
            if reader.read_until(b'\n', &mut rest).is_err() {
                break;
            }
            continue;
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        match serde_json::from_str::<Screen>(text) {
            Ok(_) => {
                if let Err(e) = write_atomic(&target, text.as_bytes()) {
                    if !warned {
                        log(&format!("[{id}] {e}"));
                        warned = true;
                    }
                }
            }
            Err(e) => {
                if !warned {
                    log(&format!("[{id}] Ungültige Ausgabe: {e}"));
                    warned = true;
                }
            }
        }
    }
}

fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("json.neu");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Ein Plugin als Shell-Skript: antwortet auf jede Eingabezeile mit
    /// einem Bildschirm, der die Zeilenzahl zeigt.
    fn script_plugin(dir: &Path) -> &'static plugins::Plugin {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("plugin.toml"),
            "id = \"echo-test\"\nname = \"Echo\"\nbefehl = \"/bin/sh\"\nargumente = [\"echo.sh\"]\n\
             [[einstellung]]\nschluessel = \"n\"\nbezeichnung = \"N\"\ntyp = \"zahl\"\nstandard = 1\nmax = 9\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("echo.sh"),
            "i=0\nwhile read line; do i=$((i+1)); \
             echo \"{\\\"titel\\\":\\\"Echo\\\",\\\"inhalt\\\":[{\\\"art\\\":\\\"text\\\",\\\"text\\\":\\\"$i\\\"}]}\"; \
             echo \"zeile $i\" >&2; done\n",
        )
        .unwrap();
        Box::leak(Box::new(plugins::load(dir).unwrap()))
    }

    #[test]
    fn starts_talks_and_stops_plugins() {
        let base = std::env::temp_dir().join(format!("g19-host-{}", std::process::id()));
        // Bildschirmdateien ins Testverzeichnis
        std::env::set_var("ProgramData", base.join("data"));
        let plugin = script_plugin(&base.join("echo-test"));
        let logs = Arc::new(Mutex::new(Vec::<String>::new()));
        let l = logs.clone();
        let mut host = PluginHost::with_finder(
            Arc::new(move |m: &str| l.lock().unwrap().push(m.to_string())),
            Box::new(move |id| (id == "echo-test").then_some(plugin)),
        );
        let cfg = Config::parse("[applets]\nliste = [\"uhr\", \"echo-test\"]\n").unwrap();
        host.sync(&cfg, true);
        assert!(host.is_running("echo-test"));

        host.key("echo-test", 4);
        host.visible("echo-test", true);
        let file = plugins::screen_file("echo-test");
        let start = Instant::now();
        let mut last = String::new();
        while start.elapsed() < Duration::from_secs(5) {
            last = std::fs::read_to_string(&file).unwrap_or_default();
            if last.contains("\"3\"") {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert!(last.contains("\"3\""), "Bildschirm: {last}");

        // Geänderte Einstellungen: Neustart
        let cfg2 = Config::parse("[applets]\nliste = [\"echo-test\"]\n[applet.echo-test]\nn = 5\n")
            .unwrap();
        host.sync(&cfg2, true);
        assert!(host.is_running("echo-test"));

        // Nicht erlaubt: alles aus, Datei weg
        host.sync(&cfg2, false);
        assert!(!host.is_running("echo-test"));
        assert!(!file.exists());
        let logs = logs.lock().unwrap();
        assert!(
            logs.iter().any(|m| m.contains("[echo-test] zeile")),
            "{logs:?}"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
