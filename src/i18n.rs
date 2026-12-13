//! Bahasa aplikasi. Teks sumbernya bahasa Indonesia; terjemahan UI dan Rust memakai
//! berkas `.po` yang sama di folder `translations/`.
use std::{
    collections::HashMap,
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
};

macro_rules! languages {
    ($($code:literal => $name:literal),* $(,)?) => {
        /// Kode, nama, dan isi berkas terjemahan. Yang pertama adalah bahasa sumber.
        const LANGUAGES: &[(&str, &str, &str)] = &[
            ("id", "Bahasa Indonesia", ""),
            $(($code, $name, include_str!(concat!("../translations/", $code, "/LC_MESSAGES/spotify-rust.po")))),*
        ];
    };
}

languages! {
    "en" => "English",
    "ms" => "Bahasa Melayu",
    "es" => "Español",
    "ja" => "日本語",
}

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static CATALOGS: LazyLock<Vec<HashMap<String, String>>> =
    LazyLock::new(|| LANGUAGES.iter().map(|(_, _, file)| parse(file)).collect());

pub fn names() -> impl Iterator<Item = &'static str> {
    LANGUAGES.iter().map(|(_, name, _)| *name)
}

pub fn code(index: usize) -> &'static str {
    LANGUAGES.get(index).map_or("id", |(code, _, _)| code)
}

/// Bahasa tersimpan, atau bahasa sistem; selain yang tersedia memakai bahasa Inggris.
pub fn find(saved: Option<&str>) -> usize {
    let wanted = saved.map(str::to_owned).or_else(sys_locale::get_locale).unwrap_or_default();
    let position = |code: &str| LANGUAGES.iter().position(|(known, _, _)| *known == code);
    position(wanted.get(..2).unwrap_or_default()).or_else(|| position("en")).unwrap_or(0)
}

/// Mengganti bahasa UI dan teks dari Rust.
pub fn select(index: usize) {
    CURRENT.store(index, Ordering::Relaxed);
    // Teks sumber dipakai langsung, jadi bahasa Indonesia tidak punya berkas terjemahan.
    let code = if index == 0 { "" } else { code(index) };
    if let Err(error) = slint::select_bundled_translation(code) {
        eprintln!("Bahasa tidak bisa diganti: {error}");
    }
}

pub fn tr(text: &str) -> String {
    let catalog = CATALOGS.get(CURRENT.load(Ordering::Relaxed));
    catalog.and_then(|texts| texts.get(text)).cloned().unwrap_or_else(|| text.to_owned())
}

/// Menandai teks yang baru diterjemahkan nanti, supaya ditemukan scripts/translations.py.
pub const fn msg(text: &str) -> &str {
    text
}

/// Menerjemahkan lalu mengganti `{}` pertama.
pub fn tr_with(text: &str, value: impl std::fmt::Display) -> String {
    tr(text).replacen("{}", &value.to_string(), 1)
}

/// Pembaca `.po` sederhana: satu `msgid` dan satu `msgstr` per entri, boleh beberapa baris.
fn parse(file: &str) -> HashMap<String, String> {
    let mut texts = HashMap::new();
    let (mut id, mut text, mut in_text) = (String::new(), String::new(), false);
    for line in file.lines().map(str::trim).chain(["msgid \"\""]) {
        let part = if let Some(rest) = line.strip_prefix("msgid ") {
            if !id.is_empty() && !text.is_empty() {
                texts.insert(std::mem::take(&mut id), std::mem::take(&mut text));
            }
            id.clear();
            text.clear();
            in_text = false;
            rest
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            in_text = true;
            rest
        } else {
            line
        };
        if let Some(part) = part.strip_prefix('"').and_then(|part| part.strip_suffix('"')) {
            let part = part.replace("\\n", "\n").replace("\\\"", "\"");
            if in_text { text.push_str(&part) } else { id.push_str(&part) }
        }
    }
    texts
}
