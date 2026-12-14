//! Halaman koleksi: navigasi, daftar lagu, pencarian, dan pengelolaan playlist.
use crate::{
    app::App,
    i18n::tr,
    player::{Player, Song, parse_link},
    songs::{self, MEDIUM, cover, is_liked_songs, tint},
    ui,
    web::{Event, Play, Request, Source},
};
use slint::ComponentHandle;

/// Mengurutkan dan menyaring butuh seluruh daftar, tetapi tidak lebih dari ini.
const LOAD_LIMIT: usize = 3000;
const HISTORY: usize = 50;
const PROFILE_TINT: slint::Color = slint::Color::from_rgb_u8(58, 46, 118);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Place {
    #[default]
    Home,
    Settings,
    Profile,
    Stats,
    Search(String),
    /// Playlist, album, atau lagu yang disukai.
    List(Song),
    Artist(Song),
}

impl Place {
    fn source(&self) -> Option<Source> {
        match self {
            Self::Profile => Some(Source::Top),
            Self::Search(text) => Some(Source::Search(text.clone())),
            Self::List(list) if is_liked_songs(list) => Some(Source::Liked),
            Self::List(list) if list.uri.starts_with("spotify:album:") => {
                Some(Source::Album(list.uri.clone()))
            }
            Self::List(list) => Some(Source::Playlist(list.uri.clone())),
            Self::Home | Self::Settings | Self::Stats | Self::Artist(_) => None,
        }
    }

    /// Playlist, album, atau artis yang dibuka.
    fn item(&self) -> Option<&Song> {
        match self {
            Self::List(item) | Self::Artist(item) => Some(item),
            _ => None,
        }
    }

    fn item_mut(&mut self) -> Option<&mut Song> {
        match self {
            Self::List(item) | Self::Artist(item) => Some(item),
            _ => None,
        }
    }

    fn view(&self) -> ui::View {
        match self {
            Self::Home => ui::View::Home,
            Self::Settings => ui::View::Settings,
            Self::Profile => ui::View::Profile,
            Self::Stats => ui::View::Stats,
            Self::Search(_) => ui::View::Search,
            Self::List(_) => ui::View::List,
            Self::Artist(_) => ui::View::Artist,
        }
    }
}

#[derive(Default)]
pub struct Browse {
    pub place: Place,
    back: Vec<Place>,
    forward: Vec<Place>,
    /// Semua lagu yang sudah dimuat, dalam urutan aslinya.
    all: Vec<Song>,
    next: Option<usize>,
    filter: String,
    sort: ui::SortBy,
    descending: bool,
}

impl Browse {
    /// Urutan di layar sama dengan urutan playlist.
    fn original_order(&self) -> bool {
        self.filter.is_empty() && self.sort == ui::SortBy::Custom
    }

    fn visible(&self) -> Vec<Song> {
        arrange(&self.all, &self.filter, self.sort, self.descending)
    }
}

fn arrange(all: &[Song], filter: &str, sort: ui::SortBy, descending: bool) -> Vec<Song> {
    let filter = filter.to_lowercase();
    let matches = |song: &&Song| {
        let texts = [&song.title, &song.artist, &song.album];
        texts.iter().any(|text| text.to_lowercase().contains(&filter))
    };
    let mut songs: Vec<Song> = all.iter().filter(matches).cloned().collect();
    match sort {
        ui::SortBy::Custom => {}
        ui::SortBy::Title => songs.sort_by_cached_key(|song| song.title.to_lowercase()),
        ui::SortBy::Artist => songs.sort_by_cached_key(|song| song.artist.to_lowercase()),
        ui::SortBy::Album => songs.sort_by_cached_key(|song| song.album.to_lowercase()),
        ui::SortBy::Added => songs.sort_by(|a, b| a.added_at.cmp(&b.added_at)),
        ui::SortBy::Duration => songs.sort_by_key(|song| song.duration_ms),
    }
    if descending {
        songs.reverse();
    }
    songs
}

impl App {
    pub fn open(&self, place: Place) {
        let mut browse = self.browse.borrow_mut();
        if browse.place != place {
            let old = std::mem::replace(&mut browse.place, place);
            browse.back.push(old);
            browse.forward.clear();
            if browse.back.len() > HISTORY {
                browse.back.remove(0);
            }
        }
        drop(browse);
        self.show_place();
    }

    pub fn go_back(&self) {
        let mut browse = self.browse.borrow_mut();
        let Some(place) = browse.back.pop() else { return };
        let old = std::mem::replace(&mut browse.place, place);
        browse.forward.push(old);
        drop(browse);
        self.show_place();
    }

    pub fn go_forward(&self) {
        let mut browse = self.browse.borrow_mut();
        let Some(place) = browse.forward.pop() else { return };
        let old = std::mem::replace(&mut browse.place, place);
        browse.back.push(old);
        drop(browse);
        self.show_place();
    }

    /// Membuka playlist, album, artis, atau koleksi dari kartu dan baris mana pun.
    pub fn open_item(&self, uri: &str, title: &str) {
        let known = [&self.library, &self.artists, &self.albums, &self.found_playlists]
            .iter()
            .find_map(|list| list.songs.borrow().iter().find(|item| item.uri == uri).cloned());
        // Tautan dari baris lagu hanya membawa namanya; sisanya menyusul lewat Details.
        let item = known.unwrap_or_else(|| Song {
            title: title.to_owned(),
            uri: uri.to_owned(),
            ..Song::default()
        });
        if uri.starts_with("spotify:artist:") {
            self.open(Place::Artist(item));
        } else if !uri.is_empty() {
            self.open(Place::List(item));
        }
    }

    fn show_place(&self) {
        let Some(window) = self.window.upgrade() else { return };
        let navigation = window.global::<ui::Navigation>();
        let library = window.global::<ui::Library>();
        let place = {
            let mut browse = self.browse.borrow_mut();
            browse.all.clear();
            browse.next = None;
            browse.filter.clear();
            browse.sort = ui::SortBy::Custom;
            browse.descending = false;
            navigation.set_can_go_back(!browse.back.is_empty());
            navigation.set_can_go_forward(!browse.forward.is_empty());
            browse.place.clone()
        };
        navigation.set_view(place.view());
        navigation.set_scroll(0.0);
        navigation.set_overlay(false);
        library.set_filter("".into());
        library.set_sort(ui::SortBy::Custom);
        library.set_descending(false);
        library.set_saved(false);
        self.tracks.set(&[]);
        if let Some(source) = place.source() {
            library.set_status(ui::ListStatus::Loading);
            match &source {
                Source::Search(text) => self.ask_web(Request::Search(text.clone())),
                _ => self.ask_web(Request::Songs { source, offset: 0 }),
            }
        }
        match &place {
            Place::Stats => self.show_stats(),
            Place::Home if self.connected.get() => self.ask_web(Request::Recent),
            Place::Search(text) => {
                library.set_search_text(text.as_str().into());
                library.set_tab(ui::SearchTab::All);
                [&self.artists, &self.albums, &self.found_playlists]
                    .iter()
                    .for_each(|list| list.set(&[]));
            }
            Place::Profile => {
                self.artists.set(&[]);
                self.ask_web(Request::Profile);
                self.ask_web(Request::TopArtists);
            }
            Place::Artist(artist) => {
                self.albums.set(&[]);
                self.ask_web(Request::Details(artist.uri.clone()));
                self.ask_web(Request::CheckLiked(artist.uri.clone()));
                self.ask_web(Request::ArtistAlbums(artist.uri.clone()));
            }
            Place::List(list) if !is_liked_songs(list) => {
                self.ask_web(Request::Details(list.uri.clone()));
                self.ask_web(Request::CheckLiked(list.uri.clone()));
            }
            _ => {}
        }
        self.show_page(&window);
        self.render();
    }

    /// Kepala halaman playlist, album, artis, dan profil.
    pub fn show_page(&self, window: &ui::App) {
        let library = window.global::<ui::Library>();
        let browse = self.browse.borrow();
        if let Some(item) = browse.place.item() {
            library.set_page(songs::track(item, MEDIUM));
            library.set_page_description(item.description.as_str().into());
            library.set_page_cover(cover(item, MEDIUM));
            library.set_page_tint(tint(item, MEDIUM));
        } else {
            library.set_page(ui::Track::default());
            library.set_page_tint(PROFILE_TINT);
        }
        let total = browse.all.iter().map(|song| song.duration_ms).sum::<u64>() / 60_000;
        let complete = browse.next.is_none() && !browse.all.is_empty();
        library.set_page_minutes(if complete { total as i32 } else { 0 });
        library.set_reorderable(
            browse.original_order()
                && matches!(&browse.place, Place::List(list) if list.editable)
                && complete,
        );
    }

    /// Menangani event yang mengisi halaman.
    pub fn on_page_event(&self, window: &ui::App, event: Event) {
        match event {
            Event::Playlists(playlists) => {
                let own: Vec<Song> = playlists.iter().filter(|p| p.editable).cloned().collect();
                self.own_playlists.set(&own);
                self.library_cards.set(&playlists);
                self.show_profile_playlists(&playlists);
                self.library.set(&[vec![songs::liked_songs()], playlists].concat());
            }
            Event::Public(uri, public) => self.mark_public(&uri, public),
            Event::PlaylistCreated(uri) => self.open_item(&uri, ""),
            Event::PlaylistChanged(uri) => {
                let open = self.browse.borrow().place.item().is_some_and(|item| item.uri == uri);
                if open {
                    self.show_place();
                }
            }
            Event::Details(details) => {
                let mut browse = self.browse.borrow_mut();
                let item = browse.place.item_mut().filter(|item| item.uri == details.uri);
                if let Some(item) = item {
                    *item = details;
                    drop(browse);
                    self.add_album_covers();
                    self.show_page(window);
                }
            }
            Event::ArtistAlbums { uri, albums } => {
                if self.browse.borrow().place.item().is_some_and(|item| item.uri == uri) {
                    self.albums.set(&albums);
                }
            }
            Event::TopArtists(artists) => {
                if self.browse.borrow().place == Place::Profile {
                    self.artists.set(&artists);
                }
            }
            Event::Found { text, artists, albums, playlists } => {
                if self.browse.borrow().place == Place::Search(text) {
                    self.artists.set(&artists);
                    self.albums.set(&albums);
                    self.found_playlists.set(&playlists);
                }
            }
            Event::Songs { source, songs, next } => self.add_songs(window, &source, songs, next),
            Event::SongsFailed { source, error } => {
                if self.browse.borrow().place.source().as_ref() != Some(&source) {
                    return;
                }
                if self.tracks.is_empty() {
                    let library = window.global::<ui::Library>();
                    library.set_status(ui::ListStatus::Failed);
                    library.set_error(error.into());
                } else {
                    self.notify(&error);
                }
            }
            _ => {}
        }
    }

    fn add_songs(&self, window: &ui::App, source: &Source, songs: Vec<Song>, next: Option<usize>) {
        let mut browse = self.browse.borrow_mut();
        if browse.place.source().as_ref() != Some(source) {
            return;
        }
        browse.all.extend(songs.iter().cloned());
        browse.next = next.filter(|_| browse.all.len() < LOAD_LIMIT);
        let original = browse.original_order();
        let visible = if original { Vec::new() } else { browse.visible() };
        let empty = browse.all.is_empty() && browse.next.is_none();
        let more = browse.next.is_some() && (!original || browse.all.is_empty());
        drop(browse);
        if original {
            self.tracks.append(songs);
        } else {
            self.tracks.set(&visible);
        }
        let status = if empty { ui::ListStatus::Empty } else { ui::ListStatus::Ready };
        window.global::<ui::Library>().set_status(status);
        self.add_album_covers();
        self.show_page(window);
        if more {
            self.load_more();
        }
    }

    /// Lagu dari halaman album datang tanpa nama album dan sampul.
    fn add_album_covers(&self) {
        let mut browse = self.browse.borrow_mut();
        let Browse { place: Place::List(album), all, .. } = &mut *browse else { return };
        if !album.uri.starts_with("spotify:album:") {
            return;
        }
        for song in &mut *all {
            song.album.clone_from(&album.title);
            song.album_uri.clone_from(&album.uri);
            song.small.clone_from(&album.small);
            song.medium.clone_from(&album.medium);
        }
        let visible = browse.visible();
        drop(browse);
        self.tracks.set(&visible);
    }

    pub fn load_more(&self) {
        let mut browse = self.browse.borrow_mut();
        if let (Some(source), Some(offset)) = (browse.place.source(), browse.next.take()) {
            self.ask_web(Request::Songs { source, offset });
        }
    }

    /// Mencari atau memutar tautan; `true` jika kotak pencarian perlu dikosongkan.
    pub fn search(&self, text: &str) -> bool {
        let text = text.trim();
        if let Some(uri) = parse_link(text) {
            self.play_uri(&uri);
            return true;
        }
        if text.contains("spotify.com/") || !self.connected.get() {
            self.notify(&tr("Tautan harus berupa lagu, album, atau playlist Spotify"));
        } else if !text.is_empty() {
            self.open(Place::Search(text.to_owned()));
        }
        false
    }

    pub fn filter_list(&self, text: &str) {
        self.browse.borrow_mut().filter = text.trim().to_owned();
        self.rearrange();
    }

    /// Memilih urutan yang sama sekali lagi membalik arahnya.
    pub fn sort_list(&self, sort: ui::SortBy) {
        let Some(window) = self.window.upgrade() else { return };
        let mut browse = self.browse.borrow_mut();
        browse.descending = sort == browse.sort && sort != ui::SortBy::Custom && !browse.descending;
        browse.sort = sort;
        let library = window.global::<ui::Library>();
        library.set_sort(sort);
        library.set_descending(browse.descending);
        drop(browse);
        self.rearrange();
    }

    fn rearrange(&self) {
        let Some(window) = self.window.upgrade() else { return };
        let visible = self.browse.borrow().visible();
        self.tracks.set(&visible);
        self.show_page(&window);
        if !self.browse.borrow().original_order() {
            self.load_more();
        }
    }

    pub fn play_track(&self, row: usize) {
        let songs = self.tracks.uris(row);
        let Some(track) = songs.first().cloned() else { return };
        let browse = self.browse.borrow();
        let play = match browse.place.source() {
            Some(Source::Playlist(uri) | Source::Album(uri)) if browse.original_order() => {
                Play::Playlist { uri, track }
            }
            // Setelah hasil pencarian, Spotify yang memilih kelanjutannya.
            Some(Source::Search(_)) | None => {
                drop(browse);
                return self.play_uri(&track);
            }
            _ => Play::Songs(songs),
        };
        self.ask_web(Request::Play(play));
    }

    pub fn play_page(&self) {
        let place = self.browse.borrow().place.clone();
        let current = place.item().is_some_and(|item| item.uri == self.player.borrow().context);
        match place {
            _ if current => self.toggle_play(),
            Place::Artist(artist) => self.ask_web(Request::Play(Play::Artist(artist.uri))),
            Place::List(list)
                if !is_liked_songs(&list) && self.browse.borrow().original_order() =>
            {
                self.play_uri(&list.uri);
            }
            _ => self.play_track(0),
        }
    }

    /// Halaman yang dibuka adalah yang sedang diputar.
    pub fn page_is_playing(&self, player: &Player) -> bool {
        let browse = self.browse.borrow();
        player.playing && browse.place.item().is_some_and(|item| item.uri == player.context)
    }

    pub fn create_playlist(&self, name: &str, track: &str) {
        let track = (!track.is_empty()).then(|| track.to_owned());
        self.ask_web(Request::CreatePlaylist { name: name.trim().to_owned(), track });
    }

    pub fn add_to_playlist(&self, playlist: &str, track: &str) {
        if let Some(playlist) = self.find_playlist(playlist) {
            self.ask_web(Request::AddToPlaylist { playlist, track: track.to_owned() });
        }
    }

    pub fn remove_from_playlist(&self, track: &str) {
        let mut browse = self.browse.borrow_mut();
        let Some(playlist) = browse.place.item().cloned() else { return };
        browse.all.retain(|song| song.uri != track);
        drop(browse);
        self.rearrange();
        self.ask_web(Request::RemoveFromPlaylist { playlist, track: track.to_owned() });
    }

    /// Memindahkan lagu satu baris ke atas (-1) atau ke bawah (1).
    pub fn move_track(&self, row: usize, step: i32) {
        let mut browse = self.browse.borrow_mut();
        let Some(uri) = browse.place.item().map(|item| item.uri.clone()) else { return };
        let Some(target) = row.checked_add_signed(step as isize) else { return };
        if !browse.original_order() || row.max(target) >= browse.all.len() {
            return;
        }
        browse.all.swap(row, target);
        drop(browse);
        self.rearrange();
        let before = if step > 0 { target + 1 } else { target };
        self.ask_web(Request::MoveInPlaylist { uri, from: row, before });
    }

    pub fn edit_playlist(&self, uri: &str, name: &str, description: &str, public: bool) {
        let (name, description) = (name.trim().to_owned(), description.trim().to_owned());
        if !name.is_empty() {
            self.ask_web(Request::EditPlaylist { uri: uri.to_owned(), name, description, public });
        }
    }

    /// Langsung terlihat di layar; dikembalikan lewat `Event::Public` kalau Spotify menolak.
    pub fn set_public(&self, uri: &str, public: bool) {
        self.mark_public(uri, public);
        self.ask_web(Request::SetPublic { uri: uri.to_owned(), public });
    }

    fn mark_public(&self, uri: &str, public: bool) {
        for list in [&self.library, &self.library_cards, &self.own_playlists] {
            let mut songs = list.songs.borrow().clone();
            songs.iter_mut().filter(|item| item.uri == uri).for_each(|item| item.public = public);
            list.set(&songs);
        }
        if let Some(item) = self.browse.borrow_mut().place.item_mut().filter(|i| i.uri == uri) {
            item.public = public;
        }
        let playlists = self.library_cards.songs.borrow().clone();
        self.show_profile_playlists(&playlists);
        if let Some(window) = self.window.upgrade() {
            self.show_page(&window);
        }
    }

    fn show_profile_playlists(&self, playlists: &[Song]) {
        let owned: Vec<Song> = playlists.iter().filter(|item| item.owned).cloned().collect();
        let public: Vec<Song> = owned.iter().filter(|item| item.public).cloned().collect();
        self.profile_choices.set(&owned);
        self.profile_cards.set(&public);
    }

    /// Menyimpan atau melepas playlist dan album. Playlist sendiri yang dilepas berarti dihapus.
    pub fn save_item(&self, uri: &str, saved: bool) {
        let Some(window) = self.window.upgrade() else { return };
        let open = self.browse.borrow().place.item().cloned().filter(|item| item.uri == uri);
        self.ask_web(Request::SaveItem { uri: uri.to_owned(), saved });
        if let Some(item) = open {
            window.global::<ui::Library>().set_saved(saved);
            if item.editable && !saved {
                self.open(Place::Home);
            }
        }
    }

    pub fn is_open(&self, uri: &str) -> bool {
        self.browse.borrow().place.item().is_some_and(|item| item.uri == uri)
    }

    fn find_playlist(&self, uri: &str) -> Option<Song> {
        self.library.songs.borrow().iter().find(|playlist| playlist.uri == uri).cloned()
    }

    /// Menutup halaman yang butuh login.
    pub fn clear_pages(&self, window: &ui::App) {
        let lists = [
            &self.library,
            &self.library_cards,
            &self.own_playlists,
            &self.profile_choices,
            &self.profile_cards,
            &self.artists,
            &self.albums,
            &self.found_playlists,
            &self.recent,
        ];
        lists.iter().for_each(|list| list.set(&[]));
        window.global::<ui::Library>().set_recent_locked(false);
        *self.browse.borrow_mut() = Browse::default();
        window.global::<ui::Library>().set_ready(false);
        self.show_place();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artist: &str, duration_ms: u64) -> Song {
        Song { title: title.into(), artist: artist.into(), duration_ms, ..Song::default() }
    }

    #[test]
    fn menyaring_dan_mengurutkan() {
        let all = [song("b", "Xena", 3), song("A", "Yuki", 1), song("c", "xavi", 2)];
        let titles = |filter, sort, descending| -> String {
            let songs = arrange(&all, filter, sort, descending);
            songs.iter().map(|song| song.title.as_str()).collect()
        };
        assert_eq!(titles("", ui::SortBy::Custom, false), "bAc");
        assert_eq!(titles("", ui::SortBy::Title, false), "Abc");
        assert_eq!(titles("", ui::SortBy::Title, true), "cbA");
        assert_eq!(titles("X", ui::SortBy::Duration, false), "cb");
        assert_eq!(titles("tidak ada", ui::SortBy::Custom, false), "");
    }
}
