//! Spotify Web API: login, koleksi, pencarian, profil, dan lagu yang disukai.
use crate::{
    key::{self, Secret},
    player::Song,
    soloist::DEVICE_NAME,
};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, ErrorKind, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc::{Receiver, Sender, channel},
    thread::sleep,
    time::{Duration, Instant},
};
use ureq::{Agent, http::Method};
use url::Url;

/// Didaftarkan pengguna di dashboard. Untuk PKCE, Spotify menerima port loopback mana pun.
pub const REDIRECT_URI: &str = "http://127.0.0.1:8000/callback";
const SCOPES: &str = "playlist-read-private user-library-read user-library-modify user-top-read \
                      user-read-playback-state user-modify-playback-state";
const LOGIN_LIMIT: Duration = Duration::from_secs(300);
const PAGE: usize = 50;
const SEARCH_PAGE: usize = 10;
const MAX_PLAYLIST_PAGES: usize = 10;

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Liked,
    Top,
    Playlist(String),
    Search(String),
}

pub enum Request {
    Login(String),
    CancelLogin,
    Logout,
    Songs { source: Source, offset: usize },
    CheckLiked(String),
    SetLiked(String, bool),
    Play(Play),
}

/// Permintaan memutar yang tidak bisa dilakukan Soloist sendiri.
pub enum Play {
    /// Mulai dari lagu tertentu di dalam playlist.
    Playlist { uri: String, track: String },
    /// Daftar lagu tanpa playlist, misalnya lagu yang disukai.
    Songs(Vec<String>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub name: String,
    pub image: String,
}

#[derive(Debug)]
pub enum Event {
    LoggedOut,
    OpenBrowser(String),
    LoginFailed(String),
    Connected(Profile),
    Playlists(Vec<Song>),
    Songs {
        source: Source,
        songs: Vec<Song>,
        next: Option<usize>,
    },
    SongsFailed {
        source: Source,
        error: String,
    },
    Liked(String, bool),
    /// Web API tidak bisa memutar; URI ini diputar langsung lewat Soloist.
    PlayDirect(String),
    Notice(String),
}

enum Error {
    /// Login tidak berlaku lagi.
    Expired,
    Status(u16),
    Other(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Expired => write!(out, "Login Spotify sudah tidak berlaku. Hubungkan lagi."),
            Self::Status(403 | 404) => write!(out, "Spotify tidak mengizinkan data ini dibaca"),
            Self::Status(429) => write!(out, "Terlalu banyak permintaan. Coba lagi nanti."),
            Self::Status(code) => write!(out, "Spotify sedang bermasalah (kode {code})"),
            Self::Other(text) => write!(out, "{text}"),
        }
    }
}

impl From<ureq::Error> for Error {
    fn from(error: ureq::Error) -> Self {
        Self::Other(format!("Spotify tidak bisa dihubungi: {error}"))
    }
}

pub fn start(on_event: impl Fn(Event) + Send + 'static) -> Sender<Request> {
    let (requests, receiver) = channel();
    std::thread::spawn(move || run(&receiver, &on_event));
    requests
}

fn run(requests: &Receiver<Request>, on_event: &dyn Fn(Event)) {
    let mut client = Secret::Login
        .load()
        .and_then(|saved| Client::restore(&saved));
    match &mut client {
        Some(current) => {
            if let Err(Error::Expired) = current.greet(on_event) {
                client = None;
                logged_out(on_event, true);
            }
        }
        None => on_event(Event::LoggedOut),
    }
    while let Ok(request) = requests.recv() {
        match request {
            Request::Login(id) => match login(&id, requests, on_event) {
                Ok(Some(mut new)) => {
                    new.save(on_event);
                    if let Err(Error::Expired) = new.greet(on_event) {
                        logged_out(on_event, true);
                    } else {
                        client = Some(new);
                    }
                }
                Ok(None) => on_event(Event::LoggedOut),
                Err(error) => on_event(Event::LoginFailed(error.to_string())),
            },
            Request::CancelLogin => {}
            Request::Logout => {
                client = None;
                logged_out(on_event, false);
            }
            request => {
                let Some(current) = &mut client else { continue };
                if let Err(Error::Expired) = current.serve(request, on_event) {
                    client = None;
                    logged_out(on_event, true);
                }
            }
        }
    }
}

fn logged_out(on_event: &dyn Fn(Event), expired: bool) {
    if let Err(error) = Secret::Login.delete() {
        on_event(Event::Notice(format!("Login lama gagal dihapus: {error}")));
    }
    if expired {
        on_event(Event::Notice(Error::Expired.to_string()));
    }
    on_event(Event::LoggedOut);
}

/// Alamat server; saat uji bisa diganti dengan server tiruan.
fn server(real: &str) -> String {
    let fake = std::env::var("UJI_WEB").ok().filter(|_| key::testing());
    fake.unwrap_or_else(|| real.to_owned())
}

struct Client {
    agent: Agent,
    id: String,
    refresh: String,
    access: String,
    expires: Instant,
}

fn agent() -> Agent {
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .https_only(!key::testing())
        .build()
        .into()
}

impl Client {
    fn new(id: &str, refresh: &str) -> Self {
        Self {
            agent: agent(),
            id: id.to_owned(),
            refresh: refresh.to_owned(),
            access: String::new(),
            expires: Instant::now(),
        }
    }

    fn restore(saved: &str) -> Option<Self> {
        let saved: Value = serde_json::from_str(saved).ok()?;
        Some(Self::new(
            saved["client_id"].as_str()?,
            saved["refresh_token"].as_str()?,
        ))
    }

    fn save(&self, on_event: &dyn Fn(Event)) {
        let login = json!({"client_id": self.id, "refresh_token": self.refresh});
        if let Err(error) = Secret::Login.save(&login.to_string()) {
            let text = "Login hanya berlaku sampai aplikasi ditutup";
            on_event(Event::Notice(format!("{text}: {error}")));
        }
    }

    /// Meminta token; `form` berisi jenis permintaannya.
    fn token(&mut self, form: &[(&str, &str)]) -> Result<(), Error> {
        let url = server("https://accounts.spotify.com") + "/api/token";
        let id = self.id.clone();
        let form = form.iter().copied().chain([("client_id", id.as_str())]);
        let mut response = self.agent.post(url).send_form(form)?;
        match response.status().as_u16() {
            200 => {}
            400 | 401 => return Err(Error::Expired),
            code => return Err(Error::Status(code)),
        }
        let token = response.body_mut().read_to_string()?;
        let token: Value = serde_json::from_str(&token).unwrap_or_default();
        let access = token["access_token"].as_str().ok_or(Error::Expired)?;
        self.access = access.to_owned();
        // Diperbarui semenit lebih awal supaya tidak kedaluwarsa di tengah permintaan.
        let lifetime = token["expires_in"]
            .as_u64()
            .unwrap_or(3600)
            .saturating_sub(60);
        self.expires = Instant::now() + Duration::from_secs(lifetime);
        if let Some(refresh) = token["refresh_token"].as_str() {
            self.refresh = refresh.to_owned();
        }
        Ok(())
    }

    fn refresh(&mut self, on_event: &dyn Fn(Event)) -> Result<(), Error> {
        let old = self.refresh.clone();
        self.token(&[("grant_type", "refresh_token"), ("refresh_token", &old)])?;
        if self.refresh != old {
            self.save(on_event);
        }
        Ok(())
    }

    fn call(
        &mut self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
        on_event: &dyn Fn(Event),
    ) -> Result<Value, Error> {
        let url = server("https://api.spotify.com") + "/v1" + path;
        let mut url = Url::parse(&url).map_err(|error| Error::Other(error.to_string()))?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let mut retried = false;
        loop {
            if self.expires <= Instant::now() {
                self.refresh(on_event)?;
            }
            let request = ureq::http::Request::builder()
                .method(method.clone())
                .uri(url.as_str())
                .header("Authorization", format!("Bearer {}", self.access))
                .header("Content-Type", "application/json")
                .body(body.as_ref().map(Value::to_string).unwrap_or_default())
                .map_err(|error| Error::Other(error.to_string()))?;
            let request = self
                .agent
                .configure_request(request)
                .allow_non_standard_methods(true);
            let mut response = self.agent.run(request.build())?;
            let code = response.status().as_u16();
            match code {
                200..=299 => {
                    let text = response.body_mut().read_to_string()?;
                    return Ok(serde_json::from_str(&text).unwrap_or_default());
                }
                401 if !retried => self.expires = Instant::now(),
                401 => return Err(Error::Expired),
                429 if !retried => {
                    // Jeda singkat ditunggu; jeda panjang dilaporkan ke pengguna.
                    let wait = response.headers().get("Retry-After");
                    let wait = wait
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.parse().ok());
                    match wait {
                        Some(seconds @ 0..=5) => sleep(Duration::from_secs(seconds)),
                        _ => return Err(Error::Status(code)),
                    }
                }
                _ => return Err(Error::Status(code)),
            }
            retried = true;
        }
    }

    fn get(
        &mut self,
        path: &str,
        query: &[(&str, &str)],
        on_event: &dyn Fn(Event),
    ) -> Result<Value, Error> {
        self.call(Method::GET, path, query, None, on_event)
    }

    /// Memuat profil dan daftar playlist setelah terhubung.
    fn greet(&mut self, on_event: &dyn Fn(Event)) -> Result<(), Error> {
        let result = self.load_account(on_event);
        if let Err(error @ (Error::Status(_) | Error::Other(_))) = &result {
            on_event(Event::LoginFailed(error.to_string()));
        }
        result
    }

    fn load_account(&mut self, on_event: &dyn Fn(Event)) -> Result<(), Error> {
        let me = self.get("/me", &[], on_event)?;
        let name = me["display_name"]
            .as_str()
            .or(me["id"].as_str())
            .unwrap_or("Pengguna");
        let image = image_url(&me["images"], 300);
        on_event(Event::Connected(Profile {
            name: name.to_owned(),
            image,
        }));
        let mut playlists = Vec::new();
        for page in 0..MAX_PLAYLIST_PAGES {
            let offset = (page * PAGE).to_string();
            let query = [("limit", "50"), ("offset", offset.as_str())];
            let result = self.get("/me/playlists", &query, on_event)?;
            playlists.extend(
                result["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(playlist),
            );
            if result["next"].is_null() {
                break;
            }
        }
        on_event(Event::Playlists(playlists));
        Ok(())
    }

    /// Melayani satu permintaan; hanya login kedaluwarsa yang dikembalikan sebagai galat.
    fn serve(&mut self, request: Request, on_event: &dyn Fn(Event)) -> Result<(), Error> {
        let result = match request {
            Request::Songs { source, offset } => match self.songs(&source, offset, on_event) {
                Ok((songs, next)) => {
                    on_event(Event::Songs {
                        source,
                        songs,
                        next,
                    });
                    Ok(())
                }
                Err(Error::Expired) => Err(Error::Expired),
                Err(error) => {
                    on_event(Event::SongsFailed {
                        source,
                        error: error.to_string(),
                    });
                    Ok(())
                }
            },
            Request::CheckLiked(uri) => {
                let query = [("uris", uri.as_str())];
                self.get("/me/library/contains", &query, on_event)
                    .map(|saved| on_event(Event::Liked(uri.clone(), saved[0] == true)))
            }
            Request::SetLiked(uri, liked) => {
                let method = if liked { Method::PUT } else { Method::DELETE };
                let query = [("uris", uri.as_str())];
                let result = self.call(method, "/me/library", &query, None, on_event);
                // Kalau gagal, tampilan dikembalikan ke keadaan sebelumnya.
                on_event(Event::Liked(uri.clone(), liked == result.is_ok()));
                result.map(drop)
            }
            Request::Play(play) => match self.play(&play, on_event) {
                Err(Error::Expired) => Err(Error::Expired),
                Err(_) => {
                    let uri = match play {
                        Play::Playlist { track, .. } => Some(track),
                        Play::Songs(songs) => songs.into_iter().next(),
                    };
                    uri.into_iter()
                        .for_each(|uri| on_event(Event::PlayDirect(uri)));
                    Ok(())
                }
                Ok(()) => Ok(()),
            },
            Request::Login(_) | Request::CancelLogin | Request::Logout => Ok(()),
        };
        match result {
            Err(Error::Expired) => Err(Error::Expired),
            Err(error) => {
                on_event(Event::Notice(error.to_string()));
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    /// Satu halaman lagu dan posisi halaman berikutnya.
    fn songs(
        &mut self,
        source: &Source,
        offset: usize,
        on_event: &dyn Fn(Event),
    ) -> Result<(Vec<Song>, Option<usize>), Error> {
        let limit = if matches!(source, Source::Search(_)) {
            SEARCH_PAGE
        } else {
            PAGE
        };
        let (limit_text, offset_text) = (limit.to_string(), offset.to_string());
        let mut query = vec![
            ("limit", limit_text.as_str()),
            ("offset", offset_text.as_str()),
        ];
        let path = match source {
            Source::Liked => "/me/tracks".to_owned(),
            Source::Top => "/me/top/tracks".to_owned(),
            Source::Playlist(uri) => {
                let id = uri.rsplit(':').next().unwrap_or_default();
                format!("/playlists/{id}/items")
            }
            Source::Search(text) => {
                query.extend([("q", text.as_str()), ("type", "track")]);
                "/search".to_owned()
            }
        };
        let result = self.get(&path, &query, on_event)?;
        let page = if matches!(source, Source::Search(_)) {
            &result["tracks"]
        } else {
            &result
        };
        let items = page["items"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let songs = items.iter().filter_map(song).collect();
        let next = (!page["next"].is_null() && !items.is_empty()).then(|| offset + items.len());
        Ok((songs, next))
    }

    fn play(&mut self, play: &Play, on_event: &dyn Fn(Event)) -> Result<(), Error> {
        let devices = self.get("/me/player/devices", &[], on_event)?;
        let mut devices = devices["devices"].as_array().into_iter().flatten();
        let device = devices.find(|device| device["name"] == DEVICE_NAME);
        let device = device
            .and_then(|device| device["id"].as_str())
            .ok_or(Error::Status(404))?;
        let body = match play {
            Play::Playlist { uri, track } => {
                json!({"context_uri": uri, "offset": {"uri": track}})
            }
            Play::Songs(songs) => json!({"uris": songs}),
        };
        let query = [("device_id", device)];
        self.call(Method::PUT, "/me/player/play", &query, Some(body), on_event)
            .map(drop)
    }
}

/// Gambar terkecil yang masih selebar `width`; jika tidak ada, yang pertama (terbesar).
fn image_url(images: &Value, width: u64) -> String {
    let images = images.as_array().map(Vec::as_slice).unwrap_or_default();
    let enough = |image: &&Value| image["width"].as_u64().is_some_and(|size| size >= width);
    let image = images.iter().rev().find(enough).or(images.first());
    image
        .and_then(|image| image["url"].as_str())
        .unwrap_or_default()
        .to_owned()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// Membaca lagu dari isi playlist (`item`), koleksi (`track`), atau lagu langsung.
fn song(entry: &Value) -> Option<Song> {
    let track = ["item", "track"]
        .iter()
        .map(|key| &entry[*key])
        .find(|value| value.is_object());
    let track = track.unwrap_or(entry);
    let uri = track["uri"]
        .as_str()
        .filter(|uri| uri.starts_with("spotify:track:"))?;
    let artists = track["artists"].as_array().into_iter().flatten();
    let artists: Vec<&str> = artists
        .filter_map(|artist| artist["name"].as_str())
        .collect();
    let album = &track["album"];
    Some(Song {
        title: text(&track["name"]),
        artist: artists.join(", "),
        album: text(&album["name"]),
        uri: uri.to_owned(),
        duration_ms: track["duration_ms"].as_u64().unwrap_or(0),
        small: image_url(&album["images"], 64),
        medium: image_url(&album["images"], 300),
    })
}

/// Playlist memakai bentuk yang sama dengan lagu: `artist` berisi keterangannya.
fn playlist(entry: &Value) -> Option<Song> {
    let uri = entry["uri"].as_str()?;
    let total = entry["items"]["total"]
        .as_u64()
        .or(entry["tracks"]["total"].as_u64());
    let detail = match total {
        Some(total) => format!("Playlist • {total} lagu"),
        None => "Playlist".to_owned(),
    };
    Some(Song {
        title: text(&entry["name"]),
        artist: detail,
        uri: uri.to_owned(),
        small: image_url(&entry["images"], 64),
        medium: image_url(&entry["images"], 300),
        ..Song::default()
    })
}

fn random() -> Result<String, Error> {
    let mut bytes = [0u8; 48];
    getrandom::fill(&mut bytes).map_err(|error| Error::Other(error.to_string()))?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

pub fn valid_client_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Login lewat browser dengan PKCE; `None` jika dibatalkan.
fn login(
    id: &str,
    requests: &Receiver<Request>,
    on_event: &dyn Fn(Event),
) -> Result<Option<Client>, Error> {
    let other = |error: std::io::Error| Error::Other(format!("Login tidak bisa dimulai: {error}"));
    let listener = TcpListener::bind("127.0.0.1:0").map_err(other)?;
    listener.set_nonblocking(true).map_err(other)?;
    let port = listener.local_addr().map_err(other)?.port();
    let redirect = REDIRECT_URI.replace("8000", &port.to_string());
    let (verifier, state) = (random()?, random()?);
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let query = [
        ("client_id", id),
        ("response_type", "code"),
        ("redirect_uri", &redirect),
        ("state", &state),
        ("scope", SCOPES),
        ("code_challenge_method", "S256"),
        ("code_challenge", &challenge),
    ];
    let page = Url::parse_with_params("https://accounts.spotify.com/authorize", query)
        .map_err(|error| Error::Other(error.to_string()))?;
    on_event(Event::OpenBrowser(page.into()));

    let begin = Instant::now();
    let code = loop {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(result) = callback(stream, &state) {
                    break result?;
                }
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if begin.elapsed() > LOGIN_LIMIT {
                    return Err(Error::Other("Waktu login habis. Coba lagi.".into()));
                }
                sleep(Duration::from_millis(100));
            }
            Err(error) => return Err(other(error)),
        }
        if let Ok(Request::CancelLogin | Request::Logout) = requests.try_recv() {
            return Ok(None);
        }
    };
    let mut client = Client::new(id, "");
    client.token(&[
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", &redirect),
        ("code_verifier", &verifier),
    ])?;
    Ok(Some(client))
}

/// Membaca balasan dari browser; `None` untuk permintaan yang bukan balasan login ini.
fn callback(mut stream: TcpStream, state: &str) -> Option<Result<String, Error>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut line = String::new();
    let mut reader = BufReader::new(std::io::Read::take(&stream, 8192));
    reader.read_line(&mut line).ok()?;
    let path = line.strip_prefix("GET ")?.split(' ').next()?;
    let url = Url::parse("http://127.0.0.1").ok()?.join(path).ok()?;
    let value = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    let ours = url.path() == "/callback" && value("state").as_deref() == Some(state);
    let result = ours.then(|| {
        value("code").ok_or_else(|| Error::Other("Izin ditolak di halaman Spotify.".into()))
    });
    let (status, message) = match &result {
        Some(Ok(_)) => ("200 OK", "Berhasil. Tab ini bisa ditutup."),
        Some(Err(_)) => (
            "200 OK",
            "Izin ditolak. Kembali ke aplikasi untuk mencoba lagi.",
        ),
        None => ("404 Not Found", "Halaman tidak ditemukan."),
    };
    let body =
        format!("<!doctype html><meta charset=utf-8><title>Spotify Rust</title><p>{message}");
    let length = body.len();
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    );
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membaca_lagu_dari_semua_bentuk() {
        let track = json!({
            "uri": "spotify:track:a", "name": "Judul", "duration_ms": 1000,
            "artists": [{"name": "Satu"}, {"name": "Dua"}],
            "album": {"name": "Album", "images": [
                {"url": "besar", "width": 640}, {"url": "sedang", "width": 300},
                {"url": "kecil", "width": 64},
            ]},
        });
        for entry in [
            track.clone(),
            json!({"item": track}),
            json!({"track": track}),
        ] {
            let song = song(&entry).unwrap();
            assert_eq!(song.artist, "Satu, Dua");
            assert_eq!(
                (song.small.as_str(), song.medium.as_str()),
                ("kecil", "sedang")
            );
        }
        assert_eq!(song(&json!({"item": null})), None);
        assert_eq!(song(&json!({"item": {"uri": "spotify:episode:a"}})), None);
    }

    #[test]
    fn gambar_tanpa_ukuran_tetap_dipakai() {
        let images = json!([{"url": "satu", "width": null}]);
        assert_eq!(image_url(&images, 64), "satu");
        assert_eq!(image_url(&Value::Null, 64), "");
    }

    /// Dijalankan oleh alat/uji.sh dengan server tiruan.
    #[test]
    #[ignore = "butuh server tiruan"]
    fn login_lalu_memuat_koleksi() {
        assert!(key::testing(), "pakai alat/uji.sh");
        let (sender, events) = channel();
        let requests = start(move |event| drop(sender.send(event)));
        let next = || events.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(next(), Event::LoggedOut));
        requests.send(Request::Login("0".repeat(32))).unwrap();
        let Event::OpenBrowser(page) = next() else {
            panic!("browser tidak dibuka")
        };
        let page = Url::parse(&page).unwrap();
        let value = |name| {
            page.query_pairs()
                .find(|(key, _)| key == name)
                .unwrap()
                .1
                .into_owned()
        };
        let visit = |state: &str| {
            let query = [("code", "kode"), ("state", state)];
            let url = Url::parse_with_params(&value("redirect_uri"), query).unwrap();
            agent().get(url.as_str()).call().unwrap().status().as_u16()
        };
        // Balasan dengan state palsu diabaikan, dan login tetap menunggu.
        assert_eq!(visit("palsu"), 404);
        assert_eq!(visit(&value("state")), 200);
        assert!(matches!(next(), Event::Connected(profile) if profile.name == "Pengguna Uji"));
        let Event::Playlists(playlists) = next() else {
            panic!("playlist tidak dimuat")
        };
        assert_eq!(playlists.len(), 60);

        let load = |source: Source, offset| {
            requests.send(Request::Songs { source, offset }).unwrap();
            next()
        };
        let Event::Songs {
            songs, next: more, ..
        } = load(Source::Liked, 0)
        else {
            panic!()
        };
        assert_eq!((songs.len(), more), (50, Some(50)));
        let Event::Songs {
            songs, next: more, ..
        } = load(Source::Liked, 100)
        else {
            panic!()
        };
        assert_eq!((songs.len(), more), (20, None));
        let search = load(Source::Search("a & b".into()), 0);
        assert!(matches!(search, Event::Songs { songs, .. } if songs[0].title == "a & b 1"));
        let closed = load(Source::Playlist("spotify:playlist:terkunci".into()), 0);
        assert!(matches!(closed, Event::SongsFailed { .. }));

        requests
            .send(Request::SetLiked("spotify:track:1".into(), true))
            .unwrap();
        assert!(matches!(next(), Event::Liked(_, true)));
        requests
            .send(Request::CheckLiked("spotify:track:1".into()))
            .unwrap();
        assert!(matches!(next(), Event::Liked(_, true)));
        let play = Play::Songs(vec!["spotify:track:9".into()]);
        requests.send(Request::Play(play)).unwrap();
        // Server tiruan tidak punya perangkat, jadi diputar lewat Soloist.
        assert!(matches!(next(), Event::PlayDirect(uri) if uri == "spotify:track:9"));
        requests.send(Request::Logout).unwrap();
        assert!(matches!(next(), Event::LoggedOut));
    }
}
