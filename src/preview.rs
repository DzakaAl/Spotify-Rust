//! Alat bantu memeriksa tampilan dengan data tiruan; hanya aktif saat uji.
//!
//! - `UJI_UKURAN=800x600`: ukuran jendela.
//! - `UJI_TAMPILAN=playlist`: halaman yang dibuka setelah 2,5 detik.
//! - `UJI_GAMBAR=berkas.ppm`: menyimpan gambar jendela setelah `UJI_TUNGGU` detik (4).
use crate::{app::App, browse::Place, i18n, secrets, ui};
use slint::{ComponentHandle, LogicalSize, Model, Timer, TimerMode};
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
            if let Err(error) =
                weak.upgrade().ok_or("jendela tertutup".into()).and_then(|w| save(&w, &path))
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
        "panel" => window.global::<ui::Navigation>().set_overlay(true),
        _ => {}
    }
}

fn save(window: &ui::App, path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let image = window.window().take_snapshot()?;
    let mut data = format!("P6 {} {} 255\n", image.width(), image.height()).into_bytes();
    data.extend(image.as_slice().iter().flat_map(|p| [p.r, p.g, p.b]));
    Ok(fs::write(path, data)?)
}
