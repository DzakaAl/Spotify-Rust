//! Jam musik. Ketukannya **perkiraan**: tidak ada analisis audio sama sekali, hanya
//! dicocokkan dengan awal baris lirik. Semuanya fungsi murni dari posisi lagu.

/// Tempo yang diperkirakan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EstimatedTempo {
    /// Lama satu ketukan, milidetik.
    pub period: f32,
    /// Posisi salah satu ketukan pertama.
    pub phase: f32,
    /// 0 sampai 1: seberapa pas awal baris dengan kisi ketukannya.
    pub confidence: f32,
    /// Benar kalau cocok dengan awal baris; salah kalau hanya pola dari lama baris.
    pub fitted: bool,
}

/// Ketukan pada satu posisi.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EstimatedBeat {
    pub beat: i64,
    /// 0 sampai 1 di dalam ketukan.
    pub phase: f32,
    pub bar: i64,
    /// 0 sampai 3 di dalam birama empat ketuk.
    pub in_bar: u8,
    /// Lama satu ketukan, milidetik.
    pub period: f32,
}

const SLOWEST: f32 = 70.0;
const FASTEST: f32 = 180.0;
/// Di bawah ini kecocokannya tidak bisa dibedakan dari kebetulan.
const SURE: f32 = 0.55;
const ENOUGH: usize = 8;

/// Mencari tempo dan fase yang paling cocok dengan awal baris.
pub fn estimate(starts: &[u64]) -> EstimatedTempo {
    if starts.len() >= ENOUGH {
        let mut best = (0.0, 0.0, 0.0f32, 0.0f32);
        let steps = ((FASTEST - SLOWEST) * 20.0) as u32;
        for step in 0..=steps {
            let bpm = SLOWEST + step as f32 / 20.0;
            let period = 60_000.0 / f64::from(bpm);
            let (mut x, mut y) = (0.0f64, 0.0f64);
            for start in starts {
                let angle = (*start as f64 / period).fract() * std::f64::consts::TAU;
                x += angle.cos();
                y += angle.sin();
            }
            let strength = (x.hypot(y) / starts.len() as f64) as f32;
            // Tempo ganda ikut cocok, jadi yang dekat 115 BPM sedikit didahulukan.
            let prior = (-0.5 * ((bpm / 115.0).log2() / 0.8).powi(2)).exp();
            let score = strength * (0.8 + 0.2 * prior);
            if score > best.3 {
                let turn = y.atan2(x).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU;
                best = (period as f32, (turn * period) as f32, strength, score);
            }
        }
        if best.2 >= SURE {
            return EstimatedTempo {
                period: best.0,
                phase: best.1,
                confidence: ((best.2 - SURE) / (1.0 - SURE)).clamp(0.0, 1.0),
                fitted: true,
            };
        }
    }
    pattern(starts)
}

/// Pola cadangan: satu baris kira-kira dua birama, tempo tetap di 80 sampai 140.
fn pattern(starts: &[u64]) -> EstimatedTempo {
    let mut gaps: Vec<u64> = starts
        .windows(2)
        .map(|pair| pair[1].saturating_sub(pair[0]))
        .filter(|gap| (600..15_000).contains(gap))
        .collect();
    gaps.sort_unstable();
    let mut period = gaps.get(gaps.len() / 2).map_or(560.0, |gap| *gap as f32 / 8.0);
    while period > 60_000.0 / 80.0 {
        period /= 2.0;
    }
    while period < 60_000.0 / 140.0 {
        period *= 2.0;
    }
    let first = starts.first().copied().unwrap_or(0) as f32;
    EstimatedTempo { period, phase: first % period, confidence: 0.0, fitted: false }
}

impl EstimatedTempo {
    pub fn at(&self, ms: f32) -> EstimatedBeat {
        let beats = (ms - self.phase) / self.period.max(1.0);
        let beat = beats.floor() as i64;
        EstimatedBeat {
            beat,
            phase: (beats - beat as f32).clamp(0.0, 1.0),
            bar: beat.div_euclid(4),
            in_bar: beat.rem_euclid(4) as u8,
            period: self.period,
        }
    }
}

impl EstimatedBeat {
    /// Hentakan yang meredam sesudah tiap ketukan.
    pub fn hit(&self) -> f32 {
        (-6.0 * self.phase).exp()
    }

    /// Hanya di ketukan pertama birama.
    pub fn downbeat(&self) -> f32 {
        if self.in_bar == 0 { self.hit() } else { 0.0 }
    }

    /// Pola aksen di ketukan 2 dan 4. Ini pola, bukan deteksi snare.
    pub fn accent(&self) -> f32 {
        if self.in_bar % 2 == 1 { self.hit() } else { 0.0 }
    }

    /// Nomor ketukan ditambah gerak cepat ke ketukan berikutnya, untuk loncatan per ketukan.
    pub fn stepped(&self) -> f32 {
        self.beat as f32 - (-9.0 * self.phase).exp2()
    }
}

/// Tempo hasil ketukan pengguna: lama satu ketukan dan posisi ketukan pertama.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tapped {
    pub period: f32,
    pub phase: f32,
}

/// Batas tempo yang diterima dari ketukan: 60 sampai 200 BPM.
const TAPPED: std::ops::RangeInclusive<f32> = 300.0..=1000.0;
/// Jeda lebih lama dari ini memulai hitungan baru.
const PAUSE: f64 = 2000.0;
/// Ketukan yang diperlukan.
pub const TAPS: usize = 4;

impl Tapped {
    /// `None` untuk angka di luar batas, misalnya dari pengaturan yang rusak.
    pub fn new(period: f32, phase: f32) -> Option<Self> {
        (TAPPED.contains(&period) && phase.is_finite() && phase.abs() < 9e7)
            .then_some(Self { period, phase })
    }

    #[cfg(test)]
    pub fn bpm(self) -> f32 {
        60_000.0 / self.period
    }

    pub fn estimated(self) -> EstimatedTempo {
        EstimatedTempo { period: self.period, phase: self.phase, confidence: 1.0, fitted: true }
    }
}

/// Ketukan pengguna, diukur terhadap posisi lagu supaya tetap sah sesudah melompat.
#[derive(Default)]
pub struct Taps {
    /// Jam monoton dan posisi lagu, milidetik.
    list: Vec<(f64, f64)>,
}

impl Taps {
    pub fn clear(&mut self) {
        self.list.clear();
    }

    /// Hasilnya jumlah ketukan dalam hitungan ini dan temponya kalau sudah cukup.
    pub fn tap(&mut self, now: f64, position: f64) -> (usize, Option<Tapped>) {
        if let Some(&(before, at)) = self.list.last() {
            // Jeda panjang, lompatan, atau lagu dijeda: mulai dari awal.
            let jumped = ((position - at) - (now - before)).abs() > 250.0;
            if now - before > PAUSE || jumped {
                self.list.clear();
            }
        }
        if self.list.len() >= 16 {
            self.list.remove(0);
        }
        self.list.push((now, position));
        (self.list.len(), self.tempo())
    }

    fn tempo(&self) -> Option<Tapped> {
        if self.list.len() < TAPS {
            return None;
        }
        let mut gaps: Vec<f64> = self.list.windows(2).map(|p| p[1].1 - p[0].1).collect();
        gaps.sort_by(f64::total_cmp);
        let middle = gaps.len() / 2;
        let period = if gaps.len().is_multiple_of(2) {
            (gaps[middle - 1] + gaps[middle]) / 2.0
        } else {
            gaps[middle]
        };
        if period.is_nan() || period <= 0.0 {
            return None;
        }
        // Ketukan pertama adalah ketukan pertama birama; fasenya dirata-rata.
        let first = self.list[0].1;
        let off: f64 = self
            .list
            .iter()
            .map(|(_, at)| (at - first) - ((at - first) / period).round() * period)
            .sum();
        Tapped::new(period as f32, (first + off / self.list.len() as f64) as f32)
    }
}

/// Paling banyak lagu yang temponya disimpan; yang terlama dibuang.
const SONGS: usize = 200;

/// Tempo ketukan per lagu, dari yang terlama ke yang terbaru.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tempos(Vec<(String, Tapped)>);

impl Tempos {
    pub fn get(&self, uri: &str) -> Option<Tapped> {
        self.0.iter().find(|(song, _)| song == uri).map(|(_, tempo)| *tempo)
    }

    /// `None` menghapus temponya.
    pub fn set(&mut self, uri: &str, tempo: Option<Tapped>) {
        if uri.is_empty() || uri.len() > 200 {
            return;
        }
        self.0.retain(|(song, _)| song != uri);
        if let Some(tempo) = tempo {
            self.0.push((uri.to_owned(), tempo));
        }
        let extra = self.0.len().saturating_sub(SONGS);
        self.0.drain(..extra);
    }

    /// Isi yang rusak dilewati.
    pub fn load(value: &serde_json::Value) -> Self {
        let mut found = Self::default();
        let list = value.as_array().map(Vec::as_slice).unwrap_or_default();
        for entry in &list[list.len().saturating_sub(SONGS * 2)..] {
            let number = |i: usize| entry[i].as_f64().map(|v| v as f32);
            if let (Some(uri), Some(period), Some(phase)) =
                (entry[0].as_str(), number(1), number(2))
                && let Some(tempo) = Tapped::new(period, phase)
            {
                found.set(uri, Some(tempo));
            }
        }
        found
    }

    pub fn save(&self) -> serde_json::Value {
        let entry = |(uri, t): &(String, Tapped)| serde_json::json!([uri, t.period, t.phase]);
        self.0.iter().map(entry).collect()
    }
}

/// Posisi lagu di proses panggung: diperbarui dari aplikasi, dihaluskan dengan jam monoton.
/// Waktu `now` adalah milidetik dari jam monoton milik panggung.
#[derive(Clone, Copy, Debug, Default)]
pub struct PositionClock {
    position: f64,
    at: f64,
    playing: bool,
    /// Sisa selisih yang masih dikoreksi pelan-pelan.
    correction: f64,
}

/// Selisih di atas ini berarti lompatan, bukan pergeseran jam.
const JUMP: f64 = 80.0;
/// Lama menghabiskan koreksi kecil.
const SLEW: f64 = 500.0;

impl PositionClock {
    pub fn update(&mut self, position: f64, playing: bool, now: f64) {
        let drift = position - self.at_now(now);
        let jump = !playing || !self.playing || drift.abs() >= JUMP;
        self.correction = if jump { 0.0 } else { -drift };
        self.position = position;
        self.at = now;
        self.playing = playing;
    }

    pub fn at_now(&self, now: f64) -> f64 {
        if !self.playing {
            return self.position;
        }
        let elapsed = (now - self.at).max(0.0);
        let left = self.correction * (1.0 - elapsed / SLEW).max(0.0);
        (self.position + elapsed + left).max(0.0)
    }

    pub fn playing(&self) -> bool {
        self.playing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tempo_cocok_dengan_awal_baris() {
        // 100 BPM mulai di 1234 ms, baris jatuh di ketukan yang tidak beraturan.
        let beats = [0u64, 8, 16, 21, 32, 40, 47, 56, 64, 73, 80, 96];
        let starts: Vec<u64> = beats
            .iter()
            .enumerate()
            .map(|(i, beat)| 1234 + beat * 600 + (i as u64 * 7) % 20)
            .collect();
        let tempo = estimate(&starts);
        assert!(tempo.fitted && tempo.confidence > 0.8, "{tempo:?}");
        let ratio = tempo.period / 600.0;
        assert!((ratio - 1.0).abs() < 0.01 || (ratio - 0.5).abs() < 0.01, "{tempo:?}");
        assert!(tempo.at(1244.0 + 6000.0).phase < 0.1 || tempo.at(1244.0 + 6000.0).phase > 0.9);
    }

    #[test]
    fn tempo_tidak_yakin_memakai_pola() {
        let few = estimate(&[1000, 5000, 9000]);
        assert!(!few.fitted && few.confidence == 0.0);
        assert_eq!(few.period, 500.0);
        for starts in [vec![], vec![5], vec![0; 20]] {
            let tempo = estimate(&starts);
            assert!((428.0..=750.0).contains(&tempo.period) || tempo.fitted);
        }
    }

    #[test]
    fn ketukan_dan_birama() {
        let tempo = EstimatedTempo { period: 500.0, phase: 100.0, confidence: 1.0, fitted: true };
        let beat = tempo.at(100.0 + 500.0 * 5.0 + 250.0);
        assert_eq!((beat.beat, beat.bar, beat.in_bar), (5, 1, 1));
        assert!((beat.phase - 0.5).abs() < 0.001);
        assert_eq!(tempo.at(0.0).beat, -1);
        assert!(tempo.at(2100.0).downbeat() > 0.9 && tempo.at(2600.0).downbeat() == 0.0);
    }

    #[test]
    fn ketukan_pengguna_menjadi_tempo() {
        let mut taps = Taps::default();
        for (i, jitter) in [0.0, 12.0, -9.0].iter().enumerate() {
            let at = 500.0 * i as f64 + jitter;
            assert_eq!(taps.tap(at, 30_000.0 + at), (i + 1, None));
        }
        let (count, tempo) = taps.tap(1500.0, 31_500.0);
        let tempo = tempo.unwrap();
        assert!(count == 4 && (tempo.bpm() - 120.0).abs() < 3.0, "{tempo:?}");
        // Ketukan pertama menjadi ketukan pertama birama.
        let beat = tempo.estimated().at(30_000.0 + tempo.period * 4.0 + 20.0);
        assert_eq!((beat.beat, beat.in_bar), (4, 0));
        // Jeda lebih dari 2 detik, atau lompatan, memulai hitungan baru.
        assert_eq!(taps.tap(4000.0, 34_000.0).0, 1);
        assert_eq!(taps.tap(4500.0, 90_000.0).0, 1);
        // Terlalu cepat atau terlalu lambat tidak diterima.
        for gap in [100.0, 1500.0] {
            let mut taps = Taps::default();
            for i in 0..6 {
                assert_eq!(taps.tap(gap * f64::from(i), gap * f64::from(i)).1, None);
            }
        }
    }

    #[test]
    fn tempo_tersimpan_dibatasi_dan_tahan_rusak() {
        let mut tempos = Tempos::default();
        for i in 0..230 {
            tempos.set(&format!("spotify:track:{i}"), Tapped::new(500.0, i as f32));
        }
        assert!(tempos.get("spotify:track:29").is_none());
        assert!(tempos.get("spotify:track:30").is_some());
        assert_eq!(Tempos::load(&tempos.save()), tempos);
        tempos.set("spotify:track:30", None);
        assert!(tempos.get("spotify:track:30").is_none());
        for bad in ["null", "5", "{}", "[1]", "[[\"a\",5,0]]", "[[\"a\",\"x\",0]]", "[[1,500,0]]"] {
            let value = serde_json::from_str(bad).unwrap();
            assert_eq!(Tempos::load(&value), Tempos::default(), "{bad}");
        }
    }

    #[test]
    fn jam_mengoreksi_pelan_dan_melompat() {
        let mut clock = PositionClock::default();
        clock.update(1000.0, true, 0.0);
        assert_eq!(clock.at_now(500.0), 1500.0);
        // Selisih kecil tidak membuat lompatan.
        clock.update(2050.0, true, 1000.0);
        assert!((clock.at_now(1000.0) - 2000.0).abs() < 0.01);
        assert!((clock.at_now(1600.0) - 2650.0).abs() < 0.01);
        clock.update(9000.0, true, 2000.0);
        assert_eq!(clock.at_now(2000.0), 9000.0);
        clock.update(9100.0, false, 2100.0);
        assert_eq!(clock.at_now(9999.0), 9100.0);
    }
}
