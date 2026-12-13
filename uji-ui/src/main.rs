//! Tampilan uji sekali pakai: berapa RAM dan CPU UI Slint bersama Soloist? Hanya Linux.
mod covers;

use covers::Key;
use serde_json::Value;
use slint::{
    ComponentHandle, Image, Model, ModelNotify, ModelTracker, Rgba8Pixel, SharedPixelBuffer, Timer,
    TimerMode,
};
use std::{
    cell::Cell,
    env, fs,
    process::Command,
    rc::Rc,
    time::{Duration, Instant},
};

slint::include_modules!();

const ROWS: usize = 500;
const PLAYLISTS: usize = 20;
/// Sampul di daftar, kartu beranda, dan panel kanan.
const SMALL: u32 = 64;
const CARD: u32 = 144;
const LARGE: u32 = 258;

#[derive(Clone, Default)]
struct Song {
    title: String,
    artist: String,
    album: String,
    uri: String,
    seconds: u32,
    /// Alamat sampul kecil (64 px) dan sedang (300 px); kosong untuk data buatan.
    small: String,
    medium: String,
}

/// Lagu dari antrean terakhir yang dicatat uji-soloist.
fn recorded_songs() -> Option<Vec<Song>> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../uji-soloist/data/events.log"
    );
    let log = fs::read_to_string(path).ok()?;
    let queue = log
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line.split_once(' ')?.1).ok())
        .filter(|event| event["type"] == "queue_changed")
        .max_by_key(|event| event["upcoming"].as_array().map_or(0, Vec::len))?;
    let name = |entity: &Value| {
        let name = entity["decorations"]["identity"]["name"].as_str();
        name.unwrap_or_default().to_owned()
    };
    let songs: Vec<Song> = queue["upcoming"]
        .as_array()?
        .iter()
        .map(|entry| {
            let item = &entry["item"];
            let info = &item["decorations"];
            let cover = |size: &str| {
                let covers = info["visual_identity"]["cover"].as_array();
                let found = covers.and_then(|all| all.iter().find(|c| c["size"] == size));
                found
                    .and_then(|c| c["url"].as_str())
                    .unwrap_or_default()
                    .to_owned()
            };
            let creators = info["creators"].as_array();
            let artists: Vec<String> = creators
                .into_iter()
                .flatten()
                .map(|c| name(&c["entity"]))
                .collect();
            Song {
                title: name(item),
                artist: artists.join(", "),
                album: name(&info["parent"]["entity"]),
                uri: item["uri"].as_str().unwrap_or_default().to_owned(),
                seconds: (info["playback"]["duration_ms"].as_u64().unwrap_or(0) / 1000) as u32,
                small: cover("small"),
                medium: cover("default"),
            }
        })
        .collect();
    (songs.len() > 1).then_some(songs)
}

fn sample_songs() -> Vec<Song> {
    (1..=80)
        .map(|i| Song {
            title: format!("Lagu nomor {i}"),
            artist: format!("Artis {}", i % 40),
            album: format!("Album {}", i % 60),
            seconds: 120 + i * 17 % 180,
            ..Song::default()
        })
        .collect()
}

/// Pengganti sementara: gradasi, dengan warna berbeda untuk tiap judul.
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

impl Song {
    fn key(&self, size: u32) -> Key {
        let url = if size > SMALL {
            &self.medium
        } else {
            &self.small
        };
        (url.clone(), size)
    }

    fn pixels(&self, size: u32) -> SharedPixelBuffer<Rgba8Pixel> {
        covers::get(&self.key(size)).unwrap_or_else(|| placeholder(&self.title, size))
    }

    fn track(&self, cover: Image) -> Track {
        Track {
            title: self.title.as_str().into(),
            artist: self.artist.as_str().into(),
            album: self.album.as_str().into(),
            duration: clock(self.seconds).into(),
            seconds: self.seconds as i32,
            uri: self.uri.as_str().into(),
            cover,
        }
    }
}

fn clock(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Daftar yang baru memuat sampul saat barisnya terlihat.
struct Songs {
    songs: Rc<Vec<Song>>,
    rows: usize,
    size: u32,
    notify: ModelNotify,
}
impl Songs {
    fn new(songs: &Rc<Vec<Song>>, rows: usize, size: u32) -> Rc<Self> {
        let notify = ModelNotify::default();
        Rc::new(Self {
            songs: songs.clone(),
            rows,
            size,
            notify,
        })
    }

    fn song(&self, row: usize) -> &Song {
        &self.songs[row % self.songs.len()]
    }

    fn cover_loaded(&self, key: &Key) {
        for row in (0..self.rows).filter(|row| self.song(*row).key(self.size) == *key) {
            self.notify.row_changed(row);
        }
    }
}
impl Model for Songs {
    type Data = Track;

    fn row_count(&self) -> usize {
        self.rows
    }

    fn row_data(&self, row: usize) -> Option<Track> {
        let song = (row < self.rows).then(|| self.song(row))?;
        Some(song.track(covers::image(song.pixels(self.size))))
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

struct Usage {
    rss: f64,
    pss: f64,
    ticks: f64,
}

/// RAM (MB) dan total waktu CPU (tick, 100 per detik) sebuah proses.
fn usage(pid: u32) -> Option<Usage> {
    let rollup = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
    let mb = |field: &str| -> Option<f64> {
        let line = rollup.lines().find(|line| line.starts_with(field))?;
        Some(line.split_whitespace().nth(1)?.parse::<f64>().ok()? / 1024.0)
    };
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    let ticks = fields.get(11)?.parse::<f64>().ok()? + fields.get(12)?.parse::<f64>().ok()?;
    Some(Usage {
        rss: mb("Rss:")?,
        pss: mb("Pss:")?,
        ticks,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let usage_text = "pakai: uji-ui <detik> [PID Soloist]";
    let seconds: u64 = env::args().nth(1).ok_or(usage_text)?.parse()?;
    let soloist: Option<u32> = env::args().nth(2).map(|pid| pid.parse()).transpose()?;

    // UJI_BUATAN=1 memakai data buatan walaupun catatan uji-soloist ada.
    let recorded = if env::var_os("UJI_BUATAN").is_some() {
        None
    } else {
        recorded_songs()
    };
    match &recorded {
        Some(songs) => eprintln!("[INFO] Memakai {} lagu dari uji-soloist", songs.len()),
        None => eprintln!("[INFO] Memakai lagu buatan"),
    }
    let songs = Rc::new(recorded.unwrap_or_else(sample_songs));
    let playlists: Rc<Vec<Song>> = Rc::new(
        (0..PLAYLISTS)
            .map(|i| Song {
                title: if i == 0 {
                    "Lagu yang Disukai".into()
                } else {
                    format!("Playlist {i}")
                },
                artist: format!("Playlist • {ROWS} lagu"),
                ..songs[i * 3 % songs.len()].clone()
            })
            .collect(),
    );
    let upcoming = Rc::new(songs[1..].to_vec());
    let lists = [
        Songs::new(&songs, ROWS, SMALL),
        Songs::new(&upcoming, upcoming.len(), SMALL),
        Songs::new(&playlists, PLAYLISTS, SMALL),
        Songs::new(&songs, 6, CARD),
    ];

    let window = Main::new()?;
    let weak = window.as_weak();
    // Memasang sampul besar dan sampul lagu sekarang.
    let refresh = Rc::new(move || {
        let Some(window) = weak.upgrade() else { return };
        let playlist = &playlists[window.get_selected_playlist() as usize];
        let header = playlist.pixels(CARD);
        window.set_header_cover(covers::image(header));
        let song = &songs[window.get_current_row() as usize % songs.len()];
        let large = song.pixels(LARGE);
        window.set_current_cover(covers::image(large));
        window.set_current(song.track(covers::image(song.pixels(SMALL))));
    });
    let loaded = Rc::new(Cell::new(0));
    covers::start({
        let loaded = loaded.clone();
        let (lists, refresh) = (lists.clone(), refresh.clone());
        move |key| {
            loaded.set(loaded.get() + 1);
            lists.iter().for_each(|list| list.cover_loaded(key));
            refresh();
        }
    });
    let [tracks, queue, library, cards] = lists;
    window.set_tracks(tracks.into());
    window.set_queue(queue.into());
    window.set_playlists(library.into());
    window.set_cards(cards.into());
    window.set_user_name("Pengguna".into());
    window.set_user_initial("P".into());
    window.set_greeting("Selamat datang".into());
    window.on_selection_changed({
        let refresh = refresh.clone();
        move || refresh()
    });
    window.on_open_in_spotify(|uri| {
        let page = match uri.strip_prefix("spotify:track:") {
            Some(id) => format!("https://open.spotify.com/track/{id}"),
            None => "https://www.spotify.com/account/".into(),
        };
        if let Err(error) = Command::new("xdg-open").arg(page).spawn() {
            eprintln!("[GAGAL] tidak bisa membuka Spotify: {error}");
        }
    });
    refresh();

    // UJI_TAMPILAN memilih halaman awal: playlist, profil, pengaturan, antrean, atau ciut.
    match env::var("UJI_TAMPILAN").as_deref() {
        Ok("playlist") => window.set_view(View::Playlist),
        Ok("profil") => window.set_view(View::Profile),
        Ok("pengaturan") => window.set_view(View::Settings),
        Ok("ciut") => {
            window.global::<Settings>().set_library_collapsed(true);
            window.set_panel(Panel::None);
        }
        Ok("antrean") => window.set_panel(Panel::Queue),
        _ => {}
    }

    // Seperti pemutar asli: garis posisi maju tiap detik. Daftar digulir pada 10 detik pertama.
    let begin = Instant::now();
    let progress = Timer::default();
    let weak = window.as_weak();
    progress.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        let Some(window) = weak.upgrade() else { return };
        let total = window.get_current().seconds.max(1) as f32;
        if window.get_playing() {
            window.set_progress((window.get_progress() + 1.0 / total) % 1.0);
        }
        window.set_elapsed(clock((window.get_progress() * total) as u32).into());
        let elapsed = begin.elapsed().as_secs();
        if elapsed <= 10 {
            window.set_scroll(elapsed as f32 * -600.0);
        }
    });

    println!(
        "detik,ui_rss_mb,ui_pss_mb,ui_cpu_persen,soloist_rss_mb,soloist_cpu_persen,total_rss_mb"
    );
    let sample = Timer::default();
    let last = Cell::new((Instant::now(), 0.0, 0.0));
    let interval = Duration::from_secs(seconds.clamp(10, 300) / 10);
    sample.start(TimerMode::Repeated, interval, move || {
        let Some(ui) = usage(std::process::id()) else {
            return;
        };
        let player = soloist.map(|pid| {
            usage(pid).unwrap_or_else(|| {
                eprintln!("[GAGAL] Soloist sudah tidak berjalan");
                std::process::exit(1);
            })
        });
        let (rss, ticks) = player.map_or((0.0, 0.0), |p| (p.rss, p.ticks));
        let (time, ui_before, player_before) = last.replace((Instant::now(), ui.ticks, ticks));
        let span = time.elapsed().as_secs_f64();
        println!(
            "{},{:.1},{:.1},{:.2},{rss:.1},{:.2},{:.1}",
            begin.elapsed().as_secs(),
            ui.rss,
            ui.pss,
            (ui.ticks - ui_before) / span,
            // Sampel pertama belum punya pembanding untuk Soloist.
            if player_before > 0.0 {
                (ticks - player_before) / span
            } else {
                0.0
            },
            ui.rss + rss
        );
        if begin.elapsed().as_secs() >= seconds {
            let _ = slint::quit_event_loop();
        }
    });

    // UJI_GAMBAR=berkas.ppm menyimpan gambar jendela untuk memeriksa tampilan.
    let snapshot = Timer::default();
    if let Some(path) = env::var_os("UJI_GAMBAR") {
        let weak = window.as_weak();
        snapshot.start(TimerMode::SingleShot, Duration::from_secs(2), move || {
            let image = weak
                .unwrap()
                .window()
                .take_snapshot()
                .expect("gagal mengambil gambar");
            let mut data = format!("P6 {} {} 255\n", image.width(), image.height()).into_bytes();
            data.extend(image.as_slice().iter().flat_map(|p| [p.r, p.g, p.b]));
            fs::write(&path, data).expect("gagal menyimpan gambar");
        });
    }
    window.run()?;
    eprintln!("[INFO] {} sampul dimuat", loaded.get());
    Ok(())
}
