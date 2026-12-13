// Tanpa jendela konsol di Windows
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod browse;
mod callbacks;
mod covers;
#[cfg(target_os = "linux")]
mod dock_icon;
mod i18n;
mod installer;
mod player;
mod preview;
mod secrets;
mod settings;
mod soloist;
mod songs;
mod titlebar;
mod web;

/// Dibuat dari folder `ui/` saat kompilasi.
mod ui {
    slint::include_modules!();
}

use app::{App, with_app};
use slint::{ComponentHandle, Timer, TimerMode};
use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(titlebar::window_attributes)
        .select()?;
    slint::set_xdg_app_id("spotify-rust")?;
    let window = ui::App::new()?;
    titlebar::setup(&window);
    #[cfg(target_os = "linux")]
    if !secrets::testing() {
        dock_icon::update();
    }
    window.global::<ui::Shell>().set_version(env!("CARGO_PKG_VERSION").into());
    window.global::<ui::Account>().set_redirect_uri(web::REDIRECT_URI.into());

    let options = settings::load(&window);
    let app = App::start(&window);
    app.skip_connect.set(settings::skip_connect());
    callbacks::connect(&window, &app);
    covers::start(|key| with_app(|app| app.cover_loaded(key)));
    *app.soloist.borrow_mut() = Some(soloist::start(options, |event| {
        let _ = slint::invoke_from_event_loop(|| with_app(|app| app.on_event(event)));
    }));
    // Ctrl+C dan penghentian dari sistem tetap menutup Soloist dengan rapi.
    ctrlc::set_handler(|| {
        let _ = slint::quit_event_loop();
    })?;
    let progress = Timer::default();
    progress.start(TimerMode::Repeated, Duration::from_secs(1), || with_app(App::tick));
    let _preview = preview::start(&window, &app);

    let result = window.run();
    if let Err(error) = settings::save(&window, app.skip_connect.get()) {
        eprintln!("Pengaturan gagal disimpan: {error}");
    }
    let soloist = app.soloist.take();
    drop(soloist);
    Ok(result?)
}
