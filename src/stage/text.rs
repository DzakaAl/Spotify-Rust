//! Fon, pembentukan huruf, dan rasternya. Semuanya di CPU dan bisa diuji tanpa GPU.
//!
//! Huruf yang tidak ada di fon tema, misalnya Jepang atau Arab, memakai fon sistem.
use std::collections::HashMap;
use swash::{
    FontRef, GlyphId,
    scale::{Render, ScaleContext, Source, image::Content},
    shape::{Direction, ShapeContext},
    text::Script,
    zeno::Format,
};

macro_rules! bundled {
    ($($(#[$note:meta])* $name:ident: $file:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Face { $($(#[$note])* $name,)* }
        const FILES: &[&[u8]] = &[$(include_bytes!(concat!("../../assets/fonts/", $file)),)*];
        #[cfg(test)]
        pub const FACES: &[Face] = &[$(Face::$name,)*];
    };
}

bundled! {
    InterBlack: "inter-900.ttf",
    InterMedium: "inter-500.ttf",
    InterThin: "inter-200.ttf",
    Condensed: "archivo-rapat.ttf",
    Expanded: "archivo-lebar.ttf",
    Archivo: "archivo-900.ttf",
    Grotesk: "grotesk-700.ttf",
    Bodoni: "bodoni.ttf",
    BodoniItalic: "bodoni-italik.ttf",
    Instrument: "instrument.ttf",
    InstrumentItalic: "instrument-italik.ttf",
    Manrope: "manrope.ttf",
    Unbounded: "unbounded-900.ttf",
    Bungee: "bungee.ttf",
    Lilita: "lilita.ttf",
    /// Buatan sendiri, hanya berisi tanda musik.
    Note: "nada.ttf",
}

/// Ukuran raster huruf (piksel per em). Yang lebih besar diperbesar di shader.
const SIZES: [u16; 11] = [48, 64, 96, 128, 160, 208, 256, 352, 448, 640, 768];
/// Tepi kosong di sekeliling raster, untuk garis luar dan mip.
pub const fn pad(size: u16) -> u32 {
    size as u32 / 11 + 3
}
/// Satuan saat membentuk kata.
const UNITS: f32 = 1000.0;

struct Font {
    data: std::borrow::Cow<'static, [u8]>,
    index: u32,
    /// Sumbu `wght` dipasang tebal untuk fon sistem yang bisa berubah.
    bold: bool,
    cap: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub font: u16,
    pub id: GlyphId,
    /// Dalam satuan em, dari awal kata.
    pub x: f32,
    pub y: f32,
    pub advance: f32,
    /// Kotak tintanya dalam em; y positif ke atas. Kiri, bawah, kanan, atas.
    pub ink: [f32; 4],
}

/// Satu kata yang sudah dibentuk, dalam satuan em.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Word {
    pub glyphs: Vec<Glyph>,
    pub width: f32,
    /// Tinta tertinggi di atas garis dasar.
    pub top: f32,
    /// Tinta terdalam di bawah garis dasar.
    pub bottom: f32,
    /// Huruf yang tersambung tidak boleh digerakkan sendiri-sendiri.
    pub joined: bool,
    pub rtl: bool,
}

pub struct Raster {
    pub width: u32,
    pub height: u32,
    /// Letak sudut kiri atas terhadap titik asal huruf, y ke bawah, dalam piksel raster.
    pub left: f32,
    pub top: f32,
    pub coverage: Vec<u8>,
}

pub struct Fonts {
    fonts: Vec<Font>,
    shaper: ShapeContext,
    scaler: ScaleContext,
    words: HashMap<(Face, String), std::rc::Rc<Word>>,
    ink: HashMap<(u16, GlyphId), [f32; 4]>,
    fallback: HashMap<char, Option<u16>>,
    system: Option<(fontique::Collection, fontique::SourceCache)>,
    /// Helvetica Neue dipakai kalau terpasang; tidak pernah dibawa bersama aplikasi.
    helvetica: Option<[u16; 3]>,
}

pub fn raster_size(pixels: f32) -> u16 {
    SIZES
        .iter()
        .copied()
        .find(|size| f32::from(*size) >= pixels * 0.92)
        .unwrap_or(SIZES[SIZES.len() - 1])
}

fn cap_height(data: &[u8], index: u32) -> f32 {
    FontRef::from_index(data, index as usize).map_or(0.7, |font| {
        let metrics = font.metrics(&[]);
        let cap = metrics.cap_height / f32::from(metrics.units_per_em.max(1));
        if cap > 0.1 { cap } else { 0.7 }
    })
}

pub fn rtl(c: char) -> bool {
    ('\u{0590}'..='\u{08ff}').contains(&c) || ('\u{fb1d}'..='\u{fefc}').contains(&c)
}

fn script(c: char) -> Script {
    match c as u32 {
        0x0590..=0x05ff => Script::Hebrew,
        0x0600..=0x06ff | 0x0750..=0x077f | 0xfb50..=0xfdff | 0xfe70..=0xfeff => Script::Arabic,
        0x0900..=0x097f => Script::Devanagari,
        0x0e00..=0x0e7f => Script::Thai,
        0x3040..=0x309f => Script::Hiragana,
        0x30a0..=0x30ff => Script::Katakana,
        0x3400..=0x9fff => Script::Han,
        0xac00..=0xd7af => Script::Hangul,
        _ => Script::Latin,
    }
}

impl Fonts {
    pub fn new() -> Self {
        let fonts = FILES
            .iter()
            .map(|data| Font {
                data: (*data).into(),
                index: 0,
                bold: false,
                cap: cap_height(data, 0),
            })
            .collect();
        let mut this = Self {
            fonts,
            shaper: ShapeContext::new(),
            scaler: ScaleContext::new(),
            words: HashMap::new(),
            ink: HashMap::new(),
            fallback: HashMap::new(),
            system: None,
            helvetica: None,
        };
        // Pencarian di sistem tidak dipakai saat uji, supaya hasilnya sama di mana pun.
        if !cfg!(test) {
            this.find_helvetica();
        }
        this
    }

    fn system(&mut self) -> &mut (fontique::Collection, fontique::SourceCache) {
        self.system.get_or_insert_with(|| (fontique::Collection::default(), Default::default()))
    }

    fn load(&mut self, families: &[fontique::FamilyId], weight: f32) -> Option<u16> {
        let (collection, cache) = self.system();
        let mut query = collection.query(cache);
        query.set_families(families.iter().copied());
        query.set_attributes(fontique::Attributes::new(
            Default::default(),
            Default::default(),
            fontique::FontWeight::new(weight),
        ));
        let mut found = None;
        query.matches_with(|font| {
            found = Some((font.blob.clone(), font.index));
            fontique::QueryStatus::Stop
        });
        drop(query);
        let (blob, index) = found?;
        let data: Vec<u8> = blob.as_ref().to_vec();
        FontRef::from_index(&data, index as usize)?;
        let cap = cap_height(&data, index);
        self.fonts.push(Font { data: data.into(), index, bold: true, cap });
        u16::try_from(self.fonts.len() - 1).ok()
    }

    fn find_helvetica(&mut self) {
        let Some(family) = self.system().0.family_id("Helvetica Neue") else {
            return;
        };
        let weights = [900.0, 500.0, 200.0].map(|weight| self.load(&[family], weight));
        if let [Some(black), Some(medium), Some(thin)] = weights {
            for font in [black, medium, thin] {
                self.fonts[usize::from(font)].bold = false;
            }
            self.helvetica = Some([black, medium, thin]);
        }
    }

    fn primary(&self, face: Face) -> u16 {
        match (face, self.helvetica) {
            (Face::InterBlack, Some(found)) => found[0],
            (Face::InterMedium, Some(found)) => found[1],
            (Face::InterThin, Some(found)) => found[2],
            _ => face as u16,
        }
    }

    fn covers(&self, font: u16, c: char) -> bool {
        let font = &self.fonts[usize::from(font)];
        FontRef::from_index(&font.data, font.index as usize)
            .is_some_and(|found| found.charmap().map(c) != 0)
    }

    /// Semua hurufnya punya fon. Aksara Jepang dan Arab bergantung pada fon di sistem.
    #[cfg(test)]
    pub fn can_write(&mut self, text: &str) -> bool {
        text.chars().filter(|c| !c.is_whitespace()).all(|c| {
            let font = self.font_for(Face::InterBlack, c);
            self.covers(font, c)
        })
    }

    /// Fon yang punya huruf itu: fon tema, fon sistem, atau tetap fon tema.
    fn font_for(&mut self, face: Face, c: char) -> u16 {
        let primary = self.primary(face);
        if self.covers(primary, c) {
            return primary;
        }
        if self.covers(Face::Note as u16, c) {
            return Face::Note as u16;
        }
        if let Some(found) = self.fallback.get(&c) {
            return found.unwrap_or(primary);
        }
        let loaded = self.fallback.values().flatten().copied().find(|font| self.covers(*font, c));
        let found = loaded.or_else(|| {
            let locale = match script(c) {
                Script::Hiragana | Script::Katakana | Script::Han => Some("ja"),
                Script::Hangul => Some("ko"),
                _ => None,
            };
            let locale = locale.and_then(|l| fontique::Language::parse(l).ok());
            let tag = match script(c) {
                Script::Hiragana => *b"Hira",
                Script::Katakana => *b"Kana",
                Script::Han => *b"Hani",
                Script::Hangul => *b"Hang",
                Script::Arabic => *b"Arab",
                Script::Hebrew => *b"Hebr",
                Script::Devanagari => *b"Deva",
                Script::Thai => *b"Thai",
                _ => *b"Latn",
            };
            let key =
                fontique::FallbackKey::new(fontique::Script::from_bytes(tag), locale.as_ref());
            let families: Vec<_> = self.system().0.fallback_families(key).collect();
            let font = self.load(&families, 700.0)?;
            self.covers(font, c).then_some(font)
        });
        self.fallback.insert(c, found);
        found.unwrap_or(primary)
    }

    pub fn cap(&self, face: Face) -> f32 {
        self.fonts[usize::from(self.primary(face))].cap
    }

    fn ink(&mut self, font: u16, id: GlyphId) -> [f32; 4] {
        if let Some(found) = self.ink.get(&(font, id)) {
            return *found;
        }
        let data = &self.fonts[usize::from(font)];
        let mut found = [0.0; 4];
        if let Some(font_ref) = FontRef::from_index(&data.data, data.index as usize) {
            let builder = self.scaler.builder(font_ref).size(UNITS).hint(false);
            let weight = data.bold.then_some(("wght", 700.0));
            let mut scaler = builder.variations(weight).build();
            if let Some(outline) = scaler.scale_outline(id) {
                let bounds = outline.bounds();
                found = [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y].map(|v| v / UNITS);
            }
        }
        self.ink.insert((font, id), found);
        found
    }

    /// Kotak tinta huruf yang sudah pernah dibentuk.
    pub fn ink_box(&mut self, font: u16, id: GlyphId) -> [f32; 4] {
        self.ink(font, id)
    }

    /// Membentuk satu kata dengan kerning.
    pub fn word(&mut self, face: Face, text: &str) -> std::rc::Rc<Word> {
        let key = (face, text.to_owned());
        if let Some(found) = self.words.get(&key) {
            return found.clone();
        }
        // Potongan beruntun yang memakai fon yang sama.
        let mut runs: Vec<(u16, String)> = Vec::new();
        for c in text.chars() {
            let font = self.font_for(face, c);
            match runs.last_mut() {
                Some((last, run)) if *last == font => run.push(c),
                _ => runs.push((font, c.to_string())),
            }
        }
        let right = text.chars().any(rtl);
        let mut word = Word {
            joined: right || text.chars().any(|c| ('\u{0900}'..='\u{0e7f}').contains(&c)),
            rtl: right,
            ..Word::default()
        };
        if right {
            runs.reverse();
        }
        for (font, run) in runs {
            let data = &self.fonts[usize::from(font)];
            let Some(font_ref) = FontRef::from_index(&data.data, data.index as usize) else {
                continue;
            };
            let first = run.chars().next().unwrap_or(' ');
            let direction = if right { Direction::RightToLeft } else { Direction::LeftToRight };
            let weight = data.bold.then_some(("wght", 700.0));
            let mut shaper = self
                .shaper
                .builder(font_ref)
                .script(script(first))
                .direction(direction)
                .size(UNITS)
                .variations(weight)
                .features([("kern", 1u16), ("liga", 1)])
                .build();
            shaper.add_str(&run);
            let mut clusters = Vec::new();
            shaper.shape_with(|cluster| clusters.push(cluster.glyphs.to_vec()));
            if right {
                clusters.reverse();
            }
            for glyph in clusters.into_iter().flatten() {
                word.glyphs.push(Glyph {
                    font,
                    id: glyph.id,
                    x: word.width + glyph.x / UNITS,
                    y: glyph.y / UNITS,
                    advance: glyph.advance / UNITS,
                    ink: [0.0; 4],
                });
                word.width += glyph.advance / UNITS;
            }
        }
        for i in 0..word.glyphs.len() {
            let glyph = word.glyphs[i];
            let ink = self.ink(glyph.font, glyph.id);
            word.glyphs[i].ink = ink;
            word.top = word.top.max(ink[3] + glyph.y);
            word.bottom = word.bottom.max(-(ink[1] + glyph.y));
        }
        word.width = word.width.max(0.05);
        let word = std::rc::Rc::new(word);
        if self.words.len() > 4000 {
            self.words.clear();
        }
        self.words.insert(key, word.clone());
        word
    }

    /// Bitmap cakupan satu huruf.
    pub fn raster(&mut self, font: u16, id: GlyphId, size: u16) -> Option<Raster> {
        let data = self.fonts.get(usize::from(font))?;
        let font_ref = FontRef::from_index(&data.data, data.index as usize)?;
        let weight = data.bold.then_some(("wght", 700.0));
        let mut scaler = self
            .scaler
            .builder(font_ref)
            .size(f32::from(size))
            .hint(false)
            .variations(weight)
            .build();
        let image =
            Render::new(&[Source::Outline]).format(Format::Alpha).render(&mut scaler, id)?;
        let place = image.placement;
        if place.width == 0 || place.height == 0 || image.content != Content::Mask {
            return None;
        }
        let pad = pad(size);
        let (width, height) = (place.width + 2 * pad, place.height + 2 * pad);
        let mut coverage = vec![0; (width * height) as usize];
        for (row, line) in image.data.chunks(place.width as usize).enumerate() {
            let at = (row as u32 + pad) * width + pad;
            coverage[at as usize..at as usize + line.len()].copy_from_slice(line);
        }
        Some(Raster {
            width,
            height,
            left: place.left as f32 - pad as f32,
            top: -(place.top as f32) - pad as f32,
            coverage,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semua_fon_terbaca_dan_membentuk_huruf() {
        let mut fonts = Fonts::new();
        for face in FACES {
            let word = fonts.word(*face, "Hujan?");
            assert_eq!(word.glyphs.len(), 6, "{face:?}");
            assert!(word.width > 1.0 && word.top > 0.5 && word.bottom >= 0.0, "{face:?}");
            let glyph = word.glyphs[0];
            let raster = fonts.raster(glyph.font, glyph.id, 96).unwrap();
            assert!(raster.coverage.contains(&255), "{face:?}");
            assert!((0.5..0.85).contains(&fonts.cap(*face)), "{face:?}");
        }
    }
}
