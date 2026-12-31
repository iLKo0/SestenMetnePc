//! Renkler, yazı tipleri ve düğme çizimi. Ana pencere ile dil penceresi ortak kullanır.
use std::cell::RefCell;
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use std::result::Result::Ok; // GDI+ da Ok adında bir sabit getiriyor
use windows::Win32::Graphics::GdiPlus::{Ok as TAMAM, *};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCSTR, PCWSTR, w};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

pub const fn renk(k: u32) -> COLORREF {
    COLORREF(k >> 16 | k & 0xFF00 | (k & 0xFF) << 16)
}

pub struct Renkler {
    pub zemin: COLORREF,
    pub yuzey: COLORREF,
    pub yazi: COLORREF,
    pub soluk: COLORREF,
    pub cizgi: COLORREF,
    pub vurgu: COLORREF,
    pub vurgu_yazi: COLORREF,
    pub kirmizi: COLORREF,
}

// Android sürümüyle aynı renkler.
const ACIK: Renkler = Renkler { zemin: renk(0xF4F6F5), yuzey: renk(0xFFFFFF), yazi: renk(0x1B2420), soluk: renk(0x5A6660), cizgi: renk(0xD3DAD6), vurgu: renk(0x0B6B4F), vurgu_yazi: renk(0xFFFFFF), kirmizi: renk(0xB3261E) };
const KOYU: Renkler = Renkler { zemin: renk(0x151917), yuzey: renk(0x1E2421), yazi: renk(0xE6ECE9), soluk: renk(0x9AA8A1), cizgi: renk(0x37413C), vurgu: renk(0x5FD0A5), vurgu_yazi: renk(0x0D1A15), kirmizi: renk(0xFF8A80) };

// Yazı denetimi biçimleri; windows kütüphanesinde yok.
pub const SS_CENTER: u32 = 1;
pub const SS_NOPREFIX: u32 = 0x80;
pub const SS_CENTERIMAGE: u32 = 0x200;

#[derive(Clone, Copy, PartialEq)]
pub enum Tur {
    Duz,
    Ana,
    Dur,
    Secili,
    /// İşaret kutusu.
    Kutu(bool),
    /// Sağında ok olan, menü açan düğme.
    Menu,
}

pub struct Gorunum {
    pub koyu: bool,
    pub r: &'static Renkler,
    pub zemin: HBRUSH,
    pub yuzey: HBRUSH,
    pub yazi: HFONT,
    pub kalin: HFONT,
    pub buyuk: HFONT,
    pub egik: HFONT,
    olcek: f32,
}

impl Drop for Gorunum {
    fn drop(&mut self) {
        unsafe {
            for n in [self.zemin.into(), self.yuzey.into(), self.yazi.into(), self.kalin.into(), self.buyuk.into(), self.egik.into()] {
                let n: HGDIOBJ = n;
                let _ = DeleteObject(n);
            }
        }
    }
}

fn sistem_koyu() -> bool {
    // Yalnızca geliştirme derlemesinde: iki temayı da görebilmek için.
    #[cfg(debug_assertions)]
    if let Ok(t) = std::env::var("SESTENMETNE_TEMA") {
        return t == "koyu";
    }
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
        .is_ok_and(|v| v == 0)
}

impl Gorunum {
    pub fn kur(dpi: u32) -> Rc<Self> {
        let koyu = sistem_koyu();
        let r = if koyu { &KOYU } else { &ACIK };
        let olcek = dpi as f32 / 96.0;
        #[cfg(debug_assertions)]
        let olcek = std::env::var("SESTENMETNE_OLCEK").ok().and_then(|o| o.parse().ok()).unwrap_or(olcek);
        let yazi = |boy: f32, kalin: i32, egik: u32| unsafe {
            CreateFontW(-(boy * olcek).round() as i32, 0, 0, 0, kalin, egik, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"))
        };
        unsafe {
            Rc::new(Gorunum { koyu, r, zemin: CreateSolidBrush(r.zemin), yuzey: CreateSolidBrush(r.yuzey), yazi: yazi(15.0, 400, 0), kalin: yazi(15.0, 600, 0), buyuk: yazi(16.0, 400, 0), egik: yazi(15.0, 400, 1), olcek })
        }
    }

    pub fn o(&self, x: i32) -> i32 {
        (x as f32 * self.olcek).round() as i32
    }

    /// Başlık çubuğunu ve denetimlerin kaydırma çubuklarını temaya uydurur.
    pub fn uygula(&self, pencere: HWND, denetimler: &[HWND]) {
        unsafe {
            let k = BOOL::from(self.koyu);
            let _ = DwmSetWindowAttribute(pencere, DWMWA_USE_IMMERSIVE_DARK_MODE, &k as *const _ as _, 4);
            for d in denetimler {
                let _ = SetWindowTheme(*d, if self.koyu { w!("DarkMode_Explorer") } else { w!("Explorer") }, PCWSTR::null());
            }
            let _ = RedrawWindow(Some(pencere), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
        }
    }

    /// WM_DRAWITEM: düğmeyi çizer.
    pub fn dugme(&self, d: &DRAWITEMSTRUCT, tur: Tur) {
        let r = self.r;
        let (basili, kapali) = (d.itemState.0 & ODS_SELECTED.0 != 0, d.itemState.0 & ODS_DISABLED.0 != 0);
        let odakli = d.itemState.0 & ODS_FOCUS.0 != 0 && d.itemState.0 & ODS_NOFOCUSRECT.0 == 0;
        let (mut dolgu, mut yazi, mut cizgi) = match tur {
            Tur::Ana => (r.vurgu, r.vurgu_yazi, r.vurgu),
            Tur::Dur => (r.kirmizi, r.vurgu_yazi, r.kirmizi),
            Tur::Secili => (r.yuzey, r.vurgu, r.vurgu),
            Tur::Duz | Tur::Menu => (r.yuzey, r.yazi, r.cizgi),
            Tur::Kutu(_) => (r.zemin, r.yazi, r.zemin),
        };
        if basili {
            dolgu = karistir(dolgu, r.yazi, 0.12);
        }
        if kapali {
            (dolgu, yazi, cizgi) = (karistir(dolgu, r.zemin, 0.55), karistir(yazi, r.zemin, 0.55), karistir(cizgi, r.zemin, 0.55));
        }
        if odakli {
            cizgi = r.yazi;
        }
        unsafe {
            FillRect(d.hDC, &d.rcItem, self.zemin);
            let mut k = d.rcItem;
            let kalinlik = if tur == Tur::Secili || odakli { 2.0 } else { 1.0 } * self.olcek;
            if !matches!(tur, Tur::Kutu(_)) || odakli {
                yuvarlak(d.hDC, k, self.o(8), Some(dolgu), Some((cizgi, kalinlik)));
            }
            let mut bicim = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
            match tur {
                Tur::Kutu(acik) => {
                    let (b, y) = (self.o(18), (k.top + k.bottom) / 2);
                    let kutu = RECT { left: k.left + self.o(6), top: y - b / 2, right: k.left + self.o(6) + b, bottom: y - b / 2 + b };
                    yuvarlak(d.hDC, kutu, self.o(4), Some(if acik { r.vurgu } else { r.yuzey }), Some((if acik { r.vurgu } else { r.soluk }, self.olcek)));
                    if acik {
                        self.cizgiler(d.hDC, r.vurgu_yazi, 2, &[(kutu.left + b * 5 / 18, y), (kutu.left + b * 8 / 18, y + b * 3 / 18), (kutu.left + b * 13 / 18, y - b * 3 / 18)]);
                    }
                    k.left = kutu.right + self.o(8);
                }
                Tur::Menu => {
                    let (x, y) = (k.right - self.o(18), (k.top + k.bottom) / 2);
                    self.cizgiler(d.hDC, yazi, 1, &[(x - self.o(4), y - self.o(2)), (x, y + self.o(2)), (x + self.o(4), y - self.o(2))]);
                    k.left += self.o(14);
                    k.right -= self.o(28);
                }
                _ => {
                    bicim |= DT_CENTER;
                    k.left += self.o(4);
                    k.right -= self.o(4);
                }
            }
            SetBkMode(d.hDC, TRANSPARENT);
            SetTextColor(d.hDC, yazi);
            let eski = SelectObject(d.hDC, if matches!(tur, Tur::Ana | Tur::Dur) { self.kalin } else { self.yazi }.into());
            DrawTextW(d.hDC, &mut oku(d.hwndItem).encode_utf16().collect::<Vec<_>>(), &mut k, bicim);
            SelectObject(d.hDC, eski);
        }
    }

    unsafe fn cizgiler(&self, dc: HDC, c: COLORREF, kalin: i32, n: &[(i32, i32)]) {
        unsafe {
            let k = CreatePen(PS_SOLID, self.o(kalin), c);
            let eski = SelectObject(dc, k.into());
            let n: Vec<POINT> = n.iter().map(|(x, y)| POINT { x: *x, y: *y }).collect();
            let _ = Polyline(dc, &n);
            SelectObject(dc, eski);
            let _ = DeleteObject(k.into());
        }
    }
}

pub fn karistir(a: COLORREF, b: COLORREF, oran: f32) -> COLORREF {
    let k = |s: u32| ((a.0 >> s & 255) as f32 * (1.0 - oran) + (b.0 >> s & 255) as f32 * oran) as u32;
    COLORREF(k(0) | k(8) << 8 | k(16) << 16)
}

/// Kenarları yumuşatılmış yuvarlak köşeli dikdörtgen.
pub fn yuvarlak(dc: HDC, r: RECT, yaricap: i32, dolgu: Option<COLORREF>, cizgi: Option<(COLORREF, f32)>) {
    let argb = |c: COLORREF| 0xFF00_0000 | (c.0 & 255) << 16 | c.0 & 0xFF00 | c.0 >> 16 & 255;
    unsafe {
        let (mut g, mut yol) = (std::ptr::null_mut(), std::ptr::null_mut());
        if GdipCreateFromHDC(dc, &mut g) != TAMAM {
            return;
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipCreatePath(FillModeAlternate, &mut yol);
        // Kalın çizgi de dikdörtgenin içinde kalsın.
        let ic = cizgi.map_or(0.0, |c| (c.1 - 1.0).max(0.0) / 2.0);
        let (x, y, s, a) = (r.left as f32 + ic, r.top as f32 + ic, (r.right - 1) as f32 - ic, (r.bottom - 1) as f32 - ic);
        let c = (yaricap as f32 * 2.0 - ic).min(a - y).min(s - x).max(1.0);
        GdipAddPathArc(yol, x, y, c, c, 180.0, 90.0);
        GdipAddPathArc(yol, s - c, y, c, c, 270.0, 90.0);
        GdipAddPathArc(yol, s - c, a - c, c, c, 0.0, 90.0);
        GdipAddPathArc(yol, x, a - c, c, c, 90.0, 90.0);
        GdipClosePathFigure(yol);
        if let Some(d) = dolgu {
            let mut f = std::ptr::null_mut();
            GdipCreateSolidFill(argb(d), &mut f);
            GdipFillPath(g, f as _, yol);
            GdipDeleteBrush(f as _);
        }
        if let Some((c, k)) = cizgi {
            let mut p = std::ptr::null_mut();
            GdipCreatePen1(argb(c), k, UnitPixel, &mut p);
            GdipDrawPath(g, p, yol);
            GdipDeletePen(p);
        }
        GdipDeletePath(yol);
        GdipDeleteGraphics(g);
    }
}

/// Program açılırken bir kez: GDI+ ve koyu menüler.
pub fn baslat() {
    unsafe {
        let mut j = 0;
        let g = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        GdiplusStartup(&mut j, &g, std::ptr::null_mut());
        // SetPreferredAppMode(AllowDark): menüler sistem temasını izler. Belgelenmemiştir; yoksa menü açık renk kalır.
        if let Ok(u) = LoadLibraryW(w!("uxtheme.dll"))
            && let Some(f) = GetProcAddress(u, PCSTR(135 as _))
        {
            let f: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(1);
        }
    }
}

/// Programın simgesi.
pub fn simge(boy: i32) -> HICON {
    unsafe {
        let m = GetModuleHandleW(None).unwrap_or_default();
        LoadImageW(Some(m.into()), PCWSTR(1 as _), IMAGE_ICON, boy, boy, LR_SHARED).map(|i| HICON(i.0)).unwrap_or_default()
    }
}

pub fn oku(h: HWND) -> String {
    unsafe {
        let mut t = vec![0u16; GetWindowTextLengthW(h) as usize + 1];
        let n = GetWindowTextW(h, &mut t) as usize;
        String::from_utf16_lossy(&t[..n])
    }
}

/// Değişmediyse dokunmaz; gereksiz titreme ve ekran okuyucu bildirimi olmasın.
pub fn yaz(h: HWND, s: &str) {
    if oku(h) != s {
        let _ = unsafe { SetWindowTextW(h, &HSTRING::from(s)) };
    }
}

/// Çizimi önce belleğe yapar; titremez.
pub fn tamponlu(h: HWND, zemin: HBRUSH, f: impl FnOnce(HDC, RECT)) {
    unsafe {
        let mut p = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut p);
        let mut r = RECT::default();
        let _ = GetClientRect(h, &mut r);
        let (bdc, bmp) = (CreateCompatibleDC(Some(dc)), CreateCompatibleBitmap(dc, r.right.max(1), r.bottom.max(1)));
        let eski = SelectObject(bdc, bmp.into());
        FillRect(bdc, &r, zemin);
        f(bdc, r);
        let _ = BitBlt(dc, 0, 0, r.right, r.bottom, Some(bdc), 0, 0, SRCCOPY);
        SelectObject(bdc, eski);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(bdc);
        let _ = EndPaint(h, &p);
    }
}

thread_local!(static GORUNUM: RefCell<Option<Rc<Gorunum>>> = const { RefCell::new(None) });

/// Etkin görünüm; `yenile` verilirse yeniden kurulur (tema ya da ölçek değişti).
pub fn etkin(yenile: Option<u32>) -> Rc<Gorunum> {
    GORUNUM.with_borrow_mut(|g| {
        if let Some(dpi) = yenile {
            *g = None;
            return g.insert(Gorunum::kur(dpi)).clone();
        }
        g.get_or_insert_with(|| Gorunum::kur(96)).clone()
    })
}
