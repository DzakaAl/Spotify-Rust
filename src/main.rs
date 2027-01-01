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
mod instance;
mod lyrics;
mod lyrics_screen;
mod player;
mod preview;
mod remote;
mod secrets;
mod settings;
mod sleep;
mod soloist;
mod songs;
mod stage;
mod stats;
mod titlebar;
mod update;
mod web;
mod window;

/// Dibuat dari folder `ui/` saat kompilasi.
mod ui {
    slint::include_modules!();
}

use app::{App, with_app};
use slint::{ComponentHandle, Timer, TimerMode};
use std::time::Duration;

/// Satu arena, dan memori besar (bekas mengolah sampul) langsung dikembalikan ke sistem;
/// lihat hasil ukur di rancangan. Harus dipanggil sebelum ada thread lain.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn limit_memory() {
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 1);
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Proses panggung tidak menyentuh apa pun milik aplikasi utama.
    let mut arguments = std::env::args().skip(1);
    match arguments.next().as_deref() {
        Some(stage::FLAG) => return stage::window::run(),
        #[cfg(debug_assertions)]
        Some("--panggung-potret") => return stage::portrait::run(arguments),
        _ => {}
    }
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    limit_memory();
    let open = || drop(slint::invoke_from_event_loop(|| with_app(App::show_window)));
    if !instance::claim(open) {
        return Ok(());
    }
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
    app.lyrics_screen.borrow_mut().tempos = settings::tempos();
    callbacks::connect(&window, &app);
    window::setup(&window, &app);
    app.start_updates(&window);
    covers::start(|key| with_app(|app| app.cover_loaded(key)));
    *app.soloist.borrow_mut() = Some(soloist::start(options, |event| {
        let _ = slint::invoke_from_event_loop(|| with_app(|app| app.on_event(event)));
    }));
    // Ctrl+C dan penghentian dari sistem tetap menutup Soloist dengan rapi.
    ctrlc::set_handler(|| {
        let _ = slint::quit_event_loop();
    })?;
    let progress = Timer::default();
    progress.start(TimerMode::Repeated, Duration::from_secs(1), || {
        with_app(|app| {
            app.tick();
            app.poll_remote();
            app.tick_sleep();
            app.tick_stats();
            app.tick_updates();
        });
    });
    let _preview = preview::start(&window, &app);

    window.show()?;
    // Tetap berjalan selama jendelanya disembunyikan ke tray.
    let result = slint::run_event_loop_until_quit();
    app.close_lyrics_screens();
    app.tray.take();
    app.finish_stats();
    let tempos = app.lyrics_screen.borrow().tempos.clone();
    if let Err(error) = settings::save(&window, app.skip_connect.get(), &tempos) {
        eprintln!("Pengaturan gagal disimpan: {error}");
    }
    let soloist = app.soloist.take();
    drop(soloist);
    if let Some(release) = app.relaunch.take() {
        instance::release();
        update::relaunch(&release)?;
    }
    Ok(result?)
}
