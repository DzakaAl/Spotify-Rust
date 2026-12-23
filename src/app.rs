//! Penghubung antara UI, Soloist, dan Web API.
use crate::{
    browse::{Browse, Place},
    covers::{self, Key},
    i18n::{tr, tr_with},
    lyrics, lyrics_screen,
    player::{Player, Repeat, Song},
    remote::Remote,
    sleep::Sleep,
    soloist::{self, Event, Request},
    songs::{
        LARGE, MEDIUM, SMALL, Songs, accent, clock, cover, cover_key, liked_songs, tint, track,
    },
    stats::Listener,
    ui,
    update::{Release, Updater},
    web,
    window::Full,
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

pub fn now_ms() -> u64 {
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
    /// ID akun, untuk membuka profilnya di situs Spotify.
    pub user: RefCell<String>,
    /// Lagu yang disukai di baris pertama, lalu semua playlist.
    pub library: Rc<Songs>,
    pub own_playlists: Rc<Songs>,
    /// Playlist yang sama dengan sampul besar, untuk halaman profil.
    pub library_cards: Rc<Songs>,
    /// Playlist buatan pengguna, dan yang ia tampilkan di profil.
    pub profile_choices: Rc<Songs>,
    pub profile_cards: Rc<Songs>,
    pub tracks: Rc<Songs>,
    /// Hasil pencarian, artis teratas di profil, dan album di halaman artis.
    pub artists: Rc<Songs>,
    pub albums: Rc<Songs>,
    pub found_playlists: Rc<Songs>,
    /// Lagu yang baru diputar, untuk beranda.
    pub recent: Rc<Songs>,
    pub devices: RefCell<Vec<web::Device>>,
    /// Musik sedang diputar di perangkat lain.
    pub remote: RefCell<Option<Remote>>,
    pub sleep: RefCell<Option<Sleep>>,
    pub lyrics: RefCell<lyrics::State>,
    pub lyrics_screen: RefCell<lyrics_screen::State>,
    /// Volume yang dipasang lagi setelah timer tidur menjeda musik.
    pub volume_after_pause: Cell<Option<u64>>,
    pub listener: RefCell<Listener>,
    pub top_songs: Rc<Songs>,
    pub top_artists: Rc<Songs>,
    pub updater: RefCell<Updater>,
    /// Versi baru yang dibuka setelah aplikasi ini ditutup.
    pub relaunch: RefCell<Option<Release>>,
    pub tray: RefCell<Option<ui::Tray>>,
    pub full: Cell<Option<Full>>,
    pub browse: RefCell<Browse>,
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
            user: RefCell::default(),
            library: Songs::new(SMALL, false),
            own_playlists: Songs::new(SMALL, false),
            profile_choices: Songs::new(SMALL, false),
            profile_cards: Songs::new(MEDIUM, false),
            tracks: Songs::new(SMALL, true),
            library_cards: Songs::new(MEDIUM, false),
            artists: Songs::new(MEDIUM, false),
            albums: Songs::new(MEDIUM, false),
            found_playlists: Songs::new(MEDIUM, false),
            recent: Songs::new(MEDIUM, false),
            devices: RefCell::default(),
            remote: RefCell::default(),
            sleep: RefCell::default(),
            lyrics: RefCell::default(),
            lyrics_screen: RefCell::default(),
            volume_after_pause: Cell::default(),
            listener: RefCell::default(),
            top_songs: Songs::new(SMALL, false),
            top_artists: Songs::new(SMALL, false),
            updater: RefCell::default(),
            relaunch: RefCell::default(),
            tray: RefCell::default(),
            full: Cell::default(),
            browse: RefCell::default(),
        });
        let player = window.global::<ui::Player>();
        player.set_queue(app.queue.clone().into());
        player.set_cards(app.cards.clone().into());
        let library = window.global::<ui::Library>();
        library.set_playlists(app.library.clone().into());
        library.set_own_playlists(app.own_playlists.clone().into());
        library.set_tracks(app.tracks.clone().into());
        library.set_playlist_cards(app.library_cards.clone().into());
        library.set_profile_choices(app.profile_choices.clone().into());
        library.set_profile_cards(app.profile_cards.clone().into());
        library.set_artists(app.artists.clone().into());
        library.set_albums(app.albums.clone().into());
        library.set_recent(app.recent.clone().into());
        library.set_found_playlists(app.found_playlists.clone().into());
        let stats = window.global::<ui::Stats>();
        stats.set_top_songs(app.top_songs.clone().into());
        stats.set_top_artists(app.top_artists.clone().into());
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
                let account = window.global::<ui::Account>();
                account.set_connecting(false);
                account.set_name("".into());
                account.set_initial("".into());
                self.photo.borrow_mut().clear();
                self.show_photo(&window);
                self.leave_remote();
                self.show_devices(Vec::new());
                self.clear_pages(&window);
            }
            web::Event::LoginCancelled => {
                window.global::<ui::Account>().set_connecting(false);
                window.global::<ui::Setup>().set_step(ui::SetupStep::None);
            }
            web::Event::Recent(songs) => {
                window.global::<ui::Library>().set_recent_locked(songs.is_none());
                self.recent.set(&songs.unwrap_or_default());
            }
            web::Event::Devices(devices) => self.show_devices(devices),
            web::Event::Transferred(device) => self.transferred(&device),
            web::Event::Playback(playback) => self.on_playback(playback.map(|boxed| *boxed)),
            web::Event::Queue(queue) => {
                if self.is_remote() {
                    self.player.borrow_mut().queue = queue;
                    self.render();
                }
            }
            web::Event::OpenBrowser(url) => {
                if let Err(error) = open::that_detached(url) {
                    self.ask_web(web::Request::CancelLogin);
                    self.notify(&tr_with("Browser tidak bisa dibuka: {}", error));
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
                self.show_profile(&window, profile);
                self.library.set(&[liked_songs()]);
                window.global::<ui::Library>().set_ready(true);
                let setup = window.global::<ui::Setup>();
                if setup.get_step() == ui::SetupStep::Connect {
                    setup.set_step(ui::SetupStep::None);
                }
                self.check_liked();
                self.ask_web(web::Request::Recent);
            }
            web::Event::Profile(profile) => self.show_profile(&window, profile),
            web::Event::Liked(uri, liked) => {
                if self.shown.borrow().as_ref().is_some_and(|song| song.uri == uri) {
                    window.global::<ui::Player>().set_liked(liked);
                }
                if self.is_open(&uri) {
                    window.global::<ui::Library>().set_saved(liked);
                }
            }
            web::Event::PlayDirect(uri) => self.act(|player| player.play(&uri)),
            web::Event::Notice(text) => self.notify(&text),
            event => self.on_page_event(&window, event),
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

    /// Meminta izin baru dengan Client ID yang sudah tersimpan.
    pub fn reconnect(&self) {
        if let Some(window) = self.window.upgrade() {
            window.global::<ui::Account>().set_error("".into());
            window.global::<ui::Account>().set_connecting(true);
        }
        self.open_connect();
        self.ask_web(web::Request::Reconnect);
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

    fn show_profile(&self, window: &ui::App, profile: web::Profile) {
        let account = window.global::<ui::Account>();
        let initial = profile.name.chars().next().unwrap_or('?').to_uppercase();
        account.set_initial(initial.to_string().into());
        account.set_name(profile.name.into());
        *self.user.borrow_mut() = profile.id;
        *self.photo.borrow_mut() = profile.image;
        self.show_photo(window);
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

    pub fn next(&self) {
        self.control(Player::next, |_| web::Control::Next);
    }

    pub fn previous(&self) {
        self.control(Player::previous, |_| web::Control::Previous);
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
                    let text = message["message"].as_str().unwrap_or("?");
                    self.notify(&tr_with("Spotify menolak perintah: {}", text));
                }
                if self.skips_message(&message) {
                    return;
                }
                self.act(|player| player.handle(&message, now_ms()));
                if std::mem::take(&mut self.player.borrow_mut().rejected) {
                    // Menyambung ulang biasanya memulihkan, atau memunculkan alasan penolakannya.
                    self.notify(&tr("Spotify menolak memutar lagu. Menyambung ulang..."));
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
        // Penyiapan butuh jendela penuh.
        if step != ui::SetupStep::Starting {
            self.set_mini(false);
        }
        window.global::<ui::Setup>().set_step(step);
        window.global::<ui::Setup>().set_detail(detail.into());
    }

    pub fn render(&self) {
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
        window.global::<ui::Library>().set_playing(self.page_is_playing(&player));
        self.queue.set(&player.queue);
        self.cards.set(&player.queue[..player.queue.len().min(CARDS)]);
        if *self.shown.borrow() != player.song {
            self.show_song(&window, player.song.as_ref());
            self.check_liked();
            if self.connected.get() && self.browse.borrow().place == Place::Home {
                self.ask_web(web::Request::Recent);
            }
        }
        drop(player);
        self.update_tray();
        self.tick();
    }

    fn show_song(&self, window: &ui::App, song: Option<&Song>) {
        *self.shown.borrow_mut() = song.cloned();
        window.global::<ui::Player>().set_has_song(song.is_some());
        let song = song.cloned().unwrap_or_default();
        window.global::<ui::Player>().set_current(track(&song, SMALL));
        window.global::<ui::Player>().set_cover(cover(&song, LARGE));
        window.global::<ui::Player>().set_tint(tint(&song, LARGE));
        // Selama sampulnya belum ada, warna lagu sebelumnya tetap dipakai.
        if let Some(color) = accent(&song, LARGE) {
            window.global::<ui::Theme>().set_cover(color);
            window.global::<ui::Theme>().set_has_cover(true);
        }
    }

    pub fn cover_loaded(&self, key: &Key) {
        let lists = [
            &self.queue,
            &self.cards,
            &self.library,
            &self.library_cards,
            &self.own_playlists,
            &self.profile_choices,
            &self.profile_cards,
            &self.tracks,
            &self.artists,
            &self.albums,
            &self.found_playlists,
            &self.recent,
            &self.top_songs,
            &self.top_artists,
        ];
        lists.iter().for_each(|list| list.cover_loaded(key));
        if let Some(window) = self.window.upgrade() {
            if key.circle {
                self.show_photo(&window);
            }
            if key.size == MEDIUM {
                self.show_page(&window);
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
        drop(player);
        self.tick_lyrics();
        self.tick_lyrics_screens();
    }
}
