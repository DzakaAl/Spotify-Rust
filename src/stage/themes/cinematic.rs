//! Sinema minimal: judul film. Ruang kosong lebar, fokus yang berpindah, kabur gerak,
//! potongan keras, huruf yang terbang melewati layar, dan butiran film.
use crate::stage::{
    draw::{Affine, Clip, Color, Item, Post, Rect, alpha, ease, hex, kind},
    engine::{self, Cx, Reveal, Theme, Transition, View},
    layout::{Align, Fit, Ink, Placed, fit, letters, tracked},
    score::Section,
    text::Face,
};

const BLACK: Color = hex(0x060607);
const WHITE: Color = hex(0xebe8e1);
const CHARCOAL: Color = hex(0x1d1d20);
const GREY: Color = hex(0x8d8d90);

/// Cara satu baris digantikan: 0 terbang melewati layar, 1 sapuan kamera, 2 potong keras.
fn cut(cx: &Cx, index: usize) -> usize {
    engine::pick(cx.seed ^ 21, index, 3)
}

fn composition(cx: &Cx, view: &View) -> usize {
    let options: &[usize] = match view.shot.section {
        Section::Chorus => &[1, 3, 4],
        Section::Opening => &[0, 2],
        Section::Bridge => &[4, 0],
        Section::Break => &[0],
        Section::Outro => &[2, 0],
        Section::Verse => &[0, 2, 4, 3],
    };
    let found = cx.choose(view.index, options);
    match found {
        3 | 4 if view.shot.words.len() > 18 => 0,
        _ => found,
    }
}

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
        return Rect::new(cx.w * 0.05, cx.h * 0.08, cx.w * 0.9, cx.h * 0.84);
    }
    let bar = bar(cx);
    Rect::new(cx.w * 0.07, bar + cx.h * 0.04, cx.w * 0.86, cx.h - 2.0 * bar - cx.h * 0.08)
}

/// Kata muncul dari kabur menjadi tajam.
fn focus(out: &mut Vec<Item>, cx: &Cx, view: &View, placed: &Placed, color: Color, wanted: f32) {
    let Some(p) = view.word(placed.index, wanted) else {
        return;
    };
    let q = ease::out_cubic(p);
    let pivot = placed.ink().center();
    let from = out.len();
    letters(out, &placed.word, Ink::of(placed, color), Some(placed.index), |_, item| {
        item.soft = (1.0 - q) * placed.size * 0.22;
        item.color[3] *= ease::clamp(p * 2.2);
    });
    if q < 0.999 {
        let grow = 1.0 + 0.16 * (1.0 - q);
        crate::stage::draw::transform_from(out, from, &Affine::around(pivot, 0.0, grow, grow));
    }
    let _ = cx;
}

pub struct Cinematic;

impl Cinematic {
    /// 0: kartu judul: serif miring di tengah, fokus per kata, kamera mendekat pelan.
    fn card(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let area = frame(cx).inset(cx.w * 0.04, 0.0);
        let options = Fit {
            align: Align::Center,
            leading: 0.14,
            space: 0.24,
            max: cx.tall() * if cx.wide() { 0.28 } else { 0.2 },
            ..Fit::default()
        };
        let placed = engine::set(cx, view, area, options, |_| (Face::InstrumentItalic, false));
        for word in &placed {
            focus(out, cx, view, word, WHITE, 720.0);
        }
        if let Some(last) = placed.last() {
            let w = cx.w * 0.07 * ease::in_out(view.age / 1200.0);
            let y = (last.line.bottom() + 44.0 * cx.u).min(frame(cx).bottom());
            out.push(Item::rect(
                Rect::new(cx.w / 2.0 - w, y, 2.0 * w, (1.5 * cx.u).max(1.0)),
                GREY,
            ));
        }
    }

    /// 1: tebal penuh bingkai; kata menyapu dari samping dengan kabur gerak.
    fn massive(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let area = frame(cx);
        let options = Fit {
            align: Align::Justify,
            leading: 0.1,
            space: 0.2,
            max: cx.h * 0.5,
            ..Fit::default()
        };
        let placed = engine::set(cx, view, area, options, |_| (Face::InterBlack, true));
        let side = view.sign(2);
        for word in &placed {
            let Some(p) = view.word(word.index, 420.0) else { continue };
            let q = ease::out_expo(p);
            let from_side = if word.row % 2 == 0 { side } else { -side };
            letters(out, &word.word, Ink::of(word, WHITE), Some(word.index), |_, item| {
                item.center[0] += from_side * (1.0 - q) * cx.w * 0.7;
                item.blur = [cx.w * 0.12 * (1.0 - q), 0.0];
            });
        }
    }

    /// 2: huruf tipis besar di sepertiga bawah, sisanya kosong.
    fn lower(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let full = frame(cx);
        let w = full.w * if cx.portrait || cx.wide() { 1.0 } else { 0.68 };
        let right = view.sign(3) > 0.0;
        let area = Rect::new(
            if right { full.right() - w } else { full.x },
            full.y + full.h * 0.3,
            w,
            full.h * 0.7,
        );
        let options = Fit {
            align: if right { Align::Right } else { Align::Left },
            leading: 0.2,
            space: 0.24,
            max: cx.tall() * if cx.wide() { 0.27 } else { 0.19 },
            valign: 1.0,
            ..Fit::default()
        };
        let placed = engine::set(cx, view, area, options, |_| (Face::InterThin, false));
        for word in &placed {
            let Some(p) = view.word(word.index, 640.0) else { continue };
            let q = ease::in_out(p);
            let ink = word.ink();
            let pad = word.size * 0.08;
            let mask =
                Rect::new(ink.x - pad, ink.y - pad, (ink.w + 2.0 * pad) * q, ink.h + 2.0 * pad);
            let drift = (1.0 - ease::out_cubic(p)) * word.size * 0.3;
            letters(out, &word.word, Ink::of(word, WHITE), Some(word.index), |_, item| {
                item.center[0] -= drift;
                if q < 0.999 {
                    item.clip = Clip::Rect(mask);
                }
            });
        }
        if let Some(first) = placed.first() {
            let line = w * 0.3 * ease::in_out(view.age / 1100.0);
            let x = if right { area.right() - line } else { area.x };
            out.push(Item::rect(
                Rect::new(x, first.line.y - 36.0 * cx.u, line, (1.5 * cx.u).max(1.0)),
                GREY,
            ));
        }
    }

    /// 3: kata yang sedang dinyanyikan raksasa di tengah, baris lengkapnya sebagai takarir.
    fn current(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let full = frame(cx);
        let now = view.shot.words.iter().rposition(|w| w.at <= view.age + 100.0).unwrap_or(0);
        let tokens = engine::tokens(cx, view, |_| (Face::InterBlack, true));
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
                letters(out, &placed.word, Ink::of(placed, WHITE), None, |_, item| {
                    item.soft = (1.0 - q) * placed.size * 0.12;
                });
                let grow = 1.0 + 0.5 * (1.0 - q) + since * 0.000_025;
                crate::stage::draw::transform_from(
                    out,
                    from,
                    &Affine::around(pivot, 0.0, grow, grow),
                );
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
                let color = if placed.index == now { WHITE } else { GREY };
                letters(out, &placed.word, Ink::of(&placed, color), Some(placed.index), |_, _| {});
            }
        }
    }

    /// 4: huruf kapital berjarak lebar yang menjadi fokus satu per satu.
    fn spaced(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let area = frame(cx);
        let hero = engine::hero(view);
        let tokens = engine::tokens(cx, view, |i| {
            if i == hero { (Face::InterBlack, true) } else { (Face::InterThin, true) }
        });
        // Potongan kata yang panjang dirapatkan, supaya hurufnya tidak mengecil.
        let long = view.shot.words.iter().any(|w| w.text.chars().count() > 10);
        let loose = if long { 0.25 } else { 1.0 };
        let converge = loose * (0.16 + 0.22 * (1.0 - ease::out_cubic(view.age / view.len())));
        // Jaraknya menyempit selama baris itu, tetapi susunannya dihitung dari yang terlebar.
        let wide: Vec<_> = tokens.iter().map(|t| tracked(t, 0.38 * loose)).collect();
        let options = Fit {
            align: Align::Center,
            leading: 0.55,
            space: 0.7,
            max: cx.tall() * if cx.wide() { 0.17 } else { 0.13 },
            ..Fit::default()
        };
        for placed in fit(&wide, area, options) {
            let Some(p) = view.word(placed.index, 560.0) else { continue };
            let now = tracked(&tokens[placed.index], converge);
            let x = placed.x + (placed.width() - now.word.width * placed.size) / 2.0;
            let count = now.word.glyphs.len().max(1) as f32;
            let ink = Ink { x, ..Ink::of(&placed, WHITE) };
            letters(out, &now.word, ink, Some(placed.index), |k, item| {
                let own = ease::clamp(p * 1.8 - 0.8 * k as f32 / count);
                item.soft = (1.0 - ease::out_cubic(own)) * placed.size * 0.28;
                item.color[3] *= ease::clamp(own * 2.0);
            });
        }
    }
}

impl Theme for Cinematic {
    fn transition(&self, cx: &Cx, view: &View) -> Transition {
        let ms = match cut(cx, view.index) {
            0 => 520.0,
            1 => 340.0,
            _ => 1.0,
        };
        Transition { ms, reveal: Reveal::Cut, old_on_top: true }
    }

    fn partner(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), BLACK));
        let short = cx.w.min(cx.h);
        let p = ease::clamp(view.age / view.len());
        let open = ease::out_cubic(view.age / 900.0);
        let side = view.sign(71);
        let glow = |x: f32, y: f32, rx: f32, ry: f32, tone: f32, soft: f32| {
            Item::base(kind::ELLIPSE, (x, y), (rx, ry), alpha(WHITE, tone)).soft(soft)
        };
        let kind =
            if view.shot.silent { 1 + view.index % 2 } else { cx.choose(view.index, &[0, 1, 2]) };
        match kind {
            // Kata utama raksasa di luar fokus, menajam lalu lewat.
            0 => {
                out.push(glow(
                    cx.w * (0.5 - 0.2 * side),
                    cx.h * 0.5,
                    cx.w * 0.4,
                    cx.h * 0.3,
                    0.14,
                    short * 0.25,
                ));
                let text = view
                    .shot
                    .words
                    .get(engine::hero(view))
                    .map_or(String::new(), |w| w.text.to_uppercase());
                let shaped = cx.fonts.word(Face::InterBlack, &text);
                let size = cx.h * 0.62;
                let x = cx.w / 2.0 - shaped.width * size / 2.0 + side * cx.w * (0.22 - 0.44 * p);
                let inked = Ink {
                    x,
                    y: cx.h / 2.0 + size * 0.36,
                    size,
                    color: alpha(WHITE, 0.55),
                    tracking: 0.0,
                };
                letters(out, &shaped, inked, None, |_, item| {
                    item.soft = short * 0.012 * (1.0 - open) + short * 0.004;
                    item.blur = [short * 0.05, 0.0];
                });
            }
            // Garis-garis cahaya anamorfik dengan kecepatan berbeda.
            1 => {
                for i in 0..7u64 {
                    let y = cx.h * (0.12 + 0.76 * view.random(i + 100));
                    let w = cx.w * (0.2 + 0.5 * view.random(i + 110));
                    let speed = 0.08 + 0.22 * view.random(i + 120);
                    let travel = (view.age * speed * cx.u + view.random(i + 130) * cx.w)
                        .rem_euclid(cx.w + 2.0 * w);
                    let x = if i % 2 == 0 { travel - w } else { cx.w + w - travel };
                    let thick = short * (0.002 + 0.006 * view.random(i + 140));
                    out.push(glow(x, y, w, thick * 5.0, 0.22 * open, thick * 6.0));
                    out.push(glow(x, y, w * 0.6, thick * 0.5, 0.85 * open, thick * 0.5));
                }
                let r = short * 0.09 * (1.0 + 0.25 * cx.beat.downbeat());
                out.push(glow(cx.w * (0.5 + 0.3 * side), cx.h * 0.5, r, r, 0.8 * open, r * 0.8));
            }
            // Bidikan lensa: cincin tipis, garis silang, dan sapuan hitung mundur.
            _ => {
                let (x, y) = (cx.w / 2.0, cx.h / 2.0);
                let thick = (2.0 * cx.u).max(1.0);
                let short = short * if cx.wide() { 1.3 } else { 1.0 };
                out.push(glow(x, y, short * 0.34, short * 0.34, 0.09, short * 0.12));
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
        let streak = |rx: f32, ry: f32, tone: f32, soft: f32| {
            Item::base(kind::ELLIPSE, at, (rx, ry), alpha(WHITE, tone)).soft(soft)
        };
        let hit = 1.0 + 0.4 * cx.beat.downbeat();
        vec![
            streak(radius * 7.0 * hit, radius * 0.35, 0.22, radius * 0.6),
            streak(radius * 3.0, radius * 0.04, 0.8, radius * 0.06),
        ]
    }

    fn seam(&self, _: &View) -> (Color, f32, bool) {
        (BLACK, 20.0, false)
    }

    fn draw(&self, cx: &mut Cx, view: &View, out: &mut Vec<Item>) {
        let leaving = view.exit > 0.0;
        if !leaving {
            out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, cx.h), BLACK));
            let p = ease::clamp(view.age / view.len());
            // Cahaya jauh di luar fokus sebagai kedalaman.
            let side = cx.w.max(cx.h);
            for (seed, size, tone) in [(34, 0.5, 0.11), (36, 0.34, 0.08)] {
                let x = cx.w * (0.5 + 0.36 * view.sign(seed) + 0.05 * p * view.sign(seed + 1));
                let y = cx.h * (0.25 + 0.5 * view.random(seed + 1));
                let half = (side * size / 2.0, side * size / 2.0);
                let glow = Item::base(kind::ELLIPSE, (x, y), half, alpha(WHITE, tone));
                out.push(glow.soft(side * 0.12));
            }
            let light = Item::base(
                kind::ELLIPSE,
                (cx.w * (0.5 - 0.3 * view.sign(32) + 0.08 * p), cx.h * 0.45),
                (cx.w * 0.42, cx.h * 0.42),
                alpha(CHARCOAL, 0.8),
            )
            .soft(cx.h * 0.3);
            out.push(light);
            // Lapisan huruf besar yang tidak fokus.
            let hero = engine::hero(view);
            let text = view.shot.words.get(hero).map_or(String::new(), |w| w.text.to_uppercase());
            let shaped = cx.fonts.word(Face::InterThin, &text);
            let size = cx.h * 0.78;
            let side = view.sign(33);
            let start = if side > 0.0 { cx.w * 0.15 } else { cx.w * 0.85 - shaped.width * size };
            let ink = Ink {
                x: start - side * view.age * 0.035 * cx.u,
                y: cx.h * 0.78,
                size,
                color: alpha(WHITE, 0.07),
                tracking: 0.0,
            };
            letters(out, &shaped, ink, None, |_, item| item.soft = 7.0 * cx.u);
        }
        let from = out.len();
        match composition(cx, view) {
            0 => self.card(cx, view, out),
            1 => self.massive(cx, view, out),
            2 => self.lower(cx, view, out),
            3 => self.current(cx, view, out),
            _ => self.spaced(cx, view, out),
        }
        // Kamera mendekat pelan selama barisnya, dan tersentak sedikit di ketukan pertama.
        let push = 0.985 + 0.02 * ease::clamp(view.age / view.len());
        let kick = 0.012 * cx.beat.downbeat() * cx.energy;
        engine::camera(cx, out, from, push + kick, 0.0, (0.0, 0.0));
        if leaving {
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

    fn overlay(&self, cx: &mut Cx, _: &View, out: &mut Vec<Item>) {
        let bar = bar(cx);
        out.push(Item::rect(Rect::new(0.0, 0.0, cx.w, bar), BLACK));
        out.push(Item::rect(Rect::new(0.0, cx.h - bar, cx.w, bar), BLACK));
    }

    fn post(&self, cx: &Cx, view: &View) -> Post {
        let mut post = Post { grain: 0.085, vignette: 0.55, ..Post::default() };
        match view.shot.section {
            // Jembatan: negatif film, hitam di atas putih.
            Section::Bridge => (post.invert, post.vignette) = (1.0, 0.25),
            Section::Outro | Section::Break => post.vignette = 0.75,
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
