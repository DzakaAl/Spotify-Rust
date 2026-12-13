//! Penghubung antara UI, Soloist, dan Web API.
use crate::{
    covers::{self, Key},
    player::{Player, Repeat, Song, parse_link},
    soloist::{self, Event, Request},
    songs::{LARGE, MEDIUM, SMALL, Songs, clock, cover, cover_key, liked_songs, tint, track},
    ui,
    web::{self, Play, Source},
};
use serde_json::Value;
use slint::{ComponentHandle, Image, Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc::Sender,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const CARDS: usize = 8;
/// Foto profil di bilah atas dan halaman profil.
const PHOTO: u32 = 32;
const PHOTO_LARGE: u32 = 176;
const PROFILE_TINT: slint::Color = slint::Color::from_rgb_u8(58, 46, 118);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
}

pub struct App {
    pub window: slint::Weak<ui::App>,
    pub player: RefCell<Player>,
    pub soloist: RefCell<Option<soloist::Handle>>,
    pub queue: Rc<Songs>,
    pub cards: Rc<Songs>,
    /// Lagu yang sudah tampil, supaya sampulnya tidak dipasang ulang tiap event.
    pub shown: RefCell<Option<Song>>,
    pub notice: Timer,
    pub web: Sender<web::Request>,
    pub connected: Cell<bool>,
    /// Hasil pemeriksaan login Web API; kosong selama belum diketahui.
    pub login: Cell<Option<bool>>,
    /// Pengguna memilih tidak menghubungkan koleksi.
    pub skip_connect: Cell<bool>,
    pub photo: RefCell<String>,
    /// Lagu yang disukai di baris pertama, lalu semua playlist.
    pub library: Rc<Songs>,
    pub own_playlists: Rc<Songs>,
    pub tracks: Rc<Songs>,
    pub source: RefCell<Option<Source>>,
    pub next_page: Cell<Option<usize>>,
}

thread_local!(pub static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) });

pub fn with_app(action: impl FnOnce(&App)) {
    // Disalin dulu supaya tindakannya bebas memakai APP lagi.
    let app = APP.with_borrow(Clone::clone);
    if let Some(app) = app {
        action(&app);
    }
}

impl App {
    /// Menyiapkan keadaan awal dan memasang daftar lagu ke jendela.
    pub fn start(window: &ui::App) -> Rc<Self> {
        let app = Rc::new(Self {
            window: window.as_weak(),
            player: RefCell::default(),
            soloist: RefCell::default(),
            queue: Songs::new(SMALL, false),
            cards: Songs::new(MEDIUM, false),
            shown: RefCell::default(),
            notice: Timer::default(),
            web: web::start(|event| {
                let _ = slint::invoke_from_event_loop(|| with_app(|app| app.on_web_event(event)));
            }),
            connected: Cell::default(),
            login: Cell::default(),
            skip_connect: Cell::default(),
            photo: RefCell::default(),
            library: Songs::new(SMALL, false),
            own_playlists: Songs::new(SMALL, false),
            tracks: Songs::new(SMALL, true),
            source: RefCell::default(),
            next_page: Cell::default(),
        });
        let player = window.global::<ui::Player>();
        player.set_queue(app.queue.clone().into());
        player.set_cards(app.cards.clone().into());
        let library = window.global::<ui::Library>();
        library.set_playlists(app.library.clone().into());
        library.set_own_playlists(app.own_playlists.clone().into());
        library.set_tracks(app.tracks.clone().into());
        APP.set(Some(app.clone()));
        app
    }

    pub fn ask_web(&self, request: web::Request) {
        let _ = self.web.send(request);
    }

    pub fn on_web_event(&self, event: web::Event) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        match event {
            web::Event::LoggedOut => {
                self.connected.set(false);
                self.login.set(Some(false));
                *self.source.borrow_mut() = None;
                self.next_page.set(None);
                self.library.set(&[]);
                self.tracks.set(&[]);
                window.global::<ui::Library>().set_ready(false);
                window.global::<ui::Account>().set_connecting(false);
                if matches!(
                    window.global::<ui::Navigation>().get_view(),
                    ui::View::Playlist | ui::View::Profile | ui::View::Search
                ) {
                    window.global::<ui::Navigation>().set_view(ui::View::Home);
                }
            }
            web::Event::OpenBrowser(url) => {
                if let Err(error) = open::that_detached(url) {
                    self.ask_web(web::Request::CancelLogin);
                    self.notify(&format!("Browser tidak bisa dibuka: {error}"));
                }
            }
            web::Event::LoginFailed(error) => {
                window.global::<ui::Account>().set_connecting(false);
                window.global::<ui::Account>().set_error(error.as_str().into());
                if window.global::<ui::Setup>().get_step() != ui::SetupStep::Connect {
                    self.notify(&error);
                }
            }
            web::Event::Connected(profile) => {
                self.connected.set(true);
                self.login.set(Some(true));
                window.global::<ui::Account>().set_connecting(false);
                window.global::<ui::Account>().set_error("".into());
                let initial = profile.name.chars().next().unwrap_or('?').to_uppercase();
                window.global::<ui::Account>().set_initial(initial.to_string().into());
                window.global::<ui::Account>().set_name(profile.name.into());
                *self.photo.borrow_mut() = profile.image;
                self.show_photo(&window);
                self.library.set(&[liked_songs()]);
                window.global::<ui::Library>().set_ready(true);
                let setup = window.global::<ui::Setup>();
                if setup.get_step() == ui::SetupStep::Connect {
                    setup.set_step(ui::SetupStep::None);
                }
                self.check_liked();
            }
            web::Event::Playlists(playlists) => {
                let own: Vec<Song> = playlists.iter().filter(|p| p.editable).cloned().collect();
                self.own_playlists.set(&own);
                self.library.set(&[vec![liked_songs()], playlists].concat());
                self.follow_selection(&window);
            }
            web::Event::PlaylistCreated(uri) => {
                *self.source.borrow_mut() = Some(Source::Playlist(uri));
                self.follow_selection(&window);
                window.global::<ui::Navigation>().set_scroll(0.0);
                window.global::<ui::Navigation>().set_view(ui::View::Playlist);
                self.on_selection();
            }
            web::Event::PlaylistChanged(uri) => {
                let source = Source::Playlist(uri);
                if self.source.borrow().as_ref() == Some(&source) {
                    self.open_list(source);
                }
            }
            web::Event::Songs { source, songs, next } => {
                if self.source.borrow().as_ref() != Some(&source) {
                    return;
                }
                self.tracks.append(songs);
                self.next_page.set(next);
                let empty = self.tracks.is_empty();
                window
                    .global::<ui::Library>()
                    .set_status(if empty { "Tidak ada lagu" } else { "" }.into());
                if empty {
                    self.load_more();
                }
            }
            web::Event::SongsFailed { source, error } => {
                if self.source.borrow().as_ref() != Some(&source) {
                    return;
                }
                if !self.tracks.is_empty() {
                    return self.notify(&error);
                }
                let playable = matches!(source, Source::Playlist(_));
                let hint = if playable { ". Playlist ini tetap bisa diputar." } else { "" };
                window.global::<ui::Library>().set_status(format!("{error}{hint}").into());
            }
            web::Event::Liked(uri, liked) => {
                if self.shown.borrow().as_ref().is_some_and(|song| song.uri == uri) {
                    window.global::<ui::Player>().set_liked(liked);
                }
            }
            web::Event::PlayDirect(uri) => self.act(|player| player.play(&uri)),
            web::Event::Notice(text) => self.notify(&text),
        }
    }

    /// Setelah daftar playlist dimuat ulang, baris terpilih tetap menunjuk playlist yang dibuka.
    fn follow_selection(&self, window: &ui::App) {
        if let Some(Source::Playlist(uri)) = &*self.source.borrow()
            && let Some(row) = self.library.songs.borrow().iter().position(|p| p.uri == *uri)
        {
            window.global::<ui::Library>().set_selected(row as i32);
        }
        self.show_header(window);
    }

    pub fn create_playlist(&self, name: &str, track: &str) {
        let track = (!track.is_empty()).then(|| track.to_owned());
        self.ask_web(web::Request::CreatePlaylist { name: name.trim().to_owned(), track });
    }

    pub fn add_to_playlist(&self, playlist: &str, track: &str) {
        if let Some(playlist) = self.find_playlist(playlist) {
            self.ask_web(web::Request::AddToPlaylist { playlist, track: track.to_owned() });
        }
    }

    pub fn remove_from_playlist(&self, track: &str) {
        let source = self.source.borrow().clone();
        if let Some(Source::Playlist(uri)) = source
            && let Some(playlist) = self.find_playlist(&uri)
        {
            self.ask_web(web::Request::RemoveFromPlaylist { playlist, track: track.to_owned() });
        }
    }

    fn find_playlist(&self, uri: &str) -> Option<Song> {
        self.library.songs.borrow().iter().find(|playlist| playlist.uri == uri).cloned()
    }

    /// Memuat daftar lagu untuk halaman yang sedang dibuka.
    fn open_list(&self, source: Source) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if let Source::Search(text) = &source {
            window.global::<ui::Library>().set_search_text(text.as_str().into());
        }
        self.tracks.set(&[]);
        window.global::<ui::Library>().set_status("Memuat...".into());
        *self.source.borrow_mut() = Some(source.clone());
        self.next_page.set(None);
        self.ask_web(web::Request::Songs { source, offset: 0 });
        self.show_header(&window);
        self.render();
    }

    pub fn load_more(&self) {
        let source = self.source.borrow().clone();
        if let (Some(source), Some(offset)) = (source, self.next_page.take()) {
            self.ask_web(web::Request::Songs { source, offset });
        }
    }

    pub fn on_selection(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let source = match (
            window.global::<ui::Navigation>().get_view(),
            window.global::<ui::Library>().get_selected(),
        ) {
            (ui::View::Profile, _) => Source::Top,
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

    pub fn search(&self, text: &str) -> bool {
        let text = text.trim();
        if let Some(uri) = parse_link(text) {
            self.act(|player| player.play(&uri));
            return true;
        }
        if text.contains("spotify.com/") || !self.connected.get() {
            self.notify("Tautan harus berupa lagu, album, atau playlist Spotify");
        } else if let Some(window) = self.window.upgrade().filter(|_| !text.is_empty()) {
            window.global::<ui::Navigation>().set_view(ui::View::Search);
            window.global::<ui::Navigation>().set_scroll(0.0);
            self.open_list(Source::Search(text.to_owned()));
        }
        false
    }

    pub fn play_track(&self, row: usize) {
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

    pub fn play_list(&self) {
        let source = self.source.borrow().clone();
        match source {
            Some(Source::Playlist(uri)) => {
                let current = self.player.borrow().context == uri;
                self.act(|player| if current { player.toggle_play() } else { player.play(&uri) });
            }
            _ => self.play_track(0),
        }
    }

    fn check_liked(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        window.global::<ui::Player>().set_liked(false);
        let uri = self.shown.borrow().as_ref().map(|song| song.uri.clone());
        if let Some(uri) = uri.filter(|_| self.connected.get()) {
            self.ask_web(web::Request::CheckLiked(uri));
        }
    }

    pub fn toggle_like(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let uri = self.shown.borrow().as_ref().map(|song| song.uri.clone());
        if let Some(uri) = uri {
            let liked = !window.global::<ui::Player>().get_liked();
            window.global::<ui::Player>().set_liked(liked);
            self.ask_web(web::Request::SetLiked(uri, liked));
        }
    }

    /// Pemutar sudah siap; koleksi ditawarkan sekali jika belum terhubung.
    fn finish_setup(&self, window: &ui::App) {
        let offer = self.login.get() == Some(false) && !self.skip_connect.get();
        let step = if offer { ui::SetupStep::Connect } else { ui::SetupStep::None };
        window.global::<ui::Setup>().set_step(step);
    }

    pub fn open_connect(&self) {
        if let Some(window) = self.window.upgrade() {
            window.global::<ui::Setup>().set_step(ui::SetupStep::Connect);
        }
    }

    pub fn skip_connect(&self) {
        self.skip_connect.set(true);
        self.ask_web(web::Request::CancelLogin);
        if let Some(window) = self.window.upgrade() {
            window.global::<ui::Setup>().set_step(ui::SetupStep::None);
        }
    }

    pub fn log_out(&self) {
        self.skip_connect.set(false);
        self.ask_web(web::Request::Logout);
        self.request(Request::LogOut);
    }

    /// Keadaan bersih untuk sesi Soloist yang baru.
    fn reset_player(&self) {
        let Some(window) = self.window.upgrade() else { return };
        let volume = window.global::<ui::Settings>().get_start_volume();
        *self.player.borrow_mut() = Player::with_volume((volume * 100.0).round() as u64);
        self.render();
    }

    fn show_header(&self, window: &ui::App) {
        let library = window.global::<ui::Library>();
        if matches!(&*self.source.borrow(), Some(Source::Top)) {
            return library.set_header_tint(PROFILE_TINT);
        }
        if let Some(playlist) = self.library.songs.borrow().get(library.get_selected() as usize) {
            library.set_header_cover(cover(playlist, MEDIUM));
            library.set_header_tint(tint(playlist, MEDIUM));
        }
    }

    fn show_photo(&self, window: &ui::App) {
        let photo = |size| {
            let key = Key { url: self.photo.borrow().clone(), size, circle: true };
            covers::get(&key).map(Image::from_rgba8).unwrap_or_default()
        };
        window.global::<ui::Account>().set_photo(photo(PHOTO));
        window.global::<ui::Account>().set_photo_large(photo(PHOTO_LARGE));
    }

    pub fn request(&self, request: Request) {
        if let Some(soloist) = &*self.soloist.borrow() {
            soloist.send(request);
        }
    }

    /// Menjalankan tindakan pada pemutar lalu mengirim perintahnya.
    pub fn act(&self, action: impl FnOnce(&mut Player) -> Vec<Value>) {
        let commands = action(&mut self.player.borrow_mut());
        commands.into_iter().for_each(|command| self.request(Request::Send(command)));
    }

    pub fn notify(&self, text: &str) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        window.global::<ui::Shell>().set_notice(text.into());
        let weak = self.window.clone();
        self.notice.start(TimerMode::SingleShot, Duration::from_secs(5), move || {
            if let Some(window) = weak.upgrade() {
                window.global::<ui::Shell>().set_notice("".into());
            }
        });
    }

    pub fn on_event(&self, event: Event) {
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
                if std::mem::take(&mut self.player.borrow_mut().rejected) {
                    // Menyambung ulang biasanya memulihkan, atau memunculkan alasan penolakannya.
                    self.notify("Spotify menolak memutar lagu. Menyambung ulang...");
                    self.reset_player();
                    self.request(Request::Retry);
                }
                return self.render();
            }
            Event::Notice(text) => return self.notify(&text),
            Event::Downloading(progress) => {
                window.global::<ui::Setup>().set_progress(progress);
                (ui::SetupStep::Downloading, String::new())
            }
            Event::MissingProgram { path, error } => {
                let path = path.display().to_string();
                window.global::<ui::Setup>().set_program_path(path.into());
                (ui::SetupStep::Missing, error)
            }
            Event::NeedKey => (ui::SetupStep::Key, String::new()),
            Event::Starting => {
                self.reset_player();
                (ui::SetupStep::Starting, String::new())
            }
            Event::Pairing => (ui::SetupStep::Pairing, String::new()),
            Event::Failed(text) => (ui::SetupStep::Failed, text),
            Event::Ready => return self.finish_setup(&window),
        };
        window.global::<ui::Setup>().set_step(step);
        window.global::<ui::Setup>().set_detail(detail.into());
    }

    fn render(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let player = self.player.borrow();
        window.global::<ui::Player>().set_playing(player.playing);
        window.global::<ui::Player>().set_volume(player.volume as f32 / 100.0);
        window.global::<ui::Player>().set_shuffle(player.shuffle);
        window.global::<ui::Player>().set_repeat(match player.repeat {
            Repeat::Off => ui::RepeatMode::Off,
            Repeat::Context => ui::RepeatMode::All,
            Repeat::Track => ui::RepeatMode::One,
        });
        window.global::<ui::Player>().set_can_next(player.actions.next);
        window.global::<ui::Player>().set_can_previous(player.actions.previous);
        window.global::<ui::Player>().set_can_seek(player.actions.seek);
        window.global::<ui::Player>().set_can_shuffle(player.actions.shuffle);
        window.global::<ui::Player>().set_can_repeat(player.actions.repeat);
        let source = self.source.borrow();
        let current = matches!(&*source, Some(Source::Playlist(uri)) if *uri == player.context);
        window.global::<ui::Library>().set_playing(current && player.playing);
        self.queue.set(&player.queue);
        self.cards.set(&player.queue[..player.queue.len().min(CARDS)]);
        if *self.shown.borrow() != player.song {
            self.show_song(&window, player.song.as_ref());
            self.check_liked();
        }
        drop(player);
        self.tick();
    }

    fn show_song(&self, window: &ui::App, song: Option<&Song>) {
        *self.shown.borrow_mut() = song.cloned();
        window.global::<ui::Player>().set_has_song(song.is_some());
        let song = song.cloned().unwrap_or_default();
        window.global::<ui::Player>().set_current(track(&song, SMALL));
        window.global::<ui::Player>().set_cover(cover(&song, LARGE));
        window.global::<ui::Player>().set_tint(tint(&song, LARGE));
    }

    pub fn cover_loaded(&self, key: &Key) {
        self.queue.cover_loaded(key);
        self.cards.cover_loaded(key);
        self.library.cover_loaded(key);
        self.own_playlists.cover_loaded(key);
        self.tracks.cover_loaded(key);
        if let Some(window) = self.window.upgrade() {
            if key.circle {
                self.show_photo(&window);
            } else if key.size == MEDIUM {
                self.show_header(&window);
            }
        }
        let shown = self.shown.borrow().clone();
        if let (Some(window), Some(song)) = (self.window.upgrade(), shown)
            && [SMALL, LARGE].iter().any(|size| cover_key(&song, *size) == *key)
        {
            self.show_song(&window, Some(&song));
        }
    }

    /// Memajukan garis posisi.
    pub fn tick(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let player = self.player.borrow();
        let position = player.position_ms(now_ms());
        let duration = player.song.as_ref().map_or(0, |song| song.duration_ms).max(1);
        // Dibulatkan ke detik supaya jendela tidak digambar ulang tanpa perlu.
        window
            .global::<ui::Player>()
            .set_progress((position / 1000 * 1000) as f32 / duration as f32);
        window.global::<ui::Player>().set_elapsed(clock(position).into());
    }
}
