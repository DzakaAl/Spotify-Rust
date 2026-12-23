//! Pesan antara aplikasi dan proses panggung: satu objek JSON per baris.
use super::{
    clock::Tapped,
    engine::{LAYOUTS, THEMES},
};
use crate::lyrics::Line;
use serde_json::{Value, json};
use std::io::{self, BufRead, Read};

/// Baris terpanjang yang diterima; lirik terpanjang pun jauh di bawah ini.
const LONGEST: u64 = 4 * 1024 * 1024;
const MAX_LINES: usize = 500;
const MAX_CHARS: usize = 300;

#[derive(Clone, Debug, PartialEq)]
pub enum ToStage {
    /// `screen` negatif berarti semua layar. `names` nama tema yang sudah diterjemahkan.
    Open {
        screen: i32,
        theme: u32,
        story: bool,
        layout: u32,
        names: Vec<String>,
    },
    Theme {
        theme: u32,
        story: bool,
        layout: u32,
    },
    /// Tempo ketukan pengguna untuk lagu itu; `None` berarti memakai perkiraan.
    Tempo {
        uri: String,
        tempo: Option<Tapped>,
    },
    Song {
        uri: String,
        duration: u64,
    },
    /// Baris bertitik waktu; kosong kalau tidak ada.
    Lyrics(Vec<Line>),
    /// Piksel RGBA persegi; `None` kalau belum ada.
    Position {
        ms: u64,
        /// Jam dinding saat posisinya dibaca, milidetik Unix.
        at: u64,
        playing: bool,
    },
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FromStage {
    Closed,
    Theme(u32),
    Layout(u32),
    Tempo {
        uri: String,
        tempo: Option<Tapped>,
    },
    TogglePlay,
    /// Tidak ada GPU yang bisa dipakai.
    NoGpu,
}

impl ToStage {
    pub fn line(&self) -> String {
        let value = match self {
            Self::Open { screen, theme, story, layout, names } => {
                json!({"t": "open", "screen": screen, "theme": theme, "story": story, "layout": layout, "names": names})
            }
            Self::Theme { theme, story, layout } => {
                json!({"t": "theme", "theme": theme, "story": story, "layout": layout})
            }
            Self::Tempo { uri, tempo } => tempo_line(uri, *tempo),
            Self::Song { uri, duration } => {
                json!({"t": "song", "uri": uri, "duration": duration})
            }
            Self::Lyrics(lines) => {
                let lines: Vec<Value> =
                    lines.iter().map(|line| json!([line.at, line.text, line.words])).collect();
                json!({"t": "lyrics", "lines": lines})
            }
            Self::Position { ms, at, playing } => {
                json!({"t": "position", "ms": ms, "at": at, "playing": playing})
            }
            Self::Close => json!({"t": "close"}),
        };
        format!("{value}\n")
    }

    /// `None` untuk baris yang rusak atau tidak dikenal.
    pub fn parse(line: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(line).ok()?;
        let theme = || value["theme"].as_u64().filter(|t| *t < THEMES as u64).map(|t| t as u32);
        let layout = || layout_of(&value).unwrap_or(0);
        let text = |key: &str| {
            let text = value[key].as_str().unwrap_or_default();
            text.chars().take(MAX_CHARS).collect::<String>()
        };
        Some(match value["t"].as_str()? {
            "open" => Self::Open {
                screen: i32::try_from(value["screen"].as_i64()?).ok()?,
                theme: theme().unwrap_or(0),
                story: value["story"] == true,
                layout: layout(),
                names: value["names"]
                    .as_array()?
                    .iter()
                    .take(THEMES)
                    .map(|name| name.as_str().unwrap_or_default().chars().take(40).collect())
                    .collect(),
            },
            "theme" => {
                Self::Theme { theme: theme()?, story: value["story"] == true, layout: layout() }
            }
            "tempo" => Self::Tempo { uri: text("uri"), tempo: tempo_of(&value) },
            "song" => Self::Song {
                uri: text("uri"),
                duration: value["duration"].as_u64().unwrap_or(0).min(24 * 3_600_000),
            },
            "lyrics" => Self::Lyrics(
                value["lines"]
                    .as_array()?
                    .iter()
                    .take(MAX_LINES)
                    .filter_map(|line| {
                        let at = line[0].as_u64()?.min(24 * 3_600_000);
                        let text: String = line[1].as_str()?.chars().take(MAX_CHARS).collect();
                        let words = line[2].as_array()?.iter().filter_map(|word| {
                            Some((
                                word[0].as_u64()? as usize,
                                word[1].as_u64()?.min(24 * 3_600_000),
                            ))
                        });
                        Some(Line { at, text, words: words.take(MAX_CHARS).collect() })
                    })
                    .collect(),
            ),
            "position" => Self::Position {
                ms: value["ms"].as_u64()?,
                at: value["at"].as_u64().unwrap_or(0),
                playing: value["playing"] == true,
            },
            "close" => Self::Close,
            _ => return None,
        })
    }
}

fn layout_of(value: &Value) -> Option<u32> {
    value["layout"].as_u64().filter(|l| *l < u64::from(LAYOUTS)).map(|l| l as u32)
}

fn tempo_line(uri: &str, tempo: Option<Tapped>) -> Value {
    json!({"t": "tempo", "uri": uri, "period": tempo.map(|t| t.period), "phase": tempo.map(|t| t.phase)})
}

fn tempo_of(value: &Value) -> Option<Tapped> {
    Tapped::new(value["period"].as_f64()? as f32, value["phase"].as_f64()? as f32)
}

impl FromStage {
    pub fn line(self) -> String {
        let value = match self {
            Self::Closed => json!({"t": "closed"}),
            Self::Theme(theme) => json!({"t": "theme", "theme": theme}),
            Self::Layout(layout) => json!({"t": "layout", "layout": layout}),
            Self::Tempo { uri, tempo } => tempo_line(&uri, tempo),
            Self::TogglePlay => json!({"t": "toggle"}),
            Self::NoGpu => json!({"t": "no-gpu"}),
        };
        format!("{value}\n")
    }

    pub fn parse(line: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(line).ok()?;
        Some(match value["t"].as_str()? {
            "closed" => Self::Closed,
            "theme" => Self::Theme(value["theme"].as_u64().filter(|t| *t < THEMES as u64)? as u32),
            "layout" => Self::Layout(layout_of(&value)?),
            "tempo" => Self::Tempo {
                uri: value["uri"].as_str()?.chars().take(MAX_CHARS).collect(),
                tempo: tempo_of(&value),
            },
            "toggle" => Self::TogglePlay,
            "no-gpu" => Self::NoGpu,
            _ => return None,
        })
    }
}

/// Membaca baris demi baris sampai pipanya ditutup. Baris yang terlalu panjang atau bukan
/// teks mengakhiri bacaan.
pub fn read_lines(mut input: impl BufRead, mut each: impl FnMut(&str)) {
    let mut line = String::new();
    loop {
        line.clear();
        let read: io::Result<usize> = (&mut input).take(LONGEST).read_line(&mut line);
        match read {
            Ok(0) | Err(_) => return,
            Ok(_) if !line.ends_with('\n') && line.len() as u64 >= LONGEST => return,
            Ok(_) => each(line.trim_end()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pesan_bolak_balik() {
        let messages = [
            ToStage::Open {
                screen: -1,
                theme: 4,
                story: true,
                layout: 2,
                names: vec!["a".into(); 5],
            },
            ToStage::Theme { theme: 2, story: false, layout: 1 },
            ToStage::Tempo { uri: "u".into(), tempo: Tapped::new(500.0, 12.0) },
            ToStage::Tempo { uri: "u".into(), tempo: None },
            ToStage::Song { uri: "u".into(), duration: 5 },
            ToStage::Lyrics(vec![Line {
                at: 1,
                text: "halo 世界".into(),
                words: vec![(0, 1), (4, 2)],
            }]),
            ToStage::Position { ms: 5, at: 9, playing: true },
            ToStage::Close,
        ];
        for message in messages {
            let line = message.line();
            assert_eq!(line.matches('\n').count(), 1);
            assert_eq!(ToStage::parse(line.trim_end()), Some(message));
        }
        for message in [
            FromStage::Closed,
            FromStage::Theme(3),
            FromStage::Layout(2),
            FromStage::Tempo { uri: "u".into(), tempo: Tapped::new(400.0, -3.0) },
            FromStage::Tempo { uri: "u".into(), tempo: None },
            FromStage::TogglePlay,
            FromStage::NoGpu,
        ] {
            assert_eq!(FromStage::parse(message.clone().line().trim_end()), Some(message));
        }
    }

    #[test]
    fn pesan_rusak_diabaikan_dan_dibatasi() {
        for line in [
            "",
            "{",
            "[]",
            "{\"t\":1}",
            "{\"t\":\"x\"}",
            "{\"t\":\"theme\",\"theme\":9}",
            "{\"t\":\"position\"}",
            "{\"t\":\"lyrics\",\"lines\":3}",
        ] {
            assert_eq!(ToStage::parse(line), None, "{line}");
        }
        assert_eq!(FromStage::parse("catatan pustaka"), None);
        assert_eq!(
            ToStage::parse("{\"t\":\"lyrics\",\"lines\":[[1],[\"a\",2,[]],null]}"),
            Some(ToStage::Lyrics(vec![]))
        );
        let mut seen = Vec::new();
        read_lines(&b"a\nb"[..], |line| seen.push(line.to_owned()));
        assert_eq!(seen, ["a", "b"]);
        let endless = vec![b'x'; LONGEST as usize + 10];
        read_lines(&endless[..], |_| panic!("baris tanpa ujung diterima"));
    }
}
