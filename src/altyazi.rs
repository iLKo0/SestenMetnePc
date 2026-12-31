//! Kelimelerden düz metin ve SRT altyazı üretir.
use tinyasr::Word;

const SATIR: usize = 42;
const EN_COK_HARF: usize = SATIR * 2;
const EN_COK_SANIYE: f32 = 6.0;
const EN_COK_BOSLUK: f32 = 1.5;

/// Kelimeleri birleştirir; paragraf işaretleri ("\n") korunur.
pub fn metin(kelimeler: &[Word]) -> String {
    let mut s = String::new();
    for k in kelimeler {
        if !s.is_empty() && !k.join && !s.ends_with('\n') && !k.text.starts_with('\n') {
            s.push(' ');
        }
        s.push_str(&k.text);
    }
    s
}

fn zaman(sn: f32) -> String {
    let ms = (sn.max(0.0) as f64 * 1000.0).round() as u64;
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// Uzun altyazıyı ortasına en yakın boşluktan iki satıra böler.
fn iki_satir(s: &str) -> String {
    let n = s.chars().count();
    if n <= SATIR {
        return s.into();
    }
    let orta = s.char_indices().enumerate().filter(|(_, (_, c))| *c == ' ').min_by_key(|(i, _)| i.abs_diff(n / 2));
    match orta {
        Some((_, (b, _))) => format!("{}\n{}", &s[..b], &s[b + 1..]),
        None => s.into(),
    }
}

pub fn srt(kelimeler: &[Word], sure: f32) -> String {
    let mut parcalar: Vec<Vec<Word>> = vec![];
    let mut simdiki: Vec<Word> = vec![];
    for k in kelimeler.iter().filter(|k| !k.text.trim().is_empty()) {
        if let Some(son) = simdiki.last() {
            let cumle_bitti = son.text.ends_with(['.', '?', '!', '…', '。', '？', '！']);
            let harf = metin(&simdiki).chars().count() + 1 + k.text.chars().count();
            let uzun = harf > EN_COK_HARF || k.end - simdiki[0].start > EN_COK_SANIYE;
            if (cumle_bitti && !k.join) || k.start - son.end > EN_COK_BOSLUK || uzun {
                parcalar.push(std::mem::take(&mut simdiki));
            }
        }
        simdiki.push(k.clone());
    }
    if !simdiki.is_empty() {
        parcalar.push(simdiki);
    }

    let mut s = String::new();
    for (i, p) in parcalar.iter().enumerate() {
        let bas = p[0].start;
        // Çok kısa altyazı en az 1 sn görünsün ama sonrakine taşmasın.
        let sinir = parcalar.get(i + 1).map_or(sure, |n| n[0].start);
        let son = p.last().unwrap().end.max(bas + 1.0).min(sinir.max(bas + 0.1));
        s += &format!("{}\n{} --> {}\n{}\n\n", i + 1, zaman(bas), zaman(son), iki_satir(&metin(p)));
    }
    s
}

#[cfg(test)]
mod testler {
    use super::*;
    fn k(text: &str, start: f32, end: f32) -> Word {
        Word { text: text.into(), start, end, join: false }
    }

    #[test]
    fn zaman_bicimi() {
        assert_eq!(zaman(3661.5), "01:01:01,500");
        assert_eq!(zaman(59.9996), "00:01:00,000");
    }

    #[test]
    fn cumle_sonunda_bolunur() {
        let s = srt(&[k("Merhaba.", 0.0, 0.5), k("Nasılsın?", 0.6, 1.2)], 5.0);
        assert_eq!(s, "1\n00:00:00,000 --> 00:00:00,600\nMerhaba.\n\n2\n00:00:00,600 --> 00:00:01,600\nNasılsın?\n\n");
    }

    #[test]
    fn paragraf_metinde_kalir_srtde_kalmaz() {
        let mut p = k("\n\n", 0.5, 0.5);
        p.join = true;
        let ws = [k("Bir.", 0.0, 0.5), p, k("İki.", 2.0, 2.5)];
        assert_eq!(metin(&ws), "Bir.\n\nİki.");
        assert!(srt(&ws, 3.0).contains("2\n00:00:02,000 --> 00:00:03,000\nİki."));
    }

    #[test]
    fn uzun_satir_turkce_harfte_bolunur() {
        let s = iki_satir("Şöyle ığdır çığlığı üstüne öğütülmüş bir cümle yazıyoruz işte");
        assert_eq!(s.lines().count(), 2);
    }

    #[test]
    fn bos_kayit() {
        assert_eq!(srt(&[], 10.0), "");
    }
}
