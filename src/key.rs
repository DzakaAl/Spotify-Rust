//! Kunci API Soloist di penyimpanan kunci sistem.
use keyring::{Entry, Error};

fn entry() -> Result<Entry, Error> {
    Entry::new("spotify-rust", "soloist-api-key")
}

/// Uji dengan folder data sendiri tidak boleh menyentuh kunci asli; kuncinya dari UJI_KUNCI.
fn testing() -> bool {
    cfg!(debug_assertions) && std::env::var_os("SPOTIFY_RUST_DATA").is_some()
}

pub fn load() -> Option<String> {
    if testing() {
        return std::env::var("UJI_KUNCI").ok();
    }
    match entry().and_then(|entry| entry.get_password()) {
        Ok(key) => Some(key),
        Err(Error::NoEntry) => None,
        Err(error) => {
            eprintln!("Penyimpanan kunci tidak bisa dibaca: {error}");
            None
        }
    }
}

pub fn save(key: &str) -> Result<(), Error> {
    if testing() {
        Ok(())
    } else {
        entry()?.set_password(key)
    }
}

pub fn delete() -> Result<(), Error> {
    if testing() {
        return Ok(());
    }
    match entry()?.delete_credential() {
        Err(Error::NoEntry) => Ok(()),
        result => result,
    }
}
