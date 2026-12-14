//! Timer tidur: volume mengecil perlahan, lalu musik dijeda.
use crate::{
    app::{App, now_ms},
    i18n::{tr, tr_with},
    player::Player,
    ui,
    web::Control,
};
use slint::ComponentHandle;

/// Lama volume mengecil sebelum berhenti.
const FADE_MS: u64 = 30_000;
const SONG_FADE_MS: u64 = 10_000;
/// Dijeda sesaat sebelum lagunya habis, supaya lagu berikutnya tidak sempat terdengar.
const SONG_END_MS: u64 = 1200;

pub enum Until {
    At(u64),
    /// Akhir lagu dengan URI ini.
    EndOf(String),
}

pub struct Sleep {
    until: Until,
    /// Volume sebelum mulai mengecil.
    from: Option<u64>,
    /// Pengguna mengatur volumenya sendiri, jadi tidak diubah lagi.
    keep_volume: bool,
}

#[derive(Debug, PartialEq)]
enum Step {
    Wait,
    Volume(u64),
    Stop { restore: Option<u64> },
}

/// Keadaan pemutar yang menentukan langkah timer.
struct Now<'a> {
    ms: u64,
    playing: bool,
    uri: &'a str,
    remaining_ms: u64,
    volume: u64,
    can_fade: bool,
}

impl Sleep {
    fn new(until: Until) -> Self {
        Self { until, from: None, keep_volume: false }
    }

    fn step(&mut self, now: &Now) -> Step {
        let (left, end, fade) = match &self.until {
            Until::At(at) => (at.saturating_sub(now.ms), 0, FADE_MS),
            Until::EndOf(uri) if uri == now.uri => (now.remaining_ms, SONG_END_MS, SONG_FADE_MS),
            Until::EndOf(_) => (0, 0, SONG_FADE_MS),
        };
        if left <= end {
            return Step::Stop { restore: self.from.take() };
        }
        if left >= fade {
            // Lagunya dimundurkan setelah volume sempat mengecil.
            return self.from.take().map_or(Step::Wait, Step::Volume);
        }
        if !now.playing || !now.can_fade || self.keep_volume {
            return Step::Wait;
        }
        let from = *self.from.get_or_insert(now.volume);
        match from * left / fade {
            level if level == now.volume => Step::Wait,
            level => Step::Volume(level),
        }
    }
}

impl App {
    /// Menit sampai berhenti; -1 berarti akhir lagu ini, dan 0 mematikan timer.
    pub fn set_sleep(&self, minutes: i32) {
        self.restore_volume();
        let until = match minutes {
            0 => None,
            -1 => self.player.borrow().song.as_ref().map(|song| Until::EndOf(song.uri.clone())),
            minutes => Some(Until::At(now_ms() + minutes.max(0) as u64 * 60_000)),
        };
        *self.sleep.borrow_mut() = until.map(Sleep::new);
        self.show_sleep();
    }

    /// Dipanggil tiap detik.
    pub fn tick_sleep(&self) {
        // Dikembalikan setelah jedanya sempat berlaku.
        if let Some(volume) = self.volume_after_pause.take() {
            self.fade_to(volume);
        }
        let step = {
            let player = self.player.borrow();
            let ms = now_ms();
            let now = Now {
                ms,
                playing: player.playing,
                uri: player.song.as_ref().map_or("", |song| &song.uri),
                remaining_ms: player.remaining_ms(ms),
                volume: player.volume,
                // Tidak semua perangkat lain mengizinkan volumenya diubah.
                can_fade: !self.is_remote(),
            };
            let Some(sleep) = &mut *self.sleep.borrow_mut() else { return };
            sleep.step(&now)
        };
        match step {
            Step::Wait => {}
            Step::Volume(level) => self.fade_to(level),
            Step::Stop { restore } => {
                *self.sleep.borrow_mut() = None;
                self.volume_after_pause.set(restore);
                if self.player.borrow().playing {
                    self.toggle_play();
                    self.notify(&tr("Musik dijeda oleh timer tidur"));
                }
            }
        }
        self.show_sleep();
    }

    /// Volume yang dipilih pengguna menang atas timer.
    pub fn keep_volume(&self) {
        self.volume_after_pause.take();
        if let Some(sleep) = &mut *self.sleep.borrow_mut()
            && sleep.from.take().is_some()
        {
            sleep.keep_volume = true;
        }
    }

    /// Mengembalikan volume yang sedang mengecil.
    pub fn restore_volume(&self) {
        let from = self.sleep.borrow_mut().as_mut().and_then(|sleep| {
            sleep.keep_volume = sleep.from.is_some();
            sleep.from.take()
        });
        if let Some(volume) = from.or(self.volume_after_pause.take()) {
            self.fade_to(volume);
        }
    }

    fn fade_to(&self, level: u64) {
        self.control(
            |player: &mut Player| player.set_volume(level as f32 / 100.0),
            |_| Control::Volume(level),
        );
    }

    fn show_sleep(&self) {
        let Some(window) = self.window.upgrade() else { return };
        let text = match self.sleep.borrow().as_ref().map(|sleep| &sleep.until) {
            None => String::new(),
            Some(Until::EndOf(_)) => tr("Akhir lagu ini"),
            Some(Until::At(at)) => {
                tr_with("{} mnt", at.saturating_sub(now_ms()).div_ceil(60_000).max(1))
            }
        };
        window.global::<ui::Player>().set_sleep(text.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now(ms: u64, uri: &str, remaining_ms: u64, volume: u64) -> Now<'_> {
        Now { ms, playing: true, uri, remaining_ms, volume, can_fade: true }
    }

    #[test]
    fn volume_mengecil_lalu_dikembalikan() {
        let mut sleep = Sleep::new(Until::At(100_000));
        assert_eq!(sleep.step(&now(60_000, "a", 0, 80)), Step::Wait);
        assert_eq!(sleep.step(&now(85_000, "a", 0, 80)), Step::Volume(40));
        assert_eq!(sleep.step(&now(97_000, "a", 0, 40)), Step::Volume(8));
        assert_eq!(sleep.step(&now(100_000, "a", 0, 8)), Step::Stop { restore: Some(80) });
    }

    #[test]
    fn berhenti_di_akhir_lagu() {
        let mut sleep = Sleep::new(Until::EndOf("a".into()));
        assert_eq!(sleep.step(&now(0, "a", 60_000, 50)), Step::Wait);
        assert_eq!(sleep.step(&now(0, "a", 5_000, 50)), Step::Volume(25));
        // Dimundurkan: volumenya kembali.
        assert_eq!(sleep.step(&now(0, "a", 60_000, 25)), Step::Volume(50));
        assert_eq!(sleep.step(&now(0, "a", 1_000, 50)), Step::Stop { restore: None });
        assert_eq!(sleep.step(&now(0, "b", 60_000, 50)), Step::Stop { restore: None });
    }

    #[test]
    fn volume_pilihan_pengguna_tidak_diubah() {
        let mut sleep = Sleep { keep_volume: true, ..Sleep::new(Until::At(10_000)) };
        assert_eq!(sleep.step(&now(1000, "a", 0, 70)), Step::Wait);
        assert_eq!(sleep.step(&now(10_000, "a", 0, 70)), Step::Stop { restore: None });
    }
}
