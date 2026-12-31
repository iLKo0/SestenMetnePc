//! Ses ve video dosyalarını 16 kHz tek kanala açar: önce Windows'un kendi çözücüleri, olmazsa kuruluysa ffmpeg.
use crate::diller::Dil;
use crate::motor::{Ceviri, HIZ};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::sync_channel;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::core::{GUID, HSTRING, Result as WinSonuc};

const PENCERESIZ: u32 = 0x0800_0000; // CREATE_NO_WINDOW
const ILK_SES: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const HEPSI: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const KAYNAK: u32 = MF_SOURCE_READER_MEDIASOURCE.0 as u32;

const ACILAMADI: &str = "Dosya açılamadı. Geçerli bir ses ya da video dosyası olduğundan emin ol.";

/// Sesi alan işlev: (örnekler, ilerleme 0..1 ya da bilinmiyorsa None). false dönerse okuma durur.
type Alici<'a> = &'a mut dyn FnMut(&[f32], Option<f32>) -> bool;

fn sureksiz<T>(f: impl FnOnce() -> WinSonuc<T>) -> WinSonuc<T> {
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let r = MFStartup(MF_VERSION, MFSTARTUP_LITE).and_then(|_| {
            let r = f();
            let _ = MFShutdown();
            r
        });
        if com {
            CoUninitialize();
        }
        r
    }
}

fn tur_ayarla(o: &IMFSourceReader) -> WinSonuc<()> {
    unsafe {
        let t = MFCreateMediaType()?;
        let u32ler: [(&GUID, u32); 5] = [
            (&MF_MT_AUDIO_NUM_CHANNELS, 1),
            (&MF_MT_AUDIO_SAMPLES_PER_SECOND, HIZ as u32),
            (&MF_MT_AUDIO_BITS_PER_SAMPLE, 32),
            (&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4),
            (&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, HIZ as u32 * 4),
        ];
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)?;
        for (k, v) in u32ler {
            t.SetUINT32(k, v)?;
        }
        o.SetCurrentMediaType(ILK_SES, None, &t)?;
        // İstenen biçim gerçekten verildi mi?
        let g = o.GetCurrentMediaType(ILK_SES)?;
        if g.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)? != HIZ as u32 || g.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? != 1 {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        Ok(())
    }
}

/// Ogg/Opus (WhatsApp ve Telegram sesli mesajları). Windows bu türü tek başına açamaz.
/// Dosya bu türden değilse None.
fn opus_ile(yol: &Path, ver: Alici) -> Option<(bool, Result<(), String>)> {
    use opus_pure::{MAX_PACKET_SAMPLES, OggOpusReader, Trim};
    let mut d = std::fs::File::open(yol).ok()?;
    let mut bas = [0u8; 64];
    let n = d.read(&mut bas).ok()?;
    if !bas[..n].starts_with(b"OggS") || !bas[..n].windows(8).any(|p| p == b"OpusHead") {
        return None;
    }
    std::io::Seek::rewind(&mut d).ok()?;
    let mut verildi = false;
    let r = (|| -> opus_pure::Result<()> {
        let mut o = OggOpusReader::new(std::io::BufReader::new(d))?;
        let kanal = o.head().channel_count as usize;
        let mut c = o.head().decoder(HIZ as i32)?;
        let mut kirp = Trim::new(o.head(), HIZ as i32, kanal)?;
        let mut blok = vec![0f32; MAX_PACKET_SAMPLES * kanal];
        for p in o.packets() {
            let p = p?;
            let n = c.decode(&p.data, MAX_PACKET_SAMPLES, &mut blok)?;
            let tek: Vec<f32> = kirp.keep(&p, &blok[..n * kanal]).chunks_exact(kanal).map(|k| k.iter().sum::<f32>() / kanal as f32).collect();
            verildi = true;
            if !ver(&tek, None) {
                break;
            }
        }
        Ok(())
    })();
    Some((verildi, r.map_err(|e| format!("Dosyanın bir bölümü okunamadı: {e}"))))
}

/// Dönen bool: en az bir parça verildi mi (verildiyse ffmpeg ile baştan başlanmaz).
fn windows_ile(yol: &Path, ver: Alici) -> (bool, WinSonuc<()>) {
    let mut verildi = false;
    let r = sureksiz(|| unsafe {
        let o = MFCreateSourceReaderFromURL(&HSTRING::from(yol), None)?;
        o.SetStreamSelection(HEPSI, false)?;
        o.SetStreamSelection(ILK_SES, true)?;
        tur_ayarla(&o)?;
        let sure = o.GetPresentationAttribute(KAYNAK, &MF_PD_DURATION).ok().and_then(|p| u64::try_from(&p).ok()).filter(|s| *s > 0);
        loop {
            let (mut bayrak, mut zaman, mut ornek) = (0u32, 0i64, None);
            o.ReadSample(ILK_SES, 0, None, Some(&mut bayrak), Some(&mut zaman), Some(&mut ornek))?;
            if let Some(s) = ornek {
                let b = s.ConvertToContiguousBuffer()?;
                let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
                b.Lock(&mut p, None, Some(&mut n))?;
                let pcm: Vec<f32> = f32ler(std::slice::from_raw_parts(p, n as usize)).collect();
                b.Unlock()?;
                verildi = true;
                if !ver(&pcm, sure.map(|s| (zaman as f32 / s as f32).clamp(0.0, 1.0))) {
                    return Ok(());
                }
            }
            if bayrak & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(());
            }
            if bayrak & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0) as u32 != 0 && verildi {
                // Biçim ortada değişirse yeniden 16 kHz iste.
                tur_ayarla(&o)?;
            }
        }
    });
    (verildi, r)
}

fn f32ler(b: &[u8]) -> impl Iterator<Item = f32> + '_ {
    b.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn ffmpeg_ile(yol: &Path, ver: Alici) -> Result<(), String> {
    let mut c = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(yol)
        .args(["-vn", "-f", "f32le", "-ac", "1", "-ar", "16000", "-"])
        .creation_flags(PENCERESIZ)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Windows bu dosyayı açamadı. Dosya bozuk değilse ffmpeg kurarak yeniden dene (winget install Gyan.FFmpeg.Essentials).")?;
    let mut cikti = c.stdout.take().unwrap();
    let (mut kalan, mut tampon, mut verildi) = (vec![], vec![0u8; 1 << 16], false);
    loop {
        let n = cikti.read(&mut tampon).unwrap_or(0);
        if n == 0 {
            break;
        }
        kalan.extend_from_slice(&tampon[..n]);
        let tam = kalan.len() / 4 * 4;
        verildi = true;
        if !ver(&f32ler(&kalan[..tam]).collect::<Vec<_>>(), None) {
            let _ = c.kill();
            break;
        }
        kalan.drain(..tam);
    }
    let _ = c.wait();
    if verildi { Ok(()) } else { Err(ACILAMADI.into()) }
}

pub fn oku(yol: &Path, ver: Alici) -> Result<(), String> {
    std::fs::File::open(yol).map_err(|_| "Dosya bulunamadı ya da okuma izni yok.")?;
    match opus_ile(yol, ver) {
        Some((_, Ok(()))) => return Ok(()),
        Some((true, e)) => return e,
        _ => {}
    }
    match windows_ile(yol, ver) {
        (_, Ok(())) => Ok(()),
        (false, Err(e)) if e.code() == MF_E_INVALIDSTREAMNUMBER => Err("Dosyada ses yok.".into()),
        (false, Err(_)) => ffmpeg_ile(yol, ver),
        (true, Err(e)) => Err(format!("Dosyanın bir bölümü okunamadı: {}", e.message())),
    }
}

pub struct Sonuc {
    pub metin: String,
    pub srt: String,
    pub sure: f32,
}

/// Dosyayı okur ve çevirir. Okuma ayrı iş parçacığındadır ve sınırlı kuyrukla bekler; uzun dosya belleği doldurmaz.
pub fn cevir(yol: &Path, dil: &'static Dil, dur: &AtomicBool, mut ara: impl FnMut(&str, Option<f32>)) -> Result<Sonuc, String> {
    const PARCA: usize = HIZ * 5;
    let mut c = Ceviri::ac(dil)?;
    std::thread::scope(|is| {
        let (gonder, al) = sync_channel::<(Vec<f32>, Option<f32>)>(8);
        let okuyan = is.spawn(move || {
            let mut b = Vec::with_capacity(PARCA);
            let mut son = None;
            let r = oku(yol, &mut |x, ilerleme| {
                son = ilerleme;
                for d in x.chunks(PARCA) {
                    b.extend_from_slice(d);
                    if b.len() >= PARCA && gonder.send((std::mem::take(&mut b), ilerleme)).is_err() {
                        return false;
                    }
                }
                !dur.load(Ordering::Relaxed)
            });
            let _ = gonder.send((b, son));
            r
        });
        for (pcm, ilerleme) in al {
            if dur.load(Ordering::Relaxed) {
                break;
            }
            let m = c.ver(&pcm);
            ara(&m, ilerleme);
        }
        let r = okuyan.join().map_err(|_| "Beklenmeyen bir hata oluştu.")?;
        r?;
        if c.sure() == 0.0 && !dur.load(Ordering::Relaxed) {
            return Err("Dosyada ses yok.".into());
        }
        let (metin, srt) = c.bitir();
        Ok(Sonuc { metin, srt, sure: c.sure() })
    })
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::diller::turkce;

    /// testler/dosyalar.sh ile üretilen örnekler. Her biri yalnızca Windows çözücüsüyle ve ffmpeg ile ayrı denenir.
    #[test]
    fn dosya_turleri() {
        let k = Path::new("target/ornekler");
        let mut hepsi: Vec<_> = std::fs::read_dir(k).expect("önce testler/dosyalar.sh").map(|d| d.unwrap().path()).collect();
        hepsi.sort();
        for y in hepsi {
            let ad = y.file_name().unwrap().to_string_lossy().into_owned();
            let mut n = 0;
            let (_, r) = windows_ile(&y, &mut |x, _| { n += x.len(); true });
            let mut o = 0;
            let ro = opus_ile(&y, &mut |x, _| { o += x.len(); true });
            assert_eq!(ro.is_some(), ad.ends_with(".ogg") || ad.ends_with(".opus"));
            assert!(ro.is_none_or(|(_, r)| r.is_ok() && (o as f32 / 16000.0 - 8.7).abs() < 0.1), "{ad}: {o}");
            let mut f = 0;
            let rf = ffmpeg_ile(&y, &mut |x, _| { f += x.len(); true });
            println!("{ad}: windows {:.2} sn {:?} | ffmpeg {:.2} sn {rf:?}", n as f32 / 16000.0, r.map_err(|e| e.code()), f as f32 / 16000.0);
            let s = cevir(&y, turkce(), &AtomicBool::new(false), |_, _| {});
            match ad.split('.').next().unwrap() {
                "bozuk" | "sessizvideo" | "bos" => println!("   -> {}", s.err().expect("hata beklenir")),
                "sessiz" => assert_eq!(s.unwrap().metin, ""),
                _ => {
                    let s = s.unwrap();
                    assert!((s.sure - 8.7).abs() < 0.3, "{ad}: {}", s.sure);
                    assert!(s.metin.split_whitespace().count() > 5, "{ad}: {}", s.metin);
                    println!("   -> {}", s.metin);
                }
            }
        }
    }

    #[test]
    fn durdurulan_ceviri_biter() {
        let s = cevir(Path::new("target/ornekler/konusma.wav"), turkce(), &AtomicBool::new(true), |_, _| {}).unwrap();
        assert!(s.sure < 6.0);
    }

    /// Hız ölçümü: target/uzun.wav dosyasını çevirir (README'deki sayı).
    #[test]
    #[ignore]
    fn hiz() {
        for _ in 0..3 {
            let bas = std::time::Instant::now();
            let s = cevir(Path::new("target/uzun.wav"), turkce(), &AtomicBool::new(false), |_, _| {}).unwrap();
            let g = bas.elapsed().as_secs_f32();
            println!("{:.0} sn ses, {g:.1} sn, {:.0} kat", s.sure, s.sure / g);
        }
    }
}
