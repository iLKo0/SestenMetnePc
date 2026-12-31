# SestenMetne PC

Windows için internetsiz sesle yazma. 73 dili tanır: Türkçe ve Azerbaycanca hazır gelir, ötekiler eklenebilir. Android'deki SestenMetne ile aynı konuşma motorunu kullanır.

## Kurulum
Windows 10 ya da 11 (64 bit) gerekir. [Son sürümden](https://github.com/iLKo0/SestenMetnePc/releases/latest) `SestenMetne.exe` dosyasını indirip aç. Program imzalı olmadığı için Windows "Bilgisayarınızı korudu" diyebilir: **Ek bilgi > Yine de çalıştır**.

## Kullanım
- `SestenMetne.exe` tek başına çalışır; kurulum ve ffmpeg gerekmez. İstediğin klasöre taşıyabilirsin.
- **Her programda sesle yazma:** Yazacağın yere tıkla, `Ctrl+Shift+Boşluk`'a bas ve konuş. Aynı kısayol ya da **Bitti** kaydı bitirir. `Esc` hemen durdurur; yazılmış olan silinmez. 30 saniye konuşmazsan kendisi biter.
- **Dosyadan metne:** Ses ya da video dosyasını seç veya pencereye bırak. Sonucu metin ya da SRT altyazı olarak kaydet.
- **Diller:** **Dil** düğmesinden (ya da saatin yanındaki simgeye sağ tıklayıp) dili seç. **Dil ekle ya da sil…** yeni dili bir kez indirir (30-40 MB); sonra o dil de internetsiz çalışır. Bazı diller aynı dosyada gelir ve birlikte silinir. Dil kendiliğinden algılanmaz.
- **Arayüz dili:** Program Türkçe, İngilizce, Almanca, Fransızca, İspanyolca, Rusça ve Azerbaycanca görünebilir. İlk açılışta Windows'un dili seçilir; **Dil > Arayüz dili** menüsünden değiştirebilirsin.
- Pencereyi kapatınca program saatin yanında bekler. Kısayolu pencerenin altındaki **Değiştir** düğmesinden ya da simgeye sağ tıklayıp değiştirebilirsin. Tamamen kapatmak için **Çıkış**'ı seç.
- Pencere Windows'un kendi öğeleriyle çizilir, tarayıcı (Edge) kullanılmaz. Konuşma modeli son kullanımdan 1 dakika sonra bellekten bırakılır.

## Kendi arayüz dilini ekle
1. **Dil > Arayüz dili > Kendi dilini ekle…** seçeneğine tıkla. Bir metin dosyası Not Defteri'nde açılır.
2. `_ad` satırına dilinin adını, `_kod` satırına kısa kodunu (`it`, `ku` gibi) yaz.
3. İki noktanın sağındaki metinleri çevirip kaydet. `{0}` ve `{1}` gibi işaretler aynen kalmalı.
4. Dilini aynı menüden seç. Dosyayı sonradan değiştirirsen yeniden seçmen yeterli.

Çevirmediğin ya da işareti bozulan metinler İngilizce görünür. Dosya okunamazsa menüde hatalı satırın numarası yazar. Dosyayı [konu açarak](https://github.com/iLKo0/SestenMetnePc/issues) gönderirsen programa eklenebilir. Sağdan sola yazılan dillerde metin görünür, pencere düzeni aynalanmaz.

Hazır çeviriler (Türkçe dışındakiler) anadili konuşan biri tarafından gözden geçirilmedi; düzeltmeler için dosyalar [`arayuz`](arayuz) klasöründedir.

## Bilinmesi gerekenler
- Yazı yalnızca başladığın pencereye gider. Başka pencereye geçersen bekler; dönmezsen kalan metin panoya konur.
- Windows'un şifre alanı olarak bildirdiği yerlere yazmaz. Yönetici olarak çalışan programlara yazmak için SestenMetne'yi de yönetici olarak aç.
- Windows'un tanımadığı nadir dosya türleri için ffmpeg kuruluysa kullanılır.
- Ses diske yazılmaz ve hiçbir yere gönderilmez. İnternet yalnızca sen dil eklerken, dil dosyasını GitHub'dan indirmek için kullanılır. Ayarlar ve eklenen diller `%LOCALAPPDATA%\SestenMetne` klasöründedir.
- "Windows ile başlat" exe'nin o anki yerini kaydeder; exe'yi taşırsan kutuyu yeniden işaretle.

## Doğruluk ve hız
tinyasr'ın kendi ölçümüne göre Türkçe kelime hata oranı (düşük olan daha iyi):

| Test kümesi | tinyasr | Google ML Kit | Apple Dikte |
|---|---|---|---|
| FLEURS | **%7,5** | %10,8 | %12,7 |
| Common Voice 17 | **%7,9** | %11,7 | %14,6 |

Kaynak: [tinyasr](https://github.com/dkaraush/tinyasr#models); öteki dillerin sayıları da oradadır. Bu sayılar modelin kendisine aittir, programda ayrıca ölçülmedi.

Programdaki hız ölçümünde AMD Ryzen 5 6600H işlemcili bir dizüstü, 5 dakikalık sesi yaklaşık 17 saniyede, yani kendi süresinden 18 kat hızlı çevirdi. Ekran kartı gerekmez.

**Sınırlar:** Yalnızca seçili dildeki konuşma çevrilir. Gürültülü kayıtlarda ve özel adlarda hata olabilir. Şifre alanlarında sesle yazma kapalıdır.

## Derleme
Rust (MSVC) gerekir.

    cargo build --release

Çıktı: `target\release\SestenMetne.exe`. Dağıtılacak exe için Git Bash'te `bash yayin.sh` kullan; exe'ye gömülen klasör yollarından kullanıcı adını siler.

Testler: `bash testler/dosyalar.sh` (ffmpeg ister), sonra `cargo test`. Mikrofonlu test: `cargo test -- --ignored`.
Geliştirme derlemesinde `SESTENMETNE_SES` ortam değişkeni, mikrofon yerine 16 bit 16 kHz ham ses dosyası verir; `SESTENMETNE_TEMA` (`acik`/`koyu`) temayı seçer.

## Lisans
SestenMetne [GPL-3.0-or-later](LICENSE) ile dağıtılır. Programı dağıtırsan kaynak kodunu da aynı lisansla vermen gerekir.

- [tinyasr](https://github.com/dkaraush/tinyasr) kaynak kodu (`tinyasr/`) ve sonradan indirilen dil modelleri: GPL-3.0-or-later ([`39021c5`](https://github.com/dkaraush/tinyasr/tree/39021c5372df3d311c9968583c60331e03ab097b) sürümü)
- Programın içindeki Türkçe-Azerbaycanca model ve paragraf modeli (tinypar): Apache-2.0 ([`c2e03f2`](https://github.com/dkaraush/tinyasr/tree/c2e03f2) sürümü)
- Modeller ağırlıklı olarak [YODAS v3](https://huggingface.co/datasets/espnet/yodas3) (CC BY 3.0) ile eğitilmiştir.
- [Silero VAD](https://github.com/snakers4/silero-vad): MIT
- Testlerdeki örnek ses: [FLEURS](https://huggingface.co/datasets/google/fleurs), CC BY 4.0
- Tüm bileşenler ve lisans metinleri: [LISANSLAR.txt](LISANSLAR.txt)

---

**English:** SestenMetne is a free, offline dictation program for Windows. It types what you say into any program and turns audio and video files into text or SRT subtitles in 73 languages. Speech is processed on your computer with [tinyasr](https://github.com/dkaraush/tinyasr); the internet is used only when you add a language. The interface comes in seven languages, and you can add your own from **Language > Interface language**.
