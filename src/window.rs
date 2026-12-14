//! Jendela utama: tray, mini player, serta menutup dan memunculkannya lagi.
use crate::{app::App, secrets, ui};
use slint::{
    CloseRequestResponse, ComponentHandle, LogicalSize, PhysicalSize, Timer,
    winit_030::WinitWindowAccessor,
};
use std::{rc::Rc, time::Duration};

const MINI: LogicalSize = LogicalSize::new(360.0, 136.0);
const FULL: LogicalSize = LogicalSize::new(1280.0, 800.0);
/// Batas ukuran baru harus sampai ke sistem dulu sebelum jendelanya diubah.
const RESIZE_WAIT: Duration = Duration::from_millis(120);

/// Ukuran jendela sebelum menjadi mini player.
#[derive(Clone, Copy)]
pub enum Full {
    Maximized,
    Size(PhysicalSize),
}

pub fn setup(window: &ui::App, app: &Rc<App>) {
    if tray_available() {
        match tray(app) {
            Ok(tray) => {
                *app.tray.borrow_mut() = Some(tray);
                window.global::<ui::Shell>().set_tray(true);
            }
            Err(error) => eprintln!("Ikon tray gagal dibuat: {error}"),
        }
    }
    let weak = window.as_weak();
    window.window().on_close_requested(move || {
        let stays = weak.upgrade().is_some_and(|window| {
            window.global::<ui::Shell>().get_tray()
                && window.global::<ui::Settings>().get_close_to_tray()
        });
        if !stays {
            quit();
        }
        CloseRequestResponse::HideWindow
    });
    let shell = window.global::<ui::Shell>();
    shell.on_quit(quit);
    shell.on_set_mini({
        let app = app.clone();
        move |mini| app.set_mini(mini)
    });
}

fn quit() {
    let _ = slint::quit_event_loop();
}

fn tray(app: &Rc<App>) -> Result<ui::Tray, slint::PlatformError> {
    let tray = ui::Tray::new()?;
    let call = |action: fn(&App)| {
        let app = app.clone();
        move || action(&app)
    };
    tray.on_toggle_play(call(App::toggle_play));
    tray.on_next(call(App::next));
    tray.on_previous(call(App::previous));
    tray.on_open(call(|app| {
        app.set_mini(false);
        app.show_window();
    }));
    tray.on_open_mini(call(|app| {
        app.show_window();
        app.set_mini(true);
    }));
    tray.on_toggle_window(call(App::toggle_window));
    tray.on_quit(quit);
    tray.show()?;
    Ok(tray)
}

/// Tanpa tempat untuk ikonnya, jendela yang disembunyikan tidak bisa dibuka lagi.
fn tray_available() -> bool {
    if secrets::testing() {
        return std::env::var_os("UJI_TRAY").is_some();
    }
    #[cfg(target_os = "linux")]
    return tray_host().unwrap_or(false);
    #[cfg(not(target_os = "linux"))]
    true
}

#[cfg(target_os = "linux")]
fn tray_host() -> zbus::Result<bool> {
    let watcher = "org.kde.StatusNotifierWatcher";
    let bus = zbus::blocking::Connection::session()?;
    let proxy = zbus::blocking::Proxy::new(&bus, watcher, "/StatusNotifierWatcher", watcher)?;
    proxy.get_property("IsStatusNotifierHostRegistered")
}

impl App {
    pub fn show_window(&self) {
        let Some(window) = self.window.upgrade() else { return };
        if let Err(error) = window.show() {
            eprintln!("Jendela gagal dibuka: {error}");
        }
        window.window().set_minimized(false);
        window.window().with_winit_window(|window| window.focus_window());
    }

    fn toggle_window(&self) {
        let Some(window) = self.window.upgrade() else { return };
        if window.window().is_visible() {
            let _ = window.hide();
        } else {
            self.show_window();
        }
    }

    pub fn set_mini(&self, mini: bool) {
        let Some(window) = self.window.upgrade() else { return };
        let shell = window.global::<ui::Shell>();
        if shell.get_mini() == mini {
            return;
        }
        shell.set_mini(mini);
        let weak = window.as_weak();
        let resize = move |change: Box<dyn Fn(&slint::Window)>| {
            Timer::single_shot(RESIZE_WAIT, move || {
                if let Some(window) = weak.upgrade() {
                    change(window.window());
                }
            });
        };
        if mini {
            let full = if window.window().is_maximized() {
                window.window().set_maximized(false);
                Full::Maximized
            } else {
                Full::Size(window.window().size())
            };
            self.full.set(Some(full));
            // Tombol bawaan macOS menempati baris sendiri di atas.
            let extra = if shell.get_native_inset() > 0.0 { 24.0 } else { 0.0 };
            resize(Box::new(move |window| {
                window.set_size(LogicalSize::new(MINI.width, MINI.height + extra));
            }));
        } else {
            let full = self.full.take();
            resize(Box::new(move |window| match full {
                Some(Full::Size(size)) => window.set_size(size),
                Some(Full::Maximized) => {
                    window.set_size(FULL);
                    window.set_maximized(true);
                }
                None => window.set_size(FULL),
            }));
        }
    }

    /// Menyamakan menu tray dengan pemutar.
    pub fn update_tray(&self) {
        let Some(tray) = &*self.tray.borrow() else { return };
        let player = self.player.borrow();
        let song = player.song.as_ref();
        let text = song.map(|song| format!("{} • {}", song.title, song.artist));
        tray.set_song(text.unwrap_or_default().into());
        tray.set_playing(player.playing);
        tray.set_can_next(player.actions.next);
        tray.set_can_previous(player.actions.previous);
    }
}
