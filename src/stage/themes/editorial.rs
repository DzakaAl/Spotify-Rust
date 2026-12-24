//! Editorial: majalah mode berkisi. Bodoni raksasa rata sisi dipasangkan dengan huruf tanpa
//! kait yang tebal, bidang warna tegas, nomor halaman besar, dan garis tebal-tipis.
use crate::stage::{
    draw::{Affine, Clip, Color, Item, Post, Rect, alpha, ease, hex},
    engine::{self, Cx, Reveal, Theme, Transition, View},
    forms::{self, Dress, Enter, Look, Stage},
    layout::{Ink, Label, letters},
    score::Section,
    text::Face,
};

const IVORY: Color = hex(0xf0e9dc);
const WARM: Color = hex(0xf8f4ea);
const BLACK: Color = hex(0x0f0c0b);
const BURGUNDY: Color = hex(0x7a1429);
const BLUSH: Color = hex(0xe8b9ae);

struct Scheme {
    back: Color,
    ink: Color,
    accent: Color,
}

fn scheme(view: &View) -> Scheme {
    let roll = view.random(1);
    let (back, ink, accent) = match view.shot.section {
        Section::Chorus if roll < 0.6 => (BURGUNDY, WARM, BLUSH),
        Section::Chorus => (BLUSH, BLACK, BURGUNDY),
        Section::Opening | Section::Break => (IVORY, BLACK, BURGUNDY),
        Section::Bridge => (BLACK, IVORY, BLUSH),
        Section::Outro => (BLACK, IVORY, BLUSH),
        Section::Verse if roll < 0.55 => (IVORY, BLACK, BURGUNDY),
        Section::Verse if roll < 0.75 => (BLUSH, BLACK, BURGUNDY),
        Section::Verse => (BLACK, IVORY, BLUSH),
    };
    Scheme { back, ink, accent }
}

/// Lima gerakan kata: tenang seperti halaman yang dibuka.
const MOTIONS: [Enter; 5] = [Enter::Rise, Enter::Wipe, Enter::Drop, Enter::Zoom, Enter::Gather];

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

const ROMAN: (Face, Face) = (Face::Bodoni, Face::BodoniItalic);
const ITALIC: (Face, Face) = (Face::InstrumentItalic, Face::Bodoni);
/// Serif raksasa di antara huruf tanpa kait yang tebal.
const MIXED: (Face, Face) = (Face::Grotesk, Face::BodoniItalic);
const SANS: (Face, Face) = (Face::BodoniItalic, Face::Grotesk);

const LOOKS: [Look; forms::LOOKS] = [
    look(forms::left, ROMAN, false, Dress::Plain, 0.3, 0),
    look(forms::lead, ROMAN, false, Dress::Plain, 0.62, 1),
    look(forms::two_columns, MIXED, false, Dress::Plain, 0.24, 6),
    look(forms::grow, ROMAN, false, Dress::Plain, 0.6, 12),
    look(forms::poles, ITALIC, false, Dress::Plain, 0.3, 2),
    look(forms::stairs, ROMAN, false, Dress::Ruled, 0.3, 10),
    look(forms::axis, SANS, false, Dress::Plain, 0.27, 5),
    look(forms::standing, ROMAN, false, Dress::Plain, 0.3, 1),
    look(forms::edges, ROMAN, false, Dress::Plain, 0.36, 4),
    look(forms::corner, MIXED, false, Dress::Plain, 0.27, 3),
    look(forms::zigzag, ITALIC, false, Dress::Boxed, 0.27, 6),
    look(forms::left, (Face::Instrument, Face::InstrumentItalic), false, Dress::Plain, 0.25, 7),
    look(forms::grid, MIXED, false, Dress::Plain, 0.22, 8),
    look(forms::shrink, ROMAN, true, Dress::Plain, 0.55, 5),
    look(forms::tail, SANS, false, Dress::Plain, 0.6, 9),
    look(forms::full, ROMAN, false, Dress::Plain, 0.4, 11),
    look(forms::pulse, MIXED, false, Dress::Plain, 0.45, 0),
    look(forms::center, ROMAN, false, Dress::Marked, 0.24, 8),
    look(forms::right, (Face::Bodoni, Face::Bodoni), true, Dress::Plain, 0.26, 3),
    look(forms::three_columns, SANS, false, Dress::Ruled, 0.2, 9),
];

fn hairline(out: &mut Vec<Item>, cx: &Cx, x: f32, y: f32, w: f32, color: Color) {
    out.push(Item::rect(Rect::new(x, y, w, (1.6 * cx.u).max(1.0)), color));
}

fn hero_text(view: &View) -> String {
    forms::hero_text(view)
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

/// Bidang tempat lirik, di bawah pita nomor halaman.
fn page(cx: &Cx) -> Rect {
    // Ekor huruf miring keluar dari lebar majunya, jadi bingkai tegak butuh tepi lebih lebar.
    let side = if cx.portrait { 0.09 } else { 0.05 };
    let (top, bottom) = if cx.wide() { (0.15, 0.09) } else { (0.14, 0.08) };
    Rect::new(cx.w * side, cx.h * top, cx.w * (1.0 - 2.0 * side), cx.h * (1.0 - top - bottom))
}

pub struct Editorial;

impl Editorial {
    /// Hiasan halaman; yang memakan tempat menyempitkan bidang katanya.
    fn decor(
        &self,
        kind: usize,
        cx: &mut Cx,
        view: &View,
        s: &Scheme,
        out: &mut Vec<Item>,
    ) -> Stage {
        let area = page(cx);
        let open = ease::out_expo(view.age / 700.0);
        let p = ease::clamp(view.age / view.len());
        let side = view.sign(2);
        let short = cx.w.min(cx.h);
        let mut stage = Stage {
            area,
            ink: s.ink,
            mark: forms::readable(s.accent, s.back, s.ink),
            plate: s.accent,
            on_plate: forms::readable(s.back, s.accent, BLACK),
        };
        match kind {
            // Kolom warna dengan huruf awal raksasa yang terpotong.
            0 => {
                let (panel, rest) = forms::split(cx, area, 0.32, side);
                let shown = forms::arriving(cx, panel, open);
                out.push(Item::rect(shown, s.accent));
                let from = out.len();
                let letter = initial(view);
                let fill = (1.15 + 0.1 * p) * if cx.portrait { 1.3 } else { 1.0 };
                forms::cropped(cx, out, (Face::Bodoni, &letter), panel, fill, stage.on_plate);
                out[from..].iter_mut().for_each(|item| item.clip = Clip::Rect(shown));
                stage.area = rest;
            }
            // Garis tebal lalu tipis di kepala halaman.
            1 => {
                let thick = short * 0.022;
                out.push(Item::rect(Rect::new(area.x, area.y, area.w * open, thick), s.ink));
                hairline(out, cx, area.x, area.y + thick * 1.6, area.w * open, s.ink);
                let gap = thick * 1.6 + short * 0.045;
                stage.area = Rect::new(area.x, area.y + gap, area.w, area.h - gap);
            }
            // Bidang seperti foto di sudut yang tidak dipakai katanya.
            2 => {
                let (w, h) = if cx.portrait { (0.5, 0.2) } else { (0.3, 0.4) };
                let r = Rect::new(0.0, 0.0, cx.w * w, cx.h * h);
                let far = if forms::lean(view) > 0.0 { cx.w - r.w } else { 0.0 };
                for (n, (x, y)) in
                    [(far, 0.0), (cx.w - r.w - far, cx.h - r.h)].into_iter().enumerate()
                {
                    // Hanya menempel di tepi, di luar kedua kelompok katanya.
                    let slim = if cx.portrait { r.h * 0.3 } else { r.h };
                    let y = if n == 0 { y } else { cx.h - slim };
                    let own = Rect::new(x + r.w * (1.0 - open) * n as f32, y, r.w * open, slim);
                    out.push(Item::rect(own, if n == 0 { s.accent } else { alpha(s.ink, 0.12) }));
                }
                if !cx.portrait {
                    let photo = Rect::new(far, 0.0, r.w, r.h);
                    let text = initial(view);
                    let face = (Face::BodoniItalic, text.as_str());
                    forms::cropped(cx, out, face, photo, 1.0 + 0.2 * p, stage.on_plate);
                }
            }
            // Nomor halaman raksasa di sisi yang kosong.
            3 => {
                let number = format!("{:02}", view.index + 1);
                let (panel, rest) = forms::split(cx, area, 0.36, -side);
                let face = (Face::Bodoni, number.as_str());
                let fill = if cx.portrait { 0.8 } else { 0.5 };
                let color = alpha(stage.mark, open);
                forms::cropped(cx, out, face, panel, fill, color);
                stage.area = rest;
            }
            // Pita di tengah berisi kata utama yang berjalan.
            4 => {
                let h = cx.h * if cx.wide() { 0.13 } else { 0.17 };
                let y = area.y + (area.h - h) / 2.0;
                let band = Rect::new(0.0, y + h * (1.0 - open) / 2.0, cx.w, h * open);
                out.push(Item::rect(band, s.accent));
                let color = stage.on_plate;
                let zone = Rect::new(0.0, y, cx.w, h);
                forms::marquee(cx, view, out, (Face::BodoniItalic, false), (zone, 1), |_| color);
            }
            // Lingkaran besar yang hanyut pelan di belakang kata.
            5 => {
                let r = short * 0.42 * open * (1.0 + 0.03 * cx.beat.downbeat());
                let at = (cx.w * (0.5 + side * (0.3 - 0.08 * p)), cx.h * 0.52);
                let color = if s.back == BLUSH { WARM } else { alpha(s.accent, 0.3) };
                out.push(Item::circle(at.0, at.1, r, color));
                stage.mark = if s.back == BLUSH { BURGUNDY } else { s.ink };
            }
            // Kisi kolom majalah dengan balok ketukan di kepala kolomnya.
            6 => {
                let count = if cx.portrait { 4 } else { 8 };
                let w = area.w / count as f32;
                for i in 0..=count {
                    let line =
                        Rect::new(area.x + w * i as f32, 0.0, (1.4 * cx.u).max(1.0), cx.h * open);
                    out.push(Item::rect(line, alpha(s.ink, 0.2)));
                }
                let lit = cx.beat.beat.rem_euclid(count as i64) as f32;
                let y = cx.h - short * 0.045;
                out.push(Item::rect(Rect::new(area.x + w * lit, y, w, short * 0.045), s.accent));
            }
            // Tanda kutip raksasa.
            7 => {
                let (panel, rest) = forms::split(cx, area, 0.24, 1.0);
                let size = panel.w.min(panel.h * 1.4) * if cx.portrait { 0.9 } else { 1.7 };
                let shaped = cx.fonts.word(Face::Bodoni, "“");
                let y = area.y + size * 0.68 + (1.0 - open) * short * 0.1;
                let pen = Ink { x: area.x, y, size, color: stage.mark, tracking: 0.0 };
                letters(out, &shaped, pen, None, |_, _| {});
                let rule = Rect::new(rest.x - short * 0.055, rest.y, short * 0.005, rest.h * open);
                if !cx.portrait {
                    out.push(Item::rect(rule, s.ink));
                }
                stage.area = rest;
            }
            // Bingkai ganda.
            8 => {
                let near = area.inset(-short * 0.012, -short * 0.012);
                for (grow, thick) in [(0.0, 0.012), (0.022, 0.0025)] {
                    let r = near.inset(short * grow, short * grow);
                    let t = short * thick;
                    for bar in [
                        Rect::new(r.x, r.y, r.w * open, t),
                        Rect::new(r.right() - r.w * open, r.bottom() - t, r.w * open, t),
                        Rect::new(r.x, r.bottom() - r.h * open, t, r.h * open),
                        Rect::new(r.right() - t, r.y, t, r.h * open),
                    ] {
                        out.push(Item::rect(bar, s.ink));
                    }
                }
                stage.area = area.inset(short * 0.09, short * 0.08);
            }
            // Halaman penuh warna: bidang aksen sebesar halaman, warna katanya berbalik.
            9 => {
                let inner = area.inset(-area.w * 0.02, -area.h * 0.03);
                let grown =
                    Rect::new(inner.x, inner.bottom() - inner.h * open, inner.w, inner.h * open);
                out.push(Item::rect(grown, s.accent));
                stage.ink = stage.on_plate;
                stage.mark = stage.on_plate;
                (stage.plate, stage.on_plate) = (s.back, s.ink);
                stage.area = inner.inset(short * 0.05, short * 0.05);
            }
            // Bilah tegak tak sama lebar di satu sisi.
            10 => {
                let (panel, rest) = forms::split(cx, area, 0.2, -side);
                let widths = [0.34, 0.2, 0.11, 0.05];
                let mut at = 0.0;
                for (i, share) in widths.into_iter().enumerate() {
                    let lag = ease::out_expo((view.age - i as f32 * 80.0) / 700.0);
                    let r = if cx.portrait {
                        let y = if panel.y > 1.0 {
                            cx.h - panel.h * (at + share)
                        } else {
                            panel.h * at
                        };
                        Rect::new(0.0, y, cx.w * lag, panel.h * share)
                    } else {
                        let x = if panel.x > 1.0 {
                            cx.w - panel.w * (at + share)
                        } else {
                            panel.w * at
                        };
                        Rect::new(x, 0.0, panel.w * share, cx.h * lag)
                    };
                    out.push(Item::rect(r, if i % 2 == 0 { s.accent } else { s.ink }));
                    at += share + 0.07;
                }
                stage.area = rest;
            }
            // Kata utama berulang di atas dan bawah lirik.
            11 => {
                let h = cx.h * 0.17;
                let faint = alpha(s.ink, 0.13);
                for y in [area.y, area.bottom() - h * 0.9] {
                    let zone = Rect::new(0.0, y, cx.w, h);
                    forms::marquee(cx, view, out, (Face::Bodoni, true), (zone, 1), |_| faint);
                    let edge = if y == area.y { y + h } else { y };
                    let w = area.w * open;
                    out.push(Item::rect(Rect::new(area.x, edge, w, short * 0.006), s.accent));
                }
                let gap = h + short * 0.035;
                stage.area = Rect::new(area.x, area.y + gap, area.w, area.h - 2.0 * gap + h * 0.1);
            }
            // Huruf awal raksasa di belakang seluruh halaman.
            _ => {
                let letter = initial(view);
                let color = if s.back == IVORY { BLUSH } else { alpha(s.accent, 0.28) };
                let at = (cx.w * (0.5 + side * (0.3 - 0.06 * p)), cx.h * 0.56);
                giant(cx, out, &letter, cx.h * 1.25, at, color);
                stage.mark = if s.back == IVORY { BURGUNDY } else { s.ink };
            }
        }
        stage
    }
}

impl Theme for Editorial {
    fn transition(&self, cx: &Cx, view: &View) -> Transition {
        let color = if scheme(view).back == BURGUNDY { IVORY } else { BURGUNDY };
        let reveal = match engine::pick(cx.seed ^ 13, view.index, 6) {
            side @ 0..=3 => {
                Reveal::Wipe(side as u8, color, if side % 2 == 0 { 0.012 } else { 0.07 })
            }
            4 => Reveal::Open(true),
            _ => Reveal::Slant(0.32),
        };
        Transition { ms: if view.chorus() { 440.0 } else { 680.0 }, reveal, old_on_top: false }
    }

    fn partner(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let lead = scheme(view);
        let dark = lead.back == IVORY || lead.back == BLUSH;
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
        let color = if lead.back == BURGUNDY { IVORY } else { BURGUNDY };
        vec![Item::circle(at.0, at.1, radius * 0.7, color)]
    }

    fn seam(&self, view: &View) -> (Color, f32, bool) {
        (if view.chorus() { IVORY } else { BURGUNDY }, 7.0, false)
    }

    fn draw(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let scheme = scheme(view);
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), scheme.back));
        let from = out.len();
        let look = &LOOKS[view.look % LOOKS.len()];
        let decor = if forms::crowded(view) { 12 } else { look.decor };
        let stage = self.decor(decor, cx, view, &scheme, out);
        forms::recite(out, cx, view, look, &stage, (MOTIONS[view.motion % 5], 0.0));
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
        // Pita di atas supaya nomornya terbaca di atas bidang warna.
        let strip = margin * 1.5;
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, strip), scheme.back));
        out.push(Item::rect(
            Rect::new(margin, strip - 3.0 * cx.u, cx.w - 2.0 * margin, (3.0 * cx.u).max(1.0)),
            scheme.ink,
        ));
        let size = 24.0 * cx.u * if cx.portrait { 1.15 } else { 1.0 };
        let top = strip * 0.66;
        let label =
            |face, size, text| Label { face, size, color: scheme.ink, tracking: 0.02, text };
        let number = format!("{:02}", view.index + 1);
        let big = label(Face::BodoniItalic, size * 1.7, number.as_str());
        engine::label(cx, out, big, (margin, top), 0.0, cx.w * 0.2);
        // Kemajuan barisnya sebagai garis tebal di atas garis tipis.
        let w = (cx.w - 2.0 * margin) * ease::clamp(view.age / view.len());
        out.push(Item::rect(Rect::new(margin, strip - 9.0 * cx.u, w, 9.0 * cx.u), scheme.ink));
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
