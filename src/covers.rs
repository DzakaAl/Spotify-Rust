//! Sampul dari CDN Spotify: diunduh di thread lain, disimpan secukupnya di RAM.
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::{
    cell::RefCell,
    collections::{HashSet, VecDeque},
    rc::Rc,
    sync::mpsc::{Sender, channel},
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
const LIMIT: usize = 4 * 1024 * 1024;

struct Store {
    images: VecDeque<(Key, Pixels)>,
    /// Sedang diunduh atau gagal, jadi tidak diminta berulang.
    requested: HashSet<Key>,
    queue: Sender<Key>,
    on_load: Rc<dyn Fn(&Key)>,
}

thread_local!(static STORE: RefCell<Option<Store>> = const { RefCell::new(None) });

/// Menyiapkan pengunduh; `on_load` dipanggil di thread UI saat sampul siap.
pub fn start(on_load: impl Fn(&Key) + 'static) {
    let (queue, requests) = channel::<Key>();
    std::thread::spawn(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .https_only(true)
            .build()
            .into();
        for key in requests {
            match load(&agent, &key) {
                Ok(pixels) => {
                    let _ = slint::invoke_from_event_loop(move || loaded(key, pixels));
                }
                Err(error) => eprintln!("[SAMPUL] gagal dimuat: {error}"),
            }
        }
    });
    let store = Store {
        images: VecDeque::new(),
        requested: HashSet::new(),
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
        if allowed(&key.url) && store.requested.insert(key.clone()) {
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

fn load(agent: &ureq::Agent, key: &Key) -> Result<Pixels, Box<dyn std::error::Error>> {
    let mut response = agent.get(&key.url).call()?;
    let bytes = response.body_mut().with_config().limit(2 * 1024 * 1024).read_to_vec()?;
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg)?;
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
    use super::allowed;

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
}
