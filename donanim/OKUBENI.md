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
| `cekirdek.v` | ✅ | Sekiz gerçek `.flow` programı, bit-tam |
| `bellek.v` | ✅ | Adres kod çözücü, W^X, MMIO, zamanlayıcı, girdi |
| `uart_tx.v` | ✅ | 8N1, seri hat testbench'te çözülüyor |
| `ceky31.v` | ✅ | Uçtan uca: pinden çıkan bayt dizisi |
| Kesme birimi | ✅ | Ön alımlı çekirdek RTL'de koşuyor (aşağıda) |
| Arıza vektörleri | ✅ | Arıza görevi öldürüyor, makineyi değil |
| Girdi (`0xFE40..44`) | ✅ | Yıkıcı okuma birim testi + olay uykusu zinciri |
| `sd_spi.v` | ✅ | İlklendirme + CMD17, davranışsal kart modeline karşı |
| `disk_denetleyici.v` | ✅ | Sektör eşleme, DMA, `MESGUL` sözleşmesi |
| Diskten önyükleme | ✅ | Maske ROM makineyi SD karttan açıyor |
| Disk yazma (CMD24) | ⛔ | Yalnızca okuma taşındı |
| VPU / ağ | ⛔ | RTL'e taşınmadı |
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
tuzak_gorev RTL: komut 119806, dokulme 31386, dolma 31386, uart 47, cevrim 860777, tuzak 0
           -> altin modelle BIREBIR ayni
kod alani  kod_alani_tb: TAMAM -- kod siniri parametreye bagli (bekleme 0)
girdi      girdi_tb: TAMAM -- girdi yazmaclari (bekleme 0)
olay uykusu girdi_uyku_tb: TAMAM -- olay uykusu girdiyle uyaniyor (bekleme 0)
on alim    coklu_gorev_tb: TAMAM -- on alim pin seviyesinde dogrulandi
tuzak      tuzak_tb: TAMAM -- ariza vektoru pin seviyesinde dogrulandi
spi        sd_spi_tb: TAMAM -- SPI ilklendirme ve blok okuma
disk       disk_tb: TAMAM -- disk denetleyicisi ve DMA (bekleme 0)
onyukleme  onyukleme_tb: TAMAM -- SD karttan onyukleme (bekleme 0)
ceky31     ceky31_tb: TAMAM -- pinden cikan metin dogru
=== TAMAM: butun programlar altin modelle ayni ===
```

## Doğrulama neye dayanıyor?

Testbench'ler "makul bir CPU" sınamıyor; **öykünücünün 517 testle kilitli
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

## SD kart, DMA ve diskten önyükleme

`sd_spi.v` kartın SPI kipini yürütür, `disk_denetleyici.v` CekyFS sektörünü SD
bloğuna çevirir ve sonucu DMA ile RAM'e döker. `bellek.v` artık ikinci bir
istemci taşıyor: DMA çekirdekle aynı portu paylaşır ve önceliklidir.

**1 SD bloğu = 2 CekyFS sektörü.** Sektör 64 sözcük = 256 bayt, SDHC bloğu 512
bayt. `SD_blok = LBA >> 1`, `yarım = LBA & 1`; bloğun tamamı okunur, istenmeyen
yarısı atılır. Karttan kısmi blok okumanın yolu yok — CMD17 daima 512 bayt
getirir.

**Sözcük çözme baytta değil donanımda.** İmajdaki her sözcük 4 bayt küçük
uçludur ve 31 bite kırpılır; RTL bunu bir kaydırma yazmacıyla yapar ve
öykünücünün `imajdan` işlemiyle aynı sonucu verir. `disk_tb.v` bunu özellikle
sınar: desen imajının 31. sözcüğünde ham değerin bit 31'i kuruludur ve
kırpılmış gelmelidir.

### Atomik aktarımın sonu

Öykünücüde disk okuması `DISK_KOMUT` yazmasının **içinde** biter ve
`DISK_DURUM` hiçbir zaman 1 gözlenmez. Silikonda bir sektör ~8500 çevrim
sürüyor. İki yer bu varsayıma yaslanıyordu ve ikisi de düzeltildi:

- **Maske ROM** komuttan sonra doğrudan tampona bakıyordu. Artık her komutun
  ardından `DISK_DURUM`'un `MESGUL` bitini yokluyor (üç komut: `AL`,
  `TOPLA_S -1`, `SIFSA`). Öykünücüde döngü ilk turda çıktığı için davranış
  değişmedi; IPL 76 → 88 sözcük oldu (sınır 128).
- **`kutuphane/cekyfs.flow`** içindeki `fs_sektor_oku` komutu verip hemen
  dönüyordu. Artık bekliyor; sayaç olarak ölü `lba` parametresini yeniden
  kullanıyor, böylece pencere bütçesi büyümüyor.

### Açılışta kart henüz yok

Öykünücüde disk `ceky baslat` anında takılıdır; silikonda kart ~44 000
çevrimlik bir el sıkışmasından geçer ve işlemci o sırada çoktan koşar.
Kapasiteyi o pencerede 0 okuyan ROM "disk yok" deyip duruyordu. Çözüm
kapasiteyi uydurmak değil, doğruyu söylemek: **ilklendirme süren bir aygıt
meşguldür**, `DISK_DURUM` o pencerede 1 döner. ROM'un zaten sahip olduğu
yoklama kalıbı böylece kartın hazır olmasını da bekler. Kart gerçekten yoksa
SPI zaman aşımına girer, meşgul düşer, kapasite 0 okunur ve ROM `DISK_YOK`
dalına gider — öncekiyle aynı sonuç.

### Geri baskı iki yönlüdür

Sözcük tamamlandığında denetleyici DMA ister; yazılana kadar SPI hattı **bayt
sınırında** dondurulur (`sd_duraklat`). SD karta "biraz bekle" demenin başka
yolu yok ve bir bayt kaybetmek sektörü bozardı. Ters yönde de çalışır: DMA
belleği kullandığı çevrimde çekirdeğe `hazir` verilmez. `sd_spi_tb.v` ilkini
500 çevrimlik zorla duraklatmayla, `disk_tb.v` ikincisini 3 çevrimlik bellek
gecikmesi altında sınar.

### Uçtan uca: `onyukleme_tb.v`

Bu, zinciri birleştiren tek testtir. `kod_ram` ve `veri_ram` sıfırla başlar,
yalnızca `rom` doludur ve `GIRIS` maske ROM'un tabanını gösterir; kod ve veri
bölgelerini dolduran her sözcük gerçek SPI çevrimleriyle gelir. Programın
bastığı metin, öykünücünün aynı imajla bastığı metinle karşılaştırılır:

| Ölçüm | Öykünücü | RTL (bekleme 0) | RTL (bekleme 3) |
| --- | ---: | ---: | ---: |
| Çıktı | `SD:4950\nx:42\n` | aynı | aynı |
| Komut | 2 912 | 47 066 | 29 978 |
| Çevrim | — | 323 448 | 330 787 |

Komut sayısı karşılaştırılmaz ve karşılaştırılamaz: ROM'un yoklama döngüleri
öykünücüde ilk turda çıkar, RTL'de kartı bekleyerek döner. Bekleme 3'te sayının
**düşmesi** de bundandır — yoklama döngüsü yavaşladığı için aynı aktarım
süresinde daha az tur atıyor. Ölçülen şey çıktının ta kendisi: diskten gelen
458 kod + 253 veri sözcüğünden biri bile bozuk gelse program ya tuzak üretir ya
da başka bir şey basar.

## Arıza vektörleri

`cekirdek.v` dört arıza sınıfını artık `DUR` yerine vektöre gönderiyor:
geçersiz komut (1), bellek ihlali (2), sıfıra bölme (3), yığın taşması (4).
Vektör kurulu değilse `S_KESME_VEK_BEK` eski davranışı sürdürür — `vek_tuzak`
ile makine durur. Yani tuzak yordamı olmayan programlar için hiçbir şey
değişmedi ve `sina.sh`'nin bit-tam eşitliği bozulmadı.

İki ayrıntı IRQ0 yolundan ayrılıyor:

* `tahliye_yapilacak` artık `(vek_irq || vek_ariza) && tam_tahliye_izni`.
  IRQ0 komut sınırında gelir ve derinliği öngörülebilir; arıza **herhangi** bir
  derinlikte patlar. `tuzak_gorev.flow` konuğu dört yuva doluyken bilerek
  patlatıyor.
* Yeni bir yazmaç: `tuzak_sk` (0xFE0D) arızayı üreten komutun adresini taşır.
  `0xFE0E` ile karıştırılmamalı — orası `KDON`'un döneceği adrestir ve arıza
  yordamı için bir komut ileridedir.

`tuzak_tb.v` çıktı eşitliğinin ötesine geçer: vektör 3 hücresinin **dolaylı**
okunduğunu (adres pininde 3), vektör 5'in hiç tetiklenmediğini, yordamın
derinlik 0'da uyandığını, `tuzak` pininin bir kez bile kalkmadığını ve
`TUZAK_SK` ile çerçevenin `KESME_SK`'sinin farklı olduğunu ölçer. Ölçülen
değerler:

```
tuzak_tb: komut 119806, vektor3 1, vektor5 0, ariza 1, uart 47
          TUZAK_SK 40000f40, cerceve SK 40000f41, tuzak pini 0
```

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
    .GIRIS(31'h4000_0000),     // 0x4000_FF80 verilirse SD karttan acilir
    .VERI_BITI(17),            // 128 K sozcuk veri
    .KOD_BITI_SAY(15),         // 32 K sozcuk kod
    .DISK_SEKTOR_SAYISI(512)   // DISK_KAPASITE degeri
)
```

`GIRIS` maske ROM'un tabanını (`0x4000_FF80`) gösterirse makine gömülü
görüntüye hiç bakmaz, MicroSD yuvasındaki CekyFS imajından açılır. Bu durumda
`bellek.v` içindeki `rom` dizisinin de sentezde dolu olması gerekir.

Pin atamaları için bir `.cst` dosyası gerekir (`clk`, `rst_n`,
`uart_tx_pin`, `led[1:0]`, `sd_cs_n`, `sd_sck`, `sd_mosi`, `sd_miso`); kart
revizyonuna göre değiştiği için depoda tutulmuyor.

SPI hızı `SAAT_HZ`'den türetilir: ilklendirme ~397 kHz (şartname 100..400 kHz
ister), sonrasında yarım periyot bir çevrime iner ve hat 13,5 MHz'e çıkar.

### Kod alanı 32 K sözcük

`KOD_BITI_SAY` 14'ten 15'e çıkarıldı. Gerekçe masaüstünün kod haritasıdır:

```
0x0000  masaüstü çekirdeği (15 224 sözcük)
0x4000  diskten gelen konuklar          <- 16384: eski sınırın tam üstünde
0x5000  mikro-derleyicinin canlı kodu   <- 20480: eski sınırın dışında
0xFF80  maske ROM
```

14 bitte kod bölgesi 0..16383 idi, yani `kos <AD>` ile yüklenen bir konuk da
düzenleyicinin ürettiği canlı kod da RTL'de daha ilk erişimde aralık dışı
tuzağı üretirdi. Öykünücü bunu görmüyordu: orada kod bölgesi 65 536 sözcük
(`VARSAYILAN_KOD_BOYU`). 15 bit ikisini de içine alıyor ve iki gerçeklem aynı
haritayı taşıyor. `kod_alani_tb.v` bunu iki `bellek` örneğini (14 ve 15 bit)
yan yana koşturup ölçüyor — sınırın parametreye bağlı olduğunu, sabit bir
sayıya değil, doğrudan gösterir.

Maske ROM'un yeri değişmedi. `0x4000_FF80` her iki boyda da kod alanının
dışındadır ama `rom_mu` adres çözücüde sınır denetiminden **önce** gelir;
adresi öykünücüdeki `ROM_TABANI` ile ortak olduğu için zaten taşınamaz.

### Sentez ve BSRAM

**Sentez bu ortamda denenmedi** — Gowin EDA kurulu değil. Kaynak kullanımı,
yerleşim ve zamanlama kapanışı (`SAAT_HZ` gerçekten tutuyor mu) araç raporundan
okunmalıdır. `bolucu.v` 31 çevrimlik olduğu için kritik yol büyük olasılıkla
çarpmadadır; Gowin bunu DSP kaskadına eşler.

**Depodaki parametreler bir simülasyon yapılandırmasıdır, sentez hedefi
değil.** Aritmetik açık:

| Bölge | Sözcük | Bit |
| --- | ---: | ---: |
| Kod (`KOD_BITI_SAY = 15`) | 32 768 | 992 Kibit |
| Veri (`VERI_BITI = 17`) | 131 072 | 3 968 Kibit |
| **Toplam** | | **4 960 Kibit** |

Tang Nano 9K'nın (GW1NR-9) toplam BSRAM'i 468 Kibit'tir (26 × 18 Kibit), yani
gereken alanın onda biri. Bu, kod alanının büyütülmesiyle ortaya çıkmış yeni
bir sorun değil: 14 bitteyken bile kod tek başına 496 Kibit tutuyordu ve veri
bölgesi zaten sekiz kat aşıyordu. Karta gerçekten inilecekse iki yol var —
bölgeleri programın gerçek boyuna indirmek (`masa.flow` için 15 K sözcük kod +
kullandığı kadar veri) ya da yürütmeyi harici PSRAM'e taşımak. `BEKLEME`
parametresi ikincisinin gecikmesini zaten benzetiyor.

## Sonraki adımlar

1. **İç içe kesme.** Çerçeve tek derinliktir; `SISTEM` yordamı içinden
   `SISTEM` çağırmak tuzak üretir. Gerçek bir çerçeve yığını RAM'e
   serileştirmek ister — `BAGLAM_KAYDET` altyapısı zaten orada.
2. **Boru hattı.** Çok çevrimli FSM'nin üstüne 3 aşama. Aynı `sina.sh` altında
   yapılabilir: bit-tam eşitlik zaten kilitli, boru hattı onu bozmamalı.
3. **Disk yazma (CMD24).** Okuma taşındı, yazma taşınmadı: `DISK_KOMUT = 2`
   RTL'de `DISK_HATA` döner. Aynı DMA yolu ters yönde çalışır; eksik olan
   CMD24 ve veri yanıt jetonudur.
4. **Kapasiteyi karttan oku.** `DISK_KAPASITE` bugün bir parametredir; gerçek
   değer CMD9 ile CSD yazmacından gelir. Maske ROM bu yazmaca yalnızca "disk
   var mı" diye baktığı için açılış bundan etkilenmiyor.
5. **VPU.** Çerçeve tamponu ve HDMI/LCD sürücüsü; `masa.flow` o zaman gerçek
   ekranda koşar.
