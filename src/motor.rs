//! Konuşma tanıma motoru. Programın geri kalanı tinyasr'ı yalnızca buradan tanır.
use crate::altyazi;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tinyasr::{Event, Files, Models, Session, Transcription, Word};

pub const HIZ: usize = tinyasr::SAMPLE_RATE as usize;

static ASR: &[u8] = include_bytes!("../veri/tr-az.tzf");
static VAD: &[u8] = include_bytes!("../veri/silero_vad.onnx");
static PARAGRAF: &[u8] = include_bytes!("../veri/tinypar.tpar");

/// Son kullanımdan bu kadar sonra model bellekten bırakılır; yeniden açılması ~0,2 sn sürer.
const BIRAKMA: Duration = Duration::from_secs(60);

/// Açık model ve kaç kez kullanıma verildiği.
static MODEL: Mutex<(Option<Arc<Models>>, u64)> = Mutex::new((None, 0));

fn kilit() -> MutexGuard<'static, (Option<Arc<Models>>, u64)> {
    MODEL.lock().unwrap_or_else(|e| e.into_inner())
}

/// Modeli kullanımda tutar; son kullanan bırakınca geri sayım başlar.
struct Kullanim(Arc<Models>);

impl Kullanim {
    fn al() -> Result<Self, String> {
        let mut k = kilit();
        k.1 += 1;
        if let Some(m) = &k.0 {
            return Ok(Kullanim(m.clone()));
        }
        let mut m = Models::load(Files { asr: ASR, vad: VAD }).map_err(|e| format!("Konuşma modeli açılamadı: {e}"))?;
        m.set_para(Some(PARAGRAF))?;
        m.set_threads(std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 4)));
        let m = Arc::new(m);
        k.0 = Some(m.clone());
        Ok(Kullanim(m))
    }

    /// Güvenlik: dönen başvuru yalnızca bu Kullanim yaşarken geçerlidir. Aşağıdaki yapılar
    /// onu Kullanim'dan önce bırakılan bir alanda tutar ve dışarı vermez.
    unsafe fn model(&self) -> &'static Models {
        unsafe { &*Arc::as_ptr(&self.0) }
    }
}

impl Drop for Kullanim {
    fn drop(&mut self) {
        let no = kilit().1;
        std::thread::spawn(move || {
            std::thread::sleep(BIRAKMA);
            let mut k = kilit();
            // Arada kullanılmadıysa ve şu an kullanan yoksa bırak.
            if k.1 == no && k.0.as_ref().is_some_and(|m| Arc::strong_count(m) == 1) {
                k.0 = None;
            }
        });
    }
}

/// Canlı konuşma. Oturum iş parçacıkları arasında taşınamaz; kullanan iş parçacığı kendi açar.
pub struct Canli {
    oturum: Session<'static>,
    kelimeler: Vec<Word>,
    /// Yalnızca sona eklenen kesin kelimeler: başka programa yazılan metin budur.
    duz: Vec<Word>,
    ornek: usize,
    /// En sonda: oturumdan sonra bırakılmalı.
    _kullanim: Kullanim,
}

#[derive(Debug, Default, Clone)]
pub struct CanliSonuc {
    pub metin: String,
    pub duz: String,
    /// Henüz kesinleşmeyen sözler; değişmediyse None.
    pub gecici: Option<String>,
    /// Yalnızca bitince dolar.
    pub srt: String,
}

impl Canli {
    pub fn ac() -> Result<Self, String> {
        let k = Kullanim::al()?;
        let oturum = Session::new(unsafe { k.model() }, "tr", Default::default())?;
        Ok(Canli { oturum, kelimeler: vec![], duz: vec![], ornek: 0, _kullanim: k })
    }

    pub fn ver(&mut self, pcm: &[f32], bitir: bool) -> CanliSonuc {
        self.ornek += pcm.len();
        let mut olaylar = self.oturum.push(pcm);
        if bitir {
            olaylar.extend(self.oturum.finish());
        }
        let mut s = CanliSonuc::default();
        for o in olaylar {
            match o {
                Event::Commit(w) => {
                    self.duz.extend(w.iter().filter(|k| !k.text.trim().is_empty()).cloned());
                    self.kelimeler.extend(w);
                }
                // Paragraflanmış son hâl: pencere ve SRT içindir, "duz" değişmez.
                Event::Replace(w) => self.kelimeler = w,
                Event::Partial { mut open, tail } => {
                    open.extend(tail);
                    s.gecici = Some(altyazi::metin(&open));
                }
                Event::Eou { .. } => {}
            }
        }
        s.metin = altyazi::metin(&self.kelimeler);
        s.duz = altyazi::metin(&self.duz);
        if bitir {
            s.srt = altyazi::srt(&self.kelimeler, self.ornek as f32 / HIZ as f32);
        }
        s
    }
}

/// Dosya çevirisi: ses parça parça verilir.
pub struct Ceviri {
    ceviri: Transcription<'static>,
    kelimeler: Vec<Word>,
    ornek: usize,
    /// En sonda: çeviriden sonra bırakılmalı.
    _kullanim: Kullanim,
}

impl Ceviri {
    pub fn ac() -> Result<Self, String> {
        let k = Kullanim::al()?;
        let ceviri = Transcription::new(unsafe { k.model() }, "tr", tinyasr::DEFAULT_BEAM)?;
        Ok(Ceviri { ceviri, kelimeler: vec![], ornek: 0, _kullanim: k })
    }

    fn topla(&mut self) -> String {
        while let Some(k) = self.ceviri.next() {
            self.kelimeler.extend(k);
        }
        altyazi::metin(&self.kelimeler)
    }

    pub fn ver(&mut self, pcm: &[f32]) -> String {
        self.ornek += pcm.len();
        self.ceviri.push(pcm);
        self.topla()
    }

    /// (metin, srt)
    pub fn bitir(&mut self) -> (String, String) {
        self.ceviri.finish();
        let m = self.topla();
        (m, altyazi::srt(&self.kelimeler, self.sure()))
    }

    pub fn sure(&self) -> f32 {
        self.ornek as f32 / HIZ as f32
    }
}

#[cfg(test)]
pub mod testler {
    use super::*;

    pub fn ornek() -> Vec<f32> {
        include_bytes!("../testler/ornek.pcm").chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
    }

    #[test]
    fn canli_ve_dosya_ayni_konusmayi_yazar() {
        let pcm = ornek();
        let mut c = Canli::ac().unwrap();
        let mut onceki = String::new();
        for p in pcm.chunks(3200) {
            let s = c.ver(p, false);
            assert!(s.duz.starts_with(&onceki), "kesin metin geri alınmaz");
            onceki = s.duz;
        }
        let son = c.ver(&[], true);
        assert!(son.duz.starts_with(&onceki));
        assert!(!son.duz.contains('\n'));
        let mut d = Ceviri::ac().unwrap();
        d.ver(&pcm);
        let (metin, srt) = d.bitir();
        println!("canlı: {}\ndosya: {metin}\n{srt}", son.duz);
        assert!(metin.split_whitespace().count() > 5);
        assert!(son.duz.split_whitespace().count().abs_diff(metin.split_whitespace().count()) <= 3);
        assert!(srt.starts_with("1\n00:00:0"));
    }

    #[test]
    fn sessizlikte_metin_cikmaz() {
        let mut c = Canli::ac().unwrap();
        assert_eq!(c.ver(&vec![0.0; HIZ * 3], true).duz, "");
    }
}
