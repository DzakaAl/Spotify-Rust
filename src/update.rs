//! Pembaruan aplikasi dari rilis GitHub, hanya setelah disetujui pengguna.
//!
//! Daftar `SHA256SUMS` di tiap rilis ditandatangani oleh workflow rilis. Aplikasi hanya
//! memasang berkas yang tercantum di daftar dengan tanda tangan yang cocok.
use crate::{
    app::{App, now_ms},
    i18n::{msg, tr},
    installer::fetch,
    secrets,
    soloist::data_dir,
    ui,
};
use base64::{Engine, prelude::BASE64_STANDARD};
use ring::signature::{ED25519, UnparsedPublicKey};
use sha2::{Digest, Sha256};
use slint::ComponentHandle;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

const RELEASES: &str = "https://github.com/DzakaAl/Spotify-Rust/releases";
const KEY: &[u8] = include_bytes!("../assets/update.pub");
const SUMS: &str = "SHA256SUMS";
const CHANGES: &str = "CHANGES.md";
/// Beri waktu aplikasi untuk siap sebelum pemeriksaan pertama.
const FIRST_CHECK_MS: u64 = 10_000;
const CHECK_MS: u64 = 24 * 60 * 60 * 1000;
const MAX_CHANGES: usize = 8;
const BAD_SIGNATURE: &str =
    msg("Tanda tangan pembaruan tidak cocok, jadi tidak dipasang. Coba lagi nanti.");

type Version = (u64, u64, u64);

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    version: String,
    file: String,
    sha256: String,
    changes: String,
}

enum Event {
    Current,
    Found(Release),
    Progress(f32),
    Installing,
    Installed,
    /// Pemeriksaan otomatis yang gagal tidak perlu dilaporkan.
    CheckFailed(String),
    InstallFailed(String),
}

#[derive(Default)]
pub struct Updater {
    release: Option<Release>,
    next_check: Option<u64>,
    /// Pengguna yang meminta, jadi hasilnya selalu ditampilkan.
    asked: bool,
    /// Dialognya menunggu saat yang tidak mengganggu.
    prompt: bool,
}

/// Cara aplikasi ini dipasang. Build dari kode sumber tidak diperbarui otomatis.
#[derive(Clone, Debug)]
enum Package {
    #[cfg(target_os = "linux")]
    Deb,
    #[cfg(target_os = "macos")]
    Bundle(PathBuf),
    #[cfg(windows)]
    Setup,
}

fn package() -> Option<Package> {
    let program = env::current_exe().ok()?;
    #[cfg(target_os = "linux")]
    return (program == Path::new(PROGRAM) && Path::new("/usr/bin/apt-get").exists())
        .then_some(Package::Deb);
    #[cfg(target_os = "macos")]
    {
        let bundle = program.ancestors().nth(3)?;
        // Dijalankan langsung dari .dmg atau dari salinan sementara macOS.
        let moved =
            bundle.starts_with("/Volumes") || program.to_str()?.contains("/AppTranslocation/");
        return (bundle.extension()? == "app" && !moved)
            .then(|| Package::Bundle(bundle.to_owned()));
    }
    #[cfg(windows)]
    return program.with_file_name("unins000.exe").exists().then_some(Package::Setup);
    #[allow(unreachable_code)]
    None
}

fn file_name(version: &str) -> Option<String> {
    let kind = match (env::consts::OS, env::consts::ARCH) {
        ("linux", "x86_64") => "linux-amd64.deb",
        ("macos", "aarch64") => "macos-arm64.dmg",
        ("windows", "x86_64") => "windows-x64-setup.exe",
        _ => return None,
    };
    Some(format!("spotify-rust-{version}-{kind}"))
}

fn parse(version: &str) -> Option<Version> {
    let mut parts = version.split('.').map(|part| {
        // Hanya angka, karena teks ini dipakai di alamat dan nama berkas.
        part.bytes().all(|byte| byte.is_ascii_digit()).then(|| part.parse().ok()).flatten()
    });
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

/// Sumber pembaruan; saat uji diganti server lokal dengan kunci sendiri.
struct Source<'a> {
    releases: &'a str,
    key: &'a [u8],
}

const OFFICIAL: Source = Source { releases: RELEASES, key: KEY };

impl Source<'_> {
    fn agent(&self, redirects: u32) -> ureq::Agent {
        ureq::Agent::config_builder()
            .https_only(!cfg!(test))
            .max_redirects(redirects)
            .max_redirects_will_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_global(Some(Duration::from_secs(600)))
            .build()
            .into()
    }

    fn url(&self, version: &str, file: &str) -> String {
        format!("{}/download/v{version}/{file}", self.releases)
    }

    fn read(&self, version: &str, file: &str) -> Res<Vec<u8>> {
        let mut response = self.agent(5).get(self.url(version, file)).call()?;
        Ok(response.body_mut().with_config().limit(256 * 1024).read_to_vec()?)
    }

    /// Rilis yang lebih baru dari `current`, jika ada untuk sistem ini.
    fn check(&self, current: &str) -> Res<Option<Release>> {
        // Alamat biasa, karena API GitHub membatasi permintaan tanpa login.
        let response = self.agent(0).get(format!("{}/latest", self.releases)).call()?;
        let page = response.headers().get("Location").and_then(|page| page.to_str().ok());
        let tag = page.and_then(|page| page.rsplit_once("/tag/v")).map(|(_, version)| version);
        let version = tag.ok_or(msg("Rilis terbaru tidak bisa dibaca"))?;
        if parse(version).ok_or(msg("Rilis terbaru tidak bisa dibaca"))?
            <= parse(current).unwrap_or_default()
        {
            return Ok(None);
        }
        let Some(file) = file_name(version) else { return Ok(None) };
        let sums = self.read(version, SUMS)?;
        let signature = self.read(version, &format!("{SUMS}.sig"))?;
        verify(self.key, &sums, &signature)?;
        // Nama berkasnya memuat versi, jadi daftar lama tidak bisa disamarkan sebagai rilis baru.
        let sums = String::from_utf8(sums)?;
        let Some(sha256) = sum_of(&sums, &file) else { return Ok(None) };
        let changes = self.read(version, CHANGES).ok().filter(|text| {
            sum_of(&sums, CHANGES).is_some_and(|sum| sum == hex(&Sha256::digest(text)))
        });
        let changes = summarize(&String::from_utf8_lossy(&changes.unwrap_or_default()));
        Ok(Some(Release { version: version.to_owned(), file, sha256, changes }))
    }

    /// Mengunduh installer dan memeriksanya sebelum dipakai.
    fn download(&self, release: &Release, folder: &Path, progress: &dyn Fn(f32)) -> Res<PathBuf> {
        let file = folder.join(&release.file);
        fetch(&self.agent(5), &self.url(&release.version, &release.file), &file, progress)?;
        let mut hash = Sha256::new();
        io::copy(&mut fs::File::open(&file)?, &mut HashWriter(&mut hash))?;
        if hex(&hash.finalize()) != release.sha256 {
            let _ = fs::remove_file(&file);
            return Err(msg("Unduhan pembaruan rusak. Coba lagi.").into());
        }
        Ok(file)
    }
}

struct HashWriter<'a>(&'a mut Sha256);
impl io::Write for HashWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn verify(key: &[u8], message: &[u8], signature: &[u8]) -> Res<()> {
    let signature = BASE64_STANDARD.decode(signature.trim_ascii()).map_err(|_| BAD_SIGNATURE)?;
    let key = UnparsedPublicKey::new(&ED25519, key);
    key.verify(message, &signature).map_err(|_| BAD_SIGNATURE.into())
}

fn sum_of(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (sum, name) = line.split_once(char::is_whitespace)?;
        let valid = sum.len() == 64 && sum.bytes().all(|byte| byte.is_ascii_hexdigit());
        (valid && name.trim_start_matches([' ', '*']) == file).then(|| sum.to_lowercase())
    })
}

/// Pesan commit menjadi daftar perubahan yang enak dibaca.
fn summarize(changes: &str) -> String {
    let lines = changes.lines().filter_map(|line| {
        let line = line.strip_prefix("- ")?;
        let line = line.rsplit_once(" (").map_or(line, |(text, _)| text);
        let (kind, text) = line.split_once(": ").unwrap_or(("", line));
        let kind = kind.split(['(', '!']).next().unwrap_or_default();
        if matches!(kind, "docs" | "ci" | "test" | "chore" | "build") {
            return None;
        }
        let mut letters = text.chars();
        let first = letters.next()?.to_uppercase();
        Some(format!("• {first}{}", letters.as_str()))
    });
    lines.take(MAX_CHANGES).collect::<Vec<_>>().join("\n")
}

#[cfg(target_os = "linux")]
const PROGRAM: &str = "/usr/bin/spotify-rust";

/// Dijalankan sebagai root. Berkasnya disalin dan diperiksa lagi di folder milik root,
/// supaya program lain tidak bisa menukarnya setelah diperiksa aplikasi.
#[cfg(target_os = "linux")]
const INSTALL_DEB: &str = r#"set -e
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
cp -- "$1" "$folder/spotify-rust.deb"
echo "$2  $folder/spotify-rust.deb" | sha256sum --check --status
chmod 755 "$folder"
chmod 644 "$folder/spotify-rust.deb"
DEBIAN_FRONTEND=noninteractive apt-get install -y "$folder/spotify-rust.deb""#;

/// Memasang sebisanya selagi aplikasi masih berjalan. Di Windows, programnya baru bisa
/// diganti setelah aplikasi ditutup; lihat `relaunch`.
fn install(package: &Package, file: &Path, release: &Release) -> Res<()> {
    match package {
        #[cfg(target_os = "linux")]
        Package::Deb => {
            let status = Command::new("pkexec")
                .args(["/bin/sh", "-c", INSTALL_DEB, "spotify-rust"])
                .arg(file)
                .arg(&release.sha256)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .status();
            match status {
                Ok(status) if status.success() => Ok(()),
                // Jendela kata sandinya ditutup.
                Ok(status) if status.code() == Some(126) => {
                    Err(msg("Pemasangan dibatalkan").into())
                }
                _ => {
                    Err(msg("Pembaruan gagal dipasang. Unduh installernya dari halaman rilis.")
                        .into())
                }
            }
        }
        #[cfg(target_os = "macos")]
        Package::Bundle(bundle) => {
            let _ = release;
            replace_bundle(file, bundle).map_err(|error| {
                eprintln!("[PEMBARUAN] {error}");
                msg("Pembaruan gagal dipasang. Unduh installernya dari halaman rilis.").into()
            })
        }
        #[cfg(windows)]
        Package::Setup => {
            let _ = (file, release);
            Ok(())
        }
    }
}

#[cfg(target_os = "macos")]
fn replace_bundle(image: &Path, bundle: &Path) -> Res<()> {
    let run = |program: &str, flags: &[&str], paths: &[&Path]| -> Res<()> {
        let mut command = Command::new(program);
        let status = command.args(flags).args(paths).stdout(Stdio::null()).status()?;
        if status.success() { Ok(()) } else { Err(format!("{program}: {status}").into()) }
    };
    let mount = image.with_extension("isi");
    fs::create_dir_all(&mount)?;
    run("hdiutil", &["attach", "-nobrowse", "-readonly", "-mountpoint"], &[&mount, image])?;
    // Disalin ke folder yang sama dulu, supaya penggantiannya hanya mengganti nama.
    let (new, old) = (bundle.with_extension("baru"), bundle.with_extension("lama"));
    let _ = (fs::remove_dir_all(&new), fs::remove_dir_all(&old));
    let copied = run("ditto", &[], &[&mount.join("Spotify Rust.app"), &new])
        .and_then(|()| run("codesign", &["--verify", "--strict"], &[&new]));
    let _ = run("hdiutil", &["detach"], &[&mount]);
    let replaced = copied.and_then(|()| {
        fs::rename(bundle, &old)?;
        if let Err(error) = fs::rename(&new, bundle) {
            fs::rename(&old, bundle)?;
            return Err(error.into());
        }
        Ok(())
    });
    let _ = (fs::remove_dir_all(&new), fs::remove_dir_all(&old));
    replaced
}

/// Membuka versi baru. Dipanggil paling akhir, setelah Soloist berhenti.
pub fn relaunch(release: &Release) -> io::Result<()> {
    let Some(package) = package_at_start() else { return Ok(()) };
    let mut command = match package {
        #[cfg(target_os = "linux")]
        Package::Deb => Command::new(PROGRAM),
        #[cfg(target_os = "macos")]
        Package::Bundle(bundle) => {
            let mut command = Command::new("open");
            command.arg("-n").arg(bundle);
            command
        }
        #[cfg(windows)]
        Package::Setup => {
            let mut command = Command::new(folder().join(&release.file));
            // /buka=1 membuka aplikasinya lagi; lihat installer.iss.
            command.args([
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/CURRENTUSER",
                "/buka=1",
            ]);
            command
        }
    };
    #[cfg(not(windows))]
    let _ = release;
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop)
}

/// Dibaca sekali di awal: setelah diperbarui, lokasi program yang berjalan sudah berubah.
fn package_at_start() -> Option<&'static Package> {
    static PACKAGE: std::sync::OnceLock<Option<Package>> = std::sync::OnceLock::new();
    PACKAGE.get_or_init(package).as_ref()
}

fn folder() -> PathBuf {
    data_dir().join("update")
}

fn send(event: Event) {
    let _ = slint::invoke_from_event_loop(|| crate::app::with_app(|app| app.on_update(event)));
}

fn describe(error: &dyn std::error::Error) -> String {
    tr(&error.to_string())
}

impl App {
    /// Menyiapkan pemeriksaan; installer lama yang sudah dipakai dihapus.
    pub fn start_updates(&self, window: &ui::App) {
        let supported = package_at_start().is_some();
        window.global::<ui::Updater>().set_supported(supported);
        if supported && !secrets::testing() {
            let _ = fs::remove_dir_all(folder());
            self.updater.borrow_mut().next_check = Some(now_ms() + FIRST_CHECK_MS);
        }
    }

    /// Dipanggil tiap detik.
    pub fn tick_updates(&self) {
        let Some(window) = self.window.upgrade() else { return };
        let global = window.global::<ui::Updater>();
        let due = self.updater.borrow().next_check.is_some_and(|at| at <= now_ms());
        if due {
            self.updater.borrow_mut().next_check = Some(now_ms() + CHECK_MS);
            if global.get_automatic() {
                self.start_check(false);
            }
        }
        let overlay = window.global::<ui::Overlay>();
        let free = overlay.get_kind() == ui::OverlayKind::None
            && window.global::<ui::Setup>().get_step() == ui::SetupStep::None
            && !window.global::<ui::Shell>().get_mini()
            && window.window().is_visible();
        if free && std::mem::take(&mut self.updater.borrow_mut().prompt) {
            overlay.set_kind(ui::OverlayKind::Update);
        }
    }

    pub fn check_updates(&self) {
        self.start_check(true);
    }

    fn start_check(&self, asked: bool) {
        let Some(window) = self.window.upgrade() else { return };
        let global = window.global::<ui::Updater>();
        use ui::UpdateState::{Checking, Downloading, Installing};
        if matches!(global.get_state(), Checking | Downloading | Installing) {
            return;
        }
        self.updater.borrow_mut().asked = asked;
        global.set_state(Checking);
        std::thread::spawn(|| {
            send(match OFFICIAL.check(env!("CARGO_PKG_VERSION")) {
                Ok(Some(release)) => Event::Found(release),
                Ok(None) => Event::Current,
                Err(error) => Event::CheckFailed(describe(&*error)),
            });
        });
    }

    pub fn install_update(&self) {
        let Some(window) = self.window.upgrade() else { return };
        let Some(release) = self.updater.borrow().release.clone() else { return };
        let Some(package) = package_at_start() else { return };
        let global = window.global::<ui::Updater>();
        use ui::UpdateState::{Checking, Downloading, Installing};
        if matches!(global.get_state(), Checking | Downloading | Installing) {
            return;
        }
        global.set_progress(0.0);
        global.set_state(Downloading);
        std::thread::spawn(move || {
            let result = fs::create_dir_all(folder()).map_err(Into::into).and_then(|()| {
                let file =
                    OFFICIAL.download(&release, &folder(), &|done| send(Event::Progress(done)))?;
                send(Event::Installing);
                install(package, &file, &release)
            });
            send(match result {
                Ok(()) => Event::Installed,
                Err(error) => Event::InstallFailed(describe(&*error)),
            });
        });
    }

    pub fn skip_update(&self) {
        let Some(window) = self.window.upgrade() else { return };
        if let Some(release) = self.updater.borrow().release.as_ref() {
            window.global::<ui::Updater>().set_skipped(release.version.as_str().into());
        }
    }

    fn on_update(&self, event: Event) {
        let Some(window) = self.window.upgrade() else { return };
        let global = window.global::<ui::Updater>();
        let asked = self.updater.borrow().asked;
        match event {
            Event::Current => global.set_state(ui::UpdateState::Current),
            Event::Found(release) => {
                global.set_version(release.version.as_str().into());
                global.set_changes(release.changes.as_str().into());
                global.set_state(ui::UpdateState::Available);
                let mut updater = self.updater.borrow_mut();
                updater.prompt = asked || global.get_skipped() != release.version.as_str();
                updater.release = Some(release);
            }
            Event::CheckFailed(error) => {
                eprintln!("[PEMBARUAN] gagal diperiksa: {error}");
                global.set_state(ui::UpdateState::Idle);
                if asked {
                    self.notify(&error);
                }
            }
            Event::Progress(done) => global.set_progress(done),
            Event::Installing => global.set_state(ui::UpdateState::Installing),
            Event::Installed => {
                self.relaunch.replace(self.updater.borrow().release.clone());
                let _ = slint::quit_event_loop();
            }
            Event::InstallFailed(error) => {
                global.set_error(error.into());
                global.set_state(ui::UpdateState::Failed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{Ed25519KeyPair, KeyPair},
    };
    use std::{
        collections::HashMap,
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };

    /// Server rilis tiruan; hasilnya alamatnya.
    fn serve(files: HashMap<String, Vec<u8>>, latest: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let page = format!("{address}/tag/v{latest}");
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let line = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let path = line.split(' ').nth(1).unwrap();
                let (status, extra, body) = match files.get(path) {
                    _ if path == "/latest" => {
                        ("302 Found", format!("Location: {page}\r\n"), &[][..])
                    }
                    Some(body) => ("200 OK", String::new(), &body[..]),
                    None => ("404 Not Found", String::new(), &[][..]),
                };
                let length = body.len();
                let head = format!(
                    "HTTP/1.1 {status}\r\n{extra}Content-Length: {length}\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
            }
        });
        address
    }

    #[test]
    fn hanya_rilis_bertanda_tangan_yang_diterima() {
        let random = SystemRandom::new();
        let pair =
            Ed25519KeyPair::from_pkcs8(Ed25519KeyPair::generate_pkcs8(&random).unwrap().as_ref())
                .unwrap();
        let key = pair.public_key().as_ref();
        let Some(file) = file_name("9.1.0") else { return };
        let (program, changes) = (b"isi installer".to_vec(), "- feat(a): fitur baru (abc123)\n");
        let sums = format!(
            "{}  {CHANGES}\n{}  {file}\n",
            hex(&Sha256::digest(changes)),
            hex(&Sha256::digest(&program))
        );
        let signature = BASE64_STANDARD.encode(pair.sign(sums.as_bytes())) + "\n";
        let files = |sums: &str, program: &[u8]| {
            HashMap::from([
                (format!("/download/v9.1.0/{SUMS}"), sums.as_bytes().to_vec()),
                (format!("/download/v9.1.0/{SUMS}.sig"), signature.clone().into_bytes()),
                (format!("/download/v9.1.0/{CHANGES}"), changes.as_bytes().to_vec()),
                (format!("/download/v9.1.0/{file}"), program.to_vec()),
            ])
        };
        let folder = env::temp_dir().join(format!("uji-pembaruan-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();

        let releases = &serve(files(&sums, &program), "9.1.0");
        let source = Source { releases, key };
        assert_eq!(source.check("9.1.0").unwrap(), None);
        assert_eq!(source.check("10.0.0").unwrap(), None);
        let release = source.check("9.0.9").unwrap().unwrap();
        assert_eq!((release.version.as_str(), release.changes.as_str()), ("9.1.0", "• Fitur baru"));
        let saved = source.download(&release, &folder, &|_| {}).unwrap();
        assert_eq!(fs::read(&saved).unwrap(), program);

        // Kunci lain, daftar yang diubah, dan installer yang ditukar semuanya ditolak.
        assert!(Source { releases, key: KEY }.check("9.0.9").is_err());
        let releases = &serve(files(&sums.replace('a', "b"), &program), "9.1.0");
        assert!(Source { releases, key }.check("9.0.9").is_err());
        let releases = &serve(files(&sums, b"installer palsu"), "9.1.0");
        assert!(Source { releases, key }.download(&release, &folder, &|_| {}).is_err());
        assert!(!saved.exists());
        // Rilis lama yang disajikan sebagai versi baru tidak memuat nama berkasnya.
        let renamed = files(&sums, &program)
            .into_iter()
            .map(|(path, body)| (path.replace("v9.1.0", "v9.2.0"), body))
            .collect();
        let releases = &serve(renamed, "9.2.0");
        assert_eq!(Source { releases, key }.check("9.0.9").unwrap(), None);
        fs::remove_dir_all(folder).unwrap();
    }

    /// Ditandatangani openssl dengan kunci rahasia di GitHub Secrets.
    #[test]
    fn kunci_cocok_dengan_workflow_rilis() {
        let signature = b"qzfMsKgHxx6rFoo2/klx9kX/gjw1LQU0D/tyj5rqmdgMRcXz7aV/U8Yv3LTBJZBZZt1O+H46diEBfMXTxCruAw==";
        assert!(verify(KEY, b"spotify-rust: uji tanda tangan\n", signature).is_ok());
        assert!(verify(KEY, b"spotify-rust: uji tanda tangan", signature).is_err());
    }

    #[test]
    fn membaca_versi_dan_perubahan() {
        assert!(parse("0.10.0") > parse("0.9.12"));
        for wrong in ["1.2", "1.2.3.4", "1.2.x", "../1.2.3", "1.+2.3", ""] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
        let changes = "- feat(ui): tray (dan mini) (a1b2c3d)\n- docs(readme): x (b)\nlain\n- fix(x)!: y (c)\n";
        assert_eq!(summarize(changes), "• Tray (dan mini)\n• Y");
    }

    /// Skrip root diuji dengan apt-get tiruan.
    #[cfg(target_os = "linux")]
    #[test]
    fn skrip_root_memeriksa_berkasnya_lagi() {
        use std::os::unix::fs::PermissionsExt;
        let folder = env::temp_dir().join(format!("uji-deb-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (apt, deb) = (folder.join("apt-get"), folder.join("a b.deb"));
        fs::write(&apt, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&apt, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(&deb, "isi").unwrap();
        let run = |sum: &str| {
            let path = format!("{}:/usr/bin:/bin", folder.display());
            let script = ["-c", INSTALL_DEB, "spotify-rust"];
            let mut command = Command::new("/bin/sh");
            command.args(script).arg(&deb).arg(sum).env("PATH", path);
            command.status().unwrap().success()
        };
        assert!(run(&hex(&Sha256::digest("isi"))));
        assert!(!run(&hex(&Sha256::digest("lain"))));
        fs::remove_dir_all(folder).unwrap();
    }
}
