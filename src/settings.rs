//! Pengaturan pengguna, disimpan saat aplikasi ditutup.
use crate::{
    i18n, soloist,
    stage::clock::Tempos,
    ui::{App, Lyrics, Settings, Stats, Theme, Updater},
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
    let lyrics = window.global::<Lyrics>();
    lyrics.set_enabled(saved["lyrics"] == true);
    lyrics.set_plus(saved["lyrics_plus"] == true);
    lyrics.set_theme(
        saved["lyrics_theme"].as_i64().filter(|theme| (0..5).contains(theme)).unwrap_or(0) as i32,
    );
    lyrics.set_story(saved["lyrics_story"] == true);
    lyrics.set_layout(layout(&saved));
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

/// Tata letak panggung; yang tidak ada atau tidak sah berarti satu layar.
fn layout(saved: &Value) -> i32 {
    saved["lyrics_layout"].as_i64().filter(|layout| (0..3).contains(layout)).unwrap_or(0) as i32
}

/// Tempo ketukan per lagu.
pub fn tempos() -> Tempos {
    let text = fs::read_to_string(path()).unwrap_or_default();
    let saved: Value = serde_json::from_str(&text).unwrap_or_default();
    Tempos::load(&saved["lyrics_tempo"])
}

pub fn save(window: &App, skip_connect: bool, tempos: &Tempos) -> io::Result<()> {
    let (theme, settings) = (window.global::<Theme>(), window.global::<Settings>());
    let saved = json!({
        "check_updates": window.global::<Updater>().get_automatic(),
        "skipped_update": window.global::<Updater>().get_skipped().as_str(),
        "follow_cover": theme.get_follow_cover(),
        "record_stats": window.global::<Stats>().get_recording(),
        "lyrics": window.global::<Lyrics>().get_enabled(),
        "lyrics_plus": window.global::<Lyrics>().get_plus(),
        "lyrics_theme": window.global::<Lyrics>().get_theme(),
        "lyrics_story": window.global::<Lyrics>().get_story(),
        "lyrics_layout": window.global::<Lyrics>().get_layout(),
        "lyrics_tempo": tempos.save(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tata_letak_lama_atau_rusak_menjadi_satu_layar() {
        for text in [
            "{}",
            "{\"lyrics_layout\":\"2\"}",
            "{\"lyrics_layout\":7}",
            "{\"lyrics_layout\":-1}",
            "[]",
        ] {
            assert_eq!(layout(&serde_json::from_str(text).unwrap()), 0, "{text}");
        }
        assert_eq!(layout(&json!({"lyrics_layout": 2})), 2);
    }
}
