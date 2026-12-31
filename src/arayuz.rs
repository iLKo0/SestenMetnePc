//! Arayüz dilleri: programdaki bütün metinler `arayuz/*.json` dosyalarından gelir.
//! Kullanıcı `%LOCALAPPDATA%\SestenMetne\arayuz` klasörüne kendi dosyasını koyabilir.
use crate::ayar;
use crate::diller::{DILLER, Dil};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fmt::Display;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};
use windows::Win32::Globalization::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{HSTRING, s, w};

macro_rules! gomulu { ($($k:literal),*) => { &[$(($k, include_str!(concat!("../arayuz/", $k, ".json")))),*] } }
/// Programla gelen diller. Yenisi için `arayuz` klasörüne dosyasını ekleyip kodunu buraya yaz.
static GOMULU: &[(&str, &str)] = gomulu!["tr", "en", "de", "fr", "es", "ru", "az"];

struct Sozluk {
    kim: String,
    /// Dilin kısa kodu; konuşma dillerinin adı ve sıralama için.
    kod: String,
    metin: HashMap<String, String>,
    adlar: HashMap<&'static str, String>,
    sira: Vec<&'static Dil>,
}

/// Menüde görünen bir arayüz dili.
pub struct Secenek {
    /// Dosyanın uzantısız adı.
    pub kim: String,
    /// Dilin adı ya da dosyanın hatalı satırı.
    pub ad: Result<String, usize>,
}

static ETKIN: RwLock<Option<&'static Sozluk>> = RwLock::new(None);

fn klasor() -> PathBuf {
    ayar::klasor().join("arayuz")
}

fn gomulu(kim: &str) -> Option<Map<String, Value>> {
    let (_, s) = GOMULU.iter().find(|x| x.0 == kim)?;
    coz(s).ok()
}

/// Hatada satır numarasını verir.
fn coz(s: &str) -> Result<Map<String, Value>, usize> {
    serde_json::from_str(s.trim_start_matches('\u{FEFF}')).map_err(|e| e.line())
}

/// Kullanıcının dosyası, programla gelen aynı adlı dilin önüne geçer.
fn ac(kim: &str) -> Option<Result<Map<String, Value>, usize>> {
    match std::fs::read(klasor().join(format!("{kim}.json"))) {
        Ok(b) => Some(String::from_utf8(b).map_err(|e| e.as_bytes()[..e.utf8_error().valid_up_to()].iter().filter(|b| **b == b'\n').count() + 1).and_then(|s| coz(&s))),
        Err(_) => gomulu(kim).map(Ok),
    }
}

fn ad(kim: &str, m: &Map<String, Value>) -> String {
    m.get("_ad").and_then(Value::as_str).map(str::trim).filter(|a| !a.is_empty()).unwrap_or(kim).chars().take(60).collect()
}

/// Metindeki {0}, {1} işaretleri.
fn isaretler(s: &str) -> Vec<&str> {
    let mut i: Vec<&str> = s.match_indices('{').filter_map(|(n, _)| s.get(n..n + 3)).filter(|x| x.ends_with('}') && x.as_bytes()[1].is_ascii_digit()).collect();
    i.sort();
    i
}

/// Eksik, boş ya da işaretleri uymayan metin İngilizcesiyle dolar. İkinci değer bunların sayısıdır.
fn kur(kim: &str, m: &Map<String, Value>) -> (Sozluk, usize) {
    let mut eksik = 0;
    let metin = gomulu("en")
        .unwrap_or_default()
        .into_iter()
        .filter(|(k, _)| !k.starts_with('_'))
        .map(|(k, v)| {
            let en = v.as_str().unwrap_or("").to_string();
            let y = m.get(&k).and_then(Value::as_str).filter(|y| !y.trim().is_empty() && isaretler(y) == isaretler(&en));
            eksik += y.is_none() as usize;
            let y = y.map_or(en, str::to_string);
            (k, y)
        })
        .collect();
    let kod: String = m.get("_kod").and_then(Value::as_str).unwrap_or(kim).trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(20).collect();
    let adlar = dil_adlari(&kod);
    let mut sira: Vec<&'static Dil> = DILLER.iter().collect();
    if kod != "tr" {
        let yerel = HSTRING::from(kod.as_str());
        let u: HashMap<&str, Vec<u16>> = adlar.iter().map(|(k, a)| (*k, a.encode_utf16().collect())).collect();
        sira.sort_by(|a, b| {
            let (x, y) = (&u[a.kod], &u[b.kod]);
            // 1, 2, 3: küçük, eşit, büyük. 0: bu dil kodunu Windows tanımıyor.
            match unsafe { CompareStringEx(&yerel, NORM_IGNORECASE, x, y, None, None, None) }.0 {
                0 => x.cmp(y),
                n => n.cmp(&2),
            }
        });
    }
    (Sozluk { kim: kim.into(), kod, metin, adlar, sira }, eksik)
}

/// Konuşma dillerinin adları. Türkçesi listede, ötekiler Windows'un dil verisinden (ICU).
fn dil_adlari(kod: &str) -> HashMap<&'static str, String> {
    type Ad = unsafe extern "C" fn(*const u8, *const u8, *mut u16, i32, *mut i32) -> i32;
    let f: Option<Ad> = (kod != "tr")
        .then(|| unsafe {
            let k = LoadLibraryExW(w!("icuuc.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            GetProcAddress(k, s!("uloc_getDisplayName")).map(|f| std::mem::transmute::<_, Ad>(f))
        })
        .flatten();
    DILLER
        .iter()
        .map(|d| {
            let (icu, ek) = match d.kod {
                "ku-Kurmanji" => ("ku", " (Kurmancî)"),
                "ku-Sorani" => ("ku", " (Soranî)"),
                "no-Bokmål" => ("nb", ""),
                "no-Nynorsk" => ("nn", ""),
                "sr" => ("sr-Cyrl", ""),
                "sr_latn" => ("sr-Latn", ""),
                k => (k, ""),
            };
            let ad = f.and_then(|f| {
                let (a, b) = (format!("{icu}\0"), format!("{kod}\0"));
                let (mut t, mut hata) = ([0u16; 120], 0);
                let n = unsafe { f(a.as_ptr(), b.as_ptr(), t.as_mut_ptr(), t.len() as i32, &mut hata) };
                (hata <= 0 && n > 0 && n < t.len() as i32).then(|| String::from_utf16_lossy(&t[..n as usize]))
            });
            let ad = ad.filter(|a| a != icu).map_or(d.tr.to_string(), |a| {
                let mut h = a.chars();
                let bas = match h.next() {
                    Some('i') if ["az", "tr"].contains(&kod.split('-').next().unwrap_or("")) => "İ".into(),
                    b => b.map(|b| b.to_uppercase().collect::<String>()).unwrap_or_default(),
                };
                bas + h.as_str() + ek
            });
            (d.kod, ad)
        })
        .collect()
}

fn etkin() -> &'static Sozluk {
    if let Some(s) = *ETKIN.read().unwrap() {
        return s;
    }
    static TR: OnceLock<Sozluk> = OnceLock::new();
    TR.get_or_init(|| kur("tr", &gomulu("tr").unwrap_or_default()).0)
}

/// Etkin arayüz dilindeki metin.
pub fn soz(anahtar: &str) -> &'static str {
    match etkin().metin.get(anahtar) {
        Some(m) => m,
        None => {
            debug_assert!(false, "metin yok: {anahtar}");
            "?"
        }
    }
}

/// `{0}`, `{1}` yerlerine değerleri koyar. Değerin içindeki işaretlere dokunmaz.
pub fn sozf(anahtar: &str, degerler: &[&dyn Display]) -> String {
    let mut kalan = soz(anahtar);
    let mut y = String::new();
    while let Some(i) = kalan.find('{') {
        y += &kalan[..i];
        let n = kalan.as_bytes().get(i + 1).map(|b| b.wrapping_sub(b'0') as usize);
        match n.and_then(|n| degerler.get(n)).filter(|_| kalan.as_bytes().get(i + 2) == Some(&b'}')) {
            Some(d) => {
                y += &d.to_string();
                kalan = &kalan[i + 3..];
            }
            None => {
                y.push('{');
                kalan = &kalan[i + 1..];
            }
        }
    }
    y + kalan
}

pub fn dil_adi(d: &Dil) -> &'static str {
    etkin().adlar.get(d.kod).map_or(d.tr, |a| a)
}

pub fn etkin_mi(kim: &str) -> bool {
    etkin().kim == kim
}

/// Etkin arayüz dilinin kısa kodu.
pub fn kod() -> &'static str {
    &etkin().kod
}

/// Konuşma dilleri, etkin arayüz diline göre sıralı.
pub fn sira() -> &'static [&'static Dil] {
    &etkin().sira
}

/// Windows'un diline uyan arayüz dili; yoksa İngilizce.
pub fn varsayilan() -> String {
    let mut t = [0u16; 85];
    let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut t), 0) }.max(1) as usize;
    let w = String::from_utf16_lossy(&t[..n - 1]);
    let var = listele();
    [w.as_str(), w.split('-').next().unwrap_or("")].iter().find_map(|a| var.iter().find(|s| s.ad.is_ok() && s.kim.eq_ignore_ascii_case(a))).map_or("en".into(), |s| s.kim.clone())
}

pub fn listele() -> Vec<Secenek> {
    let mut kim: Vec<String> = GOMULU.iter().map(|x| x.0.to_string()).collect();
    let mut ek: Vec<String> = std::fs::read_dir(klasor())
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| d.path())
        .filter(|y| y.extension().is_some_and(|u| u.eq_ignore_ascii_case("json")))
        .filter_map(|y| Some(y.file_stem()?.to_str()?.to_string()))
        .filter(|k| !kim.contains(k))
        .collect();
    ek.sort();
    kim.append(&mut ek);
    kim.into_iter().filter_map(|k| ac(&k).map(|m| Secenek { ad: m.map(|m| ad(&k, &m)), kim: k })).collect()
}

/// Arayüz dilini değiştirir; dilin adını ve İngilizce kalan metin sayısını verir.
pub fn sec(kim: &str) -> Option<(String, usize)> {
    let m = ac(kim)?.ok()?;
    let (s, eksik) = kur(kim, &m);
    // Metinler program boyunca `&'static` verilir; her seçimde birkaç on KB kalır.
    *ETKIN.write().unwrap() = Some(Box::leak(Box::new(s)));
    Some((ad(kim, &m), eksik))
}

/// Çevrilecek yeni dosyayı etkin dilin metinleriyle hazırlar.
pub fn yeni_dosya(etkin_kim: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(klasor())?;
    let kaynak = GOMULU.iter().find(|x| x.0 == etkin_kim).unwrap_or(&GOMULU[1]).1;
    for n in 1.. {
        let ad = if n == 1 { "my-language".into() } else { format!("my-language-{n}") };
        let yol = klasor().join(format!("{ad}.json"));
        // Menüde öteki dillerden ayırt edilsin.
        let satirlar = kaynak.lines().map(|s| if s.starts_with("  \"_ad\"") { format!("  \"_ad\": \"{ad}\",") } else { s.into() });
        let icerik = satirlar.collect::<Vec<String>>().join("\r\n") + "\r\n";
        match std::fs::File::create_new(&yol) {
            Ok(mut f) => {
                std::io::Write::write_all(&mut f, icerik.as_bytes())?;
                return Ok(yol);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

pub fn klasoru_hazirla() -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(klasor())?;
    Ok(klasor())
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn gomulu_diller_tam() {
        let en = gomulu("en").unwrap();
        for (k, _) in GOMULU {
            let m = gomulu(k).unwrap_or_else(|| panic!("{k} okunamadı"));
            assert_eq!(m.keys().collect::<Vec<_>>(), en.keys().collect::<Vec<_>>(), "{k}");
            let (s, eksik) = kur(k, &m);
            assert_eq!((eksik, s.kod.as_str()), (0, *k));
            assert!(s.adlar.values().all(|a| !a.is_empty()) && s.sira.len() == DILLER.len());
            println!("{k}: {}", s.sira.iter().map(|d| s.adlar[d.kod].as_str()).collect::<Vec<_>>().join(", "));
        }
    }

    /// Kaynakta kullanılan her anahtar dosyalarda var, dosyalardaki her metin kullanılıyor.
    #[test]
    fn anahtarlar_kaynakla_ayni() {
        let mut kullanilan = std::collections::BTreeSet::new();
        for d in std::fs::read_dir("src").unwrap().flatten().filter(|d| d.file_name() != "arayuz.rs") {
            let s = std::fs::read_to_string(d.path()).unwrap();
            for bas in ["soz(\"", "sozf(\""] {
                for (i, _) in s.match_indices(bas) {
                    if s[..i].chars().last().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let k = &s[i + bas.len()..];
                    kullanilan.insert(k[..k.find('"').unwrap()].to_string());
                }
            }
        }
        let var: std::collections::BTreeSet<_> = gomulu("en").unwrap().into_iter().map(|x| x.0).filter(|k| !k.starts_with('_')).collect();
        assert_eq!(kullanilan, var);
    }

    #[test]
    fn eksik_ve_bozuk_metin_ingilizce_kalir() {
        let m = coz("\u{FEFF}{\"_ad\": \"Deneme\", \"_kod\": \"qq\", \"kaydet\": \"Kkk\", \"dil_kullan\": \"işaretsiz\", \"sil\": \" \", \"dakika\": \"{1}-{0}\"}").unwrap();
        let (s, eksik) = kur("deneme", &m);
        assert_eq!((s.metin["kaydet"].as_str(), s.metin["dil_kullan"].as_str(), s.metin["sil"].as_str()), ("Kkk", "Use {0}", "Remove"));
        assert_eq!((s.metin["dakika"].as_str(), eksik), ("{1}-{0}", s.metin.len() - 2));
        assert_eq!(coz("{\n\"a\": \"b\"\n\"c\": \"d\"}"), Err(3));
    }

    #[test]
    fn degerler_yerine_konur() {
        assert_eq!(sozf("dakika", &[&3, &5]), "3 dk 5 sn");
        assert_eq!(sozf("kaydedildi", &[&"C:\\{0}.txt"]), "Kaydedildi: C:\\{0}.txt");
    }
}
