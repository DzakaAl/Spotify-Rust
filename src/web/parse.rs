//! Mengubah jawaban Web API menjadi lagu dan playlist.
use crate::player::Song;
use serde_json::Value;

/// Gambar terkecil yang masih selebar `width`; jika tidak ada, yang pertama (terbesar).
pub fn image_url(images: &Value, width: u64) -> String {
    let images = images.as_array().map(Vec::as_slice).unwrap_or_default();
    let enough = |image: &&Value| image["width"].as_u64().is_some_and(|size| size >= width);
    let image = images.iter().rev().find(enough).or(images.first());
    image.and_then(|image| image["url"].as_str()).unwrap_or_default().to_owned()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn artists(value: &Value) -> String {
    let names = value.as_array().into_iter().flatten().filter_map(|artist| artist["name"].as_str());
    names.collect::<Vec<_>>().join(", ")
}

/// Membaca lagu dari isi playlist (`item`), koleksi (`track`), atau lagu langsung.
pub fn song(entry: &Value) -> Option<Song> {
    let track = ["item", "track"].iter().map(|key| &entry[*key]).find(|value| value.is_object());
    let track = track.unwrap_or(entry);
    let uri = track["uri"].as_str().filter(|uri| uri.starts_with("spotify:track:"))?;
    let album = &track["album"];
    Some(Song {
        title: text(&track["name"]),
        artist: artists(&track["artists"]),
        album: text(&album["name"]),
        uri: uri.to_owned(),
        duration_ms: track["duration_ms"].as_u64().unwrap_or(0),
        small: image_url(&album["images"], 64),
        medium: image_url(&album["images"], 300),
        artist_uri: text(&track["artists"][0]["uri"]),
        album_uri: text(&album["uri"]),
        added_at: text(&entry["added_at"]),
        ..Song::default()
    })
}

pub fn playlist(entry: &Value, user: &str) -> Option<Song> {
    let total = entry["items"]["total"].as_u64().or(entry["tracks"]["total"].as_u64());
    let owner = &entry["owner"];
    Some(Song {
        artist: text(if owner["display_name"].is_string() {
            &owner["display_name"]
        } else {
            &owner["id"]
        }),
        description: plain(entry["description"].as_str().unwrap_or_default()),
        count: total.unwrap_or(0) as u32,
        editable: owner["id"] == user || entry["collaborative"] == true,
        owned: owner["id"] == user,
        public: entry["public"] == true,
        ..item(entry)?
    })
}

pub fn album(entry: &Value) -> Option<Song> {
    let year = entry["release_date"].as_str().and_then(|date| date.get(..4));
    Some(Song {
        artist: artists(&entry["artists"]),
        album: year.unwrap_or_default().to_owned(),
        artist_uri: text(&entry["artists"][0]["uri"]),
        count: entry["total_tracks"].as_u64().unwrap_or(0) as u32,
        ..item(entry)?
    })
}

/// Nama, URI, dan gambar, yang sama untuk artis, album, dan playlist.
pub fn item(entry: &Value) -> Option<Song> {
    Some(Song {
        title: text(&entry["name"]),
        uri: entry["uri"].as_str()?.to_owned(),
        small: image_url(&entry["images"], 64),
        medium: image_url(&entry["images"], 300),
        ..Song::default()
    })
}

/// Deskripsi playlist memakai entitas dan tautan HTML.
fn plain(html: &str) -> String {
    let mut text = String::new();
    let mut inside = false;
    for letter in html.chars() {
        match letter {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => text.push(letter),
            _ => {}
        }
    }
    let entities = [
        ("&#x27;", "'"),
        ("&#39;", "'"),
        ("&quot;", "\""),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&#x2F;", "/"),
        ("&amp;", "&"),
    ];
    entities.iter().fold(text, |text, (entity, letter)| text.replace(entity, letter))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn membaca_lagu_dari_semua_bentuk() {
        let track = json!({
            "uri": "spotify:track:a", "name": "Judul", "duration_ms": 1000,
            "artists": [{"name": "Satu"}, {"name": "Dua"}],
            "album": {"name": "Album", "images": [
                {"url": "besar", "width": 640}, {"url": "sedang", "width": 300},
                {"url": "kecil", "width": 64},
            ]},
        });
        for entry in [track.clone(), json!({"item": track}), json!({"track": track})] {
            let song = song(&entry).unwrap();
            assert_eq!(song.artist, "Satu, Dua");
            assert_eq!((song.small.as_str(), song.medium.as_str()), ("kecil", "sedang"));
        }
        assert_eq!(song(&json!({"item": null})), None);
        assert_eq!(song(&json!({"item": {"uri": "spotify:episode:a"}})), None);
    }

    #[test]
    fn deskripsi_tanpa_html() {
        assert_eq!(plain("Rock &amp; <a href=\"x\">Roll</a> &#x27;90"), "Rock & Roll '90");
    }

    #[test]
    fn gambar_tanpa_ukuran_tetap_dipakai() {
        let images = json!([{"url": "satu", "width": null}]);
        assert_eq!(image_url(&images, 64), "satu");
        assert_eq!(image_url(&Value::Null, 64), "");
    }
}
