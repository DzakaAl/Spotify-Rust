//! Geometri abstrak bergaya Bauhaus: bentuk yang menabrak, menutupi, dan membalik warna
//! hurufnya; modul, petak, dan lingkaran sepusat.
use crate::stage::{
    draw::{Affine, Clip, Color, Item, Post, Rect, ease, hash, hex, kind, random},
    engine::{self, Cx, Reveal, Theme, Transition, View},
    layout::{Align, Fit, Ink, Placed, letters},
    score::Section,
    text::Face,
};

const BLACK: Color = hex(0x0f0f10);
const WHITE: Color = hex(0xf2eee4);
const RED: Color = hex(0xe4331e);
const BLUE: Color = hex(0x1b3db8);
const YELLOW: Color = hex(0xf5b81a);

#[derive(Clone, Copy)]
struct Scheme {
    back: Color,
    ink: Color,
    first: Color,
    second: Color,
}

const SCHEMES: [Scheme; 5] = [
    Scheme { back: WHITE, ink: BLACK, first: RED, second: BLUE },
    Scheme { back: BLACK, ink: WHITE, first: YELLOW, second: RED },
    Scheme { back: BLUE, ink: WHITE, first: YELLOW, second: RED },
    Scheme { back: YELLOW, ink: BLACK, first: BLUE, second: RED },
    Scheme { back: RED, ink: WHITE, first: BLACK, second: YELLOW },
];

fn scheme(cx: &Cx, view: &View) -> Scheme {
    let options: &[usize] = match view.shot.section {
        Section::Chorus => &[4, 2, 3],
        Section::Opening | Section::Break | Section::Outro => &[0],
        Section::Bridge => &[1],
        Section::Verse => &[0, 1, 0, 2, 3],
    };
    SCHEMES[options[engine::pick(cx.seed ^ 3, view.index, options.len())]]
}

fn composition(cx: &Cx, view: &View) -> usize {
    let options: &[usize] = match view.shot.section {
        Section::Chorus => &[1, 3, 4, 2],
        Section::Opening => &[0, 1],
        Section::Bridge => &[3, 2],
        Section::Break => &[0],
        Section::Outro => &[2, 0],
        Section::Verse => &[0, 2, 1, 3, 4],
    };
    let found = cx.choose(view.index, options);
    match found {
        2 if view.shot.words.len() > 20 => 0,
        _ => found,
    }
}

fn margin(cx: &Cx) -> f32 {
    cx.w.min(cx.h) * 0.07
}

/// Balok warna menyapu menutupi kata, lalu pergi meninggalkan hurufnya.
fn stamp(out: &mut Vec<Item>, view: &View, placed: &Placed, color: Color, block: Color) {
    let Some(p) = view.word(placed.index, 300.0) else {
        return;
    };
    let ink = placed.ink();
    let pad = placed.size * 0.06;
    let full = Rect::new(ink.x - pad, ink.y - pad, ink.w + 2.0 * pad, ink.h + 2.0 * pad);
    if p >= 0.45 {
        letters(out, &placed.word, Ink::of(placed, color), Some(placed.index), |_, _| {});
    }
    if p < 1.0 {
        let (left, right) = if p < 0.45 {
            (0.0, ease::out_expo(p / 0.45))
        } else {
            (ease::in_out((p - 0.45) / 0.55), 1.0)
        };
        out.push(Item::rect(
            Rect::new(full.x + full.w * left, full.y, full.w * (right - left), full.h),
            block,
        ));
    }
}

/// Satu modul: bidang dengan bentuk di dalamnya yang berputar seperempat tiap giliran.
fn module(
    out: &mut Vec<Item>,
    r: Rect,
    form: u64,
    turns: f32,
    back: Color,
    fore: Color,
    grow: f32,
) {
    let (x, y) = r.center();
    let half = (r.w / 2.0 * grow, r.h / 2.0 * grow);
    out.push(Item::rect(Rect::new(x - half.0, y - half.1, half.0 * 2.0, half.1 * 2.0), back));
    let angle = turns * std::f32::consts::FRAC_PI_2;
    let shape = match form % 6 {
        0 => Item::shape(kind::QUARTER, (x, y), half, fore),
        1 => Item::shape(kind::HALF, (x, y), half, fore),
        2 => Item::shape(kind::TRIANGLE, (x, y), half, fore),
        3 => Item::circle(x, y, half.0 * 0.72, fore),
        4 => Item::ring(x, y, half.0 * 0.86, half.0 * 0.34, fore),
        _ => Item::shape(kind::RECT, (x, y + half.1 / 2.0), (half.0, half.1 / 2.0), fore),
    };
    let t = Affine::around((x, y), angle, 1.0, 1.0);
    out.push(shape.transform(&t));
}

pub struct Geometric;

impl Geometric {
    /// 0: huruf di satu sisi, dinding modul berputar di sisi lain.
    fn modules(&self, cx: &mut Cx, view: &View, s: Scheme, out: &mut Vec<Item>) {
        let right = view.sign(2) > 0.0;
        let (columns, rows, cell, origin) = if cx.portrait {
            let cell = cx.w / 4.0;
            let rows = 3;
            let y = if right { cx.h - cell * rows as f32 } else { 0.0 };
            (4, rows, cell, (0.0, y))
        } else {
            let cell = cx.h / 5.0;
            let x = if right { cx.w - cell * 3.0 } else { 0.0 };
            (3, 5, cell, (x, 0.0))
        };
        let colors = [s.back, s.first, s.second, s.ink];
        for row in 0..rows {
            for column in 0..columns {
                let n = (row * columns + column) as u64;
                let form = hash(view.seed, n);
                let back = (hash(view.seed, n + 100) % 4) as usize;
                let fore = (back + 1 + (hash(view.seed, n + 200) % 3) as usize) % 4;
                let moving = n.is_multiple_of(3);
                let turns = (hash(view.seed, n + 300) % 4) as f32
                    + if moving { cx.beat.stepped() } else { (cx.beat.bar % 4) as f32 };
                let grow = ease::out_back((view.age - (column + row) as f32 * 45.0) / 360.0);
                let r = Rect::new(
                    origin.0 + column as f32 * cell,
                    origin.1 + row as f32 * cell,
                    cell,
                    cell,
                );
                module(out, r, form, turns, colors[back], colors[fore], grow);
            }
        }
        let m = margin(cx);
        let area = if cx.portrait {
            let top = if right { m * 2.6 } else { cell * 3.0 + m };
            Rect::new(m, top, cx.w - 2.0 * m, cx.h - cell * 3.0 - m * 3.6)
        } else {
            let x = if right { m } else { cell * 3.0 + m };
            Rect::new(x, m * 2.0, cx.w - cell * 3.0 - 2.0 * m, cx.h - m * 3.8)
        };
        let options = Fit {
            align: Align::Left,
            leading: 0.14,
            space: 0.24,
            max: cx.tall() * 0.24,
            ..Fit::default()
        };
        let placed = engine::set(cx, view, area, options, |_| (Face::Grotesk, true));
        for word in &placed {
            let block = if word.index % 2 == 0 { s.first } else { s.second };
            stamp(out, view, word, s.ink, block);
        }
    }

    /// 1: lingkaran raksasa melintas; di dalamnya warna huruf terbalik.
    fn sun(&self, cx: &mut Cx, view: &View, s: Scheme, out: &mut Vec<Item>) {
        let p = ease::clamp(view.age / view.len());
        let side = view.sign(3);
        // Di panel yang lebar, lingkarannya sengaja terpotong supaya meliputi beberapa kata.
        let radius = if cx.wide() { cx.w * 0.24 } else { cx.w.min(cx.h) * 0.4 }
            * ease::out_expo(view.age / 500.0)
            * (1.0 + 0.05 * cx.beat.downbeat());
        let x = cx.w * (0.5 + side * (0.27 - 0.3 * p));
        let y = cx.h * (0.5 + 0.1 * view.sign(4) * (1.0 - p));
        let m = margin(cx);
        out.push(Item::circle(x, y, radius, s.first));
        out.push(Item::ring(x, y, radius * 1.16, 5.0 * cx.u, s.ink));
        // Titik yang mengorbit, satu langkah tiap ketukan.
        let angle = cx.beat.stepped() * 0.7 * side;
        let (sin, cos) = angle.sin_cos();
        out.push(Item::circle(
            x + cos * radius * 1.16,
            y + sin * radius * 1.16,
            28.0 * cx.u,
            s.second,
        ));
        let area = Rect::new(m, m * 2.0, cx.w - 2.0 * m, cx.h - m * 3.8);
        let options = Fit {
            align: Align::Justify,
            leading: 0.14,
            space: 0.22,
            max: cx.tall() * 0.2,
            ..Fit::default()
        };
        let placed = engine::set(cx, view, area, options, |_| (Face::Unbounded, true));
        let inside = if s.first == YELLOW { BLACK } else { WHITE };
        for word in &placed {
            let Some(p) = view.word(word.index, 420.0) else { continue };
            let q = ease::out_expo(p);
            let from = if word.row % 2 == 0 { -1.0 } else { 1.0 };
            for (color, clip) in
                [(s.ink, Clip::OutsideCircle(x, y, radius)), (inside, Clip::Circle(x, y, radius))]
            {
                letters(out, &word.word, Ink::of(word, color), Some(word.index), |_, item| {
                    item.center[0] += from * (1.0 - q) * cx.w * 0.6;
                    item.blur = [cx.w * 0.1 * (1.0 - q), 0.0];
                    item.clip = clip;
                });
            }
        }
    }

    /// 2: tiap baris duduk di balok yang menabrak masuk; bola menggelinding di atasnya.
    fn blocks(&self, cx: &mut Cx, view: &View, s: Scheme, out: &mut Vec<Item>) {
        let m = margin(cx);
        let area = Rect::new(m * 1.6, m * 2.2, cx.w - m * 3.2, cx.h - m * 4.2);
        let options = Fit {
            align: Align::Center,
            leading: 0.42,
            space: 0.26,
            max: cx.tall() * 0.24,
            ..Fit::default()
        };
        // Bentuk raksasa di belakang balok: setengah lingkaran, cincin, atau segitiga.
        let unit = cx.w.min(cx.h);
        let side = view.sign(11);
        let x = cx.w * (0.5 + 0.42 * side);
        let y = cx.h * (0.5 + 0.34 * view.sign(12));
        let arrive = ease::out_expo(view.age / 700.0);
        let size = unit * 0.46 * arrive;
        let turn = (cx.beat.bar.rem_euclid(4)) as f32 * std::f32::consts::FRAC_PI_2;
        let big = match hash(view.seed, 13) % 3 {
            0 => Item::shape(kind::HALF, (x, y), (size, size * 0.5), s.first).rotate(turn),
            1 => Item::ring(x, y, size, size * 0.34, s.second),
            _ => Item::shape(kind::TRIANGLE, (x, y), (size, size), s.second).rotate(turn * 0.5),
        };
        out.push(big);
        let bar = Rect::new(
            if side > 0.0 { 0.0 } else { cx.w - unit * 0.07 },
            0.0,
            unit * 0.07,
            cx.h * arrive,
        );
        out.push(Item::rect(bar, s.first));
        let placed = engine::set(cx, view, area, options, |_| (Face::Grotesk, true));
        let rows = placed.last().map_or(0, |p| p.row + 1);
        let colors = [s.ink, s.first, s.second];
        for row in 0..rows {
            let line: Vec<&Placed> = placed.iter().filter(|p| p.row == row).collect();
            let Some(first) = line.first() else { continue };
            // Alasnya datang sedikit sebelum katanya.
            const EARLY: f32 = 170.0;
            let start = view.shot.words[first.index].at;
            if view.age < start - EARLY {
                continue;
            }
            let color = colors[(row + view.index) % 3];
            let text = if color == YELLOW || color == WHITE { BLACK } else { WHITE };
            let pad = first.size * 0.18;
            let r = Rect::new(
                first.line.x - pad,
                first.line.y - pad,
                first.line.w + 2.0 * pad,
                first.line.h + 2.0 * pad,
            );
            let q = ease::out_back(((view.age - start + EARLY) / view.pace(420.0)).min(1.0));
            let from = if row % 2 == 0 { -1.0 } else { 1.0 };
            let offset = from * (1.0 - q) * cx.w;
            out.push(Item::rect(Rect::new(r.x + offset, r.y, r.w, r.h), color));
            for word in line {
                let Some(p) = view.word(word.index, 320.0) else { continue };
                let rise = (1.0 - ease::out_expo(p)) * r.h;
                letters(out, &word.word, Ink::of(word, text), Some(word.index), |_, item| {
                    item.center[0] += offset;
                    item.center[1] += rise;
                    item.clip = Clip::Rect(Rect::new(0.0, r.y, cx.w, r.h));
                });
            }
        }
        if let Some(first) = placed.first() {
            let radius = first.size * 0.24;
            let along = (view.age / view.len()).clamp(0.0, 1.0);
            let x = first.line.x + first.line.w * along;
            let hop = (std::f32::consts::PI * cx.beat.phase).sin() * radius * 1.4;
            let y = (first.line.y - first.size * 0.18 - radius - hop).max(radius);
            out.push(Item::circle(x, y, radius, if s.first == s.back { s.ink } else { s.first }));
        }
        // Segitiga besar di dua sudut, berputar tiap birama.
        for (i, (x, y)) in [(0.0, cx.h), (cx.w, 0.0)].into_iter().enumerate() {
            let size = cx.w.min(cx.h) * 0.16;
            let turn = (cx.beat.bar + i as i64 * 2).rem_euclid(4) as f32;
            let shape = Item::shape(kind::QUARTER, (x, y), (size, size), colors[(i + 1) % 3]);
            out.push(shape.rotate(turn * std::f32::consts::FRAC_PI_2));
        }
    }

    /// 3: bingkai dibelah miring; huruf berganti warna persis di garis belahnya.
    fn diagonal(&self, cx: &mut Cx, view: &View, s: Scheme, out: &mut Vec<Item>) {
        let tilt = view.sign(5) * (0.42 + 0.06 * cx.beat.downbeat());
        let normal = (tilt.sin(), tilt.cos());
        let enter = ease::out_expo(view.age / 520.0);
        let d = normal.0 * cx.w / 2.0 + normal.1 * cx.h * (0.5 + 0.55 * (1.0 - enter));
        let above = Clip::Half(normal.0, normal.1, d);
        let below = Clip::Half(-normal.0, -normal.1, -d);
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), s.first).clipped(below));
        let m = margin(cx);
        // Deretan titik yang berdenyut bergiliran.
        let gap = cx.w / 12.0;
        for i in 0..12 {
            let big = if (i as i64 - cx.beat.beat).rem_euclid(4) == 0 {
                1.0 + 0.6 * cx.beat.hit()
            } else {
                1.0
            };
            let x = gap * (i as f32 + 0.5);
            out.push(Item::circle(x, cx.h - m * 1.55, 9.0 * cx.u * big, s.second));
        }
        let area = Rect::new(m, m * 2.2, cx.w - 2.0 * m, cx.h - m * 4.4);
        let options = Fit {
            align: Align::Justify,
            leading: 0.16,
            space: 0.2,
            max: cx.tall() * 0.22,
            ..Fit::default()
        };
        let placed = engine::set(cx, view, area, options, |_| (Face::Unbounded, true));
        let on_first = if s.first == YELLOW { BLACK } else { WHITE };
        for word in &placed {
            let Some(p) = view.word(word.index, 460.0) else { continue };
            let q = ease::out_back(p);
            let ink = word.ink();
            // Berputar seperempat lingkaran dari sudut kirinya.
            let turn = Affine::around((ink.x, ink.bottom()), -(1.0 - q) * 1.35, 1.0, 1.0);
            for (color, clip) in [(s.ink, above), (on_first, below)] {
                let from = out.len();
                letters(out, &word.word, Ink::of(word, color), Some(word.index), |_, item| {
                    item.clip = clip;
                    item.color[3] *= ease::clamp(p * 3.0);
                });
                if p < 1.0 {
                    crate::stage::draw::transform_from(out, from, &turn);
                }
            }
        }
    }

    /// 4: lingkaran sepusat yang melebar tiap ketukan, huruf di pita padat.
    fn target(&self, cx: &mut Cx, view: &View, s: Scheme, out: &mut Vec<Item>) {
        let x = cx.w * (0.5 + 0.22 * view.sign(6));
        let y = cx.h * 0.5;
        let step = cx.w.min(cx.h) * 0.11;
        let travel = (cx.beat.stepped() * 0.5).rem_euclid(2.0);
        let far = (x.max(cx.w - x)).hypot(y);
        let colors = [s.first, s.second, s.ink];
        let count = (far / step).ceil() as i32 + 2;
        for i in (0..count).rev() {
            let radius = (i as f32 + travel) * step * ease::out_expo(view.age / 700.0);
            let color = if i % 2 == 0 { colors[(i as usize / 2) % 3] } else { s.back };
            out.push(Item::circle(x, y, radius, color));
        }
        let m = margin(cx);
        let area = Rect::new(m, cx.h * 0.2, cx.w - 2.0 * m, cx.h * 0.6);
        let options = Fit {
            align: Align::Center,
            leading: 0.2,
            space: 0.26,
            max: cx.tall() * 0.2,
            ..Fit::default()
        };
        let placed = engine::set(cx, view, area, options, |_| (Face::Grotesk, true));
        if let (Some(first), Some(last)) = (placed.first(), placed.last()) {
            let pad = 36.0 * cx.u;
            let open = ease::out_expo(view.age / 420.0);
            let h = (last.line.bottom() - first.line.y + 2.0 * pad) * open;
            let middle = (first.line.y + last.line.bottom()) / 2.0;
            out.push(Item::rect(Rect::new(0.0, middle - h / 2.0, cx.w, h), BLACK));
            out.push(Item::rect(
                Rect::new(0.0, middle + h / 2.0, cx.w * open, 18.0 * cx.u),
                YELLOW,
            ));
            out.push(Item::rect(
                Rect::new(
                    cx.w * (1.0 - open),
                    middle - h / 2.0 - 18.0 * cx.u,
                    cx.w * open,
                    18.0 * cx.u,
                ),
                RED,
            ));
        }
        for word in &placed {
            stamp(out, view, word, WHITE, [RED, BLUE, YELLOW][word.index % 3]);
        }
    }
}

impl Theme for Geometric {
    fn transition(&self, cx: &Cx, view: &View) -> Transition {
        let reveal = match engine::pick(cx.seed ^ 41, view.index, 4) {
            0 => Reveal::Tiles,
            1 => Reveal::Circle(cx.w * random(view.seed, 8), cx.h),
            2 => Reveal::Strips(5.0),
            _ => Reveal::Circle(cx.w / 2.0, cx.h / 2.0),
        };
        Transition { ms: 560.0, reveal, old_on_top: false }
    }

    fn partner(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let s = scheme(cx, view);
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), s.first));
        let colors = [s.back, s.first, s.second, s.ink];
        match cx.choose(view.index, &[0, 1, 2]) {
            // Dinding modul memenuhi panel.
            0 => {
                let rows = if cx.w > cx.h * 1.6 {
                    2
                } else if cx.portrait {
                    4
                } else {
                    3
                };
                let cell = cx.h / rows as f32;
                let columns = (cx.w / cell).round().max(1.0) as usize;
                let wide = cx.w / columns as f32;
                for row in 0..rows {
                    for column in 0..columns {
                        let n = (row * columns + column) as u64;
                        let back = (hash(view.seed, n + 400) % 4) as usize;
                        let fore = (back + 1 + (hash(view.seed, n + 500) % 3) as usize) % 4;
                        let turns = (hash(view.seed, n + 600) % 4) as f32
                            + if n.is_multiple_of(3) {
                                cx.beat.stepped()
                            } else {
                                (cx.beat.bar % 4) as f32
                            };
                        let grow =
                            ease::out_back((view.age - (column + row) as f32 * 50.0) / 380.0);
                        let r = Rect::new(
                            column as f32 * wide,
                            row as f32 * cell,
                            wide + 0.5,
                            cell + 0.5,
                        );
                        module(
                            out,
                            r,
                            hash(view.seed, n + 700),
                            turns,
                            colors[back],
                            colors[fore],
                            grow,
                        );
                    }
                }
            }
            // Lingkaran sepusat yang melangkah tiap ketukan, dengan satelit.
            1 => {
                let (x, y) = (cx.w / 2.0, cx.h / 2.0);
                let step = cx.w.min(cx.h) * 0.12;
                let travel = (cx.beat.stepped() * 0.5).rem_euclid(3.0);
                let count = (x.hypot(y) / step).ceil() as i32 + 3;
                let open = ease::out_expo(view.age / 700.0);
                for i in (0..count).rev() {
                    let color = colors[(i as usize) % 3];
                    out.push(Item::circle(
                        x,
                        y,
                        (i as f32 + travel - 2.0).max(0.0) * step * open,
                        color,
                    ));
                }
                let angle = cx.beat.stepped() * 0.8 * view.sign(91);
                let (sin, cos) = angle.sin_cos();
                let r = cx.w.min(cx.h) * 0.3;
                out.push(Item::ring(x, y, r, 6.0 * cx.u, s.ink));
                out.push(Item::circle(x + cos * r, y + sin * r, r * 0.22 * open, s.ink));
            }
            // Empat bentuk raksasa di kisi dua kali dua.
            _ => {
                // Panel yang lebar memakai satu deret, supaya bentuknya tetap raksasa.
                let columns = if cx.wide() { 4 } else { 2 };
                let (w, h) = (cx.w / columns as f32, cx.h * columns as f32 / 4.0);
                let quarter = std::f32::consts::FRAC_PI_2;
                for i in 0..4u64 {
                    let (x, y) =
                        (w * (i % columns) as f32 + w / 2.0, h * (i / columns) as f32 + h / 2.0);
                    let size =
                        w.min(h) * 0.5 * ease::out_back((view.age - i as f32 * 70.0) / 480.0);
                    let back = colors[(i as usize + view.index) % 4];
                    let fore = colors[(i as usize + view.index + 2) % 4];
                    out.push(Item::rect(Rect::new(x - w / 2.0, y - h / 2.0, w, h), back));
                    let turn = ((cx.beat.bar + i as i64).rem_euclid(4)) as f32 * quarter;
                    let shape = match hash(view.seed, i + 800) % 4 {
                        0 => Item::shape(kind::QUARTER, (x, y), (size, size), fore),
                        1 => Item::shape(kind::HALF, (x, y), (size, size * 0.5), fore),
                        2 => Item::shape(kind::TRIANGLE, (x, y), (size, size), fore),
                        _ => Item::ring(x, y, size, size * 0.36, fore),
                    };
                    out.push(shape.rotate(turn));
                }
            }
        }
    }

    fn crosser(&self, cx: &Cx, view: &View, at: (f32, f32), radius: f32) -> Vec<Item> {
        let s = scheme(cx, view);
        let angle = view.age * 0.002 * view.sign(62);
        let color = if s.back == YELLOW { RED } else { YELLOW };
        vec![
            Item::circle(at.0, at.1, radius * 1.3, color),
            Item::ring(at.0, at.1, radius * 1.3, 7.0 * cx.u, BLACK),
            Item::rect(
                Rect::new(at.0 - radius * 0.55, at.1 - radius * 0.55, radius * 1.1, radius * 1.1),
                BLACK,
            )
            .rotate(angle),
        ]
    }

    fn seam(&self, _: &View) -> (Color, f32, bool) {
        (BLACK, 18.0, false)
    }

    fn draw(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let s = scheme(cx, view);
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), s.back));
        let from = out.len();
        match composition(cx, view) {
            0 => self.modules(cx, view, s, out),
            1 => self.sun(cx, view, s, out),
            2 => self.blocks(cx, view, s, out),
            3 => self.diagonal(cx, view, s, out),
            _ => self.target(cx, view, s, out),
        }
        if view.exit > 0.0 {
            let shrink = 1.0 - 0.1 * ease::in_cubic(view.exit);
            engine::camera(cx, out, from, shrink, 0.0, (0.0, 0.0));
        }
    }

    fn post(&self, _: &Cx, _: &View) -> Post {
        Post { grain: 0.028, ..Post::default() }
    }
}
