// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Wiedergabe-Informationen über die Windows-Medientasten-Schnittstelle
//! (GlobalSystemMediaTransportControls, ab Windows 10 1809).

use std::time::{SystemTime, UNIX_EPOCH};

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

use crate::{Command, Player, Status, Track};

/// 100-ns-Schritte zwischen 1601-01-01 (Windows) und 1970-01-01 (Unix).
const EPOCH_DIFF: i64 = 116_444_736_000_000_000;

/// Höchstens so viele Bytes Cover lesen.
const MAX_COVER: u32 = 8 * 1024 * 1024;

/// Programm, Titel und Interpret.
type TrackKey = (String, String, String);

pub struct Windows {
    manager: Manager,
    /// Cover des zuletzt gelesenen Titels, damit es nicht jede Sekunde neu
    /// übertragen wird.
    cover: Option<(TrackKey, Option<Vec<u8>>)>,
}

fn err(e: windows::core::Error) -> String {
    format!("Windows meldet: {}", e.message())
}

fn now_ticks() -> i64 {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    EPOCH_DIFF + (d.as_nanos() / 100) as i64
}

fn read_cover(r: &IRandomAccessStreamReference) -> windows::core::Result<Vec<u8>> {
    let stream = r.OpenReadAsync()?.get()?;
    let size = stream.Size()?.min(MAX_COVER as u64) as u32;
    let reader = DataReader::CreateDataReader(&stream)?;
    let loaded = reader.LoadAsync(size)?.get()?;
    let mut buf = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut buf)?;
    Ok(buf)
}

impl Windows {
    pub fn new() -> Result<Self, String> {
        // Schon initialisiert ist kein Fehler.
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        let manager = Manager::RequestAsync()
            .and_then(|op| op.get())
            .map_err(err)?;
        Ok(Self {
            manager,
            cover: None,
        })
    }

    fn list(&self) -> windows::core::Result<Vec<Session>> {
        let sessions = self.manager.GetSessions()?;
        let mut out = Vec::new();
        for i in 0..sessions.Size()? {
            out.push(sessions.GetAt(i)?);
        }
        Ok(out)
    }

    fn track(&mut self, s: &Session) -> windows::core::Result<Track> {
        let app = s.SourceAppUserModelId()?.to_string();
        let props = s.TryGetMediaPropertiesAsync()?.get()?;
        let title = props.Title()?.to_string();
        let artist = props.Artist()?.to_string();
        let album = props.AlbumTitle()?.to_string();

        let status = match s.GetPlaybackInfo()?.PlaybackStatus()? {
            PlaybackStatus::Playing => Status::Playing,
            PlaybackStatus::Paused => Status::Paused,
            _ => Status::Stopped,
        };

        let tl = s.GetTimelineProperties()?;
        let start = tl.StartTime()?.Duration;
        let end = tl.EndTime()?.Duration;
        let mut pos = tl.Position()?.Duration - start;
        if status == Status::Playing {
            // Die Position gilt zum Zeitpunkt der letzten Meldung.
            let updated = tl.LastUpdatedTime()?.UniversalTime;
            if updated > 0 {
                pos += (now_ticks() - updated).max(0);
            }
        }
        let length = end - start;
        let (position, length) = if length > 0 {
            (
                Some(pos.clamp(0, length) as f64 / 1e7),
                Some(length as f64 / 1e7),
            )
        } else {
            (None, None)
        };

        let key = (app.clone(), title.clone(), artist.clone());
        let cover = match &self.cover {
            Some((k, c)) if *k == key => c.clone(),
            _ => {
                let c = props.Thumbnail().ok().and_then(|r| read_cover(&r).ok());
                // Manche Programme liefern das Cover erst kurz nach dem Titel.
                if c.is_some() {
                    self.cover = Some((key, c.clone()));
                }
                c
            }
        };

        Ok(Track {
            app,
            title,
            artist,
            album,
            status,
            position,
            length,
            cover,
        })
    }
}

impl Player for Windows {
    fn sessions(&mut self) -> Result<(Vec<Track>, Option<usize>), String> {
        let sessions = self.list().map_err(err)?;
        let current = self
            .manager
            .GetCurrentSession()
            .ok()
            .and_then(|c| c.SourceAppUserModelId().ok())
            .map(|h| h.to_string());
        let mut tracks = Vec::new();
        for s in &sessions {
            match self.track(s) {
                Ok(t) => tracks.push(t),
                Err(e) => eprintln!("{}", err(e)),
            }
        }
        let index = current.and_then(|c| tracks.iter().position(|t| t.app == c));
        Ok((tracks, index))
    }

    fn command(&mut self, app: &str, cmd: Command) -> Result<(), String> {
        let sessions = self.list().map_err(err)?;
        let Some(s) = sessions
            .iter()
            .find(|s| s.SourceAppUserModelId().map(|h| h == app).unwrap_or(false))
        else {
            return Ok(());
        };
        let op = match cmd {
            Command::PlayPause => s.TryTogglePlayPauseAsync(),
            Command::Next => s.TrySkipNextAsync(),
            Command::Previous => s.TrySkipPreviousAsync(),
        };
        op.and_then(|op| op.get()).map(|_| ()).map_err(err)
    }
}
