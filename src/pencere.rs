//! Ana pencere. Yalnızca gösterir ve olay bırakır; kararları main.rs verir.
//!
//! Windows, bir denetime yazı yazılırken bile pencere işlevini çağırır. Bu yüzden durum
//! Cell/RefCell'de tutulur ve Windows çağrısı yapılırken ödünçte bırakılmaz.
use crate::arayuz::{self, soz, sozf, sira};
use crate::ayar::Kisayol;
use crate::balon::son_kismi;
use crate::diller::Dil;
use crate::gorunum::{SS_CENTER, SS_CENTERIMAGE, SS_NOPREFIX, Tur, etkin, oku, simge, tamponlu, yaz, yuvarlak};
use crate::olay::{Olay, gonder};
use std::cell::{Cell, RefCell};
use std::os::windows::ffi::OsStringExt;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const KAYIT: i32 = 101;
const DOSYA: i32 = 102;
const DIL: i32 = 103;
const DURUM: i32 = 104;
const G_METIN: i32 = 105;
const G_SRT: i32 = 106;
const KOPYALA: i32 = 107;
const KAYDET: i32 = 108;
const ALAN: i32 = 109;
const GECICI: i32 = 110;
const ACIKLAMA: i32 = 111;
const TUS: i32 = 112;
const DEGISTIR: i32 = 113;
const BASLANGIC: i32 = 114;
const HATA: i32 = 115;
/// Tepsiden gelen "arayüz dili" isteği; denetimi yoktur.
const ARAYUZ: i32 = 116;

// Menü kimlikleri
const DIL_EKLE: usize = 999;
const ARAYUZ_BAS: usize = 1000;
const ARAYUZ_EKLE: usize = 9001;
const ARAYUZ_KLASOR: usize = 9002;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Hal {
    #[default]
    Bos,
    Kayit,
    Bitiyor,
    Dosya,
}

#[derive(Default)]
struct Durum {
    hal: Cell<Hal>,
    hata: Cell<bool>,
    seviye: Cell<f32>,
    /// Bilinmiyorsa eksi.
    ilerleme: Cell<f32>,
    adim: Cell<i32>,
    baslangic: Cell<bool>,
    /// Kısayol seçiliyor.
    secim: Cell<bool>,
    srt_gorunur: Cell<bool>,
    /// Kutuya program yazıyor; kullanıcı düzeltmesi sayılmaz.
    yaziyor: Cell<bool>,
    metin: RefCell<String>,
    srt: RefCell<String>,
    dil: Cell<Option<&'static Dil>>,
}

thread_local!(static D: Durum = Durum::default());

#[derive(Clone, Copy)]
pub struct Pencere(pub HWND);

fn d(h: HWND, kim: i32) -> HWND {
    unsafe { GetDlgItem(Some(h), kim).unwrap_or_default() }
}

impl Pencere {
    pub fn kur() -> windows::core::Result<Self> {
        unsafe {
            let m: HINSTANCE = GetModuleHandleW(None)?.into();
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(islem),
                hInstance: m,
                lpszClassName: w!("SestenMetnePencere"),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hIcon: simge(32),
                hIconSm: simge(16),
                ..Default::default()
            });
            let g = etkin(Some(GetDpiForSystem()));
            let h = CreateWindowExW(WS_EX_CONTROLPARENT, w!("SestenMetnePencere"), w!("SestenMetne"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, g.o(780), g.o(720), None, None, Some(m), None)?;
            let dugme = BS_OWNERDRAW as u32 | WS_TABSTOP.0;
            let ortada = SS_CENTER | SS_CENTERIMAGE | SS_NOPREFIX;
            let alan = (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | ES_NOHIDESEL) as u32 | WS_VSCROLL.0 | WS_TABSTOP.0;
            let hepsi: [(i32, PCWSTR, u32); 15] = [
                (KAYIT, w!("BUTTON"), dugme),
                (DOSYA, w!("BUTTON"), dugme),
                (DIL, w!("BUTTON"), dugme),
                (DURUM, w!("STATIC"), SS_NOPREFIX),
                (G_METIN, w!("BUTTON"), dugme),
                (G_SRT, w!("BUTTON"), dugme),
                (KOPYALA, w!("BUTTON"), dugme),
                (KAYDET, w!("BUTTON"), dugme),
                (ALAN, w!("EDIT"), alan),
                (GECICI, w!("STATIC"), SS_NOPREFIX),
                (ACIKLAMA, w!("STATIC"), SS_CENTERIMAGE | SS_NOPREFIX),
                (TUS, w!("STATIC"), ortada),
                (DEGISTIR, w!("BUTTON"), dugme),
                (BASLANGIC, w!("BUTTON"), dugme),
                (HATA, w!("STATIC"), SS_NOPREFIX),
            ];
            for (kim, sinif, bicim) in hepsi {
                CreateWindowExW(WINDOW_EX_STYLE(0), sinif, None, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(bicim), 0, 0, 0, 0, Some(h), Some(HMENU(kim as isize as _)), Some(m), None)?;
            }
            // Varsayılan sınır 32 bin harftir; uzun kayıtlara yetmez.
            SendMessageW(d(h, ALAN), EM_SETLIMITTEXT, Some(WPARAM(0)), None);
            DragAcceptFiles(h, true);
            for kim in KAYIT..=HATA {
                DragAcceptFiles(d(h, kim), true); // main.rs hepsini pencereye yönlendirir
            }
            let p = Pencere(h);
            p.metinleri_yaz(crate::diller::turkce());
            p.temayi_uygula();
            Ok(p)
        }
    }

    pub fn temayi_uygula(&self) {
        unsafe {
            let g = etkin(Some(GetDpiForWindow(self.0)));
            for kim in KAYIT..=HATA {
                let f = match kim {
                    ALAN => g.buyuk,
                    GECICI => g.egik,
                    TUS => g.kalin,
                    _ => g.yazi,
                };
                SendMessageW(d(self.0, kim), WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(1)));
            }
            yerlestir(self.0);
            g.uygula(self.0, &[d(self.0, ALAN)]);
        }
    }

    /// Bütün sabit metinleri etkin arayüz dilinde yazar.
    pub fn metinleri_yaz(&self, dil: &'static Dil) {
        for (kim, s) in [(DOSYA, soz("dosya_sec")), (G_METIN, soz("metin")), (G_SRT, soz("srt_altyazi")), (KOPYALA, soz("kopyala")), (KAYDET, soz("kaydet")), (ACIKLAMA, soz("her_programda")), (DEGISTIR, soz("degistir")), (BASLANGIC, soz("windows_ile_baslat"))] {
            yaz(d(self.0, kim), s);
        }
        self.dil(dil);
        self.kilitle();
        yerlestir(self.0);
        self.cizim_yenile();
    }

    pub fn arayuz_menusu(&self) {
        let _ = unsafe { PostMessageW(Some(self.0), WM_COMMAND, WPARAM(ARAYUZ as usize), LPARAM(0)) };
    }

    pub fn ac(&self) {
        unsafe {
            let _ = ShowWindow(self.0, if IsIconic(self.0).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(self.0);
        }
    }

    pub fn gizle(&self) {
        unsafe {
            let _ = ShowWindow(self.0, SW_HIDE);
        }
    }

    pub fn durum(&self, hal: Hal, mesaj: &str, hata: bool) {
        D.with(|x| {
            if hal == Hal::Dosya && x.hal.get() != Hal::Dosya {
                x.ilerleme.set(-1.0);
                unsafe { SetTimer(Some(self.0), 1, 30, None) };
            }
            x.hal.set(hal);
            x.hata.set(hata);
        });
        yaz(d(self.0, DURUM), mesaj);
        self.kilitle();
    }

    /// Yalnızca iletiyi değiştirir; süren iş aynı kalır.
    pub fn uyar(&self, mesaj: &str) {
        self.durum(D.with(|x| x.hal.get()), mesaj, true);
    }

    /// `srt` verilmezse eskisi kalır. Metin görünümüne geçer.
    pub fn metin(&self, metin: &str, srt: Option<&str>) {
        D.with(|x| {
            *x.metin.borrow_mut() = metin.into();
            if let Some(s) = srt {
                *x.srt.borrow_mut() = s.into();
            }
        });
        self.goster(false);
    }

    pub fn gecici(&self, s: &str) {
        yaz(d(self.0, GECICI), &son_kismi(s, 160));
    }

    /// Görünen metin ve SRT olup olmadığı.
    pub fn gorunen(&self) -> (String, bool) {
        D.with(|x| if x.srt_gorunur.get() { (x.srt.borrow().clone(), true) } else { (x.metin.borrow().clone(), false) })
    }

    fn goster(&self, srt: bool) {
        D.with(|x| x.srt_gorunur.set(srt));
        let yeni = self.gorunen().0.replace('\n', "\r\n");
        let alan = d(self.0, ALAN);
        let eski = oku(alan);
        if yeni != eski {
            D.with(|x| x.yaziyor.set(true));
            unsafe {
                // Canlı metin uzadıkça yalnızca yeni bölüm eklenir; baştan yazmak titretir.
                if let Some(ek) = yeni.strip_prefix(eski.as_str()).filter(|_| !eski.is_empty()) {
                    SendMessageW(alan, EM_SETSEL, Some(WPARAM(eski.encode_utf16().count())), Some(LPARAM(-1)));
                    SendMessageW(alan, EM_REPLACESEL, Some(WPARAM(0)), Some(LPARAM(HSTRING::from(ek).as_ptr() as isize)));
                } else {
                    let _ = SetWindowTextW(alan, &HSTRING::from(yeni.as_str()));
                }
                if D.with(|x| x.hal.get()) != Hal::Bos {
                    let n = yeni.encode_utf16().count();
                    SendMessageW(alan, EM_SETSEL, Some(WPARAM(n)), Some(LPARAM(n as isize)));
                    SendMessageW(alan, EM_SCROLLCARET, None, None);
                }
            }
            D.with(|x| x.yaziyor.set(false));
        }
        self.kilitle();
    }

    pub fn seviye(&self, s: f32) {
        D.with(|x| x.seviye.set((s * 7.0).sqrt().min(1.0)));
        self.cizim_yenile();
    }

    pub fn ilerleme(&self, i: Option<f32>) {
        D.with(|x| x.ilerleme.set(i.unwrap_or(-1.0)));
        self.cizim_yenile();
    }

    pub fn dil(&self, dil: &'static Dil) {
        D.with(|x| x.dil.set(Some(dil)));
        yaz(d(self.0, DIL), &sozf("dil_dugmesi", &[&dil.ad()]));
    }

    pub fn ayarlar(&self, k: &Kisayol, hata: Option<&str>, baslangic: bool) {
        D.with(|x| {
            x.baslangic.set(baslangic);
            x.secim.set(false);
        });
        yaz(d(self.0, TUS), &k.yazi());
        yaz(d(self.0, DEGISTIR), soz("degistir"));
        yaz(d(self.0, HATA), hata.unwrap_or(""));
        yerlestir(self.0);
        self.cizim_yenile();
        unsafe {
            let _ = InvalidateRect(Some(d(self.0, BASLANGIC)), None, false);
            if GetFocus() == self.0 {
                let _ = SetFocus(Some(d(self.0, DEGISTIR))); // kısayol seçimi bitti
            }
        }
    }

    pub fn kisayol_sec(&self) {
        D.with(|x| x.secim.set(true));
        yaz(d(self.0, TUS), soz("yeni_tuslar"));
        yaz(d(self.0, DEGISTIR), soz("vazgec"));
        yaz(d(self.0, HATA), "");
        let _ = unsafe { SetFocus(Some(self.0)) };
    }

    pub fn kopyalandi(&self, oldu: bool) {
        yaz(d(self.0, KOPYALA), if oldu { soz("kopyalandi") } else { soz("kopyalanamadi") });
        unsafe { SetTimer(Some(self.0), 2, 1500, None) };
    }

    fn cizim_yenile(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.0), None, false);
        }
    }

    fn kilitle(&self) {
        let (hal, dolu) = D.with(|x| (x.hal.get(), !x.metin.borrow().trim().is_empty() || !x.srt.borrow().trim().is_empty()));
        let bos = hal == Hal::Bos;
        unsafe {
            let ac = |kim, a: bool| {
                let h = d(self.0, kim);
                // Odaktaki düğme kapanınca klavye boşta kalmasın.
                if !a && GetFocus() == h {
                    let _ = SetFocus(Some(d(self.0, ALAN)));
                }
                let _ = EnableWindow(h, a);
            };
            yaz(d(self.0, KAYIT), match hal { Hal::Bos => soz("kaydi_baslat"), Hal::Dosya => soz("durdur"), _ => soz("kaydi_bitir") });
            ac(KAYIT, hal != Hal::Bitiyor);
            ac(DOSYA, bos);
            for kim in [G_METIN, G_SRT, KOPYALA, KAYDET] {
                ac(kim, bos && dolu);
                let _ = InvalidateRect(Some(d(self.0, kim)), None, false);
            }
            for kim in [KAYIT, DURUM] {
                let _ = InvalidateRect(Some(d(self.0, kim)), None, true);
            }
            SendMessageW(d(self.0, ALAN), EM_SETREADONLY, Some(WPARAM(!bos as usize)), None);
        }
        self.cizim_yenile();
    }
}

/// Kısayol seçilirken Tab gibi tuşlar pencerede gezinmesin.
pub fn kisayol_seciliyor() -> bool {
    D.with(|x| x.secim.get())
}

/// Metin kutusunda Esc ve Tab. Windows'un çok satırlı kutusu Esc'te pencereyi kapatmaya
/// kalkar, Tab'ı da yalnızca gerçek iletişim kutularında işler.
pub fn alan_tusu(pencere: HWND, m: &MSG) -> bool {
    if m.message != WM_KEYDOWN || m.hwnd != d(pencere, ALAN) {
        return false;
    }
    unsafe {
        match VIRTUAL_KEY(m.wParam.0 as u16) {
            VK_ESCAPE => true,
            VK_TAB if GetKeyState(VK_CONTROL.0 as i32) >= 0 => {
                let geri = GetKeyState(VK_SHIFT.0 as i32) < 0;
                if let Ok(h) = GetNextDlgTabItem(pencere, Some(m.hwnd), geri) {
                    let _ = SetFocus(Some(h));
                }
                true
            }
            _ => false,
        }
    }
}

struct Yer {
    ilerleme: RECT,
    seviye: RECT,
    alan: RECT,
    tus: RECT,
    cizgi: i32,
    degistir: i32,
    baslangic: RECT,
    hata: i32,
}

fn yerler(h: HWND) -> Yer {
    let g = etkin(None);
    let o = |x| g.o(x);
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(h, &mut r);
    }
    let (sol, sag, alt) = (o(24), r.right - o(24), r.bottom);
    // Uzun hata iki satıra, sığmayan kutu ikinci sıraya iner.
    let hata = match oku(d(h, HATA)) {
        s if s.is_empty() => 0,
        s if olc(h, &s, g.yazi) < sag - sol => o(26),
        _ => o(46),
    };
    let kutu = olc(h, soz("windows_ile_baslat"), g.yazi) + o(42);
    let degistir = olc(h, soz("degistir"), g.yazi).max(olc(h, soz("vazgec"), g.yazi)) + o(34);
    let tus = olc(h, &oku(d(h, TUS)), g.kalin) + o(24);
    let tus_sol = sol + olc(h, soz("her_programda"), g.yazi) + o(10);
    let iki_sira = tus_sol + tus + o(10) + degistir + o(10) + kutu > sag;
    let ayar = alt - hata - o(52) - if iki_sira { o(38) } else { 0 };
    let baslangic = if iki_sira { RECT { left: sol - o(6), top: ayar + o(38), right: sol - o(6) + kutu, bottom: ayar + o(70) } } else { RECT { left: sag - kutu, top: ayar, right: sag, bottom: ayar + o(32) } };
    Yer {
        degistir,
        baslangic,
        hata,
        ilerleme: RECT { left: sol, top: o(122), right: sag, bottom: o(128) },
        seviye: RECT { left: sag - o(110), top: o(87), right: sag, bottom: o(95) },
        alan: RECT { left: sol, top: o(190), right: sag, bottom: ayar - o(62) },
        tus: RECT { left: tus_sol, top: ayar, right: tus_sol + tus, bottom: ayar + o(32) },
        cizgi: ayar - o(12),
    }
}

fn olc(h: HWND, s: &str, f: HFONT) -> i32 {
    unsafe {
        let dc = GetDC(Some(h));
        let eski = SelectObject(dc, f.into());
        let mut b = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &s.encode_utf16().collect::<Vec<_>>(), &mut b);
        SelectObject(dc, eski);
        ReleaseDC(Some(h), dc);
        b.cx
    }
}

fn yerlestir(h: HWND) {
    let g = etkin(None);
    let o = |x| g.o(x);
    let y = yerler(h);
    let (sol, sag) = (y.alan.left, y.alan.right);
    let uc = (sag - sol - o(20)) / 3;
    let koy = |kim, x: i32, ust: i32, en: i32, boy: i32| unsafe {
        let _ = SetWindowPos(d(h, kim), None, x, ust, en.max(0), boy.max(0), SWP_NOZORDER | SWP_NOACTIVATE);
    };
    koy(KAYIT, sol, o(20), uc, o(48));
    koy(DOSYA, sol + uc + o(10), o(20), uc, o(48));
    koy(DIL, sol + 2 * (uc + o(10)), o(20), uc, o(48));
    koy(DURUM, sol, o(79), y.seviye.left - sol - o(14), o(42));
    let en = |k: &[&str]| k.iter().map(|k| olc(h, soz(k), g.yazi)).max().unwrap_or(0) + o(38);
    let (m, s, ky, kd) = (en(&["metin"]), en(&["srt_altyazi"]), en(&["kopyala", "kopyalandi", "kopyalanamadi"]), en(&["kaydet"]));
    koy(G_METIN, sol, o(138), m, o(40));
    koy(G_SRT, sol + m + o(10), o(138), s, o(40));
    koy(KAYDET, sag - kd, o(138), kd, o(40));
    koy(KOPYALA, sag - kd - o(10) - ky, o(138), ky, o(40));
    koy(ALAN, sol + o(14), y.alan.top + o(10), sag - sol - o(18), y.alan.bottom - y.alan.top - o(20));
    koy(GECICI, sol, y.alan.bottom + o(4), sag - sol, o(42));
    koy(ACIKLAMA, sol, y.tus.top, y.tus.left - sol - o(4), o(32));
    koy(TUS, y.tus.left + o(3), y.tus.top + o(3), y.tus.right - y.tus.left - o(6), o(26));
    koy(DEGISTIR, y.tus.right + o(10), y.tus.top, y.degistir, o(32));
    let b = y.baslangic;
    koy(BASLANGIC, b.left, b.top, b.right - b.left, o(32));
    koy(HATA, sol, b.bottom + o(8), sag - sol, (y.hata - o(4)).max(0));
    unsafe {
        let _ = InvalidateRect(Some(h), None, false);
    }
}

fn ciz(h: HWND) {
    let g = etkin(None);
    let y = yerler(h);
    tamponlu(h, g.zemin, |dc, _| {
        let bar = |r: RECT, bas: f32, son: f32| {
            let yari = (r.bottom - r.top) / 2;
            yuvarlak(dc, r, yari, Some(g.r.cizgi), None);
            let en = (r.right - r.left) as f32;
            let (l, s) = (r.left + (en * bas) as i32, r.left + (en * son) as i32);
            if s - l > yari * 2 {
                yuvarlak(dc, RECT { left: l, right: s, ..r }, yari, Some(g.r.vurgu), None);
            }
        };
        D.with(|x| match x.hal.get() {
            Hal::Kayit => bar(y.seviye, 0.0, x.seviye.get()),
            Hal::Dosya if x.ilerleme.get() >= 0.0 => bar(y.ilerleme, 0.0, x.ilerleme.get()),
            Hal::Dosya => {
                let t = (x.adim.get() % 130) as f32 / 100.0;
                bar(y.ilerleme, (t - 0.3).max(0.0), t.min(1.0));
            }
            _ => {}
        });
        yuvarlak(dc, y.alan, g.o(8), Some(g.r.yuzey), Some((g.r.cizgi, 1.0)));
        yuvarlak(dc, y.tus, g.o(6), Some(g.r.yuzey), Some((if kisayol_seciliyor() { g.r.vurgu } else { g.r.cizgi }, 1.0)));
        unsafe {
            let f = CreateSolidBrush(g.r.cizgi);
            FillRect(dc, &RECT { left: y.alan.left, right: y.alan.right, top: y.cizgi, bottom: y.cizgi + 1 }, f);
            let _ = DeleteObject(f.into());
        }
    });
}

/// Dil düğmesinin menüsü; `yalniz_arayuz` ise yalnızca arayüz dilleri.
fn dil_menusu(h: HWND, yalniz_arayuz: bool) {
    unsafe {
        let (Ok(m), Ok(a)) = (CreatePopupMenu(), CreatePopupMenu()) else { return };
        let ekle = |m: HMENU, kim: usize, s: &str, isaretli: bool, kapali: bool| {
            let b = MF_STRING | if isaretli { MF_CHECKED } else { MF_UNCHECKED } | if kapali { MF_GRAYED } else { MF_ENABLED };
            let _ = AppendMenuW(m, b, kim, &HSTRING::from(s.replace('&', "&&")));
        };
        let ayrac = |m: HMENU| drop(AppendMenuW(m, MF_SEPARATOR, 0, None));

        let arayuzler = arayuz::listele();
        for (i, s) in arayuzler.iter().enumerate().take(ARAYUZ_EKLE - ARAYUZ_BAS) {
            match &s.ad {
                Ok(ad) => ekle(a, ARAYUZ_BAS + i, ad, arayuz::etkin_mi(&s.kim), false),
                Err(satir) => ekle(a, ARAYUZ_BAS + i, &sozf("hatali_dosya", &[&format!("{}.json", s.kim), satir]), false, true),
            }
        }
        ayrac(a);
        ekle(a, ARAYUZ_EKLE, soz("menu_arayuz_ekle"), false, false);
        ekle(a, ARAYUZ_KLASOR, soz("menu_arayuz_klasor"), false, false);

        let etkin_dil = D.with(|x| x.dil.get()).map(|d| d.kod);
        for (i, dil) in sira().iter().enumerate().filter(|(_, d)| d.kurulu()) {
            ekle(m, i + 1, dil.ad(), Some(dil.kod) == etkin_dil, false);
        }
        ayrac(m);
        ekle(m, DIL_EKLE, soz("menu_dil_ekle"), false, false);
        ayrac(m);
        let _ = AppendMenuW(m, MF_POPUP, a.0 as usize, &HSTRING::from(soz("menu_arayuz")));

        let mut r = RECT::default();
        let _ = GetWindowRect(d(h, DIL), &mut r);
        let s = TrackPopupMenu(if yalniz_arayuz { a } else { m }, TPM_RETURNCMD | TPM_RIGHTALIGN, r.right, r.bottom + 4, None, h, None).0 as usize;
        let _ = DestroyMenu(m); // alt menüsüyle birlikte
        match s {
            0 => {}
            DIL_EKLE => gonder(Olay::DilPenceresi),
            ARAYUZ_EKLE => gonder(Olay::ArayuzEkle),
            ARAYUZ_KLASOR => gonder(Olay::ArayuzKlasor),
            i if i >= ARAYUZ_BAS => gonder(Olay::ArayuzSec(arayuzler[i - ARAYUZ_BAS].kim.clone())),
            i => gonder(Olay::DilSec(sira()[i - 1])),
        }
    }
}

fn tus_adi(vk: u32, l: LPARAM) -> String {
    match vk {
        0x20 => soz("bosluk").into(),
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).into(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => unsafe {
            let mut a = [0u16; 32];
            let n = GetKeyNameTextW(l.0 as i32, &mut a) as usize;
            String::from_utf16_lossy(&a[..n])
        },
    }
}

fn kisayol_tusu(w: WPARAM, l: LPARAM) {
    let vk = w.0 as u32;
    let basili = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    match VIRTUAL_KEY(vk as u16) {
        VK_CONTROL | VK_SHIFT | VK_MENU | VK_LWIN | VK_RWIN => {}
        VK_ESCAPE => gonder(Olay::KisayolVazgec),
        _ => gonder(Olay::Kisayol(Kisayol { ctrl: basili(VK_CONTROL), alt: basili(VK_MENU), shift: basili(VK_SHIFT), win: basili(VK_LWIN) || basili(VK_RWIN), tus: vk, ad: tus_adi(vk, l) })),
    }
}

fn komut(h: HWND, kim: i32, bildirim: u32) {
    let p = Pencere(h);
    if kim == ALAN {
        if bildirim == EN_CHANGE && !D.with(|x| x.yaziyor.get()) {
            let s = oku(d(h, ALAN)).replace("\r\n", "\n");
            D.with(|x| *if x.srt_gorunur.get() { &x.srt } else { &x.metin }.borrow_mut() = s);
            p.kilitle();
        }
        return;
    }
    if kim == IDOK.0 {
        // Enter: odaktaki düğmeye basılmış say.
        unsafe {
            let f = GetFocus();
            if (KAYIT..=HATA).contains(&GetDlgCtrlID(f)) {
                let _ = PostMessageW(Some(f), BM_CLICK, WPARAM(0), LPARAM(0));
            }
        }
        return;
    }
    // Hızlı ikinci tıklama ayrı bildirimle gelir.
    if bildirim != BN_CLICKED && bildirim != BN_DOUBLECLICKED {
        return;
    }
    match kim {
        KAYIT => gonder(Olay::KayitDugmesi),
        DOSYA => gonder(Olay::DosyaSec),
        DIL => dil_menusu(h, false),
        ARAYUZ => dil_menusu(h, true),
        G_METIN => p.goster(false),
        G_SRT => p.goster(true),
        KOPYALA => gonder(Olay::Kopyala),
        KAYDET => gonder(Olay::Kaydet),
        DEGISTIR => gonder(if kisayol_seciliyor() { Olay::KisayolVazgec } else { Olay::KisayolSec }),
        BASLANGIC => gonder(Olay::Baslangic),
        _ => {}
    }
}

extern "system" fn islem(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let g = etkin(None);
    unsafe {
        match m {
            WM_COMMAND => komut(h, (w.0 & 0xFFFF) as i32, (w.0 >> 16 & 0xFFFF) as u32),
            WM_DRAWITEM => {
                let c = &*(l.0 as *const DRAWITEMSTRUCT);
                let tur = D.with(|x| match c.CtlID as i32 {
                    KAYIT if x.hal.get() == Hal::Bos => Tur::Ana,
                    KAYIT => Tur::Dur,
                    DIL => Tur::Menu,
                    G_METIN if !x.srt_gorunur.get() => Tur::Secili,
                    G_SRT if x.srt_gorunur.get() => Tur::Secili,
                    BASLANGIC => Tur::Kutu(x.baslangic.get()),
                    _ => Tur::Duz,
                });
                g.dugme(c, tur);
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
                let dc = HDC(w.0 as _);
                let kim = GetDlgCtrlID(HWND(l.0 as _));
                let (yazi, zemin, firca) = match kim {
                    ALAN | TUS => (g.r.yazi, g.r.yuzey, g.yuzey),
                    HATA => (g.r.kirmizi, g.r.zemin, g.zemin),
                    DURUM if D.with(|x| x.hata.get()) => (g.r.kirmizi, g.r.zemin, g.zemin),
                    DURUM | GECICI => (g.r.soluk, g.r.zemin, g.zemin),
                    _ => (g.r.yazi, g.r.zemin, g.zemin),
                };
                SetTextColor(dc, yazi);
                SetBkColor(dc, zemin);
                return LRESULT(firca.0 as isize);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => ciz(h),
            WM_SIZE => yerlestir(h),
            WM_GETMINMAXINFO => {
                let b = &mut *(l.0 as *mut MINMAXINFO);
                b.ptMinTrackSize = POINT { x: g.o(740), y: g.o(520) };
            }
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                gonder(Olay::TemaDegisti);
            }
            WM_SETTINGCHANGE => {
                if l.0 != 0 && PCWSTR(l.0 as _).to_string().is_ok_and(|s| s == "ImmersiveColorSet") {
                    gonder(Olay::TemaDegisti);
                }
            }
            WM_TIMER if w.0 == 1 => {
                D.with(|x| x.adim.set(x.adim.get() + 1));
                if D.with(|x| x.hal.get()) != Hal::Dosya {
                    let _ = KillTimer(Some(h), 1);
                } else if D.with(|x| x.ilerleme.get()) < 0.0 {
                    let _ = InvalidateRect(Some(h), Some(&yerler(h).ilerleme), false);
                }
            }
            WM_TIMER => {
                let _ = KillTimer(Some(h), w.0);
                yaz(d(h, KOPYALA), soz("kopyala"));
            }
            WM_KEYDOWN | WM_SYSKEYDOWN if kisayol_seciliyor() => kisayol_tusu(w, l),
            WM_KILLFOCUS if kisayol_seciliyor() && HWND(w.0 as _) != d(h, DEGISTIR) => gonder(Olay::KisayolVazgec),
            WM_SETFOCUS if !kisayol_seciliyor() => {
                let _ = SetFocus(Some(d(h, ALAN)));
            }
            WM_DROPFILES => {
                let k = HDROP(w.0 as _);
                let mut t = vec![0u16; DragQueryFileW(k, 0, None) as usize + 1];
                let n = DragQueryFileW(k, 0, Some(&mut t)) as usize;
                DragFinish(k);
                if n > 0 {
                    gonder(Olay::Dosya(std::ffi::OsString::from_wide(&t[..n]).into()));
                }
            }
            WM_CLOSE => {
                gonder(Olay::PencereKapandi);
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}
