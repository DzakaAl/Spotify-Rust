//! Susunan satu lagu untuk panggung: baris, waktu kata, bagian lagu, dan tempo perkiraan.
use super::{
    clock::{self, EstimatedTempo},
    draw::hash,
};
use crate::lyrics::Line;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Opening,
    Verse,
    Chorus,
    Bridge,
    /// Jeda tanpa lirik.
    Break,
    Outro,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// Menempel ke kata sebelumnya, untuk aksara tanpa spasi.
    pub glued: bool,
    /// Mulai muncul, milidetik sejak awal barisnya.
    pub at: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub start: f32,
    pub end: f32,
    pub words: Vec<Word>,
    pub section: Section,
    /// Tidak ada lirik di sini, hanya tanda musik.
    pub silent: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Score {
    pub shots: Vec<Shot>,
    pub tempo: EstimatedTempo,
    pub duration: f32,
    pub seed: u64,
}

/// Jeda sepanjang ini dianggap bagian instrumental.
const BREAK: f32 = 8_000.0;
/// Baris disorot sedikit lebih awal supaya terasa pas dengan suaranya.
const LEAD: u64 = 150;

pub fn seed(uri: &str) -> u64 {
    uri.bytes().fold(0xcbf2_9ce4_8422_2325u64, |sum, byte| hash(sum, u64::from(byte)))
}

/// Memecah baris; aksara tanpa spasi dipecah per beberapa huruf supaya bisa turun baris.
/// Nilai kedua berarti kata itu menempel ke kata sebelumnya.
pub fn split(line: &str) -> Vec<(String, bool)> {
    let mut words = Vec::new();
    for word in line.split_whitespace() {
        let wide = |c: char| {
            ('\u{2e80}'..='\u{9fff}').contains(&c) || ('\u{ff00}'..='\u{ffef}').contains(&c)
        };
        if !word.chars().any(wide) {
            break_long(word, &mut words);
            continue;
        }
        // Potongan baru sesudah partikel atau tanda baca, di awal kanji atau katakana. Tanda
        // yang tidak boleh mengawali baris tetap menempel. Tanpa hiragana (Mandarin) boleh
        // dipotong di mana saja, jadi tiap empat huruf.
        let hiragana = |c: char| ('\u{3040}'..='\u{309f}').contains(&c);
        let katakana = |c: char| ('\u{30a0}'..='\u{30ff}').contains(&c);
        let stays = |c: char| {
            "、。，．！？!?」』）】］｝〉》・：；…‥ー～々ゝゞゃゅょっぁぃぅぇぉゎャュョッァィゥェォヮ".contains(c)
        };
        let opens = |c: char| "「『（【［｛〈《".contains(c);
        let kana = word.chars().any(|c| hiragana(c) || katakana(c));
        let limit = if kana { 7 } else { 4 };
        let mut part = String::new();
        let mut glued = false;
        let mut before = None::<char>;
        for c in word.chars() {
            let turn = before.is_some_and(|b| {
                (hiragana(b) && !hiragana(c)) || "、。，！？」』".contains(b) || b == 'を'
            });
            let long = part.chars().count() >= limit;
            let held = stays(c) || before.is_some_and(opens);
            if !part.is_empty() && !held && (long || turn || opens(c)) {
                words.push((std::mem::take(&mut part), glued));
                glued = true;
            }
            part.push(c);
            before = Some(c);
        }
        words.push((part, glued));
    }
    words
}

/// Kata yang lebih panjang dari ini dipotong, supaya hurufnya tidak setipis rambut.
const LONGEST: usize = 24;
const PIECE: usize = 12;

/// Memotong kata yang sangat panjang menjadi beberapa potongan menempel. Aksara yang
/// hurufnya tersambung dibiarkan utuh.
fn break_long(word: &str, words: &mut Vec<(String, bool)>) {
    let letters: Vec<char> = word.chars().collect();
    let joined = letters.iter().any(|c| ('\u{0590}'..='\u{0e7f}').contains(c));
    if letters.len() <= LONGEST || joined {
        words.push((word.to_owned(), false));
        return;
    }
    let count = letters.len().div_ceil(PIECE);
    let size = letters.len().div_ceil(count);
    let mut from = 0;
    while from < letters.len() {
        let mut to = (from + size).min(letters.len());
        // Tanda gabung tetap bersama hurufnya.
        while to < letters.len() && ('\u{0300}'..='\u{036f}').contains(&letters[to]) {
            to += 1;
        }
        words.push((letters[from..to].iter().collect(), from > 0));
        from = to;
    }
}

/// Waktu tiap kata, dibagi menurut panjangnya kalau liriknya tidak memberi waktu per kata.
fn word_times(words: &[(String, bool)], given: &[u64], start: u64, long: f32) -> Vec<f32> {
    let whole = words.iter().all(|(_, glued)| !glued);
    if whole && !given.is_empty() && given.len() == words.len() {
        return given
            .iter()
            .map(|at| (at.saturating_sub(start) as f32).clamp(0.0, long * 0.75))
            .collect();
    }
    let weight = |word: &str| 2.0 + word.chars().count() as f32;
    let total: f32 = words.iter().map(|(word, _)| weight(word)).sum();
    // Kata terakhir sudah muncul jauh sebelum barisnya habis.
    let span = (long * 0.62).min(words.len() as f32 * 420.0);
    let mut sum = 0.0;
    words
        .iter()
        .map(|(word, _)| {
            let at = span * sum / total.max(1.0);
            sum += weight(word);
            at
        })
        .collect()
}

fn words(text: &str, given: &[u64], start: u64, long: f32) -> Vec<Word> {
    let parts = split(text);
    let times = word_times(&parts, given, start, long);
    parts.into_iter().zip(times).map(|((text, glued), at)| Word { text, glued, at }).collect()
}

fn normal(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Perkiraan bagian lagu dari pengulangan baris.
pub fn sections(texts: &[&str], starts: &[f32], duration: f32) -> Vec<Section> {
    let keys: Vec<String> = texts.iter().map(|text| normal(text)).collect();
    let mut count: HashMap<&str, usize> = HashMap::new();
    for key in keys.iter().filter(|key| key.chars().count() >= 4) {
        *count.entry(key).or_default() += 1;
    }
    let times =
        |i: usize| keys.get(i).and_then(|key| count.get(key.as_str())).copied().unwrap_or(0);
    // Refrein: dua baris berulang berurutan, atau satu baris yang diulang tiga kali.
    let chorus: Vec<bool> = (0..texts.len())
        .map(|i| {
            let paired = times(i) >= 2 && (times(i + 1) >= 2 || (i > 0 && times(i - 1) >= 2));
            paired || times(i) >= 3
        })
        .collect();
    let mut seen = 0;
    let mut result = Vec::new();
    for i in 0..texts.len() {
        let begins = chorus[i] && (i == 0 || !chorus[i - 1]);
        seen += usize::from(begins);
        let late = starts[i] > duration * 0.55;
        result.push(if chorus[i] {
            Section::Chorus
        } else if i < 2 && seen == 0 {
            Section::Opening
        } else if seen >= 2 && late && times(i) < 2 && chorus[i + 1..].iter().any(|c| *c) {
            Section::Bridge
        } else if i + 2 >= texts.len() {
            Section::Outro
        } else {
            Section::Verse
        });
    }
    result
}

impl Score {
    /// `lines` kosong berarti tidak ada lirik bertitik waktu.
    pub fn new(uri: &str, duration: u64, lines: &[Line]) -> Self {
        let duration = if duration == 0 {
            lines.last().map_or(240_000, |line| line.at + 8_000)
        } else {
            duration
        } as f32;
        let seed = seed(uri);
        let starts: Vec<u64> = lines.iter().map(|line| line.at).collect();
        let tempo = clock::estimate(&starts);
        let rest = |start: f32, end: f32, section: Section| Shot {
            start,
            end,
            words: words("♪", &[], 0, (end - start).min(4000.0)),
            section,
            silent: true,
        };
        // Jeda panjang dibagi per empat birama.
        let fill = |shots: &mut Vec<Shot>, from: f32, to: f32, section: Section| {
            let step = (tempo.period * 16.0).max(5_000.0);
            let mut at = from;
            while at < to - 1.0 {
                let end = if to - at < step * 1.5 { to } else { at + step };
                shots.push(rest(at, end, section));
                at = end;
            }
        };
        let mut shots = Vec::new();
        if lines.is_empty() {
            fill(&mut shots, 0.0, duration, Section::Verse);
        } else {
            let at: Vec<f32> =
                lines.iter().map(|line| line.at.saturating_sub(LEAD) as f32).collect();
            let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
            let parts = sections(&texts, &at, duration);
            fill(&mut shots, 0.0, at[0], Section::Opening);
            for (i, line) in lines.iter().enumerate() {
                let start = at[i];
                let next = at.get(i + 1).copied().unwrap_or(duration.max(start + 4000.0));
                // Waktu yang sama atau mundur tetap diberi sedikit tempat.
                if next <= start {
                    continue;
                }
                let count = split(&line.text).len() as f32;
                let sung = (count * 600.0 + 3500.0).max(5000.0);
                let end = if next - start > sung + BREAK { start + sung } else { next };
                if line.text == "♪" {
                    fill(&mut shots, start, next, Section::Break);
                    continue;
                }
                shots.push(Shot {
                    start,
                    end,
                    words: words(&line.text, &line.words, line.at, end - start),
                    section: parts[i],
                    silent: false,
                });
                if end < next {
                    fill(&mut shots, end, next, Section::Break);
                }
            }
            if shots.is_empty() {
                fill(&mut shots, 0.0, duration, Section::Verse);
            }
        }
        Self { shots, tempo, duration, seed }
    }

    /// Baris yang sedang tampil pada posisi itu.
    pub fn shot_at(&self, ms: f32) -> usize {
        self.shots.partition_point(|shot| shot.start <= ms).saturating_sub(1)
    }

    /// 0 tenang sampai 1 puncak.
    pub fn energy(&self, ms: f32) -> f32 {
        let i = self.shot_at(ms);
        let Some(shot) = self.shots.get(i) else {
            return 0.5;
        };
        let chorus = self.shots.iter().any(|s| s.section == Section::Chorus);
        let base = match shot.section {
            Section::Opening => 0.35,
            Section::Verse => 0.55,
            Section::Chorus => 1.0,
            Section::Bridge => 0.45,
            Section::Break => 0.25,
            Section::Outro => 0.3,
        };
        // Tanpa pengulangan, intensitasnya naik bertahap sampai tiga perempat lagu.
        let base = if chorus || shot.section == Section::Break {
            base
        } else {
            base * 0.6 + 0.5 * (ms / (self.duration * 0.75).max(1.0)).min(1.0)
        };
        (base + 0.3 * self.build(ms)).min(1.0)
    }

    /// Naik dari 0 ke 1 selama empat birama sebelum refrein.
    pub fn build(&self, ms: f32) -> f32 {
        let i = self.shot_at(ms);
        let inside = self.shots.get(i).is_some_and(|s| s.section == Section::Chorus);
        let next = self.shots[i.min(self.shots.len())..]
            .iter()
            .find(|shot| shot.section == Section::Chorus && shot.start > ms);
        match next {
            Some(shot) if !inside => {
                (1.0 - (shot.start - ms) / (self.tempo.period * 16.0).max(1.0)).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(at: u64, text: &str) -> Line {
        Line { at, text: text.into(), words: Vec::new() }
    }

    #[test]
    fn bagian_lagu_dari_pengulangan() {
        use Section::*;
        let texts = [
            "pembuka satu",
            "pembuka dua",
            "bait satu",
            "ulang kami",
            "ulang lagi",
            "bait dua",
            "ulang kami",
            "ulang lagi",
            "jembatan baru",
            "ulang kami",
            "ulang lagi",
            "penutup",
        ];
        let starts: Vec<f32> = (0..12).map(|i| i as f32 * 5000.0).collect();
        let found = sections(&texts, &starts, 62_000.0);
        assert_eq!(
            found,
            [
                Opening, Opening, Verse, Chorus, Chorus, Verse, Chorus, Chorus, Bridge, Chorus,
                Chorus, Outro
            ]
        );
        let plain = ["a satu", "b dua", "c tiga", "d empat", "e lima"];
        let found = sections(&plain, &starts[..5], 30_000.0);
        assert_eq!(found, [Opening, Opening, Verse, Outro, Outro]);
    }

    #[test]
    fn jeda_dan_tanpa_lirik_diisi_tanda_musik() {
        let lines = [line(20_000, "halo dunia"), line(60_000, "selesai")];
        let score = Score::new("a", 90_000, &lines);
        assert!(score.shots[0].silent && score.shots[0].start == 0.0);
        assert!(score.shots.windows(2).all(|w| w[0].end == w[1].start));
        assert!(score.shots.iter().any(|s| s.section == Section::Break));
        let plain = Score::new("a", 200_000, &[]);
        assert!(plain.shots.len() > 3 && plain.shots.iter().all(|s| s.silent));
        assert_eq!(plain.shots[1].words[0].text, "♪");
        let empty = Score::new("", 0, &[]);
        assert_eq!(empty.shots[0].words[0].text, "♪");
    }

    #[test]
    fn waktu_baris_yang_sama_atau_nol() {
        let lines = [line(0, "satu"), line(0, "dua"), line(0, "tiga")];
        let score = Score::new("a", 10_000, &lines);
        assert_eq!(score.shots.len(), 1);
        assert_eq!(score.shot_at(0.0), 0);
        assert_eq!(score.shot_at(1e9), 0);
    }

    #[test]
    fn kata_muncul_sebelum_baris_habis() {
        let found = words("satu dua tiga empat lima", &[], 0, 2000.0);
        assert!(found[0].at == 0.0 && found[4].at < 1300.0);
        assert!(found.windows(2).all(|w| w[0].at < w[1].at));
        let timed = words("satu dua", &[1100, 1900], 1000, 3000.0);
        assert_eq!((timed[0].at, timed[1].at), (100.0, 900.0));
        let japanese = split("夜の街を歩いていく君と二人で");
        assert!(japanese.len() > 2 && !japanese[0].1 && japanese[1].1);
        let parts = |text: &str| split(text).into_iter().map(|p| p.0).collect::<Vec<_>>();
        assert_eq!(
            parts("夜の街を歩いていく君と二人で"),
            ["夜の", "街を", "歩いていく", "君と", "二人で"]
        );
        for text in ["走って、帰ろう。ずっと「きっと」ねぇ", "コーヒーをのんでしまったんだよね"]
        {
            for part in parts(text) {
                assert!(
                    !"、。」ぁぃぅぇぉっゃゅょー".contains(part.chars().next().unwrap()),
                    "{part}"
                );
            }
        }
        assert_eq!(
            japanese.iter().map(|p| p.0.as_str()).collect::<String>(),
            "夜の街を歩いていく君と二人で"
        );
    }

    #[test]
    fn energi_naik_menjelang_refrein() {
        let lines: Vec<Line> =
            ["a b", "c d", "e f", "ref satu", "ref dua", "g h", "ref satu", "ref dua"]
                .iter()
                .enumerate()
                .map(|(i, text)| line(1000 + i as u64 * 4000, text))
                .collect();
        let score = Score::new("a", 40_000, &lines);
        assert!(score.build(3000.0) < score.build(11_000.0));
        assert!(score.energy(14_000.0) > score.energy(1_500.0));
    }
}
