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

/// Membaca lagu dari isi playlist (`item`), koleksi (`track`), atau lagu langsung.
pub fn song(entry: &Value) -> Option<Song> {
    let track = ["item", "track"].iter().map(|key| &entry[*key]).find(|value| value.is_object());
    let track = track.unwrap_or(entry);
    let uri = track["uri"].as_str().filter(|uri| uri.starts_with("spotify:track:"))?;
    let artists = track["artists"].as_array().into_iter().flatten();
    let artists: Vec<&str> = artists.filter_map(|artist| artist["name"].as_str()).collect();
    let album = &track["album"];
    Some(Song {
        title: text(&track["name"]),
        artist: artists.join(", "),
        album: text(&album["name"]),
        uri: uri.to_owned(),
        duration_ms: track["duration_ms"].as_u64().unwrap_or(0),
        small: image_url(&album["images"], 64),
        medium: image_url(&album["images"], 300),
        editable: false,
    })
}

/// Playlist memakai bentuk yang sama dengan lagu: `artist` berisi keterangannya.
pub fn playlist(entry: &Value, user: &str) -> Option<Song> {
    let uri = entry["uri"].as_str()?;
    let total = entry["items"]["total"].as_u64().or(entry["tracks"]["total"].as_u64());
    let detail = match total {
        Some(total) => format!("Playlist • {total} lagu"),
        None => "Playlist".to_owned(),
    };
    Some(Song {
        title: text(&entry["name"]),
        artist: detail,
        uri: uri.to_owned(),
        small: image_url(&entry["images"], 64),
        medium: image_url(&entry["images"], 300),
        editable: entry["owner"]["id"] == user || entry["collaborative"] == true,
        ..Song::default()
    })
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
    fn gambar_tanpa_ukuran_tetap_dipakai() {
        let images = json!([{"url": "satu", "width": null}]);
        assert_eq!(image_url(&images, 64), "satu");
        assert_eq!(image_url(&Value::Null, 64), "");
    }
}
