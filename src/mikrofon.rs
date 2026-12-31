//! Varsayılan mikrofonu 16 kHz tek kanal okur (WASAPI; dönüştürmeyi Windows yapar).
use crate::motor::HIZ;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::{E_ACCESSDENIED, ERROR_NOT_FOUND};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::Error;

/// `dur` olana dek okur. Çağıran iş parçacığı yalnızca bu iş için açılmış olmalı.
pub fn oku(dur: &AtomicBool, ver: &mut dyn FnMut(Vec<f32>)) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        dinle(dur, ver).map_err(|e| aciklama(&e))
    }
}

fn aciklama(e: &Error) -> String {
    let k = e.code();
    if k == E_ACCESSDENIED {
        "Mikrofon izni kapalı. Ayarlar > Gizlilik ve güvenlik > Mikrofon bölümünde masaüstü uygulamalarına izin ver.".into()
    } else if k == ERROR_NOT_FOUND.to_hresult() {
        "Mikrofon bulunamadı.".into()
    } else if k == AUDCLNT_E_DEVICE_INVALIDATED {
        "Mikrofonun bağlantısı kesildi.".into()
    } else if k == AUDCLNT_E_DEVICE_IN_USE {
        "Mikrofonu başka bir program kullanıyor.".into()
    } else {
        format!("Mikrofon açılamadı: {}", e.message())
    }
}

unsafe fn dinle(dur: &AtomicBool, ver: &mut dyn FnMut(Vec<f32>)) -> windows::core::Result<()> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let c: IAudioClient = e.GetDefaultAudioEndpoint(eCapture, eConsole)?.Activate(CLSCTX_ALL, None)?;
        let b = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
            nChannels: 1,
            nSamplesPerSec: HIZ as u32,
            nAvgBytesPerSec: HIZ as u32 * 4,
            nBlockAlign: 4,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let secenek = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        c.Initialize(AUDCLNT_SHAREMODE_SHARED, secenek, 10_000_000, 0, &b, None)?;
        let o: IAudioCaptureClient = c.GetService()?;
        c.Start()?;
        let r = (|| loop {
            let son = dur.load(Ordering::Relaxed);
            if !son {
                std::thread::sleep(Duration::from_millis(60));
            }
            let mut pcm = vec![];
            while o.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut bayrak) = (std::ptr::null_mut(), 0, 0);
                o.GetBuffer(&mut p, &mut n, &mut bayrak, None, None)?;
                if bayrak & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    pcm.resize(pcm.len() + n as usize, 0.0);
                } else {
                    pcm.extend_from_slice(std::slice::from_raw_parts(p as *const f32, n as usize));
                }
                o.ReleaseBuffer(n)?;
            }
            if !pcm.is_empty() {
                ver(pcm);
            }
            if son {
                return Ok(());
            }
        })();
        let _ = c.Stop();
        r
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    /// Gerçek mikrofon ister: cargo test -- --ignored. Ses saklanmaz, yalnızca örnek sayılır.
    #[test]
    #[ignore]
    fn mikrofon_16_khz_verir() {
        let (dur, mut n, bas) = (AtomicBool::new(false), 0, std::time::Instant::now());
        oku(&dur, &mut |p| {
            n += p.len();
            dur.store(bas.elapsed() > Duration::from_millis(1500), Ordering::Relaxed);
        })
        .unwrap();
        let hiz = n as f32 / bas.elapsed().as_secs_f32();
        assert!((13000.0..18000.0).contains(&hiz), "{hiz}");
    }
}
