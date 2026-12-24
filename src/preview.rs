//! Alat bantu memeriksa tampilan dengan data tiruan; hanya aktif saat uji.
//!
//! - `UJI_UKURAN=800x600`: ukuran jendela.
//! - `UJI_TAMPILAN=playlist`: halaman yang dibuka setelah 2,5 detik.
//! - `UJI_KURSOR=200,250`: menggoyang kursor di titik itu, lalu melaporkan apakah tampilannya berkedip.
//! - `UJI_GAMBAR=berkas.ppm`: menyimpan gambar jendela setelah `UJI_TUNGGU` detik (4).
use crate::{app::App, browse::Place, i18n, player::Song, secrets, stats, ui};
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize, Model, Timer, TimerMode, platform::WindowEvent,
};
use std::{env, fs, rc::Rc, time::Duration};

/// Timer yang dikembalikan harus disimpan selama jendela terbuka.
pub fn start(window: &ui::App, app: &Rc<App>) -> [Timer; 2] {
    let timers = [Timer::default(), Timer::default()];
    if !secrets::testing() {
        return timers;
    }
    if let Some((width, height)) = env::var("UJI_UKURAN").ok().as_deref().and_then(parse_size) {
        window.window().set_size(LogicalSize::new(width, height));
    }
    if let Ok(code) = env::var("UJI_BAHASA")
        && !code.is_empty()
    {
        i18n::select(i18n::find(Some(&code)));
    }
    if let Ok(view) = env::var("UJI_TAMPILAN") {
        let app = app.clone();
        timers[0].start(TimerMode::SingleShot, Duration::from_millis(2500), move || {
            open_view(&app, &view);
        });
    }
    if let Ok(path) = env::var("UJI_GAMBAR") {
        let wait = env::var("UJI_TUNGGU").ok().and_then(|text| text.parse().ok()).unwrap_or(4);
        let weak = window.as_weak();
        timers[1].start(TimerMode::SingleShot, Duration::from_secs(wait), move || {
            if let (Some(window), Some((x, y))) = (weak.upgrade(), cursor()) {
                match flickers(&window, x, y) {
                    Ok(true) => eprintln!("Kursor di {x},{y}: berkedip"),
                    Ok(false) => eprintln!("Kursor di {x},{y}: stabil"),
                    Err(error) => eprintln!("Kursor gagal diuji: {error}"),
                }
            }
            if let Some(window) = weak.upgrade() {
                eprintln!("Jendela terlihat: {}", window.window().is_visible());
            }
            if let Err(error) = weak
                .upgrade()
                .ok_or("jendela tertutup".into())
                .and_then(|w| save(w.window(), &path))
            {
                eprintln!("Gambar jendela gagal disimpan: {error}");
            }
        });
    }
    timers
}

fn parse_size(text: &str) -> Option<(f32, f32)> {
    let (width, height) = text.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

fn cursor() -> Option<(f32, f32)> {
    let text = env::var("UJI_KURSOR").ok()?;
    let (x, y) = text.split_once(',')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

/// Gerakan sekecil satu piksel tidak boleh mengubah tampilan.
fn flickers(window: &ui::App, x: f32, y: f32) -> Result<bool, slint::PlatformError> {
    let mut shots = Vec::new();
    for step in 0..6 {
        let position = LogicalPosition::new(x + (step % 2) as f32, y);
        window.window().dispatch_event(WindowEvent::PointerMoved { position });
        slint::platform::update_timers_and_animations();
        shots.push(window.window().take_snapshot()?);
    }
    // Gerakan pertama memang memunculkan sorotan.
    Ok(shots[1..].windows(2).any(|pair| pair[0].as_bytes() != pair[1].as_bytes()))
}

fn open_view(app: &App, view: &str) {
    let Some(window) = app.window.upgrade() else { return };
    let overlay = window.global::<ui::Overlay>();
    let playlist = |row| app.library.songs.borrow().get(row).cloned().unwrap_or_default();
    match view {
        "playlist" | "menu" | "urutan" => {
            app.open(Place::List(playlist(1)));
            let row = match view {
                "playlist" => return,
                "urutan" => return overlay.invoke_open_at(ui::OverlayKind::SortMenu, 500.0, 300.0),
                _ => 2,
            };
            let app = app.window.clone();
            Timer::single_shot(Duration::from_millis(700), move || {
                let Some(window) = app.upgrade() else { return };
                let library = window.global::<ui::Library>();
                let track = library.get_tracks().row_data(3).unwrap_or_default();
                window.global::<ui::Overlay>().invoke_open_menu(track, row, 500.0, 300.0);
            });
        }
        "suka" => app.open(Place::List(playlist(0))),
        "playlist-lain" => app.open(Place::List(playlist(2))),
        "album" => app.open_item("spotify:album:0000000000000000000003", "Album 3"),
        "artis" => app.open_item("spotify:artist:0000000000000000000003", "Artis 3"),
        "profil" => app.open(Place::Profile),
        "profil-playlist" => {
            app.open(Place::Profile);
            overlay.set_kind(ui::OverlayKind::ProfilePlaylists);
        }
        "cari" => drop(app.search("contoh")),
        "cari-lagu" => {
            app.search("contoh");
            window.global::<ui::Library>().set_tab(ui::SearchTab::Tracks);
        }
        "pengaturan" => app.open(Place::Settings),
        "pilih" | "buat" | "edit" | "hapus" => {
            overlay.set_track(crate::songs::track(&playlist(1), 64));
            overlay.set_kind(match view {
                "pilih" => ui::OverlayKind::Picker,
                "buat" => ui::OverlayKind::Create,
                "edit" => ui::OverlayKind::Edit,
                _ => ui::OverlayKind::Delete,
            });
        }
        "tutup" => window.window().dispatch_event(WindowEvent::CloseRequested),
        // Dua kali: di Wayland aplikasi tidak tahu jendelanya sudah dipulihkan. Periksa dengan
        // WAYLAND_DEBUG=1; `set_minimized` harus terkirim dua kali.
        "kecilkan" => {
            let shell = window.global::<ui::Shell>();
            shell.invoke_window_action(ui::WindowAction::Minimize);
            let app = app.window.clone();
            Timer::single_shot(Duration::from_millis(700), move || {
                if let Some(window) = app.upgrade() {
                    let shell = window.global::<ui::Shell>();
                    shell.invoke_window_action(ui::WindowAction::Minimize);
                }
            });
        }
        "mini" => app.set_mini(true),
        "penuh-lagi" => {
            app.set_mini(true);
            let app = app.window.clone();
            Timer::single_shot(Duration::from_millis(700), move || {
                if let Some(window) = app.upgrade() {
                    window.global::<ui::Shell>().invoke_set_mini(false);
                }
            });
        }
        "statistik" => {
            fake_history();
            app.open(Place::Stats);
        }
        "statistik-kosong" => app.open(Place::Stats),
        "timer" => {
            app.set_sleep(30);
            overlay.invoke_open_at(ui::OverlayKind::SleepMenu, 900.0, 10_000.0);
        }
        "pembaruan" | "pembaruan-unduh" | "pembaruan-gagal" | "pembaruan-pengaturan" => {
            let updater = window.global::<ui::Updater>();
            updater.set_supported(true);
            updater.set_version("9.1.0".into());
            let changes = "• Tray, mini player, dan pindah perangkat tanpa kehilangan posisi lagu\n• Sampul yang gagal dimuat dicoba lagi";
            updater.set_changes(changes.into());
            updater.set_progress(0.4);
            updater.set_error(i18n::tr("Pemasangan dibatalkan").into());
            updater.set_state(match view {
                "pembaruan-unduh" => ui::UpdateState::Downloading,
                "pembaruan-gagal" => ui::UpdateState::Failed,
                _ => ui::UpdateState::Available,
            });
            if view == "pembaruan-pengaturan" {
                app.open(Place::Settings);
                window.global::<ui::Navigation>().set_scroll(0.0);
            } else {
                overlay.set_kind(ui::OverlayKind::Update);
            }
        }
        "timer-lagu" => {
            app.act(|player| player.seek(0.95));
            app.set_sleep(-1);
        }
        "warna" => {
            let theme = window.global::<ui::Theme>();
            theme.set_cover(slint::Color::from_rgb_u8(240, 140, 110));
            theme.set_has_cover(true);
            window.global::<ui::Player>().set_tint(slint::Color::from_rgb_u8(110, 45, 35));
        }
        "perangkat" => {
            app.find_devices();
            overlay.invoke_open_at(ui::OverlayKind::DeviceMenu, 900.0, 0.0);
        }
        "perangkat-lain" => {
            app.find_devices();
            let app = app.window.clone();
            Timer::single_shot(Duration::from_millis(500), move || {
                if let Some(window) = app.upgrade() {
                    window.global::<ui::Player>().invoke_transfer("hp".into());
                }
            });
        }
        "hubungkan" => app.open_connect(),
        "unduh" => {
            let setup = window.global::<ui::Setup>();
            setup.set_progress(0.4);
            setup.set_step(ui::SetupStep::Downloading);
        }
        "gagal-unduh" => {
            let setup = window.global::<ui::Setup>();
            setup.set_detail("unduhan terputus".into());
            setup.set_program_path("/contoh/bin/soloist".into());
            setup.set_step(ui::SetupStep::Missing);
        }
        "keluar" => window.global::<ui::Overlay>().set_kind(ui::OverlayKind::LogOut),
        "antrean" => window.global::<ui::Navigation>().invoke_toggle(ui::Panel::Queue),
        "lirik" | "lirik-biasa" | "lirik-tidak-ada" | "lirik-gagal" | "lirik-instrumental"
        | "lirik-plus" => {
            window.global::<ui::Lyrics>().set_enabled(true);
            window.global::<ui::Navigation>().invoke_toggle(ui::Panel::Lyrics);
            let track = match view {
                "lirik" => return,
                "lirik-biasa" => 2,
                "lirik-tidak-ada" => 3,
                "lirik-gagal" => 4,
                "lirik-plus" => {
                    window.global::<ui::Lyrics>().set_plus(true);
                    7
                }
                _ => 5,
            };
            app.act(|player| player.play(&format!("spotify:track:{track:022}")));
        }
        "lirik-menu" => {
            let lyrics = window.global::<ui::Lyrics>();
            lyrics.set_enabled(true);
            window.global::<ui::Navigation>().invoke_toggle(ui::Panel::Lyrics);
            lyrics.invoke_find_screens();
            overlay.invoke_open_at(ui::OverlayKind::LyricsMenu, 700.0, 100.0);
        }
        // UJI_PANGGUNG_UKURAN=960x540 memakai jendela biasa di proses panggung.
        "lirik-penuh" => {
            let lyrics = window.global::<ui::Lyrics>();
            lyrics.set_enabled(true);
            let number = |name| env::var(name).ok().and_then(|text| text.parse().ok());
            lyrics.set_theme(number("UJI_TEMA").unwrap_or(0));
            lyrics.set_story(number("UJI_STORY") == Some(1));
            if let Some(layout) = number("UJI_TATA") {
                lyrics.set_layout(layout);
            }
            app.expand_lyrics(number("UJI_NOMOR").unwrap_or(-1));
        }
        "lirik-pengaturan" => {
            app.open(Place::Settings);
            window.global::<ui::Lyrics>().set_enabled(true);
            let position = LogicalPosition::new(400.0, 300.0);
            let scroll = WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: -5000.0 };
            window.window().dispatch_event(scroll);
        }
        "panel" => window.global::<ui::Navigation>().set_overlay(true),
        _ => {}
    }
}

fn fake_history() {
    let now = crate::app::now_ms() / 1000;
    for i in 0..160u64 {
        let n = i * i % 23;
        let song = Song {
            uri: format!("spotify:track:{n:022}"),
            title: format!("Lagu nomor {n}"),
            artist: format!("Artis {}", n % 9),
            artist_uri: format!("spotify:artist:{:022}", n % 9),
            ..Song::default()
        };
        let at = now - (i % 6) * 86_400 - (i * i % 11) * 3600;
        if let Err(error) = stats::append(&stats::Play { at, ms: 180_000 + n * 4000, song }) {
            eprintln!("Riwayat tiruan gagal dibuat: {error}");
        }
    }
}

fn save(window: &slint::Window, path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let image = window.take_snapshot()?;
    let mut data = format!("P6 {} {} 255\n", image.width(), image.height()).into_bytes();
    data.extend(image.as_slice().iter().flat_map(|p| [p.r, p.g, p.b]));
    Ok(fs::write(path, data)?)
}
