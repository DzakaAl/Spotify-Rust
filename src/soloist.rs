//! Menjalankan Soloist dan menghubungkan API lokalnya ke aplikasi.
use crate::{
    i18n::{msg, tr, tr_with},
    installer,
    secrets::Secret,
};
use serde_json::Value;
use std::{
    env, fs,
    io::{self, ErrorKind, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread::sleep,
    time::{Duration, Instant},
};
use tungstenite::{Error as WsError, Message, WebSocket};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

pub const DEVICE_NAME: &str = "Spotify Rust";
/// Login tersimpan butuh waktu; pairing baru diminta setelah ini.
const LOGIN_WAIT: Duration = Duration::from_secs(6);
/// Seberapa sering penolakan login diperiksa selama pairing.
const LOGIN_CHECK: Duration = Duration::from_secs(2);
const EXPIRED: &str =
    msg("Versi Soloist ini sudah kedaluwarsa, dan versi terbarunya belum bisa dipakai.");
const LOGIN_REJECTED: &str = msg(
    "Spotify menolak login Soloist. Tekan Coba lagi untuk memasangkan ulang perangkat ini. Kalau tetap ditolak, kunci Soloist kemungkinan sudah diganti atau dicabut: buat kunci baru di dashboard, lalu tekan Ganti kunci.",
);
/// Jeda maksimal sebelum perintah dari UI dikirim.
const POLL: Duration = Duration::from_millis(50);

pub enum Request {
    Send(Value),
    /// Kunci baru dari pengguna.
    Key(String),
    ForgetKey,
    /// Menghapus login dan cache, lalu meminta pairing lagi.
    LogOut,
    Retry,
}

#[derive(Debug)]
pub enum Event {
    Downloading(f32),
    /// Unduhan gagal; pengguna bisa menaruh programnya sendiri di lokasi ini.
    MissingProgram {
        path: PathBuf,
        error: String,
    },
    NeedKey,
    Starting,
    Pairing,
    Ready,
    Failed(String),
    Notice(String),
    Message(Value),
}

#[derive(Clone, Copy)]
pub struct Options {
    pub volume: u32,
    pub cache_mb: u32,
}

/// Alasan satu sesi Soloist berakhir.
enum End {
    /// Aplikasi ditutup.
    Closed,
    ForgetKey,
    LogOut,
    Restart,
}

/// Folder data aplikasi.
pub fn data_dir() -> PathBuf {
    let custom = env::var_os("SPOTIFY_RUST_DATA").filter(|_| cfg!(debug_assertions));
    custom.map(PathBuf::from).unwrap_or_else(|| {
        dirs::data_local_dir().unwrap_or_else(env::temp_dir).join("spotify-rust")
    })
}

pub struct Handle {
    requests: Option<Sender<Request>>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Handle {
    pub fn send(&self, request: Request) {
        if let Some(requests) = &self.requests {
            let _ = requests.send(request);
        }
    }
}
impl Drop for Handle {
    /// Menunggu Soloist berhenti dan berkas kuncinya terhapus.
    fn drop(&mut self) {
        self.requests = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub fn start(options: Options, on_event: impl Fn(Event) + Send + 'static) -> Handle {
    let (requests, receiver) = channel();
    let thread = std::thread::spawn(move || run(options, &receiver, &on_event));
    Handle { requests: Some(requests), thread: Some(thread) }
}

fn run(options: Options, requests: &Receiver<Request>, on_event: &dyn Fn(Event)) {
    let mut key = Secret::Soloist.load();
    let binary = env::var_os("SOLOIST_BIN").map(PathBuf::from).unwrap_or_else(|| {
        data_dir().join("bin").join(format!("soloist{}", env::consts::EXE_SUFFIX))
    });
    let (mut expired, mut updated) = (false, false);
    loop {
        match prepare(&binary, expired, on_event) {
            Err(error) => {
                on_event(Event::MissingProgram {
                    path: binary.clone(),
                    error: tr(&error.to_string()),
                });
            }
            Ok(()) => {
                expired = false;
                if let Some(current) = &key {
                    on_event(Event::Starting);
                    match session(&binary, current, options, requests, on_event) {
                        Ok(End::Closed) => return,
                        Ok(End::ForgetKey) => forget(&mut key, on_event),
                        Ok(End::LogOut) => log_out(on_event),
                        Ok(End::Restart) => {}
                        // Dicoba sekali; build terbaru yang tetap ditolak dilaporkan apa adanya.
                        Err(error) if error.to_string() == EXPIRED && !updated => {
                            (expired, updated) = (true, true);
                        }
                        Err(error) => {
                            on_event(Event::Failed(tr(&error.to_string())));
                            if !wait(requests, &mut key, on_event) {
                                return;
                            }
                        }
                    }
                    continue;
                }
                on_event(Event::NeedKey);
            }
        }
        if !wait(requests, &mut key, on_event) {
            return;
        }
    }
}

/// Memastikan program Soloist ada dan belum usang.
fn prepare(binary: &Path, expired: bool, on_event: &dyn Fn(Event)) -> Res<()> {
    // Program pilihan pengguna tidak pernah diganti.
    if env::var_os("SOLOIST_BIN").is_some() {
        return if binary.is_file() { Ok(()) } else { Err("SOLOIST_BIN tidak ditemukan".into()) };
    }
    let usable = binary.is_file() && !expired;
    if usable && !installer::outdated(binary) {
        return Ok(());
    }
    on_event(Event::Downloading(0.0));
    let result = installer::install(binary, &|done| on_event(Event::Downloading(done)));
    // Build lama yang masih berlaku tetap dipakai kalau pembaruannya gagal.
    if usable { Ok(()) } else { result }
}

/// Menunggu tindakan pengguna; `false` jika aplikasi ditutup.
fn wait(requests: &Receiver<Request>, key: &mut Option<String>, on_event: &dyn Fn(Event)) -> bool {
    loop {
        match requests.recv() {
            Err(_) => return false,
            // Tidak ada pemutar yang bisa menerima perintah.
            Ok(Request::Send(_)) => continue,
            Ok(Request::Retry) => {}
            Ok(Request::ForgetKey) => forget(key, on_event),
            Ok(Request::LogOut) => log_out(on_event),
            Ok(Request::Key(new)) => {
                if let Err(error) = Secret::Soloist.save(&new) {
                    let text = msg("Kunci hanya dipakai sampai aplikasi ditutup: {}");
                    on_event(Event::Notice(tr_with(text, error)));
                }
                *key = Some(new);
            }
        }
        return true;
    }
}

fn log_out(on_event: &dyn Fn(Event)) {
    for folder in ["soloist", "cache"] {
        if let Err(error) = fs::remove_dir_all(data_dir().join(folder))
            && error.kind() != ErrorKind::NotFound
        {
            on_event(Event::Notice(tr_with("Data login gagal dihapus: {}", error)));
        }
    }
}

fn forget(key: &mut Option<String>, on_event: &dyn Fn(Event)) {
    *key = None;
    if let Err(error) = Secret::Soloist.delete() {
        on_event(Event::Notice(tr_with("Kunci lama gagal dihapus: {}", error)));
    }
}

/// Soloist menyimpan kunci di berkas yang izinnya longgar, jadi dihapus setelah dipakai.
struct KeyFile(PathBuf);
impl Drop for KeyFile {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0)
            && error.kind() != ErrorKind::NotFound
        {
            eprintln!("Kunci gagal dihapus, hapus manual {:?}: {error}", self.0);
        }
    }
}

struct Process {
    child: Child,
    _key: KeyFile,
}
impl Drop for Process {
    fn drop(&mut self) {
        // Diberi waktu untuk berhenti sendiri sebelum dipaksa.
        #[cfg(unix)]
        unsafe {
            libc::kill(self.child.id() as i32, libc::SIGTERM);
            let begin = Instant::now();
            while begin.elapsed() < Duration::from_secs(3) {
                if !matches!(self.child.try_wait(), Ok(None)) {
                    return;
                }
                sleep(POLL);
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn program(binary: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(binary);
    // Tanpa jendela konsol untuk Soloist.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(target_os = "linux")]
    confine(&mut command);
    command
}

/// Mengurung Soloist dengan Landlock, supaya ia tidak bisa membaca memori aplikasi ini.
///
/// Proses di dalam kurungan tidak boleh memeriksa proses di luarnya. Aturan berkasnya sengaja
/// tidak membatasi apa pun: Soloist tetap butuh perangkat suara dan foldernya sendiri.
#[cfg(target_os = "linux")]
fn confine(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    /// Memindahkan berkas antarfolder; ditolak di setiap kurungan kecuali diizinkan.
    const REFER: u64 = 1 << 13;
    const VERSION: u32 = 1;
    const PATH_BENEATH: i32 = 1;
    #[repr(C, packed)]
    struct Rule {
        allowed: u64,
        folder: i32,
    }
    // Izin memindahkan berkas baru ada di versi 2 (Linux 5.19).
    let version = unsafe {
        libc::syscall(libc::SYS_landlock_create_ruleset, std::ptr::null::<u64>(), 0usize, VERSION)
    };
    if version < 2 {
        eprintln!("Kernel ini tidak mendukung Landlock; Soloist berjalan tanpa kurungan.");
        return;
    }
    let check = |result: i64| {
        if result < 0 { Err(io::Error::last_os_error()) } else { Ok(result as i32) }
    };
    // Hanya memanggil sistem, tanpa alokasi, karena berjalan di antara fork dan exec.
    unsafe {
        command.pre_exec(move || {
            let handled = REFER;
            let size = size_of::<u64>();
            let rules = check(libc::syscall(
                libc::SYS_landlock_create_ruleset,
                &raw const handled,
                size,
                0,
            ))?;
            let folder = check(libc::open(c"/".as_ptr(), libc::O_PATH | libc::O_CLOEXEC).into())?;
            let rule = Rule { allowed: REFER, folder };
            let add = libc::SYS_landlock_add_rule;
            check(libc::syscall(add, rules, PATH_BENEATH, &raw const rule, 0))?;
            check(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0).into())?;
            check(libc::syscall(libc::SYS_landlock_restrict_self, rules, 0))?;
            libc::close(folder);
            libc::close(rules);
            Ok(())
        });
    }
}

/// Memberikan kunci lewat stdin supaya tidak terlihat di daftar proses.
fn save_key_file(binary: &Path, data: &Path, key: &str) -> Res<KeyFile> {
    let file = KeyFile(data.join("credentials").join("api_key"));
    let mut setup = program(binary)
        .arg("setup-api-key")
        .arg("--data-dir")
        .arg(data)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    writeln!(setup.stdin.take().ok_or("stdin tidak tersedia")?, "{key}")?;
    if !setup.wait()?.success() {
        return Err(msg("Soloist menolak kunci ini. Periksa lalu masukkan lagi.").into());
    }
    Ok(file)
}

fn private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn launch(binary: &Path, key: &str, options: Options) -> Res<Process> {
    private_dir(&data_dir())?;
    let data = data_dir().join("soloist");
    private_dir(&data)?;
    let _ = fs::remove_file(data.join("ws.port"));
    let key_file = save_key_file(binary, &data, key)?;
    let log = fs::File::create(data.join("soloist.log"))?;
    let mut command = program(binary);
    command
        .args(["--device-name", DEVICE_NAME, "--ws", "127.0.0.1:0"])
        .args(["--initial-volume", &options.volume.to_string()])
        .args(["--cache-size", &options.cache_mb.to_string()])
        .arg("--data-dir")
        .arg(&data)
        .arg("--cache-dir")
        .arg(data_dir().join("cache"))
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    // SPOTIFY_RUST_LOG=1 mencatat semua log Soloist, untuk mencari penyebab masalah.
    if env::var_os("SPOTIFY_RUST_LOG").is_some() {
        command.arg("--verbose");
    }
    // Satu arena glibc menghemat beberapa MB; lihat hasil ukur di rancangan.
    #[cfg(target_os = "linux")]
    command.env("MALLOC_ARENA_MAX", "1");
    // Soloist ikut berhenti walaupun aplikasi mati mendadak.
    #[cfg(target_os = "linux")]
    unsafe {
        use std::os::unix::process::CommandExt;
        command.pre_exec(|| match libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        });
    }
    Ok(Process { child: command.spawn()?, _key: key_file })
}

fn login_rejected() -> bool {
    let log = fs::read(data_dir().join("soloist").join("soloist.log")).unwrap_or_default();
    String::from_utf8_lossy(&log).contains("login failed")
}

fn check_running(process: &mut Process) -> Res<()> {
    match process.child.try_wait()? {
        None => Ok(()),
        Some(status) if status.code() == Some(10) => Err(EXPIRED.into()),
        Some(status) => Err(tr_with("Soloist berhenti ({}).", status).into()),
    }
}

fn connect(process: &mut Process) -> Res<WebSocket<TcpStream>> {
    let port_file = data_dir().join("soloist").join("ws.port");
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_secs(20) {
        check_running(process)?;
        let port = fs::read_to_string(&port_file).ok();
        let port = port.and_then(|port| port.trim().parse::<u16>().ok());
        if let Some(port) = port
            && let Ok(stream) = TcpStream::connect(("127.0.0.1", port))
        {
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            let (socket, _) = tungstenite::client(format!("ws://127.0.0.1:{port}/"), stream)
                .map_err(|error| error.to_string())?;
            socket.get_ref().set_read_timeout(Some(Duration::from_millis(5)))?;
            return Ok(socket);
        }
        sleep(POLL);
    }
    Err(msg("Soloist tidak merespons.").into())
}

fn read(socket: &mut WebSocket<TcpStream>) -> Res<Option<Value>> {
    match socket.read() {
        Ok(Message::Text(text)) => Ok(Some(serde_json::from_str(&text)?)),
        Ok(_) => Ok(Some(Value::Null)),
        Err(WsError::Io(error))
            if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
        {
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

fn session(
    binary: &Path,
    key: &str,
    options: Options,
    requests: &Receiver<Request>,
    on_event: &dyn Fn(Event),
) -> Res<End> {
    let mut process = launch(binary, key, options)?;
    let mut socket = connect(&mut process)?;
    // Kapan pairing diminta jika login tersimpan tidak juga berhasil.
    let mut pairing_at = Some(Instant::now() + LOGIN_WAIT);
    let mut pairing = false;
    loop {
        loop {
            match read(&mut socket) {
                Ok(None) => break,
                Ok(Some(Value::Null)) => {}
                Ok(Some(message)) => {
                    if message["type"] == "auth_state" {
                        if message["logged_in"] == true {
                            pairing_at = None;
                            pairing = false;
                            on_event(Event::Ready);
                        } else if pairing_at.is_none() {
                            pairing_at = Some(Instant::now() + LOGIN_WAIT);
                        }
                    }
                    on_event(Event::Message(message));
                }
                Err(error) => {
                    // Pesan dari proses yang berhenti lebih jelas daripada galat koneksi.
                    sleep(Duration::from_millis(300));
                    check_running(&mut process)?;
                    return Err(error);
                }
            }
        }
        if pairing_at.is_some_and(|at| at <= Instant::now()) {
            // API lokal tidak memberi tahu penolakan login; alasannya hanya ada di log.
            if login_rejected() {
                return Err(LOGIN_REJECTED.into());
            }
            if !pairing {
                pairing = true;
                on_event(Event::Pairing);
            }
            pairing_at = Some(Instant::now() + LOGIN_CHECK);
        }
        match requests.recv_timeout(POLL) {
            Ok(Request::Send(command)) => socket.send(Message::text(command.to_string()))?,
            Ok(Request::ForgetKey) => return Ok(End::ForgetKey),
            Ok(Request::LogOut) => return Ok(End::LogOut),
            Ok(Request::Retry) => return Ok(End::Restart),
            Ok(Request::Key(_)) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(End::Closed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::Player;

    /// Membaca environ butuh izin yang sama dengan membaca memori proses lain.
    #[test]
    #[cfg(target_os = "linux")]
    fn soloist_tidak_bisa_membaca_aplikasi() {
        let path = format!("/proc/{}/environ", std::process::id());
        let read = |command: &mut Command| {
            command.arg(&path).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap()
        };
        assert!(read(&mut Command::new("cat")).success());
        assert!(!read(&mut program(Path::new("/usr/bin/cat"))).success());
    }

    /// Kurungannya tidak boleh mengganggu cara Soloist menulis berkas.
    #[test]
    #[cfg(target_os = "linux")]
    fn soloist_tetap_bisa_mengelola_berkas() {
        let folder =
            env::temp_dir().join(format!("spotify-rust-uji-kurungan-{}", std::process::id()));
        fs::create_dir_all(folder.join("a")).unwrap();
        fs::create_dir_all(folder.join("b")).unwrap();
        let script = "echo isi > a/x && ln a/x b/y && mv a/x b/z && cat b/z && rm b/y";
        let mut shell = program(Path::new("/bin/sh"));
        let status = shell.args(["-c", script]).current_dir(&folder).stdout(Stdio::null()).status();
        fs::remove_dir_all(&folder).unwrap();
        assert!(status.unwrap().success());
    }

    /// Jalankan lewat scripts/test.sh, yang menyiapkan Soloist tiruan.
    #[test]
    #[ignore = "butuh Soloist tiruan"]
    fn lagu_yang_berhenti_sendiri_diputar_lagi() {
        assert!(env::var_os("SPOTIFY_RUST_DATA").is_some(), "pakai scripts/test.sh");
        let (sender, events) = channel();
        let handle = start(Options { volume: 40, cache_mb: 200 }, move |event| {
            let _ = sender.send(event);
        });
        let mut player = Player::default();
        let (mut now, mut plays, mut playing) = (0, 0, 0);
        let end = Instant::now() + Duration::from_secs(6);
        while let Ok(event) = events.recv_timeout(end.saturating_duration_since(Instant::now())) {
            now += 10;
            let commands = match event {
                Event::Ready => player.play("spotify:track:0000000000000000000005"),
                Event::Message(message) => {
                    playing += u32::from(message["status"] == "playing");
                    player.handle(&message, now)
                }
                Event::Starting => continue,
                other => panic!("event tak terduga: {other:?}"),
            };
            for command in commands {
                plays += u32::from(command["command"] == "play");
                handle.send(Request::Send(command));
            }
        }
        assert_eq!(plays, 2);
        assert!(playing >= 2 && player.playing);
        assert_eq!(player.song.map(|song| song.title).as_deref(), Some("Lagu nomor 5"));
        assert_eq!(player.queue.len(), 50);
        drop(handle);
        let key = data_dir().join("soloist").join("credentials").join("api_key");
        assert!(!key.exists());
    }
}
