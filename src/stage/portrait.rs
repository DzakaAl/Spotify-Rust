//! Memotret panggung tanpa membuka jendela, untuk memeriksa rancangan. Hanya saat uji.
//!
//! - `--panggung-potret <folder> [tema [jenis]]`: lembar contoh. Jenisnya `penuh`, `tegak`,
//!   `berdampingan`, `atasbawah`, `peralihan`, `bagian`, atau `dua` (dua layar berbeda ukuran).
//!   `susunan` semua susunan tema itu di tiap tata letak, `variasi` ke-100 variasinya di tengah
//!   gerakan.
//! - `--panggung-potret <folder> <tema> <lagu> <ms> [LxT] [tata]`: satu bingkai penuh.
//! - `--panggung-potret <folder> ukur`: lama menggambar tiap tema dan tata letak di 1920x1080.
//!
//! Semua liriknya karangan sendiri.
use super::{
    draw::Frame,
    engine::{self, Arrangement, FULL, LAYOUTS, SIDE, STACKED, THEMES},
    forms,
    render::{self, Renderer},
    score::{Score, Section},
    text::Fonts,
};
use crate::lyrics::Line;
use image::{RgbaImage, imageops};
use std::{path::Path, time::Instant};

const NAMES: [&str; 5] = ["swiss", "editorial", "sinema", "geometri", "memphis"];

const SONGS: [&[&str]; 4] = [
    &[
        "Jalanan basah memantulkan namamu",
        "Aku berjalan tanpa arah",
        "Jam di stasiun berhenti di angka tiga",
        "Dan kereta terakhir sudah pergi",
        "Nyalakan lampu kota",
        "Biar kita tidak pernah pulang",
        "Kertas tiket basah di saku jaketku",
        "Masih kusimpan suaramu",
        "Nyalakan lampu kota",
        "Biar kita tidak pernah pulang",
        "Pagi datang terlalu cepat malam ini",
        "Nyalakan lampu kota",
    ],
    &[
        "We folded maps into little aeroplanes",
        "And threw them off the roof",
        "Every summer had a different colour",
        "Yours was always yellow",
        "Hold on",
        "Hold on to the loud part of the day",
        "Somebody is calling from the stairwell saying that the afternoon is over but we never listen anyway",
        "Run",
        "Hold on",
        "Hold on to the loud part of the day",
        "Nothing lands where we aim it",
        "And that is fine",
    ],
    &[
        "Pelan",
        "Ombak menghitung mundur",
        "Kau bilang laut tidak pernah lupa",
        "Aku bilang itu cuma alasan",
        "Berlayar berlayar jauh",
        "Sampai tidak ada lagi tepi",
        "Di dermaga kita tinggalkan semua yang berat",
        "Termasuk janji yang tidak sempat ditepati",
        "Berlayar berlayar jauh",
        "Sampai tidak ada lagi tepi",
        "Garam di bibirmu",
        "Angin di namamu",
    ],
    &[
        "夜の街を歩いていく君と二人で",
        "また明日",
        "信号の色が変わるまで待っていた",
        "遠くで電車の音がする",
        "走れ走れ朝が来る前に",
        "走れ走れ朝が来る前に",
    ],
];

fn lines(song: usize) -> Vec<Line> {
    let gaps: [&[u64]; 3] =
        [&[4200, 3600, 4800, 4200], &[3000, 2400, 3600, 3000], &[5200, 4400, 3800, 6000]];
    let mut at = 6_000;
    SONGS[song]
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let line = Line { at, text: (*text).into(), words: Vec::new() };
            at += if text.len() > 80 { 8_000 } else { gaps[song % 3][i % 4] };
            line
        })
        .collect()
}

fn score(song: usize) -> Score {
    let lines = lines(song);
    let duration = lines.last().map_or(0, |l| l.at) + 9_000;
    Score::new(&format!("spotify:track:contoh{song}"), duration, &lines)
}

struct Studio {
    renderer: Renderer,
    fonts: Fonts,
}

impl Studio {
    fn picture(&mut self, frame: &Frame, size: (u32, u32)) -> Option<RgbaImage> {
        RgbaImage::from_raw(size.0, size.1, self.renderer.picture(frame, &mut self.fonts, size)?)
    }

    fn shot(&mut self, theme: u32, score: &Score, t: f32, arr: &Arrangement) -> Option<RgbaImage> {
        let frame = engine::compose_layout(score, &mut self.fonts, theme, arr, t);
        self.picture(&frame, (arr.size.0 as u32, arr.size.1 as u32))
    }

    /// Delapan saat yang mewakili satu lagu: susunan tenang, refrein, dan transisi.
    fn moments(score: &Score) -> Vec<f32> {
        let shots = &score.shots;
        let held = |i: usize, share: f32| {
            let shot = &shots[i.min(shots.len() - 1)];
            shot.start + (shot.end - shot.start) * share
        };
        let sung: Vec<usize> = (0..shots.len()).filter(|i| !shots[*i].silent).collect();
        let chorus: Vec<usize> =
            sung.iter().copied().filter(|i| shots[*i].section == Section::Chorus).collect();
        let at = |n: usize| sung[n % sung.len()];
        let first = chorus.first().copied().unwrap_or(at(4));
        let second = chorus.get(1).copied().unwrap_or(at(5));
        vec![
            held(0, 0.6),
            held(at(0), 0.85),
            held(at(2), 0.85),
            shots[at(3)].start + 170.0,
            held(first, 0.85),
            held(second, 0.82),
            held(at(6), 0.85),
            shots[at(9).min(shots.len() - 1)].start + 190.0,
        ]
    }

    fn save(&self, sheet: RgbaImage, folder: &Path, name: String) -> Option<()> {
        let path = folder.join(name);
        sheet.save(&path).ok()?;
        println!("{}", path.display());
        Some(())
    }

    /// Tiga lagu kali delapan saat, satu tata letak.
    fn sheet(&mut self, theme: u32, folder: &Path, kind: &str) -> Option<()> {
        let name = NAMES[theme as usize];
        let (size, cell, columns, layout, suffix) = match kind {
            "tegak" => ((1080, 1920), (360, 640), 8u32, FULL, "-tegak"),
            "berdampingan" => ((1920, 1080), (640, 360), 4, SIDE, "-berdampingan"),
            "atasbawah" => ((1920, 1080), (640, 360), 4, STACKED, "-atasbawah"),
            _ => ((1920, 1080), (640, 360), 4, FULL, ""),
        };
        let arr = Arrangement::own((size.0 as f32, size.1 as f32), layout, 0);
        let mut sheet = Sheet::new(cell, columns, 24);
        for song in 0..3 {
            let score = score(song);
            for (i, t) in Self::moments(&score).into_iter().enumerate() {
                let full = self.shot(theme, &score, t, &arr)?;
                sheet.put(song as u32 * 8 + i as u32, &full);
            }
        }
        self.save(sheet.image, folder, format!("{name}{suffix}.png"))
    }

    /// Peralihan tata letak: tiap baris satu arah, enam saat.
    fn changes(&mut self, theme: u32, folder: &Path) -> Option<()> {
        let size = (1920.0, 1080.0);
        let score = score(0);
        let turns = [
            (FULL, SIDE),
            (SIDE, STACKED),
            (STACKED, FULL),
            (FULL, STACKED),
            (STACKED, SIDE),
            (SIDE, FULL),
        ];
        let mut sheet = Sheet::new((480, 270), 6, 36);
        let t = Self::moments(&score)[1];
        for (row, (old, new)) in turns.into_iter().enumerate() {
            let (a, b) = (Arrangement::own(size, old, 0), Arrangement::own(size, new, 0));
            for (i, q) in [0.0, 0.2, 0.4, 0.6, 0.8, 1.0].into_iter().enumerate() {
                let frame = engine::compose_change(&score, &mut self.fonts, theme, (&a, &b), q, t);
                let full = self.picture(&frame, (1920, 1080))?;
                sheet.put((row * 6 + i) as u32, &full);
            }
        }
        self.save(sheet.image, folder, format!("{}-peralihan.png", NAMES[theme as usize]))
    }

    /// Enam bagian lagu (baris pembuka, bait, refrein, jembatan, jeda, penutup), tiap tata
    /// letak satu baris.
    fn parts(&mut self, theme: u32, folder: &Path) -> Option<()> {
        let mut score = score(0);
        let order = [
            Section::Opening,
            Section::Verse,
            Section::Chorus,
            Section::Bridge,
            Section::Break,
            Section::Outro,
        ];
        let shot = score.shots.iter().position(|s| !s.silent)?;
        let mut sheet = Sheet::new((480, 270), 6, 18);
        for (i, section) in order.into_iter().enumerate() {
            let mut own = score.shots[shot + 1 + i % 3].clone();
            own.section = section;
            if section == Section::Break {
                own = score.shots[0].clone();
                own.section = section;
            }
            score.shots[shot] = crate::stage::score::Shot { start: 6_000.0, end: 10_000.0, ..own };
            for layout in 0..LAYOUTS {
                let arr = Arrangement::own((1920.0, 1080.0), layout, 0);
                let full = self.shot(theme, &score, score.shots[shot].start + 3_300.0, &arr)?;
                let at = score.shot_at(score.shots[shot].start + 3_300.0);
                debug_assert_eq!(at, shot);
                sheet.put(layout * 6 + i as u32, &full);
            }
        }
        self.save(sheet.image, folder, format!("{}-bagian.png", NAMES[theme as usize]))
    }

    /// Dua layar berbeda ukuran: 1920x1080 dan 1366x768, berjajar lalu bertumpuk.
    fn pair(&mut self, theme: u32, folder: &Path) -> Option<()> {
        let score = score(0);
        let side = [(0, 0, 1920, 1080), (1920, 0, 1366, 768)];
        let stack = [(0, 0, 1920, 1080), (0, 1080, 1366, 768)];
        let canvases = [(1920.0, 1080.0), (1366.0, 768.0)];
        let mut sheet = Sheet::new((480, 270), 4, 16);
        let moments = Self::moments(&score);
        for (row, (screens, layout)) in
            [(side, FULL), (side, SIDE), (stack, STACKED), (side, STACKED)].into_iter().enumerate()
        {
            for (column, t) in [moments[1], moments[4]].into_iter().enumerate() {
                for own in 0..2 {
                    let arr = Arrangement::arrange(&screens, &canvases, own, layout);
                    let full = self.shot(theme, &score, t, &arr)?;
                    sheet.put((row * 4 + column * 2 + own) as u32, &full);
                }
            }
        }
        self.save(sheet.image, folder, format!("{}-dua.png", NAMES[theme as usize]))
    }

    /// Semua susunan sesudah katanya lengkap: satu layar, tegak, atau panel atas bawah.
    fn looks(&mut self, theme: u32, folder: &Path) -> Option<()> {
        let score = score(0);
        let sung: Vec<usize> = (0..score.shots.len()).filter(|i| !score.shots[*i].silent).collect();
        for (size, cell, columns, name) in [
            ((1920, 1080), (480, 270), 5, "susunan"),
            ((1080, 1920), (240, 426), 10, "susunan-tegak"),
            ((1920, 540), (480, 135), 5, "susunan-pendek"),
        ] {
            let arr = Arrangement::own((size.0 as f32, size.1 as f32), FULL, 0);
            let mut sheet = Sheet::new(cell, columns, forms::LOOKS as u32);
            for look in 0..forms::LOOKS {
                let shot = &score.shots[sung[look % sung.len()]];
                let t = shot.start + (shot.end - shot.start) * 0.88;
                let card = (look, look % forms::MOTIONS);
                let frame = engine::compose_card(&score, &mut self.fonts, theme, &arr, t, card);
                sheet.put(look as u32, &self.picture(&frame, size)?);
            }
            self.save(sheet.image, folder, format!("{}-{name}.png", NAMES[theme as usize]))?;
        }
        Some(())
    }

    /// Ke-100 variasi saat kata keduanya datang; satu baris lembar untuk dua susunan.
    fn cards(&mut self, theme: u32, folder: &Path) -> Option<()> {
        let score = score(0);
        let sung: Vec<usize> = (0..score.shots.len()).filter(|i| !score.shots[*i].silent).collect();
        let arr = Arrangement::own((1920.0, 1080.0), FULL, 0);
        let mut sheet = Sheet::new((240, 135), 10, 100);
        for look in 0..forms::LOOKS {
            for motion in 0..forms::MOTIONS {
                let shot = &score.shots[sung[look % sung.len()]];
                let t = shot.start + shot.words[1.min(shot.words.len() - 1)].at + 20.0;
                let card = (look, motion);
                let frame = engine::compose_card(&score, &mut self.fonts, theme, &arr, t, card);
                let full = self.picture(&frame, (1920, 1080))?;
                sheet.put((look * forms::MOTIONS + motion) as u32, &full);
            }
        }
        self.save(sheet.image, folder, format!("{}-variasi.png", NAMES[theme as usize]))
    }

    fn measure(&mut self) -> Option<()> {
        let size = (1920, 1080);
        // Tata letak ke-3 di sini berarti peralihan antar tata letak.
        for (theme, layout) in (0..THEMES as u32).flat_map(|t| (0..=LAYOUTS).map(move |l| (t, l))) {
            let score = score(0);
            let turns = [(FULL, SIDE), (SIDE, STACKED), (STACKED, FULL)];
            let own = |layout| Arrangement::own((1920.0, 1080.0), layout, 0);
            let arr = own(layout % LAYOUTS);
            let target = self.renderer.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = target.create_view(&Default::default());
            let mut total = Vec::new();
            // Seluruh lagu, 60 bingkai per detik dalam potongan yang tersebar.
            for i in 0..360 {
                let t = 4_000.0 + (i / 60) as f32 * 7_900.0 + (i % 60) as f32 * 16.7;
                let begin = Instant::now();
                let frame = if layout < LAYOUTS {
                    engine::compose_layout(&score, &mut self.fonts, theme, &arr, t)
                } else {
                    let (old, new) = turns[i / 120];
                    let pair = (&own(old), &own(new));
                    let q = (i % 60) as f32 / 59.0;
                    engine::compose_change(&score, &mut self.fonts, theme, pair, q, t)
                };
                self.renderer.render(
                    &frame,
                    &mut self.fonts,
                    (1920.0, 1080.0),
                    &view,
                    (0, 0, size.0, size.1),
                    1.0,
                );
                self.renderer.wait();
                total.push(begin.elapsed().as_secs_f32() * 1000.0);
            }
            total.sort_by(f32::total_cmp);
            let mean = total.iter().sum::<f32>() / total.len() as f32;
            println!(
                "{} tata {layout}: CPU+GPU rata {mean:.1} p95 {:.1} terlama {:.1} ms",
                NAMES[theme as usize],
                total[total.len() * 95 / 100],
                total[total.len() - 1]
            );
        }
        Some(())
    }
}

/// Lembar contoh: petak-petak kecil dengan tepi abu-abu di luar bingkainya.
struct Sheet {
    image: RgbaImage,
    cell: (u32, u32),
    columns: u32,
}

impl Sheet {
    const GAP: u32 = 8;

    fn new(cell: (u32, u32), columns: u32, count: u32) -> Self {
        let rows = count.div_ceil(columns);
        let image = RgbaImage::from_pixel(
            columns * (cell.0 + Self::GAP) + Self::GAP,
            rows * (cell.1 + Self::GAP) + Self::GAP,
            image::Rgba([128, 128, 128, 255]),
        );
        Self { image, cell, columns }
    }

    fn put(&mut self, n: u32, full: &RgbaImage) {
        // Bingkai yang berbeda bentuk dikecilkan seimbang di dalam petaknya.
        // Layar kedua yang lebih kecil tetap terlihat lebih kecil.
        let reference = if full.height() > full.width() {
            (full.width() as f32, full.height() as f32)
        } else {
            (1920.0_f32.max(full.width() as f32), 1920.0 * self.cell.1 as f32 / self.cell.0 as f32)
        };
        let scale = (self.cell.0 as f32 / reference.0).min(self.cell.1 as f32 / reference.1);
        let (w, h) = ((full.width() as f32 * scale) as u32, (full.height() as f32 * scale) as u32);
        let small = imageops::resize(full, w.max(1), h.max(1), imageops::FilterType::Triangle);
        let x = Self::GAP + (n % self.columns) * (self.cell.0 + Self::GAP);
        let y = Self::GAP + (n / self.columns) * (self.cell.1 + Self::GAP);
        imageops::replace(&mut self.image, &small, x.into(), y.into());
    }
}

pub fn run(args: impl Iterator<Item = String>) -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = args.collect();
    let folder = Path::new(args.first().ok_or("sebutkan folder hasil")?);
    std::fs::create_dir_all(folder)?;
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = render::adapter(&instance, None).ok_or("tidak ada GPU")?;
    eprintln!("{:?}", adapter.get_info());
    let renderer =
        Renderer::new(&adapter, wgpu::TextureFormat::Rgba8Unorm).ok_or("perangkat GPU gagal")?;
    let mut studio = Studio { renderer, fonts: Fonts::new() };
    let failed = "gagal memotret";
    let number = |i: usize| args.get(i).and_then(|a| a.parse::<f32>().ok());
    match args.get(1).map(String::as_str) {
        Some("ukur") => studio.measure().ok_or(failed)?,
        _ => {
            let themes: Vec<u32> = match number(1) {
                Some(theme) => vec![theme as u32 % THEMES as u32],
                None => (0..THEMES as u32).collect(),
            };
            let Some(song) = number(2) else {
                let kinds = match args.get(2) {
                    Some(kind) => vec![kind.as_str()],
                    None => vec!["penuh", "tegak", "berdampingan", "atasbawah", "peralihan"],
                };
                for theme in themes {
                    for kind in &kinds {
                        match *kind {
                            "peralihan" => studio.changes(theme, folder),
                            "bagian" => studio.parts(theme, folder),
                            "susunan" => studio.looks(theme, folder),
                            "variasi" => studio.cards(theme, folder),
                            "dua" => studio.pair(theme, folder),
                            kind => studio.sheet(theme, folder, kind),
                        }
                        .ok_or(failed)?;
                    }
                }
                return Ok(());
            };
            let theme = themes[0];
            let song = song as usize % SONGS.len();
            let t = number(3).ok_or("waktu")?;
            let size = args.get(4).and_then(|s| s.split_once('x'));
            let size: (u32, u32) = size
                .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                .unwrap_or((1920, 1080));
            let layout = number(5).unwrap_or(0.0) as u32 % LAYOUTS;
            let arr = Arrangement::own((size.0 as f32, size.1 as f32), layout, 0);
            let score = score(song);
            let image = studio.shot(theme, &score, t, &arr).ok_or(failed)?;
            let path = folder.join(format!("{}-{song}-{t}-{layout}.png", NAMES[theme as usize]));
            image.save(&path)?;
            println!("{}", path.display());
            for shot in &score.shots {
                eprintln!("  {:>6} {:?} {}", shot.start, shot.section, shot.words.len());
            }
        }
    }
    Ok(())
}
