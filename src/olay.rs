//! Programın olay kuyruğu. Her iş parçacığı ve pencere yalnızca olay bırakır; işi main.rs yapar.
use crate::ayar::Kisayol;
use crate::diller::{Dil, Paket};
use crate::dinleyici::DinleOlay;
use crate::dosya;
use crate::yazici::YaziciOlay;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Kuyrukta olay var. İş parçacığına değil pencereye gider: menü açıkken de kaybolmaz.
pub const UYAN: u32 = WM_APP + 2;

pub enum Olay {
    // Kısayol, baloncuk, tepsi
    SesleYaz,
    Esc,
    PencereAc,
    Cik,
    // Ana pencere
    PencereKapandi,
    KayitDugmesi,
    DosyaSec,
    Dosya(PathBuf),
    Kopyala,
    Kaydet,
    KisayolSec,
    KisayolVazgec,
    Kisayol(Kisayol),
    Baslangic,
    DilSec(&'static Dil),
    DilPenceresi,
    ArayuzMenusu,
    ArayuzSec(String),
    ArayuzEkle,
    ArayuzKlasor,
    TemaDegisti,
    // Dil penceresi
    DilIndir(&'static Dil),
    DilIptal,
    DilSil(&'static Paket),
    DilIlerleme(f32),
    DilBitti(&'static Dil, Result<bool, String>),
    // Arka plandaki işler. Numara, bitmiş bir kaydın geç gelen olaylarını ayırır.
    Dinle(u64, DinleOlay),
    Yazici(u64, YaziciOlay),
    DosyaAra(String, Option<f32>),
    DosyaBitti(Result<dosya::Sonuc, String>, f32),
    Bildirim(String, bool),
}

static KUYRUK: OnceLock<(Sender<Olay>, isize)> = OnceLock::new();

pub fn kur(pencere: HWND) -> Receiver<Olay> {
    let (g, a) = channel();
    let _ = KUYRUK.set((g, pencere.0 as isize));
    a
}

pub fn gonder(o: Olay) {
    if let Some((g, h)) = KUYRUK.get()
        && g.send(o).is_ok()
    {
        let _ = unsafe { PostMessageW(Some(HWND(*h as _)), UYAN, WPARAM(0), LPARAM(0)) };
    }
}
