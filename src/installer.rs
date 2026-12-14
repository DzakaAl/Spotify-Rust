//! Mengunduh Soloist dari server resmi Spotify. Programnya tidak boleh ikut dibagikan
//! bersama aplikasi ini, jadi tiap komputer mengambil salinannya sendiri.
use crate::i18n::msg;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
    time::{Duration, SystemTime},
};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

const SERVER: &str = "https://soloist-builds.spotifycdn.com/";
const SIZE_LIMIT: u64 = 100 * 1024 * 1024;
/// Build Soloist berlaku 90 hari, jadi diperbarui sebelum itu.
const MAX_AGE: Duration = Duration::from_secs(60 * 24 * 60 * 60);

fn archive() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "soloist_release_x86_64.tar.gz",
        ("linux", "aarch64") => "soloist_release_arm64.tar.gz",
        ("linux", "arm") => "soloist_release_arm32.tar.gz",
        ("macos", "aarch64") => "soloist_release_osx_arm64.tar.gz",
        ("windows", "x86_64") => "soloist_release_windows_x86_64.zip",
        _ => return None,
    })
}

/// Waktunya mengambil build yang lebih baru.
pub fn outdated(program: &Path) -> bool {
    let modified = program.metadata().and_then(|info| info.modified());
    modified.is_ok_and(|at| SystemTime::now().duration_since(at).is_ok_and(|age| age > MAX_AGE))
}

/// Mengunduh lalu mengganti `program`. `progress` menerima nilai 0 sampai 1.
pub fn install(program: &Path, progress: &dyn Fn(f32)) -> Res<()> {
    let archive = archive().ok_or(msg("Soloist belum tersedia untuk jenis komputer ini"))?;
    let folder = program.parent().ok_or("folder Soloist tidak dikenali")?;
    fs::create_dir_all(folder)?;
    let download = Temporary(folder.join("soloist.unduhan"));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .into();
    fetch(&agent, &format!("{SERVER}{archive}"), &download.0, progress)?;
    let unpacked = Temporary(folder.join("soloist.baru"));
    extract(&download.0, &unpacked.0)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&unpacked.0, fs::Permissions::from_mode(0o755))?;
    }
    fs::rename(&unpacked.0, program)?;
    Ok(())
}

/// Berkas sementara, dihapus walaupun prosesnya gagal.
struct Temporary(std::path::PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn fetch(agent: &ureq::Agent, url: &str, target: &Path, progress: &dyn Fn(f32)) -> Res<()> {
    let mut response = agent.get(url).call()?;
    let total = response.body().content_length().unwrap_or(0);
    if total > SIZE_LIMIT {
        return Err(msg("Ukuran unduhan tidak wajar").into());
    }
    let mut body = response.body_mut().with_config().limit(SIZE_LIMIT).reader();
    let mut file = File::create(target)?;
    let (mut buffer, mut done, mut shown) = (vec![0; 64 * 1024], 0u64, 0.0f32);
    loop {
        let count = body.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        file.write_all(&buffer[..count])?;
        done += count as u64;
        let now = done as f32 / total.max(1) as f32;
        if now - shown >= 0.01 {
            shown = now;
            progress(now.min(1.0));
        }
    }
    file.flush()?;
    if total > 0 && done != total {
        return Err(msg("Unduhan terputus").into());
    }
    Ok(())
}

/// Hanya berkas programnya yang diambil, jadi path lain di dalam arsip tidak berpengaruh.
#[cfg(not(windows))]
fn extract(archive: &Path, target: &Path) -> Res<()> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(File::open(archive)?));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let is_program = entry.path()?.file_name().is_some_and(|name| name == "soloist");
        if is_program && entry.header().entry_type().is_file() {
            return save(&mut entry, target);
        }
    }
    Err(msg("Program Soloist tidak ada di dalam unduhan").into())
}

#[cfg(windows)]
fn extract(archive: &Path, target: &Path) -> Res<()> {
    let mut archive = zip::ZipArchive::new(File::open(archive)?)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.name().rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
        if entry.is_file() && name == "soloist.exe" {
            return save(&mut entry, target);
        }
    }
    Err(msg("Program Soloist tidak ada di dalam unduhan").into())
}

fn save(entry: &mut dyn Read, target: &Path) -> Res<()> {
    let size = io::copy(&mut entry.take(SIZE_LIMIT), &mut File::create(target)?)?;
    if size == SIZE_LIMIT { Err("ukuran program tidak wajar".into()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "mengunduh dari internet"]
    fn mengunduh_program_yang_bisa_dijalankan() {
        let folder = std::env::temp_dir().join(format!("uji-soloist-{}", std::process::id()));
        let program = folder.join(format!("soloist{}", std::env::consts::EXE_SUFFIX));
        install(&program, &|_| {}).unwrap();
        let output = std::process::Command::new(&program).arg("--version").output().unwrap();
        assert!(String::from_utf8_lossy(&output.stdout).starts_with("soloist "));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        assert!(!outdated(&program));
        fs::remove_dir_all(folder).unwrap();
    }
}
