//! Merangkai satu bingkai sebagai fungsi murni dari posisi lagu, lagunya, temanya, dan
//! ukuran layar. Tidak ada keadaan yang dibawa antar bingkai, jadi melompat, jeda, dan
//! ganti lagu langsung benar tanpa memutar ulang kejadian yang terlewat.
use super::{
    change,
    clock::EstimatedBeat,
    draw::{self, Affine, Clip, Color, Frame, Item, Pane, Post, Rect, ease, hash},
    forms,
    layout::{self, Fit, Label, Placed, Token},
    score::{LEAD, Score, Section, Shot},
    text::{Face, Fonts},
    themes,
};

/// Semua yang diketahui tema tentang saat ini.
pub struct Cx<'a> {
    pub w: f32,
    pub h: f32,
    /// Satuan: 1 sama dengan satu piksel di layar setinggi 1080.
    pub u: f32,
    pub portrait: bool,
    pub beat: EstimatedBeat,
    pub energy: f32,
    pub seed: u64,
    /// Seluruh layar yang dibagi menjadi panel atas dan bawah.
    pub stacked: bool,
    /// Menggeser pilihan susunan, supaya dua panel atau dua layar tidak sama.
    pub variant: usize,
    pub section: Section,
    pub fonts: &'a mut Fonts,
}

impl Cx<'_> {
    /// Tinggi acuan ukuran huruf: di panel yang lebar dan pendek, lebarnya ikut dihitung.
    pub fn tall(&self) -> f32 {
        self.h.max(self.w * 0.5)
    }

    /// Panel yang sangat lebar dan pendek, misalnya separuh layar di tata letak atas-bawah.
    pub fn wide(&self) -> bool {
        self.w > self.h * 2.6
    }

    /// Memilih satu susunan dari `options` untuk baris ke-`index`.
    pub fn choose(&self, index: usize, options: &[usize]) -> usize {
        options[(pick(self.seed, index, options.len()) + self.variant) % options.len()]
    }
}

/// Satu baris yang sedang digambar.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub index: usize,
    pub shot: &'a Shot,
    /// Milidetik sejak barisnya mulai.
    pub age: f32,
    /// 0 selama masih tampil, lalu naik ke 1 selama digantikan baris berikutnya.
    pub exit: f32,
    pub seed: u64,
    /// Nomor susunan dan nomor gerakan katanya, lihat `forms::deal`.
    pub look: usize,
    pub motion: usize,
}

impl View<'_> {
    pub fn len(&self) -> f32 {
        (self.shot.end - self.shot.start).max(1.0)
    }

    pub fn chorus(&self) -> bool {
        self.shot.section == Section::Chorus
    }

    /// Lama gerak masuk: menyesuaikan panjang barisnya.
    pub fn pace(&self, wanted: f32) -> f32 {
        wanted.min(self.len() * 0.22).max(90.0)
    }

    /// Kata yang cepat berlalu masuk dengan cepat, yang ditahan boleh memakai waktunya.
    fn held(&self, i: usize) -> f32 {
        let words = &self.shot.words;
        words.get(i + 1).map_or(f32::MAX, |next| ((next.at - words[i].at) * 1.5).max(140.0))
    }

    /// 0 sampai 1: sejauh mana kata ini sudah masuk. `None` kalau belum waktunya.
    pub fn word(&self, i: usize, wanted: f32) -> Option<f32> {
        let at = self.shot.words.get(i)?.at;
        // Geraknya mulai lebih awal, jadi katanya sudah terbaca tepat saat dinyanyikan.
        let pace = self.pace(wanted).min(self.held(i));
        let local = self.age - at + 40.0 + pace * 0.3;
        (local >= 0.0).then(|| (local / pace).min(1.0))
    }

    pub fn random(&self, salt: u64) -> f32 {
        draw::random(self.seed, salt)
    }

    pub fn sign(&self, salt: u64) -> f32 {
        if hash(self.seed, salt) & 1 == 0 { 1.0 } else { -1.0 }
    }
}

/// Pilihan susunan untuk baris ke-`index`: tetap untuk lagu yang sama, tidak sama dengan
/// baris sebelumnya.
pub fn pick(seed: u64, index: usize, count: usize) -> usize {
    let at = |i: usize| (hash(seed, i as u64 + 17) % count.max(1) as u64) as usize;
    let mut previous = at(0);
    for i in 1..=index {
        let mut found = at(i);
        if found == previous {
            found = (found + 1 + (hash(seed, i as u64 + 91) % (count.max(2) as u64 - 1)) as usize)
                % count.max(1);
        }
        previous = found;
    }
    previous
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reveal {
    Cut,
    Strips(f32),
    /// Sapuan dari satu sisi (0 kiri, 1 kanan, 2 atas, 3 bawah) dengan bilah di depannya.
    Wipe(u8, Color, f32),
    Circle(f32, f32),
    Tiles,
    Torn(f32, Color),
    /// Tepi miring yang menyapu; sudutnya dalam radian.
    Slant(f32),
    /// Terbuka dari garis tengah, mendatar atau tegak.
    Open(bool),
    Triangle,
}

#[derive(Clone, Copy, Debug)]
pub struct Transition {
    pub ms: f32,
    pub reveal: Reveal,
    /// Yang lama digambar di atas yang baru, misalnya terbang melewati layar.
    pub old_on_top: bool,
}

pub trait Theme {
    fn transition(&self, cx: &Cx, view: &View) -> Transition;
    fn draw(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>);
    /// Isi panel pendamping: karya tentang baris yang sama tanpa membawa liriknya.
    fn partner(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>);
    /// Benda yang menyeberang dari satu panel ke panel lain.
    fn crosser(&self, cx: &Cx, view: &View, at: (f32, f32), radius: f32) -> Vec<Item>;
    /// Warna, tebal (piksel pada 1080), dan apakah bergerigi, untuk garis antar panel.
    fn seam(&self, view: &View) -> (Color, f32, bool);
    /// Tinggi pita hiasan selayar di atas dan bawah, yang tidak boleh dipakai panel.
    fn bands(&self, _: &Cx) -> (f32, f32) {
        (0.0, 0.0)
    }
    /// Hiasan yang tidak ikut transisi.
    fn overlay(&self, _: &mut Cx, _: &View, _: &mut Vec<Item>) {}
    fn post(&self, cx: &Cx, view: &View) -> Post;
}

pub const THEMES: usize = 5;

pub fn theme(index: u32) -> &'static dyn Theme {
    match index {
        1 => &themes::editorial::Editorial,
        2 => &themes::cinematic::Cinematic,
        3 => &themes::geometric::Geometric,
        4 => &themes::memphis::Memphis,
        _ => &themes::swiss::Swiss,
    }
}

/// Memotong `items[from..]` sesuai bentuk transisinya.
fn reveal(cx: &Cx, kind: Reveal, p: f32, from: usize, items: &mut Vec<Item>) {
    let (w, h) = (cx.w, cx.h);
    let mut bar = None;
    let clip = match kind {
        Reveal::Cut => return,
        Reveal::Strips(count) => {
            Clip::Strips { progress: ease::in_out(p), count, width: w, height: h }
        }
        Reveal::Wipe(side, color, thick) => {
            let q = ease::in_out(p);
            let thick = thick * w.min(h);
            let travel = |size: f32| q * (size + thick);
            let (area, edge) = match side {
                0 => (
                    Rect::new(0.0, 0.0, travel(w) - thick, h),
                    Rect::new(travel(w) - thick, 0.0, thick, h),
                ),
                1 => (
                    Rect::new(w - travel(w) + thick, 0.0, travel(w), h),
                    Rect::new(w - travel(w), 0.0, thick, h),
                ),
                2 => (
                    Rect::new(0.0, 0.0, w, travel(h) - thick),
                    Rect::new(0.0, travel(h) - thick, w, thick),
                ),
                _ => (
                    Rect::new(0.0, h - travel(h) + thick, w, travel(h)),
                    Rect::new(0.0, h - travel(h), w, thick),
                ),
            };
            bar = Some(Item::rect(edge, color));
            Clip::Rect(area)
        }
        Reveal::Circle(x, y) => {
            let far = x.max(w - x).hypot(y.max(h - y));
            Clip::Circle(x, y, far * ease::in_out(p))
        }
        Reveal::Slant(angle) => {
            let (ny, nx) = angle.sin_cos();
            let reach = |x: f32, y: f32| x * nx + y * ny;
            let ends = [reach(0.0, 0.0), reach(w, 0.0), reach(0.0, h), reach(w, h)];
            let low = ends.iter().copied().fold(f32::MAX, f32::min);
            let high = ends.iter().copied().fold(f32::MIN, f32::max);
            Clip::Half(nx, ny, low + (high - low) * ease::in_out(p))
        }
        Reveal::Open(across) => {
            let q = ease::in_out(p);
            let (x, y) = if across { (w * q, h) } else { (w, h * q) };
            Clip::Rect(Rect::new((w - x) / 2.0, (h - y) / 2.0, x, y))
        }
        // Lingkaran dalam segitiganya separuh jari-jarinya, jadi seluruh layar tertutup.
        Reveal::Triangle => Clip::Triangle(w / 2.0, h / 2.0, w.hypot(h) * 1.02 * ease::in_out(p)),
        Reveal::Tiles => Clip::Tiles { progress: ease::in_out(p), cell: w.min(h) / 5.0 },
        Reveal::Torn(direction, shadow) => {
            let rough = 0.03 * w.min(h);
            let edge = ease::in_out(p) * (w + 4.0 * rough) - 2.0 * rough;
            let edge = if direction > 0.0 { edge } else { w - edge };
            // Bayangan lembaran kertasnya, sedikit di depan tepinya.
            let mut under = Item::rect(Rect::new(0.0, 0.0, w, h), shadow);
            under.reveal = Clip::Torn { edge: edge + direction * 0.018 * w, rough, direction };
            items.insert(from, under);
            let clip = Clip::Torn { edge, rough, direction };
            items.iter_mut().skip(from + 1).for_each(|item| item.reveal = clip);
            return;
        }
    };
    items.iter_mut().skip(from).for_each(|item| item.reveal = clip);
    items.extend(bar);
}

/// Satu panel: letaknya di koordinat layar (boleh di luar layar, yaitu di layar lain).
#[derive(Clone, Debug, PartialEq)]
pub struct Arrangement {
    /// Ukuran layar (atau bingkai story) yang digambar.
    pub size: (f32, f32),
    /// Panel dalam urutan baca: kiri lalu kanan, atau atas lalu bawah.
    pub panes: Vec<Rect>,
    pub layout: u32,
    /// Lirik utama dan pendampingnya bertukar tempat.
    pub swap: bool,
    /// Nomor layar, supaya layar yang berbeda tersusun berbeda.
    pub variant: usize,
}

pub const LAYOUTS: u32 = 3;
pub const FULL: u32 = 0;
pub const SIDE: u32 = 1;
pub const STACKED: u32 = 2;

impl Arrangement {
    /// Satu layar yang dibagi sendiri menurut tata letaknya.
    pub fn own(size: (f32, f32), layout: u32, monitor: usize) -> Self {
        let (w, h) = size;
        let panes = match layout {
            SIDE => {
                let half = (w / 2.0).floor();
                vec![Rect::new(0.0, 0.0, half, h), Rect::new(half, 0.0, w - half, h)]
            }
            STACKED => {
                let half = (h / 2.0).floor();
                vec![Rect::new(0.0, 0.0, w, half), Rect::new(0.0, half, w, h - half)]
            }
            _ => vec![Rect::new(0.0, 0.0, w, h)],
        };
        Self { size, panes, layout, swap: monitor % 2 == 1, variant: monitor }
    }

    /// Susunan untuk layar ke-`own`. `screens` adalah letak tiap layar di meja (piksel) dan
    /// `canvases` ukuran bidang gambarnya. Layar yang berjajar searah tata letaknya menjadi
    /// satu panel masing-masing dalam satu ruang koordinat.
    pub fn arrange(
        screens: &[(i32, i32, u32, u32)],
        canvases: &[(f32, f32)],
        own: usize,
        layout: u32,
    ) -> Self {
        let size = canvases.get(own).copied().unwrap_or((0.0, 0.0));
        let side = layout == SIDE;
        let span = |i: usize| {
            let (x, y, w, h) = screens[i];
            if side { (x, x + w as i32) } else { (y, y + h as i32) }
        };
        let mut order: Vec<usize> = (0..screens.len().min(canvases.len())).collect();
        order.sort_by_key(|i| span(*i).0);
        let along = layout != FULL
            && order.len() > 1
            && own < order.len()
            && order.windows(2).all(|pair| span(pair[0]).1 <= span(pair[1]).0);
        if !along {
            return Self::own(size, layout, own);
        }
        let length = |i: usize| if side { canvases[i].0 } else { canvases[i].1 };
        let before = |i: usize| -> f32 {
            order.iter().take_while(|other| **other != i).map(|other| length(*other)).sum()
        };
        let panes = order
            .iter()
            .map(|&i| {
                let (w, h) = canvases[i];
                let shift = before(i) - before(own);
                if side {
                    Rect::new(shift, (size.1 - h) / 2.0, w, h)
                } else {
                    Rect::new((size.0 - w) / 2.0, shift, w, h)
                }
            })
            .collect();
        Self { size, panes, layout, swap: false, variant: 0 }
    }
}

/// Isi satu panel untuk satu baris.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Whole,
    /// Sebagian katanya, dari nomor pertama sampai sebelum nomor kedua.
    Words(usize, usize),
    Echo,
}

/// Barisnya dibaca dari kanan ke kiri, misalnya Arab atau Ibrani.
pub fn right_to_left(shot: &Shot) -> bool {
    let rtl = |word: &&super::score::Word| word.text.chars().any(super::text::rtl);
    shot.words.iter().filter(rtl).count() * 2 > shot.words.len()
}

/// Pembagian satu baris ke dua panel. Berganti menurut bagian lagu dan benih lagunya.
/// `side` benar kalau panelnya kiri-kanan: baris kanan-ke-kiri mulai dari panel kanan.
pub fn plan(score: &Score, index: usize, swap: bool, side: bool) -> [Part; 2] {
    let Some(shot) = score.shots.get(index) else {
        return [Part::Whole, Part::Echo];
    };
    let count = shot.words.len();
    let roll = hash(score.seed, index as u64 + 501);
    let lead_second = (index as u64 + hash(score.seed, shot.section as u64 + 7)) % 2 == 1;
    let split = !shot.silent
        && count >= 2
        && match shot.section {
            Section::Chorus => index % 3 != 2,
            Section::Bridge => true,
            _ => count >= 10 || roll % 5 < 2,
        };
    if split {
        // Dibelah di batas kata yang paling dekat dengan separuh hurufnya.
        let letters: Vec<usize> = shot.words.iter().map(|w| w.text.chars().count() + 1).collect();
        let total: usize = letters.iter().sum();
        let apart = |cut: &usize| (2 * letters[..*cut].iter().sum::<usize>()).abs_diff(total);
        let cut = (1..count).min_by_key(apart).unwrap_or(1);
        let (first, second) = (Part::Words(0, cut), Part::Words(cut, count));
        return if side && right_to_left(shot) { [second, first] } else { [first, second] };
    }
    if lead_second != swap { [Part::Echo, Part::Whole] } else { [Part::Whole, Part::Echo] }
}

/// Lama transisi antar baris menurut bagian lagunya: penutup tenang, refrein sigap.
fn tempo_of(section: Section) -> f32 {
    match section {
        Section::Opening => 1.3,
        Section::Outro => 1.6,
        Section::Break => 1.4,
        Section::Bridge => 1.15,
        Section::Chorus => 0.85,
        Section::Verse => 1.0,
    }
}

/// Yang tetap selama satu bingkai.
struct Moment<'a> {
    score: &'a Score,
    theme: u32,
    t: f32,
    /// Susunan dan gerakan yang dipaksakan, untuk memeriksa rancangan.
    card: Option<(usize, usize)>,
}

/// Panel yang sedang digambar.
#[derive(Clone, Copy)]
struct Slot {
    size: (f32, f32),
    /// 0 atau 1 dalam urutan baca; `None` kalau layarnya tidak dibagi.
    place: Option<usize>,
    swap: bool,
    /// Panelnya kiri-kanan.
    side: bool,
    /// Seluruh layar, dan isinya panel atas-bawah.
    stacked: bool,
    variant: usize,
}

/// Seluruh layar sebagai satu bidang, untuk hiasan selayar.
fn whole(arr: &Arrangement) -> Slot {
    Slot {
        size: arr.size,
        place: None,
        swap: false,
        side: false,
        stacked: arr.layout == STACKED && arr.panes.len() > 1,
        variant: arr.variant,
    }
}

impl Moment<'_> {
    fn cx<'f>(&self, fonts: &'f mut Fonts, slot: Slot) -> Cx<'f> {
        let (w, h) = slot.size;
        let score = self.score;
        let seed = hash(score.seed, u64::from(self.theme));
        Cx {
            w,
            h,
            u: w.min(h) / 1080.0,
            portrait: h > w,
            beat: score.tempo.at(self.t),
            energy: score.energy(self.t),
            seed: if slot.variant == 0 { seed } else { hash(seed, slot.variant as u64) },
            stacked: slot.stacked,
            variant: slot.variant + slot.place.unwrap_or(0),
            section: score.shots[score.shot_at(self.t)].section,
            fonts,
        }
    }

    /// Satu baris di satu panel: isinya sesuai pembagian, dalam koordinat panel.
    fn line(&self, cx: &mut Cx, slot: Slot, index: usize, exit: f32, out: &mut Vec<Item>) {
        let theme = theme(self.theme);
        let shot = &self.score.shots[index];
        let part = slot
            .place
            .map_or(Part::Whole, |place| plan(self.score, index, slot.swap, slot.side)[place % 2]);
        let cut;
        let (shown, first) = match part {
            Part::Words(from, to) => {
                cut = Shot { words: shot.words[from..to].to_vec(), ..shot.clone() };
                (&cut, from)
            }
            _ => (shot, 0),
        };
        let view = View {
            index,
            shot: shown,
            age: self.t - shot.start,
            exit,
            seed: hash(self.score.seed, (index as u64) << 8 | u64::from(self.theme)),
            look: 0,
            motion: 0,
        };
        // Panel dan layar lain memakai kartu yang digeser, jadi selalu berbeda di baris yang sama.
        let (look, motion) = moment_card(self, index, cx.variant);
        let view = View { look, motion, ..view };
        let from = out.len();
        if part == Part::Echo {
            theme.partner(cx, &view, out);
            out[from..].iter_mut().for_each(|item| item.word = None);
        } else {
            theme.draw(cx, &view, out);
            for item in out.iter_mut().skip(from) {
                item.word = item.word.map(|word| word + first as u16);
            }
        }
    }

    /// Isi satu panel, termasuk transisi dari baris sebelumnya.
    fn pane(&self, cx: &mut Cx, slot: Slot, out: &mut Vec<Item>) {
        let theme = theme(self.theme);
        let index = self.score.shot_at(self.t);
        let shot = &self.score.shots[index];
        let view = View {
            index,
            shot,
            age: self.t - shot.start,
            exit: 0.0,
            seed: hash(self.score.seed, (index as u64) << 8 | u64::from(self.theme)),
            look: 0,
            motion: 0,
        };
        let change = theme.transition(cx, &view);
        // Separuhnya selesai saat kata pertama dinyanyikan.
        let lead = if shot.silent { LEAD as f32 } else { shot.words[0].at.max(60.0) };
        let limit = (view.len() * 0.4).min(2.0 * lead);
        let length = (change.ms * tempo_of(shot.section)).min(limit).max(1.0);
        let p = view.age / length;
        if index > 0 && (0.0..1.0).contains(&p) && change.ms > 1.0 {
            if change.old_on_top {
                self.line(cx, slot, index, 0.0, out);
                self.line(cx, slot, index - 1, p.max(0.001), out);
            } else {
                self.line(cx, slot, index - 1, p.max(0.001), out);
                let from = out.len();
                self.line(cx, slot, index, 0.0, out);
                reveal(cx, change.reveal, p, from, out);
            }
        } else {
            self.line(cx, slot, index, 0.0, out);
        }
    }
}

/// Nomor susunan dan gerakan untuk satu baris di satu panel.
fn moment_card(moment: &Moment, index: usize, variant: usize) -> (usize, usize) {
    let (look, motion) = moment
        .card
        .or_else(|| moment.score.cards.get(moment.theme as usize)?.get(index).copied())
        .unwrap_or_default();
    ((look + variant * 7) % forms::LOOKS, (motion + variant) % forms::MOTIONS)
}

/// Potongan `rect` yang berada di dalam layar berukuran `size`.
fn within(rect: Rect, size: (f32, f32)) -> Rect {
    let (x, y) = (rect.x.max(0.0), rect.y.max(0.0));
    Rect::new(
        x,
        y,
        (rect.right().min(size.0) - x).max(0.0),
        (rect.bottom().min(size.1) - y).max(0.0),
    )
}

/// Menggambar satu susunan tanpa hiasan selayar.
fn scene(moment: &Moment, fonts: &mut Fonts, arr: &Arrangement, frame: &mut Frame) {
    let screen = Rect::new(0.0, 0.0, arr.size.0, arr.size.1);
    frame.pane(Pane::plain((0.0, 0.0), screen));
    let index = moment.score.shot_at(moment.t);
    let shot = &moment.score.shots[index];
    let split = arr.layout != FULL && arr.panes.len() > 1;
    let side = arr.layout == SIDE;
    // Panel yang dibagi menyingkir dari pita hiasan di tepi layar.
    let mut panes = arr.panes.clone();
    if split {
        let (top, bottom) = theme(moment.theme).bands(&moment.cx(fonts, whole(arr)));
        for rect in &mut panes {
            let from = if rect.y < top && rect.bottom() > top { top } else { rect.y };
            let low = arr.size.1 - bottom;
            let to = if rect.bottom() > low && rect.y < low { low } else { rect.bottom() };
            (rect.y, rect.h) = (from, to - from);
        }
    }
    for (number, rect) in panes.iter().enumerate() {
        let slot = Slot {
            size: (rect.w, rect.h),
            place: split.then_some(number % 2),
            swap: arr.swap,
            side,
            stacked: false,
            variant: if split { arr.variant * 2 } else { arr.variant },
        };
        let mut items = Vec::new();
        let mut cx = moment.cx(fonts, slot);
        moment.pane(&mut cx, slot, &mut items);
        let own = frame.pane(Pane::plain((rect.x, rect.y), within(*rect, arr.size)));
        items.iter_mut().for_each(|item| item.pane = own);
        if split {
            let view = View {
                index,
                shot,
                age: moment.t - shot.start,
                exit: 0.0,
                seed: hash(moment.score.seed, (index as u64) << 8 | u64::from(moment.theme)),
                look: 0,
                motion: 0,
            };
            crossing(moment, &cx, &view, (arr.layout, &panes), number, own, &mut items);
            // Kata pertama belahan kedua datang menyeberang dari panel pertama.
            let parts = plan(moment.score, index, arr.swap, side);
            let from = panes.get(number ^ 1).or_else(|| panes.get(number.wrapping_sub(1)));
            if let (Part::Words(first @ 1.., _), Some(&before)) = (parts[number % 2], from) {
                let since = view.age - shot.words[first].at + 200.0;
                if (0.0..520.0).contains(&since) {
                    let q = ease::out_expo(since / 520.0);
                    let (dx, dy) = (before.x - rect.x, before.y - rect.y);
                    let free = frame.pane(Pane::plain((rect.x, rect.y), screen));
                    for item in items.iter_mut().filter(|item| item.word == Some(first as u16)) {
                        item.center[0] += dx * (1.0 - q);
                        item.center[1] += dy * (1.0 - q);
                        item.blur = if side {
                            [dx * 0.12 * (1.0 - q), 0.0]
                        } else {
                            [0.0, dy * 0.12 * (1.0 - q)]
                        };
                        item.clip = Clip::None;
                        item.reveal = Clip::None;
                        item.pane = free;
                    }
                }
            }
        }
        frame.items.append(&mut items);
    }
}

/// Lama paling panjang sebuah benda melintasi layar, milidetik.
const CROSSING: f32 = 1_300.0;

/// Benda yang menyeberang: satu jalur di ruang bersama, tiap panel menggambar bagiannya,
/// tepat di atas latar dan di bawah liriknya.
fn crossing(
    moment: &Moment,
    cx: &Cx,
    view: &View,
    (layout, panes): (u32, &[Rect]),
    number: usize,
    pane: u8,
    items: &mut Vec<Item>,
) {
    let (Some(first), Some(second)) = (panes.first(), panes.get(1)) else { return };
    let rect = panes[number];
    let time = view.len().min(CROSSING / 0.6) * 0.6;
    if view.age >= time {
        return;
    }
    // Lajunya tetap dan jalurnya mulai serta berakhir di luar layar.
    let along = view.age / time;
    let along = if view.index.is_multiple_of(2) { along } else { 1.0 - along };
    let radius = rect.w.min(rect.h) * 0.07 * (1.0 + 0.25 * cx.beat.downbeat());
    let margin = radius * 9.0;
    let (a, b) = (first.center(), second.center());
    let lift = 0.39 * view.sign(61);
    let across = |from: f32, to: f32| from - margin + (to - from + 2.0 * margin) * along;
    let at = if layout == SIDE {
        (across(first.x, second.right()), (a.1 + b.1) / 2.0 + rect.h * lift)
    } else {
        ((a.0 + b.0) / 2.0 + rect.w * lift, across(first.y, second.bottom()))
    };
    let mut found = theme(moment.theme).crosser(cx, view, (at.0 - rect.x, at.1 - rect.y), radius);
    for item in &mut found {
        (item.pane, item.roaming) = (pane, true);
    }
    // Sesudah latar baris yang sedang tampil, yaitu benda selebar panel yang terakhir.
    let full = |item: &Item| {
        item.kind == draw::kind::RECT
            && item.pattern == 0
            && item.half[0] >= rect.w * 0.49
            && item.half[1] >= rect.h * 0.49
    };
    let at = items.iter().rposition(full).map_or(0, |i| i + 1);
    items.splice(at..at, found);
}

/// Garis pemisah panel, digambar sekali di layar.
fn seams(moment: &Moment, arr: &Arrangement, frame: &mut Frame) {
    if arr.layout == FULL || arr.panes.len() < 2 {
        return;
    }
    let index = moment.score.shot_at(moment.t);
    let shot = &moment.score.shots[index];
    let view = View {
        index,
        shot,
        age: moment.t - shot.start,
        exit: 0.0,
        seed: hash(moment.score.seed, (index as u64) << 8 | u64::from(moment.theme)),
        look: 0,
        motion: 0,
    };
    let (color, thick, jagged) = theme(moment.theme).seam(&view);
    let unit = arr.size.0.min(arr.size.1) / 1080.0;
    let thick = thick * unit;
    for rect in arr.panes.iter().skip(1) {
        let line = if arr.layout == SIDE {
            Rect::new(rect.x - thick / 2.0, 0.0, thick, arr.size.1)
        } else {
            Rect::new(0.0, rect.y - thick / 2.0, arr.size.0, thick)
        };
        frame.items.push(Item::rect(line, color));
        if jagged {
            // Gigi zigzag di sepanjang garisnya.
            let (long, angle) = if arr.layout == SIDE {
                (arr.size.1, std::f32::consts::FRAC_PI_2)
            } else {
                (arr.size.0, 0.0)
            };
            let (x, y) = line.center();
            let band = Rect::new(x - long / 2.0, y - thick * 1.6, long, thick * 3.2);
            frame
                .items
                .push(Item::wave(band, thick * 4.0, thick * 0.9, 0.0, true, color).rotate(angle));
        }
    }
}

fn prepared<'a>(score: &'a Score, theme: u32, size: (f32, f32), t: f32) -> Option<Moment<'a>> {
    let t = if t.is_finite() { t.clamp(0.0, score.duration.max(1.0)) } else { 0.0 };
    (!score.shots.is_empty() && size.0 >= 16.0 && size.1 >= 16.0).then_some(Moment {
        score,
        theme,
        t,
        card: None,
    })
}

/// Hiasan selayar dan efek bingkai.
fn finish(moment: &Moment, fonts: &mut Fonts, arr: &Arrangement, frame: &mut Frame) {
    let theme = theme(moment.theme);
    let index = moment.score.shot_at(moment.t);
    let mut cx = moment.cx(fonts, whole(arr));
    let shot = &moment.score.shots[index];
    let view = View {
        index,
        shot,
        age: moment.t - shot.start,
        exit: 0.0,
        seed: hash(moment.score.seed, (index as u64) << 8 | u64::from(moment.theme)),
        look: 0,
        motion: 0,
    };
    let from = frame.items.len();
    theme.overlay(&mut cx, &view, &mut frame.items);
    frame.items[from..].iter_mut().for_each(|item| item.pane = 0);
    frame.post = theme.post(&cx, &view);
    frame.post.grain_frame = (moment.t / 42.0).floor() % 997.0;
}

/// Satu bingkai untuk satu susunan.
pub fn compose_layout(
    score: &Score,
    fonts: &mut Fonts,
    theme_index: u32,
    arr: &Arrangement,
    t: f32,
) -> Frame {
    let mut frame = Frame::default();
    let Some(moment) = prepared(score, theme_index, arr.size, t) else { return frame };
    scene(&moment, fonts, arr, &mut frame);
    seams(&moment, arr, &mut frame);
    finish(&moment, fonts, arr, &mut frame);
    frame
}

/// Seperti `compose_layout`, dengan susunan dan gerakan yang ditentukan.
#[cfg(debug_assertions)]
pub fn compose_card(
    score: &Score,
    fonts: &mut Fonts,
    theme_index: u32,
    arr: &Arrangement,
    t: f32,
    card: (usize, usize),
) -> Frame {
    let mut frame = Frame::default();
    let Some(moment) = prepared(score, theme_index, arr.size, t) else { return frame };
    let moment = Moment { card: Some(card), ..moment };
    scene(&moment, fonts, arr, &mut frame);
    seams(&moment, arr, &mut frame);
    finish(&moment, fonts, arr, &mut frame);
    frame
}

/// Satu layar penuh.
#[cfg(test)]
pub fn compose(
    score: &Score,
    fonts: &mut Fonts,
    theme_index: u32,
    size: (f32, f32),
    t: f32,
) -> Frame {
    compose_layout(score, fonts, theme_index, &Arrangement::own(size, FULL, 0), t)
}

/// Lama peralihan tata letak, milidetik jam dinding.
pub const CHANGE: f32 = 900.0;

/// Bingkai di tengah peralihan tata letak; `q` 0 sampai 1. Posisi lagunya tidak terpengaruh.
pub fn compose_change(
    score: &Score,
    fonts: &mut Fonts,
    theme_index: u32,
    (old, new): (&Arrangement, &Arrangement),
    q: f32,
    t: f32,
) -> Frame {
    let Some(moment) = prepared(score, theme_index, new.size, t) else { return Frame::default() };
    let index = score.shot_at(moment.t);
    let shot = &score.shots[index];
    let view = View {
        index,
        shot,
        age: moment.t - shot.start,
        exit: 0.0,
        seed: hash(score.seed, (index as u64) << 8 | u64::from(theme_index)),
        look: 0,
        motion: 0,
    };
    let (color, _, _) = theme(theme_index).seam(&view);
    // Kedua susunan digambar utuh, lalu tema yang menentukan cara peralihannya.
    let mut draw = |arr: &Arrangement| {
        let mut frame = Frame::default();
        scene(&moment, fonts, arr, &mut frame);
        seams(&moment, arr, &mut frame);
        frame
    };
    let (before, after) = (draw(old), draw(new));
    let mut frame = change::mix(theme_index, (old, new), (&before, &after), q, color);
    let whip = frame.post.whip;
    finish(&moment, fonts, new, &mut frame);
    if whip != [0.0; 2] {
        frame.post.whip = whip;
    }
    frame
}

// ---- Bantuan yang dipakai semua tema ----

/// Kata-kata sebuah baris dibentuk dengan fon menurut nomornya.
pub fn tokens(cx: &mut Cx, view: &View, style: impl Fn(usize) -> (Face, bool)) -> Vec<Token> {
    view.shot
        .words
        .iter()
        .enumerate()
        .map(|(i, word)| {
            let (face, upper) = style(i);
            let text = if upper { word.text.to_uppercase() } else { word.text.clone() };
            Token { word: cx.fonts.word(face, &text), glued: word.glued }
        })
        .collect()
}

/// Nomor kata terpanjang; itu yang ditonjolkan.
pub fn hero(view: &View) -> usize {
    let size = |i: &usize| view.shot.words[*i].text.chars().count();
    (0..view.shot.words.len()).rev().max_by_key(size).unwrap_or(0)
}

pub fn set(
    cx: &mut Cx,
    view: &View,
    area: Rect,
    options: Fit,
    style: impl Fn(usize) -> (Face, bool),
) -> Vec<Placed> {
    layout::fit(&tokens(cx, view, style), area, options)
}

pub fn label(
    cx: &mut Cx,
    out: &mut Vec<Item>,
    label: Label,
    at: (f32, f32),
    anchor: f32,
    limit: f32,
) -> f32 {
    label.draw(out, cx.fonts, at, anchor, limit)
}

/// Menskalakan semua yang ditambahkan sejak `from`, berpusat di tengah layar.
pub fn camera(cx: &Cx, out: &mut [Item], from: usize, scale: f32, angle: f32, shift: (f32, f32)) {
    let t = Affine::around((cx.w / 2.0, cx.h / 2.0), angle, scale, scale).shifted(shift.0, shift.1);
    draw::transform_from(out, from, &t);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::Line;

    pub const SIZES: [(f32, f32); 2] = [(1920.0, 1080.0), (1080.0, 1920.0)];

    fn score(uri: &str, texts: &[&str]) -> Score {
        let lines: Vec<Line> = texts
            .iter()
            .enumerate()
            .map(|(i, text)| Line {
                at: 2_000 + i as u64 * 6_000,
                text: (*text).into(),
                words: Vec::new(),
            })
            .collect();
        Score::new(uri, 8_000 + texts.len() as u64 * 6_000, &lines)
    }

    /// Setiap kata harus utuh di dalam layar pada saat barisnya sudah tenang.
    fn check(fonts: &mut Fonts, score: &Score, theme: u32, size: (f32, f32)) {
        for (i, shot) in score.shots.iter().enumerate() {
            let settled = shot.start + (shot.end - shot.start) * 0.9;
            let frame = compose(score, fonts, theme, size, settled);
            for (w, word) in shot.words.iter().enumerate() {
                let own: Vec<&Item> =
                    frame.items.iter().filter(|item| item.word == Some(w as u16)).collect();
                assert!(!own.is_empty(), "tema {theme} baris {i} kata {w} {} hilang", word.text);
                for item in &own {
                    let ink = layout::ink(item);
                    let slack = size.0.min(size.1) * 0.004;
                    assert!(
                        ink.x >= -slack
                            && ink.y >= -slack
                            && ink.right() <= size.0 + slack
                            && ink.bottom() <= size.1 + slack
                            && item.color[3] > 0.85,
                        "tema {theme} baris {i} kata {w} {} {size:?}: {ink:?}",
                        word.text
                    );
                }
            }
        }
    }

    #[test]
    fn semua_kata_utuh_di_layar() {
        let mut fonts = Fonts::new();
        let long = "lampu kota menyala pelan di ujung jalan ".repeat(7);
        let texts = [
            "Oh",
            "Aku pulang",
            "Kita berdansa di bawah hujan",
            "Berkepanjanganlah",
            long.trim(),
            "Kita berdansa di bawah hujan",
            "Aku pulang",
            "I i i i",
            "WWWWWWWW MMMMMMMMMMMMMMMMMMMMMMMMMMMMM",
            "selamat tinggal malam yang panjang sekali",
        ];
        for theme in 0..THEMES as u32 {
            for size in SIZES {
                // Dua benih, supaya lebih banyak susunan yang terperiksa.
                for uri in ["spotify:track:a", "spotify:track:b", "spotify:track:c"] {
                    check(&mut fonts, &score(uri, &texts), theme, size);
                }
            }
        }
    }

    #[test]
    fn lirik_jepang_dan_tanpa_lirik() {
        let mut fonts = Fonts::new();
        let japanese = score("j", &["夜の街を歩いていく君と二人で", "また明日"]);
        let empty = Score::new("k", 60_000, &[]);
        for theme in 0..THEMES as u32 {
            for size in SIZES {
                // Saat uji tidak ada fon sistem; tata letaknya tetap diperiksa.
                check(&mut fonts, &empty, theme, size);
                let t = japanese.shots[1].end - 100.0;
                compose(&japanese, &mut fonts, theme, size, t);
            }
        }
    }

    #[test]
    fn bingkai_sama_untuk_posisi_sama_dan_berbeda_antar_lagu() {
        let mut fonts = Fonts::new();
        let texts = ["satu dua tiga empat", "lima enam tujuh", "delapan sembilan"];
        for theme in 0..THEMES as u32 {
            let size = SIZES[0];
            let mut songs = Vec::new();
            for uri in ["spotify:track:1", "spotify:track:2", "spotify:track:3"] {
                let score = score(uri, &texts);
                let times = [2_100.0, 5_000.0, 8_100.0, 11_000.0, 15_000.0];
                let frames: Vec<Frame> =
                    times.iter().map(|t| compose(&score, &mut fonts, theme, size, *t)).collect();
                // Diulang dengan urutan terbalik, seperti habis melompat.
                for (t, frame) in times.iter().zip(&frames).rev() {
                    let again = compose(&score, &mut Fonts::new(), theme, size, *t);
                    assert_eq!(&again, frame, "tema {theme} {t}");
                }
                songs.push(frames);
            }
            assert!(songs[0] != songs[1] && songs[1] != songs[2] && songs[0] != songs[2]);
        }
    }

    #[test]
    fn ukuran_aneh_dan_posisi_di_luar_lagu() {
        let mut fonts = Fonts::new();
        let score = score("a", &["halo"]);
        for theme in 0..THEMES as u32 {
            for size in [(100.0, 100.0), (3840.0, 600.0), (300.0, 2000.0), (0.0, 0.0)] {
                for t in [-5.0, 0.0, 1e12, f32::NAN] {
                    let frame = compose(&score, &mut fonts, theme, size, t);
                    for item in &frame.items {
                        assert!(
                            item.center.iter().chain(&item.half).all(|v| v.is_finite()),
                            "{theme} {size:?} {t}"
                        );
                    }
                }
            }
        }
    }

    /// Kotak kata di layar harus utuh di dalam panel yang menampilkannya.
    fn check_layout(fonts: &mut Fonts, score: &Score, theme: u32, arr: &Arrangement, what: &str) {
        for (i, shot) in score.shots.iter().enumerate() {
            let settled = shot.start + (shot.end - shot.start) * 0.9;
            let frame = compose_layout(score, fonts, theme, arr, settled);
            for (w, word) in shot.words.iter().enumerate() {
                let own: Vec<&Item> =
                    frame.items.iter().filter(|item| item.word == Some(w as u16)).collect();
                let visible = own.iter().any(|item| item.color[3] > 0.85);
                assert!(visible, "{what} tema {theme} baris {i} kata {w} {} hilang", word.text);
                for item in own {
                    let pane = frame.panes[usize::from(item.pane)];
                    let mut ink = layout::ink(item);
                    ink.x += pane.offset.0;
                    ink.y += pane.offset.1;
                    // Panel di layar lain tidak digambar di layar ini.
                    if pane.clip.w <= 0.0 || pane.clip.h <= 0.0 {
                        continue;
                    }
                    let c = pane.clip;
                    let slack = c.w.min(c.h) * 0.006;
                    assert!(
                        ink.x >= c.x - slack
                            && ink.y >= c.y - slack
                            && ink.right() <= c.right() + slack
                            && ink.bottom() <= c.bottom() + slack,
                        "{what} tema {theme} baris {i} kata {w} {}: {ink:?} {c:?}",
                        word.text
                    );
                }
            }
        }
    }

    const TEXTS: [&str; 10] = [
        "Oh",
        "Aku pulang",
        "Kita berdansa di bawah hujan",
        "Berkepanjanganlah",
        "lampu kota menyala pelan di ujung jalan lampu kota menyala pelan di ujung jalan lampu kota menyala pelan di ujung jalan lampu kota menyala pelan di ujung jalan lampu kota menyala pelan di ujung jalan lampu kota menyala pelan di ujung jalan lampu kota menyala pelan di ujung jalan empat lima enam tujuh",
        "Kita berdansa di bawah hujan",
        "Aku pulang",
        "مرحبا بكم في المدينة",
        "夜の街を歩いていく君と二人で",
        "selamat tinggal malam yang panjang sekali",
    ];

    #[test]
    fn hanya_panel_lebar_dan_pendek_yang_disusun_ulang() {
        let score = score("a", &["satu dua tiga"]);
        let moment = prepared(&score, 0, (1920.0, 1080.0), 0.0).unwrap();
        let mut fonts = Fonts::new();
        let mut wide = |size: (f32, f32), layout: u32| {
            let arr = Arrangement::own(size, layout, 0);
            let pane = arr.panes[0];
            moment.cx(&mut fonts, Slot { size: (pane.w, pane.h), ..whole(&arr) }).wide()
        };
        assert!(wide((1920.0, 1080.0), STACKED));
        // Satu layar, berdampingan, layar 21:9, dan story tetap seperti semula.
        for (size, layout) in [
            ((1920.0, 1080.0), FULL),
            ((1920.0, 1080.0), SIDE),
            ((2560.0, 1080.0), FULL),
            ((1080.0, 1920.0), STACKED),
        ] {
            assert!(!wide(size, layout), "{size:?} {layout}");
        }
    }

    #[test]
    fn semua_tata_letak_utuh_di_panelnya() {
        let mut fonts = Fonts::new();
        // Tanpa fon aksaranya di sistem, tidak ada yang bisa digambar.
        let texts: Vec<&str> = TEXTS.into_iter().filter(|text| fonts.can_write(text)).collect();
        let sizes = [(1920.0, 1080.0), (1080.0, 1920.0), (1366.0, 768.0), (3440.0, 1440.0)];
        for theme in 0..THEMES as u32 {
            for size in sizes {
                for layout in 0..LAYOUTS {
                    for (uri, monitor) in [("spotify:track:a", 0), ("spotify:track:b", 1)] {
                        let arr = Arrangement::own(size, layout, monitor);
                        let what = format!("{size:?} tata {layout}");
                        check_layout(&mut fonts, &score(uri, &texts), theme, &arr, &what);
                    }
                }
            }
            // Dua layar berbeda ukuran, berjajar dan bertumpuk.
            let side = [(0, 0, 1920, 1080), (1920, 0, 1366, 768)];
            let stack = [(0, 0, 1920, 1080), (0, 1080, 1366, 768)];
            let canvases = [(1920.0, 1080.0), (1366.0, 768.0)];
            for (screens, layout) in [(side, SIDE), (stack, STACKED), (side, STACKED)] {
                for own in 0..2 {
                    let arr = Arrangement::arrange(&screens, &canvases, own, layout);
                    check_layout(&mut fonts, &score("c", &texts), theme, &arr, "dua layar");
                }
            }
        }
    }

    /// Isi satu titik: warna pejal terakhir di `items`, kalau ada.
    fn painted(items: &[Item], (x, y): (f32, f32)) -> Option<Color> {
        let inside = |clip: Clip| match clip {
            Clip::None => true,
            Clip::Rect(r) => x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom(),
            Clip::Circle(a, b, r) => (x - a).hypot(y - b) < r,
            Clip::OutsideCircle(a, b, r) => (x - a).hypot(y - b) >= r,
            Clip::Half(a, b, d) => x * a + y * b < d,
            _ => false,
        };
        items
            .iter()
            .rfind(|item| {
                let [ax, ay, bx, by] = item.axes;
                let (dx, dy) = (x - item.center[0], y - item.center[1]);
                let area = (ax * by - ay * bx).abs().max(1e-6);
                let u = ((dx * by - dy * bx) / area / item.half[0].max(0.01)).abs();
                let v = ((ax * dy - ay * dx) / area / item.half[1].max(0.01)).abs();
                let within = match item.kind {
                    draw::kind::RECT | draw::kind::TORN => u < 1.0 && v < 1.0,
                    draw::kind::ELLIPSE => item.params[0] == 0.0 && u.hypot(v) < 1.0,
                    _ => false,
                };
                within && item.pattern == 0 && item.color[3] > 0.6 && inside(item.clip)
            })
            .map(|item| item.color)
    }

    /// Semua susunan di semua bentuk panel: katanya utuh, tidak bertumpuk, tidak tertutup
    /// hiasan, dan kontras dengan alasnya.
    #[test]
    fn semua_susunan_terbaca() {
        let texts = [
            "Oh",
            "Aku pulang",
            "Kita berdansa di bawah hujan",
            "Berkepanjanganlah malam",
            "selamat tinggal malam yang panjang sekali untuk kita berdua di sini",
            "مرحبا بكم في المدينة",
            "夜の街を歩いていく君と二人で",
            TEXTS[4],
        ];
        let sizes = [(1920.0, 1080.0), (1080.0, 1920.0), (960.0, 1080.0), (1920.0, 540.0)];
        let mut wrong = std::collections::BTreeMap::new();
        std::thread::scope(|scope| {
            let runs: Vec<_> = (0..THEMES as u32)
                .map(|theme| {
                    scope.spawn(move || {
                        let mut fonts = Fonts::new();
                        let texts: Vec<&str> =
                            texts.into_iter().filter(|text| fonts.can_write(text)).collect();
                        let mut found = Vec::new();
                        for uri in ["a", "b", "c"] {
                            let score = score(uri, &texts);
                            for size in sizes {
                                for look in 0..forms::LOOKS {
                                    for (i, shot) in score.shots.iter().enumerate() {
                                        let t = shot.start + (shot.end - shot.start) * 0.9;
                                        let arr = Arrangement::own(size, FULL, 0);
                                        let card = (look, i % forms::MOTIONS);
                                        let frame =
                                            compose_card(&score, &mut fonts, theme, &arr, t, card);
                                        let what = format!("{size:?} baris {i}");
                                        for fault in faults(&frame, shot, size) {
                                            found.push(((theme, look, fault), what.clone()));
                                        }
                                    }
                                }
                            }
                        }
                        found
                    })
                })
                .collect();
            for (key, what) in runs.into_iter().flat_map(|run| run.join().unwrap()) {
                wrong.entry(key).or_insert_with(Vec::new).push(what);
            }
        });
        for ((theme, look, fault), what) in &wrong {
            println!(
                "tema {theme} susunan {look} {fault}: {} kali, {:?}",
                what.len(),
                &what[..what.len().min(3)]
            );
        }
        assert!(wrong.is_empty());
    }

    fn faults(frame: &Frame, shot: &Shot, size: (f32, f32)) -> Vec<&'static str> {
        let mut found = Vec::new();
        let words: Vec<(usize, &Item)> =
            frame.items.iter().enumerate().filter(|(_, item)| item.word.is_some()).collect();
        for w in 0..shot.words.len() as u16 {
            if !words.iter().any(|(_, item)| item.word == Some(w) && item.color[3] > 0.85) {
                found.push("hilang");
            }
        }
        for (at, item) in &words {
            let ink = layout::ink(item);
            let slack = size.0.min(size.1) * 0.004;
            if ink.x < -slack
                || ink.y < -slack
                || ink.right() > size.0 + slack
                || ink.bottom() > size.1 + slack
            {
                found.push("keluar layar");
            }
            let center = (item.center[0], item.center[1]);
            let clipped = match item.clip {
                Clip::Circle(x, y, r) => (center.0 - x).hypot(center.1 - y) >= r,
                Clip::OutsideCircle(x, y, r) => (center.0 - x).hypot(center.1 - y) < r,
                Clip::Half(x, y, d) => center.0 * x + center.1 * y >= d,
                _ => false,
            };
            if clipped {
                continue;
            }
            if painted(&frame.items[at + 1..], center).is_some() {
                found.push("tertutup");
            }
            let under = painted(&frame.items[..*at], center).unwrap_or([0.0, 0.0, 0.0, 1.0]);
            // Huruf bergaris tepi hitam terbaca di atas warna apa pun.
            if item.outline == 0.0 && forms::contrast(item.color, under) < 2.6 {
                found.push("kurang kontras");
            }
        }
        for (i, (_, a)) in words.iter().enumerate() {
            // Diluruskan dulu, supaya kotak huruf yang miring tidak melebar.
            let angle = a.axes[1].atan2(a.axes[0]);
            let upright = |item: &Item| {
                let long = item.axes[0].hypot(item.axes[1]);
                let (sin, cos) = (-angle).sin_cos();
                let [x, y] = item.center;
                let mut item = *item;
                item.center = [x * cos - y * sin, x * sin + y * cos];
                item.axes = [long, 0.0, 0.0, long];
                layout::ink(&item).inset(1.0, 1.0)
            };
            let r = upright(a);
            for (_, b) in &words[i + 1..] {
                let s = upright(b);
                let w = r.right().min(s.right()) - r.x.max(s.x);
                let h = r.bottom().min(s.bottom()) - r.y.max(s.y);
                let least = (r.w * r.h).min(s.w * s.h);
                if a.word != b.word && w > 0.0 && h > 0.0 && w * h > least * 0.3 {
                    found.push("bertumpuk");
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Di tengah gerakannya, tiap variasi tetap tergambar dan berbeda dari variasi lain.
    #[test]
    fn seratus_variasi_tiap_tema_berbeda() {
        let mut fonts = Fonts::new();
        let score = score("a", &["Kita berdansa di bawah hujan"]);
        let shot = &score.shots[1];
        let arr = Arrangement::own(SIZES[0], FULL, 0);
        for theme in 0..THEMES as u32 {
            let mut seen: Vec<Frame> = Vec::new();
            for look in 0..forms::LOOKS {
                for motion in 0..forms::MOTIONS {
                    let t = shot.start + shot.words[2].at + 30.0;
                    let frame = compose_card(&score, &mut fonts, theme, &arr, t, (look, motion));
                    for item in &frame.items {
                        let mut all = item.center.iter().chain(&item.half).chain(&item.axes);
                        assert!(all.all(|v| v.is_finite()), "{theme} {look} {motion}");
                    }
                    assert!(!seen.contains(&frame), "tema {theme}: {look} {motion} kembar");
                    seen.push(frame);
                }
            }
        }
    }

    #[test]
    fn susunan_antar_layar() {
        let screens = [(1920, 0, 1366, 768), (0, 0, 1920, 1080)];
        let canvases = [(1366.0, 768.0), (1920.0, 1080.0)];
        let right = Arrangement::arrange(&screens, &canvases, 0, SIDE);
        let left = Arrangement::arrange(&screens, &canvases, 1, SIDE);
        assert_eq!(left.panes[0], Rect::new(0.0, 0.0, 1920.0, 1080.0));
        assert_eq!(left.panes[1].x, 1920.0);
        assert_eq!(right.panes[1], Rect::new(0.0, 0.0, 1366.0, 768.0));
        assert_eq!(right.panes[0].x, -1920.0);
        // Tidak searah: tiap layar dibagi sendiri, yang kedua bertukar peran.
        let stacked = Arrangement::arrange(&screens, &canvases, 1, STACKED);
        assert!(stacked.swap && stacked.panes.len() == 2 && stacked.panes[1].y == 540.0);
        assert_eq!(Arrangement::arrange(&screens, &canvases, 1, FULL).variant, 1);
    }

    #[test]
    fn belahan_baris_utuh_dan_pendamping_bukan_salinan() {
        let score = score("spotify:track:a", &TEXTS);
        for (i, shot) in score.shots.iter().enumerate() {
            match plan(&score, i, false, false) {
                [Part::Words(0, a), Part::Words(b, c)] => {
                    assert!(a == b && c == shot.words.len() && a > 0 && b < c)
                }
                parts => assert!(parts.contains(&Part::Echo) && parts.contains(&Part::Whole)),
            }
        }
    }

    #[test]
    fn peralihan_tata_letak_berakhir_di_susunan_baru() {
        let mut fonts = Fonts::new();
        let score = score("a", &TEXTS);
        let size = (1920.0, 1080.0);
        for theme in 0..THEMES as u32 {
            for old in 0..LAYOUTS {
                for new in 0..LAYOUTS {
                    let a = Arrangement::own(size, old, 0);
                    let b = Arrangement::own(size, new, 0);
                    for q in [0.0, 0.3, 0.5, 0.99, 1.0] {
                        let frame = compose_change(&score, &mut fonts, theme, (&a, &b), q, 9_000.0);
                        assert!(!frame.items.is_empty());
                        assert!(frame.panes.len() < crate::stage::draw::PANES);
                        assert!(
                            frame.items.iter().all(|i| usize::from(i.pane) < frame.panes.len())
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn baris_kanan_ke_kiri_mulai_dari_panel_kanan() {
        let mut fonts = Fonts::new();
        let score = score("a", &["مرحبا بكم في المدينة الكبيرة جدا الليلة هنا معنا دائما وأبدا"]);
        let shot = &score.shots[score.shots.len() - 1];
        let index = score.shots.len() - 1;
        let size = (1920.0, 1080.0);
        let two = [(0, 0, 1920, 1080), (1920, 0, 1920, 1080)];
        for theme in 0..THEMES as u32 {
            let t = shot.start + (shot.end - shot.start) * 0.9;
            // Satu layar dibelah: kata pertama di kanan.
            let arr = Arrangement::own(size, SIDE, 0);
            let frame = compose_layout(&score, &mut fonts, theme, &arr, t);
            let at = |word: usize| {
                let item = frame.items.iter().find(|i| i.word == Some(word as u16)).unwrap();
                item.center[0] + frame.panes[usize::from(item.pane)].offset.0
            };
            assert!(at(0) > size.0 / 2.0, "tema {theme}: {}", at(0));
            assert!(at(shot.words.len() - 1) < size.0 / 2.0, "tema {theme}");
            // Dua layar: sama, dalam koordinat bersama.
            let parts = plan(&score, index, false, true);
            assert!(matches!(parts, [Part::Words(1.., _), Part::Words(0, _)]));
            let arr = Arrangement::arrange(&two, &[size, size], 1, SIDE);
            let frame = compose_layout(&score, &mut fonts, theme, &arr, t);
            let first = frame.items.iter().find(|i| i.word == Some(0)).unwrap();
            assert!(first.center[0] + frame.panes[usize::from(first.pane)].offset.0 > 0.0);
        }
        // Atas-bawah tidak dibalik.
        assert!(matches!(plan(&score, index, false, false)[0], Part::Words(0, _)));
    }

    #[test]
    fn benda_penyeberang_tidak_berhenti_di_dekat_kata() {
        let mut fonts = Fonts::new();
        let score = score("a", &TEXTS);
        let size = (1920.0, 1080.0);
        let mut seen = 0;
        for theme in 0..THEMES as u32 {
            for layout in [SIDE, STACKED] {
                let arr = Arrangement::own(size, layout, 0);
                for shot in &score.shots {
                    let flying = shot.start + 300.0;
                    let frame = compose_layout(&score, &mut fonts, theme, &arr, flying);
                    seen += frame.items.iter().filter(|i| i.roaming).count();
                    for share in [0.65, 0.9, 0.99] {
                        let t = shot.start + (shot.end - shot.start) * share;
                        let frame = compose_layout(&score, &mut fonts, theme, &arr, t);
                        let placed = |item: &Item| {
                            let offset = frame.panes[usize::from(item.pane)].offset;
                            let mut found = item.bounds();
                            (found.x, found.y) = (found.x + offset.0, found.y + offset.1);
                            found
                        };
                        for moving in frame.items.iter().filter(|i| i.roaming).map(placed) {
                            for word in frame.items.iter().filter(|i| i.word.is_some()) {
                                let w = placed(word).inset(-24.0, -24.0);
                                let apart = moving.right() < w.x
                                    || moving.x > w.right()
                                    || moving.bottom() < w.y
                                    || moving.y > w.bottom();
                                assert!(apart, "tema {theme} tata {layout} {moving:?} {w:?}");
                            }
                        }
                    }
                }
            }
        }
        assert!(seen > 0);
    }

    #[test]
    fn kata_sangat_panjang_tetap_terbaca() {
        let mut fonts = Fonts::new();
        let word = "abcdefghij".repeat(7) + "kl";
        let score = score("a", &[&word, &word]);
        for theme in 0..THEMES as u32 {
            for size in [(1920.0, 1080.0), (607.0, 1080.0)] {
                for layout in 0..LAYOUTS {
                    let arr = Arrangement::own(size, layout, 0);
                    for shot in score.shots.iter().filter(|s| !s.silent) {
                        assert!(shot.words.len() >= 6);
                        let t = shot.start + (shot.end - shot.start) * 0.9;
                        let frame = compose_layout(&score, &mut fonts, theme, &arr, t);
                        let tallest = frame
                            .items
                            .iter()
                            .filter(|i| i.word.is_some())
                            .map(|i| layout::ink(i).h)
                            .fold(0.0, f32::max);
                        assert!(tallest > 19.0, "tema {theme} {size:?} {layout}: {tallest}");
                    }
                }
            }
        }
    }

    /// Geometri layar tiap tema di tengah peralihan: yang membedakan caranya, bukan warnanya.
    #[test]
    fn peralihan_tiap_tema_beda_caranya() {
        let mut fonts = Fonts::new();
        let score = score("a", &TEXTS);
        let size = (1920.0, 1080.0);
        for (old, new) in [(FULL, SIDE), (SIDE, STACKED), (STACKED, FULL)] {
            let (a, b) = (Arrangement::own(size, old, 0), Arrangement::own(size, new, 0));
            let seen: Vec<_> = (0..THEMES as u32)
                .map(|theme| {
                    let frame = compose_change(&score, &mut fonts, theme, (&a, &b), 0.4, 9_000.0);
                    let moved = |p: &Pane| p.offset.0.abs() + p.offset.1.abs() > 1.0;
                    let stretched = frame.panes.iter().any(|p| p.scale != (1.0, 1.0));
                    let masked = frame.panes.iter().any(|p| p.mask != Clip::None);
                    let blurred = frame.post.whip != [0.0; 2];
                    let paper = frame.items.iter().any(|i| i.kind == draw::kind::TORN);
                    let strips = frame.panes.iter().filter(|p| moved(p)).count() > 8;
                    (stretched, masked, blurred, paper, strips)
                })
                .collect();
            for i in 0..seen.len() {
                for j in 0..i {
                    assert_ne!(seen[i], seen[j], "tema {i} dan {j}, {old} ke {new}");
                }
            }
        }
    }

    #[test]
    fn susunan_berurutan_tidak_sama() {
        for seed in 0..50 {
            for i in 1..30 {
                assert_ne!(pick(seed, i, 4), pick(seed, i - 1, 4));
            }
        }
    }
}
