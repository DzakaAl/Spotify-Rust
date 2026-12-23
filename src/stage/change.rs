//! Peralihan tata letak. Tiap tema punya gerakannya sendiri: susunan lama dan baru digambar
//! utuh, lalu dipotong, digeser, dilipat, atau ditutupi bentuk di layar. Tidak ada yang
//! memudar, jadi tidak ada kedipan.
use super::{
    draw::{Clip, Color, Frame, Item, Pane, Rect, ease, hex, kind},
    engine::{Arrangement, FULL, SIDE},
};
use std::f32::consts::PI;

/// Cara satu susunan diletakkan di layar.
#[derive(Clone, Copy)]
struct Layer {
    clip: Rect,
    offset: (f32, f32),
    scale: (f32, f32),
    pivot: (f32, f32),
    mask: Clip,
}

/// Peralihan yang sedang digambar.
struct Turn<'a> {
    old: &'a Arrangement,
    new: &'a Arrangement,
    screen: Rect,
    /// Satuan: 1 sama dengan satu piksel di layar setinggi 1080.
    unit: f32,
    /// Panelnya kiri-kanan, menurut tujuan (atau asal, kalau menyatu).
    side: bool,
    color: Color,
}

impl Turn<'_> {
    fn whole(&self) -> Layer {
        Layer {
            clip: self.screen,
            offset: (0.0, 0.0),
            scale: (1.0, 1.0),
            pivot: (0.0, 0.0),
            mask: Clip::None,
        }
    }

    /// Nilai sepanjang sumbu belahan dijadikan pasangan x dan y.
    fn along(&self, value: f32) -> (f32, f32) {
        if self.side { (value, 0.0) } else { (0.0, value) }
    }

    fn length(&self) -> f32 {
        if self.side { self.screen.w } else { self.screen.h }
    }

    /// Panel susunan itu yang tampak di layar ini.
    fn panels(&self, arr: &Arrangement) -> Vec<Rect> {
        if arr.layout == FULL {
            return vec![self.screen];
        }
        arr.panes
            .iter()
            .map(|r| intersect(*r, self.screen))
            .filter(|r| r.w > 0.0 && r.h > 0.0)
            .collect()
    }
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Rect::new(
        x,
        y,
        (a.right().min(b.right()) - x).max(0.0),
        (a.bottom().min(b.bottom()) - y).max(0.0),
    )
}

/// Menambahkan satu susunan ke bingkai lewat lapisan itu.
fn lay(out: &mut Frame, source: &Frame, layer: Layer) {
    let (sx, sy) = layer.scale;
    let ids: Vec<Option<u8>> = source
        .panes
        .iter()
        .map(|pane| {
            let c = pane.clip;
            let x = (c.x + layer.offset.0 - layer.pivot.0) * sx + layer.pivot.0;
            let y = (c.y + layer.offset.1 - layer.pivot.1) * sy + layer.pivot.1;
            let clip = intersect(Rect::new(x, y, c.w * sx, c.h * sy), layer.clip);
            (clip.w > 0.0 && clip.h > 0.0).then(|| {
                out.pane(Pane {
                    offset: (pane.offset.0 + layer.offset.0, pane.offset.1 + layer.offset.1),
                    clip,
                    scale: layer.scale,
                    pivot: layer.pivot,
                    mask: layer.mask,
                })
            })
        })
        .collect();
    for item in &source.items {
        if let Some(Some(pane)) = ids.get(usize::from(item.pane)) {
            out.items.push(Item { pane: *pane, ..*item });
        }
    }
}

/// Swiss: layar diiris menjadi petak-petak yang bergeser berlawanan lalu tersusun lagi.
fn slices(turn: &Turn, out: &mut Frame, old: &Frame, new: &Frame, q: f32) {
    const COUNT: usize = 6;
    let Turn { screen, side, .. } = *turn;
    let step = if side { screen.w } else { screen.h } / COUNT as f32;
    // Irisannya sejajar garis pemisah, dan bergerak di sepanjang irisannya sendiri.
    let long = if side { screen.h } else { screen.w };
    for i in 0..COUNT {
        let rank = if turn.new.layout == FULL { COUNT - 1 - i } else { i };
        let p = ease::in_out(q * 1.5 - 0.5 * rank as f32 / (COUNT - 1) as f32);
        let way = if i % 2 == 0 { 1.0 } else { -1.0 };
        let strip = if side {
            Rect::new(step * i as f32, 0.0, step, screen.h)
        } else {
            Rect::new(0.0, step * i as f32, screen.w, step)
        };
        let moved = |by: f32| Layer {
            clip: strip,
            offset: if side { (0.0, by) } else { (by, 0.0) },
            ..turn.whole()
        };
        lay(out, old, moved(way * long * p));
        lay(out, new, moved(-way * long * (1.0 - p)));
    }
    let thick = 7.0 * turn.unit * (PI * q).sin();
    for i in 1..COUNT {
        let at = step * i as f32 - thick / 2.0;
        out.items.push(Item::rect(
            if side {
                Rect::new(at, 0.0, thick, screen.h)
            } else {
                Rect::new(0.0, at, screen.w, thick)
            },
            turn.color,
        ));
    }
}

/// Editorial: halaman dilipat pelan, lalu diselesaikan cepat.
fn folds(turn: &Turn, out: &mut Frame, old: &Frame, new: &Frame, q: f32) {
    let p = if q < 0.6 {
        0.3 * (q / 0.6 * PI / 2.0).sin()
    } else {
        0.3 + 0.7 * ease::in_out((q - 0.6) / 0.4)
    };
    let screen = turn.screen;
    let length = turn.length();
    let scaled = |v: f32| if turn.side { (v, 1.0) } else { (1.0, v) };
    // Sehelai halaman: menempel di `hinge`, selebar `wide` dari panjang asalnya.
    let leaf = |out: &mut Frame, source: &Frame, from: f32, to: f32, far: bool, wide: f32| {
        let hinge = if far { to } else { from };
        let shown = (to - from) * wide;
        let start = if far { hinge - shown } else { hinge };
        let area = |at: f32, size: f32| {
            if turn.side {
                Rect::new(at, 0.0, size, screen.h)
            } else {
                Rect::new(0.0, at, screen.w, size)
            }
        };
        let free = if far { start } else { start + shown };
        // Bayangan jatuh di bawah tepi yang terangkat.
        let lift = (PI * p).sin();
        let shade = 70.0 * turn.unit * lift;
        out.items.push(
            Item::rect(area(free - shade / 2.0, shade), [0.0, 0.0, 0.0, 0.45]).soft(shade / 2.0),
        );
        lay(
            out,
            source,
            Layer {
                clip: area(start, shown),
                scale: scaled(wide),
                pivot: turn.along(hinge),
                ..turn.whole()
            },
        );
        let edge = 12.0 * turn.unit * lift;
        let at = if far { free } else { free - edge };
        out.items.push(Item::rect(area(at, edge), hex(0xf4efe4)));
    };
    if turn.old.layout == FULL {
        // Halaman lama terbelah dua dan terlipat ke tepi luarnya.
        lay(out, new, turn.whole());
        leaf(out, old, 0.0, length / 2.0, false, 1.0 - p);
        leaf(out, old, length / 2.0, length, true, 1.0 - p);
    } else if turn.new.layout == FULL {
        // Dua helai membuka dari tepi luar dan bertemu di tengah.
        lay(out, old, turn.whole());
        leaf(out, new, 0.0, length / 2.0, false, p);
        leaf(out, new, length / 2.0, length, true, p);
    } else {
        lay(out, old, turn.whole());
        leaf(out, new, 0.0, length, false, p);
    }
}

/// Letak rata-rata huruf liriknya di layar, sepanjang sumbu itu.
fn middle(frame: &Frame, side: bool) -> Option<f32> {
    let places: Vec<f32> = frame
        .items
        .iter()
        .filter(|item| item.word.is_some())
        .map(|item| {
            let pane = frame.panes.get(usize::from(item.pane)).map_or((0.0, 0.0), |p| p.offset);
            if side { item.center[0] + pane.0 } else { item.center[1] + pane.1 }
        })
        .collect();
    (!places.is_empty()).then(|| places.iter().sum::<f32>() / places.len() as f32)
}

/// Sinema: sapuan kamera dengan kabur searah, dan bilah hitam yang memotong di belahannya.
fn whip(turn: &Turn, out: &mut Frame, old: &Frame, new: &Frame, q: f32) {
    let e = ease::in_out(q);
    let length = turn.length();
    // Arahnya dipilih supaya lirik baru masuk sebelum yang lama habis keluar. Kalau panelnya
    // tersebar di beberapa layar, semua layar bergerak searah.
    let inside = |arr: &Arrangement| arr.panes.iter().all(|r| intersect(*r, turn.screen) == *r);
    let way = match (middle(old, turn.side), middle(new, turn.side)) {
        (Some(from), Some(to)) if inside(turn.old) && inside(turn.new) => {
            if to <= from {
                1.0
            } else {
                -1.0
            }
        }
        _ if turn.new.layout == FULL => -1.0,
        _ => 1.0,
    };
    let moved = |by: f32| Layer { offset: turn.along(by), ..turn.whole() };
    lay(out, old, moved(-way * length * e));
    lay(out, new, moved(way * length * (1.0 - e)));
    let peak = (PI * q).sin().max(0.0);
    let screen = turn.screen;
    let bar = screen.w.min(screen.h) * 0.13 * peak;
    let black = hex(0x000000);
    // Letterbox menyempit searah gerak; satu bilah lagi tepat di garis belahnya.
    let bars = if turn.side {
        [
            Rect::new(0.0, 0.0, screen.w, bar),
            Rect::new(0.0, screen.h - bar, screen.w, bar),
            Rect::new((screen.w - bar) / 2.0, 0.0, bar, screen.h),
        ]
    } else {
        [
            Rect::new(0.0, 0.0, bar, screen.h),
            Rect::new(screen.w - bar, 0.0, bar, screen.h),
            Rect::new(0.0, (screen.h - bar) / 2.0, screen.w, bar),
        ]
    };
    out.items.extend(bars.map(|r| Item::rect(r, black)));
    // Lebih jauh dari ini, huruf tipis pecah menjadi garis-garis.
    let blur = turn.along(length * 0.07 * peak * peak);
    out.post.whip = [blur.0, blur.1];
}

/// Geometri: lingkaran dan segitiga membesar, dan isinya terlihat di dalamnya.
fn shapes(turn: &Turn, out: &mut Frame, old: &Frame, new: &Frame, q: f32) {
    lay(out, old, turn.whole());
    let e = ease::in_out(q);
    let merging = turn.new.layout == FULL;
    let switching = !merging && turn.old.layout != FULL;
    for (i, area) in turn.panels(turn.new).into_iter().enumerate() {
        let (x, y) = area.center();
        let reach = (area.w / 2.0).hypot(area.h / 2.0) + 2.0;
        let triangle = merging || (switching && i % 2 == 1);
        // Bentuk berwarna sedikit lebih besar, menjadi tepinya.
        let rim = 42.0 * turn.unit;
        let color = if i % 2 == 0 { hex(0xf2b705) } else { turn.color };
        let (mask, edge) = if triangle {
            let radius = 2.0 * reach * e;
            let outer = radius + 2.0 * rim * e.min(0.5) * 2.0;
            let shape = Item::shape(
                kind::TRIANGLE,
                (x, y - outer / 4.0),
                (outer * 0.866, outer * 0.75),
                color,
            );
            (Clip::Triangle(x, y, radius), shape)
        } else {
            let radius = reach * e;
            (
                Clip::Circle(x, y, radius),
                Item::circle(x, y, radius + rim * (4.0 * e).min(1.0), color),
            )
        };
        out.items.push(edge.clipped(Clip::Rect(area)));
        lay(out, new, Layer { clip: area, mask, ..turn.whole() });
    }
}

/// Saat lembaran pertama kali menyentuh tempatnya.
const HIT: f32 = 1.0 / 2.75;

/// Jatuh yang makin cepat, lalu dua pantulan kecil.
fn bounce(p: f32) -> f32 {
    let at = |from: f32, base: f32| 7.5625 * (p - from) * (p - from) + base;
    if p < HIT {
        at(0.0, 0.0)
    } else if p < 2.0 / 2.75 {
        at(1.5 / 2.75, 0.75)
    } else if p < 2.5 / 2.75 {
        at(2.25 / 2.75, 0.9375)
    } else {
        at(2.625 / 2.75, 0.984375).min(1.0)
    }
}

/// Memphis: lembaran kertas sobek jatuh, memantul, dan meregang.
fn sheets(turn: &Turn, out: &mut Frame, old: &Frame, new: &Frame, q: f32) {
    lay(out, old, turn.whole());
    let screen = turn.screen;
    for (i, area) in turn.panels(turn.new).into_iter().enumerate() {
        let p = ((q - 0.12 * i as f32) / 0.88).clamp(0.0, 1.0);
        let fall = bounce(p);
        // Panel kiri-kanan datang dari atas dan bawah; panel atas-bawah dari kiri dan kanan.
        let way = if i % 2 == 0 { -1.0 } else { 1.0 };
        let upright = turn.side || turn.new.layout == FULL;
        let long = if upright { screen.h } else { screen.w };
        let by = way * (long + 60.0 * turn.unit) * (1.0 - fall);
        let offset = if upright { (0.0, by) } else { (by, 0.0) };
        // Meregang saat melaju, menciut sebentar saat mendarat.
        let stretch = if p < HIT {
            1.0 + 0.3 * p / HIT
        } else {
            1.0 - 0.12 * ((p - HIT) / HIT * PI).sin().max(0.0)
        };
        let squash = 1.0 / stretch.sqrt();
        let scale = if upright { (squash, stretch) } else { (stretch, squash) };
        let (x, y) = area.center();
        let (w, h) = (area.w * scale.0, area.h * scale.1);
        let place = Rect::new(x - w / 2.0 + offset.0, y - h / 2.0 + offset.1, w, h);
        let rim = 30.0 * turn.unit * (1.0 - q * q * q);
        let paper = place.inset(-rim, -rim);
        let rough = 22.0 * turn.unit;
        let seed = 3.0 + i as f32 * 5.0;
        let shadow = Rect::new(paper.x + rim * 0.6, paper.y + rim * 0.6, paper.w, paper.h);
        out.items.push(Item::torn(shadow, rough, seed, hex(0x17130f)));
        out.items.push(Item::torn(paper, rough, seed, hex(0xfffdf6)));
        // Potongan layernya dalam koordinat sebelum digeser dan diregang.
        let layer = Layer {
            clip: intersect(place, screen),
            offset: (offset.0, offset.1),
            scale,
            pivot: (x + offset.0, y + offset.1),
            mask: Clip::None,
        };
        lay(out, new, layer);
    }
}

/// Susunan lama beralih ke yang baru; `q` 0 sampai 1. `color` warna garis pemisah temanya.
pub fn mix(
    theme: u32,
    (old, new): (&Arrangement, &Arrangement),
    (before, after): (&Frame, &Frame),
    q: f32,
    color: Color,
) -> Frame {
    let screen = Rect::new(0.0, 0.0, new.size.0, new.size.1);
    let side = if new.layout == FULL { old.layout == SIDE } else { new.layout == SIDE };
    let turn = Turn { old, new, screen, unit: new.size.0.min(new.size.1) / 1080.0, side, color };
    let q = q.clamp(0.0, 1.0);
    let mut out = Frame::default();
    // Panel pertama selalu selayar; hiasan bingkai digambar di sana.
    out.pane(Pane::plain((0.0, 0.0), screen));
    let change = match theme {
        0 => slices,
        1 => folds,
        2 => whip,
        3 => shapes,
        _ => sheets,
    };
    change(&turn, &mut out, before, after, q);
    out
}
