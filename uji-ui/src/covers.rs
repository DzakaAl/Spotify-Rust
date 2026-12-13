//! Sampul dari CDN Spotify: diunduh di thread lain, disimpan secukupnya di RAM.
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::{
    cell::RefCell,
    collections::{HashSet, VecDeque},
    rc::Rc,
    sync::mpsc::{Sender, channel},
    time::Duration,
};

type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// Alamat sampul dan ukuran tampilnya dalam piksel.
pub type Key = (String, u32);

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
        if key.0.starts_with("https://i.scdn.co/image/") && store.requested.insert(key.clone()) {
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

fn load(agent: &ureq::Agent, (url, size): &Key) -> Result<Pixels, Box<dyn std::error::Error>> {
    let mut response = agent.get(url).call()?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_vec()?;
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg)?
        .resize_exact(*size, *size, image::imageops::FilterType::Triangle)
        .into_rgba8();
    let mut pixels = Pixels::clone_from_slice(image.as_raw(), *size, *size);
    round(&mut pixels);
    Ok(pixels)
}

/// Sudut membulat: 4 piksel, atau 8 untuk sampul besar, sesuai panduan Spotify.
pub fn round(pixels: &mut Pixels) {
    let size = pixels.width() as usize;
    let radius = if size > 200 { 8.0 } else { 4.0 };
    let edge = |at: usize| (radius - at.min(size - 1 - at) as f32 - 0.5).max(0.0);
    for (i, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let distance = edge(i % size).hypot(edge(i / size));
        pixel.a = ((radius - distance + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
    }
}

pub fn image(pixels: Pixels) -> Image {
    Image::from_rgba8(pixels)
}
