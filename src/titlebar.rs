//! Bilah judul yang mengikuti sistem.
//!
//! - GNOME dan turunannya: digambar aplikasi, dengan susunan dan gambar tombol dari temanya.
//! - macOS: tombol bawaan di atas bilah aplikasi.
//! - Windows dan desktop Linux lain: bilah judul bawaan sistem.
use crate::ui;
use slint::{
    ComponentHandle,
    platform::WindowEvent,
    winit_030::{
        WinitWindowAccessor,
        winit::window::{Theme, WindowAttributes},
    },
};

/// Diterapkan sebelum jendela dibuat.
pub fn window_attributes(attributes: WindowAttributes) -> WindowAttributes {
    let attributes = attributes.with_theme(Some(Theme::Dark));
    #[cfg(target_os = "macos")]
    let attributes = {
        use slint::winit_030::winit::platform::macos::WindowAttributesExtMacOS;
        attributes
            .with_titlebar_transparent(true)
            .with_title_hidden(true)
            .with_fullsize_content_view(true)
    };
    #[cfg(windows)]
    let attributes = {
        use slint::winit_030::winit::platform::windows::{Color, WindowAttributesExtWindows};
        // Bilah judul Windows 11 menyatu dengan latar aplikasi.
        attributes.with_title_background_color(Some(Color::from_rgb(0, 0, 0)))
    };
    attributes
}

pub fn setup(window: &ui::App) {
    let shell = window.global::<ui::Shell>();
    if cfg!(target_os = "macos") {
        shell.set_native_inset(72.0);
    }
    #[cfg(target_os = "linux")]
    if let Some([left, right]) = gnome::buttons() {
        shell.set_custom_frame(true);
        shell.set_left_buttons(slint::ModelRc::new(slint::VecModel::from(left)));
        shell.set_right_buttons(slint::ModelRc::new(slint::VecModel::from(right)));
    }
    let weak = window.as_weak();
    shell.on_window_action(move |action| {
        let Some(window) = weak.upgrade() else { return };
        let window = window.window();
        match action {
            // Langsung ke winit: Wayland tidak memberi tahu saat jendela dipulihkan, jadi Slint
            // mengira jendelanya masih kecil dan mengabaikan permintaan berikutnya.
            ui::WindowAction::Minimize => {
                window.with_winit_window(|window| window.set_minimized(true));
            }
            ui::WindowAction::Maximize => window.set_maximized(!window.is_maximized()),
            ui::WindowAction::Close => window.dispatch_event(WindowEvent::CloseRequested),
        }
    });
}

#[cfg(target_os = "linux")]
pub use gnome::setting as desktop_setting;

#[cfg(target_os = "linux")]
mod gnome {
    use crate::ui::{WindowAction, WindowButton};
    use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
    use std::{
        env,
        path::{Path, PathBuf},
        process::Command,
    };

    /// Tombol kiri dan kanan; `None` jika desktopnya menggambar bilah judul sendiri.
    pub fn buttons() -> Option<[Vec<WindowButton>; 2]> {
        let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let ours = ["GNOME", "Unity", "Budgie", "Pantheon"];
        if !desktop.split(':').any(|name| ours.contains(&name)) {
            return None;
        }
        let layout = setting("org.gnome.desktop.wm.preferences", "button-layout");
        let layout = layout.unwrap_or_else(|| "appmenu:close".into());
        let theme = setting("org.gnome.desktop.interface", "gtk-theme");
        let assets = theme.and_then(|name| theme_assets(&name));
        Some(parse_layout(&layout).map(|actions| {
            let button = |action| button(action, assets.as_deref());
            actions.into_iter().map(button).collect()
        }))
    }

    pub fn setting(schema: &str, key: &str) -> Option<String> {
        let output = Command::new("gsettings").args(["get", schema, key]).output().ok()?;
        let value = String::from_utf8(output.stdout).ok()?;
        let value = value.trim().trim_matches('\'');
        (output.status.success() && !value.is_empty()).then(|| value.to_owned())
    }

    /// Format GNOME: "kiri:kanan", misalnya ":minimize,maximize,close".
    fn parse_layout(layout: &str) -> [Vec<WindowAction>; 2] {
        let (left, right) = layout.split_once(':').unwrap_or(("", layout));
        [left, right].map(|side| {
            let actions = side.split(',').filter_map(|name| match name.trim() {
                "minimize" => Some(WindowAction::Minimize),
                "maximize" => Some(WindowAction::Maximize),
                "close" => Some(WindowAction::Close),
                _ => None,
            });
            actions.collect()
        })
    }

    /// Folder gambar tombol milik tema, jika temanya memakai gambar.
    fn theme_assets(name: &str) -> Option<PathBuf> {
        let roots = [
            dirs::home_dir().map(|home| home.join(".themes")),
            dirs::data_local_dir().map(|data| data.join("themes")),
            Some(PathBuf::from("/usr/share/themes")),
        ];
        let folders = [
            "gtk-4.0/windows-assets",
            "gtk-4.0/assets",
            "gtk-3.0/windows-assets",
            "gtk-3.0/assets",
        ];
        let found = roots.into_iter().flatten().flat_map(|root| {
            let theme = root.join(name);
            folders.map(|folder| theme.join(folder))
        });
        found.into_iter().find(|folder| {
            let names = ["close", "minimize", "maximize"];
            names.iter().all(|name| load(folder, name, "").is_some())
        })
    }

    fn button(action: WindowAction, assets: Option<&Path>) -> WindowButton {
        let name = match action {
            WindowAction::Minimize => "minimize",
            WindowAction::Maximize => "maximize",
            WindowAction::Close => "close",
        };
        let icon = assets.and_then(|folder| load(folder, name, "")).unwrap_or_default();
        let variant = |state| {
            assets.and_then(|folder| load(folder, name, state)).unwrap_or_else(|| icon.clone())
        };
        WindowButton { action, hover: variant("-hover"), pressed: variant("-active"), icon }
    }

    fn load(folder: &Path, name: &str, state: &str) -> Option<Image> {
        let file = format!("titlebutton-{name}{state}");
        let names = [
            format!("{file}-dark@2.png"),
            format!("{file}@2.png"),
            format!("{file}-dark.png"),
            format!("{file}.png"),
        ];
        let path = names.iter().map(|name| folder.join(name)).find(|path| path.is_file())?;
        let image = image::open(path).ok()?.into_rgba8();
        let (width, height) = image.dimensions();
        let pixels =
            SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(image.as_raw(), width, height);
        Some(Image::from_rgba8(pixels))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn membaca_susunan_tombol() {
            use WindowAction::*;
            assert_eq!(
                parse_layout(":minimize,maximize,close"),
                [vec![], vec![Minimize, Maximize, Close]]
            );
            assert_eq!(parse_layout("close,minimize:appmenu"), [vec![Close, Minimize], vec![]]);
            assert_eq!(parse_layout("appmenu:close"), [vec![], vec![Close]]);
        }
    }
}
