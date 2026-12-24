//! Editorial mode garda depan: halaman majalah yang hidup. Serif raksasa yang mengisi
//! seluruh bidang, huruf terpotong yang lewat di belakang lapisan kertas, asimetri, tirai.
use crate::stage::{
    draw::{Affine, Clip, Color, Item, Post, Rect, alpha, ease, hex},
    engine::{self, Cx, Reveal, Theme, Transition, View},
    layout::{Align, Fit, Ink, Label, Placed, fit, letters},
    score::Section,
    text::Face,
};

const IVORY: Color = hex(0xede6d8);
const WARM: Color = hex(0xf8f4ea);
const BLACK: Color = hex(0x0f0c0b);
const CHARCOAL: Color = hex(0x2b2725);
const BURGUNDY: Color = hex(0x641a29);
const ROSE: Color = hex(0xa8485a);

struct Scheme {
    back: Color,
    ink: Color,
    accent: Color,
}

fn scheme(view: &View) -> Scheme {
    let roll = view.random(1);
    let (back, ink, accent) = match view.shot.section {
        Section::Chorus => (BURGUNDY, WARM, IVORY),
        Section::Opening => (IVORY, BLACK, BURGUNDY),
        Section::Bridge => (BLACK, IVORY, ROSE),
        Section::Outro => (CHARCOAL, IVORY, ROSE),
        Section::Break => (WARM, CHARCOAL, BURGUNDY),
        Section::Verse if roll < 0.6 => (IVORY, BLACK, BURGUNDY),
        Section::Verse if roll < 0.85 => (WARM, CHARCOAL, BURGUNDY),
        Section::Verse => (BLACK, IVORY, ROSE),
    };
    Scheme { back, ink, accent }
}

fn composition(cx: &Cx, view: &View) -> usize {
    let options: &[usize] = match view.shot.section {
        Section::Chorus => &[4, 1, 0, 2],
        Section::Opening => &[3, 1],
        Section::Bridge => &[2, 3],
        Section::Break => &[0],
        Section::Outro => &[0, 3],
        Section::Verse => &[0, 1, 2, 3],
    };
    let found = cx.choose(view.index, options);
    match found {
        1 | 3 if view.shot.words.len() > 16 => 0,
        // Tiga tingkat teks terlalu kecil di panel yang pendek.
        1 if cx.wide() => 2,
        _ => found,
    }
}

/// Kata naik pelan dari balik garis; di refrein datang cepat dari ukuran besar.
fn unveil(out: &mut Vec<Item>, cx: &Cx, view: &View, placed: &Placed, color: Color) {
    let quick = view.chorus();
    let Some(p) = view.word(placed.index, if quick { 260.0 } else { 760.0 }) else {
        return;
    };
    let q = if quick { ease::out_expo(p) } else { ease::out_cubic(p) };
    let ink = placed.ink();
    let pad = placed.size * 0.06;
    let mask = Rect::new(ink.x - pad, ink.y - pad, ink.w + 2.0 * pad, ink.h + 2.0 * pad);
    let nudge = if placed.index % 2 == 1 { cx.beat.accent() * 5.0 * cx.u } else { 0.0 };
    let count = placed.word.glyphs.len().max(1) as f32;
    letters(out, &placed.word, Ink::of(placed, color), Some(placed.index), |k, item| {
        let own = ease::clamp(q * 1.5 - 0.5 * k as f32 / count);
        if own < 0.999 {
            item.center[1] += (1.0 - own) * mask.h;
            item.clip = Clip::Rect(mask);
        }
        item.center[1] -= nudge;
    });
}

fn hairline(out: &mut Vec<Item>, cx: &Cx, x: f32, y: f32, w: f32, color: Color) {
    out.push(Item::rect(Rect::new(x, y, w, (1.6 * cx.u).max(1.0)), color));
}

fn hero_text(view: &View) -> String {
    view.shot.words.get(engine::hero(view)).map_or(String::new(), |w| w.text.clone())
}

/// Huruf raksasa hiasan yang sengaja terpotong tepi; `x` posisi tengahnya.
fn giant(cx: &mut Cx, out: &mut Vec<Item>, text: &str, size: f32, at: (f32, f32), color: Color) {
    let shaped = cx.fonts.word(Face::BodoniItalic, text);
    let ink = Ink {
        x: at.0 - shaped.width * size / 2.0,
        y: at.1 + size * 0.3,
        size,
        color,
        tracking: -0.02,
    };
    letters(out, &shaped, ink, None, |_, _| {});
}

fn initial(view: &View) -> String {
    hero_text(view).chars().take(1).collect()
}

/// Bidang tempat lirik: seluruh halaman di antara kedua pita keterangan.
fn page(cx: &Cx) -> Rect {
    // Ekor huruf miring keluar dari lebar majunya, jadi bingkai tegak butuh tepi lebih lebar.
    let side = if cx.portrait { 0.11 } else { 0.065 };
    Rect::new(cx.w * side, cx.h * 0.13, cx.w * (1.0 - 2.0 * side), cx.h * 0.74)
}

/// Tinggi huruf terbesar; di bingkai tegak lebarnya yang membatasi.
fn tallest(cx: &Cx) -> f32 {
    cx.h.min(cx.w * 1.4) * if cx.wide() { 0.85 } else { 0.55 }
}

pub struct Editorial;

impl Editorial {
    /// 0: kata utama raksasa merayap di belakang selembar kertas, lirik selebar halaman.
    fn echo(&self, cx: &mut Cx, view: &View, scheme: &Scheme, out: &mut Vec<Item>) {
        let side = view.sign(2);
        let drift = (view.age * 0.09 * cx.u) - ease::out_cubic(view.age / 1400.0) * cx.w * 0.12;
        let word = hero_text(view);
        let x = cx.w * 0.5 + side * (cx.w * 0.2 - drift);
        giant(cx, out, &word, cx.h * 0.8, (x, cx.h * 0.5), alpha(scheme.accent, 0.16));
        // Lapisan kertas tipis yang menutup sebagian gema.
        let open = ease::out_expo(view.age / 800.0);
        let layer = cx.w * if cx.portrait { 0.34 } else { 0.24 } * open;
        let left = if side > 0.0 { cx.w - layer } else { 0.0 };
        out.push(Item::rect(Rect::new(left, 0.0, layer, cx.h), alpha(scheme.back, 0.82)));
        out.push(Item::rect(
            Rect::new(if side > 0.0 { left } else { layer }, 0.0, (2.0 * cx.u).max(1.0), cx.h),
            alpha(scheme.accent, 0.6),
        ));
        let hero = engine::hero(view);
        let area = page(cx);
        let options = Fit {
            align: Align::Justify,
            leading: 0.12,
            space: 0.2,
            max: tallest(cx),
            ..Fit::default()
        };
        let placed = engine::set(cx, view, area, options, |i| {
            if i == hero { (Face::BodoniItalic, false) } else { (Face::Bodoni, false) }
        });
        for word in &placed {
            let color = if word.index == hero { scheme.accent } else { scheme.ink };
            unveil(out, cx, view, word, color);
        }
    }

    /// 1: kepala majalah: kata utama di atas bidang warna selebar halaman, sisanya miring
    /// di atas dan bawahnya menurut urutan baca.
    fn masthead(&self, cx: &mut Cx, view: &View, scheme: &Scheme, out: &mut Vec<Item>) {
        let hero = engine::hero(view);
        let count = view.shot.words.len();
        let area = page(cx);
        let tokens = engine::tokens(cx, view, |i| {
            if i == hero { (Face::Bodoni, true) } else { (Face::InstrumentItalic, false) }
        });
        let (before, after) = (hero > 0, hero + 1 < count);
        // Pembagian tinggi halaman untuk teks di atas, kata utama, dan teks di bawah.
        let (top, bottom) = match (before, after) {
            (true, true) => (0.3, 0.3),
            (true, false) => (0.42, 0.0),
            (false, true) => (0.0, 0.42),
            (false, false) => (0.0, 0.0),
        };
        let gap = area.h * 0.045;
        let head = Rect::new(
            area.x,
            area.y + area.h * top + if before { gap } else { 0.0 },
            area.w,
            area.h * (1.0 - top - bottom)
                - if before { gap } else { 0.0 }
                - if after { gap } else { 0.0 },
        );
        let options = Fit { align: Align::Justify, rows: 1, ..Fit::default() };
        let mut big = fit(&tokens[hero..=hero], head, options);
        big.iter_mut().for_each(|p| p.index = hero);
        let ink = big.first().map_or(head, |word| word.ink());
        let pad = area.h * 0.03;
        let open = ease::out_expo(view.age / 500.0);
        out.push(Item::rect(
            Rect::new(0.0, ink.y - pad, cx.w * open, ink.h + 2.0 * pad),
            scheme.accent,
        ));
        let side = |out: &mut Vec<Item>,
                    cx: &Cx,
                    range: std::ops::Range<usize>,
                    zone: Rect,
                    valign: f32| {
            let options = Fit {
                align: Align::Justify,
                leading: 0.1,
                space: 0.2,
                max: tallest(cx) * 0.55,
                valign,
                ..Fit::default()
            };
            let mut placed = fit(&tokens[range.clone()], zone, options);
            placed.iter_mut().for_each(|p| p.index += range.start);
            for word in &placed {
                unveil(out, cx, view, word, scheme.ink);
            }
        };
        if before {
            let zone = Rect::new(area.x, area.y, area.w, (ink.y - pad - gap - area.y).max(1.0));
            side(out, cx, 0..hero, zone, 1.0);
        }
        if after {
            let start = ink.bottom() + pad + gap;
            let zone = Rect::new(area.x, start, area.w, (area.bottom() - start).max(1.0));
            side(out, cx, hero + 1..count, zone, 0.0);
        }
        for word in &big {
            unveil(out, cx, view, word, scheme.back);
        }
    }

    /// 2: dua bidang warna yang bertemu di antara dua baris; warna hurufnya ikut berbalik.
    fn spread(&self, cx: &mut Cx, view: &View, scheme: &Scheme, out: &mut Vec<Item>) {
        let dark = if view.random(5) < 0.5 { BLACK } else { BURGUNDY };
        let light = if view.random(6) < 0.5 { IVORY } else { WARM };
        let hero = engine::hero(view);
        let area = page(cx);
        let options = Fit {
            align: Align::Justify,
            leading: 0.24,
            space: 0.2,
            max: tallest(cx),
            ..Fit::default()
        };
        let placed = engine::set(cx, view, area, options, |i| {
            if i == hero { (Face::BodoniItalic, false) } else { (Face::InstrumentItalic, false) }
        });
        let rows = placed.iter().map(|p| p.row + 1).max().unwrap_or(1);
        let upper = rows.div_ceil(2);
        let above = placed
            .iter()
            .filter(|p| p.row < upper)
            .map(|p| p.ink().bottom())
            .fold(area.y, f32::max);
        let split = placed
            .iter()
            .filter(|p| p.row >= upper)
            .map(|p| p.ink().y)
            .reduce(f32::min)
            .map_or(above + cx.h * 0.07, |below| (above + below) / 2.0);
        let slide = ease::out_expo(view.age / 700.0);
        let from_left = view.sign(4) > 0.0;
        let plane = |y: f32, h: f32, open: f32, color: Color| {
            let w = cx.w * open;
            Item::rect(Rect::new(if from_left { 0.0 } else { cx.w - w }, y, w, h), color)
        };
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), light));
        out.push(plane(0.0, split, slide, dark));
        // Huruf awal raksasa di bidang terang, separuh tersembunyi di balik bidang gelap.
        let letter = initial(view);
        let x = cx.w * if from_left { 0.82 } else { 0.18 };
        giant(cx, out, &letter, cx.h * 0.9, (x, split + cx.h * 0.2), alpha(dark, 0.14));
        for word in &placed {
            let color = match (word.row < upper, word.index == hero) {
                (true, _) => WARM,
                (false, true) => BURGUNDY,
                (false, false) => BLACK,
            };
            unveil(out, cx, view, word, color);
        }
        let beat = 1.0 + 0.3 * cx.beat.downbeat();
        hairline(out, cx, area.x, split, area.w * 0.2 * slide * beat, scheme.accent);
    }

    /// 3: kata bergantian tegak besar dan miring, menurun seperti tangga.
    fn stairs(&self, cx: &mut Cx, view: &View, scheme: &Scheme, out: &mut Vec<Item>) {
        let hero = engine::hero(view);
        let letter = initial(view);
        let rise = ease::out_cubic(view.age / 1400.0);
        let at = (cx.w * 0.84, cx.h * (0.72 - 0.12 * rise));
        giant(cx, out, &letter, cx.h * 1.1, at, alpha(scheme.accent, 0.15));
        let area = page(cx);
        let indent = area.w * 0.06;
        let narrow = Rect::new(area.x, area.y, area.w - indent * 3.0, area.h);
        let options = Fit {
            align: Align::Justify,
            leading: 0.12,
            space: 0.2,
            max: tallest(cx),
            ..Fit::default()
        };
        let style = |i: usize| match i % 4 {
            1 => (Face::InstrumentItalic, false),
            3 => (Face::Instrument, false),
            _ => (Face::Bodoni, true),
        };
        let count = view.shot.words.len();
        let placed = if cx.portrait && count <= 7 {
            // Bingkai tegak: satu kata per baris, supaya hurufnya sebesar mungkin.
            // Kata panjang tidak dikapitalkan, supaya tidak mengecil.
            let tokens = engine::tokens(cx, view, |i| {
                let (face, upper) = style(i);
                (face, upper && view.shot.words[i].text.chars().count() <= 7)
            });
            let band = area.h / count.max(3) as f32;
            let top = area.y + (area.h - band * count as f32) / 2.0;
            let width = area.w - indent * 3.0;
            let mut found = Vec::new();
            for i in 0..count {
                let zone = Rect::new(area.x, top + band * i as f32, width, band * 0.88);
                for mut word in fit(&tokens[i..=i], zone, Fit { rows: 1, ..Fit::default() }) {
                    (word.index, word.row) = (i, i);
                    found.push(word);
                }
            }
            found
        } else {
            engine::set(cx, view, narrow, options, style)
        };
        // Baris diratakan penuh satu per satu lalu digeser bertangga.
        let rows = placed.iter().map(|p| p.row + 1).max().unwrap_or(1);
        for word in &placed {
            let mut moved = word.clone();
            let step = if rows < 2 { 1.5 } else { 3.0 * word.row as f32 / (rows - 1) as f32 };
            moved.x += indent * step;
            let color = if word.index == hero { scheme.accent } else { scheme.ink };
            unveil(out, cx, view, &moved, color);
        }
        if let Some(last) = placed.last() {
            let q = ease::in_out(view.age / 1000.0);
            let y = (last.line.bottom() + 28.0 * cx.u).min(cx.h * 0.9);
            hairline(out, cx, area.x, y, area.w * 0.7 * q, scheme.ink);
        }
    }

    /// 4: refrein: serif miring raksasa meledak masuk, bidang hitam naik mengikuti ketukan.
    fn campaign(&self, cx: &mut Cx, view: &View, scheme: &Scheme, out: &mut Vec<Item>) {
        let letter = initial(view);
        let zoom = 1.0 + 0.2 * ease::clamp(view.age / view.len()) + 0.04 * cx.beat.downbeat();
        let at = (cx.w * (0.5 + 0.22 * view.sign(6)), cx.h * 0.52);
        giant(cx, out, &letter, cx.h * 1.15 * zoom, at, alpha(BLACK, 0.34));
        let rise = ease::out_expo(view.age / 500.0) * (0.09 + 0.03 * cx.beat.downbeat());
        out.push(Item::rect(Rect::new(0.0, cx.h * (1.0 - rise), cx.w, cx.h * rise), BLACK));
        let area = page(cx);
        let options = Fit {
            align: Align::Justify,
            leading: 0.08,
            space: 0.18,
            max: tallest(cx),
            ..Fit::default()
        };
        let placed = engine::set(cx, view, area, options, |i| {
            if i % 3 == 1 { (Face::Bodoni, true) } else { (Face::BodoniItalic, false) }
        });
        for word in &placed {
            let Some(p) = view.word(word.index, 300.0) else { continue };
            let q = ease::out_expo(p);
            let pivot = word.ink().center();
            let from = out.len();
            letters(out, &word.word, Ink::of(word, scheme.ink), Some(word.index), |_, _| {});
            if q < 0.999 {
                let big = 1.0 + 1.2 * (1.0 - q);
                crate::stage::draw::transform_from(
                    out,
                    from,
                    &Affine::around(pivot, 0.0, big, big),
                );
                for item in out.iter_mut().skip(from) {
                    item.soft = 14.0 * cx.u * (1.0 - q);
                }
            }
        }
        let weight = ease::out_expo(view.age / 600.0);
        hairline(out, cx, area.x, area.y - 20.0 * cx.u, area.w * weight, IVORY);
        hairline(
            out,
            cx,
            area.right() - area.w * weight,
            area.bottom() + 20.0 * cx.u,
            area.w * weight,
            IVORY,
        );
    }
}

impl Theme for Editorial {
    fn transition(&self, cx: &Cx, view: &View) -> Transition {
        let (ms, reveal) = if view.chorus() {
            (420.0, Reveal::Wipe(3, BLACK, 0.018))
        } else {
            let side = engine::pick(cx.seed ^ 13, view.index, 4) as u8;
            let color = if scheme(view).back == BURGUNDY { IVORY } else { BURGUNDY };
            (760.0, Reveal::Wipe(side, color, 0.012))
        };
        Transition { ms, reveal, old_on_top: false }
    }

    fn partner(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let lead = scheme(view);
        let dark = lead.back == IVORY || lead.back == WARM;
        let (back, ink) = match (dark, view.random(8) < 0.5) {
            (true, true) => (BURGUNDY, IVORY),
            (true, false) => (BLACK, IVORY),
            (false, _) => (IVORY, BURGUNDY),
        };
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), back));
        let short = cx.w.min(cx.h);
        let p = ease::clamp(view.age / view.len());
        let open = ease::out_expo(view.age / 800.0);
        let side = view.sign(81);
        let kind =
            if view.shot.silent { 2 * (view.index % 2) } else { cx.choose(view.index, &[0, 1, 2]) };
        match kind {
            // Huruf awal miring raksasa yang hanyut, terpotong tepi.
            0 => {
                // Panel yang lebar memuat seluruh katanya, bukan satu huruf di tengah.
                let wide = cx.wide() && !view.shot.silent;
                let letter = match view.shot.silent {
                    true => "&".into(),
                    false if wide => hero_text(view),
                    false => initial(view),
                };
                let most = if wide {
                    let width = cx.fonts.word(Face::BodoniItalic, &letter).width;
                    (short * 1.25).min(cx.w * 0.78 / width.max(0.01))
                } else {
                    short * 1.7
                };
                let size = most * (1.0 + 0.08 * p + 0.02 * cx.beat.downbeat());
                let at = (
                    cx.w * (0.5 + side * (0.14 - 0.1 * p) * if wide { 0.25 } else { 1.0 }),
                    cx.h * (0.52 + 0.3 * (1.0 - open)),
                );
                giant(cx, out, &letter, size, at, alpha(ink, 0.92));
                let x = cx.w * (0.5 - side * if wide { 0.46 } else { 0.34 });
                out.push(Item::rect(
                    Rect::new(x, 0.0, (2.0 * cx.u).max(1.0), cx.h * open),
                    alpha(ink, 0.6),
                ));
            }
            // Kolom kata utama: diulang menurun, berselang tegak dan miring.
            1 => {
                let text = hero_text(view);
                let rows = if cx.w > cx.h * 1.6 {
                    3
                } else if cx.portrait {
                    7
                } else {
                    5
                };
                let band = cx.h / rows as f32;
                for row in 0..rows {
                    let face = if row % 2 == 0 { Face::BodoniItalic } else { Face::Bodoni };
                    let shaped = cx.fonts.word(face, &text);
                    let size = band * 0.96;
                    let run = shaped.width * size + size * 0.45;
                    let direction = if row % 2 == 0 { 1.0 } else { -1.0 };
                    let travel = view.age * 0.045 * cx.u * direction;
                    let shift = (travel
                        + run * crate::stage::draw::random(view.seed, row as u64 + 90))
                    .rem_euclid(run);
                    let strong = row as i64 == cx.beat.bar.rem_euclid(rows as i64);
                    let color = alpha(ink, if strong { 1.0 } else { 0.22 });
                    let mut x = shift - run;
                    while x < cx.w {
                        let inked = Ink {
                            x,
                            y: band * row as f32 + band * 0.76,
                            size,
                            color,
                            tracking: -0.01,
                        };
                        letters(out, &shaped, inked, None, |_, _| {});
                        x += run;
                    }
                    hairline(out, cx, 0.0, band * row as f32, cx.w * open, alpha(ink, 0.35));
                }
            }
            // Bilah-bilah kertas tegak yang turun bergantian, dengan nomor halaman raksasa.
            _ => {
                let count = if cx.w > cx.h * 1.6 { 9 } else { 5 };
                let w = cx.w / count as f32;
                for i in (1..count).step_by(2) {
                    let lag = ease::out_expo((view.age - i as f32 * 70.0) / 800.0);
                    let reach = 0.3 + 0.7 * view.random(i as u64 + 40);
                    let h = cx.h * reach * lag * (1.0 + 0.04 * cx.beat.downbeat());
                    let y = if i % 4 == 1 { 0.0 } else { cx.h - h };
                    out.push(Item::rect(Rect::new(w * i as f32, y, w, h), alpha(ink, 0.16)));
                }
                let number = format!("{:02}", view.index + 1);
                let shaped = cx.fonts.word(Face::BodoniItalic, &number);
                let size =
                    (cx.h * if cx.wide() { 1.05 } else { 0.6 }).min(cx.w * 0.5 / shaped.width);
                let inked = Ink {
                    x: cx.w / 2.0 - shaped.width * size / 2.0,
                    y: cx.h / 2.0 + size * 0.34,
                    size,
                    color: ink,
                    tracking: 0.0,
                };
                letters(out, &shaped, inked, None, |_, item| item.color[3] *= open);
            }
        }
    }

    fn crosser(&self, _: &Cx, view: &View, at: (f32, f32), radius: f32) -> Vec<Item> {
        let lead = scheme(view);
        let color = if lead.back == BURGUNDY { IVORY } else { ROSE };
        vec![Item::circle(at.0, at.1, radius * 0.7, color)]
    }

    fn seam(&self, view: &View) -> (Color, f32, bool) {
        (if view.chorus() { IVORY } else { BURGUNDY }, 7.0, false)
    }

    fn draw(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let scheme = scheme(view);
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), scheme.back));
        let from = out.len();
        match composition(cx, view) {
            0 => self.echo(cx, view, &scheme, out),
            1 => self.masthead(cx, view, &scheme, out),
            2 => self.spread(cx, view, &scheme, out),
            3 => self.stairs(cx, view, &scheme, out),
            _ => self.campaign(cx, view, &scheme, out),
        }
        if view.exit > 0.0 {
            let lift = -ease::in_cubic(view.exit) * cx.h * 0.05;
            crate::stage::draw::transform_from(out, from, &Affine::moved(0.0, lift));
        }
    }

    fn bands(&self, cx: &Cx) -> (f32, f32) {
        (cx.w.min(cx.h) * 0.075, 0.0)
    }

    fn overlay(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let scheme = scheme(view);
        let margin = cx.w.min(cx.h) * 0.05;
        // Pita tipis di atas supaya nomornya terbaca di atas bidang warna.
        let strip = margin * 1.5;
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, strip), scheme.back));
        let size = 23.0 * cx.u * if cx.portrait { 1.15 } else { 1.0 };
        let number = format!("N° {:02}", view.index + 1);
        let caps =
            |text| Label { face: Face::Manrope, size, color: scheme.ink, tracking: 0.22, text };
        let top = strip * 0.64;
        engine::label(cx, out, caps(&number), (margin, top), 0.0, cx.w * 0.2);
    }

    fn post(&self, _: &Cx, view: &View) -> Post {
        Post {
            grain: 0.045,
            paper: if view.chorus() { 0.0 } else { 0.07 },
            vignette: 0.12,
            ..Post::default()
        }
    }
}
