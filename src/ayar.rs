//! Ayarlar (%LOCALAPPDATA%\SestenMetne\ayar.json) ve Windows ile başlama.
use crate::arayuz::{soz, sozf};
use crate::diller::{self, Dil};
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
    fn oku(v: &Value) -> Result<Self, &'static str> {
        let b = |a: &str| v[a].as_bool().unwrap_or(false);
        Kisayol {
            ctrl: b("ctrl"),
            alt: b("alt"),
            shift: b("shift"),
            win: b("win"),
            tus: v["tus"].as_u64().unwrap_or(0) as u32,
            ad: v["ad"].as_str().unwrap_or("").chars().take(20).collect(),
        }
        .denetle()
    }

    /// Kullanılamayacak kısayolun nedenini söyler.
    pub fn denetle(self) -> Result<Self, &'static str> {
        let k = self;
        let islev = (0x70..=0x87).contains(&k.tus);
        if !(0x08..=0xFE).contains(&k.tus) || k.ad.is_empty() {
            Err(soz("tus_olmaz"))
        } else if !(k.ctrl || k.alt || k.win || islev) {
            Err(soz("tus_yardimci"))
        } else if k.ctrl && k.alt && !k.shift && !k.win && !islev {
            Err(soz("tus_altgr"))
        } else {
            Ok(k)
        }
    }

    fn json(&self) -> Value {
        json!({"ctrl": self.ctrl, "alt": self.alt, "shift": self.shift, "win": self.win, "tus": self.tus, "ad": self.ad})
    }

    pub fn yazi(&self) -> String {
        let mut p: Vec<&str> = [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift"), (self.win, "Win")].iter().filter(|x| x.0).map(|x| x.1).collect();
        p.push(if self.tus == 0x20 { soz("bosluk") } else { &self.ad });
        p.join("+")
    }
}

pub struct Ayar {
    pub kisayol: Kisayol,
    pub dil: &'static Dil,
    /// Arayüz dili; None ise Windows'un dili.
    pub arayuz: Option<String>,
}

impl Ayar {
    /// Okunamayan ya da artık geçersiz olan ayar varsayılana döner.
    fn oku(v: &Value) -> Self {
        Ayar {
            kisayol: Kisayol::oku(&v["kisayol"]).unwrap_or_default(),
            dil: v["dil"].as_str().and_then(diller::bul).filter(|d| d.kurulu()).unwrap_or_else(diller::turkce),
            arayuz: v["arayuz"].as_str().map(Into::into),
        }
    }

    fn json(&self) -> Value {
        json!({"kisayol": self.kisayol.json(), "dil": self.dil.kod, "arayuz": self.arayuz})
    }

    pub fn yukle() -> Self {
        let v = std::fs::read_to_string(klasor().join("ayar.json")).ok().and_then(|s| serde_json::from_str(&s).ok());
        Self::oku(&v.unwrap_or(Value::Null))
    }

    pub fn sakla(&self) -> Result<(), String> {
        std::fs::create_dir_all(klasor())
            .and_then(|_| std::fs::write(klasor().join("ayar.json"), self.json().to_string()))
            .map_err(|e| sozf("ayar_saklanamadi", &[&e]))
    }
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

    #[test]
    fn eski_ve_eksik_ayar_varsayilana_doner() {
        // 1.0 dosyasında dil yoktu.
        let a = Ayar::oku(&json!({"kisayol": {"ctrl": true, "shift": true, "tus": 0x78, "ad": "F9"}}));
        assert_eq!((a.kisayol.yazi().as_str(), a.dil.kod), ("Ctrl+Shift+F9", "tr"));
        assert_eq!(Ayar::oku(&json!({"dil": "yok"})).dil.kod, "tr");
        let a = Ayar { kisayol: Kisayol::default(), dil: diller::bul("az").unwrap(), arayuz: Some("de".into()) };
        let a = Ayar::oku(&a.json());
        assert_eq!((a.dil.kod, a.arayuz.as_deref()), ("az", Some("de")));
    }
}
