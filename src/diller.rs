//! Diller: hangi dil hangi model dosyasında, indirme ve silme.
//! Program yalnızca burada, kullanıcı dil eklerken internete çıkar.
use crate::arayuz::{self, soz, sozf};
use crate::ayar;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Bir model dosyası: adı ve indirme boyutu (sıkıştırılmış).
pub struct Paket {
    pub ad: &'static str,
    pub boy: u64,
}

pub struct Dil {
    pub kod: &'static str,
    /// Türkçe adı; arayüzde `ad()` kullanılır.
    pub tr: &'static str,
    paket: &'static str,
}

/// Programın içinde gelir, silinemez.
pub const GOMULU: &str = "tr-az";

// Denenmiş sürüme sabitli; dosyalar sonradan değişmez.
const KAYNAK: &str = "https://raw.githubusercontent.com/dkaraush/tinyasr/39021c5372df3d311c9968583c60331e03ab097b/models";

macro_rules! paketler { ($($ad:literal $boy:literal),* $(,)?) => { &[$(Paket { ad: $ad, boy: $boy }),*] } }
pub static PAKETLER: &[Paket] = paketler![
    "tr-az" 0, "am" 36730123, "ar" 31288207, "be" 36771925, "bg-sr-hr-bs-sl-mk" 36792926, "bn" 35834382, "el" 35845004,
    "en-es-it-pt" 32201841, "en-km" 30127841, "en-ru-uk" 33400935, "fa" 35815700, "fr-de" 32274593,
    "gu-bn-pa-si-or-as" 38290793, "he" 37799563, "hi-mr-ur" 31845599, "hu-fi-et" 37774766, "id-ms" 31307751,
    "ja" 38764152, "ka-hy" 36813389, "kk-ky" 37766871, "ko" 37771646, "ku" 36787172, "lt-lv" 36807639, "mn" 36715471,
    "my" 35838550, "nl-sv-no-da-is-af" 38278216, "pl-cs-sk" 31813790, "ro-sq" 36809390, "ta-te-kn-ml" 38749394,
    "tg" 36742404, "th-lo" 36804890, "tk" 36778359, "tt-ba" 37754690, "uz" 34192850, "vi" 36794081, "yue" 39728127, "zh" 37248441,
];

macro_rules! diller { ($($kod:literal $ad:literal $paket:literal),* $(,)?) => { &[$(Dil { kod: $kod, tr: $ad, paket: $paket }),*] } }
/// Türkçe başta, gerisi alfabetik.
pub static DILLER: &[Dil] = diller![
    "tr" "Türkçe" "tr-az",
    "af" "Afrikaanca" "nl-sv-no-da-is-af",
    "de" "Almanca" "fr-de",
    "am" "Amharca" "am",
    "ar" "Arapça" "ar",
    "sq" "Arnavutça" "ro-sq",
    "as" "Assamca" "gu-bn-pa-si-or-as",
    "az" "Azerbaycanca" "tr-az",
    "ba" "Başkurtça" "tt-ba",
    "be" "Belarusça" "be",
    "bn" "Bengalce" "bn",
    "my" "Birmanca" "my",
    "bs" "Boşnakça" "bg-sr-hr-bs-sl-mk",
    "bg" "Bulgarca" "bg-sr-hr-bs-sl-mk",
    "cs" "Çekçe" "pl-cs-sk",
    "zh-Hans" "Çince (basitleştirilmiş)" "zh",
    "zh-Hant" "Çince (geleneksel)" "zh",
    "da" "Danca" "nl-sv-no-da-is-af",
    "id" "Endonezce" "id-ms",
    "hy" "Ermenice" "ka-hy",
    "et" "Estonca" "hu-fi-et",
    "fa" "Farsça" "fa",
    "nl" "Felemenkçe" "nl-sv-no-da-is-af",
    "fi" "Fince" "hu-fi-et",
    "fr" "Fransızca" "fr-de",
    "gu" "Guceratça" "gu-bn-pa-si-or-as",
    "ka" "Gürcüce" "ka-hy",
    "hr" "Hırvatça" "bg-sr-hr-bs-sl-mk",
    "hi" "Hintçe" "hi-mr-ur",
    "he" "İbranice" "he",
    "en" "İngilizce" "en-ru-uk",
    "es" "İspanyolca" "en-es-it-pt",
    "sv" "İsveççe" "nl-sv-no-da-is-af",
    "it" "İtalyanca" "en-es-it-pt",
    "is" "İzlandaca" "nl-sv-no-da-is-af",
    "ja" "Japonca" "ja",
    "kn" "Kannada dili" "ta-te-kn-ml",
    "yue" "Kantonca" "yue",
    "kk" "Kazakça" "kk-ky",
    "km" "Kmerce" "en-km",
    "ky" "Kırgızca" "kk-ky",
    "ko" "Korece" "ko",
    "ku-Kurmanji" "Kürtçe (Kurmancî)" "ku",
    "ku-Sorani" "Kürtçe (Soranî)" "ku",
    "lo" "Laoca" "th-lo",
    "pl" "Lehçe" "pl-cs-sk",
    "lv" "Letonca" "lt-lv",
    "lt" "Litvanca" "lt-lv",
    "hu" "Macarca" "hu-fi-et",
    "mk" "Makedonca" "bg-sr-hr-bs-sl-mk",
    "ml" "Malayalamca" "ta-te-kn-ml",
    "ms" "Malayca" "id-ms",
    "mr" "Marathi" "hi-mr-ur",
    "mn" "Moğolca" "mn",
    "no-Bokmål" "Norveççe (Bokmål)" "nl-sv-no-da-is-af",
    "no-Nynorsk" "Norveççe (Nynorsk)" "nl-sv-no-da-is-af",
    "or" "Odia dili" "gu-bn-pa-si-or-as",
    "uz-Cyrl" "Özbekçe (Kiril)" "uz",
    "uz-Latn" "Özbekçe (Latin)" "uz",
    "pa" "Pencapça" "gu-bn-pa-si-or-as",
    "pt" "Portekizce" "en-es-it-pt",
    "ro" "Rumence" "ro-sq",
    "ru" "Rusça" "en-ru-uk",
    "si" "Seylanca" "gu-bn-pa-si-or-as",
    "sr" "Sırpça (Kiril)" "bg-sr-hr-bs-sl-mk",
    "sr_latn" "Sırpça (Latin)" "bg-sr-hr-bs-sl-mk",
    "sk" "Slovakça" "pl-cs-sk",
    "sl" "Slovence" "bg-sr-hr-bs-sl-mk",
    "tg" "Tacikçe" "tg",
    "ta" "Tamilce" "ta-te-kn-ml",
    "tt" "Tatarca" "tt-ba",
    "th" "Tayca" "th-lo",
    "te" "Telugu dili" "ta-te-kn-ml",
    "tk" "Türkmence" "tk",
    "uk" "Ukraynaca" "en-ru-uk",
    "ur" "Urduca" "hi-mr-ur",
    "vi" "Vietnamca" "vi",
    "el" "Yunanca" "el",
];

impl Dil {
    /// Etkin arayüz dilindeki adı.
    pub fn ad(&self) -> &'static str {
        arayuz::dil_adi(self)
    }

    pub fn paket(&self) -> &'static Paket {
        PAKETLER.iter().find(|p| p.ad == self.paket).expect("paket listede")
    }

    pub fn kurulu(&self) -> bool {
        self.paket().kurulu()
    }

    /// Kelimeleri boşlukla ayırmayan yazılar.
    pub fn bosluklu(&self) -> bool {
        !["zh-Hans", "zh-Hant", "yue", "ja", "th", "lo", "km", "my"].contains(&self.kod)
    }
}

impl Paket {
    pub fn yol(&self) -> PathBuf {
        klasor().join(format!("{}.tzf", self.ad))
    }

    pub fn kurulu(&self) -> bool {
        self.ad == GOMULU || self.yol().is_file()
    }

    pub fn mb(&self) -> u64 {
        self.boy.div_ceil(1_000_000)
    }

    /// Bu dosyayla gelen dillerin adları.
    pub fn dilleri(&self) -> Vec<&'static str> {
        DILLER.iter().filter(|d| d.paket == self.ad).map(|d| d.ad()).collect()
    }

    pub fn sil(&self) -> Result<(), String> {
        std::fs::remove_file(self.yol()).map_err(|e| sozf("dil_silinemedi", &[&e]))
    }

    /// Dosyayı indirip açar. `ilerleme` 0..1 alır. İptal edilirse Ok(false).
    pub fn indir(&self, iptal: &AtomicBool, ilerleme: impl Fn(f32)) -> Result<bool, String> {
        std::fs::create_dir_all(klasor()).map_err(|e| sozf("dil_klasoru", &[&e]))?;
        let (gz, acik) = (klasor().join(format!("{}.gz.yarim", self.ad)), klasor().join(format!("{}.yarim", self.ad)));
        let r = self.indir_ac(&gz, &acik, iptal, ilerleme);
        let _ = std::fs::remove_file(&gz);
        let _ = std::fs::remove_file(&acik);
        r
    }

    fn indir_ac(&self, gz: &PathBuf, acik: &PathBuf, iptal: &AtomicBool, ilerleme: impl Fn(f32)) -> Result<bool, String> {
        let _ = std::fs::remove_file(gz);
        // curl Windows 10 ve sonrasında hazır gelir.
        let curl = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\curl.exe");
        let mut c = Command::new(curl)
            .args(["-fsSL", "--proto", "=https", "--retry", "2", "--connect-timeout", "15", "--speed-limit", "1000", "--speed-time", "30", "-o"])
            .arg(gz)
            .arg(format!("{KAYNAK}/{}.tzf.gz", self.ad))
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| soz("indirilemedi"))?;
        let durum = loop {
            if iptal.load(Ordering::Relaxed) {
                let _ = c.kill();
                let _ = c.wait();
                return Ok(false);
            }
            if let Some(d) = c.try_wait().map_err(|e| e.to_string())? {
                break d;
            }
            let n = std::fs::metadata(gz).map_or(0, |m| m.len());
            ilerleme((n as f32 / self.boy as f32).min(1.0));
            std::thread::sleep(Duration::from_millis(200));
        };
        if !durum.success() {
            return Err(soz("indirilemedi").into());
        }
        // Bozuk ya da yarım dosya burada, sıkıştırma denetiminde yakalanır.
        let ac = || -> std::io::Result<()> {
            let mut o = flate2::read::GzDecoder::new(std::fs::File::open(gz)?);
            std::io::copy(&mut o, &mut std::fs::File::create(acik)?)?;
            std::fs::rename(acik, self.yol())
        };
        ac().map_err(|e| sozf("indirilen_acilamadi", &[&e]))?;
        Ok(true)
    }
}

fn klasor() -> PathBuf {
    ayar::klasor().join("diller")
}

pub fn bul(kod: &str) -> Option<&'static Dil> {
    DILLER.iter().find(|d| d.kod == kod)
}

pub fn turkce() -> &'static Dil {
    &DILLER[0]
}

/// Yarıda kalmış indirmeleri siler.
pub fn temizle() {
    for d in std::fs::read_dir(klasor()).into_iter().flatten().flatten() {
        if d.path().extension().is_some_and(|u| u == "yarim") {
            let _ = std::fs::remove_file(d.path());
        }
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn liste_tutarli() {
        assert_eq!(DILLER.iter().map(|d| d.kod).collect::<HashSet<_>>().len(), DILLER.len());
        assert_eq!(DILLER.iter().map(|d| d.tr).collect::<HashSet<_>>().len(), DILLER.len());
        for d in DILLER {
            assert!(d.paket().ad == GOMULU || d.paket().mb() > 25, "{}", d.tr);
        }
        for p in PAKETLER {
            assert!(!p.dilleri().is_empty(), "{}", p.ad);
        }
        assert!(turkce().kurulu() && bul("az").unwrap().kurulu());
    }
}
