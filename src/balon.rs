//! Sesle yazarken ekranın altında duran baloncuk. Odağı almaz; konuşulan program önde kalır.
//! Kısayolları ve ikinci kez açılan programın "pencereyi göster" isteğini de bu pencere alır.
use crate::ayar::Kisayol;
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

pub const SINIF: PCWSTR = w!("SestenMetneBalon");
/// İkinci kez açılan program bu iletiyi gönderip kapanır.
pub const GOSTER: u32 = WM_APP + 1;

const KISAYOL: i32 = 1;
const ESC: i32 = 2;
const EN: i32 = 520;
const BOY: i32 = 76;
const DUGME: i32 = 92;

const fn renk(r: u32, g: u32, b: u32) -> COLORREF {
    COLORREF(r | g << 8 | b << 16)
}
const ZEMIN: COLORREF = renk(0x0B, 0x6B, 0x4F);
const DUGME_ZEMIN: COLORREF = renk(0x08, 0x52, 0x3C);
const YAZI: COLORREF = renk(255, 255, 255);
const SOLUK: COLORREF = renk(0xB9, 0xDC, 0xCF);

pub enum BalonOlay {
    Kisayol,
    Esc,
    Dugme,
    Goster,
}

#[derive(Default)]
struct Durum {
    metin: String,
    alt: String,
    dugme: bool,
    seviyeler: [f32; 5],
    olcek: f32,
    bildir: Option<Box<dyn Fn(BalonOlay)>>,
}

thread_local!(static D: RefCell<Durum> = RefCell::default());

pub struct Balon(HWND);

impl Balon {
    pub fn kur(bildir: Box<dyn Fn(BalonOlay)>) -> windows::core::Result<Self> {
        D.with_borrow_mut(|d| (d.bildir, d.olcek) = (Some(bildir), 1.0));
        unsafe {
            let h: HINSTANCE = GetModuleHandleW(None)?.into();
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(islem),
                hInstance: h,
                lpszClassName: SINIF,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                style: CS_DROPSHADOW,
                ..Default::default()
            });
            let p = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, SINIF, w!("SestenMetne sesle yazma"), WS_POPUP, 0, 0, EN, BOY, None, None, Some(h), None)?;
            let _ = DwmSetWindowAttribute(p, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND as *const _ as _, 4);
            Ok(Balon(p))
        }
    }

    /// Kısayolu değiştirir; başka program kullanıyorsa false.
    pub fn kisayol(&self, k: Option<&Kisayol>) -> bool {
        unsafe {
            let _ = UnregisterHotKey(Some(self.0), KISAYOL);
            let Some(k) = k else { return true };
            let mut m = MOD_NOREPEAT;
            for (v, b) in [(k.ctrl, MOD_CONTROL), (k.alt, MOD_ALT), (k.shift, MOD_SHIFT), (k.win, MOD_WIN)] {
                if v {
                    m |= b;
                }
            }
            RegisterHotKey(Some(self.0), KISAYOL, m, k.tus).is_ok()
        }
    }

    /// Esc yalnızca sesle yazarken bizimdir.
    pub fn esc(&self, ac: bool) {
        unsafe {
            let _ = UnregisterHotKey(Some(self.0), ESC);
            if ac {
                let _ = RegisterHotKey(Some(self.0), ESC, MOD_NOREPEAT, VK_ESCAPE.0 as u32);
            }
        }
    }

    /// `hedef` penceresinin bulunduğu ekranda, altta ortada açar.
    pub fn ac(&self, hedef: HWND, metin: &str, alt: &str) {
        unsafe {
            let m = MonitorFromWindow(hedef, MONITOR_DEFAULTTOPRIMARY);
            let mut b = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut b);
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            let o = x as f32 / 96.0;
            D.with_borrow_mut(|d| (d.olcek, d.seviyeler) = (o, [0.0; 5]));
            let (en, boy) = ((EN as f32 * o) as i32, (BOY as f32 * o) as i32);
            let r = b.rcWork;
            let _ = KillTimer(Some(self.0), 1);
            self.yaz(metin, alt, true);
            let _ = SetWindowPos(self.0, Some(HWND_TOPMOST), (r.left + r.right - en) / 2, r.bottom - boy - (28.0 * o) as i32, en, boy, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    pub fn yaz(&self, metin: &str, alt: &str, dugme: bool) {
        D.with_borrow_mut(|d| (d.metin, d.alt, d.dugme) = (metin.into(), alt.into(), dugme));
        self.tazele();
    }

    pub fn seviye(&self, s: f32) {
        D.with_borrow_mut(|d| {
            d.seviyeler.rotate_left(1);
            d.seviyeler[4] = (s * 7.0).sqrt().min(1.0);
        });
        self.tazele();
    }

    /// Kısa süre görünüp kaybolan ileti.
    pub fn mesaj(&self, hedef: HWND, s: &str) {
        self.ac(hedef, s, "");
        self.yaz(s, "", false);
        unsafe { SetTimer(Some(self.0), 1, 4500, None) };
    }

    pub fn gizle(&self) {
        unsafe {
            let _ = ShowWindow(self.0, SW_HIDE);
        }
    }

    fn tazele(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.0), None, false);
        }
    }
}

fn bildir(o: BalonOlay) {
    // İşlev çalışırken durum ödünçte kalmasın: geçici olarak dışarı alınır.
    let Some(f) = D.with_borrow_mut(|d| d.bildir.take()) else { return };
    f(o);
    D.with_borrow_mut(|d| d.bildir = Some(f));
}

extern "system" fn islem(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_HOTKEY => bildir(if w.0 as i32 == ESC { BalonOlay::Esc } else { BalonOlay::Kisayol }),
            GOSTER => bildir(BalonOlay::Goster),
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONUP => {
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                let x = (l.0 & 0xFFFF) as i16 as i32;
                if D.with_borrow(|d| d.dugme && x > r.right - ((DUGME + 14) as f32 * d.olcek) as i32) {
                    bildir(BalonOlay::Dugme);
                }
            }
            WM_TIMER => {
                let _ = KillTimer(Some(h), 1);
                let _ = ShowWindow(h, SW_HIDE);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                // Titremesin diye önce belleğe çizilir.
                let (bdc, bmp) = (CreateCompatibleDC(Some(dc)), CreateCompatibleBitmap(dc, r.right, r.bottom));
                let eski = SelectObject(bdc, bmp.into());
                D.with_borrow(|d| ciz(bdc, r, d));
                let _ = BitBlt(dc, 0, 0, r.right, r.bottom, Some(bdc), 0, 0, SRCCOPY);
                SelectObject(bdc, eski);
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(bdc);
                let _ = EndPaint(h, &p);
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

unsafe fn ciz(dc: HDC, r: RECT, d: &Durum) {
    unsafe {
        let o = |x: i32| (x as f32 * d.olcek) as i32;
        let zemin = CreateSolidBrush(ZEMIN);
        FillRect(dc, &r, zemin);
        let _ = DeleteObject(zemin.into());
        SetBkMode(dc, TRANSPARENT);
        SelectObject(dc, GetStockObject(NULL_PEN));

        // Ses çubukları
        let beyaz = CreateSolidBrush(YAZI);
        let eski = SelectObject(dc, beyaz.into());
        for (i, s) in d.seviyeler.iter().enumerate() {
            let boy = o(6) + (o(30) as f32 * s) as i32;
            let (x, y) = (o(20) + o(8) * i as i32, (r.bottom - boy) / 2);
            let _ = RoundRect(dc, x, y, x + o(5), y + boy, o(5), o(5));
        }
        SelectObject(dc, eski);
        let _ = DeleteObject(beyaz.into());

        let yazi_tipi = |boy: i32, kalin: i32| {
            CreateFontW(-o(boy), 0, 0, 0, kalin, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"))
        };
        let yaz = |s: &str, mut k: RECT, boy: i32, kalin: i32, renk: COLORREF, bicim: DRAW_TEXT_FORMAT| {
            let f = yazi_tipi(boy, kalin);
            let eski = SelectObject(dc, f.into());
            SetTextColor(dc, renk);
            let mut u: Vec<u16> = s.encode_utf16().collect();
            let mut olcu = k;
            DrawTextW(dc, &mut u, &mut olcu, bicim | DT_CALCRECT);
            if bicim & DT_WORDBREAK != DRAW_TEXT_FORMAT(0) {
                k.top += ((k.bottom - k.top) - (olcu.bottom - olcu.top)).max(0) / 2;
            }
            DrawTextW(dc, &mut u, &mut k, bicim);
            SelectObject(dc, eski);
            let _ = DeleteObject(f.into());
        };
        let sag = if d.dugme { r.right - o(DUGME + 28) } else { r.right - o(18) };
        let alt = if d.alt.is_empty() { r.bottom - o(8) } else { r.bottom - o(28) };
        let bicim = DT_WORDBREAK | DT_NOPREFIX;
        // Konuşmanın sonu, iletinin tamamı görünür; uzun ileti küçük yazılır.
        let sigan = if d.alt.is_empty() { d.metin.clone() } else { son_kismi(&d.metin, 46) };
        let boy = if sigan.chars().count() > 85 { 14 } else { 16 };
        yaz(&sigan, RECT { left: o(72), top: o(8), right: sag, bottom: alt }, boy, 400, YAZI, bicim);
        if !d.alt.is_empty() {
            yaz(&d.alt, RECT { left: o(72), top: r.bottom - o(29), right: sag, bottom: r.bottom - o(9) }, 12, 400, SOLUK, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
        }
        if d.dugme {
            let k = RECT { left: r.right - o(DUGME + 14), top: o(18), right: r.right - o(14), bottom: r.bottom - o(18) };
            let f = CreateSolidBrush(DUGME_ZEMIN);
            let eski = SelectObject(dc, f.into());
            let _ = RoundRect(dc, k.left, k.top, k.right, k.bottom, o(10), o(10));
            SelectObject(dc, eski);
            let _ = DeleteObject(f.into());
            yaz("Bitti", k, 15, 600, YAZI, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
        }
    }
}

/// Uzun metnin, kelime başından başlayan son bölümü.
fn son_kismi(s: &str, en_cok: usize) -> String {
    let n = s.chars().count();
    if n <= en_cok {
        return s.into();
    }
    let son: String = s.chars().skip(n - en_cok).collect();
    format!("…{}", son.split_once(' ').map_or(son.as_str(), |x| x.1))
}

#[cfg(test)]
mod testler {
    use super::*;

    /// Baloncuğun görünümünü target/balon-*.ppm olarak çizer.
    #[test]
    fn gorunum_cizilir() {
        for (ad, olcek, metin, alt, dugme) in [
            ("dinle", 1.0, "Dinleniyor, konuşabilirsin", "Ctrl+Shift+Boşluk: bitir   Esc: durdur", true),
            ("uzun", 1.5, "Bilim insanları çarpışmanın çok büyük bir patlamaya neden olduğunu söylüyorlar", "Ctrl+Shift+Boşluk: bitir   Esc: durdur", true),
            ("mesaj", 1.5, "Mikrofon izni kapalı. Ayarlar > Gizlilik ve güvenlik > Mikrofon bölümünde masaüstü uygulamalarına izin ver.", "", false),
        ] {
            let d = Durum { metin: metin.into(), alt: alt.into(), dugme, seviyeler: [0.1, 0.5, 1.0, 0.6, 0.2], olcek, bildir: None };
            let (en, boy) = ((EN as f32 * olcek) as i32, (BOY as f32 * olcek) as i32);
            let mut c = format!("P6 {en} {boy} 255\n").into_bytes();
            unsafe {
                let ekran = GetDC(None);
                let dc = CreateCompatibleDC(Some(ekran));
                let bmp = CreateCompatibleBitmap(ekran, en, boy);
                let eski = SelectObject(dc, bmp.into());
                ciz(dc, RECT { left: 0, top: 0, right: en, bottom: boy }, &d);
                assert_eq!(GetPixel(dc, 2, 2), ZEMIN);
                for y in 0..boy {
                    for x in 0..en {
                        c.extend_from_slice(&GetPixel(dc, x, y).0.to_le_bytes()[..3]);
                    }
                }
                SelectObject(dc, eski);
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(dc);
                ReleaseDC(None, ekran);
            }
            std::fs::write(format!("target/balon-{ad}.ppm"), c).unwrap();
        }
    }

    #[test]
    fn uzun_metnin_sonu_gorunur() {
        assert_eq!(son_kismi("kısa", 10), "kısa");
        assert_eq!(son_kismi("çığlık atan üç öğrenci", 12), "…üç öğrenci");
    }
}
