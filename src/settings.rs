//! Pengaturan pengguna, disimpan saat aplikasi ditutup.
use crate::{
    i18n, soloist,
    ui::{App, Settings, Stats, Theme, Updater},
};
use serde_json::{Value, json};
use slint::{Color, ComponentHandle};
use std::{fs, io, path::PathBuf};

const CACHE_MB: [u32; 3] = [200, 500, 1000];

fn path() -> PathBuf {
    soloist::data_dir().join("settings.json")
}

/// Memasang pengaturan tersimpan ke jendela; hasilnya opsi untuk Soloist.
pub fn load(window: &App) -> soloist::Options {
    let text = fs::read_to_string(path()).unwrap_or_default();
    let saved: Value = serde_json::from_str(&text).unwrap_or_default();
    let (theme, settings) = (window.global::<Theme>(), window.global::<Settings>());
    let names: Vec<slint::SharedString> = i18n::names().map(Into::into).collect();
    settings.set_languages(slint::ModelRc::new(slint::VecModel::from(names)));
    let language = i18n::find(saved["language"].as_str());
    settings.set_language(language as i32);
    i18n::select(language);
    if let Some(accent) = saved["accent"].as_u64().and_then(|color| u32::try_from(color).ok()) {
        theme.set_chosen(Color::from_argb_encoded(accent | 0xff00_0000));
    }
    theme.set_follow_cover(saved["follow_cover"] != false);
    window.global::<Stats>().set_recording(saved["record_stats"] != false);
    let updater = window.global::<Updater>();
    updater.set_automatic(saved["check_updates"] != false);
    updater.set_skipped(saved["skipped_update"].as_str().unwrap_or_default().into());
    theme.set_compact(saved["compact"] == true);
    settings.set_library_collapsed(saved["library_collapsed"] == true);
    settings.set_close_to_tray(saved["close_to_tray"] != false);
    if let Some(volume) = saved["start_volume"].as_f64() {
        settings.set_start_volume(volume.clamp(0.0, 1.0) as f32);
    }
    let cache = saved["cache_limit"].as_u64().unwrap_or(0).min(CACHE_MB.len() as u64 - 1);
    settings.set_cache_limit(cache as i32);
    soloist::Options {
        volume: (settings.get_start_volume() * 100.0).round() as u32,
        cache_mb: CACHE_MB[cache as usize],
    }
}

/// Pilihan yang bukan bagian dari UI.
pub fn skip_connect() -> bool {
    let text = fs::read_to_string(path()).unwrap_or_default();
    serde_json::from_str::<Value>(&text).is_ok_and(|saved| saved["skip_connect"] == true)
}

pub fn save(window: &App, skip_connect: bool) -> io::Result<()> {
    let (theme, settings) = (window.global::<Theme>(), window.global::<Settings>());
    let saved = json!({
        "check_updates": window.global::<Updater>().get_automatic(),
        "skipped_update": window.global::<Updater>().get_skipped().as_str(),
        "follow_cover": theme.get_follow_cover(),
        "record_stats": window.global::<Stats>().get_recording(),
        "accent": theme.get_chosen().as_argb_encoded(),
        "compact": theme.get_compact(),
        "library_collapsed": settings.get_library_collapsed(),
        "close_to_tray": settings.get_close_to_tray(),
        "start_volume": settings.get_start_volume(),
        "language": i18n::code(settings.get_language() as usize),
        "skip_connect": skip_connect,
        "cache_limit": settings.get_cache_limit(),
    });
    fs::create_dir_all(soloist::data_dir())?;
    fs::write(path(), saved.to_string())
}
