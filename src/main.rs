// Tanpa jendela konsol di Windows
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod covers;
mod key;
mod player;
mod settings;
mod soloist;
mod web;

use covers::Key;
use player::{Player, Repeat, Song, parse_link};
use serde_json::Value;
use slint::{
    ComponentHandle, Image, Model, ModelNotify, ModelTracker, Rgba8Pixel, SharedPixelBuffer, Timer,
    TimerMode,
};
use soloist::{Event, Request};
use std::{
    cell::{Cell, RefCell},
    env, fs,
    rc::Rc,
    sync::mpsc::Sender,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use web::{Play, Source};

slint::include_modules!();

/// Sampul di daftar, kartu beranda, dan panel kanan.
const SMALL: u32 = 64;
const CARD: u32 = 144;
const LARGE: u32 = 258;
const CARDS: usize = 6;
/// Foto profil di bilah atas dan halaman profil.
const PHOTO: u32 = 40;
const PHOTO_LARGE: u32 = 128;
/// Halaman berikutnya dimuat saat sisa baris tinggal segini.
const LOAD_AHEAD: usize = 10;
/// Batas lagu yang dikirim sekaligus saat memutar daftar tanpa playlist.
const PLAY_LIMIT: usize = 100;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

fn clock(ms: u64) -> String {
    format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}

/// Pengganti selama sampul dimuat: gradasi dengan warna berbeda untuk tiap judul.
fn placeholder(title: &str, size: u32) -> SharedPixelBuffer<Rgba8Pixel> {
    let hash = title
        .bytes()
        .fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    let from = slint::Color::from_hsva((hash % 360) as f32, 0.55, 0.65, 1.0).to_argb_u8();
    let to = slint::Color::from_hsva(((hash % 360 + 50) % 360) as f32, 0.6, 0.3, 1.0).to_argb_u8();
    let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(size, size);
    for (i, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let i = i as u32;
        let mix = |a: u8, b: u8| {
            let (a, b, at) = (a as u32, b as u32, i % size + i / size);
            ((a * (2 * size - at) + b * at) / (2 * size)) as u8
        };
        *pixel = Rgba8Pixel::new(
            mix(from.red, to.red),
            mix(from.green, to.green),
            mix(from.blue, to.blue),
            255,
        );
    }
    covers::round(&mut pixels);
    pixels
}

fn cover_key(song: &Song, size: u32) -> Key {
    let url = if size > SMALL {
        &song.medium
    } else {
        &song.small
    };
    Key {
        url: url.clone(),
        size,
        circle: false,
    }
}

fn cover(song: &Song, size: u32) -> Image {
    let pixels = covers::get(&cover_key(song, size));
    Image::from_rgba8(pixels.unwrap_or_else(|| placeholder(&song.title, size)))
}

fn track(song: &Song, size: u32) -> Track {
    Track {
        title: song.title.as_str().into(),
        artist: song.artist.as_str().into(),
        album: song.album.as_str().into(),
        duration: clock(song.duration_ms).into(),
        uri: song.uri.as_str().into(),
        cover: cover(song, size),
    }
}

/// Daftar yang baru memuat sampul saat barisnya terlihat.
struct Songs {
    songs: RefCell<Vec<Song>>,
    size: u32,
    /// Dimuat bertahap dari Web API.
    paged: bool,
    notify: ModelNotify,
}
impl Songs {
    fn new(size: u32, paged: bool) -> Rc<Self> {
        Rc::new(Self {
            songs: RefCell::default(),
            size,
            paged,
            notify: ModelNotify::default(),
        })
    }

    fn append(&self, songs: Vec<Song>) {
        let (start, count) = (self.row_count(), songs.len());
        self.songs.borrow_mut().extend(songs);
        self.notify.row_added(start, count);
    }

    fn uris(&self, from: usize) -> Vec<String> {
        let songs = self.songs.borrow();
        songs
            .iter()
            .skip(from)
            .take(PLAY_LIMIT)
            .map(|song| song.uri.clone())
            .collect()
    }

    fn set(&self, songs: &[Song]) {
        if *self.songs.borrow() != songs {
            *self.songs.borrow_mut() = songs.to_vec();
            self.notify.reset();
        }
    }

    fn cover_loaded(&self, key: &Key) {
        let matches = |(row, song)| (cover_key(song, self.size) == *key).then_some(row);
        let rows: Vec<usize> = self
            .songs
            .borrow()
            .iter()
            .enumerate()
            .filter_map(matches)
            .collect();
        rows.into_iter()
            .for_each(|row| self.notify.row_changed(row));
    }
}
impl Model for Songs {
    type Data = Track;

    fn row_count(&self) -> usize {
        self.songs.borrow().len()
    }

    fn row_data(&self, row: usize) -> Option<Track> {
        if self.paged && row + LOAD_AHEAD >= self.row_count() {
            // Ditunda karena daftar tidak boleh berubah selagi dibaca.
            Timer::single_shot(Duration::ZERO, || with_app(App::load_more));
        }
        self.songs
            .borrow()
            .get(row)
            .map(|song| track(song, self.size))
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

struct App {
    window: slint::Weak<Main>,
    player: RefCell<Player>,
    soloist: RefCell<Option<soloist::Handle>>,
    queue: Rc<Songs>,
    cards: Rc<Songs>,
    /// Lagu yang sudah tampil, supaya sampulnya tidak dipasang ulang tiap event.
    shown: RefCell<Option<Song>>,
    notice: Timer,
    web: Sender<web::Request>,
    connected: Cell<bool>,
    photo: RefCell<String>,
    /// Lagu yang disukai di baris pertama, lalu semua playlist.
    library: Rc<Songs>,
    tracks: Rc<Songs>,
    source: RefCell<Option<Source>>,
    next_page: Cell<Option<usize>>,
}

thread_local!(static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) });

fn with_app(action: impl FnOnce(&App)) {
    // Disalin dulu supaya tindakannya bebas memakai APP lagi.
    let app = APP.with_borrow(Clone::clone);
    if let Some(app) = app {
        action(&app);
    }
}

impl App {
    fn ask_web(&self, request: web::Request) {
        let _ = self.web.send(request);
    }

    fn on_web_event(&self, event: web::Event) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        match event {
            web::Event::LoggedOut => {
                self.connected.set(false);
                *self.source.borrow_mut() = None;
                self.next_page.set(None);
                self.library.set(&[]);
                self.tracks.set(&[]);
                window.set_library_ready(false);
                window.set_connecting(false);
                if matches!(
                    window.get_view(),
                    View::Playlist | View::Profile | View::Search
                ) {
                    window.set_view(View::Home);
                }
            }
            web::Event::OpenBrowser(url) => {
                if let Err(error) = open::that_detached(url) {
                    self.ask_web(web::Request::CancelLogin);
                    self.notify(&format!("Browser tidak bisa dibuka: {error}"));
                }
            }
            web::Event::LoginFailed(error) => {
                window.set_connecting(false);
                window.set_connect_error(error.as_str().into());
                if window.get_view() != View::Connect {
                    self.notify(&error);
                }
            }
            web::Event::Connected(profile) => {
                self.connected.set(true);
                window.set_connecting(false);
                window.set_connect_error("".into());
                let initial = profile.name.chars().next().unwrap_or('?').to_uppercase();
                window.set_user_initial(initial.to_string().into());
                window.set_user_name(profile.name.into());
                *self.photo.borrow_mut() = profile.image;
                self.show_photo(&window);
                self.library.set(&[liked_songs()]);
                window.set_library_ready(true);
                if window.get_view() == View::Connect {
                    window.set_view(View::Home);
                }
                self.check_liked();
            }
            web::Event::Playlists(playlists) => self.library.append(playlists),
            web::Event::Songs {
                source,
                songs,
                next,
            } => {
                if self.source.borrow().as_ref() != Some(&source) {
                    return;
                }
                self.tracks.append(songs);
                self.next_page.set(next);
                let empty = self.tracks.row_count() == 0;
                window.set_list_status(if empty { "Tidak ada lagu" } else { "" }.into());
                if empty {
                    self.load_more();
                }
            }
            web::Event::SongsFailed { source, error } => {
                if self.source.borrow().as_ref() != Some(&source) {
                    return;
                }
                if self.tracks.row_count() > 0 {
                    return self.notify(&error);
                }
                let playable = matches!(source, Source::Playlist(_));
                let hint = if playable {
                    ". Playlist ini tetap bisa diputar."
                } else {
                    ""
                };
                window.set_list_status(format!("{error}{hint}").into());
            }
            web::Event::Liked(uri, liked) => {
                if self
                    .shown
                    .borrow()
                    .as_ref()
                    .is_some_and(|song| song.uri == uri)
                {
                    window.set_liked(liked);
                }
            }
            web::Event::PlayDirect(uri) => self.act(|player| player.play(&uri)),
            web::Event::Notice(text) => self.notify(&text),
        }
    }

    /// Memuat daftar lagu untuk halaman yang sedang dibuka.
    fn open_list(&self, source: Source) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if let Source::Search(text) = &source {
            window.set_list_title(text.as_str().into());
        }
        self.tracks.set(&[]);
        window.set_list_status("Memuat...".into());
        *self.source.borrow_mut() = Some(source.clone());
        self.next_page.set(None);
        self.ask_web(web::Request::Songs { source, offset: 0 });
        self.show_header(&window);
        self.render();
    }

    fn load_more(&self) {
        let source = self.source.borrow().clone();
        if let (Some(source), Some(offset)) = (source, self.next_page.take()) {
            self.ask_web(web::Request::Songs { source, offset });
        }
    }

    fn on_selection(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let source = match (window.get_view(), window.get_selected_playlist()) {
            (View::Profile, _) => Source::Top,
            (_, 0) => Source::Liked,
            (_, row) => {
                let songs = self.library.songs.borrow();
                let Some(playlist) = songs.get(row as usize) else {
                    return;
                };
                Source::Playlist(playlist.uri.clone())
            }
        };
        self.open_list(source);
    }

    fn search(&self, text: &str) -> bool {
        let text = text.trim();
        if let Some(uri) = parse_link(text) {
            self.act(|player| player.play(&uri));
            return true;
        }
        if text.contains("spotify.com/") || !self.connected.get() {
            self.notify("Tautan harus berupa lagu, album, atau playlist Spotify");
        } else if let Some(window) = self.window.upgrade().filter(|_| !text.is_empty()) {
            window.set_view(View::Search);
            window.set_scroll(0.0);
            self.open_list(Source::Search(text.to_owned()));
        }
        false
    }

    fn play_track(&self, row: usize) {
        let songs = self.tracks.uris(row);
        let Some(track) = songs.first().cloned() else {
            return;
        };
        let source = self.source.borrow().clone();
        match source {
            Some(Source::Playlist(uri)) => {
                self.ask_web(web::Request::Play(Play::Playlist { uri, track }));
            }
            Some(Source::Liked | Source::Top) => {
                self.ask_web(web::Request::Play(Play::Songs(songs)));
            }
            // Setelah hasil pencarian, Spotify yang memilih kelanjutannya.
            Some(Source::Search(_)) | None => self.act(|player| player.play(&track)),
        }
    }

    fn play_list(&self) {
        let source = self.source.borrow().clone();
        match source {
            Some(Source::Playlist(uri)) => {
                let current = self.player.borrow().context == uri;
                self.act(|player| {
                    if current {
                        player.toggle_play()
                    } else {
                        player.play(&uri)
                    }
                });
            }
            _ => self.play_track(0),
        }
    }

    fn check_liked(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        window.set_liked(false);
        let uri = self.shown.borrow().as_ref().map(|song| song.uri.clone());
        if let Some(uri) = uri.filter(|_| self.connected.get()) {
            self.ask_web(web::Request::CheckLiked(uri));
        }
    }

    fn toggle_like(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let uri = self.shown.borrow().as_ref().map(|song| song.uri.clone());
        if let Some(uri) = uri {
            let liked = !window.get_liked();
            window.set_liked(liked);
            self.ask_web(web::Request::SetLiked(uri, liked));
        }
    }

    fn show_header(&self, window: &Main) {
        let row = window.get_selected_playlist() as usize;
        if let Some(playlist) = self.library.songs.borrow().get(row) {
            window.set_header_cover(cover(playlist, CARD));
        }
    }

    fn show_photo(&self, window: &Main) {
        let photo = |size| {
            let key = Key {
                url: self.photo.borrow().clone(),
                size,
                circle: true,
            };
            covers::get(&key).map(Image::from_rgba8).unwrap_or_default()
        };
        window.set_user_photo(photo(PHOTO));
        window.set_user_photo_large(photo(PHOTO_LARGE));
    }

    fn request(&self, request: Request) {
        if let Some(soloist) = &*self.soloist.borrow() {
            soloist.send(request);
        }
    }

    /// Menjalankan tindakan pada pemutar lalu mengirim perintahnya.
    fn act(&self, action: impl FnOnce(&mut Player) -> Vec<Value>) {
        let commands = action(&mut self.player.borrow_mut());
        commands
            .into_iter()
            .for_each(|command| self.request(Request::Send(command)));
    }

    fn notify(&self, text: &str) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        window.set_notice(text.into());
        let weak = self.window.clone();
        self.notice
            .start(TimerMode::SingleShot, Duration::from_secs(5), move || {
                if let Some(window) = weak.upgrade() {
                    window.set_notice("".into());
                }
            });
    }

    fn on_event(&self, event: Event) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let (step, detail) = match event {
            Event::Message(message) => {
                if message["type"] == "error" {
                    let text = message["message"].as_str().unwrap_or("tidak diketahui");
                    self.notify(&format!("Spotify menolak perintah: {text}"));
                }
                self.act(|player| player.handle(&message, now_ms()));
                return self.render();
            }
            Event::Notice(text) => return self.notify(&text),
            Event::MissingProgram(path) => (SetupStep::Missing, path.display().to_string()),
            Event::NeedKey => (SetupStep::Key, String::new()),
            Event::Starting => (SetupStep::Starting, String::new()),
            Event::Pairing => (SetupStep::Pairing, String::new()),
            Event::Failed(text) => (SetupStep::Failed, text),
            Event::Ready => (SetupStep::None, String::new()),
        };
        window.set_setup(step);
        window.set_setup_detail(detail.into());
    }

    fn render(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let player = self.player.borrow();
        window.set_playing(player.playing);
        window.set_volume(player.volume as f32 / 100.0);
        window.set_shuffle(player.shuffle);
        window.set_repeat(match player.repeat {
            Repeat::Off => RepeatMode::Off,
            Repeat::Context => RepeatMode::All,
            Repeat::Track => RepeatMode::One,
        });
        window.set_can_next(player.actions.next);
        window.set_can_previous(player.actions.previous);
        window.set_can_seek(player.actions.seek);
        window.set_can_shuffle(player.actions.shuffle);
        window.set_can_repeat(player.actions.repeat);
        let source = self.source.borrow();
        let current = matches!(&*source, Some(Source::Playlist(uri)) if *uri == player.context);
        window.set_list_playing(current && player.playing);
        self.queue.set(&player.queue);
        self.cards
            .set(&player.queue[..player.queue.len().min(CARDS)]);
        if *self.shown.borrow() != player.song {
            self.show_song(&window, player.song.as_ref());
            self.check_liked();
        }
        drop(player);
        self.tick();
    }

    fn show_song(&self, window: &Main, song: Option<&Song>) {
        *self.shown.borrow_mut() = song.cloned();
        window.set_has_song(song.is_some());
        let song = song.cloned().unwrap_or_default();
        window.set_current(track(&song, SMALL));
        window.set_current_cover(cover(&song, LARGE));
    }

    fn cover_loaded(&self, key: &Key) {
        self.queue.cover_loaded(key);
        self.cards.cover_loaded(key);
        self.library.cover_loaded(key);
        self.tracks.cover_loaded(key);
        if let Some(window) = self.window.upgrade() {
            if key.circle {
                self.show_photo(&window);
            } else if key.size == CARD {
                self.show_header(&window);
            }
        }
        let shown = self.shown.borrow().clone();
        if let (Some(window), Some(song)) = (self.window.upgrade(), shown)
            && [SMALL, LARGE]
                .iter()
                .any(|size| cover_key(&song, *size) == *key)
        {
            self.show_song(&window, Some(&song));
        }
    }

    /// Memajukan garis posisi.
    fn tick(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let player = self.player.borrow();
        let position = player.position_ms(now_ms());
        let duration = player
            .song
            .as_ref()
            .map_or(0, |song| song.duration_ms)
            .max(1);
        // Dibulatkan ke detik supaya jendela tidak digambar ulang tanpa perlu.
        window.set_progress((position / 1000 * 1000) as f32 / duration as f32);
        window.set_elapsed(clock(position).into());
    }
}

fn liked_songs() -> Song {
    Song {
        title: "Lagu yang Disukai".into(),
        artist: "Koleksi".into(),
        ..Song::default()
    }
}

fn open_page(page: &str) -> std::io::Result<()> {
    let url = match page {
        "account" => "https://www.spotify.com/account/".into(),
        "web-dashboard" => "https://developer.spotify.com/dashboard".into(),
        "soloist-key" => "https://developer.spotify.com/dashboard/soloist".into(),
        "soloist-download" => concat!(
            "https://developer.spotify.com/documentation/soloist/",
            "reference/downloads-and-updates"
        )
        .into(),
        uri => match uri
            .strip_prefix("spotify:")
            .and_then(|rest| rest.split_once(':'))
        {
            Some((kind, id)) => format!("https://open.spotify.com/{kind}/{id}"),
            None => return Ok(()),
        },
    };
    open::that_detached(url)
}

fn connect_callbacks(window: &Main, app: &Rc<App>) {
    /// Menghubungkan tombol ke tindakan pemutar.
    macro_rules! player {
        ($($callback:ident => $method:ident($($arg:ident),*);)*) => {$(
            window.$callback({
                let app = app.clone();
                move |$($arg),*| app.act(|player| player.$method($($arg),*))
            });
        )*};
    }
    player! {
        on_toggle_play => toggle_play();
        on_next => next();
        on_previous => previous();
        on_toggle_shuffle => toggle_shuffle();
        on_cycle_repeat => cycle_repeat();
        on_seek => seek(at);
        on_change_volume => set_volume(level);
    }
    let on = |request: fn() -> Request| {
        let app = app.clone();
        move || app.request(request())
    };
    window.on_retry(on(|| Request::Retry));
    window.on_change_key(on(|| Request::ForgetKey));
    window.on_submit_key({
        let app = app.clone();
        move |key| app.request(Request::Key(key.trim().to_owned()))
    });
    window.on_play_uri({
        let app = app.clone();
        move |uri| app.act(|player| player.play(&uri))
    });
    window.on_search({
        let app = app.clone();
        move |text| app.search(&text)
    });
    window.on_play_track({
        let app = app.clone();
        move |row| app.play_track(row as usize)
    });
    let call = |action: fn(&App)| {
        let app = app.clone();
        move || action(&app)
    };
    window.on_play_list(call(App::play_list));
    window.on_toggle_like(call(App::toggle_like));
    window.on_selection_changed(call(App::on_selection));
    window.on_disconnect(call(|app| app.ask_web(web::Request::Logout)));
    window.on_cancel_connect(call(|app| app.ask_web(web::Request::CancelLogin)));
    window.on_connect({
        let app = app.clone();
        move |id| {
            let Some(window) = app.window.upgrade() else {
                return;
            };
            let id = id.trim();
            if web::valid_client_id(id) {
                window.set_connect_error("".into());
                window.set_connecting(true);
                app.ask_web(web::Request::Login(id.to_owned()));
            } else {
                window.set_connect_error("Client ID terdiri dari 32 huruf dan angka".into());
            }
        }
    });
    window.on_open_in_spotify({
        let app = app.clone();
        move |page| {
            if let Err(error) = open_page(&page) {
                app.notify(&format!("Browser tidak bisa dibuka: {error}"));
            }
        }
    });
}

/// UJI_TAMPILAN membuka halaman tertentu setelah 2,5 detik, untuk memeriksa tampilan.
fn open_test_view(app: &Rc<App>, timer: &Timer) {
    let Some(view) = env::var("UJI_TAMPILAN").ok().filter(|_| key::testing()) else {
        return;
    };
    let app = app.clone();
    timer.start(
        TimerMode::SingleShot,
        Duration::from_millis(2500),
        move || {
            let Some(window) = app.window.upgrade() else {
                return;
            };
            match view.as_str() {
                "playlist" => {
                    window.set_selected_playlist(2);
                    window.set_view(View::Playlist);
                    app.on_selection();
                    window.invoke_play_list();
                }
                "profil" => {
                    window.set_view(View::Profile);
                    app.on_selection();
                }
                "cari" => drop(app.search("contoh")),
                "hubungkan" => window.set_view(View::Connect),
                "pengaturan" => window.set_view(View::Settings),
                _ => {}
            }
        },
    );
}

/// UJI_GAMBAR=berkas.ppm menyimpan gambar jendela setelah 4 detik, untuk memeriksa tampilan.
fn save_snapshot(window: &Main, timer: &Timer) {
    let Some(path) = env::var_os("UJI_GAMBAR") else {
        return;
    };
    let weak = window.as_weak();
    timer.start(TimerMode::SingleShot, Duration::from_secs(4), move || {
        let Some(image) = weak.upgrade().and_then(|w| w.window().take_snapshot().ok()) else {
            return eprintln!("Gambar jendela gagal diambil");
        };
        let mut data = format!("P6 {} {} 255\n", image.width(), image.height()).into_bytes();
        data.extend(image.as_slice().iter().flat_map(|p| [p.r, p.g, p.b]));
        if let Err(error) = fs::write(&path, data) {
            eprintln!("Gambar jendela gagal disimpan: {error}");
        }
    });
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let window = Main::new()?;
    slint::set_xdg_app_id("spotify-rust")?;
    let options = settings::load(&window);
    let app = Rc::new(App {
        window: window.as_weak(),
        player: RefCell::default(),
        soloist: RefCell::default(),
        queue: Songs::new(SMALL, false),
        cards: Songs::new(CARD, false),
        shown: RefCell::default(),
        notice: Timer::default(),
        web: web::start(|event| {
            let _ = slint::invoke_from_event_loop(|| with_app(|app| app.on_web_event(event)));
        }),
        connected: Cell::default(),
        photo: RefCell::default(),
        library: Songs::new(SMALL, false),
        tracks: Songs::new(SMALL, true),
        source: RefCell::default(),
        next_page: Cell::default(),
    });
    APP.set(Some(app.clone()));
    window.set_greeting("Selamat datang".into());
    window.set_queue(app.queue.clone().into());
    window.set_cards(app.cards.clone().into());
    window.set_playlists(app.library.clone().into());
    window.set_tracks(app.tracks.clone().into());
    window.set_version(env!("CARGO_PKG_VERSION").into());
    window.set_redirect_uri(web::REDIRECT_URI.into());
    connect_callbacks(&window, &app);
    covers::start({
        let app = app.clone();
        move |key| app.cover_loaded(key)
    });
    *app.soloist.borrow_mut() = Some(soloist::start(options, |event| {
        let _ = slint::invoke_from_event_loop(|| with_app(|app| app.on_event(event)));
    }));
    // Ctrl+C dan penghentian dari sistem tetap menutup Soloist dengan rapi.
    ctrlc::set_handler(|| {
        let _ = slint::quit_event_loop();
    })?;

    let progress = Timer::default();
    progress.start(TimerMode::Repeated, Duration::from_secs(1), {
        let app = app.clone();
        move || app.tick()
    });
    let snapshot = Timer::default();
    save_snapshot(&window, &snapshot);
    let test_view = Timer::default();
    open_test_view(&app, &test_view);

    let result = window.run();
    if let Err(error) = settings::save(&window) {
        eprintln!("Pengaturan gagal disimpan: {error}");
    }
    let soloist = app.soloist.take();
    drop(soloist);
    Ok(result?)
}
