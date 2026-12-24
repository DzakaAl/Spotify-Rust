//! Memphis dan pop grafis: poster yang riang. Stiker huruf bergaris tepi, sobekan kertas,
//! pola titik, garis keriting, ledakan bintang, pantulan dan gencetan.
use crate::stage::{
    draw::{Affine, Color, Item, Post, Rect, alpha, ease, hex, kind, pattern, random, signed},
    engine::{self, Cx, Reveal, Theme, Transition, View},
    forms::{self, Dress, Look, Stage},
    layout::{Align, Fit, Ink, Placed, letters},
    score::Section,
    text::Face,
};

const YELLOW: Color = hex(0xffc529);
const RED: Color = hex(0xea3a2c);
const BLUE: Color = hex(0x2350d0);
const CREAM: Color = hex(0xf7eeda);
const BLACK: Color = hex(0x17130f);
const WHITE: Color = hex(0xffffff);

fn back(cx: &Cx, view: &View) -> Color {
    let options: &[Color] = match view.shot.section {
        Section::Chorus => &[RED, BLUE, YELLOW],
        Section::Opening | Section::Break | Section::Outro => &[CREAM],
        Section::Bridge => &[BLUE],
        Section::Verse => &[CREAM, YELLOW, BLUE, CREAM, RED],
    };
    options[engine::pick(cx.seed ^ 51, view.index, options.len())]
}

/// Warna yang menonjol di atas latar itu.
fn palette(back: Color) -> [Color; 3] {
    match back {
        YELLOW => [RED, BLUE, WHITE],
        RED => [CREAM, YELLOW, BLUE],
        BLUE => [YELLOW, CREAM, RED],
        _ => [RED, BLUE, YELLOW],
    }
}

/// Susunan 0 sampai 4 digambar sendiri; selebihnya dari `LOOKS`.
fn composition(view: &View) -> usize {
    match view.look {
        1 if view.shot.words.len() > 18 => 5,
        2 if view.shot.words.len() > 18 => 6,
        look => look,
    }
}

const fn look(
    form: forms::Form,
    faces: (Face, Face),
    upper: bool,
    dress: Dress,
    max: f32,
    decor: usize,
) -> Look {
    Look { form, faces, upper, dress, max, track: 0.0, decor }
}

const PIXEL: (Face, Face) = (Face::Bungee, Face::Lilita);
const SOFT: (Face, Face) = (Face::Lilita, Face::Bungee);
const HEAVY: (Face, Face) = (Face::Archivo, Face::Lilita);

/// Nomor susunan pertama yang diambil dari `LOOKS`.
const OWN: usize = 5;

const LOOKS: [Look; forms::LOOKS - OWN] = [
    look(forms::hop, SOFT, true, Dress::Plain, 0.26, 0),
    look(forms::arc, PIXEL, true, Dress::Plain, 0.2, 1),
    look(forms::center, SOFT, false, Dress::Plain, 0.2, 2),
    look(forms::stairs, PIXEL, true, Dress::Plain, 0.27, 3),
    look(forms::rocking, HEAVY, true, Dress::Boxed, 0.23, 0),
    look(forms::grow, SOFT, true, Dress::Plain, 0.5, 4),
    look(forms::zigzag, PIXEL, true, Dress::Boxed, 0.21, 5),
    look(forms::tilt, SOFT, true, Dress::Plain, 0.3, 6),
    look(forms::poles, PIXEL, true, Dress::Plain, 0.25, 7),
    look(forms::grid, SOFT, true, Dress::Plain, 0.2, 8),
    look(forms::edges, PIXEL, true, Dress::Plain, 0.3, 9),
    look(forms::lead, SOFT, true, Dress::Plain, 0.45, 10),
    look(forms::shrink, PIXEL, true, Dress::Plain, 0.42, 11),
    look(forms::ribbon, SOFT, true, Dress::Boxed, 0.3, 1),
    look(forms::pulse, HEAVY, true, Dress::Plain, 0.36, 12),
];

/// Kata seperti stiker: garis tepi hitam dan bayangan keras, dengan pantulan saat datang.
struct Sticker {
    fill: Color,
    angle: f32,
    outline: f32,
    shadow: f32,
    shift: (f32, f32),
}

fn sticker(out: &mut Vec<Item>, cx: &Cx, view: &View, placed: &Placed, style: Sticker) {
    let Some(p) = view.word(placed.index, 520.0) else {
        return;
    };
    let ink = placed.ink();
    let (x, y) = ink.center();
    let foot = (x, ink.bottom());
    let (mut sx, mut sy, mut dy, mut angle) = (1.0, 1.0, 0.0, style.angle);
    let mut dx = 0.0;
    match view.motion {
        // Jatuh lalu gepeng saat mendarat.
        0 => {
            let fall = ease::in_cubic((p / 0.4).min(1.0));
            dy = -(1.0 - fall) * (y + ink.h);
            if p >= 0.4 {
                let squash = 0.34 * (-(p - 0.4) * 9.0).exp() * ((p - 0.4) * 18.0).cos();
                (sx, sy) = (1.0 + squash, 1.0 - squash);
            }
        }
        // Meletup sambil berputar.
        1 => {
            let q = ease::spring(p);
            (sx, sy) = (q, q);
            angle += (1.0 - q) * 0.5;
        }
        // Melar dari gepeng.
        2 => {
            let q = ease::spring(p);
            sx = 0.15 + 0.85 * q;
            sy = 2.2 - 1.2 * q;
        }
        // Berayun dari atas seperti papan gantung.
        3 => {
            let q = ease::spring(p);
            angle += (1.0 - q) * 1.1 * if placed.index.is_multiple_of(2) { 1.0 } else { -1.0 };
            sy = ease::out_back(p * 1.6).max(0.05);
        }
        // Dilempar dari samping sambil berguling.
        _ => {
            let q = ease::out_back(p);
            let way = if placed.index.is_multiple_of(2) { -1.0 } else { 1.0 };
            dx = way * (1.0 - q) * cx.w * 0.7;
            angle += way * (1.0 - q) * 1.6;
        }
    }
    // Ketukan menggencet kata secara bergantian, tidak semuanya sekaligus.
    if (placed.index as i64 - cx.beat.beat).rem_euclid(3) == 0 {
        let hit = cx.beat.hit() * 0.085 * cx.energy;
        sx *= 1.0 + hit * 0.6;
        sy *= 1.0 - hit;
    }
    let pivot = match view.motion {
        0 => foot,
        3 => (x, ink.y),
        _ => (x, y),
    };
    let turn = Affine::around(pivot, angle, sx, sy).shifted(style.shift.0 + dx, dy + style.shift.1);
    let size = placed.size;
    let mut draw = |color: Color, offset: f32, index: Option<usize>| {
        let from = out.len();
        let ink = Ink { x: placed.x + offset, y: placed.y + offset, size, color, tracking: 0.0 };
        letters(out, &placed.word, ink, index, |_, item| {
            item.outline = style.outline;
            item.color2 = BLACK;
        });
        crate::stage::draw::transform_from(out, from, &turn);
    };
    if style.shadow > 0.0 {
        draw(BLACK, style.shadow, None);
    }
    draw(style.fill, 0.0, Some(placed.index));
}

/// Hiasan di pinggir: keriting, zigzag, segitiga, cincin, silang, dan petak titik.
fn confetti(out: &mut Vec<Item>, cx: &Cx, view: &View, colors: [Color; 3]) {
    let spots = [
        (0.07, 0.17),
        (0.93, 0.2),
        (0.05, 0.62),
        (0.95, 0.66),
        (0.24, 0.9),
        (0.74, 0.92),
        (0.5, 0.07),
        (0.82, 0.06),
    ];
    let size = cx.w.min(cx.h) * 0.075;
    for (i, (x, y)) in spots.into_iter().enumerate() {
        let n = i as u64;
        let x = cx.w * (x + signed(view.seed, n + 60) * 0.03);
        let y = cx.h * (y + signed(view.seed, n + 70) * 0.03);
        let pop = ease::spring((view.age - i as f32 * 40.0) / 620.0);
        let wiggle = if (cx.beat.beat + i as i64) % 2 == 0 { 1.0 } else { -1.0 };
        let angle = signed(view.seed, n + 80) * 3.0 + wiggle * 0.25 * cx.beat.hit();
        let color = if i % 4 == 3 { BLACK } else { colors[i % 3] };
        let size = size * pop * (0.75 + random(view.seed, n + 90) * 0.6);
        let from = out.len();
        match (crate::stage::draw::hash(view.seed, n + 50) + n) % 6 {
            0 => out.push(Item::wave(
                Rect::new(x - size * 1.5, y - size * 0.4, size * 3.0, size * 0.8),
                size,
                size * 0.22,
                view.age * 0.004,
                false,
                color,
            )),
            1 => out.push(Item::wave(
                Rect::new(x - size * 1.3, y - size * 0.45, size * 2.6, size * 0.9),
                size * 0.9,
                size * 0.2,
                0.0,
                true,
                color,
            )),
            2 => out.push(
                Item::shape(kind::TRIANGLE, (x, y), (size, size), color)
                    .outlined(size * 0.1, BLACK),
            ),
            3 => out.push(Item::ring(x, y, size * 0.85, size * 0.3, color)),
            4 => {
                for turn in [0.0, std::f32::consts::FRAC_PI_2] {
                    out.push(
                        Item::rect(
                            Rect::new(x - size, y - size * 0.2, size * 2.0, size * 0.4),
                            color,
                        )
                        .rotate(turn),
                    );
                }
            }
            _ => out.push(
                Item::rect(Rect::new(x - size * 1.2, y - size, size * 2.4, size * 2.0), [0.0; 4])
                    .fill(pattern::DOTS, color, size * 0.38, 0.55),
            ),
        }
        crate::stage::draw::transform_from(out, from, &Affine::around((x, y), angle, 1.0, 1.0));
    }
}

fn stage(cx: &Cx) -> Rect {
    if cx.wide() {
        return Rect::new(cx.w * 0.08, cx.h * 0.12, cx.w * 0.84, cx.h * 0.76);
    }
    Rect::new(cx.w * 0.1, cx.h * 0.14, cx.w * 0.8, cx.h * 0.68)
}

fn tilt(view: &View, i: usize, amount: f32) -> f32 {
    signed(view.seed, i as u64 + 200) * amount
}

pub struct Memphis;

impl Memphis {
    /// 0: tumpukan stiker dengan fon dan warna bergantian.
    fn stickers(&self, cx: &mut Cx, view: &View, back: Color, out: &mut Vec<Item>) {
        let colors = palette(back);
        confetti(out, cx, view, colors);
        let options = Fit { leading: 0.2, space: 0.28, max: cx.tall() * 0.27, ..Fit::default() };
        let placed = engine::set(cx, view, stage(cx), options, |i| match i % 3 {
            0 => (Face::Bungee, true),
            1 => (Face::Lilita, true),
            _ => (Face::Archivo, true),
        });
        for word in &placed {
            let style = Sticker {
                fill: colors[word.index % 3],
                angle: tilt(view, word.index, 0.075),
                outline: (word.size * 0.05).min(13.0 * cx.u),
                shadow: word.size * 0.07,
                shift: (0.0, 0.0),
            };
            sticker(out, cx, view, word, style);
        }
    }

    /// 1: tiap baris di sobekan kertas yang ditempel miring.
    fn paper(&self, cx: &mut Cx, view: &View, back: Color, out: &mut Vec<Item>) {
        let colors = palette(back);
        confetti(out, cx, view, colors);
        let options = Fit { leading: 0.5, space: 0.26, max: cx.tall() * 0.18, ..Fit::default() };
        let area = stage(cx).inset(cx.w * 0.02, 0.0);
        let placed = engine::set(cx, view, area, options, |_| (Face::Archivo, true));
        let rows = placed.last().map_or(0, |p| p.row + 1);
        for row in 0..rows {
            let line: Vec<&Placed> = placed.iter().filter(|p| p.row == row).collect();
            let Some(first) = line.first() else { continue };
            // Alasnya datang sedikit sebelum katanya.
            const EARLY: f32 = 170.0;
            let start = view.shot.words[first.index].at;
            if view.age < start - EARLY {
                continue;
            }
            let paper = [CREAM, BLACK, colors[0], colors[1]][(row + view.index) % 4];
            let paper = if paper == back { WHITE } else { paper };
            let text =
                if paper == CREAM || paper == YELLOW || paper == WHITE { BLACK } else { CREAM };
            let pad = first.size * 0.2;
            let r = Rect::new(
                first.line.x - pad * 1.6,
                first.line.y - pad,
                first.line.w + pad * 3.2,
                first.line.h + pad * 2.0,
            );
            let angle = tilt(view, row, 0.035);
            let q = ease::out_back(((view.age - start + EARLY) / view.pace(460.0)).min(1.0));
            let from = if row % 2 == 0 { -1.0 } else { 1.0 };
            let slide =
                Affine::around(r.center(), angle, 1.0, 1.0).shifted(from * (1.0 - q) * cx.w, 0.0);
            let mut shadow =
                Item::torn(r, pad * 0.35, view.random(row as u64) * 90.0, alpha(BLACK, 0.9));
            shadow.center[0] += pad * 0.45;
            shadow.center[1] += pad * 0.45;
            out.push(shadow.transform(&slide));
            out.push(
                Item::torn(r, pad * 0.35, view.random(row as u64) * 90.0, paper).transform(&slide),
            );
            let begin = out.len();
            for word in line {
                let style = Sticker {
                    fill: text,
                    angle: 0.0,
                    outline: 0.0,
                    shadow: 0.0,
                    shift: (0.0, 0.0),
                };
                sticker(out, cx, view, word, style);
            }
            crate::stage::draw::transform_from(out, begin, &slide);
        }
    }

    /// 2: ledakan bintang berputar di belakang kata.
    fn burst(&self, cx: &mut Cx, view: &View, back: Color, out: &mut Vec<Item>) {
        let colors = palette(back);
        let (x, y) = (cx.w / 2.0, cx.h / 2.0);
        let pop = ease::spring(view.age / 700.0);
        let radius = if cx.wide() { cx.w * 0.27 } else { cx.w.min(cx.h) * 0.62 };
        let radius = radius * pop * (1.0 + 0.06 * cx.beat.downbeat());
        let spin = cx.beat.stepped() * 0.09 * view.sign(2);
        out.push(
            Item::star(x + 16.0 * cx.u, y + 16.0 * cx.u, radius, 18.0, 0.72, BLACK).rotate(spin),
        );
        out.push(Item::star(x, y, radius, 18.0, 0.72, colors[0]).rotate(spin));
        out.push(Item::circle(x, y, radius * 0.6, colors[1]).fill(
            pattern::DOTS,
            alpha(colors[2], 0.5),
            34.0 * cx.u,
            0.45,
        ));
        confetti(out, cx, view, colors);
        let options = Fit {
            align: Align::Justify,
            leading: 0.16,
            space: 0.24,
            max: cx.h * if cx.wide() { 0.45 } else { 0.25 },
            ..Fit::default()
        };
        let area = stage(cx).inset(cx.w * 0.05, 0.0);
        let placed = engine::set(cx, view, area, options, |_| (Face::Lilita, true));
        for word in &placed {
            let style = Sticker {
                fill: if word.row % 2 == 0 { WHITE } else { CREAM },
                angle: tilt(view, word.row, 0.05),
                outline: (word.size * 0.065).min(16.0 * cx.u),
                shadow: word.size * 0.09,
                shift: (0.0, 0.0),
            };
            sticker(out, cx, view, word, style);
        }
    }

    /// 3: dinding kata berulang yang berjalan, kartu lirik di depannya.
    fn wall(&self, cx: &mut Cx, view: &View, back: Color, out: &mut Vec<Item>) {
        let colors = palette(back);
        let hero = engine::hero(view);
        let text = view.shot.words.get(hero).map_or(String::new(), |w| w.text.to_uppercase());
        let shaped = cx.fonts.word(Face::Bungee, &text);
        let rows = if cx.portrait { 11 } else { 6 };
        let band = cx.h / rows as f32;
        let size = band * 0.92;
        let run = (shaped.width * size + size * 0.4).max(band);
        for row in 0..rows {
            let direction = if row % 2 == 0 { 1.0 } else { -1.0 };
            let travel = view.age * 0.09 * cx.u + cx.beat.stepped() * 40.0 * cx.u;
            let shift =
                (travel * direction + random(view.seed, row as u64 + 3) * run).rem_euclid(run);
            let solid = (row as i64 + cx.beat.bar).rem_euclid(3) == 0;
            let mut x = shift - run;
            while x < cx.w {
                let ink = Ink {
                    x,
                    y: band * row as f32 + band * 0.86,
                    size,
                    color: if solid { colors[0] } else { back },
                    tracking: 0.0,
                };
                letters(out, &shaped, ink, None, |_, item| {
                    item.outline = 4.0 * cx.u;
                    item.color2 = BLACK;
                });
                x += run;
            }
        }
        let area = stage(cx).inset(cx.w * 0.06, cx.h * 0.08);
        let options = Fit { leading: 0.2, space: 0.26, max: cx.tall() * 0.2, ..Fit::default() };
        let placed = engine::set(cx, view, area, options, |_| (Face::Archivo, true));
        let (Some(first), Some(last)) = (placed.first(), placed.last()) else { return };
        let width = placed.iter().map(|p| p.line.w).fold(0.0, f32::max);
        let pad = 56.0 * cx.u;
        let card = Rect::new(
            cx.w / 2.0 - width / 2.0 - pad,
            first.line.y - pad,
            width + 2.0 * pad,
            last.line.bottom() - first.line.y + 2.0 * pad,
        );
        let pop = ease::out_back(view.age / 440.0);
        let angle = tilt(view, 1, 0.03);
        let turn = Affine::around(card.center(), angle, pop, pop);
        let lift = 22.0 * cx.u;
        out.push(
            Item::rect(Rect::new(card.x + lift, card.y + lift, card.w, card.h), BLACK)
                .transform(&turn),
        );
        out.push(Item::rect(card, CREAM).outlined(8.0 * cx.u, BLACK).transform(&turn));
        out.push(
            Item::rect(Rect::new(card.x, card.y, card.w, pad * 0.45), colors[1]).transform(&turn),
        );
        let from = out.len();
        for word in &placed {
            if view.word(word.index, 200.0).is_some() {
                let style = Sticker {
                    fill: [BLACK, RED, BLUE][word.index % 3],
                    angle: 0.0,
                    outline: 0.0,
                    shadow: 0.0,
                    shift: (0.0, 0.0),
                };
                sticker(out, cx, view, word, style);
            }
        }
        crate::stage::draw::transform_from(
            out,
            from,
            &Affine::around(card.center(), angle, 1.0, 1.0),
        );
    }

    /// 4: bidang warna yang saling dorong, huruf selebar layar.
    fn color_blocks(&self, cx: &mut Cx, view: &View, back: Color, out: &mut Vec<Item>) {
        let colors = palette(back);
        let q = ease::out_back(view.age / 520.0);
        let beat = cx.beat.hit() * 14.0 * cx.u;
        let split = cx.h * (0.62 + 0.04 * view.sign(3));
        let low = Rect::new(0.0, split + (1.0 - q) * cx.h - beat, cx.w, cx.h);
        out.push(Item::rect(low, colors[1]).outlined(9.0 * cx.u, BLACK));
        out.push(Item::rect(low, [0.0; 4]).fill(
            pattern::DOTS,
            alpha(BLACK, 0.35),
            30.0 * cx.u,
            0.42,
        ));
        let side = view.sign(4);
        let wide = cx.w * 0.24;
        let x = if side > 0.0 { cx.w - wide * q + beat } else { -wide + wide * q - beat };
        out.push(
            Item::rect(Rect::new(x, -20.0, wide, split + 20.0), colors[0])
                .outlined(9.0 * cx.u, BLACK),
        );
        out.push(Item::rect(Rect::new(x, -20.0, wide, split + 20.0), [0.0; 4]).fill(
            pattern::STRIPES,
            alpha(BLACK, 0.2),
            44.0 * cx.u,
            0.4,
        ));
        confetti(out, cx, view, colors);
        let options = Fit {
            align: Align::Justify,
            leading: 0.14,
            space: 0.2,
            max: cx.h * if cx.wide() { 0.55 } else { 0.34 },
            ..Fit::default()
        };
        let area = Rect::new(cx.w * 0.09, cx.h * 0.13, cx.w * 0.82, cx.h * 0.68);
        let placed = engine::set(cx, view, area, options, |_| (Face::Bungee, true));
        for word in &placed {
            let style = Sticker {
                fill: if word.row % 2 == 0 { WHITE } else { YELLOW },
                angle: tilt(view, word.row, 0.025),
                outline: (word.size * 0.055).min(14.0 * cx.u),
                shadow: word.size * 0.075,
                shift: (0.0, 0.0),
            };
            sticker(out, cx, view, word, style);
        }
    }
}

impl Memphis {
    /// Hiasan untuk susunan dari `LOOKS`; yang memakan tempat menyempitkan bidang katanya.
    fn decor(&self, own: usize, cx: &Cx, view: &View, back: Color, out: &mut Vec<Item>) -> Stage {
        let colors = palette(back);
        let (area, short) = (stage(cx), cx.w.min(cx.h));
        let line = 9.0 * cx.u;
        let side = view.sign(2);
        let pop = |i: usize| ease::out_back((view.age - i as f32 * 60.0) / 480.0).max(0.0);
        let beat = cx.beat.hit() * cx.energy;
        let mut found =
            Stage { area, ink: colors[0], mark: colors[1], plate: CREAM, on_plate: BLACK };
        let count = if cx.portrait { 6 } else { (cx.w / (cx.h * 0.17)).round().max(6.0) as usize };
        let cell = cx.w / count as f32;
        match own {
            0 => confetti(out, cx, view, colors),
            // Sinar matahari yang berputar dari bawah.
            1 => {
                let far = cx.w.hypot(cx.h);
                let at = (cx.w / 2.0, cx.h * 1.05);
                let turn = cx.beat.stepped() * 0.06;
                for i in 0..12 {
                    let angle = i as f32 * std::f32::consts::TAU / 12.0 + turn;
                    let ray = Rect::new(at.0, at.1 - far * 0.07, far, far * 0.14);
                    out.push(
                        Item::rect(ray, alpha(colors[2], 0.35))
                            .transform(&Affine::around(at, angle, 1.0, 1.0)),
                    );
                }
                let r = short * 0.2 * pop(1) * (1.0 + 0.08 * beat);
                out.push(Item::circle(at.0, cx.h, r, colors[1]).outlined(line, BLACK));
                found.area.h = cx.h - short * 0.23 - area.y;
            }
            // Balon percakapan.
            2 => {
                let r = area.inset(-area.w * 0.05, -area.h * 0.09);
                let (x, y) = r.center();
                let half = (r.w / 2.0 * pop(0), r.h / 2.0 * pop(0));
                let tail = (x + side * r.w * 0.3, r.bottom() - short * 0.03);
                let spike =
                    Item::shape(kind::TRIANGLE, tail, (short * 0.07, short * 0.13 * pop(1)), WHITE)
                        .outlined(line, BLACK)
                        .rotate(std::f32::consts::PI - 0.35 * side);
                let lift = 18.0 * cx.u;
                out.push(Item::shape(kind::ELLIPSE, (x + lift, y + lift), half, BLACK));
                out.push(spike);
                out.push(Item::shape(kind::ELLIPSE, (x, y), half, WHITE).outlined(line, BLACK));
                (found.ink, found.mark) =
                    (if back == RED { BLUE } else { RED }, if back == BLUE { RED } else { BLUE });
                found.area = r.inset(r.w * if cx.portrait { 0.07 } else { 0.13 }, r.h * 0.2);
            }
            // Lantai papan catur.
            3 => {
                let h = cell * 0.5;
                for row in 0..2 {
                    for i in 0..count * 2 {
                        let on = (row + i + cx.beat.beat.rem_euclid(2) as usize).is_multiple_of(2);
                        let r = Rect::new(
                            h * i as f32,
                            cx.h - h * (row + 1) as f32 * pop(row).min(1.0),
                            h + 0.5,
                            h,
                        );
                        out.push(Item::rect(r, if on { BLACK } else { CREAM }));
                    }
                }
                found.area.h = cx.h - h * 2.4 - area.y;
            }
            // Tetesan cat dari atas.
            4 => {
                for i in 0..count {
                    let drop =
                        cell * (0.25 + 0.75 * random(view.seed, i as u64 + 30)) * pop(i).min(1.0);
                    let x = cell * (i as f32 + 0.5);
                    out.push(Item::rect(
                        Rect::new(x - cell / 2.0, -4.0, cell + 0.5, drop + 4.0),
                        colors[0],
                    ));
                    out.push(Item::circle(x, drop, cell / 2.0, colors[0]));
                }
                let top = cell * 1.55;
                found.area =
                    Rect::new(area.x, top.max(area.y), area.w, area.bottom() - top.max(area.y));
                found.ink = colors[1];
                found.mark = colors[2];
            }
            // Dua pita zigzag di atas dan bawah.
            5 => {
                for (i, y) in [0.055, 0.945].into_iter().enumerate() {
                    let h = cx.h * 0.075;
                    let shift = view.age * 0.0015 * if i == 0 { 1.0 } else { -1.0 };
                    for (offset, color) in [(line * 1.2, BLACK), (0.0, colors[i])] {
                        let r = Rect::new(
                            -short * 0.1,
                            cx.h * y - h / 2.0 + offset,
                            cx.w + short * 0.2,
                            h,
                        );
                        out.push(Item::wave(r, h * 1.5, h * 0.34, shift, true, color));
                    }
                }
                found.area = area.inset(0.0, area.h * 0.03);
            }
            // Pita-pita miring yang bersilangan di belakang kata.
            6 => {
                for (i, angle) in [0.5, -0.42].into_iter().enumerate() {
                    let h = short * 0.16;
                    let w = (cx.w + cx.h) * pop(i).min(1.0);
                    let r = Rect::new(cx.w / 2.0 - w / 2.0, cx.h / 2.0 - h / 2.0, w, h);
                    out.push(
                        Item::rect(r, colors[2 - i]).outlined(line, BLACK).rotate(angle * side),
                    );
                }
            }
            // Lingkaran bertumpuk di dua sudut yang kosong.
            7 => {
                let far = if forms::lean(view) > 0.0 { 0.88 } else { 0.12 };
                let r = short * if cx.portrait { 0.13 } else { 0.22 };
                for (i, (x, y)) in [(far, 0.16), (1.0 - far, 0.86)].into_iter().enumerate() {
                    let (x, y) = (cx.w * x, cx.h * y);
                    let r = r * pop(i * 2) * (1.0 + 0.08 * beat);
                    out.push(Item::circle(x, y, r, colors[i]).outlined(line, BLACK));
                    out.push(Item::circle(x, y, r * 0.9, [0.0; 4]).fill(
                        pattern::DOTS,
                        alpha(BLACK, 0.5),
                        28.0 * cx.u,
                        0.4,
                    ));
                    out.push(
                        Item::circle(x + r * 0.8, y + r * 0.6, r * 0.35, WHITE)
                            .outlined(line, BLACK),
                    );
                }
                found.mark = colors[0];
            }
            // Petak warna di balik tiap kelompok kata.
            8 => {
                let (w, h) = (cx.w / 3.0, cx.h / 2.0);
                for i in 0..6usize {
                    let on = (i + view.index).is_multiple_of(2);
                    let r =
                        Rect::new(w * (i % 3) as f32, h * (i / 3) as f32, w, h * pop(i).min(1.0));
                    if on {
                        out.push(Item::rect(r, alpha(colors[2], 0.55)));
                        out.push(Item::rect(r, [0.0; 4]).fill(
                            pattern::STRIPES,
                            alpha(BLACK, 0.12),
                            40.0 * cx.u,
                            0.4,
                        ));
                    }
                }
            }
            // Garis keriting tebal di tengah.
            9 => {
                let h = cx.h * 0.13;
                for (offset, color) in [(line * 1.3, BLACK), (0.0, colors[2])] {
                    let r = Rect::new(
                        -h,
                        area.center().1 - h / 2.0 + offset,
                        (cx.w + 2.0 * h) * pop(0).min(1.0),
                        h,
                    );
                    out.push(Item::wave(r, h * 1.8, h * 0.3, view.age * 0.003, false, color));
                }
            }
            // Bintang-bintang yang berputar di sudut.
            10 => {
                for (i, (x, y, r)) in
                    [(0.93, 0.14, 0.15), (0.06, 0.88, 0.17), (0.94, 0.9, 0.09), (0.05, 0.1, 0.08)]
                        .into_iter()
                        .enumerate()
                {
                    let r = short * r * pop(i) * (1.0 + 0.1 * beat);
                    let spin = cx.beat.stepped() * 0.1 * if i % 2 == 0 { 1.0 } else { -1.0 };
                    let (x, y) = (cx.w * x, cx.h * y);
                    out.push(Item::star(x + line, y + line, r, 8.0, 0.5, BLACK).rotate(spin));
                    out.push(Item::star(x, y, r, 8.0, 0.5, colors[i % 3]).rotate(spin));
                }
            }
            // Tumpukan bentuk mainan di satu sisi.
            11 => {
                let (panel, rest) = forms::split(
                    cx,
                    Rect::new(area.x * 0.5, area.y, cx.w - area.x, area.h),
                    0.2,
                    side,
                );
                let count = if cx.portrait { 5 } else { 4 };
                let step = if cx.portrait { panel.w } else { panel.h } / count as f32;
                let r = step.min(if cx.portrait { panel.h } else { panel.w }) * 0.42;
                for i in 0..count {
                    let along = step * (i as f32 + 0.5);
                    let (x, y) = if cx.portrait {
                        (along, panel.center().1)
                    } else {
                        (panel.center().0, along)
                    };
                    let r = r * pop(i);
                    let turn = 0.2 * if (cx.beat.beat + i as i64) % 2 == 0 { 1.0 } else { -1.0 };
                    let color = colors[i % 3];
                    out.push(match i % 4 {
                        0 => Item::circle(x, y, r, color).outlined(line, BLACK),
                        1 => Item::shape(kind::RECT, (x, y), (r, r * 0.8), color)
                            .outlined(line, BLACK)
                            .rotate(turn),
                        2 => Item::shape(kind::TRIANGLE, (x, y), (r, r), color)
                            .outlined(line, BLACK)
                            .rotate(turn),
                        _ => Item::star(x, y, r * 1.1, 6.0, 0.55, color).rotate(turn),
                    });
                }
                found.area = rest;
            }
            // Bingkai bergaris-garis mengelilingi kartu.
            _ => {
                let full = Rect::new(0.0, 0.0, cx.w, cx.h);
                out.push(Item::rect(full, colors[0]));
                out.push(Item::rect(full, [0.0; 4]).fill(
                    pattern::STRIPES,
                    colors[1],
                    90.0 * cx.u,
                    0.5,
                ));
                let open = pop(0).min(1.05);
                let edge = short * 0.09;
                let (w, h) = ((cx.w - 2.0 * edge) * open, (cx.h - 2.0 * edge) * open);
                let card = Rect::new((cx.w - w) / 2.0, (cx.h - h) / 2.0, w, h);
                out.push(Item::rect(card, back).outlined(line, BLACK));
                found.area =
                    Rect::new(edge * 1.7, edge * 1.6, cx.w - 3.4 * edge, cx.h - 3.2 * edge);
            }
        }
        found
    }

    /// 5 ke atas: stiker dengan susunan dan hiasan dari `LOOKS`.
    fn arranged(
        &self,
        cx: &mut Cx,
        view: &View,
        (look, back): (&Look, Color),
        out: &mut Vec<Item>,
    ) {
        let decor = if forms::crowded(view) { 0 } else { look.decor };
        let own = self.decor(decor, cx, view, back, out);
        let spots = forms::arrange(cx, view, look, own.area);
        forms::plates(out, cx, view, &spots, look.dress, &own);
        let hero = engine::hero(view);
        let third = palette(back)[2];
        for spot in &spots {
            let word = &spot.placed;
            let boxed = look.dress == Dress::Boxed;
            let fill = match word.index {
                _ if boxed => own.on_plate,
                i if i == hero => own.mark,
                i if i % 2 == 1 && look.decor == 0 => third,
                _ => own.ink,
            };
            let style = Sticker {
                fill,
                angle: if spot.turn.is_some() || boxed {
                    0.0
                } else {
                    tilt(view, word.index, 0.03 * (word.size * 3.0 / word.width()).min(1.0))
                },
                outline: if boxed { 0.0 } else { (word.size * 0.055).min(14.0 * cx.u) },
                shadow: if boxed { 0.0 } else { word.size * 0.07 },
                shift: (0.0, 0.0),
            };
            let from = out.len();
            sticker(out, cx, view, word, style);
            if let Some(turn) = &spot.turn {
                crate::stage::draw::transform_from(out, from, turn);
            }
        }
    }
}

impl Theme for Memphis {
    fn transition(&self, cx: &Cx, view: &View) -> Transition {
        let reveal = match engine::pick(cx.seed ^ 57, view.index, 6) {
            0 => Reveal::Torn(1.0, BLACK),
            1 => Reveal::Torn(-1.0, BLACK),
            2 => Reveal::Circle(cx.w * random(view.seed, 9), cx.h * random(view.seed, 10)),
            3 => Reveal::Wipe(2, BLACK, 0.06),
            4 => Reveal::Tiles,
            _ => Reveal::Wipe(0, WHITE, 0.12),
        };
        Transition { ms: 440.0, reveal, old_on_top: false }
    }

    fn partner(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let lead = back(cx, view);
        // Latar pendamping selalu berbeda dari latar liriknya.
        let own = if lead == BLUE { YELLOW } else { BLUE };
        let colors = palette(own);
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), own));
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), [0.0; 4]).fill(
            pattern::DOTS,
            alpha(BLACK, 0.16),
            40.0 * cx.u,
            0.3,
        ));
        let short = cx.w.min(cx.h);
        let text = view
            .shot
            .words
            .get(engine::hero(view))
            .map_or(String::new(), |w| w.text.to_uppercase());
        let kind =
            if view.shot.silent { 2 * (view.index % 2) } else { cx.choose(view.index, &[0, 1, 2]) };
        match kind {
            // Ledakan bintang berlapis yang berputar berlawanan.
            0 => {
                // Panel yang lebar diisi tiga ledakan yang meletup bergantian.
                let count = if cx.wide() { 3 } else { 1 };
                for i in 0..count {
                    let (x, y) = (cx.w * (i as f32 + 0.5) / count as f32, cx.h / 2.0);
                    let pop = ease::spring((view.age - i as f32 * 90.0) / 700.0);
                    let radius = short * 0.46 * pop * (1.0 + 0.07 * cx.beat.downbeat());
                    let turn = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let spin = cx.beat.stepped() * 0.11 * view.sign(2) * turn;
                    let (outer, inner) = (colors[i % 2], colors[(i + 1) % 2]);
                    out.push(
                        Item::star(x + 18.0 * cx.u, y + 18.0 * cx.u, radius, 16.0, 0.7, BLACK)
                            .rotate(spin),
                    );
                    out.push(Item::star(x, y, radius, 16.0, 0.7, outer).rotate(spin));
                    out.push(
                        Item::star(x, y, radius * 0.64, 11.0, 0.66, inner).rotate(-spin * 1.6),
                    );
                    out.push(
                        Item::circle(x, y, radius * 0.28, colors[2]).outlined(9.0 * cx.u, BLACK),
                    );
                }
                confetti(out, cx, view, colors);
            }
            // Dinding kata utama berjalan.
            1 => {
                let shaped = cx.fonts.word(Face::Bungee, &text);
                let rows = if cx.w > cx.h * 1.6 {
                    3
                } else if cx.portrait {
                    8
                } else {
                    5
                };
                let band = cx.h / rows as f32;
                let size = band * 0.92;
                let run = (shaped.width * size + size * 0.4).max(band);
                for row in 0..rows {
                    let direction = if row % 2 == 0 { 1.0 } else { -1.0 };
                    let travel = view.age * 0.1 * cx.u + cx.beat.stepped() * 44.0 * cx.u;
                    let shift = (travel * direction + random(view.seed, row as u64 + 13) * run)
                        .rem_euclid(run);
                    let tone = (row as i64 + cx.beat.bar).rem_euclid(3) as usize;
                    let mut x = shift - run;
                    while x < cx.w {
                        let inked = Ink {
                            x,
                            y: band * row as f32 + band * 0.86,
                            size,
                            color: colors[tone],
                            tracking: 0.0,
                        };
                        letters(out, &shaped, inked, None, |_, item| {
                            item.outline = 6.0 * cx.u;
                            item.color2 = BLACK;
                        });
                        x += run;
                    }
                }
            }
            // Petak-petak bidang bermotif yang bertukar tiap birama.
            _ => {
                let columns = if cx.w > cx.h * 1.6 {
                    5
                } else if cx.portrait {
                    2
                } else {
                    3
                };
                let rows = if cx.portrait { 3 } else { 2 };
                let (w, h) = (cx.w / columns as f32, cx.h / rows as f32);
                for row in 0..rows {
                    for column in 0..columns {
                        let n = row * columns + column;
                        let turn = (n as i64 + cx.beat.bar).rem_euclid(4) as usize;
                        let fill = [colors[0], colors[1], CREAM, colors[2]][turn];
                        let pop = ease::out_back((view.age - n as f32 * 55.0) / 420.0);
                        let r = Rect::new(
                            column as f32 * w + w * (1.0 - pop) / 2.0,
                            row as f32 * h + h * (1.0 - pop) / 2.0,
                            w * pop,
                            h * pop,
                        );
                        out.push(Item::rect(r, fill).outlined(7.0 * cx.u, BLACK));
                        let (x, y) = r.center();
                        let size = w.min(h)
                            * 0.28
                            * pop
                            * (1.0 + 0.12 * cx.beat.hit() * f32::from(u8::from(n % 2 == 0)));
                        match (crate::stage::draw::hash(view.seed, n as u64 + 900)) % 4 {
                            0 => out.push(Item::circle(x, y, size, [0.0; 4]).fill(
                                pattern::STRIPES,
                                alpha(BLACK, 0.85),
                                34.0 * cx.u,
                                0.5,
                            )),
                            1 => out.push(Item::shape(kind::TRIANGLE, (x, y), (size, size), BLACK)),
                            2 => out.push(Item::star(x, y, size * 1.15, 10.0, 0.6, BLACK)),
                            _ => out.push(Item::wave(
                                Rect::new(x - size * 1.3, y - size * 0.6, size * 2.6, size * 1.2),
                                size * 0.9,
                                size * 0.28,
                                view.age * 0.003,
                                true,
                                BLACK,
                            )),
                        }
                    }
                }
            }
        }
    }

    fn crosser(&self, cx: &Cx, view: &View, at: (f32, f32), radius: f32) -> Vec<Item> {
        let colors = palette(back(cx, view));
        let spin = view.age * 0.0018 * view.sign(62);
        let r = radius * 1.6;
        vec![
            Item::star(at.0 + 9.0 * cx.u, at.1 + 9.0 * cx.u, r, 9.0, 0.55, BLACK).rotate(spin),
            Item::star(at.0, at.1, r, 9.0, 0.55, colors[0]).rotate(spin),
        ]
    }

    fn seam(&self, _: &View) -> (Color, f32, bool) {
        (BLACK, 12.0, true)
    }

    fn draw(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let back = back(cx, view);
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), back));
        // Pola halus di latar, berganti tiap dua birama.
        let full = Rect::new(0.0, 0.0, cx.w, cx.h);
        let fill = match (cx.beat.bar / 2 + view.index as i64).rem_euclid(3) {
            0 => pattern::DOTS,
            1 => pattern::GRID,
            _ => pattern::STRIPES,
        };
        out.push(Item::rect(full, [0.0; 4]).fill(
            fill,
            alpha(BLACK, 0.09),
            46.0 * cx.u,
            if fill == pattern::GRID { 0.07 } else { 0.3 },
        ));
        let from = out.len();
        match composition(view) {
            0 => self.stickers(cx, view, back, out),
            1 => self.paper(cx, view, back, out),
            2 => self.burst(cx, view, back, out),
            3 => self.wall(cx, view, back, out),
            4 => self.color_blocks(cx, view, back, out),
            own => {
                self.arranged(cx, view, (&LOOKS[(own - OWN) % LOOKS.len()], back), out);
            }
        }
        if view.exit > 0.0 {
            let fall = ease::in_cubic(view.exit) * cx.h * 0.12;
            crate::stage::draw::transform_from(out, from, &Affine::moved(0.0, fall));
        }
    }

    fn post(&self, _: &Cx, _: &View) -> Post {
        Post { grain: 0.04, paper: 0.06, ..Post::default() }
    }
}
