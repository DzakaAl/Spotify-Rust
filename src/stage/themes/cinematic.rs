//! Sinema modernis: judul film dari bilah dan huruf. Hitam putih dengan satu warna sorot,
//! bidang keras yang menyapu, hitung mundur, lubang film, dan ruang kosong lebar.
use crate::stage::{
    draw::{Affine, Clip, Color, Item, Post, Rect, alpha, ease, hex, kind},
    engine::{self, Cx, Reveal, Theme, Transition, View},
    forms::{self, Dress, Enter, Look, Stage},
    layout::{Fit, Ink, Label, fit, letters, tracked},
    score::Section,
    text::Face,
};
use std::f32::consts::FRAC_PI_2;

const BLACK: Color = hex(0x0a0a0b);
const WHITE: Color = hex(0xf0ede6);
const GREY: Color = hex(0x9a9a9c);
const AMBER: Color = hex(0xf6b51e);

/// Cara satu baris digantikan: 0 terbang melewati layar, 1 sapuan kamera, 2 potong keras,
/// selebihnya bilah dan bidang.
fn cut(cx: &Cx, index: usize) -> usize {
    engine::pick(cx.seed ^ 21, index, 6)
}

/// Lima gerakan kata: tegas seperti potongan film.
const MOTIONS: [Enter; 5] = [Enter::Slide, Enter::Block, Enter::Type, Enter::Flip, Enter::Gather];

const fn look(
    form: forms::Form,
    faces: (Face, Face),
    dress: Dress,
    max: f32,
    track: f32,
    decor: usize,
) -> Look {
    Look { form, faces, upper: true, dress, max, track, decor }
}

const BROAD: (Face, Face) = (Face::Expanded, Face::Expanded);
const THIN: (Face, Face) = (Face::InterThin, Face::Expanded);
const HEAVY: (Face, Face) = (Face::Archivo, Face::Archivo);
const LIGHT: (Face, Face) = (Face::Manrope, Face::Archivo);

/// Nomor susunan yang menampilkan satu kata besar bergantian.
const SOLO: usize = 5;

const LOOKS: [Look; forms::LOOKS] = [
    look(forms::center, BROAD, Dress::Plain, 0.19, 0.0, 0),
    look(forms::ribbon, THIN, Dress::Plain, 0.2, 0.22, 1),
    look(forms::axis, THIN, Dress::Plain, 0.2, 0.0, 10),
    look(forms::corner, BROAD, Dress::Plain, 0.2, 0.0, 2),
    look(forms::grow, HEAVY, Dress::Plain, 0.5, 0.0, 11),
    look(forms::center, HEAVY, Dress::Plain, 0.2, 0.0, 1),
    look(forms::edges, HEAVY, Dress::Plain, 0.3, 0.0, 12),
    look(forms::stairs, BROAD, Dress::Plain, 0.2, 0.0, 10),
    look(forms::tilt, HEAVY, Dress::Plain, 0.26, 0.0, 9),
    look(forms::standing, BROAD, Dress::Plain, 0.24, 0.0, 4),
    look(forms::grid, LIGHT, Dress::Ruled, 0.15, 0.04, 5),
    look(forms::poles, THIN, Dress::Plain, 0.21, 0.0, 6),
    look(forms::zigzag, BROAD, Dress::Boxed, 0.2, 0.0, 1),
    look(forms::shrink, HEAVY, Dress::Plain, 0.5, 0.0, 3),
    look(forms::lead, BROAD, Dress::Plain, 0.45, 0.0, 7),
    look(forms::two_columns, LIGHT, Dress::Plain, 0.17, 0.0, 11),
    look(forms::tail, THIN, Dress::Plain, 0.45, 0.0, 8),
    look(forms::left, HEAVY, Dress::Plain, 0.26, 0.0, 2),
    look(forms::right, THIN, Dress::Marked, 0.2, 0.0, 0),
    look(forms::three_columns, BROAD, Dress::Plain, 0.14, 0.0, 9),
];

/// Tinggi bilah hitam atas dan bawah.
fn bar(cx: &Cx) -> f32 {
    // Pembuka dan penutup berbingkai sempit, refrein membuka lebar.
    let share = match cx.section {
        // Dua panel bertumpuk butuh tingginya, jadi bilahnya selalu tipis.
        _ if cx.stacked => 0.4,
        Section::Opening => 1.8,
        Section::Outro => 1.45,
        Section::Chorus => 0.55,
        _ => 1.0,
    };
    share
        * if cx.portrait {
            cx.h * 0.075
        } else {
            ((cx.h - cx.w / 2.39) / 2.0).clamp(cx.h * 0.06, cx.h * 0.13)
        }
}

fn frame(cx: &Cx) -> Rect {
    if cx.wide() {
        return Rect::new(cx.w * 0.05, cx.h * 0.11, cx.w * 0.9, cx.h * 0.78);
    }
    let bar = bar(cx).max(cx.h * 0.045);
    Rect::new(cx.w * 0.06, bar + cx.h * 0.05, cx.w * 0.88, cx.h - 2.0 * bar - cx.h * 0.1)
}

pub struct Cinematic;

impl Cinematic {
    /// Bilah dan bidang di sekitar kata; yang memakan tempat menyempitkan bidang katanya.
    fn decor(&self, kind_of: usize, cx: &Cx, view: &View, out: &mut Vec<Item>) -> Stage {
        let area = frame(cx);
        let open = ease::out_expo(view.age / 620.0);
        let p = ease::clamp(view.age / view.len());
        let side = view.sign(2);
        let short = cx.w.min(cx.h);
        let mut stage = Stage { area, ink: WHITE, mark: AMBER, plate: AMBER, on_plate: BLACK };
        let hit = cx.beat.hit() * cx.energy;
        match kind_of {
            // Bilah tak sama tebal yang turun dari atas dan naik dari bawah.
            0 => {
                for i in 0..6u64 {
                    let w = cx.w * (0.012 + 0.03 * view.random(i + 100));
                    let x = cx.w * (i as f32 + 0.2 + 0.5 * view.random(i + 110)) / 6.0;
                    let lag = ease::out_expo((view.age - i as f32 * 60.0) / 560.0);
                    let h =
                        area.y + area.h * (0.08 + 0.15 * view.random(i + 120)) * (1.0 + hit * 0.3);
                    let y = if i % 2 == 0 { h * lag - cx.h } else { cx.h - h * lag };
                    let color = if i as i64 == cx.beat.bar.rem_euclid(6) { AMBER } else { WHITE };
                    out.push(Item::rect(Rect::new(x, y, w, cx.h), color));
                }
                stage.area = area.inset(0.0, area.h * 0.25);
            }
            // Garis cakrawala dengan balok yang menempuh lamanya baris.
            1 => {
                let thick = (3.0 * cx.u).max(1.0);
                let y = area.bottom() - thick;
                out.push(Item::rect(Rect::new(area.x, y, area.w * open, thick), WHITE));
                let block = short * 0.035;
                let x = area.x + (area.w - block * 2.0) * p;
                out.push(Item::rect(Rect::new(x, y - block, block * 2.0, block), AMBER));
                stage.area = Rect::new(area.x, area.y, area.w, area.h - block * 2.2);
            }
            // Hitung mundur di panel samping.
            2 => {
                let (panel, rest) = forms::split(cx, area, 0.34, side);
                let (x, y) = panel.center();
                let r = panel.w.min(panel.h) * 0.4 * open;
                out.push(Item::circle(x, y, r, WHITE));
                let angle = (cx.beat.beat as f32 + cx.beat.phase) * FRAC_PI_2;
                let hand = Rect::new(x, y - r * 0.04, r, r * 0.08);
                out.push(Item::rect(hand, BLACK).transform(&Affine::around(
                    (x, y),
                    angle,
                    1.0,
                    1.0,
                )));
                out.push(Item::circle(x, y, r * 0.5, AMBER));
                out.push(Item::ring(x, y, r * 0.78, r * 0.03, BLACK));
                stage.area = rest;
            }
            // Sorot: baji cahaya dari sudut.
            3 => {
                let (panel, rest) = forms::split(cx, area, 0.3, side);
                let sweep = 0.35 + 0.12 * p + 0.02 * hit;
                for (i, color) in [AMBER, WHITE].into_iter().enumerate() {
                    let r = forms::arriving(cx, panel, open);
                    let angle = sweep + i as f32 * 0.3;
                    let (sin, cos) = angle.sin_cos();
                    let clip = if cx.portrait {
                        Clip::Half(sin, cos, cx.w * sin * 0.6 + (panel.y + panel.h * 0.5) * cos)
                    } else {
                        Clip::Half(
                            cos * 0.6,
                            sin,
                            (panel.x + panel.w * 0.5) * cos * 0.6 + cx.h * sin * 0.4,
                        )
                    };
                    out.push(Item::rect(r, color).clipped(clip));
                }
                stage.area = rest;
            }
            // Pita film berlubang yang berjalan.
            4 => {
                let (strip, rest) = forms::split(cx, area, 0.11, -side);
                out.push(Item::rect(forms::arriving(cx, strip, open), WHITE));
                let (long, across) = if cx.portrait { (cx.w, strip.h) } else { (cx.h, strip.w) };
                let step = across * 0.75;
                let travel = (view.age * 0.06 * cx.u + cx.beat.stepped() * step).rem_euclid(step);
                let mut at = travel - step;
                while at < long {
                    let (w, h) = (across * 0.42, step * 0.5);
                    let r = if cx.portrait {
                        Rect::new(at, strip.y + (across - w) / 2.0, h, w)
                    } else {
                        Rect::new(strip.x + (across - w) / 2.0, at, w, h)
                    };
                    out.push(Item::rect(r, BLACK));
                    at += step;
                }
                stage.area = rest;
            }
            // Sudut bingkai bidik.
            5 => {
                let (long, thick) = (short * 0.1 * open, (5.0 * cx.u).max(1.0));
                for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    let flat = Rect::new(
                        area.x + (area.w - long) * x,
                        area.y + (area.h - thick) * y,
                        long,
                        thick,
                    );
                    let tall = Rect::new(
                        area.x + (area.w - thick) * x,
                        area.y + (area.h - long) * y,
                        thick,
                        long,
                    );
                    out.push(Item::rect(flat, AMBER));
                    out.push(Item::rect(tall, AMBER));
                }
                stage.area = area.inset(short * 0.05, short * 0.05);
            }
            // Piringan sorot di sudut yang kosong; di bidang sempit celahnya ada di tengah.
            6 => {
                let slim = forms::narrow(area);
                let r = if slim { area.h * 0.075 } else { (short * 0.27).min(cx.w * 0.15) } * open;
                let far = if forms::lean(view) > 0.0 { 0.84 } else { 0.16 };
                for (x, y, color) in [(far, 0.2, AMBER), (1.0 - far, 0.82, alpha(WHITE, 0.16))] {
                    let y = if slim { area.center().1 } else { cx.h * y };
                    out.push(Item::circle(cx.w * x, y, r * (1.0 + 0.04 * hit), color));
                }
                stage.mark = WHITE;
            }
            // Bidang putih penuh: warna terbalik.
            7 => {
                let r = Rect::new(0.0, area.y - cx.h * 0.03, cx.w * open, area.h + cx.h * 0.06);
                let x = if side > 0.0 { 0.0 } else { cx.w - r.w };
                out.push(Item::rect(Rect::new(x, r.y, r.w, r.h), WHITE));
                let edge = short * 0.03;
                out.push(Item::rect(Rect::new(x, r.bottom() - edge, r.w, edge), AMBER));
                (stage.ink, stage.mark) = (BLACK, BLACK);
                stage.area = Rect::new(area.x, area.y, area.w, area.h - edge);
            }
            // Garis-garis yang makin rapat menuju tepi bawah.
            8 => {
                let zone = area.h * 0.2;
                for i in 0..7 {
                    let k = i as f32 / 7.0;
                    let y = area.bottom() - zone * (1.0 - k * k);
                    let thick = zone * (0.02 + 0.07 * k);
                    let lag = ease::out_expo((view.age - i as f32 * 50.0) / 600.0);
                    let color = if i as i64 == cx.beat.beat.rem_euclid(7) { AMBER } else { WHITE };
                    out.push(Item::rect(Rect::new(area.x, y, area.w * lag, thick), color));
                }
                stage.area = Rect::new(area.x, area.y, area.w, area.h - zone * 1.25);
            }
            // Bidang kuning penuh.
            9 => {
                let r = Rect::new(0.0, cx.h * (1.0 - open) / 2.0, cx.w, cx.h * open);
                out.push(Item::rect(r, AMBER));
                (stage.ink, stage.mark) = (BLACK, BLACK);
                (stage.plate, stage.on_plate) = (BLACK, WHITE);
            }
            // Penggaris waktu di bawah.
            10 => {
                let count = 48;
                let step = area.w / count as f32;
                for i in 0..=count {
                    let long = i % 4 == 0;
                    let h = short * if long { 0.045 } else { 0.02 };
                    let done = i as f32 / count as f32 <= p;
                    let r = Rect::new(
                        area.x + step * i as f32,
                        area.bottom() - h * open,
                        (3.0 * cx.u).max(1.0),
                        h * open,
                    );
                    out.push(Item::rect(r, if done { AMBER } else { alpha(WHITE, 0.45) }));
                }
                stage.area = Rect::new(area.x, area.y, area.w, area.h - short * 0.08);
            }
            // Bilah tegak dengan tinggi berbeda di satu sisi.
            11 => {
                let (panel, rest) = forms::split(cx, area, 0.26, side);
                let count = 5;
                for i in 0..count {
                    let lag = ease::out_expo((view.age - i as f32 * 70.0) / 600.0);
                    let reach =
                        (0.35 + 0.65 * view.random(i as u64 + 130)) * lag * (0.94 + 0.06 * hit);
                    let color = if i as i64 == cx.beat.beat.rem_euclid(count as i64) {
                        AMBER
                    } else {
                        WHITE
                    };
                    let r = if cx.portrait {
                        let step = panel.h / count as f32;
                        let w = cx.w * reach;
                        let x = if side > 0.0 { 0.0 } else { cx.w - w };
                        Rect::new(x, panel.y + step * i as f32, w, step * 0.62)
                    } else {
                        let step = panel.w / count as f32;
                        let h = cx.h * reach;
                        Rect::new(panel.x + step * (i as f32 + 0.19), cx.h - h, step * 0.62, h)
                    };
                    out.push(Item::rect(r, color));
                }
                stage.area = rest;
            }
            // Bilah lebar di tengah, di antara dua baris.
            _ => {
                let h = cx.h * 0.1;
                let y = area.center().1 - h / 2.0;
                let w = cx.w * open;
                out.push(Item::rect(Rect::new(0.0, y, w * 0.64, h), AMBER));
                out.push(Item::rect(Rect::new(cx.w - w * 0.3, y, w * 0.3, h), WHITE));
                stage.mark = WHITE;
            }
        }
        stage
    }

    /// Kata yang sedang dinyanyikan raksasa di tengah, baris lengkapnya sebagai takarir.
    fn current(&self, cx: &mut Cx, view: &View, how: usize, out: &mut Vec<Item>) {
        let full = frame(cx);
        let now = view.shot.words.iter().rposition(|w| w.at <= view.age + 100.0).unwrap_or(0);
        let tokens = engine::tokens(cx, view, |_| (Face::Expanded, true));
        let stage = Rect::new(full.x, full.y, full.w, full.h * 0.68);
        let options = Fit { rows: 1, max: cx.h * 0.6, ..Fit::default() };
        if let (Some(word), Some(token)) = (view.shot.words.get(now), tokens.get(now)) {
            let mut big = fit(std::slice::from_ref(token), stage, options);
            // Kata pertama langsung bergerak begitu barisnya tampil.
            let begin = if now == 0 { 0.0 } else { word.at - 100.0 };
            let since = (view.age - begin).max(0.0);
            let q = ease::out_expo(since / view.pace(380.0));
            for placed in big.iter_mut() {
                let pivot = placed.ink().center();
                let from = out.len();
                letters(out, &placed.word, Ink::of(placed, WHITE), None, |_, _| {});
                // Lima cara kata berikutnya menggantikan yang sekarang.
                let rest = 1.0 - q;
                let turn = match how {
                    0 => Affine::around(pivot, 0.0, 1.0 + 0.6 * rest, 1.0 + 0.6 * rest),
                    1 => Affine::moved(view.sign(410) * cx.w * 0.5 * rest, 0.0),
                    2 => Affine::around(pivot, 0.0, 1.0, q.max(0.01)),
                    3 => Affine::around(pivot, 0.0, q.max(0.01), 1.0),
                    _ => Affine::moved(0.0, stage.h * 0.4 * rest),
                };
                crate::stage::draw::transform_from(out, from, &turn);
            }
        }
        let caption =
            Rect::new(full.x + full.w * 0.02, full.y + full.h * 0.72, full.w * 0.96, full.h * 0.28);
        let small: Vec<_> = engine::tokens(cx, view, |_| (Face::Manrope, true))
            .iter()
            .map(|t| tracked(t, 0.06))
            .collect();
        // Takarir harus terbaca di ponsel, jadi cukup besar di bingkai tegak.
        let share = if cx.portrait { 0.062 } else { 0.052 };
        let options = Fit { space: 0.4, leading: 0.4, max: cx.tall() * share, ..Fit::default() };
        for placed in fit(&small, caption, options) {
            if view.word(placed.index, 200.0).is_some() {
                let color = if placed.index == now { AMBER } else { GREY };
                letters(out, &placed.word, Ink::of(&placed, color), Some(placed.index), |_, _| {});
            }
        }
    }
}

impl Theme for Cinematic {
    fn transition(&self, cx: &Cx, view: &View) -> Transition {
        let (ms, reveal) = match cut(cx, view.index) {
            0 => (460.0, Reveal::Cut),
            1 => (340.0, Reveal::Cut),
            2 => (1.0, Reveal::Cut),
            3 => (480.0, Reveal::Wipe(u8::from(view.sign(35) > 0.0), AMBER, 0.2)),
            4 => (460.0, Reveal::Open(view.sign(36) > 0.0)),
            _ => (520.0, Reveal::Strips(5.0)),
        };
        Transition { ms, reveal, old_on_top: reveal == Reveal::Cut }
    }

    fn partner(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), BLACK));
        let short = cx.w.min(cx.h);
        let p = ease::clamp(view.age / view.len());
        let open = ease::out_cubic(view.age / 900.0);
        let side = view.sign(71);
        let kind =
            if view.shot.silent { 1 + view.index % 2 } else { cx.choose(view.index, &[0, 1, 2]) };
        match kind {
            // Kata utama raksasa yang lewat, separuhnya di atas bidang kuning.
            0 => {
                let r = Rect::new(0.0, cx.h * 0.5, cx.w * open, cx.h * 0.5);
                out.push(Item::rect(r, AMBER));
                let text = forms::hero_text(view).to_uppercase();
                let shaped = cx.fonts.word(Face::Expanded, &text);
                let size = cx.h * 0.62;
                let x = cx.w / 2.0 - shaped.width * size / 2.0 + side * cx.w * (0.22 - 0.44 * p);
                for (color, clip) in [
                    (WHITE, Clip::Half(0.0, 1.0, cx.h * 0.5)),
                    (BLACK, Clip::Half(0.0, -1.0, -cx.h * 0.5)),
                ] {
                    let pen = Ink { x, y: cx.h / 2.0 + size * 0.36, size, color, tracking: 0.0 };
                    letters(out, &shaped, pen, None, |_, item| item.clip = clip);
                }
            }
            // Bilah-bilah dengan kecepatan berbeda.
            1 => {
                for i in 0..9u64 {
                    let step = cx.h / 9.0;
                    let w = cx.w * (0.2 + 0.5 * view.random(i + 110));
                    let speed = 0.08 + 0.22 * view.random(i + 120);
                    let travel = (view.age * speed * cx.u + view.random(i + 130) * cx.w)
                        .rem_euclid(cx.w + w);
                    let x = if i % 2 == 0 { travel - w } else { cx.w - travel };
                    let h = step * (0.15 + 0.6 * view.random(i + 140)) * open;
                    let lit = i as i64 == cx.beat.beat.rem_euclid(9);
                    let color = if lit { AMBER } else { WHITE };
                    out.push(Item::rect(Rect::new(x, step * i as f32, w, h), color));
                }
            }
            // Bidikan lensa: cincin tipis, garis silang, dan sapuan hitung mundur.
            _ => {
                let (x, y) = (cx.w / 2.0, cx.h / 2.0);
                let thick = (2.0 * cx.u).max(1.0);
                let short = short * if cx.wide() { 1.3 } else { 1.0 };
                out.push(Item::circle(x, y, short * 0.2 * open, AMBER));
                for (i, share) in [0.36, 0.27, 0.08].into_iter().enumerate() {
                    let r = short
                        * share
                        * (0.9 + 0.1 * open)
                        * (1.0 + 0.02 * cx.beat.hit() * i as f32);
                    out.push(Item::ring(x, y, r, thick * (1.0 + i as f32), alpha(WHITE, 0.55)));
                }
                out.push(Item::rect(
                    Rect::new(x - cx.w * 0.5 * open, y - thick / 2.0, cx.w * open, thick),
                    alpha(GREY, 0.6),
                ));
                out.push(Item::rect(
                    Rect::new(x - thick / 2.0, y - cx.h * 0.5 * open, thick, cx.h * open),
                    alpha(GREY, 0.6),
                ));
                let angle = (cx.beat.beat as f32 + cx.beat.phase) * std::f32::consts::FRAC_PI_2;
                let (sin, cos) = angle.sin_cos();
                let reach = short * 0.36;
                out.push(
                    Item::rect(
                        Rect::new(
                            x + cos * reach / 2.0 - reach / 2.0,
                            y + sin * reach / 2.0 - thick * 2.0,
                            reach,
                            thick * 4.0,
                        ),
                        WHITE,
                    )
                    .rotate(angle),
                );
            }
        }
    }

    fn crosser(&self, cx: &Cx, _: &View, at: (f32, f32), radius: f32) -> Vec<Item> {
        let long = radius * 6.0 * (1.0 + 0.2 * cx.beat.downbeat());
        let bar = |w: f32, h: f32, y: f32, color| {
            Item::shape(kind::RECT, (at.0, at.1 + y), (w / 2.0, h / 2.0), color)
        };
        vec![
            bar(long, radius * 0.5, 0.0, AMBER),
            bar(long * 0.6, radius * 0.16, radius * 0.5, WHITE),
        ]
    }

    fn seam(&self, _: &View) -> (Color, f32, bool) {
        (BLACK, 20.0, false)
    }

    fn draw(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let over = view.exit > 0.0 && cut(cx, view.index + 1) < 3;
        if !over {
            out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), BLACK));
        }
        let from = out.len();
        let look = &LOOKS[view.look % LOOKS.len()];
        let decor = if forms::crowded(view) { 1 } else { look.decor };
        let stage = self.decor(decor, cx, view, out);
        // Baris panjang butuh seluruh bidangnya.
        if view.look == SOLO && view.shot.words.len() <= 18 && !view.shot.silent {
            self.current(cx, view, view.motion, out);
        } else {
            forms::recite(out, cx, view, look, &stage, (MOTIONS[view.motion % 5], 0.0));
        }
        // Kamera mendekat pelan selama barisnya, dan tersentak sedikit di ketukan pertama.
        let push = 0.985 + 0.02 * ease::clamp(view.age / view.len());
        let kick = 0.012 * cx.beat.downbeat() * cx.energy;
        engine::camera(cx, out, from, push + kick, 0.0, (0.0, 0.0));
        if over {
            match cut(cx, view.index + 1) {
                0 => {
                    let q = ease::in_cubic(view.exit);
                    engine::camera(cx, out, from, 1.0 + 4.0 * q, 0.0, (0.0, 0.0));
                    for item in out.iter_mut().skip(from) {
                        item.soft += q * 40.0 * cx.u;
                        item.color[3] *= 1.0 - ease::out_cubic(view.exit);
                    }
                }
                1 => {
                    let q = ease::in_cubic(view.exit);
                    let side = view.sign(34);
                    for item in out.iter_mut().skip(from) {
                        item.center[0] -= side * q * cx.w;
                        item.blur = [cx.w * 0.14 * view.exit, 0.0];
                        item.color[3] *= 1.0 - q;
                    }
                }
                _ => out.truncate(from),
            }
        }
    }

    fn bands(&self, cx: &Cx) -> (f32, f32) {
        (bar(cx), bar(cx))
    }

    fn overlay(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let bar = bar(cx);
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, bar), BLACK));
        out.push(Item::rect(Rect::new(0.0, cx.h - bar, cx.w, bar), BLACK));
        // Keterangan seperti papan klaket, kalau bilahnya cukup tinggi.
        let size = 22.0 * cx.u * if cx.portrait { 1.15 } else { 1.0 };
        if bar < size * 2.0 {
            return;
        }
        let y = cx.h - bar / 2.0 + size * 0.36;
        let label = |text, color| Label { face: Face::Archivo, size, color, tracking: 0.08, text };
        let scene = format!("{:03}", view.index + 1);
        let x = cx.w * 0.06;
        engine::label(cx, out, label(&scene, AMBER), (x, y), 0.0, cx.w * 0.2);
        let time = (view.shot.start + view.age).max(0.0) as u64;
        let (minutes, seconds) = (time / 60_000, time / 1_000 % 60);
        let code = format!("{minutes:02}:{seconds:02}:{:02}", time % 1_000 * 24 / 1_000);
        engine::label(cx, out, label(&code, WHITE), (cx.w - x, y), 1.0, cx.w * 0.3);
    }

    fn post(&self, cx: &Cx, view: &View) -> Post {
        let mut post = Post { grain: 0.06, vignette: 0.16, ..Post::default() };
        match view.shot.section {
            Section::Outro | Section::Break => post.vignette = 0.3,
            _ => {}
        }
        // Sapuan kamera mengaburkan seluruh bingkai sesaat.
        if view.index > 0 && cut(cx, view.index) == 1 {
            let p = view.age / 340.0;
            if (0.0..1.0).contains(&p) {
                post.whip = [(1.0 - p) * (1.0 - p) * 60.0 * cx.u, 0.0];
            }
        }
        if view.chorus() {
            let jolt = cx.beat.downbeat() * 7.0 * cx.u;
            post.shake = [0.0, jolt];
        }
        post
    }
}
