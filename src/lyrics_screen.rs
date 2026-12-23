//! Lirik layar penuh: menjalankan proses panggung dan mengirim keadaan lagu kepadanya.
//! Panggungnya sendiri ada di `stage`; rusak atau ditutup tidak mengganggu pemutaran.
use crate::{
    app::{App, now_ms, with_app},
    i18n::tr,
    stage::{
        FLAG,
        clock::Tempos,
        engine::{LAYOUTS, THEMES},
        ipc::{FromStage, ToStage, read_lines},
        ordered, setup,
    },
    ui,
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel, winit_030::WinitWindowAccessor};
use std::{
    io::{BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{Sender, channel},
    time::{Duration, Instant},
};

struct Running {
    child: Child,
    /// Ditulis oleh thread lain, supaya pipa yang penuh tidak menahan UI.
    send: Sender<String>,
    /// Nomor urut, supaya kabar dari proses lama diabaikan.
    number: u64,
    sent: Sent,
}

/// Yang terakhir dikirim, supaya hanya perubahan yang dikirim lagi.
#[derive(Default)]
struct Sent {
    look: Option<ToStage>,
    song: Option<ToStage>,
    uri: String,
    lyrics: Option<ToStage>,
    tempo: Option<ToStage>,
}

#[derive(Default)]
pub struct State {
    running: Option<Running>,
    number: u64,
    /// Tempo ketukan per lagu; disimpan bersama pengaturan.
    pub tempos: Tempos,
}

impl State {
    pub fn is_open(&self) -> bool {
        self.running.is_some()
    }
}

/// Menunggu proses yang sudah diminta berhenti, lalu mematikannya kalau tidak juga.
fn reap(mut child: Child, patience: Duration) {
    let begun = Instant::now();
    while begun.elapsed() < patience {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
}

impl Running {
    fn send(&self, message: &ToStage) {
        let _ = self.send.send(message.line());
    }

    /// Meminta berhenti; dropping `send` menutup pipanya.
    fn stop(self) -> Child {
        self.send(&ToStage::Close);
        self.child
    }
}

fn spawn(number: u64) -> std::io::Result<Running> {
    let mut command = Command::new(std::env::current_exe()?);
    command.arg(FLAG).stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = command.spawn()?;
    let (send, lines) = channel::<String>();
    let (input, output) = (child.stdin.take(), child.stdout.take());
    std::thread::spawn(move || {
        let Some(mut input) = input else { return };
        for line in lines {
            if input.write_all(line.as_bytes()).and_then(|()| input.flush()).is_err() {
                return;
            }
        }
    });
    std::thread::spawn(move || {
        let Some(output) = output else { return };
        read_lines(BufReader::new(output), |line| {
            if let Some(message) = FromStage::parse(line) {
                let _ = slint::invoke_from_event_loop(move || {
                    with_app(|app| app.on_stage(number, message));
                });
            }
        });
        let _ = slint::invoke_from_event_loop(move || with_app(|app| app.stage_gone(number)));
    });
    Ok(Running { child, send, number, sent: Sent::default() })
}

impl App {
    /// Mengisi pilihan layar di menu.
    pub fn find_screens(&self) {
        let Some(window) = self.window.upgrade() else { return };
        let found = window
            .window()
            .with_winit_window(|window| window.available_monitors().collect::<Vec<_>>());
        let (names, sizes): (Vec<SharedString>, Vec<SharedString>) =
            setup(&ordered(found.unwrap_or_default()))
                .into_iter()
                .enumerate()
                .map(|(i, (_, _, width, height))| {
                    (
                        format!("{} {}", tr("Layar"), i + 1).into(),
                        format!("{width}×{height}").into(),
                    )
                })
                .unzip();
        let lyrics = window.global::<ui::Lyrics>();
        lyrics.set_screens(ModelRc::new(VecModel::from(names)));
        lyrics.set_screen_sizes(ModelRc::new(VecModel::from(sizes)));
    }

    /// `chosen` adalah nomor layar, atau negatif untuk semua layar.
    pub fn expand_lyrics(&self, chosen: i32) {
        let Some(window) = self.window.upgrade() else { return };
        self.close_stage(Duration::from_secs(2), false);
        let number = {
            let mut state = self.lyrics_screen.borrow_mut();
            state.number += 1;
            state.number
        };
        let running = match spawn(number) {
            Ok(running) => running,
            Err(error) => {
                eprintln!("Layar penuh gagal dibuka: {error}");
                return self.notify(&tr("Layar penuh tidak bisa dibuka"));
            }
        };
        let options = window.global::<ui::Lyrics>();
        let names = window.global::<ui::LyricsThemes>();
        running.send(&ToStage::Open {
            screen: chosen,
            theme: options.get_theme().clamp(0, THEMES as i32 - 1) as u32,
            story: options.get_story(),
            layout: options.get_layout().clamp(0, LAYOUTS as i32 - 1) as u32,
            names: (0..THEMES as i32).map(|i| names.invoke_name(i).into()).collect(),
        });
        self.lyrics_screen.borrow_mut().running = Some(running);
        // Liriknya dicari sekarang juga kalau panelnya belum memintanya.
        self.tick_lyrics();
        self.tick_lyrics_screens();
    }

    pub fn close_lyrics_screens(&self) {
        self.close_stage(Duration::from_millis(500), true);
    }

    /// `waiting` menahan sampai prosesnya benar-benar selesai, untuk saat aplikasi ditutup.
    fn close_stage(&self, patience: Duration, waiting: bool) {
        let running = self.lyrics_screen.borrow_mut().running.take();
        let Some(running) = running else { return };
        let child = running.stop();
        if waiting {
            reap(child, patience);
        } else {
            std::thread::spawn(move || reap(child, patience));
        }
    }

    fn on_stage(&self, number: u64, message: FromStage) {
        let current = self.lyrics_screen.borrow().running.as_ref().map(|r| r.number);
        if current != Some(number) {
            return;
        }
        match message {
            FromStage::Closed => self.close_stage(Duration::from_secs(2), false),
            FromStage::TogglePlay => self.toggle_play(),
            FromStage::Theme(theme) => {
                let Some(window) = self.window.upgrade() else { return };
                window.global::<ui::Lyrics>().set_theme(theme as i32);
                self.tick_lyrics_screens();
            }
            FromStage::Layout(layout) => {
                let Some(window) = self.window.upgrade() else { return };
                window.global::<ui::Lyrics>().set_layout(layout as i32);
                self.tick_lyrics_screens();
            }
            FromStage::Tempo { uri, tempo } => {
                self.lyrics_screen.borrow_mut().tempos.set(&uri, tempo);
            }
            FromStage::NoGpu => {
                self.close_stage(Duration::from_secs(2), false);
                self.notify(&tr("Layar penuh membutuhkan GPU yang bisa dipakai"));
            }
        }
    }

    /// Pipanya tertutup tanpa pamit: prosesnya berhenti sendiri.
    fn stage_gone(&self, number: u64) {
        let current = self.lyrics_screen.borrow().running.as_ref().map(|r| r.number);
        if current == Some(number) {
            self.close_stage(Duration::from_millis(200), false);
            self.notify(&tr("Layar penuh berhenti sendiri"));
        }
    }

    /// Dipanggil tiap detik dan saat keadaan pemutaran berubah.
    pub fn tick_lyrics_screens(&self) {
        let Some(window) = self.window.upgrade() else { return };
        if !self.lyrics_screen.borrow().is_open() {
            return;
        }
        let options = window.global::<ui::Lyrics>();
        if !options.get_enabled() {
            return self.close_stage(Duration::from_secs(2), false);
        }
        let mut state = self.lyrics_screen.borrow_mut();
        let State { running, tempos, .. } = &mut *state;
        let Some(running) = running else { return };
        let look = ToStage::Theme {
            theme: options.get_theme().clamp(0, THEMES as i32 - 1) as u32,
            story: options.get_story(),
            layout: options.get_layout().clamp(0, LAYOUTS as i32 - 1) as u32,
        };
        if running.sent.look.as_ref() != Some(&look) {
            running.send(&look);
            running.sent.look = Some(look);
        }
        let player = self.player.borrow();
        let Some(song) = &player.song else { return };
        let message = ToStage::Song { uri: song.uri.clone(), duration: song.duration_ms };
        if running.sent.song.as_ref() != Some(&message) {
            running.send(&message);
            running.sent.song = Some(message);
            if running.sent.uri != song.uri {
                running.sent.uri.clone_from(&song.uri);
                running.sent.lyrics = None;
                running.sent.tempo = None;
            }
        }
        let tempo = ToStage::Tempo { uri: song.uri.clone(), tempo: tempos.get(&song.uri) };
        if running.sent.tempo.as_ref() != Some(&tempo) {
            running.send(&tempo);
            running.sent.tempo = Some(tempo);
        }
        let lyrics = ToStage::Lyrics(
            self.lyrics.borrow().timed(&song.uri).map(<[_]>::to_vec).unwrap_or_default(),
        );
        if running.sent.lyrics.as_ref() != Some(&lyrics) {
            running.send(&lyrics);
            running.sent.lyrics = Some(lyrics);
        }
        let now = now_ms();
        running.send(&ToStage::Position {
            ms: player.position_ms(now),
            at: now,
            playing: player.playing,
        });
    }
}
