//! SestenMetne PC: her programda konuşarak yazma, dosyadan metin ve altyazı. İnternet kullanmaz.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod altyazi;
mod ayar;
mod balon;
mod dinleyici;
mod dosya;
mod mikrofon;
mod motor;
mod yazici;

use ayar::Kisayol;
use balon::{Balon, BalonOlay};
use dinleyici::{DinleOlay, Dinleyici, Kaynak};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::platform::windows::{IconExtWindows, WindowExtWindows};
use tao::window::{Icon, Theme, Window, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};
use wry::{DragDropEvent, WebContext, WebView, WebViewBuilder};
use yazici::{Is, YaziciOlay};

const SAYFA: &str = include_str!("sayfa.html");
const SESSIZLIK: Duration = Duration::from_secs(30);

enum Olay {
    Balon(BalonOlay),
    Sayfa(String),
    Birakildi(Vec<PathBuf>),
    PencereAc,
    KisayolSec,
    Cik,
    /// Numara, bitmiş bir kaydın geç gelen olaylarını ayırır.
    Dinle(u64, DinleOlay),
    Yazici(u64, YaziciOlay),
    DosyaSecildi(PathBuf),
    DosyaAra(String, Option<f32>),
    DosyaBitti(Result<dosya::Sonuc, String>, f32),
    Bildirim(String, bool),
}

/// Sayfada görünen metin. Pencere kapanınca sayfa bellekten bırakılır, yeniden açılınca buradan dolar.
#[derive(Default)]
struct Metin {
    metin: String,
    srt: String,
    ad: String,
}

enum Mik {
    Yok,
    Pencere(Dinleyici),
    /// Dinleyici bitince None olur; yazıcı son sözleri yazarken kayıt sürer.
    Dikte { dinleyici: Option<Dinleyici>, yazici: Sender<Is>, hedef: HWND, uzakta: bool },
}

struct Pencere {
    // Sayfa pencereden önce bırakılmalı.
    sayfa: WebView,
    pencere: Window,
}

struct Program {
    vekil: EventLoopProxy<Olay>,
    balon: Balon,
    kisayol: Kisayol,
    kisayol_hatasi: Option<String>,
    pencere: Option<Pencere>,
    ortam: WebContext,
    mik: Mik,
    no: u64,
    dosya: Option<Arc<AtomicBool>>,
    metin: Metin,
    son_durum: (String, bool),
    /// Pencere tepsideki "Kısayolu değiştir" ile açıldı; sayfa hazır olunca seçim başlar.
    kisayol_sec: bool,
}

fn ileti(s: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(s), w!("SestenMetne"), MB_OK | MB_ICONERROR) };
}

fn sure(s: f32) -> String {
    let s = s as u32;
    if s < 60 { format!("{s} sn") } else { format!("{} dk {} sn", s / 60, s % 60) }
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
    fn soyle(&self, v: Value) {
        if let Some(p) = &self.pencere {
            let _ = p.sayfa.evaluate_script(&format!("window.al&&al({v})"));
        }
    }

    fn durum(&mut self, mesaj: &str, hata: bool) {
        self.son_durum = (mesaj.into(), hata);
        self.durumu_soyle();
    }

    fn durumu_soyle(&self) {
        let (mesaj, hata) = &self.son_durum;
        let hal = match (&self.mik, &self.dosya) {
            (Mik::Pencere(_), _) => "kayit",
            (_, Some(_)) => "dosya",
            _ => "bos",
        };
        self.soyle(json!({"t": "durum", "hal": hal, "mesaj": mesaj, "hata": hata}));
    }

    /// Metni saklar ve sayfaya yollar. `srt` ya da `ad` verilmezse eskisi kalır.
    fn metni_yaz(&mut self, metin: String, srt: Option<String>, ad: Option<String>, gecici: Option<String>) {
        self.metin.metin = metin;
        if let Some(s) = srt {
            self.metin.srt = s;
        }
        if let Some(a) = ad {
            self.metin.ad = a;
        }
        self.metni_soyle(gecici);
    }

    fn metni_soyle(&self, gecici: Option<String>) {
        let m = &self.metin;
        self.soyle(json!({"t": "metin", "metin": m.metin, "srt": m.srt, "ad": m.ad, "gecici": gecici}));
    }

    fn ayarlari_soyle(&self) {
        self.soyle(json!({"t": "ayar", "kisayol": self.kisayol.yazi(), "hata": self.kisayol_hatasi, "baslangic": ayar::baslangicta_mi()}));
    }

    // --- Pencere ---
    fn pencere_ac(&mut self, hedef: &EventLoopWindowTarget<Olay>) {
        if self.pencere.is_none() {
            match self.pencere_kur(hedef) {
                Ok(p) => self.pencere = Some(p),
                Err(e) => return ileti(&format!("Pencere açılamadı. Microsoft Edge WebView2 kurulu olmalı.\n\n{e}")),
            }
        }
        let p = &self.pencere.as_ref().unwrap().pencere;
        p.set_visible(true);
        p.set_minimized(false);
        p.set_focus();
    }

    fn pencere_kur(&mut self, hedef: &EventLoopWindowTarget<Olay>) -> Result<Pencere, Box<dyn std::error::Error>> {
        let pencere = WindowBuilder::new()
            .with_title("SestenMetne")
            .with_inner_size(LogicalSize::new(760.0, 720.0))
            .with_min_inner_size(LogicalSize::new(480.0, 560.0))
            .with_window_icon(Icon::from_resource(1, None).ok())
            .with_visible(false)
            .build(hedef)?;
        let zemin = if pencere.theme() == Theme::Dark { (0x15, 0x19, 0x17, 255) } else { (0xF4, 0xF6, 0xF5, 255) };
        let (v1, v2) = (self.vekil.clone(), self.vekil.clone());
        let sayfa = WebViewBuilder::new_with_web_context(&mut self.ortam)
            .with_html(SAYFA)
            .with_background_color(zemin)
            .with_devtools(cfg!(debug_assertions))
            // Sayfa yalnızca kendi içeriğini gösterir.
            .with_navigation_handler(|u| !u.starts_with("http"))
            .with_ipc_handler(move |r| drop(v1.send_event(Olay::Sayfa(r.into_body()))))
            .with_drag_drop_handler(move |o| {
                if let DragDropEvent::Drop { paths, .. } = o {
                    let _ = v2.send_event(Olay::Birakildi(paths));
                }
                true
            })
            .build(&pencere)?;
        Ok(Pencere { pencere, sayfa })
    }

    fn hwnd(&self) -> Option<isize> {
        self.pencere.as_ref().map(|p| p.pencere.hwnd() as isize)
    }

    // --- Mikrofon ---
    fn dinleyici(&mut self, sessizlik: Option<Duration>) -> Dinleyici {
        self.no += 1;
        let (no, v) = (self.no, self.vekil.clone());
        Dinleyici::basla(kaynak(), sessizlik, move |o| drop(v.send_event(Olay::Dinle(no, o))))
    }

    fn kayit_dugmesi(&mut self) {
        match &self.mik {
            Mik::Pencere(d) => {
                d.bitir();
                self.soyle(json!({"t": "durum", "hal": "bitiyor", "mesaj": "Son cümleler yazılıyor"}));
            }
            Mik::Dikte { .. } => self.durum("Önce sesle yazmayı bitir.", true),
            Mik::Yok if self.dosya.is_some() => self.durum("Önce süren işi bitir.", true),
            Mik::Yok => {
                let d = self.dinleyici(None);
                self.mik = Mik::Pencere(d);
                self.metni_yaz(String::new(), Some(String::new()), Some("kayit".into()), Some(String::new()));
                self.durum("Dinleniyor, konuşabilirsin", false);
            }
        }
    }

    // --- Her programda sesle yazma ---
    fn dikte_dugmesi(&mut self) {
        match &mut self.mik {
            Mik::Dikte { dinleyici, .. } => {
                if let Some(d) = dinleyici {
                    d.bitir();
                    self.balon.yaz("Yazılıyor", "", false);
                }
            }
            Mik::Pencere(_) => self.balon.mesaj(unsafe { GetForegroundWindow() }, "Pencerede kayıt sürüyor. Önce onu bitir."),
            Mik::Yok => {
                let h = unsafe { GetForegroundWindow() };
                if h.is_invalid() {
                    return self.balon.mesaj(h, "Önce yazmak istediğin yere tıkla.");
                }
                let d = self.dinleyici(Some(SESSIZLIK));
                let (no, v) = (self.no, self.vekil.clone());
                let y = yazici::basla(h, move |o| drop(v.send_event(Olay::Yazici(no, o))));
                self.mik = Mik::Dikte { dinleyici: Some(d), yazici: y, hedef: h, uzakta: false };
                self.balon.esc(true);
                self.balon.ac(h, "Dinleniyor, konuşabilirsin", &self.ipucu());
            }
        }
    }

    fn ipucu(&self) -> String {
        format!("{}: bitir   Esc: durdur", self.kisayol.yazi())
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
            (Mik::Pencere(_), DinleOlay::Seviye(s)) => self.soyle(json!({"t": "seviye", "v": s})),
            (Mik::Pencere(_), DinleOlay::Ara(s)) => self.metni_yaz(s.metin, None, None, s.gecici),
            (Mik::Pencere(_), DinleOlay::Bitti(s, sn, uyari)) => {
                self.mik = Mik::Yok;
                let bos = s.metin.trim().is_empty();
                self.metni_yaz(s.metin, Some(s.srt), None, Some(String::new()));
                match uyari {
                    Some(u) => self.durum(&u, true),
                    None if bos => self.durum("Anlaşılır Türkçe konuşma bulunamadı.", true),
                    None => self.durum(&format!("{} kayıt yazıya çevrildi", sure(sn)), false),
                }
            }
            (Mik::Pencere(_), DinleOlay::Hata(e)) => {
                self.mik = Mik::Yok;
                self.durum(&e, true);
            }
            (Mik::Dikte { .. }, DinleOlay::Seviye(s)) => self.balon.seviye(s),
            (Mik::Dikte { dinleyici, yazici, uzakta, .. }, DinleOlay::Ara(s)) => {
                let _ = yazici.send(Is::Metin(s.duz));
                // "Yazılıyor" ve "geri dön" iletilerinin üstüne yazma.
                if let (Some(g), Some(_), false) = (s.gecici, dinleyici, *uzakta) {
                    self.balon.yaz(if g.is_empty() { "Dinleniyor" } else { &g }, &ipucu, true);
                }
            }
            (Mik::Dikte { dinleyici, yazici, .. }, DinleOlay::Bitti(s, _, uyari)) => {
                *dinleyici = None;
                if s.duz.is_empty() {
                    return self.dikte_kapat(Some("Konuşma anlaşılamadı."));
                }
                let _ = yazici.send(Is::Metin(s.duz));
                let _ = yazici.send(Is::Bitir);
                self.balon.yaz(uyari.as_deref().unwrap_or("Yazılıyor"), "", false);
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
                    self.balon.yaz(if b { "Yazmak için başladığın pencereye dön" } else { "Dinleniyor" }, &ipucu, true);
                }
            }
            YaziciOlay::Bitti => self.dikte_kapat(None),
            YaziciOlay::Kaldi(s) => {
                let m = if kopyala(&s) { "Kalan metin yazılamadı, panoya kopyalandı. Ctrl+V ile yapıştır." } else { "Kalan metin yazılamadı." };
                self.dikte_kapat(Some(m));
            }
        }
    }

    // --- Dosya ---
    fn dosya_sec(&self) {
        let (v, h) = (self.vekil.clone(), self.hwnd());
        std::thread::spawn(move || {
            let f = iletisim(h)
                .add_filter("Ses ve video", &["mp3", "m4a", "wav", "ogg", "opus", "oga", "flac", "aac", "wma", "amr", "mp4", "mkv", "mov", "avi", "webm", "wmv", "3gp", "m4v"])
                .add_filter("Tüm dosyalar", &["*"]);
            if let Some(y) = f.pick_file() {
                let _ = v.send_event(Olay::DosyaSecildi(y));
            }
        });
    }

    fn dosya_cevir(&mut self, yol: PathBuf) {
        if self.dosya.is_some() || !matches!(self.mik, Mik::Yok) {
            return self.soyle(json!({"t": "uyari", "mesaj": "Önce süren işi bitir."}));
        }
        let dur = Arc::new(AtomicBool::new(false));
        self.dosya = Some(dur.clone());
        let ad = |p: Option<&std::ffi::OsStr>| p.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        self.metni_yaz(String::new(), Some(String::new()), Some(ad(yol.file_stem())), Some(String::new()));
        self.durum(&format!("Çevriliyor: {}", ad(yol.file_name())), false);
        let v = self.vekil.clone();
        std::thread::spawn(move || {
            let bas = Instant::now();
            let cevir = |yol: &Path| {
                dosya::cevir(yol, &dur, |m, i| drop(v.send_event(Olay::DosyaAra(m.into(), i))))
            };
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cevir(&yol))).unwrap_or_else(|_| Err("Beklenmeyen bir hata oluştu.".into()));
            let _ = v.send_event(Olay::DosyaBitti(r, bas.elapsed().as_secs_f32()));
        });
    }

    fn dosya_bitti(&mut self, r: Result<dosya::Sonuc, String>, gecen: f32) {
        let durduruldu = self.dosya.take().is_some_and(|d| d.load(Ordering::Relaxed));
        match r {
            Err(e) => self.durum(&e, true),
            Ok(s) => {
                let bos = s.metin.trim().is_empty();
                self.metni_yaz(s.metin, Some(s.srt), None, None);
                if durduruldu {
                    self.durum("Durduruldu. O ana kadar çevrilen bölüm aşağıda.", false);
                } else if bos {
                    self.durum("Anlaşılır Türkçe konuşma bulunamadı.", true);
                } else {
                    let g = format!("{gecen:.1}").replace('.', ",");
                    self.durum(&format!("{} ses, {g} saniyede çevrildi", sure(s.sure)), false);
                }
            }
        }
    }

    fn kaydet(&self, v: &Value) {
        let (vekil, h) = (self.vekil.clone(), self.hwnd());
        let metin = v["metin"].as_str().unwrap_or("").to_string();
        let uzanti = if v["srt"] == true { "srt" } else { "txt" };
        let ad = format!("{}.{uzanti}", v["ad"].as_str().unwrap_or("metin"));
        std::thread::spawn(move || {
            let Some(yol) = iletisim(h).add_filter(if uzanti == "srt" { "SRT altyazı" } else { "Metin" }, &[uzanti]).set_file_name(ad).save_file() else { return };
            let _ = vekil.send_event(match std::fs::write(&yol, metin) {
                Ok(()) => Olay::Bildirim(format!("Kaydedildi: {}", yol.display()), false),
                Err(e) => Olay::Bildirim(format!("Kaydedilemedi: {e}"), true),
            });
        });
    }

    // --- Sayfadan gelenler ---
    fn sayfa(&mut self, s: &str) {
        let Ok(v) = serde_json::from_str::<Value>(s) else { return };
        match v["t"].as_str().unwrap_or("") {
            "hazir" => {
                self.ayarlari_soyle();
                self.metni_soyle(None);
                self.durumu_soyle();
                if std::mem::take(&mut self.kisayol_sec) {
                    self.soyle(json!({"t": "kisayol-sec"}));
                }
            }
            // Elle düzeltilen metin pencere kapanınca kaybolmasın.
            "duzelt" => {
                let y = v["metin"].as_str().unwrap_or("").to_string();
                if v["srt"] == true { self.metin.srt = y } else { self.metin.metin = y }
            }
            "kayit" => self.kayit_dugmesi(),
            "dosya" => self.dosya_sec(),
            "dur" => {
                if let Some(d) = &self.dosya {
                    d.store(true, Ordering::Relaxed);
                }
            }
            "kopyala" => {
                let oldu = kopyala(v["metin"].as_str().unwrap_or(""));
                self.soyle(json!({"t": "kopyalandi", "oldu": oldu}));
            }
            "kaydet" => self.kaydet(&v),
            // Yeni tuşlar dinlenirken eski kısayol araya girmesin.
            "kisayol-sec" => drop(self.balon.kisayol(None)),
            "kisayol-vazgec" => {
                self.kisayol_kur();
                self.ayarlari_soyle();
            }
            "kisayol" => {
                match Kisayol::oku(&v) {
                    Err(e) => {
                        self.kisayol_kur();
                        self.kisayol_hatasi = Some(e.into());
                    }
                    Ok(k) if self.balon.kisayol(Some(&k)) => {
                        self.kisayol = k;
                        self.kisayol_hatasi = ayar::sakla(&self.kisayol).err().map(|e| format!("Ayar saklanamadı: {e}"));
                    }
                    Ok(k) => {
                        self.kisayol_kur();
                        self.kisayol_hatasi = Some(format!("{} başka bir programda kullanılıyor.", k.yazi()));
                    }
                }
                self.ayarlari_soyle();
            }
            "baslangic" => {
                if let Err(e) = ayar::baslangic(v["acik"] == true) {
                    self.soyle(json!({"t": "uyari", "mesaj": format!("Ayar değiştirilemedi: {e}")}));
                }
                self.ayarlari_soyle();
            }
            _ => {}
        }
    }

    fn kisayol_kur(&mut self) {
        self.kisayol_hatasi = (!self.balon.kisayol(Some(&self.kisayol))).then(|| format!("{} başka bir programda kullanılıyor. Değiştir'e basıp yeni bir kısayol seç.", self.kisayol.yazi()));
    }

    fn olay(&mut self, o: Olay, hedef: &EventLoopWindowTarget<Olay>, akis: &mut ControlFlow) {
        match o {
            Olay::Balon(BalonOlay::Kisayol | BalonOlay::Dugme) => self.dikte_dugmesi(),
            Olay::Balon(BalonOlay::Esc) => self.dikte_kapat(None),
            Olay::Balon(BalonOlay::Goster) | Olay::PencereAc => self.pencere_ac(hedef),
            Olay::Sayfa(s) => self.sayfa(&s),
            Olay::Birakildi(y) => {
                if let Some(y) = y.into_iter().next() {
                    self.dosya_cevir(y);
                }
            }
            Olay::KisayolSec => {
                let yeni = self.pencere.is_none();
                self.pencere_ac(hedef);
                if yeni {
                    self.kisayol_sec = true;
                } else {
                    self.soyle(json!({"t": "kisayol-sec"}));
                }
            }
            Olay::Cik => *akis = ControlFlow::Exit,
            Olay::Dinle(no, o) if no == self.no => self.dinle_olayi(o),
            Olay::Yazici(no, o) if no == self.no => self.yazici_olayi(o),
            Olay::Dinle(..) | Olay::Yazici(..) => {}
            Olay::DosyaSecildi(y) => self.dosya_cevir(y),
            Olay::DosyaAra(m, i) => {
                self.metni_yaz(m, None, None, None);
                self.soyle(json!({"t": "ilerleme", "v": i}));
            }
            Olay::DosyaBitti(r, s) => self.dosya_bitti(r, s),
            Olay::Bildirim(m, h) => self.durum(&m, h),
        }
    }
}

fn kopyala(s: &str) -> bool {
    arboard::Clipboard::new().and_then(|mut p| p.set_text(s)).is_ok()
}

/// Ana pencereye bağlı dosya iletişim kutusu.
fn iletisim(h: Option<isize>) -> rfd::FileDialog {
    use wry::raw_window_handle::*;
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
    let f = rfd::FileDialog::new();
    match h {
        Some(h) => f.set_parent(&Sahip(h)),
        None => f,
    }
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

fn tepsi(vekil: &EventLoopProxy<Olay>) -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let m = |s| MenuItem::new(s, true, None);
    let (ac, tus, cik) = (m("SestenMetne'yi aç"), m("Kısayolu değiştir"), m("Çıkış"));
    let menu = Menu::with_items(&[&ac, &tus, &PredefinedMenuItem::separator(), &cik])?;
    let (v, tus, cik) = (Mutex::new(vekil.clone()), tus.id().clone(), cik.id().clone());
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        let _ = v.lock().unwrap().send_event(if e.id == cik { Olay::Cik } else if e.id == tus { Olay::KisayolSec } else { Olay::PencereAc });
    })));
    let v = Mutex::new(vekil.clone());
    TrayIconEvent::set_event_handler(Some(move |e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            let _ = v.lock().unwrap().send_event(Olay::PencereAc);
        }
    }));
    Ok(TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("SestenMetne")
        .with_icon(tray_icon::Icon::from_rgba(include_bytes!("../veri/simge32.rgba").to_vec(), 32, 32)?)
        .build()?)
}

fn main() {
    let gizli = std::env::args().any(|a| a == ayar::GIZLI);
    if zaten_acik() {
        return;
    }
    let dongu: EventLoop<Olay> = EventLoopBuilder::with_user_event().build();
    let vekil = dongu.create_proxy();
    let v = vekil.clone();
    let balon = match Balon::kur(Box::new(move |o| drop(v.send_event(Olay::Balon(o))))) {
        Ok(b) => b,
        Err(e) => return ileti(&format!("Program başlatılamadı: {e}")),
    };
    let _ = std::fs::create_dir_all(ayar::klasor());
    let mut p = Program {
        vekil: vekil.clone(),
        balon,
        kisayol: ayar::yukle(),
        kisayol_hatasi: None,
        pencere: None,
        ortam: WebContext::new(Some(ayar::klasor().join("ekran"))),
        mik: Mik::Yok,
        no: 0,
        dosya: None,
        metin: Metin::default(),
        son_durum: ("Hazır. Konuş ya da dosya seç.".into(), false),
        kisayol_sec: false,
    };
    p.kisayol_kur();
    let mut tepsi_simgesi = None;
    dongu.run(move |e, hedef, akis| {
        *akis = ControlFlow::Wait;
        match e {
            Event::NewEvents(tao::event::StartCause::Init) => {
                tepsi_simgesi = tepsi(&vekil).ok();
                // Tepsi simgesi yoksa pencere tek erişim yoludur.
                if !gizli || tepsi_simgesi.is_none() {
                    p.pencere_ac(hedef);
                } else if let Some(h) = &p.kisayol_hatasi {
                    p.balon.mesaj(HWND::default(), h);
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if tepsi_simgesi.is_none() {
                    *akis = ControlFlow::Exit;
                } else {
                    if let Mik::Pencere(_) = p.mik {
                        p.kayit_dugmesi(); // gizli pencerede mikrofon açık kalmasın
                    }
                    p.pencere = None; // ekran süreçleri (~100 MB) de kapanır
                    p.kisayol_kur(); // kısayol seçimi yarım kaldıysa
                }
            }
            Event::UserEvent(o) => p.olay(o, hedef, akis),
            _ => {}
        }
    });
}
