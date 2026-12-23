//! Daftar gambar satu bingkai: semua tema menulis bentuk dan huruf ke sini.
//!
//! Koordinatnya piksel bingkai, dengan titik nol di kiri atas.

pub type Color = [f32; 4];

pub const fn hex(value: u32) -> Color {
    [
        ((value >> 16) & 0xff) as f32 / 255.0,
        ((value >> 8) & 0xff) as f32 / 255.0,
        (value & 0xff) as f32 / 255.0,
        1.0,
    ]
}

pub fn alpha(color: Color, alpha: f32) -> Color {
    [color[0], color[1], color[2], color[3] * alpha.clamp(0.0, 1.0)]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn center(self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn inset(self, x: f32, y: f32) -> Self {
        Self::new(self.x + x, self.y + y, (self.w - 2.0 * x).max(1.0), (self.h - 2.0 * y).max(1.0))
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tex {
    None,
    /// Huruf: nomor fon, nomor glif, dan ukuran rasternya.
    Glyph(u16, u16, u16),
}

pub mod kind {
    pub const RECT: u8 = 0;
    pub const ELLIPSE: u8 = 1;
    pub const TRIANGLE: u8 = 2;
    pub const GLYPH: u8 = 3;
    pub const WAVE: u8 = 5;
    pub const TORN: u8 = 6;
    pub const STAR: u8 = 7;
    pub const QUARTER: u8 = 8;
    pub const HALF: u8 = 9;
}

pub mod pattern {
    pub const SOLID: u8 = 0;
    pub const DOTS: u8 = 1;
    pub const STRIPES: u8 = 2;
    pub const GRID: u8 = 3;
}

/// Bagian bingkai yang boleh terlihat.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Clip {
    #[default]
    None,
    Rect(Rect),
    Circle(f32, f32, f32),
    OutsideCircle(f32, f32, f32),
    /// Segitiga sama sisi menghadap atas: pusat dan jari-jari lingkar luarnya.
    Triangle(f32, f32, f32),
    /// Sisi yang memenuhi `x*nx + y*ny < d`.
    Half(f32, f32, f32),
    /// Bilah mendatar yang masuk bergantian dari kiri dan kanan.
    Strips {
        progress: f32,
        count: f32,
        width: f32,
        height: f32,
    },
    /// Petak lingkaran yang membesar.
    Tiles {
        progress: f32,
        cell: f32,
    },
    /// Tepi sobek yang menyapu dari kiri (arah 1) atau dari kanan (arah -1).
    Torn {
        edge: f32,
        rough: f32,
        direction: f32,
    },
}

impl Clip {
    pub fn encode(self) -> (f32, [f32; 4]) {
        match self {
            Clip::None => (0.0, [0.0; 4]),
            Clip::Rect(r) => (1.0, [r.x, r.y, r.right(), r.bottom()]),
            Clip::Circle(x, y, r) => (2.0, [x, y, r, 0.0]),
            Clip::OutsideCircle(x, y, r) => (3.0, [x, y, r, 0.0]),
            Clip::Triangle(x, y, r) => (8.0, [x, y, r, 0.0]),
            Clip::Half(x, y, d) => (4.0, [x, y, d, 0.0]),
            Clip::Strips { progress, count, width, height } => {
                (5.0, [progress, count, width, height])
            }
            Clip::Tiles { progress, cell } => (6.0, [progress, cell, 0.0, 0.0]),
            Clip::Torn { edge, rough, direction } => (7.0, [edge, rough, direction, 0.0]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub center: [f32; 2],
    pub half: [f32; 2],
    /// Sumbu x dan y bentuknya, untuk putar, miring, dan skala.
    pub axes: [f32; 4],
    pub uv: [f32; 4],
    pub color: Color,
    pub color2: Color,
    pub clip: Clip,
    /// Dipasang oleh mesin untuk transisi.
    pub reveal: Clip,
    pub blur: [f32; 2],
    pub soft: f32,
    pub outline: f32,
    pub kind: u8,
    pub pattern: u8,
    pub params: [f32; 4],
    pub tex: Tex,
    /// Nomor kata lirik yang dibawa huruf ini; bukan hiasan.
    pub word: Option<u16>,
    /// Nomor panel di `Frame::panes`.
    pub pane: u8,
    /// Benda yang sedang melintas dari satu panel ke panel lain.
    pub roaming: bool,
}

impl Item {
    pub fn base(kind: u8, center: (f32, f32), half: (f32, f32), color: Color) -> Self {
        Self {
            center: [center.0, center.1],
            half: [half.0.max(0.0), half.1.max(0.0)],
            axes: [1.0, 0.0, 0.0, 1.0],
            uv: [0.0, 0.0, 1.0, 1.0],
            color,
            color2: [0.0; 4],
            clip: Clip::None,
            reveal: Clip::None,
            blur: [0.0; 2],
            soft: 0.0,
            outline: 0.0,
            kind,
            pattern: pattern::SOLID,
            params: [0.0; 4],
            tex: Tex::None,
            word: None,
            pane: 0,
            roaming: false,
        }
    }

    pub fn rect(r: Rect, color: Color) -> Self {
        Self::base(kind::RECT, r.center(), (r.w / 2.0, r.h / 2.0), color)
    }

    pub fn circle(x: f32, y: f32, radius: f32, color: Color) -> Self {
        Self::base(kind::ELLIPSE, (x, y), (radius, radius), color)
    }

    pub fn ring(x: f32, y: f32, radius: f32, thickness: f32, color: Color) -> Self {
        Self::circle(x, y, radius, color).with([thickness, 0.0, 0.0, 0.0])
    }

    pub fn shape(kind: u8, center: (f32, f32), half: (f32, f32), color: Color) -> Self {
        Self::base(kind, center, half, color)
    }

    /// Garis bergelombang; `zigzag` membuatnya patah-patah.
    pub fn wave(
        r: Rect,
        wavelength: f32,
        thickness: f32,
        phase: f32,
        zigzag: bool,
        color: Color,
    ) -> Self {
        Self::base(kind::WAVE, r.center(), (r.w / 2.0, r.h / 2.0), color).with([
            wavelength,
            thickness,
            phase,
            f32::from(u8::from(zigzag)),
        ])
    }

    pub fn torn(r: Rect, rough: f32, seed: f32, color: Color) -> Self {
        Self::base(kind::TORN, r.center(), (r.w / 2.0, r.h / 2.0), color)
            .with([rough, seed, 0.0, 0.0])
    }

    pub fn star(x: f32, y: f32, radius: f32, points: f32, inner: f32, color: Color) -> Self {
        Self::base(kind::STAR, (x, y), (radius, radius), color).with([points, inner, 0.0, 0.0])
    }

    pub fn with(mut self, params: [f32; 4]) -> Self {
        self.params = params;
        self
    }

    pub fn fill(mut self, fill: u8, second: Color, scale: f32, amount: f32) -> Self {
        self.pattern = fill;
        self.color2 = second;
        self.params[2] = scale;
        self.params[3] = amount;
        self
    }

    pub fn clipped(mut self, clip: Clip) -> Self {
        self.clip = clip;
        self
    }

    pub fn soft(mut self, soft: f32) -> Self {
        self.soft = soft.max(0.0);
        self
    }

    pub fn outlined(mut self, width: f32, color: Color) -> Self {
        self.outline = width;
        self.color2 = color;
        self
    }

    /// Menerapkan transformasi dengan titik tetap: `p' = pivot + m(p - pivot) + geser`.
    pub fn transform(mut self, t: &Affine) -> Self {
        let (x, y) = t.apply(self.center[0], self.center[1]);
        self.center = [x, y];
        let [ax, ay, bx, by] = self.axes;
        let [a, b, c, d] = t.m;
        self.axes = [a * ax + c * ay, b * ax + d * ay, a * bx + c * by, b * bx + d * by];
        self
    }

    pub fn rotate(self, angle: f32) -> Self {
        let pivot = (self.center[0], self.center[1]);
        self.transform(&Affine::around(pivot, angle, 1.0, 1.0))
    }

    /// Kotak pembatas di bingkai.
    #[cfg(test)]
    pub fn bounds(&self) -> Rect {
        let [ax, ay, bx, by] = self.axes;
        let x = (ax * self.half[0]).abs() + (bx * self.half[1]).abs();
        let y = (ay * self.half[0]).abs() + (by * self.half[1]).abs();
        Rect::new(self.center[0] - x, self.center[1] - y, 2.0 * x, 2.0 * y)
    }
}

/// `m` adalah matriks kolom: (a, b) sumbu x dan (c, d) sumbu y.
#[derive(Clone, Copy, Debug)]
pub struct Affine {
    pub m: [f32; 4],
    pub pivot: (f32, f32),
    pub shift: (f32, f32),
}

impl Affine {
    pub fn around(pivot: (f32, f32), angle: f32, sx: f32, sy: f32) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self { m: [cos * sx, sin * sx, -sin * sy, cos * sy], pivot, shift: (0.0, 0.0) }
    }

    pub fn moved(x: f32, y: f32) -> Self {
        Self { m: [1.0, 0.0, 0.0, 1.0], pivot: (0.0, 0.0), shift: (x, y) }
    }

    pub fn shifted(mut self, x: f32, y: f32) -> Self {
        self.shift = (self.shift.0 + x, self.shift.1 + y);
        self
    }

    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.pivot.0, y - self.pivot.1);
        let [a, b, c, d] = self.m;
        (
            self.pivot.0 + a * dx + c * dy + self.shift.0,
            self.pivot.1 + b * dx + d * dy + self.shift.1,
        )
    }
}

/// Menggeser, memutar, atau menskalakan semua yang ditambahkan sejak `from`.
pub fn transform_from(items: &mut [Item], from: usize, t: &Affine) {
    for item in items.iter_mut().skip(from) {
        *item = item.transform(t);
    }
}

/// Efek satu bingkai penuh, sesudah semua bentuk digambar.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Post {
    pub grain: f32,
    pub vignette: f32,
    pub paper: f32,
    /// Butiran berganti mengikuti posisi lagu, jadi diam saat dijeda.
    pub grain_frame: f32,
    pub shake: [f32; 2],
    pub whip: [f32; 2],
    /// Bilah bergeser: jarak, jumlah, dan benih.
    pub slice: [f32; 3],
    /// 1 membalik warna seluruh bingkai, untuk jembatan sinema.
    pub invert: f32,
}

/// Bagian layar tempat sebuah panel digambar. Bendanya memakai koordinat panel itu
/// sendiri (termasuk semua potongannya); `offset` memindahkannya ke layar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    pub offset: (f32, f32),
    /// Dalam koordinat layar; di luar ini tidak digambar.
    pub clip: Rect,
    /// Regangan isinya di sekitar `pivot` (koordinat layar), untuk peralihan tata letak.
    pub scale: (f32, f32),
    pub pivot: (f32, f32),
    /// Bentuk dalam koordinat layar yang membatasi seluruh isi panel.
    pub mask: Clip,
}

impl Pane {
    pub const fn plain(offset: (f32, f32), clip: Rect) -> Self {
        Self { offset, clip, scale: (1.0, 1.0), pivot: (0.0, 0.0), mask: Clip::None }
    }
}

/// Paling banyak panel dalam satu bingkai (dua tata letak saat beralih, plus yang bebas).
pub const PANES: usize = 64;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub items: Vec<Item>,
    /// Kosong berarti satu panel selayar.
    pub panes: Vec<Pane>,
    pub post: Post,
}

impl Frame {
    /// Mendaftarkan panel dan mengembalikan nomornya.
    pub fn pane(&mut self, pane: Pane) -> u8 {
        match self.panes.iter().position(|found| *found == pane) {
            Some(found) => found as u8,
            None => {
                if self.panes.len() < PANES {
                    self.panes.push(pane);
                }
                (self.panes.len() - 1) as u8
            }
        }
    }
}

pub mod ease {
    pub fn clamp(t: f32) -> f32 {
        t.clamp(0.0, 1.0)
    }
    pub fn out_expo(t: f32) -> f32 {
        let t = clamp(t);
        if t >= 1.0 { 1.0 } else { 1.0 - (-9.0 * t).exp2() }
    }
    pub fn out_cubic(t: f32) -> f32 {
        1.0 - (1.0 - clamp(t)).powi(3)
    }
    pub fn in_cubic(t: f32) -> f32 {
        clamp(t).powi(3)
    }
    pub fn in_out(t: f32) -> f32 {
        let t = clamp(t);
        if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
    }
    /// Lewat sedikit lalu kembali.
    pub fn out_back(t: f32) -> f32 {
        let t = clamp(t) - 1.0;
        1.0 + 2.9 * t * t * t + 1.9 * t * t
    }
    /// Pegas yang meredam, untuk pantulan.
    pub fn spring(t: f32) -> f32 {
        let t = clamp(t);
        if t >= 1.0 { 1.0 } else { 1.0 - (-7.0 * t).exp() * (t * 13.0).cos() }
    }
}

/// Angka acak yang tetap untuk benih yang sama.
pub fn hash(seed: u64, salt: u64) -> u64 {
    let mut x = seed ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Antara 0 dan 1.
pub fn random(seed: u64, salt: u64) -> f32 {
    (hash(seed, salt) >> 40) as f32 / (1u64 << 24) as f32
}

/// Antara -1 dan 1.
pub fn signed(seed: u64, salt: u64) -> f32 {
    random(seed, salt) * 2.0 - 1.0
}
