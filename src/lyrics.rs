//! Lirik dari LRCLIB: hanya diambil saat panelnya terlihat, dan hanya disimpan di RAM.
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
const MAX_BYTES: u64 = 1024 * 1024;
/// Isi LRCLIB dikirim oleh siapa saja, jadi jumlah dan panjang barisnya dibatasi.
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
    /// Waktu mulai tiap kata, kalau liriknya punya; selain itu kosong.
    pub words: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq)]
enum Lyrics {
    Missing,
    Instrumental,
    Plain(Vec<String>),
    Synced(Vec<Line>),
}

#[derive(Default)]
pub struct State {
    worker: Option<Sender<Song>>,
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
        let key = format!("{} {} {}", song.uri, song.title, song.artist);
        if state.key != key {
            state.key.clone_from(&key);
            panel.set_song(key.as_str().into());
            let known = state.known.iter().find(|(known, _)| *known == key);
            if let Some(lyrics) = known.map(|(_, lyrics)| lyrics.clone()) {
                return state.show(&panel, Some(lyrics));
            }
            state.show(&panel, None);
            panel.set_status(ui::LyricsStatus::Loading);
            let _ = state.worker.get_or_insert_with(start).send(Song { uri: key, ..song.clone() });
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

fn start() -> Sender<Song> {
    let (songs, requests) = channel();
    std::thread::spawn(move || {
        let url = format!("{}/api/get", web::server("https://lrclib.net"));
        work(&web::agent(), &requests, &url, |uri, result| {
            let _ = slint::invoke_from_event_loop(move || {
                with_app(|app| app.lyrics_found(uri, result));
            });
        });
    });
    songs
}

fn work(
    agent: &ureq::Agent,
    requests: &Receiver<Song>,
    url: &str,
    found: impl Fn(String, Option<Lyrics>),
) {
    let mut paused = Instant::now();
    let mut last: Option<(String, Lyrics)> = None;
    while let Ok(mut song) = requests.recv() {
        while let Ok(newer) = requests.recv_timeout(SETTLE) {
            song = newer;
        }
        if let Some((_, lyrics)) = last.as_ref().filter(|(uri, _)| *uri == song.uri) {
            found(song.uri, Some(lyrics.clone()));
            continue;
        }
        let result =
            if Instant::now() < paused { None } else { find(agent, url, &song, &mut paused) };
        last = result.clone().map(|lyrics| (song.uri.clone(), lyrics));
        found(song.uri, result);
    }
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
        line.words.iter_mut().for_each(|at| *at = at.saturating_add_signed(shift));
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
        assert_eq!((timed.text.as_str(), timed.words.as_slice()), ("satu dua", &[1000, 1500][..]));
        assert!(parse("[").is_empty());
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
        let send = |uri| songs.borrow().as_ref().unwrap().send(song(uri, "A", "X")).unwrap();
        send("a");
        let results = RefCell::new(Vec::new());
        let begin = Instant::now();
        work(&agent(), &requests, &url, |uri, result| {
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
        let send = |uri| songs.borrow().as_ref().unwrap().send(song(uri, uri, "X")).unwrap();
        send("lewat");
        send("a");
        let count = RefCell::new(0);
        work(&agent(), &requests, &url, |uri, result| {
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
