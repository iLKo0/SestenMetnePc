//! SestenMetne PC: her programda konuşarak yazma, dosyadan metin ve altyazı.
//! Ses bilgisayardan çıkmaz; internet yalnızca yeni dil eklerken kullanılır.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod altyazi;
mod arayuz;
mod ayar;
mod balon;
mod dil_penceresi;
mod diller;
mod dinleyici;
mod dosya;
mod gorunum;
mod mikrofon;
mod motor;
mod olay;
mod pencere;
mod yazici;

use arayuz::{soz, sozf};
use ayar::{Ayar, Kisayol};
use balon::Balon;
use diller::Dil;
use dinleyici::{DinleOlay, Dinleyici, Kaynak};
use olay::{Olay, gonder};
use pencere::{Hal, Pencere};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};
use yazici::{Is, YaziciOlay};

const SESSIZLIK: Duration = Duration::from_secs(30);

enum Mik {
    Yok,
    Pencere(Dinleyici),
    /// Dinleyici bitince None olur; yazıcı son sözleri yazarken kayıt sürer.
    Dikte { dinleyici: Option<Dinleyici>, yazici: Sender<Is>, hedef: HWND, uzakta: bool },
}

/// Süren dil indirmesi.
struct Indirme {
    dil: &'static Dil,
    iptal: Arc<AtomicBool>,
    is: std::thread::JoinHandle<()>,
}

struct Program {
    balon: Balon,
    pencere: Pencere,
    tepsi: Option<TrayIcon>,
    /// Yenilenen menü o sırada açık olabilir; bir öncekini de yaşatır.
    menuler: [Option<Menu>; 2],
    ayar: Ayar,
    kisayol_hatasi: Option<String>,
    mik: Mik,
    /// Süren ya da son işin dili. İş sürerken seçilen dil sonraki işte geçerlidir.
    is_dili: &'static Dil,
    no: u64,
    dosya: Option<Arc<AtomicBool>>,
    /// Kaydederken önerilen ad.
    ad: String,
    indirme: Option<Indirme>,
}

thread_local!(static PROGRAM: RefCell<Option<(Program, Receiver<Olay>)>> = const { RefCell::new(None) });

/// Bekleyen olayları işler. Zaten işleniyorsa dıştaki çağrı kalanları da alır.
pub fn olaylari_isle() {
    PROGRAM.with(|p| {
        if let Ok(mut p) = p.try_borrow_mut()
            && let Some((p, k)) = p.as_mut()
        {
            while let Ok(o) = k.try_recv() {
                p.olay(o);
            }
        }
    });
}

fn ileti(s: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(s), w!("SestenMetne"), MB_OK | MB_ICONERROR) };
}

fn sure(s: f32) -> String {
    let s = s as u32;
    if s < 60 { sozf("saniye", &[&s]) } else { sozf("dakika", &[&(s / 60), &(s % 60)]) }
}

fn kaynak() -> Kaynak {
    // Yalnızca geliştirme derlemesinde: mikrofon yerine 16 bit 16 kHz ham ses dosyası.
    #[cfg(debug_assertions)]
    if let Some(b) = std::env::var_os("SESTENMETNE_SES").and_then(|y| std::fs::read(y).ok()) {
        return Kaynak::Hazir(b.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect());
    }
    Kaynak::Mikrofon
}

impl Program {
    fn durum(&self, mesaj: &str, hata: bool) {
        let hal = match (&self.mik, &self.dosya) {
            (Mik::Pencere(_), _) => Hal::Kayit,
            (_, Some(_)) => Hal::Dosya,
            _ => Hal::Bos,
        };
        self.pencere.durum(hal, mesaj, hata);
    }

    fn ayarlari_goster(&self) {
        self.pencere.ayarlar(&self.ayar.kisayol, self.kisayol_hatasi.as_deref(), ayar::baslangicta_mi());
    }

    fn pencere_kapandi(&mut self) {
        if self.tepsi.is_none() {
            return gonder(Olay::Cik); // tepsi simgesi yoksa pencere tek erişim yoludur
        }
        if let Mik::Pencere(_) = self.mik {
            self.kayit_dugmesi(); // gizli pencerede mikrofon açık kalmasın
        }
        self.pencere.gizle();
        dil_penceresi::gizle();
        if pencere::kisayol_seciliyor() {
            self.kisayol_kur();
            self.ayarlari_goster();
        }
    }

    // --- Diller ---
    fn dil_sec(&mut self, dil: &'static Dil) {
        if !dil.kurulu() {
            return;
        }
        self.ayar.dil = dil;
        let hata = self.ayar.sakla().err();
        self.pencere.dil(dil);
        self.menuyu_kur();
        dil_penceresi::degisti(dil, hata.as_deref());
    }

    fn dil_indir(&mut self, dil: &'static Dil) {
        if self.indirme.is_some() {
            return;
        }
        let iptal = Arc::new(AtomicBool::new(false));
        let i = iptal.clone();
        let is = std::thread::spawn(move || {
            let r = dil.paket().indir(&i, |o| gonder(Olay::DilIlerleme(o)));
            // Kullanıma almadan önce gerçekten açılıyor mu bak.
            let r = r.and_then(|oldu| match motor::Canli::ac(dil) {
                Err(e) if oldu => {
                    let _ = dil.paket().sil();
                    Err(e)
                }
                _ => Ok(oldu),
            });
            gonder(Olay::DilBitti(dil, r));
        });
        self.indirme = Some(Indirme { dil, iptal, is });
    }

    fn dil_bitti(&mut self, dil: &'static Dil, r: Result<bool, String>) {
        self.indirme = None;
        dil_penceresi::indirme_bitti();
        let bos = matches!(self.mik, Mik::Yok) && self.dosya.is_none();
        match r {
            Ok(true) => {
                self.dil_sec(dil);
                if bos {
                    self.durum(&sozf("dil_eklendi", &[&dil.ad()]), false);
                }
            }
            Ok(false) => dil_penceresi::degisti(self.ayar.dil, None),
            Err(e) => {
                dil_penceresi::degisti(self.ayar.dil, Some(&e));
                if bos {
                    self.durum(&e, true);
                }
            }
        }
    }

    fn dil_sil(&mut self, p: &'static diller::Paket) {
        if self.ayar.dil.paket().ad == p.ad {
            self.dil_sec(diller::turkce());
        }
        let r = p.sil();
        self.menuyu_kur();
        dil_penceresi::degisti(self.ayar.dil, r.err().as_deref());
    }

    // --- Arayüz dili ---
    fn arayuz_sec(&mut self, kim: String) {
        let Some((ad, eksik)) = arayuz::sec(&kim) else { return };
        self.ayar.arayuz = Some(kim);
        let hata = self.ayar.sakla().err();
        self.pencere.metinleri_yaz(self.ayar.dil);
        self.ayarlari_goster();
        dil_penceresi::kapat();
        self.menuyu_kur();
        match hata {
            Some(e) => self.pencere.uyar(&e),
            None if eksik > 0 => self.durum(&sozf("arayuz_eksik", &[&ad, &eksik]), false),
            None => self.durum(&sozf("arayuz_secildi", &[&ad]), false),
        }
    }

    fn arayuz_ekle(&mut self) {
        let etkin = self.ayar.arayuz.clone().unwrap_or_else(arayuz::varsayilan);
        let r = arayuz::yeni_dosya(&etkin).and_then(|y| std::process::Command::new("notepad.exe").arg(&y).spawn().map(|_| y));
        match r {
            Ok(y) => self.durum(&sozf("arayuz_yardim", &[&y.file_name().unwrap_or_default().to_string_lossy()]), false),
            Err(e) => self.pencere.uyar(&sozf("arayuz_olmadi", &[&e])),
        }
    }

    // --- Tepsi ---
    fn menuyu_kur(&mut self) {
        let Some(t) = &self.tepsi else { return };
        let kur = || -> Result<Menu, tray_icon::menu::Error> {
            let m = |kim: &str, s: &str| MenuItem::with_id(kim, s, true, None);
            let dil = Submenu::new(sozf("dil_dugmesi", &[&self.ayar.dil.ad()]), true);
            for d in arayuz::sira().iter().filter(|d| d.kurulu()) {
                dil.append(&CheckMenuItem::with_id(format!("dil:{}", d.kod), d.ad(), true, d.kod == self.ayar.dil.kod, None))?;
            }
            dil.append_items(&[&PredefinedMenuItem::separator(), &m("diller", soz("menu_dil_ekle"))])?;
            Menu::with_items(&[&m("ac", soz("tepsi_ac")), &dil, &m("arayuz", &format!("{}…", soz("menu_arayuz"))), &m("tus", soz("tepsi_kisayol")), &PredefinedMenuItem::separator(), &m("cik", soz("tepsi_cikis"))])
        };
        if let Ok(m) = kur() {
            t.set_menu(Some(Box::new(m.clone())));
            self.menuler.swap(0, 1);
            self.menuler[0] = Some(m);
        }
    }

    // --- Mikrofon ---
    fn dinleyici(&mut self, sessizlik: Option<Duration>) -> Dinleyici {
        self.no += 1;
        self.is_dili = self.ayar.dil;
        let no = self.no;
        Dinleyici::basla(kaynak(), self.is_dili, sessizlik, move |o| gonder(Olay::Dinle(no, o)))
    }

    /// Boşken kaydı başlatır, iş sürerken onu bitirir.
    fn kayit_dugmesi(&mut self) {
        if let Some(d) = &self.dosya {
            return d.store(true, Ordering::Relaxed);
        }
        match &self.mik {
            Mik::Pencere(d) => {
                d.bitir();
                self.pencere.durum(Hal::Bitiyor, soz("son_cumleler"), false);
            }
            Mik::Dikte { .. } => self.durum(soz("once_dikte"), true),
            Mik::Yok => {
                let d = self.dinleyici(None);
                self.mik = Mik::Pencere(d);
                self.ad = soz("kayit_adi").into();
                self.durum(&sozf("dinleniyor_dil", &[&self.is_dili.ad()]), false);
                self.pencere.metin("", Some(""));
            }
        }
    }

    // --- Her programda sesle yazma ---
    fn dikte_dugmesi(&mut self) {
        match &mut self.mik {
            Mik::Dikte { dinleyici, .. } => {
                if let Some(d) = dinleyici {
                    d.bitir();
                    self.balon.yaz(soz("yaziliyor"), "", false);
                }
            }
            Mik::Pencere(_) => self.balon.mesaj(unsafe { GetForegroundWindow() }, soz("pencerede_kayit")),
            Mik::Yok => {
                let h = unsafe { GetForegroundWindow() };
                if h.is_invalid() {
                    return self.balon.mesaj(h, soz("once_tikla"));
                }
                let d = self.dinleyici(Some(SESSIZLIK));
                let no = self.no;
                let y = yazici::basla(h, self.is_dili.bosluklu(), move |o| gonder(Olay::Yazici(no, o)));
                self.mik = Mik::Dikte { dinleyici: Some(d), yazici: y, hedef: h, uzakta: false };
                self.balon.esc(true);
                self.balon.ac(h, soz("konusabilirsin"), &self.ipucu());
            }
        }
    }

    fn ipucu(&self) -> String {
        let dil = if self.is_dili.kod == arayuz::kod() { String::new() } else { format!("{}   ", self.is_dili.ad()) };
        dil + &sozf("ipucu", &[&self.ayar.kisayol.yazi()])
    }

    /// Sesle yazmayı kapatır; ileti yoksa baloncuk hemen kaybolur.
    fn dikte_kapat(&mut self, mesaj: Option<&str>) {
        let Mik::Dikte { dinleyici, hedef, .. } = std::mem::replace(&mut self.mik, Mik::Yok) else { return };
        if let Some(d) = dinleyici {
            d.iptal();
        }
        self.no += 1;
        self.balon.esc(false);
        match mesaj {
            Some(m) => self.balon.mesaj(hedef, m),
            None => self.balon.gizle(),
        }
    }

    fn dinle_olayi(&mut self, o: DinleOlay) {
        let ipucu = self.ipucu();
        match (&mut self.mik, o) {
            (Mik::Pencere(_), DinleOlay::Seviye(s)) => self.pencere.seviye(s),
            (Mik::Pencere(_), DinleOlay::Ara(s)) => {
                self.pencere.metin(&s.metin, None);
                if let Some(g) = s.gecici {
                    self.pencere.gecici(&g);
                }
            }
            (Mik::Pencere(_), DinleOlay::Bitti(s, sn, uyari)) => {
                self.mik = Mik::Yok;
                let bos = s.metin.trim().is_empty();
                self.pencere.gecici("");
                self.pencere.metin(&s.metin, Some(&s.srt));
                match uyari {
                    Some(u) => self.durum(&u, true),
                    None if bos => self.konusma_yok(),
                    None => self.durum(&sozf("kayit_cevrildi", &[&sure(sn)]), false),
                }
            }
            (Mik::Pencere(_), DinleOlay::Hata(e)) => {
                self.mik = Mik::Yok;
                self.pencere.gecici("");
                self.durum(&e, true);
            }
            (Mik::Dikte { .. }, DinleOlay::Seviye(s)) => self.balon.seviye(s),
            (Mik::Dikte { dinleyici, yazici, uzakta, .. }, DinleOlay::Ara(s)) => {
                let _ = yazici.send(Is::Metin(s.duz));
                // "Yazılıyor" ve "geri dön" iletilerinin üstüne yazma.
                if let (Some(g), Some(_), false) = (s.gecici, dinleyici, *uzakta) {
                    self.balon.yaz(if g.is_empty() { soz("dinleniyor") } else { &g }, &ipucu, true);
                }
            }
            (Mik::Dikte { dinleyici, yazici, .. }, DinleOlay::Bitti(s, _, uyari)) => {
                *dinleyici = None;
                if s.duz.is_empty() {
                    return self.dikte_kapat(Some(soz("anlasilamadi")));
                }
                let _ = yazici.send(Is::Metin(s.duz));
                let _ = yazici.send(Is::Bitir);
                self.balon.yaz(uyari.as_deref().unwrap_or(soz("yaziliyor")), "", false);
            }
            (Mik::Dikte { .. }, DinleOlay::Hata(e)) => self.dikte_kapat(Some(&e)),
            (Mik::Yok, _) => {}
        }
    }

    fn yazici_olayi(&mut self, o: YaziciOlay) {
        match o {
            YaziciOlay::Engel(e) => self.dikte_kapat(Some(e)),
            YaziciOlay::Bekliyor(b) => {
                let ipucu = self.ipucu();
                if let Mik::Dikte { uzakta, dinleyici: Some(_), .. } = &mut self.mik {
                    *uzakta = b;
                    self.balon.yaz(if b { soz("pencereye_don") } else { soz("dinleniyor") }, &ipucu, true);
                }
            }
            YaziciOlay::Bitti => self.dikte_kapat(None),
            YaziciOlay::Kaldi(s) => {
                let m = if kopyala(&s) { soz("kalan_panoda") } else { soz("kalan_yazilamadi") };
                self.dikte_kapat(Some(m));
            }
        }
    }

    fn konusma_yok(&self) {
        self.durum(&sozf("konusma_yok", &[&self.is_dili.ad()]), true);
    }

    // --- Dosya ---
    fn dosya_sec(&self) {
        let h = self.pencere.0.0 as isize;
        std::thread::spawn(move || {
            let f = iletisim(h)
                .add_filter(soz("ses_ve_video"), &["mp3", "m4a", "wav", "ogg", "opus", "oga", "flac", "aac", "wma", "amr", "mp4", "mkv", "mov", "avi", "webm", "wmv", "3gp", "m4v"])
                .add_filter(soz("tum_dosyalar"), &["*"]);
            if let Some(y) = f.pick_file() {
                gonder(Olay::Dosya(y));
            }
        });
    }

    fn dosya_cevir(&mut self, yol: PathBuf) {
        if self.dosya.is_some() || !matches!(self.mik, Mik::Yok) {
            return self.pencere.uyar(soz("once_is"));
        }
        let dur = Arc::new(AtomicBool::new(false));
        self.dosya = Some(dur.clone());
        let ad = |p: Option<&std::ffi::OsStr>| p.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        self.ad = ad(yol.file_stem());
        self.is_dili = self.ayar.dil;
        let dil = self.is_dili;
        self.durum(&sozf("cevriliyor", &[&dil.ad(), &ad(yol.file_name())]), false);
        self.pencere.metin("", Some(""));
        std::thread::spawn(move || {
            let bas = Instant::now();
            let cevir = |yol: &Path| {
                dosya::cevir(yol, dil, &dur, |m, i| gonder(Olay::DosyaAra(m.into(), i)))
            };
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cevir(&yol))).unwrap_or_else(|_| Err(soz("beklenmeyen").into()));
            gonder(Olay::DosyaBitti(r, bas.elapsed().as_secs_f32()));
        });
    }

    fn dosya_bitti(&mut self, r: Result<dosya::Sonuc, String>, gecen: f32) {
        let durduruldu = self.dosya.take().is_some_and(|d| d.load(Ordering::Relaxed));
        match r {
            Err(e) => self.durum(&e, true),
            Ok(s) => {
                let bos = s.metin.trim().is_empty();
                self.pencere.metin(&s.metin, Some(&s.srt));
                if durduruldu {
                    self.durum(soz("durduruldu"), false);
                } else if bos {
                    self.konusma_yok();
                } else {
                    let g = format!("{gecen:.1}").replace('.', soz("ondalik"));
                    self.durum(&sozf("ses_cevrildi", &[&sure(s.sure), &g]), false);
                }
            }
        }
    }

    fn kaydet(&self) {
        let h = self.pencere.0.0 as isize;
        let (metin, srt) = self.pencere.gorunen();
        let uzanti = if srt { "srt" } else { "txt" };
        let ad = format!("{}.{uzanti}", if self.ad.is_empty() { soz("metin_adi") } else { &self.ad });
        std::thread::spawn(move || {
            let Some(yol) = iletisim(h).add_filter(if uzanti == "srt" { soz("srt_altyazi") } else { soz("metin") }, &[uzanti]).set_file_name(ad).save_file() else { return };
            gonder(match std::fs::write(&yol, metin) {
                Ok(()) => Olay::Bildirim(sozf("kaydedildi", &[&yol.display()]), false),
                Err(e) => Olay::Bildirim(sozf("kaydedilemedi", &[&e]), true),
            });
        });
    }

    // --- Ayarlar ---
    fn kisayol_degistir(&mut self, k: Kisayol) {
        let hata = match k.denetle() {
            Err(e) => Some(e.into()),
            Ok(k) if self.balon.kisayol(Some(&k)) => {
                self.ayar.kisayol = k;
                self.kisayol_hatasi = self.ayar.sakla().err();
                return self.ayarlari_goster();
            }
            Ok(k) => Some(sozf("kisayol_dolu", &[&k.yazi()])),
        };
        self.kisayol_kur();
        self.kisayol_hatasi = hata;
        self.ayarlari_goster();
    }

    fn kisayol_kur(&mut self) {
        self.kisayol_hatasi = (!self.balon.kisayol(Some(&self.ayar.kisayol))).then(|| sozf("kisayol_dolu_degistir", &[&self.ayar.kisayol.yazi()]));
    }

    fn olay(&mut self, o: Olay) {
        match o {
            Olay::SesleYaz => self.dikte_dugmesi(),
            Olay::Esc => self.dikte_kapat(None),
            Olay::PencereAc => self.pencere.ac(),
            Olay::Cik => unsafe { PostQuitMessage(0) },
            Olay::PencereKapandi => self.pencere_kapandi(),
            Olay::KayitDugmesi => self.kayit_dugmesi(),
            Olay::DosyaSec => self.dosya_sec(),
            Olay::Dosya(y) => self.dosya_cevir(y),
            Olay::Kopyala => self.pencere.kopyalandi(kopyala(&self.pencere.gorunen().0)),
            Olay::Kaydet => self.kaydet(),
            Olay::KisayolSec => {
                // Yeni tuşlar dinlenirken eski kısayol araya girmesin.
                self.balon.kisayol(None);
                self.pencere.ac();
                self.pencere.kisayol_sec();
            }
            Olay::KisayolVazgec => {
                self.kisayol_kur();
                self.ayarlari_goster();
            }
            Olay::Kisayol(k) => self.kisayol_degistir(k),
            Olay::Baslangic => {
                if let Err(e) = ayar::baslangic(!ayar::baslangicta_mi()) {
                    self.pencere.uyar(&sozf("ayar_degismedi", &[&e]));
                }
                self.ayarlari_goster();
            }
            Olay::TemaDegisti => {
                self.pencere.temayi_uygula();
                dil_penceresi::temayi_uygula();
            }
            Olay::DilSec(d) => self.dil_sec(d),
            Olay::DilPenceresi => {
                self.pencere.ac();
                dil_penceresi::ac(self.pencere.0, self.ayar.dil);
            }
            Olay::ArayuzMenusu => {
                self.pencere.ac();
                self.pencere.arayuz_menusu();
            }
            Olay::ArayuzSec(k) => self.arayuz_sec(k),
            Olay::ArayuzEkle => self.arayuz_ekle(),
            Olay::ArayuzKlasor => {
                if let Err(e) = arayuz::klasoru_hazirla().and_then(|y| std::process::Command::new("explorer.exe").arg(y).spawn()) {
                    self.pencere.uyar(&sozf("arayuz_olmadi", &[&e]));
                }
            }
            Olay::DilIndir(d) => self.dil_indir(d),
            Olay::DilIptal => {
                if let Some(i) = &self.indirme {
                    i.iptal.store(true, Ordering::Relaxed);
                }
            }
            Olay::DilSil(p) => self.dil_sil(p),
            Olay::DilIlerleme(o) => {
                if let Some(i) = &self.indirme {
                    dil_penceresi::ilerleme(i.dil.paket(), o);
                }
            }
            Olay::DilBitti(d, r) => self.dil_bitti(d, r),
            Olay::Dinle(no, o) if no == self.no => self.dinle_olayi(o),
            Olay::Yazici(no, o) if no == self.no => self.yazici_olayi(o),
            Olay::Dinle(..) | Olay::Yazici(..) => {}
            Olay::DosyaAra(m, i) => {
                self.pencere.metin(&m, None);
                self.pencere.ilerleme(i);
            }
            Olay::DosyaBitti(r, s) => self.dosya_bitti(r, s),
            Olay::Bildirim(m, h) => self.durum(&m, h),
        }
    }
}

fn kopyala(s: &str) -> bool {
    arboard::Clipboard::new().and_then(|mut p| p.set_text(s.replace("\r\n", "\n").replace('\n', "\r\n"))).is_ok()
}

/// Ana pencereye bağlı dosya iletişim kutusu.
fn iletisim(h: isize) -> rfd::FileDialog {
    use raw_window_handle::*;
    struct Sahip(isize);
    impl HasWindowHandle for Sahip {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let h = std::num::NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(h))) })
        }
    }
    impl HasDisplayHandle for Sahip {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            Ok(DisplayHandle::windows())
        }
    }
    rfd::FileDialog::new().set_parent(&Sahip(h))
}

/// Program zaten açıksa penceresini öne getirir.
fn zaten_acik() -> bool {
    unsafe {
        let kilit = CreateMutexW(None, false, w!("Local\\SestenMetnePc"));
        if kilit.is_ok() && GetLastError() != ERROR_ALREADY_EXISTS {
            std::mem::forget(kilit); // program kapanana dek tutulur
            return false;
        }
        if let Ok(h) = FindWindowW(balon::SINIF, None) {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let _ = PostMessageW(Some(h), balon::GOSTER, WPARAM(0), LPARAM(0));
        }
        true
    }
}

fn tepsi() -> Result<TrayIcon, Box<dyn std::error::Error>> {
    MenuEvent::set_event_handler(Some(Arc::new(|e: MenuEvent| match e.id.0.as_str() {
        "cik" => gonder(Olay::Cik),
        "tus" => gonder(Olay::KisayolSec),
        "diller" => gonder(Olay::DilPenceresi),
        "arayuz" => gonder(Olay::ArayuzMenusu),
        "ac" => gonder(Olay::PencereAc),
        k => {
            if let Some(d) = k.strip_prefix("dil:").and_then(diller::bul) {
                gonder(Olay::DilSec(d));
            }
        }
    })));
    TrayIconEvent::set_event_handler(Some(|e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            gonder(Olay::PencereAc);
        }
    }));
    Ok(TrayIconBuilder::new()
        .with_menu_on_left_click(false)
        .with_tooltip("SestenMetne")
        .with_icon(tray_icon::Icon::from_rgba(include_bytes!("../veri/simge32.rgba").to_vec(), 32, 32)?)
        .build()?)
}

fn baslat(gizli: bool) -> windows::core::Result<HWND> {
    gorunum::baslat();
    let mut ayar = Ayar::yukle();
    if ayar.arayuz.as_deref().and_then(arayuz::sec).is_none() {
        ayar.arayuz = None; // seçilmemiş ya da dosyası artık yok: Windows'un dili
        arayuz::sec(&arayuz::varsayilan());
    }
    let balon = Balon::kur()?;
    let kuyruk = olay::kur(balon.0);
    let pencere = Pencere::kur()?;
    std::thread::spawn(|| {
        diller::temizle();
        let _ = std::fs::remove_dir_all(ayar::klasor().join("ekran")); // 1.0'ın tarayıcı önbelleği
    });
    let mut p = Program {
        balon,
        pencere,
        tepsi: tepsi().ok(),
        menuler: [None, None],
        is_dili: ayar.dil,
        ayar,
        kisayol_hatasi: None,
        mik: Mik::Yok,
        no: 0,
        dosya: None,
        ad: String::new(),
        indirme: None,
    };
    p.menuyu_kur();
    p.kisayol_kur();
    p.pencere.dil(p.ayar.dil);
    p.ayarlari_goster();
    p.durum(soz("hazir"), false);
    if !gizli || p.tepsi.is_none() {
        p.pencere.ac();
    } else if let Some(h) = &p.kisayol_hatasi {
        p.balon.mesaj(HWND::default(), h);
    }
    PROGRAM.set(Some((p, kuyruk)));
    Ok(pencere.0)
}

fn main() {
    let gizli = std::env::args().any(|a| a == ayar::GIZLI);
    if zaten_acik() {
        return;
    }
    let pencere = match baslat(gizli) {
        Ok(h) => h,
        Err(e) => return ileti(&sozf("baslatilamadi", &[&e])),
    };
    let mut m = MSG::default();
    unsafe {
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == WM_DROPFILES {
                m.hwnd = pencere; // dosya bir düğmenin ya da metin kutusunun üstüne de bırakılabilir
            } else if pencere::kisayol_seciliyor() && matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
                // Tab gezinmesin, Alt+Boşluk pencere menüsünü açmasın.
                DispatchMessageW(&m);
                continue;
            } else if pencere::alan_tusu(pencere, &m) {
                continue;
            } else if [pencere, dil_penceresi::hwnd()].iter().any(|h| !h.is_invalid() && IsDialogMessageW(*h, &m).as_bool()) {
                continue;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    // Yarım indirme arkada sürmesin; tepsi simgesi de hemen kalksın.
    if let Some((p, _)) = PROGRAM.take()
        && let Some(i) = p.indirme
    {
        i.iptal.store(true, Ordering::Relaxed);
        let _ = i.is.join();
    }
}
