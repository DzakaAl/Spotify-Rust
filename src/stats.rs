//! Statistik mendengarkan. Hanya disimpan di komputer ini, satu baris JSON per pemutaran.
use crate::{
    app::{App, now_ms},
    i18n::tr_with,
    player::Song,
    soloist::data_dir,
    ui,
};
use chrono::{Datelike, Local, TimeZone, Timelike};
use serde_json::{Value, json};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    io::{self, Write},
    path::PathBuf,
};

/// Lagu yang didengar lebih singkat dari ini (atau separuhnya) dianggap dilewati.
const MIN_MS: u64 = 30_000;
/// Jeda lebih panjang antar-detak berarti komputer sempat tidur.
const MAX_TICK_MS: u64 = 3000;
const TOP: usize = 10;
const DAY_S: u64 = 86_400;

#[derive(Clone)]
pub struct Play {
    /// Detik Unix saat lagunya mulai.
    pub at: u64,
    pub ms: u64,
    pub song: Song,
}

impl Play {
    fn write(&self) -> Value {
        let song = &self.song;
        json!({
            "at": self.at, "ms": self.ms, "uri": song.uri, "title": song.title,
            "artist": song.artist, "artist_uri": song.artist_uri, "album": song.album,
            "album_uri": song.album_uri, "small": song.small, "medium": song.medium,
        })
    }

    fn read(line: &str) -> Option<Self> {
        let saved: Value = serde_json::from_str(line).ok()?;
        let text = |name: &str| saved[name].as_str().unwrap_or_default().to_owned();
        Some(Self {
            at: saved["at"].as_u64()?,
            ms: saved["ms"].as_u64()?,
            song: Song {
                uri: text("uri"),
                title: text("title"),
                artist: text("artist"),
                artist_uri: text("artist_uri"),
                album: text("album"),
                album_uri: text("album_uri"),
                small: text("small"),
                medium: text("medium"),
                ..Song::default()
            },
        })
    }
}

fn path() -> PathBuf {
    data_dir().join("history.jsonl")
}

pub fn append(play: &Play) -> io::Result<()> {
    fs::create_dir_all(data_dir())?;
    let mut options = fs::OpenOptions::new();
    options.create(true).append(true);
    // Riwayat mendengarkan bersifat pribadi.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    writeln!(options.open(path())?, "{}", play.write())
}

/// Menghitung waktu dengar lagu yang sedang diputar.
#[derive(Default)]
pub struct Listener {
    song: Option<Song>,
    ms: u64,
    last: u64,
}

impl Listener {
    /// Dipanggil tiap detik; hasilnya pemutaran yang baru selesai.
    fn tick(&mut self, now: u64, playing: bool, song: Option<&Song>) -> Option<Play> {
        let same = self.song.as_ref().map(|song| &song.uri) == song.map(|song| &song.uri);
        let elapsed = now.saturating_sub(self.last).min(MAX_TICK_MS);
        self.last = now;
        if !same {
            let done = self.finish(now);
            self.song = song.cloned();
            return done;
        }
        if playing {
            self.ms += elapsed;
        }
        // Lagu yang diulang dihitung lagi setiap kali selesai.
        let full = song.is_some_and(|song| song.duration_ms > 0 && self.ms >= song.duration_ms);
        if full { self.finish(now) } else { None }
    }

    fn finish(&mut self, now: u64) -> Option<Play> {
        let ms = std::mem::take(&mut self.ms);
        let song = self.song.as_ref()?;
        let enough = ms >= MIN_MS || (song.duration_ms > 0 && ms >= song.duration_ms / 2);
        enough.then(|| Play { at: now.saturating_sub(ms) / 1000, ms, song: song.clone() })
    }
}

#[derive(Default)]
struct Summary {
    total_ms: u64,
    songs: usize,
    artists: usize,
    streak: i32,
    top_songs: Vec<Song>,
    top_artists: Vec<Song>,
    hours: [u64; 24],
}

/// Hari dan jam setempat dari detik Unix.
fn local(at: u64) -> (i32, usize) {
    let time = Local.timestamp_opt(at as i64, 0).earliest().unwrap_or_default();
    (time.num_days_from_ce(), time.hour() as usize)
}

fn summarize(
    plays: &[Play],
    since: u64,
    today: i32,
    local: impl Fn(u64) -> (i32, usize),
) -> Summary {
    let mut summary = Summary::default();
    let (mut songs, mut artists) = (HashMap::new(), HashMap::new());
    let mut days = BTreeSet::new();
    for play in plays {
        let (day, hour) = local(play.at);
        // Rentetan hari tidak dipotong oleh rentang yang dipilih.
        days.insert(day);
        if play.at < since {
            continue;
        }
        summary.total_ms += play.ms;
        summary.hours[hour] += play.ms;
        let song: &mut Song = songs.entry(&play.song.uri).or_insert_with(|| play.song.clone());
        song.count += 1;
        let key =
            if play.song.artist_uri.is_empty() { &play.song.artist } else { &play.song.artist_uri };
        let artist: &mut Song = artists.entry(key).or_insert_with(|| Song {
            title: play.song.artist.clone(),
            uri: play.song.artist_uri.clone(),
            small: play.song.small.clone(),
            medium: play.song.medium.clone(),
            ..Song::default()
        });
        artist.count += 1;
        // Lagu kolaborasi memuat beberapa nama; yang terpendek adalah artisnya sendiri.
        if play.song.artist.len() < artist.title.len() {
            artist.title.clone_from(&play.song.artist);
        }
    }
    (summary.songs, summary.artists) = (songs.len(), artists.len());
    let top = |found: Vec<Song>| {
        let mut found = found;
        found.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.title.cmp(&b.title)));
        found.truncate(TOP);
        found
    };
    summary.top_songs = top(songs.into_values().collect());
    summary.top_artists = top(artists.into_values().collect());
    // Hari ini belum tentu sudah mendengarkan, jadi rentetannya boleh berakhir kemarin.
    let mut day = if days.contains(&today) { today } else { today - 1 };
    while days.contains(&day) {
        summary.streak += 1;
        day -= 1;
    }
    summary
}

impl App {
    /// Dipanggil tiap detik.
    pub fn tick_stats(&self) {
        let Some(window) = self.window.upgrade() else { return };
        if !window.global::<ui::Stats>().get_recording() {
            *self.listener.borrow_mut() = Listener::default();
            return;
        }
        let player = self.player.borrow();
        let done = self.listener.borrow_mut().tick(now_ms(), player.playing, player.song.as_ref());
        drop(player);
        self.save_play(done);
    }

    /// Menyimpan lagu terakhir sebelum aplikasi ditutup.
    pub fn finish_stats(&self) {
        let done = self.listener.borrow_mut().finish(now_ms());
        self.save_play(done);
    }

    fn save_play(&self, play: Option<Play>) {
        if let Some(Err(error)) = play.as_ref().map(append) {
            eprintln!("Statistik gagal disimpan: {error}");
        }
    }

    /// Menampilkan statistik `days` hari terakhir; 0 berarti semuanya.
    pub fn show_stats(&self) {
        let Some(window) = self.window.upgrade() else { return };
        let stats = window.global::<ui::Stats>();
        let text = fs::read_to_string(path()).unwrap_or_default();
        let plays: Vec<Play> = text.lines().filter_map(Play::read).collect();
        let now = now_ms() / 1000;
        let since = match stats.get_period() {
            0 => now.saturating_sub(7 * DAY_S),
            1 => now.saturating_sub(30 * DAY_S),
            _ => 0,
        };
        let summary = summarize(&plays, since, local(now).0, local);
        stats.set_minutes((summary.total_ms / 60_000) as i32);
        stats.set_songs(summary.songs as i32);
        stats.set_artists(summary.artists as i32);
        stats.set_streak(summary.streak);
        let hours: Vec<i32> = summary.hours.iter().map(|ms| (ms / 60_000) as i32).collect();
        stats.set_busiest(hours.iter().copied().max().unwrap_or(0));
        stats.set_hours(ModelRc::new(VecModel::from(hours)));
        self.top_songs.set(&summary.top_songs);
        self.top_artists.set(&summary.top_artists);
    }

    pub fn clear_stats(&self) {
        *self.listener.borrow_mut() = Listener::default();
        match fs::remove_file(path()) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                self.notify(&tr_with("Statistik gagal dihapus: {}", error));
            }
            _ => {}
        }
        self.show_stats();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(uri: &str, artist: &str) -> Song {
        Song {
            uri: uri.into(),
            title: uri.into(),
            artist: artist.into(),
            artist_uri: "spotify:artist:x".into(),
            duration_ms: 100_000,
            ..Song::default()
        }
    }

    #[test]
    fn hanya_lagu_yang_didengar_yang_dicatat() {
        let (a, b) = (song("a", "X"), song("b", "X"));
        let mut listener = Listener::default();
        let mut plays = Vec::new();
        let mut now = 1_000_000;
        let mut listen = |song: &Song, seconds: u64, playing: bool| {
            for _ in 0..seconds {
                now += 1000;
                plays.extend(listener.tick(now, playing, Some(song)));
            }
        };
        listen(&a, 41, true);
        listen(&a, 500, false);
        listen(&b, 10, true);
        // Diulang sekali penuh, lalu dilewati.
        listen(&a, 111, true);
        listen(&b, 1, true);
        let heard: Vec<_> = plays.iter().map(|play| (play.song.uri.as_str(), play.ms)).collect();
        assert_eq!(heard, [("a", 40_000), ("a", 100_000)]);
    }

    #[test]
    fn merangkum_rentang_dan_rentetan() {
        let play = |day: u64, uri: &str, artist: &str| Play {
            at: day * DAY_S + 3600 * 20,
            ms: 60_000,
            song: song(uri, artist),
        };
        let plays = [play(1, "a", "X"), play(8, "a", "X, Y"), play(9, "b", "X"), play(9, "a", "X")];
        let local = |at: u64| ((at / DAY_S) as i32, (at % DAY_S / 3600) as usize);
        let all = summarize(&plays, 0, 10, local);
        assert_eq!((all.songs, all.artists, all.streak), (2, 1, 2));
        assert_eq!((all.top_songs[0].uri.as_str(), all.top_songs[0].count), ("a", 3));
        assert_eq!((all.top_artists[0].title.as_str(), all.hours[20]), ("X", 240_000));
        let recent = summarize(&plays, 5 * DAY_S, 10, local);
        assert_eq!((recent.total_ms, recent.streak), (180_000, 2));
        assert_eq!(summarize(&plays, 0, 12, local).streak, 0);
    }

    #[test]
    fn baris_rusak_dilewati() {
        let play = Play { at: 5, ms: 40_000, song: song("a", "X") };
        let line = play.write().to_string();
        assert_eq!(Play::read(&line).map(|read| (read.at, read.song.uri)), Some((5, "a".into())));
        assert!(Play::read(&line[..line.len() / 2]).is_none());
    }
}
