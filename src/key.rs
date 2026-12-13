//! Rahasia di penyimpanan kunci sistem.
use keyring::{Entry, Error};

#[derive(Clone, Copy)]
pub enum Secret {
    /// Kunci API Soloist.
    Soloist,
    /// Client ID dan refresh token Web API.
    Login,
}

impl Secret {
    fn entry(self) -> Result<Entry, Error> {
        let name = match self {
            Self::Soloist => "soloist-api-key",
            Self::Login => "web-api-login",
        };
        Entry::new("spotify-rust", name)
    }

    pub fn load(self) -> Option<String> {
        if testing() {
            let name = match self {
                Self::Soloist => "UJI_KUNCI",
                Self::Login => "UJI_LOGIN",
            };
            return std::env::var(name).ok();
        }
        match self.entry().and_then(|entry| entry.get_password()) {
            Ok(secret) => Some(secret),
            Err(Error::NoEntry) => None,
            Err(error) => {
                eprintln!("Penyimpanan kunci tidak bisa dibaca: {error}");
                None
            }
        }
    }

    pub fn save(self, secret: &str) -> Result<(), Error> {
        if testing() {
            Ok(())
        } else {
            self.entry()?.set_password(secret)
        }
    }

    pub fn delete(self) -> Result<(), Error> {
        if testing() {
            return Ok(());
        }
        match self.entry()?.delete_credential() {
            Err(Error::NoEntry) => Ok(()),
            result => result,
        }
    }
}

/// Uji dengan folder data sendiri tidak boleh menyentuh kunci asli; isinya dari UJI_*.
pub fn testing() -> bool {
    cfg!(debug_assertions) && std::env::var_os("SPOTIFY_RUST_DATA").is_some()
}
