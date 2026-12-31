# SestenMetne PC

Windows için internetsiz sesle yazma. 73 dili tanır: Türkçe ve Azerbaycanca hazır gelir, ötekiler eklenebilir. Android'deki SestenMetne ile aynı konuşma motorunu kullanır.

## Kullanım
- `SestenMetne.exe` tek başına çalışır; kurulum ve ffmpeg gerekmez. İstediğin klasöre taşıyabilirsin.
- **Her programda sesle yazma:** Yazacağın yere tıkla, `Ctrl+Shift+Boşluk`'a bas ve konuş. Aynı kısayol ya da **Bitti** kaydı bitirir. `Esc` hemen durdurur; yazılmış olan silinmez. 30 saniye konuşmazsan kendisi biter.
- **Dosyadan metne:** Ses ya da video dosyasını seç veya pencereye bırak. Sonucu metin ya da SRT altyazı olarak kaydet.
- **Diller:** **Dil** düğmesinden (ya da saatin yanındaki simgeye sağ tıklayıp) dili seç. **Dil ekle ya da sil…** yeni dili bir kez indirir (30-40 MB); sonra o dil de internetsiz çalışır. Bazı diller aynı dosyada gelir ve birlikte silinir. Dil kendiliğinden algılanmaz.
- Pencereyi kapatınca program saatin yanında bekler. Kısayolu pencerenin altındaki **Değiştir** düğmesinden ya da simgeye sağ tıklayıp değiştirebilirsin. Tamamen kapatmak için **Çıkış**'ı seç.
- Pencere Windows'un kendi öğeleriyle çizilir, tarayıcı (Edge) kullanılmaz. Konuşma modeli son kullanımdan 1 dakika sonra bellekten bırakılır.

## Bilinmesi gerekenler
- Yazı yalnızca başladığın pencereye gider. Başka pencereye geçersen bekler; dönmezsen kalan metin panoya konur.
- Windows'un şifre alanı olarak bildirdiği yerlere yazmaz. Yönetici olarak çalışan programlara yazmak için SestenMetne'yi de yönetici olarak aç.
- Windows'un tanımadığı nadir dosya türleri için ffmpeg kuruluysa kullanılır.
- Ses diske yazılmaz ve hiçbir yere gönderilmez. İnternet yalnızca sen dil eklerken, dil dosyasını GitHub'dan indirmek için kullanılır. Ayarlar ve eklenen diller `%LOCALAPPDATA%\SestenMetne` klasöründedir.
- "Windows ile başlat" exe'nin o anki yerini kaydeder; exe'yi taşırsan kutuyu yeniden işaretle.

## Derleme
Rust (MSVC) gerekir.

    cargo build --release

Çıktı: `target\release\SestenMetne.exe`

Testler: `bash testler/dosyalar.sh` (ffmpeg ister), sonra `cargo test`. Mikrofonlu test: `cargo test -- --ignored`.
Geliştirme derlemesinde `SESTENMETNE_SES` ortam değişkeni, mikrofon yerine 16 bit 16 kHz ham ses dosyası verir; `SESTENMETNE_TEMA` (`acik`/`koyu`) temayı seçer.

## Lisans
GPL-3.0 veya sonrası. Programı dağıtırsan kaynak kodunu da aynı lisansla vermen gerekir. Bileşenler: `LISANSLAR.txt`.
