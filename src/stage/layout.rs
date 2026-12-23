//! Menata kata menjadi baris-baris yang selalu muat di bidangnya, dan menggambar hurufnya.
use super::{
    draw::{Color, Item, Rect, Tex, kind},
    text::{Face, Fonts, Glyph, Word, pad, raster_size},
};
use std::rc::Rc;

/// Satu kata yang siap ditata.
#[derive(Clone)]
pub struct Token {
    pub word: Rc<Word>,
    pub glued: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
    /// Tiap baris selebar bidangnya, jadi ukurannya berbeda-beda.
    Justify,
}

#[derive(Clone, Copy, Debug)]
pub struct Fit {
    pub align: Align,
    /// Jarak antar baris dan antar kata, dibanding ukuran huruf.
    pub leading: f32,
    pub space: f32,
    /// Ukuran huruf terbesar dalam piksel.
    pub max: f32,
    pub rows: usize,
    /// 0 menempel atas, 0.5 di tengah, 1 menempel bawah.
    pub valign: f32,
}

impl Default for Fit {
    fn default() -> Self {
        Self {
            align: Align::Center,
            leading: 0.16,
            space: 0.26,
            max: 10_000.0,
            rows: 12,
            valign: 0.5,
        }
    }
}

#[derive(Clone)]
pub struct Placed {
    pub index: usize,
    pub word: Rc<Word>,
    /// Sisi kiri dan garis dasar.
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub row: usize,
    /// Kotak baris yang memuatnya.
    pub line: Rect,
}

impl Placed {
    pub fn width(&self) -> f32 {
        self.word.width * self.size
    }

    pub fn ink(&self) -> Rect {
        Rect::new(
            self.x,
            self.y - self.word.top * self.size,
            self.width(),
            (self.word.top + self.word.bottom) * self.size,
        )
    }
}

fn gap(tokens: &[Token], i: usize, space: f32) -> f32 {
    if tokens[i].glued { 0.0 } else { space }
}

/// Jumlah baris kalau lebarnya dibatasi `limit`.
fn wrap(tokens: &[Token], limit: f32, space: f32) -> Vec<std::ops::Range<usize>> {
    let mut rows = Vec::new();
    let (mut first, mut width) = (0, 0.0);
    for i in 0..tokens.len() {
        let own = tokens[i].word.width;
        let added = if i == first { own } else { width + gap(tokens, i, space) + own };
        if i > first && added > limit {
            rows.push(first..i);
            (first, width) = (i, own);
        } else {
            width = added;
        }
    }
    if first < tokens.len() {
        rows.push(first..tokens.len());
    }
    rows
}

/// Membagi kata menjadi paling banyak `count` baris yang lebarnya seimbang.
fn balance(tokens: &[Token], count: usize, space: f32) -> Vec<std::ops::Range<usize>> {
    let widest = tokens.iter().map(|t| t.word.width).fold(0.0, f32::max);
    let total: f32 = (0..tokens.len()).map(|i| tokens[i].word.width + gap(tokens, i, space)).sum();
    let (mut low, mut high) = (widest, total.max(widest));
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if wrap(tokens, middle, space).len() > count {
            low = middle;
        } else {
            high = middle;
        }
    }
    wrap(tokens, high + 0.001, space)
}

struct Row {
    range: std::ops::Range<usize>,
    width: f32,
    size: f32,
    top: f32,
    bottom: f32,
}

fn measure(tokens: &[Token], range: std::ops::Range<usize>, space: f32) -> (f32, f32, f32) {
    let mut found = (0.0, 0.0f32, 0.0f32);
    for i in range.clone() {
        let word = &tokens[i].word;
        found.0 += word.width + if i == range.start { 0.0 } else { gap(tokens, i, space) };
        found.1 = found.1.max(word.top);
        found.2 = found.2.max(word.bottom);
    }
    found
}

/// Menata kata di dalam `area`. Hasilnya selalu muat, berapa pun jumlah katanya.
pub fn fit(tokens: &[Token], area: Rect, options: Fit) -> Vec<Placed> {
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut best: Option<(f32, Vec<Row>, f32)> = None;
    // Banyak kata boleh memakai lebih banyak baris supaya tetap terbaca.
    let most = options.rows.max((tokens.len() as f32).sqrt().ceil() as usize * 2);
    for count in 1..=most.min(tokens.len()) {
        let ranges = balance(tokens, count, options.space);
        let mut rows: Vec<Row> = ranges
            .into_iter()
            .map(|range| {
                let (width, top, bottom) = measure(tokens, range.clone(), options.space);
                let size = (area.w / width.max(0.01)).min(options.max);
                Row { range, width, size, top, bottom }
            })
            .collect();
        if options.align != Align::Justify {
            let size = rows.iter().map(|r| r.size).fold(f32::MAX, f32::min);
            rows.iter_mut().for_each(|row| row.size = size);
        }
        let height = |rows: &[Row]| -> f32 {
            rows.iter()
                .enumerate()
                .map(|(i, row)| {
                    let gap = if i == 0 { 0.0 } else { options.leading };
                    (row.top + row.bottom + gap) * row.size
                })
                .sum()
        };
        let scale = (area.h / height(&rows).max(1.0)).min(1.0);
        rows.iter_mut().for_each(|row| row.size *= scale);
        let total = height(&rows);
        let score = if options.align == Align::Justify {
            // Bidang yang paling terisi, dengan baris terkecil tetap besar.
            let filled: f32 = rows
                .iter()
                .map(|row| row.width * row.size * (row.top + row.bottom) * row.size)
                .sum();
            let smallest = rows.iter().map(|r| r.size).fold(f32::MAX, f32::min);
            filled / (area.w * area.h) + smallest / area.h
        } else {
            rows.first().map_or(0.0, |row| row.size) * (1.0 - 0.005 * count as f32)
        };
        if best.as_ref().is_none_or(|(found, _, _)| score > *found) {
            best = Some((score, rows, total));
        }
    }
    let Some((_, rows, total)) = best else {
        return Vec::new();
    };
    let right_to_left = tokens.iter().filter(|t| t.word.rtl).count() * 2 > tokens.len();
    let mut y = area.y + (area.h - total) * options.valign;
    let mut placed = Vec::new();
    for (number, row) in rows.iter().enumerate() {
        if number > 0 {
            y += options.leading * row.size;
        }
        let width = row.width * row.size;
        let x = match options.align {
            Align::Left => area.x,
            Align::Right => area.right() - width,
            _ => area.x + (area.w - width) / 2.0,
        };
        let line = Rect::new(x, y, width, (row.top + row.bottom) * row.size);
        let mut at = x;
        for i in row.range.clone() {
            if i != row.range.start {
                at += gap(tokens, i, options.space) * row.size;
            }
            let own = tokens[i].word.width * row.size;
            let left = if right_to_left { x + width - (at - x) - own } else { at };
            placed.push(Placed {
                index: i,
                word: tokens[i].word.clone(),
                x: left,
                y: y + row.top * row.size,
                size: row.size,
                row: number,
                line,
            });
            at += own;
        }
        y += line.h;
    }
    placed
}

/// Kata dengan jarak antar huruf tambahan (dalam em), sudah dihitung di lebarnya.
pub fn tracked(token: &Token, tracking: f32) -> Token {
    let mut word = (*token.word).clone();
    if !word.joined {
        for (k, glyph) in word.glyphs.iter_mut().enumerate() {
            glyph.x += k as f32 * tracking;
        }
        word.width += tracking * word.glyphs.len().saturating_sub(1) as f32;
    }
    Token { word: Rc::new(word), glued: token.glued }
}

/// Satu huruf dengan titik asalnya di `(x, y)`, yaitu garis dasar.
pub fn glyph(glyph: &Glyph, x: f32, y: f32, size: f32, color: Color) -> Option<Item> {
    let [left, bottom, right, top] = glyph.ink;
    if right <= left || top <= bottom || size < 1.0 {
        return None;
    }
    let raster = raster_size(size);
    // Ruang di sekeliling tinta mengikuti tepi kosong rasternya.
    let room = pad(raster) as f32 / f32::from(raster) * size;
    let y = y - glyph.y * size;
    let center = (x + (left + right) / 2.0 * size, y - (top + bottom) / 2.0 * size);
    let half = ((right - left) / 2.0 * size + room, (top - bottom) / 2.0 * size + room);
    let mut item = Item::base(kind::GLYPH, center, half, color);
    item.tex = Tex::Glyph(glyph.font, glyph.id, raster);
    Some(item)
}

/// Tinta huruf tanpa ruang tepinya.
#[cfg(test)]
pub fn ink(item: &Item) -> Rect {
    let bounds = item.bounds();
    let Tex::Glyph(_, _, raster) = item.tex else {
        return bounds;
    };
    let share = pad(raster) as f32 / f32::from(raster);
    let room = (share * bounds.h / (1.0 + 2.0 * share)).min(bounds.w / 2.0);
    bounds.inset(room * 0.5, room * 0.5)
}

/// Cara menggambar satu kata.
#[derive(Clone, Copy)]
pub struct Ink {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub color: Color,
    /// Jarak tambahan antar huruf, dalam em.
    pub tracking: f32,
}

impl Ink {
    pub fn of(placed: &Placed, color: Color) -> Self {
        Self { x: placed.x, y: placed.y, size: placed.size, color, tracking: 0.0 }
    }
}

/// Menggambar huruf demi huruf; `change` boleh menggerakkan tiap huruf.
/// Huruf yang tersambung mendapat nomor 0 semua supaya bergerak bersama.
pub fn letters(
    out: &mut Vec<Item>,
    word: &Word,
    ink: Ink,
    index: Option<usize>,
    mut change: impl FnMut(usize, &mut Item),
) {
    let count = word.glyphs.len();
    for (k, g) in word.glyphs.iter().enumerate() {
        let k_spread = if word.joined { 0.0 } else { k as f32 - (count as f32 - 1.0) / 2.0 };
        let x = ink.x + (g.x + k_spread * ink.tracking) * ink.size;
        if let Some(mut item) = glyph(g, x, ink.y, ink.size, ink.color) {
            item.word = index.and_then(|i| u16::try_from(i).ok());
            change(if word.joined { 0 } else { k }, &mut item);
            out.push(item);
        }
    }
}

/// Teks pendek untuk keterangan, misalnya nomor.
pub struct Label<'a> {
    pub face: Face,
    pub size: f32,
    pub color: Color,
    pub tracking: f32,
    pub text: &'a str,
}

impl Label<'_> {
    pub fn width(&self, fonts: &mut Fonts) -> f32 {
        self.text
            .split_whitespace()
            .map(|word| {
                let shaped = fonts.word(self.face, word);
                (shaped.width + shaped.glyphs.len() as f32 * self.tracking + 0.3) * self.size
            })
            .sum::<f32>()
            - 0.3 * self.size
    }

    /// Menggambar dari `x`, dipangkas dengan elipsis kalau lebih lebar dari `limit`.
    /// `anchor` 0 rata kiri, 0.5 tengah, 1 rata kanan. Hasilnya lebar yang dipakai.
    pub fn draw(
        &self,
        out: &mut Vec<Item>,
        fonts: &mut Fonts,
        (x, y): (f32, f32),
        anchor: f32,
        limit: f32,
    ) -> f32 {
        let mut text = self.text.to_owned();
        let measure = |fonts: &mut Fonts, text: &str| Label { text, ..*self }.width(fonts);
        let mut width = measure(fonts, &text);
        if width > limit {
            let mut letters: Vec<char> = self.text.chars().take(120).collect();
            while width > limit && !letters.is_empty() {
                letters.pop();
                text = letters.iter().collect::<String>() + "…";
                width = measure(fonts, &text);
            }
        }
        let mut at = x - width * anchor;
        for part in text.split_whitespace() {
            let word = fonts.word(self.face, part);
            let count = word.glyphs.len() as f32;
            let spread = if word.joined { 0.0 } else { self.tracking };
            for (k, g) in word.glyphs.iter().enumerate() {
                let left = at + (g.x + k as f32 * spread) * self.size;
                out.extend(glyph(g, left, y, self.size, self.color));
            }
            at += (word.width + count * self.tracking + 0.3) * self.size;
        }
        width
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(fonts: &mut Fonts, text: &str) -> Vec<Token> {
        text.split(' ')
            .map(|word| Token { word: fonts.word(Face::InterBlack, word), glued: false })
            .collect()
    }

    #[test]
    fn selalu_muat_dan_urut() {
        let mut fonts = Fonts::new();
        let long = "kata yang sangat panjang sekali ".repeat(12);
        for text in ["a", "Mmmmmmmmmmmmmmmmmmmmmmmm", "satu dua tiga", long.trim()] {
            let tokens = tokens(&mut fonts, text);
            for area in [Rect::new(100.0, 50.0, 1700.0, 900.0), Rect::new(0.0, 0.0, 500.0, 1400.0)]
            {
                for align in [Align::Justify, Align::Left, Align::Center, Align::Right] {
                    let placed = fit(&tokens, area, Fit { align, ..Fit::default() });
                    assert_eq!(placed.len(), tokens.len());
                    assert!(placed.windows(2).all(|p| p[0].index < p[1].index));
                    for word in &placed {
                        let ink = word.ink();
                        assert!(
                            ink.x >= area.x - 1.0 && ink.right() <= area.right() + 1.0,
                            "{text}"
                        );
                        assert!(
                            ink.y >= area.y - 1.0 && ink.bottom() <= area.bottom() + 1.0,
                            "{text}"
                        );
                        assert!(word.size > 12.0);
                    }
                }
            }
        }
    }
}
