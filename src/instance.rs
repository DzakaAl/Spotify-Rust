//! Hanya satu aplikasi yang berjalan; membuka lagi memunculkan jendela yang sudah ada.
use crate::soloist::data_dir;
use std::{
    fs,
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const HELLO: &[u8; 18] = b"spotify-rust: buka";
const REPLY: &[u8; 16] = b"spotify-rust: ya";
const WAIT: Duration = Duration::from_millis(500);

/// Aplikasi sedang ditutup untuk diganti versi baru, jadi tidak menjawab lagi.
static CLOSING: AtomicBool = AtomicBool::new(false);

pub fn release() {
    CLOSING.store(true, Ordering::Relaxed);
}

/// `false` jika aplikasi sudah berjalan, dan jendelanya sudah diminta muncul.
pub fn claim(on_open: impl Fn() + Send + 'static) -> bool {
    let folder = data_dir();
    if call(&folder.join("app.port")).is_ok() {
        return false;
    }
    // Tanpa penanda ini aplikasi tetap bisa dipakai.
    if let Err(error) = listen(&folder, on_open) {
        eprintln!("Penanda aplikasi gagal dibuat: {error}");
    }
    true
}

fn call(file: &Path) -> io::Result<()> {
    let port: u16 = fs::read_to_string(file)?.trim().parse().map_err(io::Error::other)?;
    let mut stream = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), WAIT)?;
    stream.set_read_timeout(Some(WAIT))?;
    stream.write_all(HELLO)?;
    let mut reply = [0; REPLY.len()];
    stream.read_exact(&mut reply)?;
    // Port lama bisa saja sudah dipakai program lain.
    if &reply == REPLY { Ok(()) } else { Err(io::Error::other("bukan aplikasi ini")) }
}

fn listen(folder: &Path, on_open: impl Fn() + Send + 'static) -> io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    fs::create_dir_all(folder)?;
    fs::write(folder.join("app.port"), listener.local_addr()?.port().to_string())?;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if answer(stream).is_ok() {
                on_open();
            }
        }
    });
    Ok(())
}

fn answer(mut stream: TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(WAIT))?;
    let mut hello = [0; HELLO.len()];
    stream.read_exact(&mut hello)?;
    if &hello != HELLO || CLOSING.load(Ordering::Relaxed) {
        return Err(io::Error::other("bukan aplikasi ini"));
    }
    stream.write_all(REPLY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn aplikasi_kedua_memanggil_yang_pertama() {
        let folder = std::env::temp_dir().join(format!("spotify-rust-uji-{}", std::process::id()));
        let file = folder.join("app.port");
        assert!(call(&file).is_err());
        let (sender, opened) = channel();
        listen(&folder, move || sender.send(()).unwrap()).unwrap();
        assert!(call(&file).is_ok());
        assert!(opened.recv_timeout(Duration::from_secs(2)).is_ok());
        fs::remove_dir_all(folder).unwrap();
    }
}
