//! Susunan dan gerakan kata yang dipakai bersama. Tema menentukan huruf, warna, dan
//! hiasannya; di sini hanya letak katanya dan cara datangnya.
use super::{
    draw::{self, Affine, Clip, Color, Item, Rect, ease, hash, random},
    engine::{self, Cx, View},
    layout::{Align, Fit, Ink, Placed, Token, fit, letters, tracked},
    text::Face,
};
use std::f32::consts::FRAC_PI_2;

/// Tiap tema punya 20 susunan dan 5 gerakan kata, jadi 100 variasi.
pub const LOOKS: usize = 20;
pub const MOTIONS: usize = 5;

/// Kartu untuk baris 0 sampai `count`: nomor susunan dan nomor gerakannya. Seratus kartu
/// dikocok menurut benih lagunya dan habis dulu sebelum ada yang terulang; dua baris
/// berurutan tidak pernah memakai susunan atau gerakan yang sama.
pub fn deal(seed: u64, count: usize) -> Vec<(usize, usize)> {
    let mut cards: Vec<(usize, usize)> = Vec::with_capacity(count + LOOKS);
    let shuffled = |salt: u64| {
        let mut order: Vec<usize> = (0..LOOKS).collect();
        order.sort_by_key(|look| hash(salt, *look as u64));
        order
    };
    for round in 0..count.div_ceil(LOOKS) {
        // Satu putaran memakai semua susunan sekali. Gerakannya bergeser tiap putaran, jadi
        // lima putaran berisi semua pasangan. Tiap gerakan dipakai empat susunan.
        let mut motion = [0; LOOKS];
        let own = shuffled(hash(seed, (round / MOTIONS) as u64 + 900));
        for (place, look) in own.into_iter().enumerate() {
            motion[look] = (place + round) % MOTIONS;
        }
        let mut left = shuffled(hash(seed, round as u64 + 300));
        let mut rest = [LOOKS / MOTIONS; MOTIONS];
        while !left.is_empty() {
            let last = cards.last().copied().unwrap_or((LOOKS, MOTIONS));
            let fits = |look: usize| look != last.0 && motion[look] != last.1;
            // Gerakan yang sisanya paling banyak didahulukan, supaya selalu ada yang berbeda.
            let most = left.iter().filter(|look| fits(**look)).map(|look| rest[motion[*look]]);
            let most = most.max().unwrap_or(0);
            let at = left.iter().position(|look| fits(*look) && rest[motion[*look]] == most);
            let look = left.remove(at.unwrap_or(0));
            rest[motion[look]] -= 1;
            cards.push((look, motion[look]));
        }
    }
    cards.truncate(count);
    cards
}

/// Kecerahan menurut mata, 0 sampai 1.
fn luminance(color: Color) -> f32 {
    let line = |v: f32| if v <= 0.04 { v / 12.9 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * line(color[0]) + 0.7152 * line(color[1]) + 0.0722 * line(color[2])
}

pub fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `wanted` kalau terbaca di atas `back`, selain itu `safe`.
pub fn readable(wanted: Color, back: Color, safe: Color) -> Color {
    if contrast(wanted, back) >= 3.0 { wanted } else { safe }
}

/// Satu petak yang diisi beberapa kata berurutan.
#[derive(Clone, Copy)]
pub struct Cell {
    pub rect: Rect,
    pub align: Align,
    pub valign: f32,
    pub angle: f32,
    /// Bagian kata yang masuk ke sini, dibanding petak lain.
    pub weight: f32,
    /// Jumlah kata yang pasti; 0 berarti menurut `weight`.
    pub take: usize,
    /// Kata melengkung mengikuti busur, atau naik turun bergantian.
    pub bend: bool,
    pub bounce: bool,
    /// Ukuran hurufnya disamakan dengan petak lain.
    pub even: bool,
}

impl Cell {
    pub fn new(rect: Rect, align: Align) -> Self {
        Self {
            rect,
            align,
            valign: 0.5,
            angle: 0.0,
            weight: 1.0,
            take: 0,
            bend: false,
            bounce: false,
            even: false,
        }
    }

    fn valign(mut self, valign: f32) -> Self {
        self.valign = valign;
        self
    }

    fn weight(mut self, weight: f32) -> Self {
        self.weight = weight;
        self
    }

    fn take(mut self, take: usize) -> Self {
        self.take = take;
        self
    }

    fn even(mut self) -> Self {
        self.even = true;
        self
    }

    fn angle(mut self, angle: f32) -> Self {
        self.angle = angle;
        self
    }
}

/// Bidang, jumlah kata, dan arah (1 atau -1) yang dipakai sebuah bentuk.
#[derive(Clone, Copy)]
pub struct Room {
    pub area: Rect,
    pub words: usize,
    pub side: f32,
}

/// Bidang yang disusun dari atas ke bawah saja.
pub fn narrow(area: Rect) -> bool {
    area.w < area.h * 0.95
}

impl Room {
    fn tall(&self) -> bool {
        narrow(self.area)
    }

    fn wide(&self) -> bool {
        self.area.w > self.area.h * 2.4
    }

    fn gap(&self) -> f32 {
        self.area.w.min(self.area.h) * 0.06
    }

    fn levels(&self) -> usize {
        let wanted = match () {
            _ if self.wide() => 2,
            _ if self.tall() => 5,
            _ => 3,
        };
        wanted.min(self.words)
    }

    /// Potongan mendatar dengan tinggi menurut `weights`.
    fn slices(&self, weights: &[f32]) -> Vec<Rect> {
        let count = weights.len().min(self.words).max(1);
        let weights = &weights[..count];
        let gap = self.gap() * 0.6;
        let total: f32 = weights.iter().sum();
        let room = self.area.h - gap * (count - 1) as f32;
        let mut y = self.area.y;
        weights
            .iter()
            .map(|weight| {
                let h = room * weight / total;
                let rect = Rect::new(self.area.x, y, self.area.w, h);
                y += h + gap;
                rect
            })
            .collect()
    }

    /// Bagian bidang dalam pecahan 0 sampai 1.
    fn part(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let a = self.area;
        Rect::new(a.x + a.w * x, a.y + a.h * y, a.w * w, a.h * h)
    }

    fn near(&self) -> Align {
        if self.side > 0.0 { Align::Left } else { Align::Right }
    }

    fn far(&self) -> Align {
        if self.side > 0.0 { Align::Right } else { Align::Left }
    }
}

pub type Form = fn(Room) -> Vec<Cell>;

pub fn left(r: Room) -> Vec<Cell> {
    vec![Cell::new(r.area, Align::Left)]
}

pub fn right(r: Room) -> Vec<Cell> {
    vec![Cell::new(r.area, Align::Right).valign(1.0)]
}

pub fn center(r: Room) -> Vec<Cell> {
    vec![Cell::new(r.area, Align::Center)]
}

pub fn full(r: Room) -> Vec<Cell> {
    vec![Cell::new(r.area, Align::Justify)]
}

/// Baris menurun seperti tangga; `side` menentukan arahnya.
pub fn stairs(r: Room) -> Vec<Cell> {
    let count = r.levels();
    let share = match () {
        _ if r.wide() => 0.6,
        _ if r.tall() => 0.86,
        _ => 0.7,
    };
    let slices = r.slices(&vec![1.0; count]);
    let cell = |(i, rect): (usize, Rect)| {
        let step = if count > 1 { i as f32 / (count - 1) as f32 } else { 0.5 };
        let step = if r.side > 0.0 { step } else { 1.0 - step };
        let x = rect.x + rect.w * (1.0 - share) * step;
        Cell::new(Rect::new(x, rect.y, rect.w * share, rect.h), Align::Left).even()
    };
    slices.into_iter().enumerate().map(cell).collect()
}

/// Baris bergantian menempel kiri dan kanan.
pub fn zigzag(r: Room) -> Vec<Cell> {
    let slices = r.slices(&vec![1.0; r.levels()]);
    let cell = |(i, rect)| Cell::new(rect, if i % 2 == 0 { r.near() } else { r.far() }).even();
    slices.into_iter().enumerate().map(cell).collect()
}

fn heights(r: Room, weights: &[f32]) -> Vec<Cell> {
    // Petak yang tinggi memuat kata lebih sedikit, jadi hurufnya memang lebih besar.
    let slices = r.slices(weights);
    let cell = |(rect, weight): (Rect, &f32)| Cell::new(rect, Align::Justify).weight(1.0 / weight);
    slices.into_iter().zip(weights).map(cell).collect()
}

/// Makin ke bawah makin besar.
pub fn grow(r: Room) -> Vec<Cell> {
    heights(r, if r.wide() { &[1.0, 1.9] } else { &[1.0, 1.7, 2.8] })
}

/// Makin ke bawah makin kecil.
pub fn shrink(r: Room) -> Vec<Cell> {
    heights(r, if r.wide() { &[1.9, 1.0] } else { &[2.8, 1.7, 1.0] })
}

/// Baris besar dan kecil berselang.
pub fn pulse(r: Room) -> Vec<Cell> {
    heights(r, if r.wide() { &[1.0, 1.7] } else { &[1.0, 2.1, 1.0, 2.1] })
}

fn columns(r: Room, count: usize) -> Vec<Cell> {
    if r.tall() {
        let slices = r.slices(&vec![1.0; count]);
        return slices.into_iter().map(|rect| Cell::new(rect, Align::Left).even()).collect();
    }
    let count = count.min(r.words).max(1);
    let gap = r.gap() * 1.4;
    let w = (r.area.w - gap * (count - 1) as f32) / count as f32;
    (0..count)
        .map(|i| {
            let rect = Rect::new(r.area.x + (w + gap) * i as f32, r.area.y, w, r.area.h);
            Cell::new(rect, Align::Left).valign(if r.side > 0.0 { 0.0 } else { 1.0 }).even()
        })
        .collect()
}

pub fn two_columns(r: Room) -> Vec<Cell> {
    columns(r, 2)
}

/// Dua atau tiga kolom yang mulainya makin rendah.
pub fn three_columns(r: Room) -> Vec<Cell> {
    // Kata yang sedikit cukup dua kolom, supaya hurufnya tidak kecil.
    let mut cells = columns(r, if r.words < 6 { 2 } else { 3 });
    let count = cells.len();
    if !r.tall() && count > 1 {
        for (i, cell) in cells.iter_mut().enumerate() {
            cell.valign = i as f32 / (count - 1) as f32;
        }
    }
    cells
}

/// Dua kelompok di sudut yang berseberangan, tengahnya kosong.
pub fn poles(r: Room) -> Vec<Cell> {
    if r.words < 2 {
        return vec![
            Cell::new(r.part(if r.side > 0.0 { 0.0 } else { 0.42 }, 0.0, 0.58, 0.46), r.near())
                .valign(0.0),
        ];
    }
    let (w, h) = if r.tall() { (0.92, 0.42) } else { (0.62, 0.46) };
    let x = if r.side > 0.0 { 0.0 } else { 1.0 - w };
    vec![
        Cell::new(r.part(x, 0.0, w, h), r.near()).valign(0.0),
        Cell::new(r.part(1.0 - w - x, 1.0 - h, w, h), r.far()).valign(1.0),
    ]
}

/// Menempel di tepi atas dan bawah; hiasannya di tengah.
pub fn edges(r: Room) -> Vec<Cell> {
    if r.words < 2 {
        return vec![Cell::new(r.part(0.0, 0.0, 1.0, 0.36), Align::Justify).valign(0.0)];
    }
    vec![
        Cell::new(r.part(0.0, 0.0, 1.0, 0.36), Align::Justify).valign(0.0),
        Cell::new(r.part(0.0, 0.64, 1.0, 0.36), Align::Justify).valign(1.0),
    ]
}

/// Bertemu di satu sumbu tengah, seperti kredit film.
pub fn axis(r: Room) -> Vec<Cell> {
    if r.words < 2 {
        let part = if r.tall() { r.part(0.0, 0.0, 1.0, 0.47) } else { r.part(0.0, 0.0, 0.48, 1.0) };
        return vec![Cell::new(part, Align::Right)];
    }
    if r.tall() {
        return vec![
            Cell::new(r.part(0.0, 0.0, 1.0, 0.47), Align::Right).valign(1.0).even(),
            Cell::new(r.part(0.0, 0.53, 1.0, 0.47), Align::Left).valign(0.0).even(),
        ];
    }
    vec![
        Cell::new(r.part(0.0, 0.0, 0.48, 1.0), Align::Right).even(),
        Cell::new(r.part(0.52, 0.0, 0.48, 1.0), Align::Left).even(),
    ]
}

/// Kata pertama raksasa, sisanya di bawahnya.
pub fn lead(r: Room) -> Vec<Cell> {
    if r.words < 2 {
        return full(r);
    }
    let w = if r.tall() { 0.9 } else { 0.66 };
    let x = if r.side > 0.0 { 1.0 - w } else { 0.0 };
    vec![
        Cell::new(r.part(0.0, 0.0, 1.0, 0.54), r.near()).valign(0.0).take(1),
        Cell::new(r.part(x, 0.6, w, 0.4), r.far()).valign(1.0),
    ]
}

/// Kata terakhir raksasa di bawah.
pub fn tail(r: Room) -> Vec<Cell> {
    if r.words < 2 {
        return full(r);
    }
    let w = if r.tall() { 0.9 } else { 0.66 };
    let x = if r.side > 0.0 { 0.0 } else { 1.0 - w };
    vec![
        Cell::new(r.part(x, 0.0, w, 0.4), r.near()).valign(0.0).take(r.words - 1),
        Cell::new(r.part(0.0, 0.46, 1.0, 0.54), r.far()).valign(1.0).take(1),
    ]
}

/// Kata pertama berdiri tegak di tepi.
pub fn standing(r: Room) -> Vec<Cell> {
    if r.words < 2 {
        return center(r);
    }
    let w = if r.tall() { 0.24 } else { 0.2 };
    vec![
        Cell::new(r.part(0.0, 0.0, w, 1.0), Align::Justify).angle(-FRAC_PI_2).take(1),
        Cell::new(r.part(w + 0.05, 0.0, 0.95 - w, 1.0), Align::Left),
    ]
}

/// Petak kisi, sekelompok kata per petak.
pub fn grid(r: Room) -> Vec<Cell> {
    let (columns, rows) = match () {
        _ if r.tall() => (1, 4),
        _ if r.words >= 6 && r.wide() => (3, 1),
        _ if r.words >= 6 => (3, 2),
        _ if r.wide() => (2, 1),
        _ => (2, 2),
    };
    let count = (columns * rows).min(r.words).max(1);
    let rows = count.div_ceil(columns);
    let gap = r.gap();
    let w = (r.area.w - gap * (columns - 1) as f32) / columns as f32;
    let h = (r.area.h - gap * (rows - 1) as f32) / rows as f32;
    (0..count)
        .map(|i| {
            let (column, row) = ((i % columns) as f32, (i / columns) as f32);
            let rect = Rect::new(r.area.x + (w + gap) * column, r.area.y + (h + gap) * row, w, h);
            Cell::new(rect, Align::Left).valign(if rows == 1 { 0.5 } else { 0.0 }).even()
        })
        .collect()
}

/// Seluruh baris miring.
pub fn tilt(r: Room) -> Vec<Cell> {
    vec![Cell::new(r.area, Align::Justify).angle(-0.14 * r.side)]
}

/// Tiap baris miring berlawanan.
pub fn rocking(r: Room) -> Vec<Cell> {
    let slices = r.slices(&vec![1.0; r.levels()]);
    let cell = |(i, rect)| {
        let way = if i % 2 == 0 { r.side } else { -r.side };
        Cell::new(rect, Align::Center).angle(0.05 * way)
    };
    slices.into_iter().enumerate().map(cell).collect()
}

/// Kelompok kecil di satu sudut bawah.
pub fn corner(r: Room) -> Vec<Cell> {
    let (w, h) = match r.area.w / r.area.h {
        ratio if ratio < 0.95 => (0.95, 0.5),
        ratio if ratio < 1.5 => (0.95, 0.62),
        _ => (0.62, 0.62),
    };
    let x = if r.side > 0.0 { 0.0 } else { 1.0 - w };
    vec![Cell::new(r.part(x, 1.0 - h, w, h), r.near()).valign(1.0)]
}

/// Pita mendatar di tengah.
pub fn ribbon(r: Room) -> Vec<Cell> {
    let h = if r.wide() { 0.7 } else { 0.56 };
    vec![Cell::new(r.part(0.0, (1.0 - h) / 2.0, 1.0, h), Align::Justify)]
}

/// Melengkung mengikuti busur.
pub fn arc(r: Room) -> Vec<Cell> {
    vec![Cell { bend: true, ..Cell::new(r.area, Align::Center) }]
}

/// Kata naik turun bergantian.
pub fn hop(r: Room) -> Vec<Cell> {
    vec![Cell { bounce: true, ..Cell::new(r.area, Align::Center) }]
}

/// Baris yang kepanjangan tetap satu bidang; pecahan kecil membuatnya tidak terbaca.
const LONG: usize = 24;

/// Barisnya terlalu panjang untuk berbagi tempat dengan hiasan.
pub fn crowded(view: &View) -> bool {
    view.shot.words.len() > LONG
}

/// Arah susunannya sesudah dicerminkan untuk baris kanan-ke-kiri; hiasan yang menempati
/// sudut kosongnya memakai ini.
pub fn lean(view: &View) -> f32 {
    if engine::right_to_left(view.shot) { -view.sign(400) } else { view.sign(400) }
}

/// Kata yang sudah ditempatkan; `turn` memutarnya di tempat.
#[derive(Clone)]
pub struct Spot {
    pub placed: Placed,
    pub turn: Option<Affine>,
    pub cell: usize,
}

impl From<&Placed> for Spot {
    fn from(placed: &Placed) -> Self {
        Self { placed: placed.clone(), turn: None, cell: 0 }
    }
}

/// Gaya huruf satu susunan.
#[derive(Clone, Copy)]
pub struct Look {
    pub form: Form,
    /// Huruf untuk semua kata, lalu untuk kata utamanya.
    pub faces: (Face, Face),
    pub upper: bool,
    pub dress: Dress,
    /// Tinggi huruf terbesar dibanding tinggi panel.
    pub max: f32,
    /// Jarak tambahan antar huruf, dalam em.
    pub track: f32,
    /// Nomor hiasan milik temanya.
    pub decor: usize,
}

/// Alas katanya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dress {
    Plain,
    /// Tiap baris di dalam kotak.
    Boxed,
    /// Hanya kata utamanya yang di dalam kotak.
    Marked,
    /// Garis di bawah tiap baris.
    Ruled,
}

/// Warna dan bidang yang disisakan hiasan untuk katanya.
#[derive(Clone, Copy)]
pub struct Stage {
    pub area: Rect,
    pub ink: Color,
    /// Kata utama.
    pub mark: Color,
    pub plate: Color,
    pub on_plate: Color,
}

pub fn arrange(cx: &mut Cx, view: &View, look: &Look, area: Rect) -> Vec<Spot> {
    let hero = engine::hero(view);
    let tokens: Vec<Token> = engine::tokens(cx, view, |i| {
        (if i == hero { look.faces.1 } else { look.faces.0 }, look.upper)
    });
    let long = view.shot.words.iter().any(|word| word.text.chars().count() > 10);
    let track = if long { look.track * 0.3 } else { look.track };
    let tokens: Vec<Token> =
        if track > 0.0 { tokens.iter().map(|t| tracked(t, track)).collect() } else { tokens };
    let words = tokens.len();
    let room = Room { area, words, side: view.sign(400) };
    let mut cells = if words > LONG { full(room) } else { (look.form)(room) };
    if engine::right_to_left(view.shot) {
        for cell in &mut cells {
            cell.rect.x = area.x + area.right() - cell.rect.right();
            cell.align = match cell.align {
                Align::Left => Align::Right,
                Align::Right => Align::Left,
                other => other,
            };
        }
    }
    let (leading, pad) = match look.dress {
        Dress::Plain => (0.16, 0.0),
        Dress::Marked => (0.3, 0.02),
        Dress::Ruled => (0.36, 0.02),
        Dress::Boxed => (0.46, 0.035),
    };
    let options = Fit { leading, space: 0.24, max: cx.tall() * look.max, ..Fit::default() };
    let pad = pad * area.w.min(area.h);
    let spots = spread(&tokens, &cells, options, pad);
    if !cells.iter().any(|cell| cell.even) {
        return spots;
    }
    // Petak yang sederajat memakai huruf sebesar yang paling kecil di antaranya.
    let smallest = spots.iter().map(|spot| spot.placed.size).fold(options.max, f32::min);
    spread(&tokens, &cells, Fit { max: smallest, ..options }, pad)
}

/// Membagi kata berurutan ke petak-petaknya lalu menatanya.
fn spread(tokens: &[Token], cells: &[Cell], options: Fit, pad: f32) -> Vec<Spot> {
    let count = cells.len().min(tokens.len());
    let mut found = Vec::new();
    let (mut from, mut share) = (0, cells[..count].iter().map(|cell| cell.weight).sum::<f32>());
    for (number, cell) in cells[..count].iter().enumerate() {
        let after = count - number - 1;
        let most = tokens.len() - from - after;
        let rest: f32 = tokens[from..].iter().map(|t| t.word.width + 0.2).sum();
        let mut take = match cell.take {
            0 => {
                let target = rest * cell.weight / share.max(0.001);
                let mut width = 0.0;
                let fits = |token: &&Token| {
                    let own = token.word.width + 0.2;
                    width += own;
                    width - own / 2.0 <= target
                };
                tokens[from..].iter().take_while(fits).count()
            }
            fixed => fixed,
        };
        take = if after == 0 { most } else { take.clamp(1, most) };
        share -= cell.weight;
        for mut spot in settle(&tokens[from..from + take], cell, options, pad) {
            spot.placed.index += from;
            spot.cell = number;
            found.push(spot);
        }
        from += take;
    }
    found
}

/// Menata kata di satu petak, termasuk yang diputar, dilengkungkan, atau naik turun.
fn settle(tokens: &[Token], cell: &Cell, options: Fit, pad: f32) -> Vec<Spot> {
    let rect = cell.rect.inset(pad, pad);
    let (x, y) = rect.center();
    let options = Fit { align: cell.align, valign: cell.valign, ..options };
    let spots = |placed: Vec<Placed>, turn: Option<Affine>| {
        placed.into_iter().map(|placed| Spot { placed, turn, cell: 0 }).collect::<Vec<_>>()
    };
    if cell.angle != 0.0 {
        let (sin, cos) = (cell.angle.sin().abs(), cell.angle.cos().abs());
        let (w, h) = if cell.angle.abs() > 1.0 {
            (rect.h, rect.w)
        } else {
            let k = (rect.w / (rect.w * cos + rect.h * sin))
                .min(rect.h / (rect.w * sin + rect.h * cos));
            (rect.w * k, rect.h * k)
        };
        let lying = Rect::new(x - w / 2.0, y - h / 2.0, w, h);
        let turn = Affine::around((x, y), cell.angle, 1.0, 1.0);
        return spots(fit(tokens, lying, options), Some(turn));
    }
    if cell.bend {
        let drop = (rect.w * 0.13).min(rect.h * 0.24);
        let radius = rect.w * rect.w / (8.0 * drop.max(1.0));
        let flat = Rect::new(
            rect.x + rect.w * 0.05,
            rect.y + drop * 0.6,
            rect.w * 0.9,
            rect.h - drop * 2.2,
        );
        let mut found = spots(fit(tokens, flat, Fit { leading: 0.24, ..options }), None);
        for spot in &mut found {
            let center = spot.placed.ink().center();
            let angle = (center.0 - x) / radius;
            let (sin, cos) = angle.sin_cos();
            let shift = (x + radius * sin - center.0, radius * (1.0 - cos));
            spot.turn = Some(Affine::around(center, angle, 1.0, 1.0).shifted(shift.0, shift.1));
        }
        return found;
    }
    if cell.bounce {
        let calm = Fit { leading: options.leading.max(0.42), ..options };
        let mut found = spots(fit(tokens, rect.inset(0.0, rect.h * 0.08), calm), None);
        for spot in &mut found {
            let way = if spot.placed.index % 2 == 0 { -1.0 } else { 1.0 };
            spot.placed.y += way * (spot.placed.size * 0.13).min(rect.h * 0.08);
        }
        return found;
    }
    spots(fit(tokens, rect, options), None)
}

/// Cara satu kata datang.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Enter {
    /// Naik atau turun dari balik garis barisnya, huruf demi huruf.
    Rise,
    Drop,
    /// Meluncur dari samping dengan kabur gerak.
    Slide,
    /// Dari sangat besar.
    Zoom,
    /// Membesar dari titik tengahnya.
    Grow,
    /// Huruf muncul satu per satu tanpa gerak.
    Type,
    /// Tersingkap dari kiri ke kanan.
    Wipe,
    /// Terbuka tegak dari garis dasarnya.
    Shutter,
    /// Terbuka mendatar dari tengahnya.
    Flip,
    /// Berputar seperempat lingkaran dari sudut kirinya.
    Spin,
    /// Huruf yang renggang merapat.
    Gather,
    /// Balok warna menyapu, lalu meninggalkan katanya.
    Block,
}

/// Warna kata dan geraknya. `paints` lebih dari satu kalau warnanya berubah di batas bentuk.
pub struct Say<'a> {
    pub paints: &'a [(Color, Clip)],
    pub how: Enter,
    pub block: Color,
    pub tracking: f32,
}

pub fn say(out: &mut Vec<Item>, cx: &Cx, view: &View, spot: &Spot, say: &Say) {
    let placed = &spot.placed;
    let wanted = match say.how {
        Enter::Rise | Enter::Drop | Enter::Slide => 420.0,
        Enter::Zoom | Enter::Shutter | Enter::Flip | Enter::Block => 340.0,
        _ => 460.0,
    };
    let Some(p) = view.word(placed.index, wanted) else { return };
    let start = out.len();
    let ink = placed.ink();
    let center = ink.center();
    let room = placed.size * 0.05;
    let mask = Rect::new(ink.x - room, ink.y - room, ink.w + 2.0 * room, ink.h + 2.0 * room);
    let count = placed.word.glyphs.len().max(1) as f32;
    let q = ease::out_expo(p);
    let way = if placed.row.is_multiple_of(2) { view.sign(410) } else { -view.sign(410) };
    for (color, clip) in say.paints {
        // Potongan milik temanya tidak bisa digabung dengan topeng, jadi katanya memudar masuk.
        let free = spot.turn.is_some() || *clip != Clip::None;
        let from = out.len();
        let pen = Ink { tracking: say.tracking, ..Ink::of(placed, *color) };
        letters(out, &placed.word, pen, Some(placed.index), |k, item| {
            item.clip = *clip;
            if p >= 1.0 {
                return;
            }
            let own = |stagger: f32| {
                ease::out_expo((p * (1.0 + stagger) - stagger * k as f32 / count).clamp(0.0, 1.0))
            };
            let fade = ease::clamp(p * 3.0);
            match say.how {
                Enter::Rise | Enter::Drop => {
                    let q = own(0.6);
                    let way = if say.how == Enter::Rise { 1.0 } else { -1.0 };
                    if free {
                        item.center[1] += way * (1.0 - q) * mask.h * 0.5;
                        item.color[3] *= fade;
                    } else {
                        item.center[1] += way * (1.0 - q) * mask.h;
                        item.clip = Clip::Rect(mask);
                    }
                }
                Enter::Slide => {
                    item.center[0] += way * (1.0 - q) * cx.w * 0.8;
                    item.blur = [way * cx.w * 0.14 * (1.0 - q), 0.0];
                }
                Enter::Type if p * count < k as f32 => item.color[3] = 0.0,
                Enter::Wipe if free => item.color[3] *= own(1.0),
                Enter::Wipe => {
                    let w = mask.w * ease::in_out(p);
                    item.clip = Clip::Rect(Rect::new(mask.x, mask.y, w, mask.h));
                }
                Enter::Gather => {
                    let k = k as f32 - (count - 1.0) / 2.0;
                    item.center[0] += k * placed.size * 0.5 * (1.0 - q);
                    item.color[3] *= fade;
                }
                Enter::Block if p < 0.45 => item.color[3] = 0.0,
                Enter::Zoom => item.color[3] *= fade,
                _ => {}
            }
        });
        if p < 1.0 {
            let whole = match say.how {
                Enter::Zoom => {
                    let big = 1.0 + 1.3 * (1.0 - q);
                    Affine::around(center, 0.0, big, big)
                }
                Enter::Grow => {
                    let big = ease::out_back(p).max(0.01);
                    Affine::around(center, 0.0, big, big)
                }
                Enter::Shutter => {
                    Affine::around((center.0, ink.bottom()), 0.0, 1.0, ease::out_back(p).max(0.01))
                }
                Enter::Flip => Affine::around(center, 0.0, q.max(0.01), 1.0),
                Enter::Spin => {
                    let q = ease::out_back(p);
                    Affine::around((ink.x, ink.bottom()), -(1.0 - q) * 1.35, 1.0, 1.0)
                }
                _ => Affine::moved(0.0, 0.0),
            };
            draw::transform_from(out, from, &whole);
        }
    }
    if say.how == Enter::Block && p < 1.0 {
        let (left, right) = if p < 0.45 {
            (0.0, ease::out_expo(p / 0.45))
        } else {
            (ease::in_out((p - 0.45) / 0.55), 1.0)
        };
        let bar = Rect::new(mask.x + mask.w * left, mask.y, mask.w * (right - left), mask.h);
        out.push(Item::rect(bar, say.block));
    }
    if let Some(turn) = &spot.turn {
        draw::transform_from(out, start, turn);
    }
}

/// Alas dan kata satu baris lirik. `how` gerakan katanya, `tracking` jarak hurufnya.
pub fn recite(
    out: &mut Vec<Item>,
    cx: &mut Cx,
    view: &View,
    look: &Look,
    stage: &Stage,
    (how, tracking): (Enter, f32),
) {
    let spots = arrange(cx, view, look, stage.area);
    let hero = engine::hero(view);
    plates(out, cx, view, &spots, look.dress, stage);
    for spot in &spots {
        let color = match look.dress {
            Dress::Boxed => stage.on_plate,
            Dress::Marked if spot.placed.index == hero => stage.on_plate,
            _ if spot.placed.index == hero => stage.mark,
            _ => stage.ink,
        };
        let paints = [(color, Clip::None)];
        say(out, cx, view, spot, &Say { paints: &paints, how, block: stage.mark, tracking });
    }
}

/// Alas tiap baris, digambar sebelum semua katanya supaya tidak ada yang tertutup.
pub fn plates(
    out: &mut Vec<Item>,
    cx: &Cx,
    view: &View,
    spots: &[Spot],
    dress: Dress,
    stage: &Stage,
) {
    let hero = engine::hero(view);
    let mut seen = None;
    for spot in spots {
        let (placed, line) = (&spot.placed, spot.placed.line);
        let chosen = match dress {
            Dress::Plain => return,
            Dress::Marked => placed.index == hero,
            _ => seen != Some((spot.cell, placed.row)),
        };
        if !chosen {
            continue;
        }
        seen = Some((spot.cell, placed.row));
        // Alasnya datang sedikit sebelum katanya.
        let since = view.age - view.shot.words[placed.index].at + 170.0;
        if since < 0.0 {
            continue;
        }
        let open = ease::out_expo(since / view.pace(420.0));
        let pad = placed.size * 0.16;
        let (rect, color) = match dress {
            Dress::Marked => (placed.ink().inset(-pad, -pad * 0.8), stage.plate),
            Dress::Ruled => {
                let thick = (placed.size * 0.035).max(1.5 * cx.u);
                let y = line.bottom() + placed.size * 0.12;
                (Rect::new(line.x, y, line.w, thick), stage.ink)
            }
            _ => (line.inset(-pad, -pad), stage.plate),
        };
        let w = rect.w * open;
        let x = if placed.row % 2 == 0 { rect.x } else { rect.right() - w };
        let item = Item::rect(Rect::new(x, rect.y, w, rect.h), color);
        out.push(spot.turn.map_or(item, |turn| item.transform(&turn)));
    }
}

// ---- Potongan hiasan yang dipakai lebih dari satu tema ----

/// Membelah bidang: panel hiasan dan sisanya. Di bingkai tegak panelnya di atas atau bawah.
pub fn split(cx: &Cx, area: Rect, share: f32, side: f32) -> (Rect, Rect) {
    let gap = cx.w.min(cx.h) * 0.05;
    if cx.portrait {
        let h = cx.h * share * 0.8;
        if side > 0.0 {
            let top = area.y.max(h + gap);
            return (
                Rect::new(0.0, 0.0, cx.w, h),
                Rect::new(area.x, top, area.w, area.bottom() - top),
            );
        }
        let rest = area.bottom().min(cx.h - h - gap) - area.y;
        return (Rect::new(0.0, cx.h - h, cx.w, h), Rect::new(area.x, area.y, area.w, rest));
    }
    let w = cx.w * share;
    if side > 0.0 {
        let left = area.x.max(w + gap);
        return (
            Rect::new(0.0, 0.0, w, cx.h),
            Rect::new(left, area.y, area.right() - left, area.h),
        );
    }
    let rest = area.right().min(cx.w - w - gap) - area.x;
    (Rect::new(cx.w - w, 0.0, w, cx.h), Rect::new(area.x, area.y, rest, area.h))
}

/// Panel yang masuk dari tepi terdekatnya; `open` 0 sampai 1.
pub fn arriving(cx: &Cx, r: Rect, open: f32) -> Rect {
    if r.w >= cx.w * 0.99 {
        let h = r.h * open;
        return Rect::new(r.x, if r.y > 1.0 { r.bottom() - h } else { r.y }, r.w, h);
    }
    let w = r.w * open;
    Rect::new(if r.x > 1.0 { r.right() - w } else { r.x }, r.y, w, r.h)
}

pub fn hero_text(view: &View) -> String {
    view.shot.words.get(engine::hero(view)).map_or(String::new(), |word| word.text.clone())
}

/// Teks hiasan yang memenuhi `r` dan sengaja terpotong tepinya. `fill` 1 berarti tinggi
/// hurufnya setinggi bidangnya.
pub fn cropped(
    cx: &mut Cx,
    out: &mut Vec<Item>,
    (face, text): (Face, &str),
    r: Rect,
    fill: f32,
    color: Color,
) {
    let shaped = cx.fonts.word(face, text);
    let cap = cx.fonts.cap(face).max(0.1);
    let size = r.h * fill / cap;
    let (x, y) = r.center();
    let pen = Ink {
        x: x - shaped.width * size / 2.0,
        y: y + size * cap / 2.0,
        size,
        color,
        tracking: 0.0,
    };
    letters(out, &shaped, pen, None, |_, item| item.clip = Clip::Rect(r));
}

/// Barisan kata utama yang berjalan di dalam `r`.
pub fn marquee(
    cx: &mut Cx,
    view: &View,
    out: &mut Vec<Item>,
    (face, upper): (Face, bool),
    (r, rows): (Rect, usize),
    color: impl Fn(usize) -> Color,
) {
    let text = hero_text(view);
    let shaped = cx.fonts.word(face, &if upper { text.to_uppercase() } else { text });
    let cap = cx.fonts.cap(face).max(0.1);
    let band = r.h / rows as f32;
    let size = band * 0.8 / cap;
    let run = (shaped.width * size + size * 0.35).max(band);
    for row in 0..rows {
        let way = if row % 2 == 0 { 1.0 } else { -1.0 };
        let travel = view.age * 0.08 * cx.u * way + random(view.seed, row as u64 + 420) * run;
        let mut x = r.x + travel.rem_euclid(run) - run;
        while x < r.right() {
            let y = r.y + band * row as f32 + (band + size * cap) / 2.0;
            let pen = Ink { x, y, size, color: color(row), tracking: 0.0 };
            letters(out, &shaped, pen, None, |_, item| item.clip = Clip::Rect(r));
            x += run;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seratus_kartu_habis_sebelum_berulang() {
        for seed in 0..300 {
            let cards = deal(seed, 300);
            // Awalnya sama berapa pun jumlah barisnya.
            assert_eq!(deal(seed, 47), cards[..47]);
            for deck in cards.chunks(LOOKS * MOTIONS) {
                let mut own = deck.to_vec();
                own.sort_unstable();
                own.dedup();
                assert_eq!(own.len(), 100, "benih {seed}");
            }
            for pair in cards.windows(2) {
                assert!(pair[0].0 != pair[1].0 && pair[0].1 != pair[1].1, "benih {seed}");
            }
        }
        assert_ne!(deal(1, 20), deal(2, 20));
    }
}
