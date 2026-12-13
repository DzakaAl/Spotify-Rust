//! Program uji sekali pakai: apakah Soloist melanjutkan satu lagu dengan autoplay?
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tungstenite::{Error as WsError, Message, WebSocket};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// Mematikan Soloist dan menghapus kunci API saat program selesai atau gagal.
struct Soloist {
    child: Child,
    _key: KeyFile,
}
impl Drop for Soloist {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Soloist menyimpan kunci di berkas yang izinnya longgar, jadi dihapus setelah dipakai.
struct KeyFile(PathBuf);
impl Drop for KeyFile {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0)
            && error.kind() != io::ErrorKind::NotFound
        {
            eprintln!("Kunci gagal dihapus, hapus manual {:?}: {error}", self.0);
        }
    }
}

/// Memberikan kunci lewat stdin supaya tidak terlihat di daftar proses.
fn save_key(binary: &Path, data: &Path, key: &str) -> Res<KeyFile> {
    let key_file = KeyFile(data.join("credentials").join("api_key"));
    // Ctrl+C tidak menjalankan Drop; Soloist sendiri ikut menerima sinyal dari terminal.
    let path = key_file.0.clone();
    ctrlc::set_handler(move || {
        drop(KeyFile(path.clone()));
        std::process::exit(130);
    })?;
    let mut setup = Command::new(binary)
        .arg("setup-api-key")
        .arg("--data-dir")
        .arg(data)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    writeln!(setup.stdin.take().ok_or("stdin tidak tersedia")?, "{key}")?;
    if !setup.wait()?.success() {
        return Err("Soloist menolak menyimpan kunci API".into());
    }
    Ok(key_file)
}

/// Koneksi API beserta catatan semua event untuk diagnosis.
struct Api(WebSocket<TcpStream>, fs::File);
impl Api {
    fn connect(port: u16, events: fs::File) -> Res<Self> {
        let stream = TcpStream::connect(("127.0.0.1", port))?;
        stream.set_read_timeout(Some(Duration::from_millis(500)))?;
        let (ws, _) = tungstenite::client(format!("ws://127.0.0.1:{port}/"), stream)
            .map_err(|e| e.to_string())?;
        Ok(Self(ws, events))
    }

    fn send(&mut self, mut command: Value) -> Res<()> {
        command["type"] = json!("command");
        self.0.send(Message::text(command.to_string()))?;
        Ok(())
    }

    fn poll(&mut self) -> Res<Option<Value>> {
        match self.0.read() {
            Ok(Message::Text(text)) => {
                let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
                writeln!(self.1, "{time} {text}")?;
                Ok(Some(serde_json::from_str(&text)?))
            }
            Ok(Message::Close(_)) => Err("Soloist menutup koneksi".into()),
            Ok(_) => Ok(None),
            Err(WsError::Io(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(None)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Menunggu event yang cocok; `None` jika waktunya habis.
    fn wait(&mut self, limit: Duration, matches: impl Fn(&Value) -> bool) -> Res<Option<Value>> {
        let start = Instant::now();
        while start.elapsed() < limit {
            if let Some(event) = self.poll()? {
                if event["type"] == "error" {
                    return Err(format!("Soloist menolak perintah: {}", event["message"]).into());
                }
                if matches(&event) {
                    return Ok(Some(event));
                }
            }
        }
        Ok(None)
    }

    /// Meminta status berulang sampai ada lagu yang diputar dan cocok.
    fn wait_playing(&mut self, matches: impl Fn(&str) -> bool) -> Res<Option<Value>> {
        for _ in 0..15 {
            self.send(json!({"command": "get_state"}))?;
            let state = self.wait(Duration::from_secs(2), |e| {
                e["type"] == "playback_state"
                    && e["status"] == "playing"
                    && e["item"]["uri"].as_str().is_some_and(&matches)
            })?;
            if state.is_some() {
                return Ok(state);
            }
        }
        Ok(None)
    }
}

fn name(entity: &Value) -> &str {
    entity["decorations"]["identity"]["name"]
        .as_str()
        .or(entity["uri"].as_str())
        .unwrap_or("?")
}

/// Menerima URI atau tautan lagu Spotify.
fn track_uri(input: &str) -> Res<String> {
    let id = input
        .strip_prefix("spotify:track:")
        .or_else(|| input.split_once("/track/").map(|(_, rest)| rest))
        .and_then(|rest| rest.split(['?', '/', '#']).next())
        .filter(|id| id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        .ok_or("berikan tautan lagu Spotify, misalnya https://open.spotify.com/track/...")?;
    Ok(format!("spotify:track:{id}"))
}

fn start(root: &Path, key: &str, verbose: bool) -> Res<(Soloist, Api)> {
    let data = root.join("data");
    fs::create_dir_all(&data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&data, fs::Permissions::from_mode(0o700))?;
    }
    let port_file = data.join("ws.port");
    let _ = fs::remove_file(&port_file);
    let log = fs::File::create(data.join("soloist.log"))?;
    let events = fs::File::create(data.join("events.log"))?;
    let binary = env::var_os("SOLOIST_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            root.join("bin")
                .join(format!("soloist{}", env::consts::EXE_SUFFIX))
        });
    let key_file = save_key(&binary, &data, key)?;
    let mut soloist = Soloist {
        child: Command::new(&binary)
            .args(["--device-name", "Uji Soloist", "--ws", "127.0.0.1:0"])
            .args(["--cache-size", "200"])
            .args(verbose.then_some("--verbose"))
            .arg("--data-dir")
            .arg(&data)
            .arg("--cache-dir")
            .arg(root.join("cache"))
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .spawn()?,
        _key: key_file,
    };
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_secs(20) {
        if let Some(status) = soloist.child.try_wait()? {
            return Err(format!("Soloist berhenti ({status}); lihat data/soloist.log").into());
        }
        let port = fs::read_to_string(&port_file)
            .ok()
            .and_then(|port| port.trim().parse().ok());
        if let Some(port) = port
            && let Ok(api) = Api::connect(port, events.try_clone()?)
        {
            return Ok((soloist, api));
        }
        sleep(Duration::from_millis(200));
    }
    Err("Soloist tidak membuka API lokal; lihat data/soloist.log".into())
}

/// RAM (MB) dan total waktu CPU (tick, 100 per detik) sebuah proses; hanya Linux.
fn usage(pid: u32) -> Option<(f64, f64)> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let rss = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    let kb: f64 = rss.split_whitespace().nth(1)?.parse().ok()?;
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    let ticks = fields.get(11)?.parse::<f64>().ok()? + fields.get(12)?.parse::<f64>().ok()?;
    Some((kb / 1024.0, ticks))
}

fn run() -> Res<()> {
    let input = env::args()
        .nth(1)
        .ok_or("pakai: cargo run --release -- <tautan lagu Spotify>")?;
    let track = track_uri(&input)?;
    let minutes: u64 = match env::args().nth(2) {
        Some(minutes) => minutes
            .parse()
            .map_err(|_| "lama putar harus angka menit")?,
        None => 0,
    };
    let key = rpassword::prompt_password("Kunci API Soloist (tidak ditampilkan): ")?;
    if key.trim().is_empty() {
        return Err("kunci API kosong".into());
    }
    let (soloist, mut api) = start(
        Path::new(env!("CARGO_MANIFEST_DIR")),
        key.trim(),
        minutes == 0,
    )?;
    println!("[OK] Soloist berjalan dan API lokal terhubung");

    api.send(json!({"command": "get_auth_state"}))?;
    let auth = api
        .wait(Duration::from_secs(5), |e| e["type"] == "auth_state")?
        .ok_or("status login tidak diterima")?;
    if auth["logged_in"] != true {
        println!(
            "Buka Spotify di jaringan yang sama, putar lagu, pilih perangkat \"Uji Soloist\"."
        );
        println!("Menunggu maksimal 5 menit...");
        api.wait(Duration::from_secs(300), |e| {
            e["type"] == "auth_state" && e["logged_in"] == true
        })?
        .ok_or("belum dipasangkan; periksa Wi-Fi, VPN, firewall, dan kunci API")?;
    }
    println!("[OK] Login Soloist");

    api.send(json!({"command": "activate"}))?;
    api.send(json!({"command": "play", "uri": track}))?;
    let state = api
        .wait_playing(|uri| uri == track)?
        .ok_or("lagu tidak mulai diputar; lihat data/soloist.log dan data/events.log")?;
    println!("[OK] Memutar: {}", name(&state["item"]));
    let duration = state["item"]["decorations"]["playback"]["duration_ms"]
        .as_u64()
        .ok_or("durasi lagu tidak diketahui")?;

    println!("Mengukur beban selama 10 detik...");
    let before = usage(soloist.child.id());
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_secs(10) {
        api.poll()?;
    }
    if let (Some((_, start)), Some((mb, end))) = (before, usage(soloist.child.id())) {
        let cpu = (end - start) / begin.elapsed().as_secs_f64();
        println!("[UKUR] Soloist: {mb:.0} MB RAM, {cpu:.1}% dari satu core");
    }

    api.send(json!({"command": "get_queue", "limit": 0}))?;
    let queue = api
        .wait(Duration::from_secs(5), |e| e["type"] == "queue_changed")?
        .ok_or("isi antrean tidak diterima")?;
    let upcoming = queue["upcoming"].as_array().cloned().unwrap_or_default();
    let mut sources: BTreeMap<&str, usize> = BTreeMap::new();
    for entry in &upcoming {
        *sources
            .entry(entry["source"].as_str().unwrap_or("?"))
            .or_default() += 1;
    }
    println!(
        "[INFO] Antrean: {} lagu, sumber {sources:?}",
        upcoming.len()
    );
    for entry in upcoming.iter().take(5) {
        println!("  - {}", name(&entry["item"]));
    }

    println!("Melompat ke akhir lagu untuk menguji kelanjutannya...");
    api.send(json!({"command": "seek", "position_ms": duration.saturating_sub(8_000)}))?;
    let next = api
        .wait_playing(|uri| !uri.is_empty() && uri != track)?
        .ok_or("musik tidak berlanjut setelah satu lagu")?;
    println!("[OK] Musik berlanjut ke: {}", name(&next["item"]));
    if minutes > 0 {
        println!(
            "[INFO] Musik diputar {minutes} menit; jalankan uji-ui sekarang. Ctrl+C untuk berhenti."
        );
        let begin = Instant::now();
        while begin.elapsed() < Duration::from_secs(minutes * 60) {
            api.poll()?;
        }
    }
    api.send(json!({"command": "pause"}))?;
    sleep(Duration::from_millis(500));
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("[GAGAL] {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::track_uri;

    #[test]
    fn menerima_tautan_dan_uri_lagu() {
        let expected = "spotify:track:6rqhFgbbKwnb9MLmUQDhG6";
        for input in [
            expected,
            "https://open.spotify.com/track/6rqhFgbbKwnb9MLmUQDhG6?si=abc",
            "https://open.spotify.com/intl-id/track/6rqhFgbbKwnb9MLmUQDhG6",
        ] {
            assert_eq!(track_uri(input).unwrap(), expected);
        }
    }

    #[test]
    fn menolak_selain_lagu() {
        for input in [
            "",
            "spotify:album:6rqhFgbbKwnb9MLmUQDhG6",
            "spotify:track:pendek",
        ] {
            assert!(track_uri(input).is_err());
        }
    }
}
