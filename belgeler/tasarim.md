# SestenMetne PC: tasarım ve plan (31.12.2026)

## Amaç
Android'deki SestenMetne'nin Windows karşılığı: her programda konuşarak yazma, ses/video dosyasını metne ve SRT'ye çevirme. İnternetsiz. Sürüm 2'den beri çok dilli.

## Yaklaşımlar
1. **Seçilen: Rust + küçük yerel pencere.** Aynı motor (tinyasr) doğrudan içinde, tek exe. Sürüm 1'de ekranı WebView2 (Edge) çiziyordu; bellek kullanımı yüzünden sürüm 2'de düz Win32 öğelerine geçildi.
2. Eski tarayıcılı sürümü genişletmek: siyah pencere ve ffmpeg şartı kalır, her yerde yazma yine baştan yapılır.
3. Electron/.NET: motora ayrıca köprü gerekir, daha büyük paket.

## Davranış
- `Ctrl+Shift+Space` (değiştirilebilir) sesle yazmayı başlatır ve bitirir. Baloncuk ekranın altında, odağı çalmadan açılır.
- Yalnızca kesinleşen sözler yazılır; geçici sözler baloncukta görünür. Satır sonu gönderilmez (mesajlaşmada Enter mesajı yollar).
- `Esc` hemen durdurur, yazılmış olan kalır. 30 sn sessizlikte biter.
- Yazı yalnızca başlanan pencereye gider. Başka pencereye geçilirse bekletilir; bitişte hâlâ başka yerdeyse panoya konur.
- Şifre alanında ve (program yönetici değilken) yönetici olarak çalışan programda başlamaz.
- Ana pencere: kayıt, dosya seç/sürükle bırak, durdur, Metin/SRT, Kopyala, Kaydet; açık/koyu tema.
- Kapatınca tepside bekler; tepsiden açılır ya da kapatılır. İkinci kez açılırsa var olan pencere gelir.
- Windows ile başlama isteğe bağlı, kapalı gelir.
- Dosyalar Media Foundation ile, olmazsa kuruluysa ffmpeg ile açılır.
- Ses diske yazılmaz, gönderilmez. İnternet yalnızca dil indirirken kullanılır.

## Diller (sürüm 2)
- Türkçe ve Azerbaycanca exe'nin içinde; ötekiler tinyasr'ın sabit bir sürümünden, `curl.exe` ile `%LOCALAPPDATA%\SestenMetne\diller` klasörüne iner. Geçici ada yazılır, açılıp denendikten sonra kullanılır.
- Bir dosyada birden çok dil olabilir: birlikte iner, birlikte silinir. Kullanılan dil silinirse Türkçeye dönülür.
- Dil iş başlarken sabitlenir; sürerken yapılan seçim sonraki işte geçerlidir. Kendiliğinden algılama yok.

## Arayüz dilleri (sürüm 2.1)
- Bütün metinler `arayuz/*.json` dosyalarındadır, kodda `soz("anahtar")` ile alınır. Test, kodda kullanılan anahtarlarla dosyaların aynı olduğunu denetler.
- Kullanıcının dosyaları `%LOCALAPPDATA%\SestenMetne\arayuz` klasöründedir ve aynı adlı hazır dilin önüne geçer. Eksik metin ya da uymayan `{0}` işareti İngilizceye döner.
- Konuşma dillerinin adları Windows'un ICU verisinden gelir; Türkçesi `diller.rs` içindedir.

## Pencere ve olaylar (sürüm 2)
- Pencereler ve iş parçacıkları yalnızca `Olay` bırakır, işi `main.rs` yapar. Haber iletisi iş parçacığına değil baloncuk penceresine gider; böylece menü açıkken de kaybolmaz.

## Dosyalar
| Dosya | İş |
|---|---|
| src/main.rs | olay döngüsü, iş akışı, tepsi, tek kopya |
| src/olay.rs | olay kuyruğu |
| src/motor.rs | gömülü model, canlı ve dosya çevirisi |
| src/altyazi.rs | metin ve SRT (Android ile aynı) |
| src/mikrofon.rs | WASAPI, 16 kHz mono |
| src/dinleyici.rs | mikrofon + motor iş parçacıkları |
| src/dosya.rs | ses/video açma |
| src/yazici.rs | başka programa yazma ve güvenlik denetimleri |
| src/balon.rs | odak almayan baloncuk |
| src/ayar.rs | ayarlar, Windows ile başlama |
| src/pencere.rs | ana pencere |
| src/dil_penceresi.rs | dil ekleme ve silme |
| src/arayuz.rs | arayüz dilleri |
| src/diller.rs | dil listesi, indirme, silme |
| src/gorunum.rs | renkler, yazı tipleri, düğme çizimi |

## Sıra ve sınama
1. Motor + altyazı + dosya: birim testler, örnek sesle uçtan uca test (wav, mp3, m4a, mp4, ogg/opus; sessiz ve bozuk dosya).
2. Dinleyici + yazıcı: yazılacak metin/boşluk/satır sonu testleri.
3. Ana pencere, tepsi, kısayol, baloncuk: gerçek pencerede deneme (Not Defteri'ne yazma).
