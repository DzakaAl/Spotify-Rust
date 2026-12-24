//! Tipografi Swiss eksperimental: poster yang bergerak. Kisi, huruf raksasa terpotong,
//! lapisan yang berlawanan arah, irisan, dan susunan diputar.
use crate::stage::{
    draw::{Affine, Clip, Color, Item, Post, Rect, alpha, ease, hex, random},
    engine::{self, Cx, Reveal, Theme, Transition, View},
    layout::{Align, Fit, Ink, Label, Placed, letters},
    score::Section,
    text::Face,
};

const PAPER: Color = hex(0xf1eee5);
const INK: Color = hex(0x0c0b0a);
const RED: Color = hex(0xe3251b);
const WHITE: Color = hex(0xfbfaf6);

struct Scheme {
    back: Color,
    ink: Color,
    accent: Color,
}

fn scheme(cx: &Cx, view: &View) -> Scheme {
    let turn = (view.index + (cx.seed % 3) as usize) % 2;
    let (back, ink, accent) = match view.shot.section {
        Section::Chorus if turn == 0 => (RED, INK, WHITE),
        Section::Chorus => (INK, PAPER, RED),
        Section::Opening | Section::Break => (PAPER, INK, RED),
        // Jembatan: arah yang berlawanan, merah di atas hitam.
        Section::Bridge => (INK, RED, PAPER),
        Section::Outro => (INK, PAPER, RED),
        Section::Verse if view.random(1) < 0.62 => (PAPER, INK, RED),
        Section::Verse => (INK, PAPER, RED),
    };
    Scheme { back, ink, accent }
}

fn margin(cx: &Cx) -> f32 {
    cx.w.min(cx.h) * 0.055
}

/// Bidang isi, di antara keterangan atas dan bawah.
fn content(cx: &Cx) -> Rect {
    let m = margin(cx);
    let top = m * 2.3;
    Rect::new(m, top, cx.w - 2.0 * m, cx.h - top - m * 2.1)
}

fn composition(cx: &Cx, view: &View) -> usize {
    let count = view.shot.words.len();
    let options: &[usize] = match view.shot.section {
        Section::Chorus => &[0, 1, 3, 4],
        Section::Opening => &[1, 0],
        Section::Bridge => &[3, 4],
        Section::Break => &[1],
        Section::Outro => &[1, 2],
        Section::Verse => &[2, 1, 0, 4, 3],
    };
    let found = cx.choose(view.index, options);
    // Panel yang sangat lebar dan pendek tidak cocok untuk huruf yang berdiri tegak.
    let wide = cx.w > cx.h * 2.2;
    match found {
        2 if wide => 4,
        3 if wide => 0,
        // Kata kecil di sekitar kata utama tidak terbaca di panel yang pendek.
        1 if count > 12 || cx.portrait || (cx.wide() && count > 2) => 0,
        3 if !(2..=18).contains(&count) => 2,
        4 if count > 16 => 2,
        _ => found,
    }
}

fn beat_tracking(cx: &Cx) -> f32 {
    0.022 * cx.beat.downbeat() * cx.energy
}

/// Kata naik dari balik garis barisnya, huruf demi huruf.
fn rise(out: &mut Vec<Item>, cx: &Cx, view: &View, placed: &Placed, color: Color, stagger: f32) {
    let Some(p) = view.word(placed.index, 420.0) else {
        return;
    };
    let count = placed.word.glyphs.len().max(1) as f32;
    let room = placed.size * 0.04;
    let mask = Rect::new(
        0.0,
        placed.y - placed.word.top * placed.size - room,
        cx.w,
        (placed.word.top + placed.word.bottom) * placed.size + 2.0 * room,
    );
    let mut ink = Ink::of(placed, color);
    ink.tracking = beat_tracking(cx);
    let height = mask.h;
    letters(out, &placed.word, ink, Some(placed.index), |k, item| {
        let delay = stagger * k as f32 / count;
        let q = ease::out_expo((p * (1.0 + stagger) - delay).clamp(0.0, 1.0));
        item.center[1] += (1.0 - q) * height;
        if q < 0.999 {
            item.clip = Clip::Rect(mask);
        }
    });
}

/// Kata meluncur dari samping dengan kabur gerak.
fn slide(out: &mut Vec<Item>, cx: &Cx, view: &View, placed: &Placed, color: Color, from: f32) {
    let Some(p) = view.word(placed.index, 380.0) else {
        return;
    };
    let q = ease::out_expo(p);
    let offset = (1.0 - q) * from * cx.w * 0.8;
    let speed = from * cx.w * 0.16 * (1.0 - q);
    let mut ink = Ink::of(placed, color);
    ink.tracking = beat_tracking(cx);
    letters(out, &placed.word, ink, Some(placed.index), |_, item| {
        item.center[0] += offset;
        item.blur = [speed, 0.0];
    });
}

/// Jumlah baris raksasa latar: satu huruf terpotong yang merayap berlawanan arah.
fn giant(cx: &mut Cx, view: &View, out: &mut Vec<Item>, color: Color) {
    let hero = engine::hero(view);
    let Some(word) = view.shot.words.get(hero) else {
        return;
    };
    let letter: String = word.text.chars().take(1).collect::<String>().to_uppercase();
    let shaped = cx.fonts.word(Face::Condensed, &letter);
    let size = cx.h * 1.25 / cx.fonts.cap(Face::Condensed);
    let side = view.sign(2);
    let drift = view.age * 0.018 * cx.u * side;
    let x = if side > 0.0 { cx.w * 0.66 } else { cx.w * 0.34 - shaped.width * size };
    let ink = Ink { x: x - drift, y: cx.h * 1.08, size, color, tracking: 0.0 };
    letters(out, &shaped, ink, None, |_, _| {});
}

impl Swiss {
    /// 0: menara huruf rapat yang diratakan penuh, baris bergantian naik dan meluncur.
    fn tower(&self, cx: &mut Cx, view: &View, scheme: &Scheme, out: &mut Vec<Item>) {
        giant(cx, view, out, alpha(scheme.ink, 0.07));
        let area = content(cx);
        let options = Fit {
            align: Align::Justify,
            leading: 0.09,
            space: 0.2,
            max: cx.h * if cx.wide() { 1.0 } else { 0.6 },
            ..Fit::default()
        };
        let placed = engine::set(cx, view, area, options, |_| (Face::Condensed, true));
        let rows = placed.last().map_or(0, |p| p.row + 1);
        let marked = (engine::pick(cx.seed ^ 5, view.index, 97)) % rows.max(1);
        for (row, line) in
            (0..rows).filter_map(|r| placed.iter().find(|p| p.row == r).map(|p| (r, p)))
        {
            if row == marked && rows > 1 && view.age >= view.shot.words[line.index].at {
                let q = ease::out_expo((view.age - view.shot.words[line.index].at) / 420.0);
                let pad = line.size * 0.05;
                let bar = if scheme.back == RED { WHITE } else { RED };
                let full = line.line.w + 2.0 * pad;
                let left = if row % 2 == 0 {
                    line.line.x - pad
                } else {
                    line.line.right() + pad - full * q
                };
                out.push(Item::rect(
                    Rect::new(left, line.line.y - pad, full * q, line.line.h + 2.0 * pad),
                    bar,
                ));
            }
        }
        let flip = view.sign(3);
        for word in &placed {
            let color = if word.row == marked && rows > 1 && scheme.back == INK {
                WHITE
            } else {
                scheme.ink
            };
            if word.row % 2 == 0 {
                rise(out, cx, view, word, color, 0.5);
            } else {
                slide(out, cx, view, word, color, flip);
            }
        }
    }

    /// 1: satu kata raksasa selebar layar, sisanya kecil di kisi atas dan bawahnya.
    fn hero(&self, cx: &mut Cx, view: &View, scheme: &Scheme, out: &mut Vec<Item>) {
        let area = content(cx);
        let hero = engine::hero(view);
        let count = view.shot.words.len();
        let tokens = engine::tokens(cx, view, |i| match i.cmp(&hero) {
            std::cmp::Ordering::Less => (Face::InterThin, false),
            std::cmp::Ordering::Equal => (Face::InterBlack, false),
            std::cmp::Ordering::Greater => (Face::InterMedium, false),
        });
        let top = if hero > 0 { 0.26 } else { 0.0 };
        let bottom = if hero + 1 < count { 0.24 } else { 0.0 };
        let middle =
            Rect::new(area.x, area.y + area.h * top, area.w, area.h * (1.0 - top - bottom));
        let part = |range: std::ops::Range<usize>, rect: Rect, align: Align, valign: f32| {
            let options =
                Fit { align, leading: 0.1, max: cx.h * 0.13, valign, rows: 4, ..Fit::default() };
            let mut found = crate::stage::layout::fit(&tokens[range.clone()], rect, options);
            found.iter_mut().for_each(|p| p.index += range.start);
            found
        };
        let gap = area.h * 0.035;
        let left = view.sign(4) > 0.0;
        let half = if cx.portrait { 1.0 } else { 0.62 };
        let before = part(
            0..hero,
            Rect::new(
                if left { area.x } else { area.right() - area.w * half },
                area.y,
                area.w * half,
                area.h * top - gap,
            ),
            if left { Align::Left } else { Align::Right },
            1.0,
        );
        let after = part(
            hero + 1..count,
            Rect::new(
                if left { area.right() - area.w * half } else { area.x },
                middle.bottom() + gap,
                area.w * half,
                area.h * bottom - gap,
            ),
            if left { Align::Right } else { Align::Left },
            0.0,
        );
        let options = Fit { align: Align::Justify, rows: 1, ..Fit::default() };
        let mut big = crate::stage::layout::fit(&tokens[hero..=hero], middle, options);
        big.iter_mut().for_each(|p| p.index = hero);
        let Some(main) = big.first() else { return };
        // Garis di atas dan bawah kata utama memanjang saat kata itu datang.
        if let Some(p) = view.word(hero, 500.0) {
            let q = ease::out_expo(p);
            let weight = 5.0 * cx.u;
            for (y, from_left) in
                [(main.ink().y - gap * 0.5, left), (main.ink().bottom() + gap * 0.5, !left)]
            {
                let w = area.w * q;
                let x = if from_left { area.x } else { area.right() - w };
                out.push(Item::rect(Rect::new(x, y - weight / 2.0, w, weight), scheme.ink));
            }
        }
        // Kotak merah berpindah kolom tiap ketukan.
        let column = area.w / 12.0;
        // Tetap di empat kolom ujung, yang tidak dipakai teks kecilnya.
        let slot = cx.beat.beat.rem_euclid(4) as f32;
        let square = column * 0.55;
        let y = if top > 0.0 { area.y } else { area.bottom() - square };
        let x = area.x + column * if left { 11.2 - slot } else { slot + 0.2 };
        out.push(Item::rect(Rect::new(x, y, square, square), scheme.accent));
        for word in &before {
            slide(out, cx, view, word, scheme.ink, -1.0);
        }
        for word in &big {
            rise(out, cx, view, word, scheme.ink, 0.9);
        }
        for word in &after {
            slide(out, cx, view, word, scheme.ink, 1.0);
        }
    }

    /// 2: layar dibelah; panel merah dengan huruf raksasa tegak yang berjalan.
    fn split(&self, cx: &mut Cx, view: &View, scheme: &Scheme, out: &mut Vec<Item>) {
        let m = margin(cx);
        let area = content(cx);
        let flip = view.sign(5) > 0.0 && !cx.portrait;
        let panel_color = if scheme.back == RED { INK } else { RED };
        let arrive = ease::out_expo(view.age / 420.0);
        let panel = if cx.portrait {
            Rect::new(0.0, 0.0, cx.w * arrive, cx.h * 0.3)
        } else {
            let w = cx.w * 0.34 * arrive;
            Rect::new(if flip { cx.w - w } else { 0.0 }, 0.0, w, cx.h)
        };
        out.push(Item::rect(panel, panel_color));
        // Kata utama diputar dan merayap di dalam panel, terpotong dengan sengaja.
        let hero = engine::hero(view);
        let text = view.shot.words.get(hero).map_or(String::new(), |w| w.text.to_uppercase());
        let shaped = cx.fonts.word(Face::Condensed, &text);
        let from = out.len();
        let cap = cx.fonts.cap(Face::Condensed);
        let (long, short) = if cx.portrait { (cx.w, panel.h) } else { (cx.h, cx.w * 0.34) };
        let size = short * 0.86 / cap;
        let run = (shaped.width * size + size * 0.5).max(1.0);
        let start = -((view.age * 0.14 * cx.u) % run);
        let copies = (long / run).ceil() as usize + 2;
        for copy in 0..copies {
            let ink = Ink {
                x: start + copy as f32 * run,
                y: size * cap / 2.0,
                size,
                color: if copy % 2 == 0 { PAPER } else { INK },
                tracking: 0.0,
            };
            letters(out, &shaped, ink, None, |_, item| item.clip = Clip::Rect(panel));
        }
        let turn = if cx.portrait {
            Affine::moved(0.0, panel.h / 2.0)
        } else {
            let x = if flip { cx.w * 0.83 } else { cx.w * 0.17 };
            Affine::around((0.0, 0.0), -std::f32::consts::FRAC_PI_2, 1.0, 1.0).shifted(x, cx.h)
        };
        crate::stage::draw::transform_from(out, from, &turn);
        let text_area = if cx.portrait {
            Rect::new(area.x, cx.h * 0.34, area.w, area.bottom() - cx.h * 0.34)
        } else {
            let x = if flip { area.x } else { cx.w * 0.34 + m };
            Rect::new(x, area.y, cx.w * 0.66 - 2.0 * m, area.h)
        };
        let options = Fit {
            align: Align::Left,
            leading: 0.1,
            space: 0.22,
            max: cx.h * 0.24,
            valign: if view.random(6) > 0.5 { 1.0 } else { 0.5 },
            ..Fit::default()
        };
        let placed = engine::set(cx, view, text_area, options, |_| (Face::InterBlack, false));
        for word in &placed {
            let color = if word.index == hero && scheme.back != RED { RED } else { scheme.ink };
            rise(out, cx, view, word, color, 0.6);
        }
    }

    /// 3: kata pertama berdiri tegak di tepi awal baris, sisanya menara di sampingnya.
    fn turn(&self, cx: &mut Cx, view: &View, scheme: &Scheme, out: &mut Vec<Item>) {
        let area = content(cx);
        let tokens = engine::tokens(cx, view, |i| {
            if i == 0 { (Face::Condensed, true) } else { (Face::Expanded, true) }
        });
        let column = area.w * if cx.portrait { 0.3 } else { 0.24 };
        // Huruf Arab dan Ibrani dibaca dari kanan, jadi kata pertamanya di kanan.
        let rtl = engine::right_to_left(view.shot);
        let edge = if rtl { area.right() - column } else { area.x };
        // Disusun mendatar di bidang yang ditukar sisinya, lalu diputar ke tempatnya.
        let options = Fit { align: Align::Justify, rows: 1, ..Fit::default() };
        let lying = Rect::new(-area.h / 2.0, -column / 2.0, area.h, column);
        let tall = crate::stage::layout::fit(&tokens[..1], lying, options);
        let from = out.len();
        for word in &tall {
            if let Some(p) = view.word(0, 460.0) {
                let q = ease::out_expo(p);
                let ink = Ink::of(word, scheme.accent);
                letters(out, &word.word, ink, Some(0), |k, item| {
                    item.center[0] -= (1.0 - q) * cx.h * (0.5 + 0.08 * k as f32);
                    item.blur = [cx.h * 0.12 * (1.0 - q), 0.0];
                });
            }
        }
        let turn = Affine::around((0.0, 0.0), -std::f32::consts::FRAC_PI_2, 1.0, 1.0)
            .shifted(edge + column / 2.0, area.y + area.h / 2.0);
        crate::stage::draw::transform_from(out, from, &turn);
        let gap = margin(cx) * 0.8;
        let start = if rtl { area.x } else { area.x + column + gap };
        let rest = Rect::new(start, area.y, area.w - column - gap, area.h);
        let options =
            Fit { align: Align::Justify, leading: 0.12, max: cx.h * 0.36, ..Fit::default() };
        let mut placed = crate::stage::layout::fit(&tokens[1..], rest, options);
        placed.iter_mut().for_each(|p| p.index += 1);
        for word in &placed {
            slide(out, cx, view, word, scheme.ink, if word.row % 2 == 0 { 1.0 } else { -1.0 });
        }
    }

    /// 4: pita-pita huruf yang berlawanan arah, baris liriknya di dalam kotak padat.
    fn bands(&self, cx: &mut Cx, view: &View, scheme: &Scheme, out: &mut Vec<Item>) {
        let hero = engine::hero(view);
        let text = view.shot.words.get(hero).map_or(String::new(), |w| w.text.to_uppercase());
        let shaped = cx.fonts.word(Face::Expanded, &text);
        let cap = cx.fonts.cap(Face::Expanded);
        let rows = if cx.portrait { 10 } else { 6 };
        let band = cx.h / rows as f32;
        let size = band * 0.86 / cap;
        let run = (shaped.width * size + size * 0.35).max(band);
        for row in 0..rows {
            let direction = if row % 2 == 0 { 1.0 } else { -1.0 };
            let travel = view.age * 0.11 * cx.u + cx.beat.stepped() * 28.0 * cx.u;
            let shift = (travel * direction + random(view.seed, row as u64) * run).rem_euclid(run);
            let strong = row as i64 == cx.beat.bar.rem_euclid(rows as i64);
            let color = if strong { alpha(scheme.accent, 0.9) } else { alpha(scheme.ink, 0.11) };
            let mut x = shift - run;
            while x < cx.w {
                let ink = Ink {
                    x,
                    y: band * row as f32 + (band + size * cap) / 2.0,
                    size,
                    color,
                    tracking: 0.0,
                };
                letters(out, &shaped, ink, None, |_, _| {});
                x += run;
            }
        }
        let area = content(cx);
        let inner = if cx.wide() {
            area.inset(area.w * 0.04, area.h * 0.1)
        } else {
            area.inset(area.w * 0.1, area.h * 0.17)
        };
        let options = Fit {
            align: Align::Justify,
            leading: 0.13,
            space: 0.2,
            max: cx.h * if cx.wide() { 0.5 } else { 0.26 },
            ..Fit::default()
        };
        let placed = engine::set(cx, view, inner, options, |_| (Face::Expanded, true));
        let Some(first) = placed.first() else { return };
        let last = &placed[placed.len() - 1];
        let pad = 34.0 * cx.u;
        let bottom = last.line.bottom();
        let grow = ease::out_expo(view.age / 460.0);
        let full = Rect::new(
            inner.x - pad,
            first.line.y - pad,
            inner.w + 2.0 * pad,
            bottom - first.line.y + 2.0 * pad,
        );
        let block = Rect::new(full.x, full.y + full.h * (1.0 - grow) / 2.0, full.w, full.h * grow);
        out.push(Item::rect(block, scheme.back));
        out.push(Item::rect(
            Rect::new(block.x, block.y - 14.0 * cx.u, block.w * grow, 14.0 * cx.u),
            scheme.accent,
        ));
        for word in &placed {
            rise(out, cx, view, word, scheme.ink, 0.5);
        }
    }
}

pub struct Swiss;

impl Theme for Swiss {
    fn transition(&self, cx: &Cx, view: &View) -> Transition {
        let kind = engine::pick(cx.seed ^ 11, view.index, 4);
        let (ms, reveal) = match kind {
            0 => (460.0, Reveal::Strips(7.0)),
            1 => {
                (480.0, Reveal::Wipe(0, if scheme(cx, view).back == RED { INK } else { RED }, 0.16))
            }
            2 => (420.0, Reveal::Wipe(3, scheme(cx, view).ink, 0.05)),
            _ => (380.0, Reveal::Strips(3.0)),
        };
        Transition { ms, reveal, old_on_top: false }
    }

    fn partner(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let lead = scheme(cx, view);
        // Selalu kontras dengan panel liriknya.
        let (back, ink, accent) =
            if lead.back == PAPER { (RED, INK, PAPER) } else { (PAPER, INK, RED) };
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), back));
        let short = cx.w.min(cx.h);
        let text = view
            .shot
            .words
            .get(engine::hero(view))
            .map_or(String::new(), |w| w.text.to_uppercase());
        let kind =
            if view.shot.silent { 2 * (view.index % 2) } else { cx.choose(view.index, &[0, 1, 2]) };
        let arrive = ease::out_expo(view.age / 600.0);
        match kind {
            // Satu huruf raksasa terpotong di atas garis-garis yang berjalan.
            0 => {
                let rows = 9;
                let step = cx.h / rows as f32;
                for i in 0..rows {
                    let w = cx.w * (0.25 + 0.6 * random(view.seed, i + 30)) * arrive;
                    let travel = (view.age * 0.12 * cx.u * (1.0 + i as f32 % 3.0)) % (cx.w + w);
                    let x = if i % 2 == 0 { travel - w } else { cx.w - travel };
                    let y = step * i as f32 + step * 0.35;
                    out.push(Item::rect(Rect::new(x, y, w, step * 0.16), alpha(ink, 0.85)));
                }
                // Panel yang lebar memuat seluruh katanya, bukan satu huruf di tengah.
                let wide = cx.wide();
                let letters_shown = if wide { usize::MAX } else { 1 };
                let shown: String = text.chars().take(letters_shown).collect();
                let shaped = cx.fonts.word(Face::Condensed, &shown);
                let size = short * if wide { 1.1 } else { 1.35 } / cx.fonts.cap(Face::Condensed);
                let size = if wide { size.min(cx.w * 0.84 / shaped.width.max(0.01)) } else { size };
                let zoom = 1.0 + 0.04 * cx.beat.downbeat() + 0.12 * view.age / view.len();
                let size = size * zoom;
                let x = cx.w / 2.0 - shaped.width * size / 2.0
                    + if wide { 0.0 } else { cx.w * 0.16 * view.sign(31) };
                let y = cx.h / 2.0
                    + size * cx.fonts.cap(Face::Condensed) * 0.42
                    + (1.0 - arrive) * cx.h;
                let inked = Ink { x, y, size, color: accent, tracking: 0.0 };
                letters(out, &shaped, inked, None, |_, _| {});
            }
            // Menara kata utama yang berlawanan arah, diputar tegak.
            1 => {
                let shaped = cx.fonts.word(Face::Condensed, &text);
                let cap = cx.fonts.cap(Face::Condensed);
                let columns = if cx.w > cx.h * 1.6 { 7 } else { 4 };
                let band = cx.w / columns as f32;
                let size = band * 0.82 / cap;
                let run = (shaped.width * size + size * 0.3).max(band);
                for column in 0..columns {
                    let from = out.len();
                    let direction = if column % 2 == 0 { 1.0 } else { -1.0 };
                    let travel = view.age * 0.13 * cx.u + cx.beat.stepped() * 30.0 * cx.u;
                    let shift = (travel * direction + random(view.seed, column as u64 + 40) * run)
                        .rem_euclid(run);
                    let strong = column as i64 == cx.beat.bar.rem_euclid(columns as i64);
                    let mut x = shift - run;
                    while x < cx.h {
                        let color = if strong { accent } else { ink };
                        let inked = Ink { x, y: size * cap / 2.0, size, color, tracking: 0.0 };
                        letters(out, &shaped, inked, None, |_, _| {});
                        x += run;
                    }
                    let turn = Affine::around((0.0, 0.0), -std::f32::consts::FRAC_PI_2, 1.0, 1.0)
                        .shifted(band * (column as f32 + 0.5), cx.h);
                    crate::stage::draw::transform_from(out, from, &turn);
                }
            }
            // Poster angka: nomor baris raksasa, lingkaran, dan empat bilah ketukan.
            _ => {
                let number = format!("{:02}", view.index + 1);
                let shaped = cx.fonts.word(Face::InterBlack, &number);
                let cap = cx.fonts.cap(Face::InterBlack);
                let size = (cx.w * 0.86 / shaped.width).min(cx.h * 0.62 / cap);
                let pulse = arrive * (1.0 + 0.05 * cx.beat.downbeat());
                // Di panel yang lebar, lingkarannya mengisi sisi yang tidak dipakai angkanya.
                let (x, y, r) = if cx.wide() {
                    (0.74, 0.56, short * 0.62)
                } else {
                    (0.5 + 0.24 * view.sign(32), 0.34, short * 0.3)
                };
                out.push(Item::circle(cx.w * x, cx.h * y, r * pulse, accent));
                let inked = Ink {
                    x: cx.w * 0.07,
                    y: cx.h * 0.86 + (1.0 - arrive) * cx.h * 0.4,
                    size,
                    color: ink,
                    tracking: 0.0,
                };
                letters(out, &shaped, inked, None, |_, _| {});
                let bar = cx.w * 0.86 / 4.0;
                for i in 0..4u8 {
                    let tall = if i == cx.beat.in_bar { 2.6 } else { 1.0 };
                    let r = Rect::new(
                        cx.w * 0.07 + bar * f32::from(i),
                        cx.h * 0.07,
                        bar * 0.9,
                        short * 0.022 * tall,
                    );
                    out.push(Item::rect(r, ink));
                }
            }
        }
    }

    fn crosser(&self, cx: &Cx, view: &View, at: (f32, f32), radius: f32) -> Vec<Item> {
        let color = if scheme(cx, view).back == RED { WHITE } else { RED };
        let turn = view.age * 0.0006 * view.sign(62);
        let square = Rect::new(at.0 - radius, at.1 - radius, radius * 2.0, radius * 2.0);
        vec![Item::rect(square, color).rotate(turn)]
    }

    fn seam(&self, view: &View) -> (Color, f32, bool) {
        let chorus = view.chorus();
        (if chorus { WHITE } else { INK }, 14.0, false)
    }

    fn draw(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let scheme = scheme(cx, view);
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), scheme.back));
        // Kisi dua belas kolom.
        let area = content(cx);
        let columns = if cx.portrait { 6 } else { 12 };
        for i in 0..=columns {
            let x = area.x + area.w * i as f32 / columns as f32;
            let lit = i as i64 == cx.beat.beat.rem_euclid(columns as i64 + 1);
            out.push(Item::rect(
                Rect::new(x, 0.0, (1.5 * cx.u).max(1.0), cx.h),
                alpha(scheme.ink, if lit { 0.3 } else { 0.08 }),
            ));
        }
        let from = out.len();
        match composition(cx, view) {
            0 => self.tower(cx, view, &scheme, out),
            1 => self.hero(cx, view, &scheme, out),
            2 => self.split(cx, view, &scheme, out),
            3 => self.turn(cx, view, &scheme, out),
            _ => self.bands(cx, view, &scheme, out),
        }
        if view.exit > 0.0 {
            let push = -view.sign(9) * ease::in_cubic(view.exit) * cx.w * 0.12;
            crate::stage::draw::transform_from(out, from, &Affine::moved(push, 0.0));
        }
    }

    fn bands(&self, cx: &Cx) -> (f32, f32) {
        (0.0, margin(cx) * 1.62)
    }

    fn overlay(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let scheme = scheme(cx, view);
        let m = margin(cx);
        let size = 25.0 * cx.u * if cx.portrait { 1.15 } else { 1.0 };
        // Pita berwarna latar di belakang keterangan, supaya selalu terbaca.
        out.push(Item::rect(Rect::new(0.0, cx.h - m * 1.62, cx.w, m * 1.62), scheme.back));
        let rule = (2.0 * cx.u).max(1.0);
        out.push(Item::rect(Rect::new(m, cx.h - m * 1.55, cx.w - 2.0 * m, rule), scheme.ink));
        let style = |face, text| Label { face, size, color: scheme.ink, tracking: 0.06, text };
        let number = format!("{:02}", view.index + 1);
        let big = Label {
            face: Face::InterBlack,
            size: size * 1.7,
            color: scheme.ink,
            tracking: 0.0,
            text: &number,
        };
        engine::label(cx, out, big, (m, cx.h - m * 0.5), 0.0, cx.w * 0.2);
        let bar = format!("{:03} — 4/4", cx.beat.bar.max(0) + 1);
        engine::label(
            cx,
            out,
            style(Face::InterMedium, &bar),
            (cx.w - m, cx.h - m * 0.62),
            1.0,
            cx.w * 0.3,
        );
        let square = 17.0 * cx.u;
        for i in 0..4 {
            let on = i == cx.beat.in_bar;
            let x = cx.w / 2.0 - square * 3.4 + f32::from(i) * square * 2.0;
            let grow = if on { 1.0 + 0.5 * cx.beat.hit() } else { 1.0 };
            let side = square * grow;
            let color = if on { scheme.accent } else { alpha(scheme.ink, 0.25) };
            out.push(Item::rect(
                Rect::new(x - (side - square) / 2.0, cx.h - m * 0.9 - side / 2.0, side, side),
                color,
            ));
        }
    }

    fn post(&self, cx: &Cx, view: &View) -> Post {
        let hit = if view.chorus() { cx.beat.downbeat() } else { 0.0 };
        Post {
            grain: 0.035,
            paper: if scheme(cx, view).back == PAPER { 0.06 } else { 0.0 },
            slice: [hit * 46.0 * cx.u, 13.0, (cx.beat.bar % 97) as f32],
            ..Post::default()
        }
    }
}
