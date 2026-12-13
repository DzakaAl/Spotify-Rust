mod covers;
mod key;
mod player;
mod settings;
mod soloist;

use covers::Key;
use player::{Player, Repeat, Song, parse_link};
use serde_json::Value;
use slint::{
    ComponentHandle, Image, Model, ModelNotify, ModelTracker, Rgba8Pixel, SharedPixelBuffer, Timer,
    TimerMode,
};
use soloist::{Event, Request};
use std::{
    cell::RefCell,
    env, fs,
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

slint::include_modules!();

/// Sampul di daftar, kartu beranda, dan panel kanan.
const SMALL: u32 = 64;
const CARD: u32 = 144;
const LARGE: u32 = 258;
const CARDS: usize = 6;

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
    (url.clone(), size)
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
    notify: ModelNotify,
}
impl Songs {
    fn new(size: u32) -> Rc<Self> {
        Rc::new(Self {
            songs: RefCell::default(),
            size,
            notify: ModelNotify::default(),
        })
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
}

thread_local!(static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) });

impl App {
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
        self.queue.set(&player.queue);
        self.cards
            .set(&player.queue[..player.queue.len().min(CARDS)]);
        if *self.shown.borrow() != player.song {
            self.show_song(&window, player.song.as_ref());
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

fn open_page(page: &str) -> std::io::Result<()> {
    let url = match page {
        "account" => "https://www.spotify.com/account/".into(),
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
    window.on_play_link({
        let app = app.clone();
        move |link| {
            let uri = parse_link(&link);
            match &uri {
                Some(uri) => app.act(|player| player.play(uri)),
                None => app.notify("Tautan harus berupa lagu, album, atau playlist Spotify"),
            }
            uri.is_some()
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
        queue: Songs::new(SMALL),
        cards: Songs::new(CARD),
        shown: RefCell::default(),
        notice: Timer::default(),
    });
    APP.set(Some(app.clone()));
    window.set_greeting("Selamat datang".into());
    window.set_queue(app.queue.clone().into());
    window.set_cards(app.cards.clone().into());
    connect_callbacks(&window, &app);
    covers::start({
        let app = app.clone();
        move |key| app.cover_loaded(key)
    });
    *app.soloist.borrow_mut() = Some(soloist::start(options, |event| {
        let _ = slint::invoke_from_event_loop(move || {
            let app = APP.with_borrow(Clone::clone);
            if let Some(app) = app {
                app.on_event(event);
            }
        });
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

    let result = window.run();
    if let Err(error) = settings::save(&window) {
        eprintln!("Pengaturan gagal disimpan: {error}");
    }
    let soloist = app.soloist.take();
    drop(soloist);
    Ok(result?)
}
