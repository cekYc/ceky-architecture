# CEKY-31 RTL

Öykünücünün donanım karşılığı: Verilog-2001 modülleri, Icarus Verilog ile
simüle edilir, Tang Nano (Gowin EDA) hedeflenir.

Tasarım sözleşmesi ve plandaki çelişkilerin çözümü:
[../DONANIM_PLANI.md](../DONANIM_PLANI.md).

## Durum

| Modül | Durum | Doğrulama |
| --- | --- | --- |
| `pencere.v` | ✅ | Dökülme/dolma dahil birim testi |
| `alu.v` + `bolucu.v` | ✅ | **3 757 altın model vektörü**, 0 hata |
| `cekirdek.v` | ✅ | Yedi gerçek `.flow` programı, bit-tam |
| `bellek.v` | ✅ | Adres kod çözücü, W^X, MMIO, zamanlayıcı, girdi |
| `uart_tx.v` | ✅ | 8N1, seri hat testbench'te çözülüyor |
| `ceky31.v` | ✅ | Uçtan uca: pinden çıkan bayt dizisi |
| Kesme birimi | ✅ | Ön alımlı çekirdek RTL'de koşuyor (aşağıda) |
| Girdi (`0xFE40..44`) | ✅ | Yıkıcı okuma birim testi + olay uykusu zinciri |
| Disk / VPU / ağ | ⛔ | RTL'e taşınmadı |
| Boru hattı | ⛔ | Çok çevrimli FSM (gerekçe: `cekirdek.v` başlığı) |

## Kesme birimi ve ön alımlı çizelgeleme

`cekirdek.v` artık `KES_AC`/`KES_KAP`, IRQ0 gönderimi, `SISTEM`, `KDON`,
vektör 5 (görev bitişi) ve `BAGLAM_KAYDET`/`BAGLAM_YUKLE` bağlam
serileştirmesini yürütüyor. `bellek.v` zamanlayıcı bloğunu (`0xFE50..0xFE52`)
kesme çerçevesi penceresini (`0xFE0E`/`0xFE0F`) ve girdi bloğunu
(`0xFE40..0xFE44`) taşıyor.

**Sayaç çevrim değil komut sayar.** `komut_bitti` darbesi çekirdekten gelir.
Çevrim tabanlı bir zamanlayıcı eşdeğerliği imkânsız kılardı: aynı program
öykünücüde ve RTL'de farklı çevrim sayısında koşar, dolayısıyla farklı yerde
kesilirdi. Ölçüm bunu doğruluyor — 3 çevrimlik bellek gecikmesiyle
`coklu_gorev` 1 069 022 yerine 1 633 190 çevrim sürüyor ama **aynı 174 476
komutu** yürütüyor ve aynı 141 baytı basıyor.

**Dökülme ve dönüş yığını kopyalanmaz, taşınır.** Öykünücünün kesme çerçevesi
dökülmüş sözcükleri ve dönüş adreslerini bir `Vec`'e kopyalar; RTL'de 256
dönüş + 3 584 dökülme sözcüğü için gölge yazmaç yok. İkisi de bir taban
göstergesiyle yeniden konumlandırılır:

```
tahliye:  taban += sayac;  sayac = 0
KDON:     taban, sayac cerceveden geri
```

Kesme yordamı böylece kesilen görevin verisinin **üstüne** değil **ardına**
yazar. Görünür tek fark: yordam koşarken dökülme kapasitesi kesilen görevin
işgali kadar azdır — fiziksel gerçeğe öykünücüden daha yakın.

**Çerçeve tek derinliktir.** Öykünücü 32 çerçeve yığar; burada bir tane var ve
iç içe kesme tuzak üretir. IRQ gönderimi `IE`'yi kapattığı için iç içe kesme
yalnızca yordam içinden `SISTEM`/vektör 5 ile olabilir; çizelgeleyici ikisini
de yapmaz.

**Bilinen sınır:** `BAGLAM_YUKLE`'den sonra `BAGLAM_KAYDET` tanımsızdır.
Yükleme, dökülme ve dönüş sözcüklerini hemen taşımaz (taşısaydı kesme
yordamının kendi bölgesini ezerdi); onları `KDON` sırasında getirir.
Çizelgeleyici zaten önce kaydedip sonra yüklüyor.

## Kurulum

```bash
pacman -S mingw-w64-x86_64-iverilog        # msys2
```

## Koşturma

Program görüntüleri ve beklenen çıktılar **öykünücüden** üretilir — testbench
beklenen değerleri kendi hesaplamaz:

```bash
cd ..
cargo test --lib donanim_vektor -- --ignored --nocapture       # ALU vektorleri
cargo test --lib program_goruntulerini_uret -- --ignored --nocapture
cd donanim
./sina.sh          # tum sinamalar
./sina.sh 3        # 3 cevrim bellek gecikmesiyle (duraklatma agi)
./kos.sh dokulme   # tek program
```

Beklenen çıktı:

```
=== RTL <-> altin model (bellek beklemesi: 0 cevrim) ===
pencere_tb: TAMAM
alu_tb: 3757 vektor, 0 hata -- TAMAM
tam_akis   RTL: komut 34, dokulme 0, dolma 0, uart 3, cevrim 203, tuzak 0
           -> altin modelle BIREBIR ayni
divmod     RTL: komut 48, dokulme 0, dolma 0, uart 1, cevrim 363, tuzak 0
           -> altin modelle BIREBIR ayni
dokulme    RTL: komut 3247, dokulme 814, dolma 814, uart 3, cevrim 22347, tuzak 0
           -> altin modelle BIREBIR ayni
demo       RTL: komut 1224, dokulme 0, dolma 0, uart 29, cevrim 8577, tuzak 0
           -> altin modelle BIREBIR ayni
coklu_gorev RTL: komut 174476, dokulme 280, dolma 280, uart 141, cevrim 1069022, tuzak 0
           -> altin modelle BIREBIR ayni
kesme      RTL: komut 16084, dokulme 293, dolma 293, uart 72, cevrim 96747, tuzak 0
           -> altin modelle BIREBIR ayni
uyuyan_gorev RTL: komut 353655, dokulme 520, dolma 520, uart 29, cevrim 2164856, tuzak 0
           -> altin modelle BIREBIR ayni
girdi      girdi_tb: TAMAM -- girdi yazmaclari (bekleme 0)
olay uykusu girdi_uyku_tb: TAMAM -- olay uykusu girdiyle uyaniyor (bekleme 0)
on alim    coklu_gorev_tb: TAMAM -- on alim pin seviyesinde dogrulandi
ceky31     ceky31_tb: TAMAM -- pinden cikan metin dogru
=== TAMAM: butun programlar altin modelle ayni ===
```

## Doğrulama neye dayanıyor?

Testbench'ler "makul bir CPU" sınamıyor; **öykünücünün 453 testle kilitli
davranışını** sınıyor:

- `alu_vektor.txt`: 13 işleç × 17 işlenen² = 3 757 satır, hepsi öykünücü
  koşturularak üretildi. Sınır değerler dâhil: `2^30-1`, `-2^30`, `-1`,
  kaydırma doyurması, `-2^30 / -1` taşması.
- `<program>_kod.hex` / `_veri.hex`: `ceky derle-flow` çıktısının ta kendisi.
- `<program>_beklenen.txt`: aynı ikilinin öykünücüdeki koşusu — komut sayısı,
  dökülme, dolma ve UART metni.

En sıkı iki sınama:

`dokulme` — özyinelemeli `fib(10)` pencereyi sürekli taşırıyor ve RTL **814
dökülme / 814 dolma** üretiyor, öykünücüyle rakam rakam aynı. Dairesel
pencerenin, dökülme durum makinesinin ve dolma sırasının bit düzeyinde doğru
olduğunu gösterir.

`coklu_gorev` — üç görevli ön alımlı çizelgeleyici. RTL 174 476 komut yürütüp
141 baytı **NUL glifine kadar** aynı basıyor. O NUL bir kaza değil: paylaşılan
günlükte kilit olmadığı için ön alım iki satırın arasına düşüyor ve bir yuva
hiç yazılmadan atlanıyor. RTL ile öykünücünün aynı yarışı aynı yerde
kaybetmesi, ikisinin komut komut aynı yerde kesildiğinin kanıtı.

`coklu_gorev_tb.v` ayrıca **nasıl** vardığını sınar — çıktı eşitliği "doğru
sonuç" der, bu testbench "doğru yoldan" der:

| Denetim | Ölçülen |
| --- | --- |
| IRQ0 gönderimi | 71 (altın modelin adım–komut farkı kadar) |
| Vektör 16 dolaylı okuması | 71 (her gönderimde bir) |
| Vektör 5 (görev bitişi) | 2 (iki görev de en dış çerçeveden döndü) |
| `BAGLAM_KAYDET` / `BAGLAM_YUKLE` | 71 / 73 |
| Tahliyeli gönderimde derinlik | 71 ölçüm, **0 ihlal** |
| UART'ta `A`↔`B` değişimi | 44 |

`kesme` — çizelgeleyicinin uğramadığı yolları kapatan yönlendirilmiş program
(`tb/kesme.flow`): kesme çerçevesi penceresinin (`0xFE0E`/`0xFE0F`) çerçeve
yokken 0, gönderimde dolu, `KDON`'dan sonra yine 0 dönmesi; tahliye biti
**kapalıyken** gönderim (bayrak bit 1 düşük, kesilen derinlik alanı dolu); ve
vektör hücresi silindiğinde kalkan IRQ'ların düşürülmesi — makine takılmıyor,
yordam bir kez bile koşmuyor.

`uyuyan_gorev` — gönüllü askıya alma. Görev durumu yediye çıktıktan sonra
eklendi: uyku bütçesinin düşülmesi, uyandırma taraması ve bekleyen görevin
atlanması RTL'de de aynı sonucu veriyor (353 655 komut). Öncelik taraması ve
yaşlandırma da aynı yolda koşuyor.

**Girdi aygitlari (`0xFE40..0xFE44`).** Fare konumu ve düğmeleri seviye,
klavye 16 gliflik bir FIFO. İki okuma yıkıcıdır ve etkileri istek kenarına
değil, `hazir` üretilen çevrime bağlı: `0xFE43` en eski glifi düşürür,
`0xFE44` fare mandalını temizler. Bekleme çevrimlerinde istek birkaç çevrim
yüksek kalıyor; temizlik istek kenarına bağlansaydı olay vaktinden önce
yenirdi. `0xFE44` bit 0 (klavye hazır) seviye duyarlıdır — `0xFE44` okumak
tuşu düşürmez.

`girdi_tb.v` bu sözleşmeyi çekirdeksiz sınar (`bellek.v` doğrudan sürülür),
`girdi_uyku_tb.v` ise zinciri: görev uyur → çizelgeleyici `0xFE44`'ü yoklar →
pinden olay gelir → görev derhal HAZIR olur. Uyarıcının zamanlaması sabit bir
çevrim sayısına değil, **`0xFE44` okumasının görülmesine** bağlı; o okuma
yalnızca girdi bekleyen bir görev varken oluştuğu için test bekleme
çevrimlerinden bağımsız çalışıyor.

Bu ikisinde altın model karşılaştırması yok, çünkü öykünücüde girdi
sürülmüyor: `girdi_uyku.flow` orada tavan süreyle, **8 706 346** komutta
uyanıyor (üretilen `girdi_uyku_beklenen.txt` bunu kaydeder; canlı bir
beklenti değildir). RTL'de olay pinden geldiği için aynı program **18 343**
komutta bitiyor — 475 kat fark. Testbench'in `dongu < 100000` denetimi tam
olarak bunu kilitler: program bu kadar erken bitiyorsa uyanma zaman
aşımından değil, olaydan gelmiştir.

RTL'de WNIC yok ve `DISK_DURUM` 0 döner — öykünücüdeki boş aygıt
davranışıyla aynı, dolayısıyla iki gerçeklem aynı anda uyanıyor.

**Sınanmayan hata yolları.** Şunlar uygulandı ama hiçbir program onlardan
geçmiyor: `SISTEM` (vektör 32; `.flow` dilinde karşılığı yok), iç içe kesme
tuzağı, çerçevesiz `KDON` tuzağı, `BAGLAM_KAYDET`'in yedekleme alanı taşma
denetimleri ve bellek hatası altında serileştirme.

Bellek gecikmesi (`./sina.sh 3`) çevrim sayısını değiştiriyor (22 347 →
36 987; `coklu_gorev` 1 069 022 → 1 633 190) ama sonuçları değiştirmiyor:
duraklatma ağı çalışıyor ve zamanlayıcı komut saydığı için kesme noktası
kaymıyor.

## Tang Nano'ya sentez

`ceky31.v` üst modüldür. Program görüntüsü `+define+KOD_DOSYA=...` ile
belleğe gömülür; Gowin EDA bunu BRAM ilk değeri olarak işler.

```
ceky31 #(
    .SAAT_HZ(27_000_000),      // Tang Nano 9K kristali
    .BAUD(115_200),
    .GIRIS(31'h4000_0000),
    .VERI_BITI(17),            // 128 K sozcuk veri
    .KOD_BITI_SAY(14)          // 16 K sozcuk kod
)
```

Pin atamaları için bir `.cst` dosyası gerekir (`clk`, `rst_n`,
`uart_tx_pin`, `led[1:0]`); kart revizyonuna göre değiştiği için depoda
tutulmuyor.

**Sentez bu ortamda denenmedi** — Gowin EDA kurulu değil. Kaynak kullanımı,
yerleşim ve zamanlama kapanışı (`SAAT_HZ` gerçekten tutuyor mu) araç raporundan
okunmalıdır. `bolucu.v` 31 çevrimlik olduğu için kritik yol büyük olasılıkla
çarpmadadır; Gowin bunu DSP kaskadına eşler.

## Sonraki adımlar

1. **İç içe kesme.** Çerçeve tek derinliktir; `SISTEM` yordamı içinden
   `SISTEM` çağırmak tuzak üretir. Gerçek bir çerçeve yığını RAM'e
   serileştirmek ister — `BAGLAM_KAYDET` altyapısı zaten orada.
2. **Boru hattı.** Çok çevrimli FSM'nin üstüne 3 aşama. Aynı `sina.sh` altında
   yapılabilir: bit-tam eşitlik zaten kilitli, boru hattı onu bozmamalı.
3. **Disk + maske ROM.** Diskten önyükleme (`ceky baslat`) RTL'e taşınırsa
   `SIFIRLAMA_SK` gerçekten ROM'u gösterebilir.
4. **VPU.** Çerçeve tamponu ve HDMI/LCD sürücüsü; `masa.flow` o zaman gerçek
   ekranda koşar.
