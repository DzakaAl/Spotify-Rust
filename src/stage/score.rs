//! Susunan satu lagu untuk panggung: baris, waktu kata, bagian lagu, dan tempo perkiraan.
use super::{
    clock::{self, EstimatedTempo},
    draw::hash,
    engine::THEMES,
    forms,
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
    /// Nomor susunan dan gerakan tiap baris, satu deret per tema.
    pub cards: Vec<Vec<(usize, usize)>>,
}

/// Jeda sepanjang ini dianggap bagian instrumental.
const BREAK: f32 = 8_000.0;
/// Baris mulai tampil sekian milidetik sebelum dinyanyikan, supaya pergantiannya sudah
/// lewat separuh saat kata pertamanya terdengar.
pub const LEAD: u64 = 350;

pub fn seed(uri: &str) -> u64 {
    uri.bytes().fold(0xcbf2_9ce4_8422_2325u64, |sum, byte| hash(sum, u64::from(byte)))
}

/// Aksara tanpa spasi antar kata.
fn wide(c: char) -> bool {
    ('\u{2e80}'..='\u{9fff}').contains(&c) || ('\u{ff00}'..='\u{ffef}').contains(&c)
}

/// Tanda yang tidak boleh mengawali baris.
fn stays(c: char) -> bool {
    "、。，．！？!?」』）】］｝〉》・：；…‥ー～々ゝゞゃゅょっぁぃぅぇぉゎャュョッァィゥェォヮ"
        .contains(c)
}

/// Tanda yang tidak boleh ditinggal di ujung baris.
fn opens(c: char) -> bool {
    "「『（【［｛〈《".contains(c)
}

/// Memecah baris; aksara tanpa spasi dipecah per beberapa huruf supaya bisa turun baris.
/// Nilai kedua berarti kata itu menempel ke kata sebelumnya.
pub fn split(line: &str) -> Vec<(String, bool)> {
    let mut words = Vec::new();
    for word in line.split_whitespace() {
        if !word.chars().any(wide) {
            break_long(word, &mut words);
            continue;
        }
        // Potongan baru sesudah partikel atau tanda baca, di awal kanji atau katakana. Tanda
        // yang tidak boleh mengawali baris tetap menempel. Tanpa hiragana (Mandarin) boleh
        // dipotong di mana saja, jadi tiap empat huruf.
        let hiragana = |c: char| ('\u{3040}'..='\u{309f}').contains(&c);
        let katakana = |c: char| ('\u{30a0}'..='\u{30ff}').contains(&c);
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

/// Perkiraan jumlah suku kata: kelompok huruf hidup, atau per huruf untuk aksara lain.
fn syllables(word: &str) -> f32 {
    let (mut count, mut inside) = (0.0, false);
    for c in word.chars().flat_map(char::to_lowercase) {
        let vowel = "aiueoyàáâãäåæèéêëìíîïòóôõöøùúûüýÿāēīōūăĕĭŏŭąęįųőűаеёиоуыэюяіїєαειουηωάέίόύήώ"
            .contains(c);
        count += match c {
            _ if vowel && !inside => 1.0,
            _ if vowel || !c.is_alphanumeric() => 0.0,
            '\u{4e00}'..='\u{9fff}' => 1.6,
            '\u{3040}'..='\u{30ff}' | '\u{ac00}'..='\u{d7af}' => 1.0,
            '\u{0590}'..='\u{0e7f}' => 0.5,
            _ => 0.0,
        };
        inside = vowel;
    }
    f32::max(count, 1.0)
}

/// Lama satu suku kata dinyanyikan di lagu ini, milidetik. Jarak antar baris memuat jeda
/// napas, jadi yang dipakai baris yang agak rapat, bukan rata-ratanya.
fn singing_pace(lines: &[Line]) -> f32 {
    let mut found: Vec<f32> = lines
        .windows(2)
        .filter_map(|pair| {
            let gap = pair[1].at.saturating_sub(pair[0].at) as f32;
            let count: f32 = pair[0].text.split_whitespace().map(syllables).sum();
            (pair[0].text != "♪" && count >= 3.0 && (500.0..BREAK).contains(&gap))
                .then_some(gap / count)
        })
        .collect();
    if found.len() < 4 {
        return 260.0;
    }
    found.sort_by(f32::total_cmp);
    found[found.len() * 2 / 5].clamp(120.0, 450.0)
}

/// Letak satu baris: tampil sejak `lead` milidetik sebelum dinyanyikan, selama `long`.
#[derive(Clone, Copy)]
struct Sung {
    at: u64,
    lead: f32,
    long: f32,
    pace: f32,
}

/// Waktu huruf ke-`letter`: tepat di titiknya, atau di antara dua titik.
fn time_of(given: &[(usize, u64)], letter: usize) -> Option<f32> {
    let next = given.partition_point(|(from, _)| *from <= letter);
    let (from, at) = *given.get(next.checked_sub(1)?)?;
    let Some((to, end)) = given.get(next) else { return Some(at as f32) };
    let share = (letter - from) as f32 / (to - from).max(1) as f32;
    Some(at as f32 + end.saturating_sub(at) as f32 * share)
}

/// Saat tiap kata dinyanyikan, dihitung dari tampilnya baris. Kalau liriknya tidak memberi
/// waktu per kata, dibagi menurut suku katanya.
fn word_times(words: &[(String, bool)], given: &[(usize, u64)], sung: Sung) -> Vec<f32> {
    // Kata terakhir harus sempat terbaca sebelum barisnya diganti.
    let latest = sung.long * 0.82;
    let lead = sung.lead.min(sung.long * 0.3);
    if !given.is_empty() {
        // Waktunya pasti, jadi kata terakhir boleh datang di ujung baris.
        let latest = (sung.long - 150.0).max(latest);
        let mut letter = 0;
        let mut before = 0.0;
        return words
            .iter()
            .map(|(word, _)| {
                let at = time_of(given, letter).unwrap_or(sung.at as f32) - sung.at as f32;
                letter += word.chars().count();
                before = (sung.lead + at.max(0.0)).min(latest).max(before);
                before
            })
            .collect();
    }
    let counts: Vec<f32> = words.iter().map(|(word, _)| syllables(word)).collect();
    let before = |i: usize| counts[..i].iter().sum::<f32>();
    let last = before(words.len().saturating_sub(1));
    let pace = sung.pace.min((latest - lead) / last.max(1.0));
    (0..words.len()).map(|i| lead + before(i) * pace).collect()
}

/// Suku kata yang terdengar lebih dari ini sesudah awal potongannya muncul sendiri.
const TOGETHER: f32 = 250.0;

/// Memotong lagi menurut waktunya, supaya suku kata yang ditahan tidak muncul lebih awal.
/// Kata berspasi hanya dipotong sesudah tanda hubung.
fn cut_by_time(parts: Vec<(String, bool)>, given: &[(usize, u64)]) -> Vec<(String, bool)> {
    if given.is_empty() {
        return parts;
    }
    let mut result = Vec::new();
    let mut letter = 0;
    for (text, mut glued) in parts {
        let mut part = String::new();
        let mut begin = time_of(given, letter);
        let mut before = None::<char>;
        for c in text.chars() {
            let marked = given.binary_search_by_key(&letter, |(from, _)| *from).is_ok();
            let now = time_of(given, letter).filter(|_| marked);
            let allowed = before.is_some_and(|b| ((wide(b) || wide(c)) && !opens(b)) || b == '-');
            if let (Some(from), Some(at)) = (begin, now)
                && allowed
                && !stays(c)
                && at - from >= TOGETHER
            {
                result.push((std::mem::take(&mut part), glued));
                glued = true;
                begin = now;
            }
            part.push(c);
            before = Some(c);
            letter += 1;
        }
        result.push((part, glued));
    }
    result
}

fn words(text: &str, given: &[(usize, u64)], sung: Sung) -> Vec<Word> {
    let parts = cut_by_time(split(text), given);
    let times = word_times(&parts, given, sung);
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
        let pace = singing_pace(lines);
        let rest = |start: f32, end: f32, section: Section| Shot {
            start,
            end,
            words: words("♪", &[], Sung { at: 0, lead: 0.0, long: end - start, pace: 0.0 }),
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
            // Baris baru tidak menutupi kata terakhir baris sebelumnya, kalau waktunya diketahui.
            let last = |i: usize| lines[..i].last()?.words.last().map(|(_, at)| at + 250);
            let mut at: Vec<f32> = Vec::with_capacity(lines.len());
            for (i, line) in lines.iter().enumerate() {
                let early = line.at.saturating_sub(LEAD).max(last(i).unwrap_or(0).min(line.at));
                // Baris yang rapat tetap berjarak, jadi tidak ada yang terlewat.
                let apart = i.checked_sub(1).map_or(0.0, |before| {
                    at[before] + line.at.saturating_sub(lines[before].at).min(LEAD) as f32
                });
                at.push(apart.max(early as f32));
            }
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
                    words: words(
                        &line.text,
                        &line.words,
                        Sung { at: line.at, lead: line.at as f32 - start, long: end - start, pace },
                    ),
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
        let cards = (0..THEMES as u64).map(|theme| forms::deal(hash(seed, theme), shots.len()));
        Self { cards: cards.collect(), shots, tempo, duration, seed }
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
    fn kata_mengikuti_kecepatan_lagunya() {
        assert_eq!(
            ["berjalan", "I'm", "queue", "夜の", "—"].map(syllables),
            [3.0, 1.0, 1.0, 2.6, 1.0]
        );
        // Lagu yang sama liriknya, dinyanyikan dua kali lebih pelan.
        let sing = |gap: u64| {
            let lines: Vec<Line> =
                (0..8).map(|i| line(2000 + i * gap, "aku berjalan pulang malam ini")).collect();
            let score = Score::new("a", 200_000, &lines);
            let shot = score.shots.iter().find(|shot| !shot.silent).unwrap().clone();
            // Kata pertama tepat di waktu barisnya.
            assert_eq!(shot.start + shot.words[0].at, 2000.0);
            shot.words[4].at - shot.words[0].at
        };
        let (fast, slow) = (sing(2500), sing(5000));
        assert!(slow > fast * 1.7 && slow > 3000.0, "{fast} {slow}");
    }

    #[test]
    fn waktu_per_kata_dipakai_apa_adanya() {
        let timed = |at: u64, text: &str, words: &[(usize, u64)]| Line {
            at,
            text: text.into(),
            words: words.to_vec(),
        };
        // Cepat, lalu ditahan lama, lalu cepat lagi tepat di ujung baris.
        let lines = [
            timed(2000, "aku mau pulang ya", &[(0, 2000), (3, 2120), (6, 2240), (12, 5700)]),
            timed(6000, "夜の街を歩いていく", &[(0, 6000), (1, 6100), (2, 7000), (4, 7600)]),
        ];
        let score = Score::new("a", 60_000, &lines);
        let sung = |shot: &Shot| -> Vec<f32> {
            shot.words.iter().map(|word| (shot.start + word.at).round()).collect()
        };
        let found: Vec<&Shot> = score.shots.iter().filter(|shot| !shot.silent).collect();
        assert_eq!(sung(found[0]), [2000.0, 2120.0, 2240.0, 5700.0]);
        // Kata terakhirnya masih sempat tampil sebelum baris berikutnya masuk.
        assert!(found[1].start >= 5950.0);
        assert_eq!(sung(found[1])[..3], [6000.0, 7000.0, 7600.0]);
        // Suku kata yang ditahan muncul sendiri, yang rapat tetap bersama.
        let held = [(0, 1000), (1, 1100), (2, 2000), (3, 2100), (4, 3500)];
        let cut = |text: &str, given: &[(usize, u64)]| -> Vec<String> {
            cut_by_time(split(text), given).into_iter().map(|part| part.0).collect()
        };
        assert_eq!(cut("神話になれ", &held), ["神話", "にな", "れ"]);
        assert_eq!(cut("woah-oh yeah", &[(0, 0), (5, 900), (7, 1800)]), ["woah-", "oh", "yeah"]);
        assert_eq!(cut("berjalan", &[(0, 0), (3, 900)]), ["berjalan"]);
        // Angka dan huruf Latin di tengah aksara Jepang atau Mandarin juga ikut waktunya.
        let mixed = [(0, 0), (1, 100), (2, 1400), (3, 3000)];
        assert_eq!(cut("午前0時", &mixed), ["午前", "0", "時"]);
        // Baris rapat sesudah baris yang waktunya per kata tidak hilang.
        let close = [
            timed(2000, "satu dua", &[(0, 2000), (4, 4000)]),
            timed(4100, "tiga", &[]),
            timed(4200, "empat", &[]),
        ];
        let score = Score::new("a", 20_000, &close);
        assert_eq!(score.shots.iter().filter(|shot| !shot.silent).count(), 3);
        assert_eq!(time_of(&[(0, 1000), (4, 2000)], 2), Some(1500.0));
        assert_eq!((time_of(&[], 0), time_of(&[(3, 5)], 0)), (None, None));
    }

    #[test]
    fn kata_muncul_sebelum_baris_habis() {
        let sung = |at, long, pace| Sung { at, lead: 350.0, long, pace };
        let found = words("satu dua tiga empat lima", &[], sung(0, 2000.0, 300.0));
        assert!(found[0].at == 350.0 && found[4].at <= 1640.0);
        assert!(found.windows(2).all(|w| w[0].at < w[1].at));
        let timed = words("satu dua", &[(0, 1100), (4, 1900)], sung(1000, 3000.0, 300.0));
        assert_eq!((timed[0].at, timed[1].at), (450.0, 1250.0));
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
