//! Status pemutar: mengolah event Soloist dan menyusun perintah untuknya.
use crate::web::{Control, Playback};
use serde_json::{Value, json};

/// Lagu yang berhenti sendiri secepat ini setelah mulai dicoba sekali lagi.
const EARLY_STOP_MS: u64 = 3000;
/// Lagu yang berganti sendiri secepat ini berarti gagal diputar.
const FAILED_TRACK_MS: u64 = 2500;
/// Sebanyak ini berturut-turut berarti Spotify menolak semuanya, bukan satu lagu saja.
const FAILED_TRACKS: u32 = 3;
/// Soloist mengembalikan volume lama tidak lama setelah perangkat ini aktif.
const VOLUME_RESET_MS: u64 = 5000;
const QUEUE_LIMIT: u32 = 50;

/// Lagu, atau item koleksi lain dengan bentuk yang sama:
/// untuk playlist dan album, `artist` adalah pemilik atau artisnya dan `album` tahun terbit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub uri: String,
    pub duration_ms: u64,
    /// Alamat sampul 64 px dan 300 px.
    pub small: String,
    pub medium: String,
    pub artist_uri: String,
    pub album_uri: String,
    /// Tanggal ditambahkan ke playlist, dalam format ISO.
    pub added_at: String,
    pub description: String,
    /// Jumlah lagu di dalam playlist atau album.
    pub count: u32,
    /// Playlist milik pengguna, yang isinya boleh diubah.
    pub editable: bool,
    /// Playlist yang dibuat pengguna; yang kolaboratif bisa milik orang lain.
    pub owned: bool,
    /// Tampil di profil pemiliknya.
    pub public: bool,
}

impl Song {
    fn from_entity(item: &Value) -> Option<Self> {
        let uri = item["uri"].as_str().filter(|uri| !uri.is_empty())?;
        let info = &item["decorations"];
        let name = |entity: &Value| {
            let name = entity["decorations"]["identity"]["name"].as_str();
            name.unwrap_or_default().to_owned()
        };
        let uri_of = |entity: &Value| entity["uri"].as_str().unwrap_or_default().to_owned();
        let cover = |size: &str| {
            let covers = info["visual_identity"]["cover"].as_array();
            let found = covers.and_then(|all| all.iter().find(|cover| cover["size"] == size));
            found.and_then(|cover| cover["url"].as_str()).unwrap_or_default().to_owned()
        };
        let creators = info["creators"].as_array().into_iter().flatten();
        let artists: Vec<String> = creators.map(|creator| name(&creator["entity"])).collect();
        Some(Self {
            title: name(item),
            artist: artists.join(", "),
            album: name(&info["parent"]["entity"]),
            uri: uri.to_owned(),
            duration_ms: info["playback"]["duration_ms"].as_u64().unwrap_or(0),
            small: cover("small"),
            medium: cover("default"),
            artist_uri: uri_of(&info["creators"][0]["entity"]),
            album_uri: uri_of(&info["parent"]["entity"]),
            ..Self::default()
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Repeat {
    #[default]
    Off,
    Context,
    Track,
}

/// Kendali yang sedang diizinkan Spotify.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Actions {
    pub next: bool,
    pub previous: bool,
    pub seek: bool,
    pub shuffle: bool,
    pub repeat: bool,
}

#[derive(Default)]
struct Position {
    ms: u64,
    at: u64,
    speed: f64,
}

/// Permintaan putar terakhir, untuk mengenali lagu yang berhenti sendiri.
struct Request {
    uri: String,
    started: Option<u64>,
}

#[derive(Default)]
pub struct Player {
    pub song: Option<Song>,
    pub queue: Vec<Song>,
    pub playing: bool,
    pub volume: u64,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub actions: Actions,
    /// URI playlist atau album yang sedang diputar.
    pub context: String,
    /// Volume awal dari pengaturan; kosong setelah dipakai atau diubah pengguna.
    start_volume: Option<u64>,
    active: bool,
    active_at: u64,
    position: Position,
    queue_requested: bool,
    request: Option<Request>,
    /// Kapan lagu ini mulai; kosong setelah tindakan pengguna.
    track_at: Option<u64>,
    failed_tracks: u32,
    /// Semua lagu ditolak; dibaca dan dikosongkan oleh aplikasi.
    pub rejected: bool,
}

fn command(name: &str) -> Value {
    json!({"type": "command", "command": name})
}

fn toggle(name: &str, enabled: bool) -> Value {
    json!({"type": "command", "command": name, "enabled": enabled})
}

impl Player {
    pub fn with_volume(volume: u64) -> Self {
        Self { start_volume: Some(volume), ..Self::default() }
    }

    /// Memperbarui status dari satu event; hasilnya perintah yang perlu dikirim.
    pub fn handle(&mut self, event: &Value, now: u64) -> Vec<Value> {
        match event["type"].as_str().unwrap_or_default() {
            "auth_state" | "device_changed" => {
                self.set_active(event["is_active"] == true, now);
                if event["logged_in"] == true {
                    return vec![command("get_state"), self.ask_queue()];
                }
            }
            "playback_state" => {
                self.set_active(event["is_active"] == true, now);
                self.song = Song::from_entity(&event["item"]);
                self.set_context(&event["context"]);
                self.set_position(&event["position"]);
                self.volume = event["volume"].as_u64().unwrap_or(self.volume);
                self.set_options(&event["options"]);
                let allowed = |name: &str| event["available_actions"].get(name).is_some();
                self.actions = Actions {
                    next: allowed("skip_next"),
                    previous: allowed("skip_prev"),
                    seek: allowed("seek"),
                    shuffle: allowed("shuffle"),
                    repeat: allowed("set_repeat"),
                };
                return self.set_status(&event["status"], now);
            }
            "playback_changed" => {
                let mut commands = self.set_status(&event["status"], now);
                // Kendali yang diizinkan hanya dikirim bersama status lengkap.
                commands.push(command("get_state"));
                return commands;
            }
            "track_changed" => {
                self.song = Song::from_entity(&event["item"]);
                if self.keeps_failing(now) {
                    self.rejected = true;
                    return vec![command("pause")];
                }
                return vec![command("get_state")];
            }
            "position_sync" => self.set_position(&event["position"]),
            "volume_changed" => {
                self.volume = event["volume"].as_u64().unwrap_or(self.volume);
                let recent = self.active && now.saturating_sub(self.active_at) < VOLUME_RESET_MS;
                if let Some(volume) =
                    self.start_volume.take_if(|start| recent && *start != event["volume"])
                {
                    return vec![
                        json!({"type": "command", "command": "set_volume", "volume": volume}),
                    ];
                }
            }
            "context_changed" => self.set_context(&event["context"]),
            "options_changed" => self.set_options(&event["options"]),
            "queue_changed" => {
                // Siaran dibatasi 10 lagu, jadi daftar yang lebih panjang diminta terpisah.
                if !std::mem::take(&mut self.queue_requested) {
                    return vec![self.ask_queue()];
                }
                let upcoming = event["upcoming"].as_array().into_iter().flatten();
                self.queue = upcoming.filter_map(|e| Song::from_entity(&e["item"])).collect();
            }
            _ => {}
        }
        Vec::new()
    }

    /// Soloist melompati lagu yang ditolak tanpa memberi tahu alasannya.
    fn keeps_failing(&mut self, now: u64) -> bool {
        let quick = self.track_at.is_some_and(|at| now.saturating_sub(at) < FAILED_TRACK_MS);
        self.failed_tracks = if quick { self.failed_tracks + 1 } else { 0 };
        self.track_at = Some(now);
        self.failed_tracks >= FAILED_TRACKS
    }

    /// Pergantian lagu berikutnya berasal dari pengguna, jadi tidak dihitung gagal.
    fn user_acted(&mut self) {
        self.request = None;
        self.track_at = None;
        self.failed_tracks = 0;
    }

    fn set_active(&mut self, active: bool, now: u64) {
        if active && !self.active {
            self.active_at = now;
        }
        self.active = active;
    }

    fn ask_queue(&mut self) -> Value {
        self.queue_requested = true;
        json!({"type": "command", "command": "get_queue", "limit": QUEUE_LIMIT})
    }

    fn set_status(&mut self, status: &Value, now: u64) -> Vec<Value> {
        let status = status.as_str().unwrap_or_default();
        self.playing = matches!(status, "playing" | "buffering");
        let Some(request) = &mut self.request else {
            return Vec::new();
        };
        match (status, request.started) {
            ("playing", None) => request.started = Some(now),
            ("idle" | "paused", Some(started)) => {
                let early = now.saturating_sub(started) < EARLY_STOP_MS;
                let uri = self.request.take().map(|request| request.uri);
                if let Some(uri) = uri.filter(|_| early) {
                    return vec![json!({"type": "command", "command": "play", "uri": uri})];
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn set_position(&mut self, position: &Value) {
        self.position = Position {
            ms: position["position_ms"].as_u64().unwrap_or(0),
            at: position["timestamp_ms"].as_u64().unwrap_or(0),
            speed: position["speed"].as_f64().unwrap_or(0.0),
        };
    }

    fn set_context(&mut self, context: &Value) {
        self.context = context["uri"].as_str().unwrap_or_default().to_owned();
    }

    fn set_options(&mut self, options: &Value) {
        self.shuffle = options["shuffle"] == true;
        self.repeat = match options["repeat"].as_str() {
            Some("context") => Repeat::Context,
            Some("track") => Repeat::Track,
            _ => Repeat::Off,
        };
    }

    /// Posisi lagu saat ini, dihitung dari sinkronisasi terakhir.
    pub fn position_ms(&self, now: u64) -> u64 {
        let moved = now.saturating_sub(self.position.at) as f64 * self.position.speed;
        let moved = if self.playing { moved as u64 } else { 0 };
        let duration = self.song.as_ref().map_or(0, |song| song.duration_ms);
        (self.position.ms + moved).min(duration)
    }

    /// Musik pindah ke perangkat lain.
    pub fn deactivated(&mut self) {
        self.active = false;
    }

    pub fn refresh(&mut self) -> Vec<Value> {
        vec![command("get_state"), self.ask_queue()]
    }

    /// Meniru keadaan perangkat lain yang sedang memutar.
    pub fn mirror(&mut self, playback: Playback, now: u64) {
        self.user_acted();
        self.song = playback.song;
        self.playing = playback.playing;
        self.context = playback.context;
        self.position = Position { ms: playback.position_ms, at: now, speed: 1.0 };
        self.volume = playback.volume;
        self.shuffle = playback.shuffle;
        self.repeat = playback.repeat;
        self.actions = playback.actions;
    }

    /// Hasil perintah ke perangkat lain, ditampilkan sebelum kabar berikutnya datang.
    pub fn expect(&mut self, control: &Control, now: u64) {
        match control {
            Control::Play | Control::Pause => {
                let ms = self.position_ms(now);
                self.position = Position { ms, at: now, speed: 1.0 };
                self.playing = *control == Control::Play;
            }
            Control::Seek(ms) => self.position = Position { ms: *ms, at: now, speed: 1.0 },
            Control::Volume(level) => self.volume = *level,
            Control::Shuffle(on) => self.shuffle = *on,
            Control::Repeat(repeat) => self.repeat = *repeat,
            Control::Next | Control::Previous | Control::Queue(_) => {}
        }
    }

    pub fn remaining_ms(&self, now: u64) -> u64 {
        let duration = self.song.as_ref().map_or(0, |song| song.duration_ms);
        duration.saturating_sub(self.position_ms(now))
    }

    /// Posisi pada bagian lagu `at`, dari 0 sampai 1.
    pub fn position_at(&self, at: f32) -> u64 {
        let duration = self.song.as_ref().map_or(0, |song| song.duration_ms);
        (duration as f64 * f64::from(at.clamp(0.0, 1.0))) as u64
    }

    /// Menjadikan Soloist perangkat aktif jika belum.
    fn activated(&self, command: Value) -> Vec<Value> {
        if self.active { vec![command] } else { vec![self::command("activate"), command] }
    }

    pub fn play(&mut self, uri: &str) -> Vec<Value> {
        self.user_acted();
        self.request = Some(Request { uri: uri.to_owned(), started: None });
        self.activated(json!({"type": "command", "command": "play", "uri": uri}))
    }

    pub fn toggle_play(&mut self) -> Vec<Value> {
        self.user_acted();
        if self.playing { vec![command("pause")] } else { self.activated(command("play")) }
    }

    pub fn next(&mut self) -> Vec<Value> {
        self.user_acted();
        vec![command("skip_next")]
    }

    pub fn previous(&mut self) -> Vec<Value> {
        self.user_acted();
        vec![command("skip_prev")]
    }

    /// `at` adalah bagian lagu, dari 0 sampai 1.
    pub fn seek(&self, at: f32) -> Vec<Value> {
        vec![json!({"type": "command", "command": "seek", "position_ms": self.position_at(at)})]
    }

    /// `level` dari 0 sampai 1.
    pub fn set_volume(&mut self, level: f32) -> Vec<Value> {
        self.start_volume = None;
        let volume = (level.clamp(0.0, 1.0) * 100.0).round() as u64;
        vec![json!({"type": "command", "command": "set_volume", "volume": volume})]
    }

    pub fn add_to_queue(&self, uri: &str) -> Vec<Value> {
        vec![json!({"type": "command", "command": "add_to_queue", "uri": uri})]
    }

    pub fn toggle_shuffle(&self) -> Vec<Value> {
        vec![toggle("set_shuffle", !self.shuffle)]
    }

    /// Mati, lalu ulangi semua, lalu ulangi satu lagu. Urutan perintahnya mengikuti dokumentasi.
    pub fn cycle_repeat(&self) -> Vec<Value> {
        match self.repeat {
            Repeat::Off => {
                vec![toggle("set_repeat_track", false), toggle("set_repeat_context", true)]
            }
            Repeat::Context => {
                vec![toggle("set_repeat_context", false), toggle("set_repeat_track", true)]
            }
            Repeat::Track => {
                vec![toggle("set_repeat_track", false), toggle("set_repeat_context", false)]
            }
        }
    }
}

impl Repeat {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Context,
            Self::Context => Self::Track,
            Self::Track => Self::Off,
        }
    }
}

/// Mengubah tautan atau URI lagu, album, dan playlist menjadi URI Spotify.
pub fn parse_link(input: &str) -> Option<String> {
    let input = input.trim();
    let path = match input.strip_prefix("spotify:") {
        Some(rest) => rest.replace(':', "/"),
        None => input.split_once("open.spotify.com/")?.1.to_owned(),
    };
    let mut parts = path.split(['/', '?', '#']).skip_while(|part| part.starts_with("intl-"));
    let kind = parts.next().filter(|kind| matches!(*kind, "track" | "album" | "playlist"))?;
    let id = parts.next()?;
    let valid = id.len() == 22 && id.bytes().all(|byte| byte.is_ascii_alphanumeric());
    valid.then(|| format!("spotify:{kind}:{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "6rqhFgbbKwnb9MLmUQDhG6";

    fn status(name: &str) -> Value {
        json!({"type": "playback_changed", "status": name})
    }

    fn plays(commands: &[Value]) -> usize {
        commands.iter().filter(|command| command["command"] == "play").count()
    }

    #[test]
    fn mengenali_tautan_yang_didukung() {
        for kind in ["track", "album", "playlist"] {
            let uri = format!("spotify:{kind}:{ID}");
            for link in [
                uri.clone(),
                format!(" https://open.spotify.com/{kind}/{ID}?si=abc "),
                format!("https://open.spotify.com/intl-id/{kind}/{ID}"),
            ] {
                assert_eq!(parse_link(&link).as_deref(), Some(uri.as_str()));
            }
        }
        for link in ["", "halo", "spotify:track:pendek", "https://example.com/track/x"] {
            assert_eq!(parse_link(link), None);
        }
        assert_eq!(parse_link(&format!("spotify:episode:{ID}")), None);
    }

    #[test]
    fn meniru_perangkat_lain() {
        let mut player = Player::default();
        let song = Song { duration_ms: 100_000, ..Song::default() };
        player.song = Some(song);
        player.expect(&Control::Seek(10_000), 1000);
        player.expect(&Control::Play, 1000);
        assert_eq!(player.position_ms(3000), 12_000);
        player.expect(&Control::Pause, 3000);
        assert!(!player.playing);
        assert_eq!(player.position_ms(9000), 12_000);
        assert_eq!(player.position_at(0.5), 50_000);
    }

    #[test]
    fn mencoba_sekali_lagi_jika_lagu_berhenti_sendiri() {
        let mut player = Player::default();
        assert_eq!(player.play("spotify:track:a")[0]["command"], "activate");
        // Status diam sebelum lagu mulai bukan kegagalan.
        assert_eq!(plays(&player.handle(&status("idle"), 0)), 0);
        player.handle(&status("playing"), 1000);
        assert_eq!(plays(&player.handle(&status("idle"), 1400)), 1);
        player.handle(&status("playing"), 2000);
        assert_eq!(plays(&player.handle(&status("idle"), 2400)), 0);
    }

    #[test]
    fn jeda_dari_pengguna_tidak_diputar_ulang() {
        let mut player = Player::default();
        player.play("spotify:track:a");
        player.handle(&status("playing"), 1000);
        assert_eq!(player.toggle_play()[0]["command"], "pause");
        assert_eq!(plays(&player.handle(&status("paused"), 1400)), 0);
    }

    #[test]
    fn berhenti_jika_semua_lagu_ditolak() {
        let changed = |n: u32| json!({"type": "track_changed", "item": {"uri": format!("spotify:track:{n}")}});
        let mut player = Player::default();
        for n in 0..3 {
            player.handle(&changed(n), u64::from(n) * 1400);
            assert!(!player.rejected);
        }
        assert_eq!(player.handle(&changed(3), 4200)[0]["command"], "pause");
        assert!(player.rejected);
    }

    #[test]
    fn melompat_cepat_oleh_pengguna_bukan_kegagalan() {
        let changed = |n: u32| json!({"type": "track_changed", "item": {"uri": format!("spotify:track:{n}")}});
        let mut player = Player::default();
        for n in 0..8 {
            player.next();
            player.handle(&changed(n), u64::from(n) * 500);
        }
        assert!(!player.rejected);
    }

    #[test]
    fn volume_awal_dipertahankan_sekali() {
        let changed = |volume: u64| json!({"type": "volume_changed", "volume": volume});
        let mut player = Player::with_volume(40);
        player.handle(&json!({"type": "device_changed", "is_active": true}), 1000);
        assert_eq!(player.handle(&changed(100), 1500)[0]["volume"], 40);
        // Perubahan berikutnya, misalnya dari HP, dibiarkan.
        assert!(player.handle(&changed(80), 2000).is_empty());
    }

    #[test]
    fn posisi_maju_hanya_saat_memutar() {
        let mut player = Player {
            song: Some(Song { duration_ms: 10_000, ..Song::default() }),
            ..Player::default()
        };
        let position = json!({"position_ms": 1000, "timestamp_ms": 5000, "speed": 1.0});
        player.handle(&json!({"type": "position_sync", "position": position}), 5000);
        assert_eq!(player.position_ms(7000), 1000);
        player.handle(&status("playing"), 5000);
        assert_eq!(player.position_ms(7000), 3000);
        assert_eq!(player.position_ms(99_000), 10_000);
    }

    #[test]
    fn antrean_penuh_diminta_tanpa_berulang_terus() {
        let mut player = Player::default();
        let item = json!({"uri": "spotify:track:a", "decorations": {}});
        let event = json!({"type": "queue_changed", "upcoming": [{"item": item}]});
        assert_eq!(player.handle(&event, 0)[0]["command"], "get_queue");
        assert!(player.handle(&event, 0).is_empty());
        assert_eq!(player.queue.len(), 1);
    }
}
