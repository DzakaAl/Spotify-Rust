//! Mengendalikan musik yang sedang diputar di perangkat lain.
//!
//! Selama itu Soloist diam: keadaannya dibaca berkala dari Web API, dan tombol pemutar
//! mengirim perintah ke perangkat tujuan, bukan menarik musiknya kembali ke sini.
use crate::{
    app::{App, now_ms},
    player::Player,
    ui,
    web::{Control, Device, Play, Playback, Request},
};
use serde_json::Value;
use slint::{ComponentHandle, ModelRc, VecModel};

const POLL_MS: u64 = 5000;
/// Jika tidak ada jawaban selama ini, keadaannya diminta lagi.
const POLL_LIMIT_MS: u64 = 30_000;
/// Sesaat setelah pindah, kabar lama dari Soloist dan Spotify diabaikan.
const SETTLE_MS: u64 = 4000;

pub struct Remote {
    since: u64,
    poll_at: u64,
}

impl App {
    pub fn is_remote(&self) -> bool {
        self.remote.borrow().is_some()
    }

    /// Menjalankan tindakan di Soloist, atau di perangkat lain yang sedang memutar.
    pub fn control(
        &self,
        local: impl FnOnce(&mut Player) -> Vec<Value>,
        remote: impl FnOnce(&Player) -> Control,
    ) {
        if !self.is_remote() {
            return self.act(local);
        }
        let control = remote(&self.player.borrow());
        self.player.borrow_mut().expect(&control, now_ms());
        self.ask_web(Request::Control(control));
        self.poll_in(1000);
        self.render();
    }

    pub fn toggle_play(&self) {
        self.control(Player::toggle_play, |player| {
            if player.playing { Control::Pause } else { Control::Play }
        });
    }

    pub fn play_uri(&self, uri: &str) {
        if self.is_remote() {
            self.ask_web(Request::Play(Play::Uri(uri.to_owned())));
            self.poll_in(1000);
        } else {
            self.act(|player| player.play(uri));
        }
    }

    pub fn show_devices(&self, devices: Vec<Device>) {
        let Some(window) = self.window.upgrade() else { return };
        let rows: Vec<ui::Device> = devices
            .iter()
            .map(|device| ui::Device {
                id: device.id.as_str().into(),
                name: device.name.as_str().into(),
                active: device.active,
                local: device.local(),
            })
            .collect();
        *self.devices.borrow_mut() = devices;
        let player = window.global::<ui::Player>();
        player.set_devices(ModelRc::new(VecModel::from(rows)));
        player.set_finding_devices(false);
    }

    pub fn find_devices(&self) {
        if let Some(window) = self.window.upgrade() {
            window.global::<ui::Player>().set_finding_devices(true);
            self.ask_web(Request::Devices);
        }
    }

    pub fn transfer(&self, id: &str) {
        let device = self.devices.borrow().iter().find(|device| device.id == id).cloned();
        // Perangkat lain yang sudah memutar tetap dipilih, supaya bisa dikendalikan dari sini.
        if let Some(device) = device.filter(|device| !(device.local() && device.active)) {
            self.restore_volume();
            self.ask_web(Request::Transfer(device));
        }
    }

    pub fn transferred(&self, device: &Device) {
        if device.local() {
            return self.leave_remote();
        }
        let now = now_ms();
        *self.remote.borrow_mut() = Some(Remote { since: now, poll_at: now + 500 });
        self.show_remote(&device.name);
    }

    /// Musik kembali dikendalikan lewat Soloist.
    pub fn leave_remote(&self) {
        if self.remote.take().is_some() {
            self.ask_web(Request::Local);
            self.show_remote("");
            self.act(Player::refresh);
        }
    }

    pub fn on_playback(&self, playback: Option<Playback>) {
        let now = now_ms();
        let Some(since) = self.remote.borrow().as_ref().map(|remote| remote.since) else { return };
        self.poll_in(POLL_MS);
        let settled = now.saturating_sub(since) > SETTLE_MS;
        match playback.filter(|playback| !playback.device.local()) {
            Some(playback) => {
                self.show_remote(&playback.device.name);
                self.player.borrow_mut().mirror(playback, now);
                self.render();
            }
            None if settled => self.leave_remote(),
            None => self.poll_in(1000),
        }
    }

    /// `true` jika pesan Soloist tidak boleh mengubah tampilan.
    pub fn skips_message(&self, message: &Value) -> bool {
        let Some(since) = self.remote.borrow().as_ref().map(|remote| remote.since) else {
            return false;
        };
        let active = message["is_active"].as_bool();
        if active == Some(true) && now_ms().saturating_sub(since) > SETTLE_MS {
            self.leave_remote();
            return false;
        }
        if active == Some(false) {
            self.player.borrow_mut().deactivated();
        }
        true
    }

    /// Dipanggil tiap detik.
    pub fn poll_remote(&self) {
        let now = now_ms();
        let due = self.remote.borrow().as_ref().is_some_and(|remote| remote.poll_at <= now);
        if due {
            self.poll_in(POLL_LIMIT_MS);
            self.ask_web(Request::Playback);
        }
    }

    fn poll_in(&self, wait: u64) {
        if let Some(remote) = &mut *self.remote.borrow_mut() {
            remote.poll_at = now_ms() + wait;
        }
    }

    pub fn show_remote(&self, name: &str) {
        if let Some(window) = self.window.upgrade() {
            window.global::<ui::Player>().set_remote(name.into());
        }
    }
}
