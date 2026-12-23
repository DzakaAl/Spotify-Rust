//! Proses panggung: jendela layar penuh, masukan dari aplikasi, dan tombol.
use super::{
    FLAG,
    clock::{PositionClock, TAPS, Tapped, Taps},
    desk,
    draw::{Frame, Item, Rect, alpha, hex, kind},
    engine::{self, Arrangement, CHANGE, LAYOUTS, THEMES},
    ipc::{FromStage, ToStage, read_lines},
    layout::Label,
    ordered,
    render::{self, Renderer},
    score::Score,
    setup,
    text::{Face, Fonts},
};
use crate::lyrics::Line;
use slint::winit_030::winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
    window::{Fullscreen, Window, WindowAttributes, WindowId},
};
use std::{
    io::Write,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Lama tombol dan kursor tetap tampil sesudah tetikus digerakkan.
const CONTROLS: Duration = Duration::from_millis(2500);
/// Seberapa sering susunan layar diperiksa.
const WATCH: Duration = Duration::from_secs(1);
/// Waktu per bingkai untuk menyiapkan huruf, supaya gerak tidak tersendat.
const PREPARE: Duration = Duration::from_millis(4);
const AHEAD: Duration = Duration::from_millis(2);

pub enum Input {
    Message(ToStage),
    /// Aplikasinya menutup pipa: panggung ikut berakhir.
    End,
}

struct Screen {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    cursor: (f32, f32),
    /// Letak layarnya di meja, untuk susunan antar layar.
    place: (i32, i32, u32, u32),
    /// Bingkai baris berikutnya yang hurufnya belum semuanya disiapkan.
    ahead: Option<Frame>,
    /// Baris yang terakhir disiapkan.
    warmed: Option<usize>,
}

struct Song {
    uri: String,
    duration: u64,
}

struct Stage {
    screens: Vec<Screen>,
    instance: Option<wgpu::Instance>,
    renderer: Option<Renderer>,
    fonts: Fonts,
    layout: Vec<(i32, i32, u32, u32)>,
    theme: u32,
    story: bool,
    arranged: u32,
    /// Tema, tata letak, dan story yang sedang digambar. Pilihan baru baru dipakai sesudah
    /// hurufnya siap; `None` sebelum bingkai pertama.
    shown: Option<(u32, u32, bool)>,
    /// Tata letak sebelumnya dan kapan peralihannya mulai.
    change: Option<(u32, Instant)>,
    taps: Taps,
    /// Tempo ketukan lagu yang sedang diputar.
    tapped: Option<(String, Tapped)>,
    /// Keterangan ketukan di layar: jumlah ketukan dan sampai kapan tampil.
    feedback: Option<(usize, Instant)>,
    names: Vec<String>,
    song: Song,
    lines: Vec<Line>,
    score: Score,
    clock: PositionClock,
    begun: Instant,
    closed: bool,
    controls: Option<Instant>,
    watched: Instant,
    /// Permukaan sedang tidak bisa digambar; dicoba lagi nanti, bukan terus-menerus.
    stalled: Option<Instant>,
    /// Kualitas bidang gambar, diturunkan kalau bingkai terlalu lama.
    quality: f32,
    drawn: Option<Instant>,
    slow: f32,
    steady: u32,
    #[cfg(debug_assertions)]
    measure: Measure,
    #[cfg(debug_assertions)]
    done: usize,
}

/// Catatan bingkai per detik untuk mengukur di perangkat nyata.
#[cfg(debug_assertions)]
#[derive(Default)]
struct Measure {
    since: Option<Instant>,
    frames: u32,
    work: Duration,
    worst: f32,
}

fn send(message: FromStage) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(message.line().as_bytes()).and_then(|()| out.flush());
}

fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::<Input>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    std::thread::spawn(move || {
        read_lines(std::io::stdin().lock(), |line| {
            if let Some(message) = ToStage::parse(line) {
                let _ = proxy.send_event(Input::Message(message));
            }
        });
        let _ = proxy.send_event(Input::End);
    });
    let mut stage = Stage {
        screens: Vec::new(),
        instance: None,
        renderer: None,
        fonts: Fonts::new(),
        layout: Vec::new(),
        theme: 0,
        story: false,
        arranged: 0,
        shown: None,
        change: None,
        taps: Taps::default(),
        tapped: None,
        feedback: None,
        names: Vec::new(),
        song: Song { uri: String::new(), duration: 0 },
        lines: Vec::new(),
        score: Score::new("", 0, &[]),
        clock: PositionClock::default(),
        begun: Instant::now(),
        closed: false,
        controls: None,
        watched: Instant::now(),
        stalled: None,
        quality: 1.0,
        drawn: None,
        slow: 16.0,
        steady: 0,
        #[cfg(debug_assertions)]
        measure: Measure::default(),
        #[cfg(debug_assertions)]
        done: 0,
    };
    Ok(event_loop.run_app(&mut stage)?)
}

/// Bagian jendela yang dipakai: seluruhnya, atau bingkai 9:16 di tengah.
fn area(width: u32, height: u32, story: bool) -> (u32, u32, u32, u32) {
    let narrow = height * 9 / 16;
    if story && narrow < width && narrow > 0 {
        ((width - narrow) / 2, 0, narrow, height)
    } else {
        (0, 0, width, height)
    }
}

/// Perintah untuk satu tombol papan ketik. Angka nol di papan angka juga berlaku, dengan
/// atau tanpa NumLock.
fn command(logical: Key<&str>, physical: PhysicalKey) -> Option<&'static str> {
    if physical == PhysicalKey::Code(KeyCode::Numpad0) {
        return Some("0");
    }
    Some(match logical {
        Key::Named(NamedKey::Escape) => "esc",
        Key::Named(NamedKey::Space) => "spasi",
        Key::Named(NamedKey::ArrowRight) | Key::Character("t" | "T") => "t",
        Key::Character("l" | "L") => "l",
        Key::Character("b" | "B") => "b",
        Key::Character("0") => "0",
        _ => return None,
    })
}

/// Letak bilah tombol di dalam bingkai selebar `w`.
struct Buttons {
    bar: Rect,
    layout: Rect,
    tap: Rect,
    /// Hanya ada kalau temponya dari ketukan.
    reset: Option<Rect>,
    next: Rect,
    close: Rect,
}

fn buttons(w: f32, unit: f32, tapped: bool) -> Buttons {
    let height = 68.0 * unit;
    let count = if tapped { 5.0 } else { 4.0 };
    let width = (250.0 * unit + count * height).min(w);
    let bar = Rect::new((w - width) / 2.0, 26.0 * unit, width, height);
    let slot =
        |from_right: f32| Rect::new(bar.right() - from_right * height, bar.y, height, height);
    Buttons {
        bar,
        layout: slot(count),
        tap: slot(count - 1.0),
        reset: tapped.then(|| slot(3.0)),
        next: slot(2.0),
        close: slot(1.0),
    }
}

impl Stage {
    fn now(&self) -> f64 {
        self.begun.elapsed().as_secs_f64() * 1000.0
    }

    fn exit(&mut self, event_loop: &ActiveEventLoop, message: FromStage) {
        // Perintah tutup dan pipa yang ditutup bisa datang berurutan; cukup dijawab sekali.
        if std::mem::replace(&mut self.closed, true) {
            return;
        }
        send(message);
        // Permukaan dilepas sebelum jendela dan perangkatnya.
        self.screens.clear();
        event_loop.exit();
    }

    fn redraw(&self) {
        self.screens.iter().for_each(|screen| screen.window.request_redraw());
    }

    fn rescore(&mut self) {
        let song = &self.song;
        self.score = Score::new(&song.uri, song.duration, &self.lines);
        if let Some((_, tempo)) = self.tapped.as_ref().filter(|(uri, _)| *uri == song.uri) {
            self.score.tempo = tempo.estimated();
        }
    }

    fn next_layout(&mut self) {
        self.arranged = (self.arranged + 1) % LAYOUTS;
        send(FromStage::Layout(self.arranged));
    }

    fn wanted(&self) -> (u32, u32, bool) {
        (self.theme, self.arranged, self.story)
    }

    /// Menyiapkan huruf pilihan baru sedikit demi sedikit sambil gambar lama tetap jalan.
    /// Sesudah semuanya siap barulah dipakai, dengan peralihan kalau tata letaknya berubah.
    fn get_ready(&mut self) {
        let wanted = self.wanted();
        if self.shown == Some(wanted) {
            return;
        }
        let until = Instant::now() + PREPARE;
        let t = self.clock.at_now(self.now()) as f32;
        let shot = self.score.shots.get(self.score.shot_at(t));
        // Semua kata baris ini sudah tampil menjelang akhirnya.
        let settled = shot.map_or(t, |shot| shot.start + (shot.end - shot.start) * 0.9);
        for i in 0..self.screens.len() {
            let arr = self.arrangement(i, self.arranged);
            for at in [t, settled] {
                let frame =
                    engine::compose_layout(&self.score, &mut self.fonts, self.theme, &arr, at);
                let Some(renderer) = &mut self.renderer else { return };
                if !renderer.prepare(&frame, &mut self.fonts, until) {
                    return;
                }
            }
        }
        if let Some((_, old, _)) = self.shown
            && old != self.arranged
        {
            self.change = Some((old, Instant::now()));
        }
        self.shown = Some(wanted);
        self.screens.iter_mut().for_each(|s| s.warmed = None);
        // Layar lain mungkin sudah menggambar yang lama, dan saat dijeda tidak digambar lagi.
        self.redraw();
    }

    fn tap(&mut self) {
        // Saat dijeda posisinya diam, jadi tidak ada yang bisa diukur.
        if !self.clock.playing() || self.song.uri.is_empty() {
            return;
        }
        let now = self.now();
        let (count, tempo) = self.taps.tap(now, self.clock.at_now(now));
        self.feedback = Some((count, Instant::now() + CONTROLS));
        if let Some(tempo) = tempo {
            self.set_tempo(Some(tempo));
        }
    }

    fn set_tempo(&mut self, tempo: Option<Tapped>) {
        self.tapped = tempo.map(|tempo| (self.song.uri.clone(), tempo));
        self.rescore();
        send(FromStage::Tempo { uri: self.song.uri.clone(), tempo });
    }

    fn reset_tempo(&mut self) {
        self.taps.clear();
        self.set_tempo(None);
        self.feedback = Some((0, Instant::now() + CONTROLS));
    }

    fn open(&mut self, event_loop: &ActiveEventLoop, chosen: i32) -> Option<()> {
        let display = Box::new(event_loop.owned_display_handle());
        let instance = wgpu::Instance::new(
            wgpu::InstanceDescriptor::new_with_display_handle_from_env(display),
        );
        let found = ordered(event_loop.available_monitors().collect());
        self.layout = setup(&found);
        let places: Vec<_> = found.iter().map(desk).collect();
        let picked: Vec<_> = match usize::try_from(chosen) {
            Ok(chosen) => found.into_iter().skip(chosen).take(1).map(Some).collect(),
            Err(_) => found.into_iter().map(Some).collect(),
        };
        let test = cfg!(debug_assertions)
            .then(|| std::env::var("UJI_PANGGUNG_UKURAN").ok())
            .flatten()
            .and_then(|size| {
                let (w, h) = size.split_once('x')?;
                Some(LogicalSize::new(w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
            });
        let picked = if picked.is_empty() || test.is_some() { vec![None] } else { picked };
        let first = usize::try_from(chosen).unwrap_or(0);
        for (number, monitor) in picked.into_iter().enumerate() {
            let place = places.get(first + number).copied().unwrap_or_default();
            #[allow(unused_mut)]
            let mut attributes =
                WindowAttributes::default().with_title("Spotify").with_decorations(false);
            attributes = match test {
                Some(size) => attributes.with_inner_size(size),
                None => attributes.with_fullscreen(Some(Fullscreen::Borderless(monitor))),
            };
            #[cfg(target_os = "linux")]
            {
                use slint::winit_030::winit::platform::wayland::WindowAttributesExtWayland;
                attributes = attributes.with_name("spotify-rust", FLAG);
            }
            let window = Arc::new(event_loop.create_window(attributes).ok()?);
            let surface = instance.create_surface(window.clone()).ok()?;
            if self.renderer.is_none() {
                let adapter = render::adapter(&instance, Some(&surface))?;
                let formats = surface.get_capabilities(&adapter).formats;
                // Warnanya sudah dalam sRGB, jadi permukaannya tidak boleh mengubahnya lagi.
                let format = *formats.iter().find(|f| !f.is_srgb()).or(formats.first())?;
                self.renderer = Some(Renderer::new(&adapter, format)?);
                self.screens.push(self.configure(&adapter, window, surface, format, place)?);
            } else {
                let adapter = render::adapter(&instance, Some(&surface))?;
                let format = self.screens.first()?.config.format;
                self.screens.push(self.configure(&adapter, window, surface, format, place)?);
            }
        }
        self.instance = Some(instance);
        Some(())
    }

    fn configure(
        &self,
        adapter: &wgpu::Adapter,
        window: Arc<Window>,
        surface: wgpu::Surface<'static>,
        format: wgpu::TextureFormat,
        place: (i32, i32, u32, u32),
    ) -> Option<Screen> {
        let size = window.inner_size();
        let mut config =
            surface.get_default_config(adapter, size.width.max(1), size.height.max(1))?;
        config.format = format;
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = 2;
        surface.configure(&self.renderer.as_ref()?.device, &config);
        window.set_cursor_visible(false);
        let cursor = (-1.0, -1.0);
        Some(Screen { window, surface, config, cursor, place, ahead: None, warmed: None })
    }

    fn message(&mut self, event_loop: &ActiveEventLoop, message: ToStage) {
        match message {
            ToStage::Open { screen, theme, story, layout, names } => {
                (self.theme, self.story, self.names) = (theme, story, names);
                self.arranged = layout;
                if self.renderer.is_none() && self.open(event_loop, screen).is_none() {
                    return self.exit(event_loop, FromStage::NoGpu);
                }
            }
            ToStage::Theme { theme, story, layout } => {
                if (theme, story, layout) == (self.theme, self.story, self.arranged) {
                    return;
                }
                (self.theme, self.story, self.arranged) = (theme, story, layout);
                self.screens.iter_mut().for_each(|s| s.warmed = None);
            }
            ToStage::Tempo { uri, tempo } => {
                // Tempo lagu lain yang datang terlambat diabaikan.
                if uri != self.song.uri {
                    return;
                }
                let found = tempo.map(|tempo| (uri, tempo));
                if found == self.tapped {
                    return;
                }
                self.tapped = found;
                self.rescore();
            }
            ToStage::Song { uri, duration } => {
                // Lirik lagu lama tidak boleh ikut ke lagu baru.
                if uri != self.song.uri {
                    self.lines.clear();
                    self.taps.clear();
                    self.tapped = None;
                    self.feedback = None;
                }
                self.song = Song { uri, duration };
                self.rescore();
            }
            ToStage::Lyrics(lines) => {
                self.lines = lines;
                self.rescore();
                self.screens.iter_mut().for_each(|s| s.warmed = None);
            }
            ToStage::Position { ms, at, playing } => {
                // Pesannya bisa tertunda; selisih jam dinding ditambahkan selama diputar.
                let late = if playing { unix_ms().saturating_sub(at).min(2000) } else { 0 };
                let now = self.now();
                let same = !playing && !self.clock.playing() && self.clock.at_now(now) == ms as f64;
                self.clock.update((ms + late) as f64, playing, now);
                if same {
                    return;
                }
                self.drawn = None;
            }
            ToStage::Close => return self.exit(event_loop, FromStage::Closed),
        }
        self.redraw();
    }

    fn controls(&mut self, frame: &mut Frame, (w, unit): (f32, f32)) {
        let now = Instant::now();
        let white = hex(0xffffff);
        let black = alpha(hex(0x000000), 0.82);
        let from = frame.items.len();
        let items = &mut frame.items;
        let line = 4.0 * unit;
        let bar_of = |r: Rect| Item::rect(r, black).with([r.h / 2.0, 0.0, 0.0, 0.0]);
        if let Some((count, _)) = self.feedback.filter(|(_, until)| *until > now) {
            let pill = Rect::new(w / 2.0 - 160.0 * unit, 106.0 * unit, 320.0 * unit, 60.0 * unit);
            items.push(bar_of(pill));
            for i in 0..TAPS {
                let x = pill.x + (36.0 + 28.0 * i as f32) * unit;
                let y = pill.y + pill.h / 2.0;
                items.push(if i < count {
                    Item::circle(x, y, 9.0 * unit, white)
                } else {
                    Item::ring(x, y, 9.0 * unit, 2.5 * unit, white)
                });
            }
            // Tanda "~" berarti masih perkiraan.
            let bpm = 60_000.0 / self.score.tempo.period.max(1.0);
            let text = if self.tapped.is_some() {
                format!("{bpm:.0} BPM")
            } else {
                format!("~{bpm:.0} BPM")
            };
            let label = Label {
                face: Face::InterMedium,
                size: 28.0 * unit,
                color: white,
                tracking: 0.02,
                text: &text,
            };
            let at = (pill.right() - 28.0 * unit, pill.y + pill.h / 2.0 + 10.0 * unit);
            label.draw(items, &mut self.fonts, at, 1.0, 170.0 * unit);
        }
        if self.controls.is_some_and(|until| until > now) {
            let b = buttons(w, unit, self.tapped.is_some());
            items.push(bar_of(b.bar));
            let name = self.names.get(self.theme as usize).cloned().unwrap_or_default();
            let label = Label {
                face: Face::InterMedium,
                size: 26.0 * unit,
                color: white,
                tracking: 0.02,
                text: &name,
            };
            label.draw(
                items,
                &mut self.fonts,
                (b.bar.x + 34.0 * unit, b.bar.y + b.bar.h / 2.0 + 9.0 * unit),
                0.0,
                (b.layout.x - b.bar.x - 40.0 * unit).max(1.0),
            );
            let stroke = |items: &mut Vec<Item>, at: (f32, f32), length: f32, angle: f32| {
                let r = Rect::new(at.0 - length / 2.0, at.1 - line / 2.0, length, line);
                items.push(Item::rect(r, white).rotate(angle));
            };
            // Ikon tata letak: bingkai dengan garis pemisah sesuai pilihannya.
            let (x, y) = b.layout.center();
            let (half_w, half_h) = (18.0 * unit, 13.0 * unit);
            let quarter = std::f32::consts::FRAC_PI_2;
            for side in [-1.0, 1.0] {
                stroke(items, (x, y + side * half_h), 2.0 * half_w + line, 0.0);
                stroke(items, (x + side * half_w, y), 2.0 * half_h, quarter);
            }
            match self.arranged {
                engine::SIDE => stroke(items, (x, y), 2.0 * half_h, quarter),
                engine::STACKED => stroke(items, (x, y), 2.0 * half_w, 0.0),
                _ => {}
            }
            // Ketuk tempo: lingkaran dengan titik.
            let (x, y) = b.tap.center();
            items.push(Item::ring(x, y, 17.0 * unit, line, white));
            items.push(Item::circle(x, y, 7.0 * unit, white));
            // Kembali ke perkiraan: panah melingkar.
            if let Some(reset) = b.reset {
                let (x, y) = reset.center();
                items.push(Item::ring(x, y, 15.0 * unit, line, white));
                items.push(Item::rect(
                    Rect::new(x - 20.0 * unit, y - 14.0 * unit, 12.0 * unit, 14.0 * unit),
                    black,
                ));
                let tip = (8.0 * unit, 7.0 * unit);
                items.push(
                    Item::shape(kind::TRIANGLE, (x - 12.0 * unit, y - 2.0 * unit), tip, white)
                        .rotate(std::f32::consts::PI),
                );
            }
            let (x, y) = b.next.center();
            stroke(items, (x, y - 6.0 * unit), 18.0 * unit, 0.79);
            stroke(items, (x, y + 6.0 * unit), 18.0 * unit, -0.79);
            let (x, y) = b.close.center();
            stroke(items, (x, y), 26.0 * unit, 0.79);
            stroke(items, (x, y), 26.0 * unit, -0.79);
        }
        frame.items[from..].iter_mut().for_each(|item| item.pane = 0);
    }

    /// Susunan tiap layar untuk tata letak itu.
    fn arrangement(&self, i: usize, layout: u32) -> Arrangement {
        let canvas = |screen: &Screen| {
            let area = area(screen.config.width, screen.config.height, self.story);
            (area.2 as f32, area.3 as f32)
        };
        let places: Vec<_> = self.screens.iter().map(|s| s.place).collect();
        let canvases: Vec<_> = self.screens.iter().map(canvas).collect();
        Arrangement::arrange(&places, &canvases, i, layout)
    }

    fn draw(&mut self, id: WindowId) {
        let Some(i) = self.screens.iter().position(|s| s.window.id() == id) else { return };
        let begin = Instant::now();
        self.get_ready();
        let (theme, layout) = self.shown.map_or((self.theme, self.arranged), |s| (s.0, s.1));
        let (width, height) = (self.screens[i].config.width, self.screens[i].config.height);
        let view_area = area(width, height, self.story);
        let canvas = (view_area.2 as f32, view_area.3 as f32);
        let t = self.clock.at_now(self.now()) as f32;
        let new = self.arrangement(i, layout);
        let q = self.change.map(|(_, at)| at.elapsed().as_secs_f32() * 1000.0 / CHANGE);
        let mut frame = match (self.change, q) {
            // Belum ada huruf yang siap: latar hitam sebentar.
            _ if self.shown.is_none() => Frame::default(),
            (Some((old, _)), Some(q)) if q < 1.0 => {
                let old = self.arrangement(i, old);
                let pair = (&old, &new);
                engine::compose_change(&self.score, &mut self.fonts, theme, pair, q, t)
            }
            _ => engine::compose_layout(&self.score, &mut self.fonts, theme, &new, t),
        };
        let unit = canvas.0.min(canvas.1) / 1080.0;
        self.controls(&mut frame, (canvas.0, unit.max(0.5)));
        let wanted = self.wanted();
        let Some(renderer) = &mut self.renderer else { return };
        let screen = &mut self.screens[i];
        use wgpu::CurrentSurfaceTexture as Current;
        let surface = match screen.surface.get_current_texture() {
            Current::Success(texture) | Current::Suboptimal(texture) => texture,
            Current::Outdated | Current::Lost => {
                screen.surface.configure(&renderer.device, &screen.config);
                screen.window.request_redraw();
                return;
            }
            // Tertutup jendela lain.
            _ => {
                self.stalled = Some(Instant::now() + Duration::from_millis(250));
                return;
            }
        };
        let view = surface.texture.create_view(&Default::default());
        renderer.render(&frame, &mut self.fonts, canvas, &view, view_area, self.quality);
        screen.window.pre_present_notify();
        renderer.queue.present(surface);
        // Huruf baris berikutnya disiapkan sedikit demi sedikit, supaya pergantiannya mulus.
        let next = self.score.shot_at(t) + 1;
        if self.clock.playing() && self.change.is_none() && self.shown == Some(wanted) {
            if screen.warmed != Some(next)
                && let Some(shot) = self.score.shots.get(next)
            {
                screen.warmed = Some(next);
                let settled = shot.start + (shot.end - shot.start) * 0.9;
                let score = &self.score;
                screen.ahead =
                    Some(engine::compose_layout(score, &mut self.fonts, theme, &new, settled));
            }
            if let Some(ahead) = &screen.ahead
                && renderer.prepare(ahead, &mut self.fonts, Instant::now() + AHEAD)
            {
                screen.ahead = None;
            }
        }
        if i == 0 {
            self.pace(begin);
        }
    }

    /// Menyesuaikan kualitas dengan jarak antar bingkai selama musik berjalan.
    fn pace(&mut self, begin: Instant) {
        let now = Instant::now();
        #[cfg(debug_assertions)]
        self.note(begin);
        #[cfg(not(debug_assertions))]
        let _ = begin;
        let Some(before) = self.drawn.replace(now) else { return };
        if !self.clock.playing() {
            self.drawn = None;
            return;
        }
        let gap = now.duration_since(before).as_secs_f32() * 1000.0;
        if gap > 250.0 {
            return;
        }
        self.slow += (gap - self.slow) * 0.05;
        if self.slow > 21.0 && self.quality > 0.5 {
            self.quality = (self.quality * 0.8).max(0.5);
            (self.slow, self.steady) = (16.0, 0);
        } else if self.slow < 17.5 && self.quality < 1.0 {
            self.steady += 1;
            if self.steady > 900 {
                (self.quality, self.steady) = ((self.quality / 0.8).min(1.0), 0);
            }
        } else {
            self.steady = 0;
        }
    }

    #[cfg(debug_assertions)]
    fn note(&mut self, begin: Instant) {
        if std::env::var_os("UJI_PANGGUNG_UKUR").is_none() {
            return;
        }
        let measure = &mut self.measure;
        let since = *measure.since.get_or_insert_with(Instant::now);
        let work = begin.elapsed();
        measure.frames += 1;
        measure.work += work;
        measure.worst = measure.worst.max(work.as_secs_f32() * 1000.0);
        if since.elapsed() >= Duration::from_secs(1) {
            let frames = measure.frames as f32;
            let size = self.screens.first().map(|s| (s.config.width, s.config.height));
            eprintln!(
                "UKUR tema {} {size:?}: {:.1} fps, kerja rata-rata {:.1} ms, terlama {:.1} ms, kualitas {}",
                self.theme,
                frames / since.elapsed().as_secs_f32(),
                measure.work.as_secs_f32() * 1000.0 / frames,
                measure.worst,
                self.quality,
            );
            *measure = Measure::default();
        }
    }
}

impl ApplicationHandler<Input> for Stage {
    fn resumed(&mut self, _: &ActiveEventLoop) {}

    fn user_event(&mut self, event_loop: &ActiveEventLoop, input: Input) {
        match input {
            Input::Message(message) => self.message(event_loop, message),
            Input::End => self.exit(event_loop, FromStage::Closed),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(i) = self.screens.iter().position(|s| s.window.id() == id) else { return };
        match event {
            WindowEvent::CloseRequested => self.exit(event_loop, FromStage::Closed),
            WindowEvent::RedrawRequested => self.draw(id),
            WindowEvent::Resized(size) => {
                let screen = &mut self.screens[i];
                if let Some(renderer) = &self.renderer
                    && size.width > 0
                    && size.height > 0
                {
                    (screen.config.width, screen.config.height) = (size.width, size.height);
                    screen.surface.configure(&renderer.device, &screen.config);
                    screen.window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let screen = &mut self.screens[i];
                let at = (position.x as f32, position.y as f32);
                // Posisi pertama datang sendiri saat jendela muncul di bawah kursor.
                let first = screen.cursor.0 < 0.0;
                if !first && at != screen.cursor {
                    screen.window.set_cursor_visible(true);
                    self.controls = Some(Instant::now() + CONTROLS);
                    screen.window.request_redraw();
                }
                screen.cursor = at;
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let screen = &self.screens[i];
                let view = area(screen.config.width, screen.config.height, self.story);
                let (x, y) = (screen.cursor.0 - view.0 as f32, screen.cursor.1 - view.1 as f32);
                let unit = (view.2.min(view.3) as f32 / 1080.0).max(0.5);
                let b = buttons(view.2 as f32, unit, self.tapped.is_some());
                let inside = |r: Rect| x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom();
                let shown = self.controls.is_some_and(|until| until > Instant::now());
                self.controls = Some(Instant::now() + CONTROLS);
                screen.window.set_cursor_visible(true);
                if shown && inside(b.close) {
                    return self.exit(event_loop, FromStage::Closed);
                }
                if shown && inside(b.next) {
                    self.next_theme();
                } else if shown && inside(b.layout) {
                    self.next_layout();
                } else if shown && inside(b.tap) {
                    self.tap();
                } else if shown && b.reset.is_some_and(inside) {
                    self.reset_tempo();
                }
                self.redraw();
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                if let Some(name) = command(event.logical_key.as_ref(), event.physical_key) {
                    self.key(event_loop, name);
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if self.controls.is_some_and(|until| until <= now) {
            self.controls = None;
            self.screens.iter().for_each(|s| s.window.set_cursor_visible(false));
            self.redraw();
        }
        if self.feedback.is_some_and(|(_, until)| until <= now) {
            self.feedback = None;
            self.redraw();
        }
        if self.change.is_some_and(|(_, at)| at.elapsed().as_secs_f32() * 1000.0 >= CHANGE) {
            self.change = None;
            self.redraw();
        }
        if !self.screens.is_empty() && now >= self.watched + WATCH {
            self.watched = now;
            let found = setup(&ordered(event_loop.available_monitors().collect()));
            if !found.is_empty() && found != self.layout {
                return self.exit(event_loop, FromStage::Closed);
            }
        }
        // Dijeda berarti tidak ada gambar ulang sama sekali.
        if self.stalled.is_some_and(|until| until <= now) {
            self.stalled = None;
            self.redraw();
        }
        let preparing = !self.screens.is_empty() && self.shown != Some(self.wanted());
        if (self.clock.playing() || self.change.is_some() || preparing) && self.stalled.is_none() {
            self.redraw();
        }
        let mut wake = self.watched + WATCH;
        if let Some(until) = self.stalled {
            wake = wake.min(until);
        }
        if let Some(until) = self.controls {
            wake = wake.min(until);
        }
        if let Some((_, until)) = self.feedback {
            wake = wake.min(until);
        }
        #[cfg(debug_assertions)]
        if let Some(until) = self.script(event_loop) {
            wake = wake.min(until);
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(wake));
    }
}

impl Stage {
    fn key(&mut self, event_loop: &ActiveEventLoop, name: &str) {
        match name {
            "esc" => return self.exit(event_loop, FromStage::Closed),
            "spasi" => send(FromStage::TogglePlay),
            "t" => self.next_theme(),
            "l" => self.next_layout(),
            "b" => self.tap(),
            "0" => self.reset_tempo(),
            _ => {}
        }
        self.redraw();
    }

    /// Menekan tombol menurut jadwal dari `UJI_PANGGUNG_AKSI` (`l@1000,b@1500`, milidetik
    /// sejak panggung mulai), untuk menguji tombol tanpa papan ketik. Hasilnya jadwal
    /// berikutnya.
    #[cfg(debug_assertions)]
    fn script(&mut self, event_loop: &ActiveEventLoop) -> Option<Instant> {
        let plan = std::env::var("UJI_PANGGUNG_AKSI").ok()?;
        let steps: Vec<(&str, u64)> = plan
            .split(',')
            .filter_map(|step| step.split_once('@'))
            .filter_map(|(key, at)| Some((key, at.parse().ok()?)))
            .collect();
        while let Some(&(key, at)) = steps.get(self.done)
            && self.begun.elapsed() >= Duration::from_millis(at)
        {
            self.done += 1;
            eprintln!(
                "AKSI {key} posisi {:.0} tema {} tata {} tempo {:.1}",
                self.clock.at_now(self.now()),
                self.theme,
                self.arranged,
                60_000.0 / self.score.tempo.period
            );
            self.key(event_loop, key);
        }
        steps.get(self.done).map(|(_, at)| self.begun + Duration::from_millis(*at))
    }

    fn next_theme(&mut self) {
        self.theme = (self.theme + 1) % THEMES as u32;
        self.screens.iter_mut().for_each(|s| s.warmed = None);
        send(FromStage::Theme(self.theme));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setiap_tombol_yang_ditulis_di_readme_punya_perintah() {
        let other = PhysicalKey::Code(KeyCode::KeyA);
        let named =
            [(NamedKey::Escape, "esc"), (NamedKey::Space, "spasi"), (NamedKey::ArrowRight, "t")];
        for (key, name) in named {
            assert_eq!(command(Key::Named(key), other), Some(name));
        }
        for (key, name) in
            [("t", "t"), ("T", "t"), ("l", "l"), ("L", "l"), ("b", "b"), ("B", "b"), ("0", "0")]
        {
            assert_eq!(command(Key::Character(key), other), Some(name), "{key}");
        }
        // Papan angka tanpa NumLock melaporkan Insert.
        let pad = PhysicalKey::Code(KeyCode::Numpad0);
        assert_eq!(command(Key::Named(NamedKey::Insert), pad), Some("0"));
        assert_eq!(command(Key::Character("x"), other), None);
        // Setiap tombol di tabel README harus ada di atas.
        let readme = include_str!("../../README.md");
        let table = readme.split("## Panggung lirik").nth(1).and_then(|s| s.split("## ").next());
        let documented: Vec<&str> = table
            .unwrap_or_default()
            .lines()
            .filter(|line| line.starts_with("| `"))
            .flat_map(|line| {
                line.split('|').nth(1).unwrap_or_default().split('`').skip(1).step_by(2)
            })
            .collect();
        assert_eq!(documented, ["Esc", "Spasi", "→", "T", "L", "B", "0"]);
    }
}
