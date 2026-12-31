//! Dil ekleme ve silme penceresi: bütün dillerin listesi, indirme ilerlemesi.
use crate::arayuz::{soz, sozf, sira};
use crate::diller::{Dil, GOMULU, Paket};
use crate::gorunum::{SS_NOPREFIX, Tur, etkin, simge, tamponlu, yaz, yuvarlak};
use crate::olay::{Olay, gonder};
use std::cell::Cell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

const LISTE: i32 = 201;
const BILGI: i32 = 202;
const EKLE: i32 = 203;
const SIL: i32 = 204;

thread_local! {
    static H: Cell<HWND> = Cell::default();
    /// İndirilen paket ve ilerlemesi.
    static INEN: Cell<Option<(&'static Paket, f32)>> = const { Cell::new(None) };
    static ETKIN: Cell<Option<&'static Dil>> = const { Cell::new(None) };
    static HATA: Cell<bool> = const { Cell::new(false) };
}

pub fn hwnd() -> HWND {
    H.get()
}

fn d(kim: i32) -> HWND {
    unsafe { GetDlgItem(Some(H.get()), kim).unwrap_or_default() }
}

pub fn ac(sahip: HWND, etkin_dil: &'static Dil) {
    ETKIN.set(Some(etkin_dil));
    if H.get().is_invalid() && kur(sahip).is_err() {
        return;
    }
    unsafe {
        yenile(None);
        let _ = ShowWindow(H.get(), SW_SHOW);
        let _ = SetForegroundWindow(H.get());
        let _ = SetFocus(Some(d(LISTE)));
    }
}

pub fn gizle() {
    if !H.get().is_invalid() {
        let _ = unsafe { ShowWindow(H.get(), SW_HIDE) };
    }
}

/// Arayüz dili değişti: pencere bir sonraki açılışta yeni metinlerle kurulur.
pub fn kapat() {
    let h = H.replace(HWND::default());
    if !h.is_invalid() {
        let _ = unsafe { DestroyWindow(h) };
    }
}

fn yuzde(o: f32) -> String {
    sozf("yuzde", &[&format!("{:.0}", o * 100.0)])
}

fn kur(sahip: HWND) -> windows::core::Result<()> {
    unsafe {
        let m: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(islem), hInstance: m, lpszClassName: w!("SestenMetneDiller"), hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: simge(32), ..Default::default() });
        let g = etkin(None);
        let mut r = RECT::default();
        let _ = GetWindowRect(sahip, &mut r);
        let (en, boy) = (g.o(480), g.o(600));
        let h = CreateWindowExW(WS_EX_CONTROLPARENT, w!("SestenMetneDiller"), &HSTRING::from(soz("diller")), WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN, (r.left + r.right - en) / 2, (r.top + r.bottom - boy) / 2, en, boy, Some(sahip), None, Some(m), None)?;
        H.set(h);
        let dugme = BS_OWNERDRAW as u32 | WS_TABSTOP.0;
        let liste = (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32 | WS_VSCROLL.0 | WS_TABSTOP.0;
        for (kim, sinif, yazi, bicim) in [(LISTE, w!("LISTBOX"), soz("diller"), liste), (BILGI, w!("STATIC"), "", SS_NOPREFIX), (EKLE, w!("BUTTON"), "", dugme), (SIL, w!("BUTTON"), soz("sil"), dugme)] {
            CreateWindowExW(WINDOW_EX_STYLE(0), sinif, &HSTRING::from(yazi), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(bicim), 0, 0, 0, 0, Some(h), Some(HMENU(kim as isize as _)), Some(m), None)?;
        }
        for dil in sira() {
            SendMessageW(d(LISTE), LB_ADDSTRING, None, Some(LPARAM(HSTRING::from(dil.ad()).as_ptr() as isize)));
        }
        temayi_uygula();
        // Kullanılan dil seçili ve görünür açılsın.
        let i = sira().iter().position(|x| ETKIN.get().is_some_and(|e| e.kod == x.kod)).unwrap_or(0);
        SendMessageW(d(LISTE), LB_SETCURSEL, Some(WPARAM(i)), None);
        SendMessageW(d(LISTE), LB_SETTOPINDEX, Some(WPARAM(i.saturating_sub(3))), None);
        Ok(())
    }
}

pub fn temayi_uygula() {
    if H.get().is_invalid() {
        return;
    }
    let g = etkin(None);
    unsafe {
        for kim in LISTE..=SIL {
            SendMessageW(d(kim), WM_SETFONT, Some(WPARAM(g.yazi.0 as usize)), None);
        }
        SendMessageW(d(LISTE), LB_SETITEMHEIGHT, Some(WPARAM(0)), Some(LPARAM(g.o(34) as isize)));
        let mut r = RECT::default();
        let _ = GetClientRect(H.get(), &mut r);
        let koy = |kim, x: i32, y: i32, en: i32, boy: i32| {
            let _ = SetWindowPos(d(kim), None, x, y, en, boy, SWP_NOZORDER | SWP_NOACTIVATE);
        };
        let (sol, en, alt) = (g.o(20), r.right - g.o(40), r.bottom);
        koy(LISTE, sol + 1, g.o(20) + 1, en - 2, alt - g.o(20 + 156) - 2);
        koy(BILGI, sol, alt - g.o(144), en, g.o(62));
        koy(EKLE, sol, alt - g.o(60), en - g.o(110), g.o(40));
        koy(SIL, sol + en - g.o(100), alt - g.o(60), g.o(100), g.o(40));
        g.uygula(H.get(), &[d(LISTE)]);
    }
}

pub fn ilerleme(p: &'static Paket, i: f32) {
    INEN.set(Some((p, i)));
    yenile(None);
}

pub fn indirme_bitti() {
    INEN.set(None);
}

/// Seçili dil ya da kurulu diller değişti. Hata varsa altta görünür.
pub fn degisti(etkin_dil: &'static Dil, hata: Option<&str>) {
    ETKIN.set(Some(etkin_dil));
    yenile(hata);
}

fn secili() -> &'static Dil {
    let i = unsafe { SendMessageW(d(LISTE), LB_GETCURSEL, None, None).0 };
    sira()[i.clamp(0, sira().len() as isize - 1) as usize]
}

fn yenile(hata: Option<&str>) {
    if H.get().is_invalid() {
        return;
    }
    let dil = secili();
    let p = dil.paket();
    let digerleri: Vec<_> = p.dilleri().into_iter().filter(|a| *a != dil.ad()).collect();
    let birlikte = if digerleri.is_empty() { String::new() } else { sozf("ayni_dosyada", &[&digerleri.join(", ")]) };
    let kurulu = dil.kurulu();
    HATA.set(hata.is_some());
    let bilgi = match (hata, INEN.get()) {
        (Some(h), _) => h.into(),
        (_, Some((i, o))) => sozf("indiriliyor", &[&i.dilleri().join(", "), &yuzde(o)]),
        _ if p.ad == GOMULU => format!("{} {birlikte}", soz("programla_gelir")),
        _ if kurulu => format!("{} {birlikte}", soz("kurulu_bilgi")),
        _ => format!("{} {birlikte}", soz("indirilir_bilgi")),
    };
    yaz(d(BILGI), &bilgi);
    let ekle = if INEN.get().is_some() {
        soz("indirmeyi_iptal").into()
    } else if !kurulu {
        sozf("dil_ekle", &[&dil.ad(), &p.mb()])
    } else if ETKIN.get().is_some_and(|e| e.kod == dil.kod) {
        soz("kullaniliyor").into()
    } else {
        sozf("dil_kullan", &[&dil.ad()])
    };
    yaz(d(EKLE), &ekle);
    unsafe {
        let _ = EnableWindow(d(EKLE), ekle != soz("kullaniliyor"));
        let _ = EnableWindow(d(SIL), kurulu && p.ad != GOMULU && INEN.get().is_none());
        for kim in [LISTE, BILGI, EKLE, SIL] {
            let _ = InvalidateRect(Some(d(kim)), None, kim == BILGI);
        }
        let _ = InvalidateRect(Some(H.get()), None, false);
    }
}

fn ekle_dugmesi() {
    let dil = secili();
    if INEN.get().is_some() {
        gonder(Olay::DilIptal);
    } else if dil.kurulu() {
        gonder(Olay::DilSec(dil));
    } else {
        INEN.set(Some((dil.paket(), 0.0)));
        yenile(None);
        gonder(Olay::DilIndir(dil));
    }
}

fn satir(k: &DRAWITEMSTRUCT) {
    let g = etkin(None);
    let Some(dil) = sira().get(k.itemID as usize) else { return };
    let r = g.r;
    let secili = k.itemState.0 & ODS_SELECTED.0 != 0;
    unsafe {
        FillRect(k.hDC, &k.rcItem, g.yuzey);
        if secili {
            let mut s = k.rcItem;
            let _ = InflateRect(&mut s, -g.o(4), -g.o(1));
            yuvarlak(k.hDC, s, g.o(6), Some(crate::gorunum::karistir(r.yuzey, r.vurgu, 0.18)), None);
        }
        SetBkMode(k.hDC, TRANSPARENT);
        let eski = SelectObject(k.hDC, g.yazi.into());
        let etkin_mi = ETKIN.get().is_some_and(|e| e.kod == dil.kod);
        let sag = match INEN.get() {
            Some((p, i)) if p.ad == dil.paket().ad => yuzde(i),
            _ if etkin_mi => soz("kullaniliyor").into(),
            _ if dil.kurulu() => soz("kurulu").into(),
            _ => sozf("boyut", &[&dil.paket().mb()]),
        };
        let mut y = RECT { left: k.rcItem.left + g.o(14), right: k.rcItem.right - g.o(14), ..k.rcItem };
        SetTextColor(k.hDC, r.yazi);
        DrawTextW(k.hDC, &mut dil.ad().encode_utf16().collect::<Vec<_>>(), &mut y, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
        SetTextColor(k.hDC, if dil.kurulu() { r.vurgu } else { r.soluk });
        DrawTextW(k.hDC, &mut sag.encode_utf16().collect::<Vec<_>>(), &mut y, DT_SINGLELINE | DT_VCENTER | DT_RIGHT);
        SelectObject(k.hDC, eski);
    }
}

extern "system" fn islem(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let g = etkin(None);
    unsafe {
        match m {
            WM_COMMAND => match ((w.0 & 0xFFFF) as i32, (w.0 >> 16 & 0xFFFF) as u32) {
                (LISTE, LBN_SELCHANGE) => yenile(None),
                (LISTE, LBN_DBLCLK) if INEN.get().is_none() => ekle_dugmesi(),
                (EKLE, BN_CLICKED) => ekle_dugmesi(),
                (SIL, BN_CLICKED) => sil(h),
                (k, 0) if k == IDCANCEL.0 => {
                    let _ = ShowWindow(h, SW_HIDE);
                }
                (k, 0) if k == IDOK.0 && windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(d(EKLE)).as_bool() => ekle_dugmesi(),
                _ => {}
            },
            WM_DRAWITEM => {
                let c = &*(l.0 as *const DRAWITEMSTRUCT);
                match c.CtlID as i32 {
                    LISTE => satir(c),
                    EKLE if INEN.get().is_some() => g.dugme(c, Tur::Duz),
                    EKLE => g.dugme(c, Tur::Ana),
                    _ => g.dugme(c, Tur::Duz),
                }
            }
            WM_CTLCOLORSTATIC => {
                let dc = HDC(w.0 as _);
                SetTextColor(dc, if HATA.get() { g.r.kirmizi } else { g.r.soluk });
                SetBkColor(dc, g.r.zemin);
                return LRESULT(g.zemin.0 as isize);
            }
            WM_CTLCOLORLISTBOX => return LRESULT(g.yuzey.0 as isize),
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => tamponlu(h, g.zemin, |dc, r| {
                let k = RECT { left: g.o(20), top: g.o(20), right: r.right - g.o(20), bottom: r.bottom - g.o(156) };
                yuvarlak(dc, k, 1, Some(g.r.yuzey), Some((g.r.cizgi, 1.0)));
                if let Some((_, i)) = INEN.get() {
                    let k = RECT { left: k.left, right: k.right, top: r.bottom - g.o(76), bottom: r.bottom - g.o(70) };
                    yuvarlak(dc, k, g.o(3), Some(g.r.cizgi), None);
                    let son = k.left + ((k.right - k.left) as f32 * i) as i32;
                    if son - k.left > g.o(6) {
                        yuvarlak(dc, RECT { right: son, ..k }, g.o(3), Some(g.r.vurgu), None);
                    }
                }
            }),
            // İndirme sürerse arkada devam eder.
            WM_CLOSE => {
                let _ = ShowWindow(h, SW_HIDE);
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

fn sil(h: HWND) {
    let p = secili().paket();
    let s = sozf("silinecek", &[&p.dilleri().join(", "), &p.mb()]);
    if unsafe { MessageBoxW(Some(h), &HSTRING::from(s), &HSTRING::from(soz("dili_sil")), MB_OKCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2) } == IDOK {
        gonder(Olay::DilSil(p));
    }
}
