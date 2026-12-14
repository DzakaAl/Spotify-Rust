//! Daftar lagu untuk UI beserta sampulnya.
use crate::{
    app::{App, with_app},
    covers::{self, Key},
    player::Song,
    ui::{ItemKind, Track},
};
use slint::{Image, Model, ModelNotify, ModelTracker, Timer};
use std::{cell::RefCell, rc::Rc, time::Duration};

/// Sampul di daftar, kartu beranda dan kepala playlist, serta panel kanan.
pub const SMALL: u32 = 64;
pub const MEDIUM: u32 = 176;
pub const LARGE: u32 = 300;
/// Halaman berikutnya dimuat saat sisa baris tinggal segini.
const LOAD_AHEAD: usize = 10;
/// Batas lagu yang dikirim sekaligus saat memutar daftar tanpa playlist.
const PLAY_LIMIT: usize = 100;
/// Penanda baris koleksi; bukan URI Spotify.
const LIKED: &str = "lagu-disukai";

pub fn liked_songs() -> Song {
    Song { uri: LIKED.into(), ..Song::default() }
}

pub fn is_liked_songs(item: &Song) -> bool {
    item.uri == LIKED
}

pub fn clock(ms: u64) -> String {
    format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}

pub fn cover_key(song: &Song, size: u32) -> Key {
    let url = if size > SMALL { &song.medium } else { &song.small };
    Key { url: url.clone(), size, circle: song.uri.starts_with("spotify:artist:") }
}

/// Sampul, atau gambar kosong selama belum termuat.
pub fn cover(song: &Song, size: u32) -> Image {
    if song.uri == LIKED {
        return Image::from_rgba8(covers::liked(size));
    }
    covers::get(&cover_key(song, size)).map(Image::from_rgba8).unwrap_or_default()
}

/// Warna latar yang cocok dengan sampulnya.
pub fn tint(song: &Song, size: u32) -> slint::Color {
    if song.uri == LIKED {
        return slint::Color::from_rgb_u8(58, 38, 122);
    }
    let pixels = covers::get(&cover_key(song, size));
    pixels.map_or(slint::Color::from_rgb_u8(38, 38, 38), |pixels| covers::tint(&pixels))
}

/// Warna aksen dari sampulnya, jika sudah termuat.
pub fn accent(song: &Song, size: u32) -> Option<slint::Color> {
    covers::get(&cover_key(song, size)).map(|pixels| covers::accent(&pixels))
}

fn kind(uri: &str) -> ItemKind {
    match uri.split(':').nth(1) {
        _ if uri == LIKED => ItemKind::Liked,
        Some("playlist") => ItemKind::Playlist,
        Some("album") => ItemKind::Album,
        Some("artist") => ItemKind::Artist,
        _ => ItemKind::Track,
    }
}

/// "2026-12-01T..." menjadi "01/12/2026".
fn date(iso: &str) -> String {
    match (iso.get(..4), iso.get(5..7), iso.get(8..10)) {
        (Some(year), Some(month), Some(day)) => format!("{day}/{month}/{year}"),
        _ => String::new(),
    }
}

pub fn track(song: &Song, size: u32) -> Track {
    Track {
        kind: kind(&song.uri),
        title: song.title.as_str().into(),
        artist: song.artist.as_str().into(),
        album: song.album.as_str().into(),
        duration: clock(song.duration_ms).into(),
        added: date(&song.added_at).into(),
        uri: song.uri.as_str().into(),
        artist_uri: song.artist_uri.as_str().into(),
        album_uri: song.album_uri.as_str().into(),
        count: song.count as i32,
        editable: song.editable,
        public: song.public,
        cover: cover(song, size),
    }
}

/// Daftar yang baru memuat sampul saat barisnya terlihat.
pub struct Songs {
    pub songs: RefCell<Vec<Song>>,
    size: u32,
    /// Dimuat bertahap dari Web API.
    paged: bool,
    notify: ModelNotify,
    /// Baris kosong di depan, misalnya untuk kepala halaman.
    lead: usize,
}
impl Songs {
    pub fn new(size: u32, paged: bool) -> Rc<Self> {
        Rc::new(Self {
            songs: RefCell::default(),
            size,
            paged,
            notify: ModelNotify::default(),
            lead: usize::from(paged),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.songs.borrow().is_empty()
    }

    pub fn append(&self, songs: Vec<Song>) {
        let (start, count) = (self.row_count(), songs.len());
        self.songs.borrow_mut().extend(songs);
        self.notify.row_added(start, count);
    }

    pub fn uris(&self, from: usize) -> Vec<String> {
        let songs = self.songs.borrow();
        songs.iter().skip(from).take(PLAY_LIMIT).map(|song| song.uri.clone()).collect()
    }

    pub fn set(&self, songs: &[Song]) {
        let old = self.songs.replace(songs.to_vec());
        let same_rows =
            old.len() == songs.len() && old.iter().zip(songs).all(|(old, new)| old.uri == new.uri);
        if !same_rows {
            return self.notify.reset();
        }
        // Daftar yang sama cukup diperbarui di baris yang berubah, tanpa berkedip.
        for (row, _) in old.iter().zip(songs).enumerate().filter(|(_, (old, new))| old != new) {
            self.notify.row_changed(row + self.lead);
        }
    }

    pub fn cover_loaded(&self, key: &Key) {
        let matches = |(row, song)| (cover_key(song, self.size) == *key).then_some(row);
        let rows: Vec<usize> = self.songs.borrow().iter().enumerate().filter_map(matches).collect();
        rows.into_iter().for_each(|row| self.notify.row_changed(row + self.lead));
    }
}
impl Model for Songs {
    type Data = Track;

    fn row_count(&self) -> usize {
        self.songs.borrow().len() + self.lead
    }

    fn row_data(&self, row: usize) -> Option<Track> {
        if self.paged && row + LOAD_AHEAD >= self.row_count() {
            // Ditunda karena daftar tidak boleh berubah selagi dibaca.
            Timer::single_shot(Duration::ZERO, || with_app(App::load_more));
        }
        if row < self.lead {
            return Some(Track::default());
        }
        self.songs.borrow().get(row - self.lead).map(|song| track(song, self.size))
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}
