//! Login lewat browser (Authorization Code dengan PKCE).
use super::{Client, Error, Event, Request};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc::Receiver,
    thread::sleep,
    time::{Duration, Instant},
};
use url::Url;

use crate::i18n::{msg, tr, tr_with};

/// Didaftarkan pengguna di dashboard. Portnya sengaja yang jarang dipakai server development.
pub const REDIRECT_URI: &str = "http://127.0.0.1:27483/callback";
const PORT: u16 = 27483;
const SCOPES: &str = "playlist-read-private user-library-read user-library-modify user-top-read \
                      playlist-modify-private playlist-modify-public \
                      user-follow-read user-follow-modify \
                      user-read-playback-state user-modify-playback-state \
                      user-read-recently-played";
const LOGIN_LIMIT: Duration = Duration::from_secs(300);

fn random() -> Result<String, Error> {
    let mut bytes = [0u8; 48];
    getrandom::fill(&mut bytes).map_err(|error| Error::Other(error.to_string()))?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

pub fn valid_client_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Login lewat browser dengan PKCE; `None` jika dibatalkan.
pub fn login(
    id: &str,
    requests: &Receiver<Request>,
    on_event: &dyn Fn(Event),
) -> Result<Option<Client>, Error> {
    let other =
        |error: std::io::Error| Error::Other(tr_with("Login tidak bisa dimulai: {}", error));
    // Kalau portnya terpakai, port lain tetap diterima Spotify untuk login PKCE.
    let listener = TcpListener::bind(("127.0.0.1", PORT))
        .or_else(|_| TcpListener::bind("127.0.0.1:0"))
        .map_err(other)?;
    listener.set_nonblocking(true).map_err(other)?;
    let port = listener.local_addr().map_err(other)?.port();
    let redirect = REDIRECT_URI.replace(&PORT.to_string(), &port.to_string());
    let (verifier, state) = (random()?, random()?);
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let query = [
        ("client_id", id),
        ("response_type", "code"),
        ("redirect_uri", &redirect),
        ("state", &state),
        ("scope", SCOPES),
        ("code_challenge_method", "S256"),
        ("code_challenge", &challenge),
    ];
    let page = Url::parse_with_params("https://accounts.spotify.com/authorize", query)
        .map_err(|error| Error::Other(error.to_string()))?;
    on_event(Event::OpenBrowser(page.into()));

    let begin = Instant::now();
    let code = loop {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(result) = callback(stream, &state) {
                    break result?;
                }
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if begin.elapsed() > LOGIN_LIMIT {
                    return Err(Error::Other(tr("Waktu login habis. Coba lagi.")));
                }
                sleep(Duration::from_millis(100));
            }
            Err(error) => return Err(other(error)),
        }
        if let Ok(Request::CancelLogin | Request::Logout) = requests.try_recv() {
            return Ok(None);
        }
    };
    let mut client = Client::new(id, "");
    client.token(&[
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", &redirect),
        ("code_verifier", &verifier),
    ])?;
    Ok(Some(client))
}

/// Membaca balasan dari browser; `None` untuk permintaan yang bukan balasan login ini.
fn callback(mut stream: TcpStream, state: &str) -> Option<Result<String, Error>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut line = String::new();
    let mut reader = BufReader::new((&stream).take(8192));
    reader.read_line(&mut line).ok()?;
    let path = line.strip_prefix("GET ")?.split(' ').next()?;
    let url = Url::parse("http://127.0.0.1").ok()?.join(path).ok()?;
    let value = |name: &str| {
        url.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned())
    };
    let ours = url.path() == "/callback" && value("state").as_deref() == Some(state);
    let result = ours
        .then(|| value("code").ok_or_else(|| Error::Other(tr("Izin ditolak di halaman Spotify."))));
    let (status, message) = match &result {
        Some(Ok(_)) => ("200 OK", msg("Berhasil. Tab ini bisa ditutup.")),
        Some(Err(_)) => ("200 OK", msg("Izin ditolak. Kembali ke aplikasi untuk mencoba lagi.")),
        None => ("404 Not Found", msg("Halaman tidak ditemukan.")),
    };
    let message = tr(message);
    let body =
        format!("<!doctype html><meta charset=utf-8><title>Spotify Rust</title><p>{message}");
    let length = body.len();
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    );
    result
}
