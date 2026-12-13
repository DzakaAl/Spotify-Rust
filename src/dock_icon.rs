//! Ikon aplikasi di Linux yang mengikuti gaya tema.
//!
//! Paketnya memasang lingkaran hijau. Di tema yang meniru macOS, aplikasi memasang
//! versi kotak membulat di folder pengguna, yang didahulukan oleh desktop.
use crate::titlebar::desktop_setting;
use std::{fs, io, path::Path, time::SystemTime};

const MACOS_ICON: &str = include_str!("../assets/icons/macos.svg");
/// Nama tema yang meniru macOS.
const MACOS_THEMES: [&str; 9] =
    ["mac", "whitesur", "tahoe", "sequoia", "sonoma", "ventura", "monterey", "bigsur", "cupertino"];

pub fn update() {
    let Some(data) = dirs::data_dir() else { return };
    let themes = ["icon-theme", "gtk-theme"]
        .iter()
        .filter_map(|key| desktop_setting("org.gnome.desktop.interface", key));
    let macos = themes.into_iter().any(|theme| looks_like_macos(&theme));
    let theme = data.join("icons/hicolor");
    let icon = theme.join("scalable/apps/spotify-rust.svg");
    let result = install(&icon, macos).and_then(|changed| {
        // Folder yang lebih baru daripada cache ikonnya membuat desktop membaca ulang.
        if changed { fs::File::open(&theme)?.set_modified(SystemTime::now()) } else { Ok(()) }
    });
    if let Err(error) = result {
        eprintln!("Ikon aplikasi tidak bisa disesuaikan: {error}");
    }
}

fn looks_like_macos(theme: &str) -> bool {
    let theme = theme.to_lowercase();
    MACOS_THEMES.iter().any(|name| theme.contains(name))
}

/// Hasilnya apakah ikonnya berubah.
fn install(icon: &Path, macos: bool) -> io::Result<bool> {
    // Ikon di tema gaya macOS lebih besar daripada kisi macOS asli: 87,5% dari kanvasnya.
    let wanted = MACOS_ICON.replacen("0 0 1024 1024", "41 41 942 942", 1);
    let current = fs::read_to_string(icon).ok();
    match (macos, current) {
        (true, Some(current)) if current == wanted => Ok(false),
        (true, _) => {
            fs::create_dir_all(icon.parent().unwrap_or(icon))?;
            fs::write(icon, wanted).map(|()| true)
        }
        (false, Some(_)) => fs::remove_file(icon).map(|()| true),
        (false, None) => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mengenali_tema_gaya_macos() {
        for theme in ["MacTahoe-dark", "WhiteSur-Dark-blue", "Mac-Big-Sur"] {
            assert!(looks_like_macos(theme));
        }
        for theme in ["Adwaita", "Yaru-dark", "Papirus"] {
            assert!(!looks_like_macos(theme));
        }
    }

    #[test]
    fn ikon_dipasang_dan_dilepas() {
        let folder = std::env::temp_dir().join(format!("uji-ikon-{}", std::process::id()));
        let icon = folder.join("apps/spotify-rust.svg");
        assert!(install(&icon, true).unwrap());
        assert!(!install(&icon, true).unwrap());
        assert!(fs::read_to_string(&icon).unwrap().contains("41 41 942 942"));
        assert!(install(&icon, false).unwrap());
        assert!(!icon.exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
