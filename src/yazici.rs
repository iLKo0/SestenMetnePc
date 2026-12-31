//! Kesinleşen sözleri, sesle yazmanın başladığı pencereye klavyeden yazılmış gibi gönderir.
//!
//! Yalnızca o pencere öndeyken yazar. Şifre alanına ve (program yönetici değilken) yönetici
//! programlara yazmaz. Satır sonu göndermez: mesajlaşma programlarında Enter mesajı yollar.
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::EM_GETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Is {
    /// Baştan beri kesinleşen bütün metin.
    Metin(String),
    Bitir,
}

#[derive(Debug, PartialEq)]
pub enum YaziciOlay {
    /// Bu alanda sesle yazma başlatılamaz.
    Engel(&'static str),
    /// Başka pencereye geçildi (true) ya da geri dönüldü (false).
    Bekliyor(bool),
    /// Her şey yazıldı.
    Bitti,
    /// Yazılamayan bölüm; çağıran panoya koyar.
    Kaldi(String),
}

/// Kesin metnin henüz yazılmamış bölümünü izler.
#[derive(Default)]
struct Kuyruk {
    alinan: String,
    bekleyen: String,
    on_bosluk: bool,
}

impl Kuyruk {
    fn ekle(&mut self, hepsi: &str) {
        let Some(yeni) = hepsi.strip_prefix(self.alinan.as_str()) else { return };
        let yeni = yeni.replace(['\r', '\n', '\t'], " ");
        if yeni.is_empty() {
            return;
        }
        if self.alinan.is_empty() && self.on_bosluk {
            self.bekleyen.push(' ');
        }
        self.bekleyen += &yeni;
        self.alinan = hepsi.into();
    }
}

fn jeton_yuksek(surec: HANDLE) -> Option<bool> {
    unsafe {
        let mut j = HANDLE::default();
        OpenProcessToken(surec, TOKEN_QUERY, &mut j).ok()?;
        let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0);
        let r = GetTokenInformation(j, TokenElevation, Some(&mut e as *mut _ as _), size_of::<TOKEN_ELEVATION>() as u32, &mut n);
        let _ = CloseHandle(j);
        r.ok().map(|_| e.TokenIsElevated != 0)
    }
}

/// Windows, yönetici programlara yazılanları sessizce yok sayar; okunamayan jeton da böyledir.
fn yazilamaz(h: HWND) -> bool {
    unsafe {
        if jeton_yuksek(GetCurrentProcess()) == Some(true) {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true };
        let r = jeton_yuksek(p).unwrap_or(true);
        let _ = CloseHandle(p);
        r
    }
}

/// Odaktaki alanı sorar. Yanıt vermeyen program bizi bekletmesin diye ayrı iş parçacığında, süreli.
fn odak<T: Send + 'static>(f: impl FnOnce(&IUIAutomationElement) -> Option<T> + Send + 'static) -> Option<T> {
    let (g, a) = channel();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let r = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_ALL).and_then(|u| u.GetFocusedElement());
        let _ = g.send(r.ok().and_then(|e| f(&e)));
    });
    a.recv_timeout(Duration::from_millis(600)).ok().flatten()
}

fn sifre_mi() -> bool {
    odak(|e| unsafe { e.CurrentIsPassword().ok().map(|b| b.as_bool()) }).unwrap_or(false)
}

fn kelime_sonu(c: char) -> bool {
    !c.is_whitespace() && !"([{\"'“‘".contains(c)
}

/// Eski tür Windows metin kutuları imleci UI Automation ile bildirmez; doğrudan sorulur.
fn eski_kutu(hedef: HWND) -> Option<bool> {
    unsafe {
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(GetWindowThreadProcessId(hedef, None), &mut g).ok()?;
        let mut ad = [0u16; 128];
        let n = GetClassNameW(g.hwndFocus, &mut ad) as usize;
        if !String::from_utf16_lossy(&ad[..n]).to_uppercase().contains("EDIT") {
            return None;
        }
        let sor = |m: u32, w: usize, l: isize| {
            let mut r = 0;
            (SendMessageTimeoutW(g.hwndFocus, m, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 300, Some(&mut r)).0 != 0).then_some(r)
        };
        // Seçimin başı alt 16 bittedir; daha uzun metinde anlamsız olur.
        let bas = sor(EM_GETSEL, 0, 0)? & 0xFFFF;
        if bas == 0 {
            return Some(false);
        }
        if sor(WM_GETTEXTLENGTH, 0, 0)? >= 0xFFFF {
            return None;
        }
        let mut t = vec![0u16; bas + 1];
        sor(WM_GETTEXT, t.len(), t.as_mut_ptr() as isize)?;
        char::from_u32(t[bas - 1] as u32).map(kelime_sonu)
    }
}

/// İmleçten hemen önce boşluk olmayan bir harf var mı? Bilinmiyorsa false.
fn bosluk_gerek(hedef: HWND) -> bool {
    if let Some(b) = eski_kutu(hedef) {
        return b;
    }
    odak(|e| unsafe {
        let t: IUIAutomationTextPattern = e.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let r = t.GetSelection().ok()?.GetElement(0).ok()?;
        r.MoveEndpointByRange(TextPatternRangeEndpoint_End, &r, TextPatternRangeEndpoint_Start).ok()?;
        if r.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -1).ok()? == 0 {
            return Some(false);
        }
        let s = r.GetText(4).ok()?.to_string();
        Some(s.chars().last().is_some_and(kelime_sonu))
    })
    .unwrap_or(false)
}

fn tus_basili() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}

fn harf_gonder(birimler: &[u16]) -> bool {
    let girdi: Vec<INPUT> = birimler
        .iter()
        .flat_map(|b| [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|f| (*b, f)))
        .map(|(b, f)| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: b, dwFlags: f, time: 0, dwExtraInfo: 0 } } })
        .collect();
    unsafe { SendInput(&girdi, size_of::<INPUT>() as i32) as usize == girdi.len() }
}

struct Yazan {
    hedef: isize,
    /// Dil kelimeleri boşlukla ayırıyor mu?
    bosluklu: bool,
    k: Kuyruk,
    bekliyordu: bool,
}

impl Yazan {
    fn onde(&self) -> bool {
        unsafe { GetForegroundWindow().0 as isize == self.hedef }
    }

    /// Bekleyeni yazmayı dener; yazılamayan kuyrukta kalır.
    fn dene(&mut self, bildir: &dyn Fn(YaziciOlay)) {
        let bekle = !self.onde();
        if bekle != self.bekliyordu {
            self.bekliyordu = bekle;
            bildir(YaziciOlay::Bekliyor(bekle));
        }
        // Ctrl gibi bir tuş basılıyken gönderilen harf kısayol sayılabilir.
        if bekle || self.k.bekleyen.is_empty() || tus_basili() || sifre_mi() {
            return;
        }
        // Küçük parçalar: araya pencere değişikliği girerse kalan yanlış yere gitmez.
        while !self.k.bekleyen.is_empty() && self.onde() && !tus_basili() {
            let son = self.k.bekleyen.char_indices().nth(16).map_or(self.k.bekleyen.len(), |(i, _)| i);
            if !harf_gonder(&self.k.bekleyen[..son].encode_utf16().collect::<Vec<_>>()) {
                return;
            }
            self.k.bekleyen.drain(..son);
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    fn calis(mut self, al: Receiver<Is>, bildir: &dyn Fn(YaziciOlay)) {
        if yazilamaz(HWND(self.hedef as _)) {
            return bildir(YaziciOlay::Engel("Bu program yönetici olarak çalışıyor. Buraya yazmak için SestenMetne'yi de yönetici olarak aç."));
        }
        if sifre_mi() {
            return bildir(YaziciOlay::Engel("Şifre alanında sesle yazma kapalı."));
        }
        self.k.on_bosluk = self.bosluklu && bosluk_gerek(HWND(self.hedef as _));
        loop {
            match al.recv_timeout(Duration::from_millis(150)) {
                Ok(Is::Metin(m)) => self.k.ekle(&m),
                Ok(Is::Bitir) => break,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return, // Esc: bekleyen yazılmaz
            }
            self.dene(bildir);
        }
        let bas = Instant::now();
        loop {
            self.dene(bildir);
            if self.k.bekleyen.is_empty() {
                return bildir(YaziciOlay::Bitti);
            }
            if bas.elapsed() > Duration::from_secs(3) {
                return bildir(YaziciOlay::Kaldi(self.k.bekleyen.trim().into()));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// `hedef` penceresine yazan iş parçacığını başlatır.
pub fn basla(hedef: HWND, bosluklu: bool, bildir: impl Fn(YaziciOlay) + Send + 'static) -> Sender<Is> {
    let (g, al) = channel();
    let y = Yazan { hedef: hedef.0 as isize, bosluklu, k: Kuyruk::default(), bekliyordu: false };
    std::thread::spawn(move || y.calis(al, &bildir));
    g
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn yalniz_yeni_bolum_eklenir() {
        let mut k = Kuyruk { on_bosluk: true, ..Default::default() };
        k.ekle("");
        assert_eq!(k.bekleyen, "");
        k.ekle("Merhaba.");
        k.ekle("Merhaba.");
        k.ekle("Merhaba. Nasılsın?");
        assert_eq!(k.bekleyen, " Merhaba. Nasılsın?");
    }

    #[test]
    fn yazilan_bolum_yeniden_eklenmez() {
        let mut k = Kuyruk::default();
        k.ekle("Bir.");
        k.bekleyen.clear();
        k.ekle("Bir. İki.");
        assert_eq!(k.bekleyen, " İki.");
    }

    #[test]
    fn satir_sonu_gonderilmez() {
        let mut k = Kuyruk::default();
        k.ekle("Bir.\nİki.");
        assert_eq!(k.bekleyen, "Bir. İki.");
    }
}
