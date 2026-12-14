//! Memutar di perangkat lain, dan riwayat lagu yang baru diputar.
use super::{Client, Error, Event, parse::song};
use crate::{
    i18n::tr,
    player::{Actions, Repeat, Song},
    soloist::DEVICE_NAME,
};
use serde_json::{Value, json};
use ureq::http::Method;

const RECENT: usize = 10;

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub active: bool,
}

impl Device {
    fn read(entry: &Value) -> Option<Self> {
        // Perangkat terbatas tidak menerima perintah dari Web API.
        if entry["is_restricted"] == true {
            return None;
        }
        Some(Self {
            id: entry["id"].as_str()?.to_owned(),
            name: entry["name"].as_str().unwrap_or("?").to_owned(),
            active: entry["is_active"] == true,
        })
    }

    /// Soloist milik aplikasi ini.
    pub fn local(&self) -> bool {
        self.name == DEVICE_NAME
    }
}

/// Keadaan pemutaran di perangkat lain.
#[derive(Clone, Debug)]
pub struct Playback {
    pub device: Device,
    pub song: Option<Song>,
    pub context: String,
    pub playing: bool,
    pub position_ms: u64,
    pub volume: u64,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub actions: Actions,
}

impl Playback {
    fn read(state: &Value) -> Option<Self> {
        let blocked = &state["actions"]["disallows"];
        let allowed = |names: &[&str]| names.iter().all(|name| blocked[*name] != true);
        Some(Self {
            device: Device::read(&state["device"])?,
            song: song(&state["item"]),
            context: state["context"]["uri"].as_str().unwrap_or_default().to_owned(),
            playing: state["is_playing"] == true,
            position_ms: state["progress_ms"].as_u64().unwrap_or(0),
            volume: state["device"]["volume_percent"].as_u64().unwrap_or(0),
            shuffle: state["shuffle_state"] == true,
            repeat: match state["repeat_state"].as_str() {
                Some("context") => Repeat::Context,
                Some("track") => Repeat::Track,
                _ => Repeat::Off,
            },
            actions: Actions {
                next: allowed(&["skipping_next"]),
                previous: allowed(&["skipping_prev"]),
                seek: allowed(&["seeking"]),
                shuffle: allowed(&["toggling_shuffle"]),
                repeat: allowed(&["toggling_repeat_context", "toggling_repeat_track"]),
            },
        })
    }
}

/// Perintah untuk perangkat lain.
#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    Play,
    Pause,
    Next,
    Previous,
    Seek(u64),
    Volume(u64),
    Shuffle(bool),
    Repeat(Repeat),
    Queue(String),
}

impl Client {
    pub(super) fn devices(&mut self, on_event: &dyn Fn(Event)) -> Result<(), Error> {
        let found = self.get("/me/player/devices", &[], on_event);
        let devices = found.as_ref().ok().and_then(|found| found["devices"].as_array());
        let devices = devices.into_iter().flatten().filter_map(Device::read).collect();
        on_event(Event::Devices(devices));
        found.map(drop)
    }

    pub(super) fn transfer(
        &mut self,
        device: Device,
        on_event: &dyn Fn(Event),
    ) -> Result<(), Error> {
        let body = json!({"device_ids": [device.id]});
        refused(self.call(Method::PUT, "/me/player", &[], Some(body), on_event))?;
        self.target = (!device.local()).then(|| device.id.clone());
        on_event(Event::Transferred(device));
        Ok(())
    }

    /// Dipanggil berkala, jadi kegagalannya tidak dilaporkan ke pengguna.
    pub(super) fn playback(&mut self, on_event: &dyn Fn(Event)) -> Result<(), Error> {
        let state = match self.get("/me/player", &[], on_event) {
            Err(Error::Expired) => return Err(Error::Expired),
            Err(_) => return Ok(()),
            Ok(state) => state,
        };
        let playback = Playback::read(&state);
        let uri = playback.as_ref().and_then(|now| now.song.as_ref()).map(|song| song.uri.clone());
        on_event(Event::Playback(playback.map(Box::new)));
        // Antrean hanya berubah bersama lagunya, jadi tidak perlu diminta setiap kali.
        if uri.is_some() && uri != self.queue_for {
            match self.get("/me/player/queue", &[], on_event) {
                Err(Error::Expired) => return Err(Error::Expired),
                Err(_) => {}
                Ok(found) => {
                    self.queue_for = uri;
                    let queue = found["queue"].as_array().into_iter().flatten();
                    on_event(Event::Queue(queue.filter_map(song).collect()));
                }
            }
        }
        Ok(())
    }

    pub(super) fn control(
        &mut self,
        control: Control,
        on_event: &dyn Fn(Event),
    ) -> Result<(), Error> {
        let (method, action, value) = match control {
            Control::Play => (Method::PUT, "play", None),
            Control::Pause => (Method::PUT, "pause", None),
            Control::Next => (Method::POST, "next", None),
            Control::Previous => (Method::POST, "previous", None),
            Control::Seek(ms) => (Method::PUT, "seek", Some(("position_ms", ms.to_string()))),
            Control::Volume(level) => {
                (Method::PUT, "volume", Some(("volume_percent", level.to_string())))
            }
            Control::Shuffle(on) => (Method::PUT, "shuffle", Some(("state", on.to_string()))),
            Control::Repeat(repeat) => {
                let state = match repeat {
                    Repeat::Off => "off",
                    Repeat::Context => "context",
                    Repeat::Track => "track",
                };
                (Method::PUT, "repeat", Some(("state", state.to_owned())))
            }
            Control::Queue(uri) => {
                self.queue_for = None;
                (Method::POST, "queue", Some(("uri", uri)))
            }
        };
        let target = self.target.clone();
        let mut query = Vec::new();
        query.extend(value.as_ref().map(|(name, value)| (*name, value.as_str())));
        query.extend(target.as_deref().map(|device| ("device_id", device)));
        let path = format!("/me/player/{action}");
        refused(self.call(method, &path, &query, None, on_event)).map(drop)
    }

    pub(super) fn recent(&mut self, on_event: &dyn Fn(Event)) -> Result<(), Error> {
        let found = match self.get("/me/player/recently-played", &[("limit", "50")], on_event) {
            // Login lama belum meminta izin riwayat.
            Err(Error::Status(403)) => {
                on_event(Event::Recent(None));
                return Ok(());
            }
            Err(Error::Expired) => return Err(Error::Expired),
            // Bagian tambahan di beranda; yang lama tetap tampil.
            Err(_) => return Ok(()),
            Ok(found) => found,
        };
        let mut songs: Vec<Song> = Vec::new();
        for song in found["items"].as_array().into_iter().flatten().filter_map(song) {
            if songs.len() < RECENT && songs.iter().all(|known| known.uri != song.uri) {
                songs.push(song);
            }
        }
        on_event(Event::Recent(Some(songs)));
        Ok(())
    }
}

pub(super) fn refused<T>(result: Result<T, Error>) -> Result<T, Error> {
    result.map_err(|error| match error {
        Error::Status(403) => Error::Other(tr("Perangkat itu menolak perintah ini")),
        Error::Status(404) => Error::Other(tr("Perangkat itu sudah tidak aktif")),
        error => error,
    })
}
