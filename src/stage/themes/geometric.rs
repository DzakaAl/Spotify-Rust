//! Geometri abstrak bergaya Bauhaus: bentuk yang menabrak, menutupi, dan membalik warna
//! hurufnya; modul, petak, dan lingkaran sepusat.
use crate::stage::{
    draw::{Affine, Clip, Color, Item, Post, Rect, ease, hash, hex, kind, random},
    engine::{self, Cx, Reveal, Theme, Transition, View},
    forms::{self, Dress, Enter, Look, Say, Spot, Stage},
    layout::{Align, Fit, Placed},
    score::Section,
    text::Face,
};
use std::f32::consts::FRAC_PI_2;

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

/// Susunan 0 sampai 4 digambar sendiri; selebihnya dari `LOOKS`.
fn composition(view: &View) -> usize {
    match view.look {
        2 if view.shot.words.len() > 20 => 5,
        look => look,
    }
}

/// Lima gerakan kata: seperti balok yang disusun.
const MOTIONS: [Enter; 5] = [Enter::Block, Enter::Spin, Enter::Shutter, Enter::Grow, Enter::Slide];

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

const PLAIN: (Face, Face) = (Face::Grotesk, Face::Grotesk);
const ROUND: (Face, Face) = (Face::Unbounded, Face::Unbounded);
const BLOCKY: (Face, Face) = (Face::Archivo, Face::Archivo);

/// Nomor susunan pertama yang diambil dari `LOOKS`.
const OWN: usize = 5;

const LOOKS: [Look; forms::LOOKS - OWN] = [
    look(forms::stairs, PLAIN, true, Dress::Boxed, 0.24, 0),
    look(forms::arc, ROUND, true, Dress::Plain, 0.17, 1),
    look(forms::grid, PLAIN, true, Dress::Plain, 0.18, 2),
    look(forms::poles, ROUND, true, Dress::Plain, 0.2, 3),
    look(forms::grow, BLOCKY, true, Dress::Plain, 0.5, 4),
    look(forms::axis, PLAIN, true, Dress::Plain, 0.22, 5),
    look(forms::standing, BLOCKY, true, Dress::Plain, 0.25, 6),
    look(forms::zigzag, ROUND, true, Dress::Boxed, 0.18, 7),
    look(forms::tilt, BLOCKY, true, Dress::Plain, 0.27, 8),
    look(forms::corner, PLAIN, true, Dress::Plain, 0.24, 9),
    look(forms::hop, ROUND, true, Dress::Plain, 0.17, 10),
    look(forms::shrink, PLAIN, true, Dress::Plain, 0.45, 11),
    look(forms::edges, ROUND, true, Dress::Plain, 0.26, 12),
    look(forms::two_columns, BLOCKY, true, Dress::Ruled, 0.2, 2),
    look(forms::lead, PLAIN, true, Dress::Marked, 0.42, 9),
];

/// Warna huruf yang terbaca di atas bidang berwarna itu.
fn on(color: Color) -> Color {
    if color == YELLOW || color == WHITE { BLACK } else { WHITE }
}

fn margin(cx: &Cx) -> f32 {
    cx.w.min(cx.h) * 0.07
}

/// Satu kata dengan gerakan kartunya. Balok penyapunya berwarna `block`.
fn speak(
    out: &mut Vec<Item>,
    cx: &Cx,
    view: &View,
    placed: &Placed,
    paints: &[(Color, Clip)],
    block: Color,
) {
    let how = MOTIONS[view.motion % MOTIONS.len()];
    forms::say(out, cx, view, &Spot::from(placed), &Say { paints, how, block, tracking: 0.0 });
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
            speak(out, cx, view, word, &[(s.ink, Clip::None)], block);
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
        if !forms::crowded(view) {
            out.push(Item::circle(
                x + cos * radius * 1.16,
                y + sin * radius * 1.16,
                28.0 * cx.u,
                s.second,
            ));
        }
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
            let paints =
                [(s.ink, Clip::OutsideCircle(x, y, radius)), (inside, Clip::Circle(x, y, radius))];
            speak(out, cx, view, word, &paints, s.second);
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
                let mut moved = word.clone();
                moved.x += offset;
                speak(out, cx, view, &moved, &[(text, Clip::None)], text);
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
            speak(out, cx, view, word, &[(s.ink, above), (on_first, below)], s.second);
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
            let block = [RED, BLUE, YELLOW][word.index % 3];
            speak(out, cx, view, word, &[(WHITE, Clip::None)], block);
        }
    }
}

impl Geometric {
    /// Hiasan untuk susunan dari `LOOKS`. Semuanya di luar bidang katanya.
    fn decor(&self, own: usize, cx: &Cx, view: &View, s: Scheme, out: &mut Vec<Item>) -> Stage {
        let m = margin(cx);
        let area = Rect::new(m, m * 1.4, cx.w - 2.0 * m, cx.h - m * 2.8);
        let side = view.sign(2);
        let short = cx.w.min(cx.h);
        let turns = |i: i64| (cx.beat.bar + i).rem_euclid(4) as f32 * FRAC_PI_2;
        let pop = |i: usize| ease::out_back((view.age - i as f32 * 55.0) / 460.0).max(0.0);
        let colors = [s.first, s.second, s.ink];
        let mut stage = Stage {
            area,
            ink: s.ink,
            mark: forms::readable(s.first, s.back, s.ink),
            plate: s.first,
            on_plate: on(s.first),
        };
        // Deret bentuk di sepanjang tepi bawah, dan sisa bidang di atasnya.
        let count = if cx.portrait { 5 } else { (cx.w / (cx.h * 0.2)).round().max(5.0) as usize };
        let cell = cx.w / count as f32;
        let above = Rect::new(area.x, area.y, area.w, cx.h - cell - m * 0.7 - area.y);
        match own {
            // Anak tangga balok.
            0 => {
                let (panel, rest) = forms::split(cx, area, 0.22, side);
                let steps = 5;
                for i in 0..steps {
                    let share = (i + 1) as f32 / steps as f32;
                    let r = if cx.portrait {
                        let step = cx.w / steps as f32;
                        let h = panel.h * share * pop(i);
                        let y = if panel.y > 1.0 { cx.h - h } else { 0.0 };
                        Rect::new(step * i as f32, y, step, h)
                    } else {
                        let step = cx.h / steps as f32;
                        let w = panel.w * share * pop(i);
                        let x = if panel.x > 1.0 { cx.w - w } else { 0.0 };
                        Rect::new(x, step * i as f32, w, step)
                    };
                    out.push(Item::rect(r, colors[(i + cx.beat.bar.rem_euclid(3) as usize) % 3]));
                }
                stage.area = rest;
            }
            // Pelangi setengah lingkaran di bawah busur katanya.
            1 => {
                let base = short * if cx.wide() { 0.34 } else { 0.4 };
                for i in 0..4 {
                    let r = base * (1.0 - 0.24 * i as f32) * pop(i);
                    out.push(Item::circle(
                        cx.w / 2.0,
                        cx.h,
                        r,
                        [s.first, s.back, s.second, s.ink][i],
                    ));
                }
                stage.area = Rect::new(area.x, area.y, area.w, cx.h - base * 1.12 - area.y);
            }
            // Deret modul berputar di tepi bawah.
            2 => {
                for i in 0..count {
                    let n = i as u64;
                    let back = (hash(view.seed, n + 20) % 3) as usize;
                    let r = Rect::new(cell * i as f32, cx.h - cell, cell + 0.5, cell);
                    let form = hash(view.seed, n + 40);
                    let step = if i % 3 == 0 {
                        cx.beat.stepped()
                    } else {
                        cx.beat.bar.rem_euclid(4) as f32
                    };
                    module(
                        out,
                        r,
                        form,
                        step,
                        colors[back],
                        [s.second, s.back, s.first][back],
                        pop(i),
                    );
                }
                stage.area = above;
            }
            // Dua seperempat lingkaran raksasa di sudut yang kosong.
            3 => {
                let far = if forms::lean(view) > 0.0 { cx.w } else { 0.0 };
                let r = short * if cx.portrait { 0.1 } else { 0.36 };
                for (i, (x, y)) in [(far, 0.0), (cx.w - far, cx.h)].into_iter().enumerate() {
                    out.push(Item::circle(x, y, r * pop(i), colors[i]));
                    out.push(Item::circle(x, y, r * 0.55 * pop(i + 2), s.back));
                    out.push(Item::circle(x, y, r * 0.28 * pop(i + 4), s.ink));
                }
            }
            // Kipas seperempat lingkaran sepusat di satu sisi.
            4 => {
                let (panel, rest) = forms::split(cx, area, 0.32, side);
                let (x, y) = if cx.portrait {
                    (0.0, if panel.y > 1.0 { cx.h } else { 0.0 })
                } else {
                    (if panel.x > 1.0 { cx.w } else { 0.0 }, cx.h)
                };
                let reach = if cx.portrait { panel.h } else { panel.w };
                for i in 0..5 {
                    let color = [s.first, s.ink, s.second, s.back, s.first][i];
                    let r = reach * (1.0 - 0.2 * i as f32) * pop(i);
                    out.push(Item::circle(x, y, r, color));
                }
                stage.area = rest;
            }
            // Batang tengah dengan bola yang naik turun.
            5 => {
                let thick = short * 0.02;
                let y = area.y + area.h * (1.0 - pop(0).min(1.0));
                if cx.portrait {
                    out.push(Item::rect(
                        Rect::new(
                            0.0,
                            area.center().1 - thick / 2.0,
                            cx.w * pop(0).min(1.0),
                            thick,
                        ),
                        s.first,
                    ));
                } else {
                    out.push(Item::rect(
                        Rect::new(cx.w / 2.0 - thick / 2.0, y, thick, cx.h),
                        s.first,
                    ));
                    let hop = (std::f32::consts::PI * cx.beat.phase).sin();
                    out.push(Item::circle(
                        cx.w / 2.0,
                        area.bottom() - hop * short * 0.1,
                        thick * 1.6,
                        s.second,
                    ));
                }
            }
            // Papan catur di satu sisi.
            6 => {
                let (panel, rest) = forms::split(cx, area, 0.24, -side);
                let (columns, rows) = if cx.portrait { (8, 3) } else { (3, 6) };
                let (w, h) = (panel.w / columns as f32, panel.h / rows as f32);
                for row in 0..rows {
                    for column in 0..columns {
                        if (row + column + cx.beat.beat.rem_euclid(2) as usize).is_multiple_of(2) {
                            let grow = pop(row + column).min(1.0);
                            let (x, y) = (
                                panel.x + w * (column as f32 + 0.5),
                                panel.y + h * (row as f32 + 0.5),
                            );
                            let half = (w * grow / 2.0 + 0.3, h * grow / 2.0 + 0.3);
                            out.push(Item::shape(
                                kind::RECT,
                                (x, y),
                                half,
                                colors[(row * columns + column) % 3],
                            ));
                        }
                    }
                }
                stage.area = rest;
            }
            // Deret segitiga seperti pegunungan.
            7 => {
                for i in 0..count {
                    let tall = cell * (0.55 + 0.45 * random(view.seed, i as u64 + 60)) * pop(i);
                    let at = (cell * (i as f32 + 0.5), cx.h - tall / 2.0);
                    out.push(Item::shape(
                        kind::TRIANGLE,
                        at,
                        (cell / 2.0, tall / 2.0),
                        colors[i % 3],
                    ));
                }
                stage.area = above;
            }
            // Dua segitiga siku di sudut yang berhadapan.
            8 => {
                let r = short * 0.2;
                let way = view.sign(400);
                for (i, x) in
                    [if way > 0.0 { 0.0 } else { cx.w }, if way > 0.0 { cx.w } else { 0.0 }]
                        .into_iter()
                        .enumerate()
                {
                    let y = if i == 0 { 0.0 } else { cx.h };
                    let size = r * pop(i * 2);
                    out.push(
                        Item::shape(kind::RECT, (x, y), (size, size), colors[i])
                            .rotate(std::f32::consts::FRAC_PI_4),
                    );
                }
                stage.area = area.inset(area.w * 0.03, area.h * 0.04);
            }
            // Satu bentuk raksasa di panel berwarna.
            9 => {
                let (panel, rest) = forms::split(cx, area, 0.34, -side);
                out.push(Item::rect(forms::arriving(cx, panel, pop(0).min(1.0)), s.first));
                let (x, y) = panel.center();
                let size = panel.w.min(panel.h) * 0.4 * pop(2);
                let fore = if s.second == s.first { s.ink } else { s.second };
                let shape = match hash(view.seed, 70) % 4 {
                    0 => Item::shape(kind::QUARTER, (x, y), (size, size), fore),
                    1 => Item::shape(kind::HALF, (x, y), (size, size), fore),
                    2 => Item::shape(kind::TRIANGLE, (x, y), (size, size), fore),
                    _ => Item::ring(x, y, size, size * 0.4, fore),
                };
                out.push(shape.rotate(turns(0)));
                out.push(Item::circle(x, y, size * 0.2, s.ink));
                stage.area = rest;
            }
            // Bola-bola yang memantul bergantian.
            10 => {
                for i in 0..count {
                    let own = (cx.beat.beat + i as i64).rem_euclid(2) == 0;
                    let hop = if own { (std::f32::consts::PI * cx.beat.phase).sin() } else { 0.0 };
                    let r = cell * 0.3 * pop(i);
                    let at = (cell * (i as f32 + 0.5), cx.h - r - cell * 0.28 * hop);
                    out.push(Item::circle(at.0, at.1, r, colors[i % 3]));
                }
                stage.area = above;
            }
            // Batang mendatar yang memanjang mengikuti ketukan.
            11 => {
                let (panel, rest) = forms::split(cx, area, 0.26, side);
                let rows = 6;
                let step = panel.h / rows as f32;
                for i in 0..rows {
                    let lit = i as i64 == cx.beat.beat.rem_euclid(rows as i64);
                    let share =
                        0.3 + 0.5 * random(view.seed, i as u64 + 80) + if lit { 0.2 } else { 0.0 };
                    let w = panel.w * share * pop(i);
                    let x = if panel.x > 1.0 { cx.w - w } else { 0.0 };
                    out.push(Item::rect(
                        Rect::new(x, panel.y + step * i as f32, w, step * 0.72),
                        colors[i % 3],
                    ));
                }
                stage.area = rest;
            }
            // Cincin dan palang bergantian di garis tengah.
            _ => {
                let size = cx.h * 0.085;
                let n = ((cx.w / (size * 3.0)) as usize).max(3);
                let step = cx.w / n as f32;
                for i in 0..n {
                    let at = (step * (i as f32 + 0.5), area.center().1);
                    let color = colors[i % 3];
                    let r = size * pop(i);
                    match i % 3 {
                        0 => out.push(Item::ring(at.0, at.1, r, r * 0.4, color)),
                        1 => out.push(
                            Item::shape(kind::HALF, at, (r, r), color).rotate(turns(i as i64)),
                        ),
                        _ => out.push(
                            Item::shape(kind::TRIANGLE, at, (r, r), color).rotate(turns(i as i64)),
                        ),
                    }
                }
            }
        }
        stage
    }
}

impl Theme for Geometric {
    fn transition(&self, cx: &Cx, view: &View) -> Transition {
        let reveal = match engine::pick(cx.seed ^ 41, view.index, 6) {
            0 => Reveal::Tiles,
            1 => Reveal::Circle(cx.w * random(view.seed, 8), cx.h),
            2 => Reveal::Strips(5.0),
            3 => Reveal::Triangle,
            4 => Reveal::Slant(0.785),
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
        match composition(view) {
            0 => self.modules(cx, view, s, out),
            1 => self.sun(cx, view, s, out),
            2 => self.blocks(cx, view, s, out),
            3 => self.diagonal(cx, view, s, out),
            4 => self.target(cx, view, s, out),
            own => {
                let look = &LOOKS[(own - OWN) % LOOKS.len()];
                let decor = if forms::crowded(view) { 2 } else { look.decor };
                let stage = self.decor(decor, cx, view, s, out);
                let how = MOTIONS[view.motion % MOTIONS.len()];
                forms::recite(out, cx, view, look, &stage, (how, 0.0));
            }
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
