//! Spotify Web API: login, koleksi, pencarian, profil, dan lagu yang disukai.
mod auth;
mod parse;
mod remote;

pub use auth::{REDIRECT_URI, valid_client_id};
pub use remote::{Control, Device, Playback};

use crate::{
    i18n::{msg, tr, tr_with},
    player::Song,
    secrets::{self, Secret},
    soloist::DEVICE_NAME,
};
use auth::login;
use parse::{album, image_url, item, playlist, song};
use serde_json::{Value, json};
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread::sleep,
    time::{Duration, Instant},
};
use ureq::{Agent, http::Method};
use url::Url;

const PAGE: usize = 50;
const SEARCH_PAGE: usize = 10;
/// Batas Spotify untuk album artis.
const ALBUM_PAGE: usize = 10;
const MAX_ALBUM_PAGES: usize = 5;
const MAX_PLAYLIST_PAGES: usize = 10;

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Liked,
    Top,
    Playlist(String),
    Album(String),
    Search(String),
}

pub enum Request {
    Login(String),
    /// Login ulang dengan Client ID yang sama, untuk mendapat izin baru.
    Reconnect,
    CancelLogin,
    Logout,
    Songs {
        source: Source,
        offset: usize,
    },
    /// Halaman pertama pencarian: lagu, artis, album, dan playlist sekaligus.
    Search(String),
    TopArtists,
    /// Nama dan foto terbaru, karena bisa diubah lewat situs Spotify.
    Profile,
    /// Menampilkan atau menyembunyikan playlist di profil.
    SetPublic {
        uri: String,
        public: bool,
    },
    /// Keterangan lengkap artis, album, atau playlist.
    Details(String),
    ArtistAlbums(String),
    CheckLiked(String),
    SetLiked(String, bool),
    Play(Play),
    Recent,
    Devices,
    /// Memindahkan musik ke perangkat ini.
    Transfer(Device),
    /// Musik sudah kembali ke Soloist.
    Local,
    /// Keadaan perangkat lain yang sedang memutar.
    Playback,
    Control(Control),
    /// Playlist baru, dengan lagu pertamanya jika ada.
    CreatePlaylist {
        name: String,
        track: Option<String>,
    },
    AddToPlaylist {
        playlist: Song,
        track: String,
    },
    RemoveFromPlaylist {
        playlist: Song,
        track: String,
    },
    /// Memindahkan lagu di posisi `from` ke sebelum posisi `before`.
    MoveInPlaylist {
        uri: String,
        from: usize,
        before: usize,
    },
    EditPlaylist {
        uri: String,
        name: String,
        description: String,
        public: bool,
    },
    /// Menyimpan atau melepas playlist dan album dari koleksi.
    SaveItem {
        uri: String,
        saved: bool,
    },
}

/// Permintaan memutar yang tidak bisa dilakukan Soloist sendiri.
pub enum Play {
    /// Mulai dari lagu tertentu di dalam playlist atau album.
    Playlist {
        uri: String,
        track: String,
    },
    Artist(String),
    /// Lagu, playlist, atau album dari awal.
    Uri(String),
    /// Daftar lagu tanpa playlist, misalnya lagu yang disukai.
    Songs(Vec<String>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub image: String,
}

#[derive(Debug)]
pub enum Event {
    LoggedOut,
    OpenBrowser(String),
    LoginFailed(String),
    /// Login ulang dibatalkan; login lama tetap dipakai.
    LoginCancelled,
    Connected(Profile),
    Profile(Profile),
    /// Playlist gagal diubah; ini keadaan sebenarnya.
    Public(String, bool),
    Playlists(Vec<Song>),
    /// Playlist baru sudah dibuat dan sudah ada di daftar.
    PlaylistCreated(String),
    PlaylistChanged(String),
    Songs {
        source: Source,
        songs: Vec<Song>,
        next: Option<usize>,
    },
    SongsFailed {
        source: Source,
        error: String,
    },
    Found {
        text: String,
        artists: Vec<Song>,
        albums: Vec<Song>,
        playlists: Vec<Song>,
    },
    TopArtists(Vec<Song>),
    /// `None` jika login ini belum punya izin riwayat.
    Recent(Option<Vec<Song>>),
    Devices(Vec<Device>),
    Transferred(Device),
    /// `None` jika tidak ada yang sedang memutar.
    Playback(Option<Box<Playback>>),
    Queue(Vec<Song>),
    Details(Song),
    ArtistAlbums {
        uri: String,
        albums: Vec<Song>,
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
            Self::Expired => {
                write!(out, "{}", tr("Login Spotify sudah tidak berlaku. Hubungkan lagi."))
            }
            Self::Status(403 | 404) => {
                write!(out, "{}", tr("Spotify tidak mengizinkan data ini dibaca"))
            }
            Self::Status(429) => {
                write!(out, "{}", tr("Terlalu banyak permintaan. Coba lagi nanti."))
            }
            Self::Status(code) => {
                write!(out, "{}", tr_with("Spotify sedang bermasalah (kode {})", code))
            }
            Self::Other(text) => write!(out, "{text}"),
        }
    }
}

impl From<ureq::Error> for Error {
    fn from(error: ureq::Error) -> Self {
        Self::Other(tr_with("Spotify tidak bisa dihubungi: {}", error))
    }
}

pub fn start(on_event: impl Fn(Event) + Send + 'static) -> Sender<Request> {
    let (requests, receiver) = channel();
    std::thread::spawn(move || run(&receiver, &on_event));
    requests
}

fn run(requests: &Receiver<Request>, on_event: &dyn Fn(Event)) {
    let mut client = Secret::Login.load().and_then(|saved| Client::restore(&saved));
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
            Request::Reconnect => {
                let Some(id) = client.as_ref().map(|client| client.id.clone()) else { continue };
                match login(&id, requests, on_event) {
                    Ok(Some(mut new)) => {
                        new.save(on_event);
                        client = match new.greet(on_event) {
                            Err(Error::Expired) => {
                                logged_out(on_event, true);
                                None
                            }
                            _ => Some(new),
                        };
                    }
                    Ok(None) => on_event(Event::LoginCancelled),
                    Err(error) => on_event(Event::LoginFailed(error.to_string())),
                }
            }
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
        on_event(Event::Notice(tr_with("Login lama gagal dihapus: {}", error)));
    }
    if expired {
        on_event(Event::Notice(Error::Expired.to_string()));
    }
    on_event(Event::LoggedOut);
}

/// Alamat server; saat uji bisa diganti dengan server tiruan.
pub fn server(real: &str) -> String {
    let fake = std::env::var("UJI_WEB").ok().filter(|_| secrets::testing());
    fake.unwrap_or_else(|| real.to_owned())
}

struct Client {
    agent: Agent,
    id: String,
    refresh: String,
    access: String,
    expires: Instant,
    user: String,
    /// Perangkat lain yang sedang dikendalikan.
    target: Option<String>,
    /// Lagu yang antreannya sudah dikirim.
    queue_for: Option<String>,
}

pub fn agent() -> Agent {
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .https_only(!secrets::testing())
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
            user: String::new(),
            target: None,
            queue_for: None,
        }
    }

    fn restore(saved: &str) -> Option<Self> {
        let saved: Value = serde_json::from_str(saved).ok()?;
        Some(Self::new(saved["client_id"].as_str()?, saved["refresh_token"].as_str()?))
    }

    fn save(&self, on_event: &dyn Fn(Event)) {
        let login = json!({"client_id": self.id, "refresh_token": self.refresh});
        if let Err(error) = Secret::Login.save(&login.to_string()) {
            let text = msg("Login hanya berlaku sampai aplikasi ditutup: {}");
            on_event(Event::Notice(tr_with(text, error)));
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
        let lifetime = token["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60);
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
            let request = self.agent.configure_request(request).allow_non_standard_methods(true);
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
                    let wait = wait.and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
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
        let profile = self.profile(on_event)?;
        self.user.clone_from(&profile.id);
        on_event(Event::Connected(profile));
        self.load_playlists(on_event)
    }

    fn profile(&mut self, on_event: &dyn Fn(Event)) -> Result<Profile, Error> {
        let me = self.get("/me", &[], on_event)?;
        let name = me["display_name"].as_str().or(me["id"].as_str()).unwrap_or("Pengguna");
        Ok(Profile {
            id: me["id"].as_str().unwrap_or_default().to_owned(),
            name: name.to_owned(),
            image: image_url(&me["images"], 300),
        })
    }

    fn load_playlists(&mut self, on_event: &dyn Fn(Event)) -> Result<(), Error> {
        let mut playlists = Vec::new();
        for page in 0..MAX_PLAYLIST_PAGES {
            let offset = (page * PAGE).to_string();
            let query = [("limit", "50"), ("offset", offset.as_str())];
            let result = self.get("/me/playlists", &query, on_event)?;
            let items = result["items"].as_array().into_iter().flatten();
            playlists.extend(items.filter_map(|item| playlist(item, &self.user)));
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
                    on_event(Event::Songs { source, songs, next });
                    Ok(())
                }
                Err(Error::Expired) => Err(Error::Expired),
                Err(error) => {
                    on_event(Event::SongsFailed { source, error: error.to_string() });
                    Ok(())
                }
            },
            Request::Search(text) => {
                let source = Source::Search(text.clone());
                match self.search(&text, on_event) {
                    Ok((songs, next)) => {
                        on_event(Event::Songs { source, songs, next });
                        Ok(())
                    }
                    Err(Error::Expired) => Err(Error::Expired),
                    Err(error) => {
                        on_event(Event::SongsFailed { source, error: error.to_string() });
                        Ok(())
                    }
                }
            }
            Request::TopArtists => {
                let query = [("limit", "10"), ("time_range", "short_term")];
                self.get("/me/top/artists", &query, on_event)
                    .map(|found| on_event(Event::TopArtists(list(&found, item))))
            }
            Request::Profile => match self.profile(on_event) {
                Err(Error::Expired) => Err(Error::Expired),
                // Nama dan foto yang lama masih tampil.
                Err(_) => Ok(()),
                Ok(profile) => {
                    on_event(Event::Profile(profile));
                    Ok(())
                }
            },
            Request::SetPublic { uri, public } => {
                let path = format!("/playlists/{}", id(&uri));
                let body = json!({"public": public});
                let result = editing(self.call(Method::PUT, &path, &[], Some(body), on_event));
                if result.is_err() {
                    on_event(Event::Public(uri, !public));
                }
                result.map(drop)
            }
            Request::Details(uri) => self.details(&uri, on_event),
            Request::ArtistAlbums(uri) => self.artist_albums(uri, on_event),
            Request::CheckLiked(uri) => {
                let query = [("uris", uri.as_str())];
                // Hanya penanda kecil di layar, jadi kegagalannya tidak perlu dilaporkan.
                match self.get("/me/library/contains", &query, on_event) {
                    Err(Error::Expired) => Err(Error::Expired),
                    saved => {
                        let saved = saved.is_ok_and(|saved| saved[0] == true);
                        on_event(Event::Liked(uri, saved));
                        Ok(())
                    }
                }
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
                // Jangan menarik musik ke sini kalau pengguna memilih perangkat lain.
                Err(error) if self.target.is_some() => remote::refused(Err(error)),
                Err(_) => {
                    let uri = match play {
                        Play::Playlist { track, .. } | Play::Uri(track) => Some(track),
                        Play::Artist(_) => None,
                        Play::Songs(songs) => songs.into_iter().next(),
                    };
                    match uri {
                        Some(uri) => on_event(Event::PlayDirect(uri)),
                        None => on_event(Event::Notice(tr("Artis ini belum bisa diputar"))),
                    }
                    Ok(())
                }
                Ok(()) => Ok(()),
            },
            Request::Recent => self.recent(on_event),
            Request::Devices => self.devices(on_event),
            Request::Transfer(device) => self.transfer(device, on_event),
            Request::Local => {
                (self.target, self.queue_for) = (None, None);
                Ok(())
            }
            Request::Playback => self.playback(on_event),
            Request::Control(control) => self.control(control, on_event),
            Request::CreatePlaylist { name, track } => {
                let body = json!({"name": name, "public": false});
                let result = self.call(Method::POST, "/me/playlists", &[], Some(body), on_event);
                editing(result).and_then(|created| {
                    let uri = created["uri"].as_str().unwrap_or_default().to_owned();
                    if let Some(track) = track {
                        self.edit_playlist(Method::POST, &uri, &track, on_event)?;
                    }
                    self.load_playlists(on_event)?;
                    on_event(Event::PlaylistCreated(uri));
                    Ok(())
                })
            }
            Request::AddToPlaylist { playlist, track } => {
                self.edit_playlist(Method::POST, &playlist.uri, &track, on_event).and_then(|()| {
                    on_event(Event::Notice(tr_with("Ditambahkan ke {}", &playlist.title)));
                    on_event(Event::PlaylistChanged(playlist.uri));
                    self.load_playlists(on_event)
                })
            }
            Request::RemoveFromPlaylist { playlist, track } => {
                let result = self.edit_playlist(Method::DELETE, &playlist.uri, &track, on_event);
                // Daftar di layar sudah diubah, jadi hanya dimuat ulang kalau gagal.
                match &result {
                    Ok(()) => {
                        on_event(Event::Notice(tr_with("Dihapus dari {}", &playlist.title)));
                    }
                    Err(_) => on_event(Event::PlaylistChanged(playlist.uri)),
                }
                result.and_then(|()| self.load_playlists(on_event))
            }
            Request::MoveInPlaylist { uri, from, before } => {
                let body = json!({"range_start": from, "insert_before": before});
                let path = format!("/playlists/{}/items", id(&uri));
                let result = editing(self.call(Method::PUT, &path, &[], Some(body), on_event));
                if result.is_err() {
                    on_event(Event::PlaylistChanged(uri));
                }
                result.map(drop)
            }
            Request::EditPlaylist { uri, name, description, public } => {
                let mut body = json!({"name": name, "public": public});
                // Spotify menolak deskripsi kosong.
                if !description.is_empty() {
                    body["description"] = description.into();
                }
                let path = format!("/playlists/{}", id(&uri));
                editing(self.call(Method::PUT, &path, &[], Some(body), on_event)).and_then(|_| {
                    self.load_playlists(on_event)?;
                    self.details(&uri, on_event)
                })
            }
            Request::SaveItem { uri, saved } => {
                let method = if saved { Method::PUT } else { Method::DELETE };
                let query = [("uris", uri.as_str())];
                let result = editing(self.call(method, "/me/library", &query, None, on_event));
                on_event(Event::Liked(uri.clone(), saved == result.is_ok()));
                result.and_then(|_| self.load_playlists(on_event))
            }
            Request::Login(_) | Request::Reconnect | Request::CancelLogin | Request::Logout => {
                Ok(())
            }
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

    fn search(
        &mut self,
        text: &str,
        on_event: &dyn Fn(Event),
    ) -> Result<(Vec<Song>, Option<usize>), Error> {
        let query = [("q", text), ("type", "track,artist,album,playlist"), ("limit", "10")];
        let found = self.get("/search", &query, on_event)?;
        let user = self.user.clone();
        on_event(Event::Found {
            text: text.to_owned(),
            artists: list(&found["artists"], item),
            albums: list(&found["albums"], album),
            playlists: list(&found["playlists"], |entry| playlist(entry, &user)),
        });
        let next = (!found["tracks"]["next"].is_null()).then_some(SEARCH_PAGE);
        Ok((list(&found["tracks"], song), next))
    }

    fn details(&mut self, uri: &str, on_event: &dyn Fn(Event)) -> Result<(), Error> {
        let kind = uri.split(':').nth(1).unwrap_or_default();
        let found = self.get(&format!("/{kind}s/{}", id(uri)), &[], on_event)?;
        let found = match kind {
            "playlist" => playlist(&found, &self.user),
            "album" => album(&found),
            _ => item(&found),
        };
        found.into_iter().for_each(|found| on_event(Event::Details(found)));
        Ok(())
    }

    fn artist_albums(&mut self, uri: String, on_event: &dyn Fn(Event)) -> Result<(), Error> {
        let path = format!("/artists/{}/albums", id(&uri));
        let mut albums = Vec::new();
        for page in 0..MAX_ALBUM_PAGES {
            let offset = (page * ALBUM_PAGE).to_string();
            let query =
                [("include_groups", "album,single"), ("limit", "10"), ("offset", offset.as_str())];
            let found = self.get(&path, &query, on_event)?;
            albums.extend(list(&found, album));
            if found["next"].is_null() {
                break;
            }
        }
        on_event(Event::ArtistAlbums { uri, albums });
        Ok(())
    }

    /// Satu halaman lagu dan posisi halaman berikutnya.
    fn songs(
        &mut self,
        source: &Source,
        offset: usize,
        on_event: &dyn Fn(Event),
    ) -> Result<(Vec<Song>, Option<usize>), Error> {
        let limit = if matches!(source, Source::Search(_)) { SEARCH_PAGE } else { PAGE };
        let (limit_text, offset_text) = (limit.to_string(), offset.to_string());
        let mut query = vec![("limit", limit_text.as_str()), ("offset", offset_text.as_str())];
        let path = match source {
            Source::Liked => "/me/tracks".to_owned(),
            Source::Top => {
                query.push(("time_range", "short_term"));
                "/me/top/tracks".to_owned()
            }
            Source::Playlist(uri) => format!("/playlists/{}/items", id(uri)),
            Source::Album(uri) => format!("/albums/{}/tracks", id(uri)),
            Source::Search(text) => {
                query.extend([("q", text.as_str()), ("type", "track")]);
                "/search".to_owned()
            }
        };
        let result = self.get(&path, &query, on_event)?;
        let page = if matches!(source, Source::Search(_)) { &result["tracks"] } else { &result };
        let items = page["items"].as_array().map(Vec::as_slice).unwrap_or_default();
        let songs = items.iter().filter_map(song).collect();
        let next = (!page["next"].is_null() && !items.is_empty()).then(|| offset + items.len());
        Ok((songs, next))
    }

    /// Menambah (POST) atau menghapus (DELETE) satu lagu.
    fn edit_playlist(
        &mut self,
        method: Method,
        playlist: &str,
        track: &str,
        on_event: &dyn Fn(Event),
    ) -> Result<(), Error> {
        let body = if method == Method::POST {
            json!({"uris": [track]})
        } else {
            json!({"items": [{"uri": track}]})
        };
        let path = format!("/playlists/{}/items", id(playlist));
        editing(self.call(method, &path, &[], Some(body), on_event)).map(drop)
    }

    fn play(&mut self, play: &Play, on_event: &dyn Fn(Event)) -> Result<(), Error> {
        let device = match &self.target {
            Some(target) => target.clone(),
            None => self.local_device(on_event)?,
        };
        let body = match play {
            Play::Playlist { uri, track } => {
                json!({"context_uri": uri, "offset": {"uri": track}})
            }
            Play::Uri(uri) if uri.starts_with("spotify:track:") => json!({"uris": [uri]}),
            Play::Artist(uri) | Play::Uri(uri) => json!({"context_uri": uri}),
            Play::Songs(songs) => json!({"uris": songs}),
        };
        let query = [("device_id", device.as_str())];
        self.call(Method::PUT, "/me/player/play", &query, Some(body), on_event).map(drop)
    }

    fn local_device(&mut self, on_event: &dyn Fn(Event)) -> Result<String, Error> {
        let devices = self.get("/me/player/devices", &[], on_event)?;
        let mut devices = devices["devices"].as_array().into_iter().flatten();
        let device = devices.find(|device| device["name"] == DEVICE_NAME);
        let id = device.and_then(|device| device["id"].as_str());
        id.map(str::to_owned).ok_or(Error::Status(404))
    }
}

fn id(uri: &str) -> &str {
    uri.rsplit(':').next().unwrap_or_default()
}

fn list(page: &Value, read: impl Fn(&Value) -> Option<Song>) -> Vec<Song> {
    page["items"].as_array().into_iter().flatten().filter_map(read).collect()
}

/// Login lama belum meminta izin mengubah playlist.
fn editing<T>(result: Result<T, Error>) -> Result<T, Error> {
    result.map_err(|error| match error {
        Error::Status(403) => Error::Other(tr(
            "Izin mengubah playlist belum ada. Putuskan lalu hubungkan lagi di Pengaturan.",
        )),
        error => error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dijalankan oleh scripts/test.sh dengan server tiruan.
    #[test]
    #[ignore = "butuh server tiruan"]
    fn login_lalu_memuat_koleksi() {
        assert!(secrets::testing(), "pakai scripts/test.sh");
        let (sender, events) = channel();
        let requests = start(move |event| drop(sender.send(event)));
        let next = || events.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(next(), Event::LoggedOut));
        requests.send(Request::Login("0".repeat(32))).unwrap();
        let Event::OpenBrowser(page) = next() else { panic!("browser tidak dibuka") };
        let page = Url::parse(&page).unwrap();
        let value = |name| page.query_pairs().find(|(key, _)| key == name).unwrap().1.into_owned();
        let visit = |state: &str| {
            let query = [("code", "kode"), ("state", state)];
            let url = Url::parse_with_params(&value("redirect_uri"), query).unwrap();
            agent().get(url.as_str()).call().unwrap().status().as_u16()
        };
        // Balasan dengan state palsu diabaikan, dan login tetap menunggu.
        assert_eq!(visit("palsu"), 404);
        assert_eq!(visit(&value("state")), 200);
        assert!(matches!(next(), Event::Connected(profile) if profile.name == "Pengguna Uji"));
        let Event::Playlists(playlists) = next() else { panic!("playlist tidak dimuat") };
        assert_eq!(playlists.len(), 60);

        let load = |source: Source, offset| {
            requests.send(Request::Songs { source, offset }).unwrap();
            next()
        };
        let Event::Songs { songs, next: more, .. } = load(Source::Liked, 0) else { panic!() };
        assert_eq!((songs.len(), more), (50, Some(50)));
        let Event::Songs { songs, next: more, .. } = load(Source::Liked, 100) else { panic!() };
        assert_eq!((songs.len(), more), (20, None));
        let search = load(Source::Search("a & b".into()), 0);
        assert!(matches!(search, Event::Songs { songs, .. } if songs[0].title == "a & b 1"));
        let closed = load(Source::Playlist("spotify:playlist:terkunci".into()), 0);
        assert!(matches!(closed, Event::SongsFailed { .. }));

        requests.send(Request::SetLiked("spotify:track:1".into(), true)).unwrap();
        assert!(matches!(next(), Event::Liked(_, true)));
        requests.send(Request::CheckLiked("spotify:track:1".into())).unwrap();
        assert!(matches!(next(), Event::Liked(_, true)));
        let play = Play::Songs(vec!["spotify:track:9".into()]);
        requests.send(Request::Play(play)).unwrap();
        // Server tiruan tidak punya Soloist di daftar perangkatnya, jadi diputar lewat Soloist.
        assert!(matches!(next(), Event::PlayDirect(uri) if uri == "spotify:track:9"));
        let track = "spotify:track:1".to_owned();
        let name = "Baru".to_owned();
        requests.send(Request::CreatePlaylist { name, track: Some(track.clone()) }).unwrap();
        let Event::Playlists(playlists) = next() else { panic!("playlist tidak dimuat ulang") };
        let created = playlists[0].clone();
        assert!(created.editable && created.title == "Baru");
        assert!(matches!(next(), Event::PlaylistCreated(uri) if uri == created.uri));
        let source = Source::Playlist(created.uri.clone());
        let Event::Songs { songs, .. } = load(source.clone(), 0) else { panic!() };
        assert_eq!(songs.len(), 1);
        requests.send(Request::RemoveFromPlaylist { playlist: created, track }).unwrap();
        assert!(matches!(next(), Event::Notice(_)));
        assert!(matches!(next(), Event::Playlists(_)));
        assert!(matches!(load(source, 0), Event::Songs { songs, .. } if songs.is_empty()));
        requests.send(Request::Search("kata".into())).unwrap();
        let Event::Found { artists, albums, playlists, .. } = next() else { panic!() };
        assert_eq!((artists.len(), albums.len(), playlists.len()), (10, 10, 10));
        assert!(matches!(next(), Event::Songs { next: Some(10), .. }));
        requests.send(Request::ArtistAlbums(artists[0].uri.clone())).unwrap();
        assert!(matches!(next(), Event::ArtistAlbums { albums, .. } if albums.len() == 12));
        requests.send(Request::Details(albums[0].uri.clone())).unwrap();
        assert!(matches!(next(), Event::Details(album) if album.album == "2020"));
        requests.send(Request::Recent).unwrap();
        // Lagu yang diputar berulang hanya muncul sekali.
        assert!(matches!(next(), Event::Recent(Some(songs)) if songs.len() == 5));
        requests.send(Request::Devices).unwrap();
        let Event::Devices(devices) = next() else { panic!() };
        assert_eq!(devices.len(), 1, "perangkat terbatas tidak ditawarkan");
        requests.send(Request::Transfer(devices[0].clone())).unwrap();
        assert!(matches!(next(), Event::Transferred(device) if device.name == "HP Uji"));
        requests.send(Request::Play(Play::Uri("spotify:track:7".into()))).unwrap();
        requests.send(Request::Control(Control::Volume(30))).unwrap();
        requests.send(Request::Control(Control::Pause)).unwrap();
        requests.send(Request::Playback).unwrap();
        let Event::Playback(Some(playback)) = next() else { panic!() };
        assert_eq!((playback.volume, playback.playing), (30, false));
        assert!(playback.song.is_some_and(|song| song.title.ends_with(" 7")));
        assert!(matches!(next(), Event::Queue(queue) if queue.len() == 5));
        requests.send(Request::Local).unwrap();
        requests.send(Request::Profile).unwrap();
        assert!(matches!(next(), Event::Profile(profile) if profile.id == "uji"));
        let set_public = |uri: &str| {
            requests.send(Request::SetPublic { uri: uri.into(), public: true }).unwrap();
        };
        // Yang berhasil tidak mengirim event, jadi event pertama berasal dari yang gagal.
        set_public("spotify:playlist:0000000000000000000001");
        set_public("spotify:playlist:terkunci");
        assert!(matches!(next(), Event::Public(uri, false) if uri.ends_with("terkunci")));
        assert!(matches!(next(), Event::Notice(_)));
        requests.send(Request::Logout).unwrap();
        assert!(matches!(next(), Event::LoggedOut));
    }
}
