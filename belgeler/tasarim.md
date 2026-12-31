# SestenMetne PC: tasarım ve plan (31.12.2026)

## Amaç
Android'deki SestenMetne'nin Windows karşılığı: her programda konuşarak yazma, ses/video dosyasını metne ve SRT'ye çevirme. İnternetsiz, yalnızca Türkçe.

## Yaklaşımlar
1. **Seçilen: Rust + küçük yerel pencere.** Aynı motor (tinyasr) doğrudan içinde; ekran WebView2 ile çizilir (Windows 11'de hazır). Tek exe.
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
- Ses diske yazılmaz, gönderilmez.

## Dosyalar
| Dosya | İş |
|---|---|
| src/main.rs | olay döngüsü, pencere, tepsi, kısayol, tek kopya |
| src/motor.rs | gömülü model, canlı ve dosya çevirisi |
| src/altyazi.rs | metin ve SRT (Android ile aynı) |
| src/mikrofon.rs | WASAPI, 16 kHz mono |
| src/dinleyici.rs | mikrofon + motor iş parçacıkları |
| src/dosya.rs | ses/video açma |
| src/yazici.rs | başka programa yazma ve güvenlik denetimleri |
| src/balon.rs | odak almayan baloncuk |
| src/ayar.rs | ayarlar, Windows ile başlama |
| src/sayfa.html | ana ekran |

## Sıra ve sınama
1. Motor + altyazı + dosya: birim testler, örnek sesle uçtan uca test (wav, mp3, m4a, mp4, ogg/opus; sessiz ve bozuk dosya).
2. Dinleyici + yazıcı: yazılacak metin/boşluk/satır sonu testleri.
3. Ana pencere, tepsi, kısayol, baloncuk: gerçek pencerede deneme (Not Defteri'ne yazma).
