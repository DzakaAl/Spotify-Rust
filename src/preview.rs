//! Alat bantu memeriksa tampilan dengan data tiruan; hanya aktif saat uji.
//!
//! - `UJI_UKURAN=800x600`: ukuran jendela.
//! - `UJI_TAMPILAN=playlist`: halaman yang dibuka setelah 2,5 detik.
//! - `UJI_GAMBAR=berkas.ppm`: menyimpan gambar jendela setelah `UJI_TUNGGU` detik (4).
use crate::{app::App, secrets, ui};
use slint::{ComponentHandle, LogicalSize, Timer, TimerMode};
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
    let navigation = window.global::<ui::Navigation>();
    match view {
        "playlist" => {
            window.global::<ui::Library>().set_selected(2);
            navigation.set_view(ui::View::Playlist);
            app.on_selection();
            app.play_list();
        }
        "profil" => {
            navigation.set_view(ui::View::Profile);
            app.on_selection();
        }
        "cari" => drop(app.search("contoh")),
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
        "pengaturan" => navigation.set_view(ui::View::Settings),
        "antrean" => navigation.invoke_toggle(ui::Panel::Queue),
        "menu" | "pilih" | "buat" => {
            let overlay = window.global::<ui::Overlay>();
            let track = window.global::<ui::Player>().get_current();
            overlay.invoke_open_menu(track, 500.0, 300.0);
            match view {
                "pilih" => overlay.set_kind(ui::OverlayKind::Picker),
                "buat" => overlay.set_kind(ui::OverlayKind::Create),
                _ => {}
            }
        }
        "panel" => navigation.set_overlay(true),
        _ => {}
    }
}

fn save(window: &ui::App, path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let image = window.window().take_snapshot()?;
    let mut data = format!("P6 {} {} 255\n", image.width(), image.height()).into_bytes();
    data.extend(image.as_slice().iter().flat_map(|p| [p.r, p.g, p.b]));
    Ok(fs::write(path, data)?)
}
