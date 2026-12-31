//! Mikrofonu dinler ve motora verir. Ana pencere ile sesle yazma ortak kullanır.
//! Mikrofon, model açılırken de kaydeder; ilk sözler kaybolmaz.
use crate::diller::Dil;
use crate::mikrofon;
use crate::motor::{Canli, CanliSonuc, HIZ};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const SESSIZ: f32 = 0.0005;

pub enum Kaynak {
    Mikrofon,
    /// Hazır ses, gerçek hızında verilir (yalnızca sınama).
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    Hazir(Vec<f32>),
}

#[derive(Debug)]
pub enum DinleOlay {
    Seviye(f32),
    Ara(CanliSonuc),
    /// Sonuç, sesin uzunluğu (sn), varsa uyarı (mikrofon yarıda çıkarıldı).
    Bitti(CanliSonuc, f32, Option<String>),
    Hata(String),
}

pub struct Dinleyici {
    dur: Arc<AtomicBool>,
    iptal: Arc<AtomicBool>,
}

enum Parca {
    Ses(Vec<f32>),
    Son(Option<String>),
}

impl Dinleyici {
    /// `sessizlik`: bu süre yeni söz gelmezse kendiliğinden biter.
    pub fn basla(kaynak: Kaynak, dil: &'static Dil, sessizlik: Option<Duration>, bildir: impl Fn(DinleOlay) + Send + 'static) -> Self {
        let d = Dinleyici { dur: Default::default(), iptal: Default::default() };
        let (gonder, al) = channel();
        let dur = d.dur.clone();
        std::thread::spawn(move || {
            let mut ver = |p| drop(gonder.send(Parca::Ses(p)));
            let r = match kaynak {
                Kaynak::Mikrofon => mikrofon::oku(&dur, &mut ver),
                Kaynak::Hazir(pcm) => {
                    for p in pcm.chunks(HIZ / 10).take_while(|_| !dur.load(Ordering::Relaxed)) {
                        std::thread::sleep(Duration::from_millis(100));
                        ver(p.to_vec());
                    }
                    Ok(())
                }
            };
            let _ = gonder.send(Parca::Son(r.err()));
        });
        let (dur, iptal) = (d.dur.clone(), d.iptal.clone());
        std::thread::spawn(move || {
            let is = || -> Result<Option<DinleOlay>, String> {
                let mut c = Canli::ac(dil)?;
                let (mut ornek, mut tepe) = (0usize, 0f32);
                let (mut son_soz, mut son_an) = (String::new(), Instant::now());
                loop {
                    // Motor geride kalırsa bekleyenler birleşir.
                    let ilk = al.recv().map_err(|_| "Kayıt yarıda kesildi.")?;
                    let (mut pcm, mut son) = (vec![], None);
                    for p in std::iter::once(ilk).chain(al.try_iter()) {
                        match p {
                            Parca::Ses(s) => pcm.extend(s),
                            Parca::Son(h) => son = Some(h),
                        }
                    }
                    if iptal.load(Ordering::Relaxed) {
                        return Ok(None);
                    }
                    ornek += pcm.len();
                    tepe = pcm.iter().fold(tepe, |t, x| t.max(x.abs()));
                    if !pcm.is_empty() {
                        bildir(DinleOlay::Seviye((pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len() as f32).sqrt()));
                    }
                    let s = c.ver(&pcm, son.is_some());
                    if let Some(hata) = son {
                        if s.duz.is_empty() {
                            if let Some(h) = hata {
                                return Err(h);
                            }
                            if tepe < SESSIZ {
                                return Err("Mikrofondan ses gelmedi. Mikrofonun açık olduğunu ve Windows'taki mikrofon iznini kontrol et.".into());
                            }
                        }
                        return Ok(Some(DinleOlay::Bitti(s, ornek as f32 / HIZ as f32, hata)));
                    }
                    let soz = format!("{}{}", s.duz, s.gecici.as_deref().unwrap_or(""));
                    if s.gecici.is_some() && soz != son_soz {
                        (son_soz, son_an) = (soz, Instant::now());
                    }
                    if sessizlik.is_some_and(|k| son_an.elapsed() > k) {
                        dur.store(true, Ordering::Relaxed);
                    }
                    bildir(DinleOlay::Ara(s));
                }
            };
            let r = catch_unwind(AssertUnwindSafe(is)).unwrap_or_else(|_| Err("Konuşma tanıma beklenmedik biçimde durdu.".into()));
            dur.store(true, Ordering::Relaxed);
            if !iptal.load(Ordering::Relaxed) {
                match r {
                    Ok(Some(o)) => bildir(o),
                    Ok(None) => {}
                    Err(e) => bildir(DinleOlay::Hata(e)),
                }
            }
        });
        d
    }

    /// Kaydı bitirir; son sözler yazılır.
    pub fn bitir(&self) {
        self.dur.store(true, Ordering::Relaxed);
    }

    /// Hemen keser; bundan sonra olay gelmez.
    pub fn iptal(&self) {
        self.iptal.store(true, Ordering::Relaxed);
        self.bitir();
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::diller::turkce;

    #[test]
    fn hazir_ses_bitirilince_sonuc_gelir() {
        let (g, a) = channel();
        let _d = Dinleyici::basla(Kaynak::Hazir(crate::motor::testler::ornek()), turkce(), None, move |o| drop(g.send(o)));
        let son = a.iter().last().unwrap();
        let DinleOlay::Bitti(s, sure, None) = son else { panic!("{son:?}") };
        assert!(s.duz.starts_with("Bilim insanları") && (sure - 8.7).abs() < 0.1);
    }

    #[test]
    fn iptalden_sonra_olay_gelmez() {
        let (g, a) = channel();
        let d = Dinleyici::basla(Kaynak::Hazir(crate::motor::testler::ornek()), turkce(), None, move |o| drop(g.send(o)));
        std::thread::sleep(Duration::from_millis(500));
        d.iptal();
        assert!(!a.iter().any(|o| matches!(o, DinleOlay::Bitti(..) | DinleOlay::Hata(_))));
    }

    #[test]
    fn sessizlikte_kendi_biter() {
        let (g, a) = channel();
        let bas = Instant::now();
        let _d = Dinleyici::basla(Kaynak::Hazir(vec![0.0; HIZ * 20]), turkce(), Some(Duration::from_secs(1)), move |o| drop(g.send(o)));
        assert!(matches!(a.iter().last(), Some(DinleOlay::Hata(_))));
        assert!(bas.elapsed() < Duration::from_secs(8));
    }
}
