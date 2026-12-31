//! Ayarlar (%LOCALAPPDATA%\SestenMetne\ayar.json) ve Windows ile başlama.
use serde_json::{Value, json};
use std::path::PathBuf;
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

const BASLANGIC: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AD: &str = "SestenMetne";
/// Windows ile başlarken pencere açılmaz, yalnızca tepsi simgesi görünür.
pub const GIZLI: &str = "--gizli";

pub fn klasor() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("SestenMetne")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kisayol {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Windows sanal tuş kodu.
    pub tus: u32,
    pub ad: String,
}

impl Default for Kisayol {
    fn default() -> Self {
        Kisayol { ctrl: true, alt: false, shift: true, win: false, tus: 0x20, ad: "Boşluk".into() }
    }
}

impl Kisayol {
    /// Sayfadan ya da ayar dosyasından gelen kısayol; kullanılamayacaksa nedeni.
    pub fn oku(v: &Value) -> Result<Self, &'static str> {
        let b = |a: &str| v[a].as_bool().unwrap_or(false);
        let k = Kisayol {
            ctrl: b("ctrl"),
            alt: b("alt"),
            shift: b("shift"),
            win: b("win"),
            tus: v["tus"].as_u64().unwrap_or(0) as u32,
            ad: v["ad"].as_str().unwrap_or("").chars().take(20).collect(),
        };
        let islev = (0x70..=0x87).contains(&k.tus);
        if !(0x08..=0xFE).contains(&k.tus) || k.ad.is_empty() {
            Err("Bu tuş kullanılamıyor.")
        } else if !(k.ctrl || k.alt || k.win || islev) {
            Err("Ctrl, Alt ya da Windows tuşuyla birlikte bir tuşa bas.")
        } else if k.ctrl && k.alt && !k.shift && !k.win && !islev {
            Err("Ctrl+Alt, AltGr ile aynıdır; @ ve € gibi harfleri bozar. Başka bir kısayol seç.")
        } else {
            Ok(k)
        }
    }

    fn json(&self) -> Value {
        json!({"ctrl": self.ctrl, "alt": self.alt, "shift": self.shift, "win": self.win, "tus": self.tus, "ad": self.ad})
    }

    pub fn yazi(&self) -> String {
        let mut p: Vec<&str> = [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift"), (self.win, "Win")].iter().filter(|x| x.0).map(|x| x.1).collect();
        p.push(&self.ad);
        p.join("+")
    }
}

pub fn yukle() -> Kisayol {
    std::fs::read_to_string(klasor().join("ayar.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| Kisayol::oku(&v["kisayol"]).ok())
        .unwrap_or_default()
}

pub fn sakla(k: &Kisayol) -> std::io::Result<()> {
    std::fs::create_dir_all(klasor())?;
    std::fs::write(klasor().join("ayar.json"), json!({"kisayol": k.json()}).to_string())
}

fn komut() -> String {
    format!("\"{}\" {GIZLI}", std::env::current_exe().unwrap_or_default().display())
}

pub fn baslangicta_mi() -> bool {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(BASLANGIC).and_then(|k| k.get_value::<String, _>(AD)).is_ok_and(|v| v == komut())
}

pub fn baslangic(ac: bool) -> std::io::Result<()> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(BASLANGIC)?;
    if ac { k.set_value(AD, &komut()) } else { k.delete_value(AD) }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn kisayol_kurallari() {
        let k = Kisayol::default();
        assert_eq!(k.yazi(), "Ctrl+Shift+Boşluk");
        assert_eq!(Kisayol::oku(&k.json()), Ok(k));
        assert!(Kisayol::oku(&json!({"shift": true, "tus": 65, "ad": "A"})).is_err());
        assert!(Kisayol::oku(&json!({"ctrl": true, "alt": true, "tus": 81, "ad": "Q"})).is_err());
        assert!(Kisayol::oku(&json!({"tus": 0x78, "ad": "F9"})).is_ok());
        assert!(Kisayol::oku(&json!({"ctrl": true})).is_err());
        assert!(Kisayol::oku(&Value::Null).is_err());
    }
}
