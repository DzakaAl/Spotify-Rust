//! Lirik dari AMLL (waktu per kata), LyricsPlus (per kata, kalau diizinkan), atau LRCLIB:
//! hanya diambil saat panelnya terlihat, dan hanya disimpan di RAM.
//!
//! Modul ini sengaja tidak mengenal Soloist: tidak ada lirik yang dikirim ke proses itu,
//! dicatat di log, atau ditulis ke berkas.
use crate::{
    app::{App, now_ms, with_app},
    player::Song,
    ui, web,
};
use serde_json::Value;
use slint::{
    ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel,
    winit_030::WinitWindowAccessor,
};
use std::{
    collections::VecDeque,
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, Instant},
};

/// LRCLIB meminta aplikasi memperkenalkan diri.
const USER_AGENT: &str =
    concat!("SpotifyRust/", env!("CARGO_PKG_VERSION"), " (", env!("CARGO_PKG_REPOSITORY"), ")");
/// Lagu yang dilewati dengan cepat tidak perlu dicarikan lirik.
const SETTLE: Duration = Duration::from_millis(300);
/// Lama berhenti meminta kalau LRCLIB membatasi tanpa menyebut waktunya.
const PAUSE: u64 = 60;
/// Lirik yang waktunya per kata, dari database terbuka (CC0). Dicari menurut ID lagu.
const WORD_TIMED: &str =
    "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/main/spotify-lyrics";
/// Waktu per kata untuk lebih banyak lagu, dari server komunitas. Hanya kalau diizinkan.
const PLUS: &str = "https://lyricsplus.binimum.org";
/// Hanya pelengkap, jadi tidak boleh lama menahan LRCLIB.
const WORD_TIMED_WAIT: Duration = Duration::from_secs(4);
const MAX_BYTES: u64 = 1024 * 1024;
/// Liriknya dikirim oleh siapa saja, jadi jumlah dan panjang barisnya dibatasi.
const MAX_LINES: usize = 500;
const MAX_CHARS: usize = 300;
/// Lirik yang diingat, supaya lagu yang sama tidak diminta lagi.
const REMEMBERED: usize = 10;
/// Baris disorot sedikit lebih awal supaya terasa pas dengan suaranya.
const LEAD: u64 = 150;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// Waktu mulai dalam milidetik.
    pub at: u64,
    pub text: String,
    /// Titik waktu di dalam baris: urutan huruf (spasi tidak dihitung) dan milidetiknya.
    /// Kosong kalau liriknya hanya punya waktu per baris.
    pub words: Vec<(usize, u64)>,
}

#[derive(Clone, Debug, PartialEq)]
enum Lyrics {
    Missing,
    Instrumental,
    Plain(Vec<String>),
    Synced(Vec<Line>),
}

/// Lagu yang dicari, dan apakah LyricsPlus boleh ditanya.
struct Request {
    song: Song,
    plus: bool,
}

/// Alamat ketiga penyedia lirik.
struct Servers<'a> {
    timed: &'a str,
    plus: &'a str,
    lines: &'a str,
}

#[derive(Default)]
pub struct State {
    worker: Option<Sender<Request>>,
    known: VecDeque<(String, Lyrics)>,
    /// Lagu yang liriknya tampil atau sedang dicari: URI, judul, dan artisnya.
    key: String,
    /// Kosong kalau liriknya tidak punya waktu.
    lines: Vec<Line>,
    timer: Timer,
}

impl App {
    /// Panelnya baru dibuka, atau pengguna meminta coba lagi.
    pub fn open_lyrics(&self) {
        self.lyrics.borrow_mut().key.clear();
        self.tick_lyrics();
    }

    pub fn seek_lyrics(&self, row: usize) {
        let Some(window) = self.window.upgrade() else { return };
        let time = self.lyrics.borrow().lines.get(row).map(|line| line.at);
        let duration = self.player.borrow().song.as_ref().map_or(0, |song| song.duration_ms);
        if let Some(time) = time
            && duration > 0
            && self.player.borrow().actions.seek
        {
            window.global::<ui::Player>().invoke_seek((time as f64 / duration as f64) as f32);
        }
    }

    /// Mencari lirik lagu yang diputar dan menyorot barisnya.
    pub fn tick_lyrics(&self) {
        let Some(window) = self.window.upgrade() else { return };
        let panel = window.global::<ui::Lyrics>();
        let navigation = window.global::<ui::Navigation>();
        // Baru dimatikan di pengaturan.
        if !panel.get_enabled() && navigation.get_panel() == ui::Panel::Lyrics {
            navigation.set_panel(ui::Panel::Now);
        }
        // Wayland tidak memberi tahu keadaan ini, dan catatan Slint sendiri tidak ikut pulih.
        let minimized = window.window().with_winit_window(|window| window.is_minimized());
        let minimized = minimized.flatten() == Some(true);
        let expanded = self.lyrics_screen.borrow().is_open();
        let shown = navigation.get_shown_panel() == ui::Panel::Lyrics
            && !window.global::<ui::Shell>().get_mini()
            && window.window().is_visible()
            && !minimized;
        let visible = panel.get_enabled() && (shown || expanded);
        let player = self.player.borrow();
        let Some(song) = player.song.as_ref().filter(|_| visible) else { return };
        let mut state = self.lyrics.borrow_mut();
        // Judul bisa menyusul setelah lagunya dimulai, jadi ikut menentukan pencarian.
        // Begitu juga pilihan LyricsPlus, supaya liriknya dicari lagi saat diubah.
        let plus = panel.get_plus();
        let mark = if plus { " +" } else { "" };
        let key = format!("{} {} {}{mark}", song.uri, song.title, song.artist);
        if state.key != key {
            state.key.clone_from(&key);
            panel.set_song(key.as_str().into());
            let known = state.known.iter().find(|(known, _)| *known == key);
            if let Some(lyrics) = known.map(|(_, lyrics)| lyrics.clone()) {
                return state.show(&panel, Some(lyrics));
            }
            state.show(&panel, None);
            panel.set_status(ui::LyricsStatus::Loading);
            let song = Song { uri: key, ..song.clone() };
            let _ = state.worker.get_or_insert_with(start).send(Request { song, plus });
            return;
        }
        let position = player.position_ms(now_ms()) + LEAD;
        let next = state.after(position);
        panel.set_active(next as i32 - 1);
        // Sisanya diperiksa lagi oleh pewaktu tiap detik.
        if let Some(wait) = state.lines.get(next).map(|line| line.at - position)
            && player.playing
            && wait < 1100
        {
            state.wake_in(wait + 1);
        }
    }

    fn lyrics_found(&self, key: String, result: Option<Lyrics>) {
        let Some(window) = self.window.upgrade() else { return };
        let panel = window.global::<ui::Lyrics>();
        let mut state = self.lyrics.borrow_mut();
        if let Some(lyrics) = &result {
            state.known.retain(|(known, _)| *known != key);
            state.known.push_back((key.clone(), lyrics.clone()));
            if state.known.len() > REMEMBERED {
                state.known.pop_front();
            }
        }
        // Jawaban untuk lagu yang sudah lewat hanya diingat.
        if state.key == key {
            let failed = result.is_none();
            state.show(&panel, result);
            if failed {
                panel.set_status(ui::LyricsStatus::Failed);
            }
            drop(state);
            self.tick_lyrics_screens();
        }
    }
}

impl State {
    /// Baris pertama yang belum dimulai.
    fn after(&self, position: u64) -> usize {
        self.lines.partition_point(|line| line.at <= position)
    }

    /// Baris bertitik waktu milik lagu itu; `None` selama belum ditemukan.
    pub fn timed(&self, uri: &str) -> Option<&[Line]> {
        let found = self.key.split(' ').next() == Some(uri) && !self.lines.is_empty();
        found.then_some(self.lines.as_slice())
    }

    fn show(&mut self, panel: &ui::Lyrics, lyrics: Option<Lyrics>) {
        self.lines.clear();
        let (status, lines) = match lyrics {
            None | Some(Lyrics::Missing) => (ui::LyricsStatus::Missing, Vec::new()),
            Some(Lyrics::Instrumental) => (ui::LyricsStatus::Instrumental, Vec::new()),
            Some(Lyrics::Plain(lines)) => (ui::LyricsStatus::Plain, lines),
            Some(Lyrics::Synced(lines)) => {
                self.lines.clone_from(&lines);
                let lines = lines.into_iter().map(|line| line.text).collect();
                (ui::LyricsStatus::Synced, lines)
            }
        };
        let lines: Vec<SharedString> = lines.into_iter().map(Into::into).collect();
        panel.set_active(-1);
        panel.set_lines(ModelRc::new(VecModel::from(lines)));
        panel.set_status(status);
        // Barisnya harus tersusun dulu sebelum bisa digulir ke yang aktif.
        self.wake_in(60);
    }

    fn wake_in(&self, ms: u64) {
        self.timer.start(TimerMode::SingleShot, Duration::from_millis(ms), || {
            with_app(App::tick_lyrics);
        });
    }
}

fn start() -> Sender<Request> {
    let (songs, requests) = channel();
    std::thread::spawn(move || {
        let lines = format!("{}/api/get", web::server("https://lrclib.net"));
        let timed = web::server(WORD_TIMED);
        let plus = format!("{}/v2/lyrics/get", web::server(PLUS));
        let servers = Servers { timed: &timed, plus: &plus, lines: &lines };
        work(&web::agent(), &requests, &servers, |uri, result| {
            let _ = slint::invoke_from_event_loop(move || {
                with_app(|app| app.lyrics_found(uri, result));
            });
        });
    });
    songs
}

fn work(
    agent: &ureq::Agent,
    requests: &Receiver<Request>,
    servers: &Servers,
    found: impl Fn(String, Option<Lyrics>),
) {
    let mut paused = Instant::now();
    let mut timed_paused = Instant::now();
    let mut plus_paused = Instant::now();
    let mut last: Option<(String, Lyrics)> = None;
    while let Ok(mut request) = requests.recv() {
        while let Ok(newer) = requests.recv_timeout(SETTLE) {
            request = newer;
        }
        let Request { song, plus } = request;
        if let Some((_, lyrics)) = last.as_ref().filter(|(uri, _)| *uri == song.uri) {
            found(song.uri, Some(lyrics.clone()));
            continue;
        }
        let timed = word_timed(agent, servers.timed, &song, &mut timed_paused).or_else(|| {
            plus.then(|| from_plus(agent, servers.plus, &song, &mut plus_paused)).flatten()
        });
        let result = match timed {
            Some(lines) => Some(Lyrics::Synced(lines)),
            None if Instant::now() < paused => None,
            None => find(agent, servers.lines, &song, &mut paused),
        };
        last = result.clone().map(|lyrics| (song.uri.clone(), lyrics));
        found(song.uri, result);
    }
}

/// Lirik AMLL untuk lagu itu; `None` kalau tidak ada atau gagal, lalu penyedia berikutnya yang
/// ditanya.
fn word_timed(
    agent: &ureq::Agent,
    url: &str,
    song: &Song,
    paused: &mut Instant,
) -> Option<Vec<Line>> {
    // Pengenalnya memuat judul dan artis sesudah URI.
    let id = song.uri.split(' ').next()?.strip_prefix("spotify:track:")?;
    let valid = id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric());
    if !valid || Instant::now() < *paused {
        return None;
    }
    let body = supplement(agent.get(format!("{url}/{id}.ttml")), "AMLL", paused)?;
    parse_ttml(&body).filter(|lines| !lines.is_empty())
}

/// Lirik LyricsPlus; `None` kalau tidak ada, gagal, atau hanya punya waktu per baris.
fn from_plus(
    agent: &ureq::Agent,
    url: &str,
    song: &Song,
    paused: &mut Instant,
) -> Option<Vec<Line>> {
    // Remaster memakai rekaman yang sama; versi lain, misalnya konser, waktunya berbeda.
    let title = match song.title.split_once(" - ") {
        Some((title, version)) if version.to_lowercase().contains("remaster") => title,
        _ => song.title.as_str(),
    };
    if title.is_empty() || song.artist.is_empty() || Instant::now() < *paused {
        return None;
    }
    let mut request = agent.get(url).query("title", title).query("artist", &song.artist);
    if song.duration_ms > 0 {
        request = request.query("duration", song.duration_ms.div_ceil(1000).to_string());
    }
    let body = supplement(request, "LyricsPlus", paused)?;
    read_plus(&serde_json::from_str(&body).ok()?, title, song.duration_ms)
}

/// Isi jawaban penyedia pelengkap. Yang gagal tidak ditanya lagi selama `PAUSE`.
fn supplement(
    request: ureq::RequestBuilder<ureq::typestate::WithoutBody>,
    name: &str,
    paused: &mut Instant,
) -> Option<String> {
    let request = request.header("User-Agent", "SpotifyRust");
    let Ok(mut response) = request.config().timeout_global(Some(WORD_TIMED_WAIT)).build().call()
    else {
        eprintln!("[LIRIK] {name} tidak bisa dihubungi");
        *paused = Instant::now() + Duration::from_secs(PAUSE);
        return None;
    };
    match response.status().as_u16() {
        200 => {
            let body = response.body_mut().with_config().limit(MAX_BYTES).read_to_string();
            if body.is_err() {
                eprintln!("[LIRIK] jawaban {name} terputus");
                *paused = Instant::now() + Duration::from_secs(PAUSE);
            }
            body.ok()
        }
        404 => None,
        status => {
            eprintln!("[LIRIK] {name} menjawab {status}");
            *paused = Instant::now() + Duration::from_secs(PAUSE);
            None
        }
    }
}

/// Membaca jawaban LyricsPlus: `syllabus` berisi suku kata, dan spasinya menandai akhir kata.
/// `None` kalau waktunya bukan per kata atau liriknya milik lagu atau versi lain.
fn read_plus(found: &Value, title: &str, duration: u64) -> Option<Vec<Line>> {
    if found["type"] != "Word" {
        return None;
    }
    let plain = |text: &str| -> String {
        text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
    };
    if let Some(other) = found["metadata"]["title"].as_str() {
        let (other, title) = (plain(other), plain(title));
        if !other.contains(&title) && !title.contains(&other) {
            return None;
        }
    }
    let mut lines = Vec::new();
    for line in found["lyrics"].as_array()?.iter().take(MAX_LINES) {
        let mut text = String::new();
        let mut words: Vec<(usize, u64)> = Vec::new();
        let mut count = 0;
        for part in line["syllabus"].as_array().into_iter().flatten() {
            let Some(sung) = part["text"].as_str().filter(|_| part["isBackground"] != true) else {
                continue;
            };
            // Waktu yang mundur diabaikan.
            let at = part["time"].as_u64();
            let at = at.filter(|at| words.last().is_none_or(|last| last.1 <= *at));
            if let Some(at) = at.filter(|_| !sung.trim().is_empty()) {
                words.push((count, at));
            }
            count += sung.chars().filter(|c| !c.is_whitespace()).count();
            text.push_str(sung);
        }
        let text = shortened(&text.split_whitespace().collect::<Vec<_>>().join(" "));
        let Some(at) = words.first().map(|word| word.1) else { continue };
        // Sebelum lirik pertama sering ada daftar pencipta, misalnya "Composed by：Nama".
        if text.is_empty() || (lines.is_empty() && text.contains('：')) {
            continue;
        }
        words.truncate(MAX_CHARS);
        lines.push(Line { at, text, words });
    }
    lines.sort_by_key(|line| line.at);
    let last = lines.last()?.at;
    (duration == 0 || last < duration).then_some(lines)
}

/// Membaca TTML: satu `p` per baris, satu `span` per kata atau suku kata. Terjemahan, ejaan
/// Latin, dan suara latar dilewati. `None` untuk bentuk yang tidak dikenal.
fn parse_ttml(text: &str) -> Option<Vec<Line>> {
    const ROLE: (&str, &str) = ("http://www.w3.org/ns/ttml#metadata", "role");
    let options = roxmltree::ParsingOptions { nodes_limit: 60_000, ..Default::default() };
    let document = roxmltree::Document::parse_with_options(text, options).ok()?;
    let time = |node: roxmltree::Node| node.attribute("begin").and_then(clock_time);
    let mut lines = Vec::new();
    for p in document.descendants().filter(|node| node.tag_name().name() == "p").take(MAX_LINES) {
        let mut text = String::new();
        let mut words: Vec<(usize, u64)> = Vec::new();
        let mut count = 0;
        for child in p.children().filter(|child| child.attribute(ROLE).is_none()) {
            let part = if child.is_text() {
                child.text().unwrap_or_default()
            } else if child.is_element() {
                if child.children().any(|inner| inner.is_element()) {
                    return None;
                }
                let part = child.text().unwrap_or_default();
                // Waktu yang mundur diabaikan.
                let at = time(child).filter(|at| words.last().is_none_or(|last| last.1 <= *at));
                if let Some(at) = at.filter(|_| !part.trim().is_empty()) {
                    words.push((count, at));
                }
                part
            } else {
                continue;
            };
            count += part.chars().filter(|c| !c.is_whitespace()).count();
            text.push_str(part);
        }
        let text = shortened(&text.split_whitespace().collect::<Vec<_>>().join(" "));
        let Some(at) = words.first().map(|word| word.1).or_else(|| time(p)) else { continue };
        if !text.is_empty() {
            words.truncate(MAX_CHARS);
            lines.push(Line { at, text, words });
        }
    }
    lines.sort_by_key(|line| line.at);
    Some(lines)
}

/// `jam:menit:detik.pecahan`, `menit:detik`, atau hanya detik, menjadi milidetik.
fn clock_time(text: &str) -> Option<u64> {
    let mut total = 0.0;
    for part in text.trim().trim_end_matches('s').split(':') {
        let value: f64 = part.parse().ok()?;
        total = total * 60.0 + value;
    }
    (0.0..86_400.0).contains(&total).then(|| (total * 1000.0).round() as u64)
}

/// `None` jika gagal, jadi boleh dicoba lagi.
fn find(agent: &ureq::Agent, url: &str, song: &Song, paused: &mut Instant) -> Option<Lyrics> {
    let simple = simplified(song);
    let names = [Some((song.title.as_str(), song.artist.as_str())), simple];
    for (title, artist) in names.into_iter().flatten() {
        if title.is_empty() || artist.is_empty() {
            continue;
        }
        let mut request = agent
            .get(url)
            .header("User-Agent", USER_AGENT)
            .query("track_name", title)
            .query("artist_name", artist);
        if song.duration_ms > 0 {
            request = request.query("duration", (song.duration_ms.div_ceil(1000)).to_string());
        }
        let mut response = match request.call() {
            Ok(response) => response,
            Err(_) => {
                eprintln!("[LIRIK] LRCLIB tidak bisa dihubungi");
                return None;
            }
        };
        match response.status().as_u16() {
            200 => {
                let body = response.body_mut().with_config().limit(MAX_BYTES).read_to_string();
                return Some(read(&serde_json::from_str(&body.ok()?).ok()?));
            }
            404 => {}
            status => {
                if status == 429 {
                    let wait = response.headers().get("retry-after");
                    let wait = wait.and_then(|wait| wait.to_str().ok()?.trim().parse().ok());
                    *paused = Instant::now() + Duration::from_secs(wait.unwrap_or(PAUSE).min(3600));
                }
                eprintln!("[LIRIK] LRCLIB menjawab {status}");
                return None;
            }
        }
    }
    Some(Lyrics::Missing)
}

/// Judul tanpa keterangan versi dan hanya artis pertama; `None` jika sama saja.
fn simplified(song: &Song) -> Option<(&str, &str)> {
    let title = song.title.split(" - ").next().unwrap_or_default();
    let artist = song.artist.split(", ").next().unwrap_or_default();
    (title != song.title || artist != song.artist).then_some((title, artist))
}

fn read(found: &Value) -> Lyrics {
    if found["instrumental"] == true {
        return Lyrics::Instrumental;
    }
    let synced = parse(found["syncedLyrics"].as_str().unwrap_or_default());
    if !synced.is_empty() {
        return Lyrics::Synced(synced);
    }
    let plain = found["plainLyrics"].as_str().unwrap_or_default().trim();
    if plain.is_empty() {
        return Lyrics::Missing;
    }
    Lyrics::Plain(plain.lines().take(MAX_LINES).map(|line| shortened(line.trim())).collect())
}

fn shortened(line: &str) -> String {
    line.chars().take(MAX_CHARS).collect()
}

/// Membaca format LRC; satu baris boleh punya beberapa waktu.
fn parse(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut offset = 0;
    for line in text.lines() {
        let mut rest = line.trim();
        let mut times = Vec::new();
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|rest| rest.split_once(']'))
        {
            if let Some(time) = timestamp(tag) {
                if lines.len() + times.len() < MAX_LINES {
                    times.push(time);
                }
            } else if let Some(value) = tag.strip_prefix("offset:") {
                offset = value.trim().parse::<i64>().unwrap_or(0);
            } else {
                break;
            }
            rest = after.trim_start();
        }
        if times.is_empty() {
            continue;
        }
        // Dipotong dulu, karena waktu per kata ikut dihitung dan bisa sangat banyak.
        let rest = rest.char_indices().nth(MAX_CHARS * 8).map_or(rest, |(end, _)| &rest[..end]);
        let (text, words) = without_word_times(rest);
        let text = shortened(&text);
        let count = text.split_whitespace().count();
        let text = if text.is_empty() { "♪".to_owned() } else { text };
        // Waktu per kata hanya dipakai kalau tiap kata mendapat satu dan barisnya sekali.
        let words = if times.len() == 1 && words.len() == count { words } else { Vec::new() };
        let mut letters = 0;
        let starts = text.split_whitespace().map(|word| {
            let start = letters;
            letters += word.chars().count();
            start
        });
        let words: Vec<_> = starts.zip(words).collect();
        lines.extend(times.into_iter().map(|at| Line {
            at,
            text: text.clone(),
            words: words.clone(),
        }));
    }
    // Nilai positif berarti liriknya muncul lebih awal.
    for line in &mut lines {
        let shift = offset.saturating_neg();
        line.at = line.at.saturating_add_signed(shift);
        line.words.iter_mut().for_each(|(_, at)| *at = at.saturating_add_signed(shift));
    }
    lines.sort_by_key(|line| line.at);
    lines
}

/// `menit:detik.pecahan` menjadi milidetik.
fn timestamp(tag: &str) -> Option<u64> {
    let (minutes, seconds) = tag.split_once(':')?;
    let minutes: u32 = minutes.trim().parse().ok()?;
    let seconds: f64 = seconds.replace(':', ".").parse().ok()?;
    let valid = (0.0..60.0).contains(&seconds);
    valid.then(|| u64::from(minutes) * 60_000 + (seconds * 1000.0).round() as u64)
}

/// Memisahkan waktu per kata, misalnya `<00:12.30>`, dari teksnya.
/// Waktu hanya dikembalikan kalau tiap kata didahului waktunya sendiri.
fn without_word_times(line: &str) -> (String, Vec<u64>) {
    let mut text = String::new();
    let mut times = Vec::new();
    let mut waiting = None;
    let mut timed = true;
    let mut take = |part: &str, waiting: &mut Option<u64>, timed: &mut bool| {
        let mut inside = text.chars().last().is_some_and(|c: char| !c.is_whitespace());
        for c in part.chars() {
            if !c.is_whitespace() && !inside {
                match waiting.take() {
                    Some(time) => times.push(time),
                    None => *timed = false,
                }
            }
            inside = !c.is_whitespace();
        }
        text.push_str(part);
    };
    let mut rest = line;
    while let Some((before, after)) = rest.split_once('<') {
        take(before, &mut waiting, &mut timed);
        match after.split_once('>').and_then(|(tag, after)| Some((timestamp(tag)?, after))) {
            Some((time, after)) => {
                waiting = Some(time);
                rest = after;
            }
            None => {
                take("<", &mut waiting, &mut timed);
                rest = after;
            }
        }
    }
    take(rest, &mut waiting, &mut timed);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if !timed {
        times.clear();
    }
    (text, times)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        cell::RefCell,
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };

    fn song(uri: &str, title: &str, artist: &str) -> Song {
        Song {
            uri: uri.into(),
            title: title.into(),
            artist: artist.into(),
            album: "Album rahasia".into(),
            duration_ms: 200_400,
            ..Song::default()
        }
    }

    fn plain(uri: &str, title: &str) -> Request {
        Request { song: song(uri, title, "X"), plus: false }
    }

    const NOWHERE: &str = "http://127.0.0.1:1";

    /// Server yang memberi jawaban berurutan, lalu mengembalikan semua permintaannya.
    fn serve(answers: Vec<&'static str>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/api/get", server.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            let serve = |answer: &str| {
                let (mut stream, _) = server.accept().unwrap();
                let lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let head: Vec<String> =
                    lines.map(Result::unwrap).take_while(|line| !line.is_empty()).collect();
                stream.write_all(answer.as_bytes()).unwrap();
                head.join("\n")
            };
            answers.into_iter().map(serve).collect()
        });
        (url, thread)
    }

    const NOT_FOUND: &str = "HTTP/1.1 404 X\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
    const LIMITED: &str =
        "HTTP/1.1 429 X\r\nRetry-After: 30\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
    const BROKEN: &str = "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\n{\"a";
    const PLAIN: &str = "HTTP/1.1 200 OK\r\nContent-Length: 21\r\nConnection: close\r\n\r\n{\"plainLyrics\":\"la\"} ";

    const PLUS_WORD: &str = "HTTP/1.1 200 OK\r\nContent-Length: 73\r\nConnection: close\r\n\r\n{\"type\":\"Word\",\"lyrics\":[{\"syllabus\":[{\"time\":1000,\"text\":\"satu dua\"}]}]}";

    fn agent() -> ureq::Agent {
        ureq::Agent::config_builder().http_status_as_error(false).build().into()
    }

    #[test]
    fn membaca_waktu_lirik() {
        let text = "[ar:Artis]\n[00:10.50]Dua\n[00:01.2] Satu\n[01:00.123][00:30]Ulang\n[00:40.00]\nrusak\n[xx:10]salah\n[00:75.00]salah";
        let expected =
            [(1200, "Satu"), (10_500, "Dua"), (30_000, "Ulang"), (40_000, "♪"), (60_123, "Ulang")];
        let found: Vec<(u64, String)> = parse(text).into_iter().map(|l| (l.at, l.text)).collect();
        assert_eq!(found, expected.map(|(time, line)| (time, line.to_owned())));
        assert_eq!(parse("[offset:500]\n[00:00.20]a\n[00:02.00]b")[1].at, 1500);
        assert_eq!(parse("[offset:500]\n[00:00.20]a")[0].at, 0);
        let mixed = &parse("[00:01.00]<00:01.00>satu <00:01.50>dua <3")[0];
        assert_eq!((mixed.text.as_str(), mixed.words.len()), ("satu dua <3", 0));
        let timed = &parse("[00:01.00]<00:01.00>satu <00:01.50>dua<00:02.00>")[0];
        assert_eq!(
            (timed.text.as_str(), timed.words.as_slice()),
            ("satu dua", &[(0, 1000), (4, 1500)][..])
        );
        assert!(parse("[").is_empty());
    }

    #[test]
    fn membaca_ttml_per_kata() {
        let ttml = |body: &str| {
            format!(
                r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:m="http://www.w3.org/ns/ttml#metadata"><body><div>{body}</div></body></tt>"#
            )
        };
        let lines = parse_ttml(&ttml(
            r#"<p begin="1:02.5" end="1:05"><span begin="1:02.500">I&apos;m</span> <span begin="1:03.1">up</span><span m:role="x-bg" begin="1:04"><span begin="1:04">(ooh)</span></span><span m:role="x-translation">Aku bangun</span></p>
            <p begin="10.0" end="12.0"><span begin="10.25">夜</span><span begin="10.75">の</span><span begin="11.5">街</span></p>
            <p begin="0:00:05">tanpa kata</p><p begin="20"><span m:role="x-bg"><span begin="20">hu</span></span></p>"#,
        ));
        let expected = [
            Line { at: 5000, text: "tanpa kata".into(), words: Vec::new() },
            Line {
                at: 10_250,
                text: "夜の街".into(),
                words: vec![(0, 10_250), (1, 10_750), (2, 11_500)],
            },
            Line { at: 62_500, text: "I'm up".into(), words: vec![(0, 62_500), (3, 63_100)] },
        ];
        assert_eq!(lines.unwrap(), expected);
        // Bentuk asing, rusak, atau jahat tidak dipakai dan tidak membuat aplikasi berhenti.
        assert_eq!(parse_ttml(&ttml("<p begin='1'><span><i>a</i></span></p>")), None);
        assert_eq!(parse_ttml("<tt><p"), None);
        assert_eq!(parse_ttml("<!DOCTYPE a [<!ENTITY b 'c'>]><a>&b;</a>"), None);
        for deep in [1_000, 100_000] {
            let _ = parse_ttml(&ttml(&format!("{}{}", "<p>".repeat(deep), "</p>".repeat(deep))));
        }
        let many = "<p begin='1'>a</p>".repeat(MAX_LINES * 2);
        assert_eq!(parse_ttml(&ttml(&many)).unwrap().len(), MAX_LINES);
        assert_eq!(["-1", "nan", "inf", "", "1:x"].map(clock_time), [None; 5]);
    }

    #[test]
    fn amll_didahulukan_lalu_lrclib() {
        const TTML: &str = "HTTP/1.1 200 OK\r\nContent-Length: 40\r\nConnection: close\r\n\r\n<tt><p begin='1'><span>a</span></p></tt>";
        let track = "spotify:track:0000000000000000000001 A X";
        let get = |answers: Vec<&'static str>, plus: bool| {
            let (url, server) = serve(answers);
            let (songs, requests) = channel();
            songs.send(Request { song: song(track, "A", "X"), plus }).unwrap();
            drop(songs);
            let found = RefCell::new(None);
            let base = url.trim_end_matches("/api/get");
            let servers = Servers { timed: base, plus: &format!("{base}/plus"), lines: &url };
            work(&agent(), &requests, &servers, |_, result| *found.borrow_mut() = result);
            (found.into_inner(), server.join().unwrap())
        };
        let (found, requests) = get(vec![TTML], true);
        assert!(matches!(found, Some(Lyrics::Synced(_))) && requests.len() == 1);
        let head = requests[0].to_lowercase();
        assert!(requests[0].starts_with("GET /0000000000000000000001.ttml "));
        // Nama repo, judul, dan artis tidak ikut terkirim ke GitHub.
        assert!(head.contains("user-agent: spotifyrust\n") || head.ends_with("spotifyrust"));
        for answer in [NOT_FOUND, LIMITED, BROKEN] {
            // Tanpa izin, LyricsPlus tidak dihubungi sama sekali.
            let (found, requests) = get(vec![answer, PLAIN], false);
            assert_eq!(found, Some(Lyrics::Plain(vec!["la".into()])));
            assert!(requests[1].starts_with("GET /api/get?"));
            // Kalau LyricsPlus juga gagal, LRCLIB tetap ditanya.
            let (found, requests) = get(vec![NOT_FOUND, answer, PLAIN], true);
            assert_eq!(found, Some(Lyrics::Plain(vec!["la".into()])));
            assert!(requests[1].starts_with("GET /plus?title=A&artist=X&duration=201 "));
            assert!(requests[1].to_lowercase().contains("user-agent: spotifyrust"));
            assert!(!requests[1].to_lowercase().contains("github"));
            assert!(requests[2].starts_with("GET /api/get?"));
        }
        let (found, requests) = get(vec![NOT_FOUND, PLUS_WORD], true);
        assert!(matches!(found, Some(Lyrics::Synced(_))) && requests.len() == 2);
    }

    #[test]
    fn membaca_lyricsplus() {
        let part = |time: i64, text: &str| json!({"time": time, "text": text});
        let mut found = json!({"type": "Word", "metadata": {"title": "KOMANG"}, "lyrics": [
            {"syllabus": [part(100, "Composed "), part(200, "by：Raim")]},
            {"syllabus": [part(1000, "ten"), part(1200, "tang "), part(1100, "ki"), part(1500, "ta"),
                {"time": 1600, "text": "(ooh)", "isBackground": true}]},
            {"syllabus": [part(3000, "知"), part(3200, "り")]},
            {"text": "tanpa suku kata"}, {"syllabus": "rusak"}, 7,
            {"syllabus": [part(-5, "a"), {"text": 3}]},
            {"syllabus": [part(4000, "dia：halo")]},
        ]});
        let line = |at, text: &str, words: &[(usize, u64)]| Line {
            at,
            text: text.into(),
            words: words.into(),
        };
        let expected = [
            line(1000, "tentang kita", &[(0, 1000), (3, 1200), (9, 1500)]),
            line(3000, "知り", &[(0, 3000), (1, 3200)]),
            line(4000, "dia：halo", &[(0, 4000)]),
        ];
        assert_eq!(read_plus(&found, "Komang", 200_000).unwrap(), expected);
        assert_eq!(read_plus(&found, "Komang (Live)", 0).unwrap(), expected);
        // Lagu lain, versi yang lebih pendek, atau waktu per baris tidak dipakai.
        assert_eq!(read_plus(&found, "Sial", 200_000), None);
        assert_eq!(read_plus(&found, "Komang", 3_500), None);
        found["type"] = "Line".into();
        assert_eq!(read_plus(&found, "Komang", 200_000), None);
        for empty in [json!({"type": "Word"}), json!({"type": "Word", "lyrics": []}), Value::Null] {
            assert_eq!(read_plus(&empty, "a", 0), None);
        }
    }

    #[test]
    fn lirik_berlebihan_dibatasi() {
        let text = format!("{}{}", "[00:01.00]".repeat(50_000), "x".repeat(400_000));
        let lines = parse(&format!("{text}\n[00:02.00]lewat batas"));
        assert_eq!(lines.len(), MAX_LINES);
        assert!(lines.iter().all(|line| line.text.len() == MAX_CHARS));
        assert_eq!(parse(&"[00:01.00]a\n".repeat(MAX_LINES * 2)).len(), MAX_LINES);
        let begin = Instant::now();
        parse(&format!("[00:01.00]{}", "<".repeat(1_000_000)));
        assert!(begin.elapsed() < Duration::from_secs(1));
        let Lyrics::Plain(lines) = read(&json!({"plainLyrics": "é".repeat(100_000)})) else {
            panic!("bukan lirik biasa");
        };
        assert_eq!(lines[0].chars().count(), MAX_CHARS);
    }

    #[test]
    fn memilih_jenis_lirik() {
        assert_eq!(read(&json!({"instrumental": true, "plainLyrics": "a"})), Lyrics::Instrumental);
        let both = json!({"syncedLyrics": "[00:01.00]a", "plainLyrics": "a"});
        assert_eq!(
            read(&both),
            Lyrics::Synced(vec![Line { at: 1000, text: "a".into(), words: Vec::new() }])
        );
        let plain = json!({"syncedLyrics": "rusak", "plainLyrics": "a\n\nb"});
        assert_eq!(read(&plain), Lyrics::Plain(vec!["a".into(), String::new(), "b".into()]));
        assert_eq!(read(&json!({"syncedLyrics": null, "plainLyrics": " "})), Lyrics::Missing);
        assert_eq!(read(&Value::Null), Lyrics::Missing);
    }

    #[test]
    fn hanya_mengirim_judul_artis_dan_durasi() {
        let (url, server) = serve(vec![NOT_FOUND, PLAIN]);
        let song = song("spotify:track:rahasia", "Judul - Remastered", "Satu, Dua");
        let found = find(&agent(), &url, &song, &mut Instant::now());
        assert_eq!(found, Some(Lyrics::Plain(vec!["la".into()])));
        let requests = server.join().unwrap();
        assert!(
            requests[1].starts_with("GET /api/get?track_name=Judul&artist_name=Satu&duration=201 ")
        );
        for request in &requests {
            let lower = request.to_lowercase();
            assert!(lower.contains("user-agent: spotifyrust/"));
            assert!(
                !["rahasia", "authorization", "cookie"].iter().any(|word| lower.contains(word))
            );
        }
    }

    #[test]
    fn berhenti_meminta_saat_dibatasi() {
        // Hanya satu permintaan yang dilayani; lagu kedua harus gagal tanpa menghubungi server.
        let (url, server) = serve(vec![LIMITED]);
        let (songs, requests) = channel();
        let songs = RefCell::new(Some(songs));
        let send = |uri| songs.borrow().as_ref().unwrap().send(plain(uri, "A")).unwrap();
        send("a");
        let results = RefCell::new(Vec::new());
        let begin = Instant::now();
        let servers = Servers { timed: NOWHERE, plus: NOWHERE, lines: &url };
        work(&agent(), &requests, &servers, |uri, result| {
            results.borrow_mut().push((uri.clone(), result));
            if uri == "a" { send("b") } else { drop(songs.take()) }
        });
        assert_eq!(*results.borrow(), [("a".into(), None), ("b".into(), None)]);
        assert!(begin.elapsed() < Duration::from_secs(5));
        assert_eq!(server.join().unwrap().len(), 1);
    }

    #[test]
    fn lagu_yang_dilewati_dan_yang_sama_tidak_diminta_lagi() {
        let (url, server) = serve(vec![PLAIN]);
        let (songs, requests) = channel();
        let songs = RefCell::new(Some(songs));
        let send = |uri| songs.borrow().as_ref().unwrap().send(plain(uri, uri)).unwrap();
        send("lewat");
        send("a");
        let count = RefCell::new(0);
        let servers = Servers { timed: NOWHERE, plus: NOWHERE, lines: &url };
        work(&agent(), &requests, &servers, |uri, result| {
            assert_eq!((uri.as_str(), result.is_some()), ("a", true));
            *count.borrow_mut() += 1;
            if *count.borrow() == 1 { send("a") } else { drop(songs.take()) }
        });
        let requests = server.join().unwrap();
        assert!(requests.len() == 1 && requests[0].contains("track_name=a&"));
    }

    #[test]
    fn jawaban_rusak_boleh_dicoba_lagi() {
        let (url, server) = serve(vec![BROKEN]);
        assert_eq!(find(&agent(), &url, &song("a", "A", "X"), &mut Instant::now()), None);
        server.join().unwrap();
        // Tanpa judul tidak ada yang bisa dicari.
        assert_eq!(
            find(&agent(), "http://127.0.0.1:1", &song("a", "", ""), &mut Instant::now()),
            Some(Lyrics::Missing)
        );
    }
}
