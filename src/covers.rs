//! Sampul dari CDN Spotify: diunduh di thread lain, disimpan secukupnya di RAM.
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    rc::Rc,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

type Pixels = SharedPixelBuffer<Rgba8Pixel>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub url: String,
    /// Ukuran tampil dalam piksel.
    pub size: u32,
    /// Foto profil dipotong bulat; sampul tidak boleh.
    pub circle: bool,
}

/// Hanya CDN gambar Spotify yang boleh diunduh.
fn allowed(url: &str) -> bool {
    let host = url.strip_prefix("https://").and_then(|rest| rest.split('/').next());
    host.is_some_and(|host| host.ends_with(".scdn.co") || host.ends_with(".spotifycdn.com"))
}

/// Batas RAM untuk semua sampul yang disimpan.
const LIMIT: usize = 8 * 1024 * 1024;
/// Unduhan bersamaan, supaya satu gambar yang lambat tidak menahan yang lain.
const WORKERS: usize = 3;
/// Setelah gagal sebanyak ini, gambar baru diminta lagi saat ditampilkan ulang.
const ATTEMPTS: u32 = 3;

struct Store {
    images: VecDeque<(Key, Pixels)>,
    /// Sedang diunduh, dengan jumlah kegagalannya sejauh ini.
    requested: HashMap<Key, u32>,
    queue: Sender<Key>,
    on_load: Rc<dyn Fn(&Key)>,
}

thread_local!(static STORE: RefCell<Option<Store>> = const { RefCell::new(None) });

/// Menyiapkan pengunduh; `on_load` dipanggil di thread UI saat sampul siap.
pub fn start(on_load: impl Fn(&Key) + 'static) {
    let (queue, requests) = channel::<Key>();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .https_only(true)
        .build()
        .into();
    let requests = Arc::new(Mutex::new(requests));
    for _ in 0..WORKERS {
        let (agent, requests) = (agent.clone(), requests.clone());
        std::thread::spawn(move || {
            while let Some(key) = next(&requests) {
                let _ = match load(&agent, &key) {
                    Ok(pixels) => slint::invoke_from_event_loop(move || loaded(key, pixels)),
                    Err(error) => {
                        eprintln!("[SAMPUL] gagal dimuat: {error}");
                        slint::invoke_from_event_loop(move || failed(key))
                    }
                };
            }
        });
    }
    install(queue, on_load);
}

fn next(requests: &Mutex<Receiver<Key>>) -> Option<Key> {
    requests.lock().ok()?.recv().ok()
}

fn install(queue: Sender<Key>, on_load: impl Fn(&Key) + 'static) {
    let store = Store {
        images: VecDeque::new(),
        requested: HashMap::new(),
        queue,
        on_load: Rc::new(on_load),
    };
    STORE.with_borrow_mut(|slot| *slot = Some(store));
}

/// Sampul jika sudah ada; jika belum, diminta dan `None` dikembalikan.
pub fn get(key: &Key) -> Option<Pixels> {
    STORE.with_borrow_mut(|slot| {
        let store = slot.as_mut()?;
        if let Some(at) = store.images.iter().position(|(id, _)| id == key) {
            let entry = store.images.remove(at)?;
            let pixels = entry.1.clone();
            store.images.push_back(entry);
            return Some(pixels);
        }
        if allowed(&key.url) && !store.requested.contains_key(key) {
            store.requested.insert(key.clone(), 0);
            let _ = store.queue.send(key.clone());
        }
        None
    })
}

fn loaded(key: Key, pixels: Pixels) {
    let on_load = STORE.with_borrow_mut(|slot| {
        let store = slot.as_mut()?;
        store.requested.remove(&key);
        store.images.push_back((key.clone(), pixels));
        let mut size: usize = store.images.iter().map(|(_, p)| p.as_bytes().len()).sum();
        while size > LIMIT
            && let Some((_, old)) = store.images.pop_front()
        {
            size -= old.as_bytes().len();
        }
        Some(store.on_load.clone())
    });
    if let Some(on_load) = on_load {
        on_load(&key);
    }
}

/// Dicoba lagi setelah 2 lalu 4 detik; gangguan jaringan biasanya hanya sebentar.
fn failed(key: Key) {
    let failures = STORE.with_borrow_mut(|slot| {
        let requested = &mut slot.as_mut()?.requested;
        let failures = requested.get_mut(&key)?;
        *failures += 1;
        if *failures < ATTEMPTS {
            return Some(*failures);
        }
        requested.remove(&key);
        None
    });
    if let Some(failures) = failures {
        slint::Timer::single_shot(Duration::from_secs(1 << failures), move || {
            STORE.with_borrow(|slot| slot.as_ref().map(|store| store.queue.send(key)));
        });
    }
}

fn load(agent: &ureq::Agent, key: &Key) -> Result<Pixels, Box<dyn std::error::Error>> {
    let mut response = agent.get(&key.url).call()?;
    let bytes = response.body_mut().with_config().limit(2 * 1024 * 1024).read_to_vec()?;
    let image = image::load_from_memory(&bytes)?;
    let filter = image::imageops::FilterType::Triangle;
    let image = if key.circle {
        image.resize_to_fill(key.size, key.size, filter)
    } else {
        image.resize_exact(key.size, key.size, filter)
    };
    let mut pixels = Pixels::clone_from_slice(image.into_rgba8().as_raw(), key.size, key.size);
    if key.circle {
        round_by(&mut pixels, key.size as f32 / 2.0);
    } else {
        round(&mut pixels);
    }
    Ok(pixels)
}

/// Sudut sampul: 4 piksel, atau 8 untuk sampul besar, sesuai panduan Spotify.
pub fn round(pixels: &mut Pixels) {
    let radius = if pixels.width() > 200 { 8.0 } else { 4.0 };
    round_by(pixels, radius);
}

fn round_by(pixels: &mut Pixels, radius: f32) {
    let size = pixels.width() as usize;
    let edge = |at: usize| (radius - at.min(size - 1 - at) as f32 - 0.5).max(0.0);
    for (i, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let distance = edge(i % size).hypot(edge(i / size));
        pixel.a = ((radius - distance + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
    }
}

/// Warna utama sampul: rata-rata yang condong ke warna pekat, dengan terang dibatasi
/// supaya teks putih tetap terbaca.
pub fn tint(pixels: &Pixels) -> slint::Color {
    let mut sum = [0.0f32; 3];
    let mut total = 0.0;
    for pixel in pixels.as_slice() {
        let color = [pixel.r, pixel.g, pixel.b].map(f32::from);
        let (high, low) =
            (color.into_iter().fold(0.0, f32::max), color.into_iter().fold(255.0, f32::min));
        let weight = 1.0 + (high - low) / 16.0;
        total += weight;
        sum.iter_mut().zip(color).for_each(|(sum, value)| *sum += value * weight);
    }
    let [r, g, b] = sum.map(|value| value / total.max(1.0));
    let light = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let scale = (light.clamp(28.0, 70.0) / light.max(1.0)).min(4.0);
    let [r, g, b] = [r, g, b].map(|value| (value * scale).min(255.0) as u8);
    slint::Color::from_rgb_u8(r, g, b)
}

/// Warna aksen: rona yang paling menonjol di sampul, dibuat cukup terang untuk teks
/// hitam di atasnya dan untuk latar gelap aplikasi.
pub fn accent(pixels: &Pixels) -> slint::Color {
    const HUES: usize = 24;
    let mut weights = [0.0f32; HUES];
    let mut sums = [[0.0f32; 3]; HUES];
    let mut colored = 0.0;
    for pixel in pixels.as_slice() {
        let color = [pixel.r, pixel.g, pixel.b].map(|value| f32::from(value) / 255.0);
        let (hue, saturation, value) = hsv(color);
        let weight = saturation * saturation * value;
        let slot = (hue / 360.0 * HUES as f32) as usize % HUES;
        weights[slot] += weight;
        colored += weight;
        sums[slot].iter_mut().zip(color).for_each(|(sum, value)| *sum += value * weight);
    }
    // Sampul hitam putih memakai abu-abu terang.
    if colored / (pixels.as_slice().len().max(1) as f32) < 0.01 {
        return slint::Color::from_rgb_u8(214, 214, 214);
    }
    let best = (0..HUES).max_by(|a, b| weights[*a].total_cmp(&weights[*b])).unwrap_or(0);
    let (hue, saturation, _) = hsv(sums[best].map(|sum| sum / weights[best]));
    let mut color = rgb(hue, saturation.clamp(0.45, 0.85), 0.92);
    // Biru dan merah pekat terlalu gelap, jadi dicampur putih sampai terbaca.
    while luminance(color) < 0.36 {
        color = color.map(|value| value + (1.0 - value) * 0.08);
    }
    let [r, g, b] = color.map(|value| (value * 255.0).round() as u8);
    slint::Color::from_rgb_u8(r, g, b)
}

fn hsv([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let range = high - low;
    if range <= f32::EPSILON {
        return (0.0, 0.0, high);
    }
    let sector = if high == r {
        ((g - b) / range).rem_euclid(6.0)
    } else if high == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    (sector * 60.0, range / high, high)
}

fn rgb(hue: f32, saturation: f32, value: f32) -> [f32; 3] {
    [5.0, 3.0, 1.0].map(|offset: f32| {
        let k = (offset + hue / 60.0) % 6.0;
        value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0)
    })
}

/// Terang relatif menurut WCAG.
fn luminance(color: [f32; 3]) -> f32 {
    let [r, g, b] = color.map(|value| {
        if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Sampul Lagu yang Disukai: gradasi ungu dengan hati putih.
pub fn liked(size: u32) -> Pixels {
    let mut pixels = Pixels::new(size, size);
    let side = size as f32;
    for (i, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let (column, row) = ((i as u32 % size) as f32 + 0.5, (i as u32 / size) as f32 + 0.5);
        let at = (column + row) / (2.0 * side);
        let mix = |from: f32, to: f32| from + (to - from) * at;
        let back = [mix(69.0, 196.0), mix(10.0, 239.0), mix(245.0, 217.0)];
        // Kurva hati (x² + y² - 1)³ - x²y³ < 0, diperiksa di 16 titik supaya tepinya halus.
        let inside = (0..16).filter(|sample| {
            let offset = |step: usize| step as f32 / 4.0 - 0.375;
            let x = ((column + offset(sample % 4)) / side - 0.5) * 5.6;
            let y = (0.52 - (row + offset(sample / 4)) / side) * 5.6;
            (x * x + y * y - 1.0).powi(3) < x * x * y.powi(3)
        });
        let edge = inside.count() as f32 / 16.0;
        let [r, g, b] = back.map(|value| (value + (255.0 - value) * edge) as u8);
        *pixel = Rgba8Pixel::new(r, g, b, 255);
    }
    round(&mut pixels);
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hanya_mengunduh_dari_cdn_spotify() {
        assert!(allowed("https://i.scdn.co/image/a"));
        assert!(allowed("https://image-cdn-ak.spotifycdn.com/image/a"));
        for url in [
            "",
            "http://i.scdn.co/a",
            "https://jahat.com/i.scdn.co",
            "https://i.scdn.co.jahat.com/a",
        ] {
            assert!(!allowed(url));
        }
    }

    #[test]
    fn aksen_terbaca_dan_serona_dengan_sampul() {
        let fill = |r, g, b| {
            let mut pixels = Pixels::new(8, 8);
            pixels.make_mut_slice().fill(Rgba8Pixel::new(r, g, b, 255));
            accent(&pixels)
        };
        for (r, g, b) in [(10, 10, 120), (120, 0, 0), (20, 90, 30), (250, 240, 20), (128, 128, 128)]
        {
            let color = fill(r, g, b);
            let values = [color.red(), color.green(), color.blue()].map(|v| f32::from(v) / 255.0);
            assert!(luminance(values) >= 0.35, "{color:?}");
        }
        let blue = fill(10, 10, 120);
        assert!(blue.blue() > blue.red() && blue.blue() > blue.green());
        let red = fill(120, 0, 0);
        assert!(red.red() > red.green() && red.red() > red.blue());
    }

    #[test]
    fn sampul_yang_gagal_diminta_lagi() {
        let (queue, requests) = channel();
        install(queue, |_| {});
        let key = Key { url: "https://i.scdn.co/image/a".into(), size: 64, circle: false };
        assert!(get(&key).is_none() && get(&key).is_none());
        assert_eq!(requests.try_iter().count(), 1);
        (0..ATTEMPTS).for_each(|_| failed(key.clone()));
        assert!(get(&key).is_none());
        assert_eq!(requests.try_iter().count(), 1);
    }
}
