# CEKY-31 — Teknik Rapor v2.1

**31 bitlik pencereli yığın işlemcisinden özerk, pencereli, ağ bağlantılı,
ön alımlı çok görevli bir işletim sistemine.**

Bu belge projenin bugünkü hâlini ve oraya nasıl gelindiğini özetler. Ayrıntılı
gerekçeler — 238 karar kaydının tam metni — [README.md](README.md) içindedir;
bu rapor onları gruplayıp aralarındaki bağı kurar. v1.0 raporu
([RAPOR.md](RAPOR.md)) ilk 90 kararın anlık görüntüsüdür ve tarihsel kayıt
olarak duruyor.

---

## 1. Bugün elimizde ne var?

| Ölçüt | Değer |
| --- | ---: |
| Karar kaydı (ADR) | 238 |
| Rust kaynağı | 23 737 satır (39 dosya) |
| `.flow` kaynağı | 5 064 satır |
| `.ceky` montaj örnekleri | 508 satır |
| Verilog (RTL + testbench) | 5 005 satır |
| Test | 517 birim/entegrasyon + 1 doküman testi |
| Bağımlılıksız çekirdek | `--no-default-features`: 497 test, sıfır bağımlılık |
| Komut kümesi | 32 opcode |
| MMIO yazmacı | 48 |
| Masaüstü çekirdeği | 14 344 sözcük |
| Maske ROM (IPL) | 76 sözcük |
| Bağlam geçişi | 463 komut (bekleyen görev yokken) |

Makine `ceky baslat sistem.img` ile **ana bilgisayarın belleğe hiçbir
müdahalesi olmadan** açılıyor: maske ROM diski okuyor, işletim sistemini DMA
ile getiriyor, denetimi devrediyor. Açılan masaüstünde sürüklenebilir
pencereler, bir mini terminal (`yard`, `sil`, `bilg`, `topl`, `renk`,
`kos <AD>`, `get <URL>`), diskten program yükleyen bir yükleyici, bellekte
derleyip çalıştıran bir canlı kod düzenleyicisi ve sözcük tabanlı bir ağ kartı
var.

Disk artık düz değil: **CekyFS** zincirli tahsis, alt dizinler ve parçalanma
taşıyor. Masaüstü de düz bir döngü değil: `kos` ile yüklenen program **ayrı bir
görev** olarak koşuyor ve zamanlayıcı kesmesi masaüstüyle arasında gidip
geliyor. Ekran donmuyor — konuk hesaplarken pencereler çizilmeye devam
ediyor.

Bağımlılıklar isteğe bağlıdır ve hiçbiri çekirdekte değildir:
`ratatui`/`crossterm` yalnızca `ceky izle` hata ayıklayıcısı, `minifb` yalnızca
VPU penceresi içindir. Ağ sürücüsü bile saf `std::net`'tir.

---

## 2. Mimarinin merkezindeki gerilim

Her şey iki karardan türedi:

1. **Sözcük 31 bittir.** Bit 30 kod bölgesini işaretler, kalan 30 bit ofsettir.
   Bu, sözcüğe 4 adet **7 bitlik** glif sığdırma zorunluluğunu doğurdu: 8 bitlik
   paketleme 31 bite sığmazdı (4 × 8 = 32), 7 bitlik ise 28 bit tutar. Metin,
   dosya adları, URL'ler, terminal satırları
   ve derleyici sabitleri hep **4 glif/sözcük** paketli.

2. **Yığın penceresi 8 yuvadır.** `Yk` alanı 3 bittir, dolayısıyla `Y8`
   adreslenemez. Pencere dolduğunda donanım RAM'e döker (spill) ve geri çeker
   (fill).

İkincisi projenin *tekrar eden* gerilimi oldu: **pencere küresel bir
kaynaktır.** Çağrılan bir akışın çerçevesi, çağıranın canlı yuvalarının
üstüne biner. Bu yüzden "şu fonksiyon 5 yuva kullanıyor, 8'e sığar" cümlesi
tek başına hiçbir şey söylemez — önemli olan çağrı zinciri boyunca **birikmiş**
derinliktir.

Bu tek gerçek, birbirinden bağımsız görünen şu kararların hepsini üretti:

- Bütçe denetiminin fonksiyon başına değil **çağrı grafiği üzerinden**
  yapılması (karar 78). Fonksiyon başına denetim `collatz_opt` için
  "8/8, dökülme yok" diyordu; program koşarken **89 063** kez döküyordu.
- Otomatik çerçeve tahliyesi: pencereye sığmayan akışın **bütün** değişkenleri
  `@data`'ya taşınır, karma yerleşim denendi ve yetmedi (karar 86).
- `kos` komutunun klavye işleyicisinden **ana döngüye** ertelenmesi
  (karar 120). Klavye zinciri dört kademe derindi; trambolin anında ölçülen
  derinlik **8**'di, konuğa yuva kalmıyordu ve `collatz_opt` **7 138** sözcük
  döküyordu. Ana döngüden çağrıldığında derinlik **3**, dökülme **0**.
- Maske ROM'un pencereyi **boşaltarak** devretmesi (karar 135).
- Canlı kod üretecinin sonucu `Y0`'da değil bir bellek hücresinde döndürmesi
  (karar 137): trambolinin sözleşmesi "pencereyi bulduğun gibi bırak"tır.

---

## 3. Yolculuk: yedi katman

### 3.1 Donanım çekirdeği

31-bit sözcük, 8 yuvalı dairesel pencere, ayrı dönüş yığını, 32 opcode.
`CAGIR` dönüş adresini pencereye değil **ayrı bir yığına** iter — bu ayrım
sonradan her şeyi kolaylaştırdı: pencere yalnızca canlı değişkenleri taşıyor.

Kesmeler vektör **indeksleriyle** çalışır (`VEKTOR_IRQ0 = 16`, IRQ *n* →
vektör 16 + *n*), bağlam serileştirme `BAGLAM_KAYDET`/`BAGLAM_YUKLE`
yazmaçlarıyla donanımdadır. `mini_os.ceky` bunun üstünde zaman dilimli iki
görevli bir çekirdek koşturuyor.

### 3.2 `.flow` dili ve kod üreteci

`flow` / `entry` / `guard…else` / `loop` / `alloc … in @data` / `~>` / `<~`.
Tip kafesi `glyph`(7) < `half`(15) < `imm`(22) < `cell`(31); `pack` ve `fixed`
kafesin dışında.

İki öncelik kararı gerçek hatalara mal oldu ve ikisi de belgelendi:

- **`&`, `==`'den gevşektir.** `(desen >> i) & 1 == 0` ifadesi
  `x & (1 == 0)` = 0 diye ayrıştı; bütün glifler dolu blok olarak çizildi.
  "Beyaz piksel var mı" sorusu bunu yakalayamazdı — kareyi ASCII'ye dökmek
  yakaladı. Testler artık glif **içindeki boş** pikselleri de sınıyor.
- **`as` dilin en gevşek işlecidir.** `ad != ("yard" as pack) as cell`
  ifadesi `(ad != pack) as cell` diye ayrıştı.

Kod üreteci soyut çerçeve (`Vec<Yuva>`) kullanır, yazmaç ayırma yapmaz;
peephole eniyilemesi sabit noktaya kadar (en çok 10 geçiş) koşar ve koşulları
`KARS` sonucuna doğrudan dallanarak birleştirir (`0/1`'e dönüştürme yok).

### 3.3 Pencere bütçesi: dökülmeyle savaş

Bu, projenin en çok ölçüm yapılan alanı.

`ornekler/bench.flow` iki uç iş yükünü koşturuyor:

| İş yükü | Komut | Dökülme | Spill/Op |
| --- | ---: | ---: | ---: |
| Özyinelemeli `fib(18)` | 133 775 | 37 485 | %28,0 |
| `collatz(1..500)` | 1 008 188 | **0** | %0,0 |

Fark algoritmik değil **yerleşimsel**: birincisinde her katman çağıranın
yerellerini aşağı itiyor, ikincisinde tüm durum beş yuvada kalıyor.

`--taban-pencere N` bayrağı "tabanda N yuva çağıranın" demektir: derleyici
çağrı zinciri boyunca `8 − N` yuvayı aşan her akışı **derleme zamanında**
reddeder. Sıfır dökülme böylece bir çalışma zamanı gözlemi değil, derleyici
sözü hâline geldi.

En büyük kanıt standart kütüphanenin kendisi: `--taban-pencere 4` ile
derlendiğinde `print_int`, `read_line`, `print_str` gibi yordamların tamamı
`@data` çerçevesine tahliye ediliyor ve zincir tam **4 + 4 = 8/8**'de kapanıyor
— kabuğun altında koşarken `SAYAC_DOKULME` sıfır. Aynı programın bütçesiz
derlenmiş hâlinin döktüğünü ayrı bir test kilitliyor.

### 3.4 Depolama, W^X ve dinamik yükleme

`SK` yalnızca kod bölgesinde gezebilir, ama diskten gelen program oraya
yazılmak zorundadır. Çözüm `KOD_YAZMA_IZNI` (`0xFE15`): çekirdek izni açar,
DMA aktarımını yapar, izni kapatır. İzin kapalıyken hem `YAZ` hem DMA
`FaultKind::WriteToCode` üretir.

Dolaylı çağrı için komut kümesinde bir şey yoktu (`CAGIR` hedefi 22 bitlik
gömülü sabittir). Derleyiciye `kod_cagir` gömülü akışı eklendi: kodun sonundaki
`__kod_cagir_trambolin`'deki `CAGIR 0` komutunun hedef alanı çalışma zamanında
yamalanıyor (izin yine açılıp hemen kapanıyor).

### 3.5 Grafik ve pencereli masaüstü

VPU 31-bit pikselle çalışır: 10-10-10 renk + bit 30 katman biti. 320×240 çift
tampon, V-Blank IRQ2, donanımsal hücre doldurucu (blitter).

Masaüstü ölçümle biçimlendi:

| İşlem | Maliyet |
| --- | ---: |
| Tüm ekranı temizle (blitter) | 26 komut |
| Bir satır dolgusu (blitter) | ~110 komut |
| Aynı satır yazılımla | ~3 120 komut |
| Tek piksel (kırpmalı) | 61 komut |

Bir ekran satırı `@data`'da bitişik olduğu için satır dolgusu donanıma verildi;
sütun bitişik olmadığından dikey çizgiler yazılımsal kaldı. Kare maliyeti o aşamada
160 000 komuttan ~80 000'e indi; terminal, konsol geçmişi ve dört satırlık
düzenleyici eklendikten sonra bugün ~160 000 komuttur (300 karelik özerk
koşu 48 020 030 komut).

Pencere durumu tek bir `@data` bloğundadır (`ws[302]`); odak değişimi
dört sözcüklük Z tablosunu kaydırır, pencere verisi hiç taşınmaz.

### 3.6 Özerk açılış

`RESET` anında `SK` doğrudan maske ROM'a konur. ROM diski okur, kök dizindeki
önyükleme bayrağını doğrular, W^X kapısını açar, işletim sistemini DMA ile
`0x4000_0000`'a döker, kapıyı kilitler ve `ATLA 0` ile devreder.

Şartname ROM'u `0x7FFF_0000`'a koyuyordu; bu komut kümesiyle mümkün değildi:
dallanmalar hedefi 22 bitlik mutlak kod ofseti olarak taşır, oradaki bir yordam
ne döngü kurabilir ne koşul sınayabilirdi. ROM kod bölgesinin son 128
sözcüğüne yerleşti — ve asıl güvenlik gerekçesi güçlendi: **ROM aralığı
donanımda yazılamaz**, `KOD_YAZMA_IZNI` açıkken bile, DMA ile bile.

Ölçüm bir eksiği ortaya çıkardı: yalnızca kodu yüklemek yetmiyordu. Kod
bölgesi dolu olsa da `__arena_ptr` ve `__cerceve_ptr` sıfır kalıyor, masaüstü
ilk `alloc`'ta çalışma alanını adres 0'a açıyor ve makine 200 milyon komut
boyunca hiç sonlanmıyordu. Dizin kaydı 8 sözcükten 16'ya çıkarıldı ve ROM
ikinci bir DMA döngüsüyle **veri görüntüsünü** de getiriyor.

En güçlü kanıt: özerk açılan makinenin çerçeve tamponu, aynı ikiliyi ana
bilgisayar yükleyerek koşturan makineninkiyle **sözcük sözcük aynı**.

### 3.7 Canlı kod ve ağ

**Mini IDE.** Pencere 0 dört satırlık bir düzenleyicidir; yazılan mikro-Flow
kaynağı bellekte 31-bit makine koduna derlenir, `@code[0x4000_5000]`'e enjekte
edilir ve trambolinden çalıştırılır. Üretilen sözcükler testte `montaj::i/m/r`
kodlayıcılarının ürettikleriyle birebir karşılaştırılıyor: iki bağımsız
uygulama birbirini doğruluyor.

İfade zirvesi en fazla 3 yuva, taban 3 yuva → **6 ≤ 8**: canlı kod donanımsal
dökülme üretmiyor.

**Ağ kartı (WNIC).** Çekirdek TCP el sıkışması, paket kaybı ya da TLS ile
ilgilenmez; gördüğü tek şey sözcük düzeyinde bir arayüzdür. URL `@data`'da 4
glif/sözcük paketli durur, gövde yine paketli olarak DMA ile RAM'e dökülür —
8 bitlik oktet akışı mimariye hiç girmez.

Gövde donanım tarafından yazıldığı için **tek bir sözcüğü bile pencereden
geçmez**: 5 sözcüklük ve 64 sözcüklük yanıt aynı dökülme sayacını üretiyor.

Taşıma katmanı takılabilir. `StandartAgTasiyici` yalnızca `std::net` kullanır
(HTTP/1.0 + `Connection: close`, kısa zaman aşımları) ve `--ag` bayrağının
arkasındadır: bayrak verilmedikçe makine kendiliğinden dışarı bağlantı açmaz.

```
$ ceky kos ag_getir.bin --ag
ag acik: HTTP/1.0, zaman asimi 1500 ms (TLS yok)
KOD 200
SOZCUK 4
MERHABA CEKY-31
```

---

### Katman 8 — Zamanı bölmek

Düz bir döngüde koşan işbirlikçi sistemi ön alımlı bir çekirdeğe çevirmek,
döner pencereli bir işlemcide klasik mimarilerden çok daha zordur: işlemcinin
içinde o an hangi derinlikte olduğu belli olmayan 8 yuvalık dairesel bir
pencere, ona bağlı bir dökülme yığını ve ayrı bir dönüş yığını durur. Üçünü de
kaydetmek gerekir — ve kesme yordamının kendisi de aynı pencerede çalışır.

Altyapının yarısı zaten vardı: `BAGLAM_KAYDET`/`BAGLAM_YUKLE` (0xFE07/0xFE08)
bağlamı bir TCB'ye serileştiriyordu. Eksik olan üç şeydi.

**Zamanlayıcı bölündü.** Denetim, periyot ve sayaç üç ayrı yazmaca ayrıldı
(`0xFE50..0xFE52`): çekirdek zamanlayıcıyı periyodu unutmadan durdurabilmeli,
kesme üretmeden saydırabilmeli ve sayacı doğrudan kurabilmeli. Eski tek
yazmaçlı arayüz uyumluluk takma adı olarak kaldı.

**Donanım pencereyi tahliye ediyor.** `KONTROL` bit 2 kuruluyken IRQ0'a
dallanırken çerçeve yığıldıktan **sonra** pencere, dökülme yığını ve dönüş
yığını boşaltılır. Çizelgeleyici daima derinlik 0'da uyanır; `KDON` üçünü de
geri getirir. Bit kapalı bırakıldı: koşulsuz tahliye, kesilen görevin
penceresinden argüman okuyan `SISTEM` yordamlarını sessizce bozardı.

**Dile `kesme <n>` bildirimi girdi.** Bir kesme yordamı `flow` olarak
yazılamıyordu — `DON` ile değil `KDON` ile bitmeli, çağrılabilir olmamalı,
vektör hücresine adresi yazılmalı ve `@data` çerçevesi **açmamalı** (prolog
kesilen görevin yığınına biner, epilog `KDON`'dan önce çalışmaz, çerçeve
sızardı). Dördü de derleyicinin işi oldu. Yanına üç gömülü akış geldi:
`kesme_ac`, `kesme_kapat` ve `akis_adresi` — çünkü dilde ne `IE` bir yazmaçtı
ne de kod adresi bir değer.

Görevin bitişi ayrı bir buluş: dönüş yığını **boş** başlatılıyor, en dış
çerçeveden dönen `DON` boş yığına düşüyor ve `ReturnStackUnderflow` tuzağına
verilen yeni vektör (5) bunu "görev bitti" olarak ele alıyor. Alternatif,
yığına bir çıkış tıkacının adresini koymaktı — ama o adres de dilde ifade
edilemiyordu.

Ölçüm: bağlam geçişi 463 komut, masaüstünün kullandığı 20000 komutluk dilimde
~%2 ek yük. Taban periyot bir kilitlenmeyle bulundu — 50 komutluk dilimde IRQ0
çizelgeleyicinin içinde yeniden kalkıyor ve hiçbir görev tek komut bile
yürütemiyor.

Çizelgeleme sonradan iki kez daha derinleşti. Önce görev durumu ikiliden
yediye çıktı (`BOS`, `HAZIR`, `KOSUYOR`,
`BLOKLU_DISK`, `BLOKLU_AG`, `UYKU`, `ZOMBI`). Sebep ölçülebilir bir israftı:
aygıt bekleyen bir görev 20 000 komutluk dilimini yoklama döngüsünde
harcıyordu. Çizelgeleyici artık yalnızca `HAZIR` görevleri sıraya alıyor,
uyandırma taraması bekleyen yokken hiç koşmuyor ve `gorev_birak` kalan dilimi
zamanlayıcı sayacını 1'e çekerek bırakıyor — ayrı bir "çizelgele" komutu
eklenmedi. Kazanç `ornekler/uyuyan_gorev.flow` ile ölçülüyor: aynı duvar saati
boyunca canlı iki görevden uykucu olan, yoğun olanın %12'si kadar komut
yürütüyor.

Sonra dört öncelik sınıfı ve yaşlandırma geldi. Seçim tek geçişlidir: aynı
tarama hem `AC_KALMA_DILIMI` sayaçlarını işletir hem en küçük `ONCELIK_ETKIN`
değerini bulur. Şartnamenin verdiği model burada bir hata taşıyordu — seçim
kesin küçüktür ve tarama tablonun başından başlıyordu, dolayısıyla sınıf 0'a
tırmanan bir görev PID 0 ile berabere kalıp hiçbir zaman seçilemezdi; açlık
önleme açlık üretirdi. Tarama aktif görevin bir sonrasından başlatıldı.

Ölçüm: aynı gövdeyi koşan üç görev sınıf 1/2/3'te sırasıyla 1 020 970 /
407 378 / 202 650 komut yürütüyor — öncelik sıraya yansıyor, en düşük sınıf
aç kalmıyor.

Öncelik masaüstünde bir bedel yarattı: render döngüsü sınıf 0'da ve hiç
bitmediği için konuk sekiz dilimden birini alıyor, `kos COLLATZ` duvar saati
17 milyon komuta çıkıyordu. Çözüm yedinci durum oldu — `BLOKLU_GIRDI`.
Masaüstü her karenin sonunda `gorev_girdi_bekle(400000)` çağırıyor: koşabilir
başka bir görev varsa uykuya giriyor ve klavye/fare olayında ya da tavan
süre dolduğunda uyanıyor. Güvenlik değişmezi korunuyor — koşabilir görev
yoksa çağrı etkisiz. Duvar saati ~3,2 milyona indi; konuğun kendi işi hiç
değişmedi.

Son katman iletişim oldu. Konuk ile masaüstü arasındaki tek yönlü glif
halkası, adresli ve tipli bir **posta kutusu** ile değiştirildi: sekiz
sözcüklük zarf, görev başına sekiz zarflık dairesel kuyruk, geri baskı
(durum 9) ve zaman aşımlı bekleme (durum 8). Sekiz sözcük ikinin kuvveti
olduğu için indeksleme çarpma değil kaydırma, zarf da tek seferde pencereye
sığıyor — kopyalama düz satır yazılabiliyor. Uyandırma çizelgeleyiciden
geçmiyor: gönderen alıcıyı, alıcı da bekleyen göndereni doğrudan `HAZIR`
yapıyor, gecikme bir zaman dilimi değil birkaç komut. Eski `mesaj.flow`
silindi; iki paralel IPC mekanizması ikisini de yarım bırakırdı.

Son olarak dinamik bellek yalıtıldı. İşlemcide MPU/MMU yok — bütün görevler
tek bir `@data` uzamını paylaşıyor — dolayısıyla yalıtım yerleşimle sağlandı:
her göreve ayrık bir adres aralığı (`0x7000 + ((pid - 1) << 12)`, 4096 sözcük)
ve TCB'nin son iki hücresinde o aralığın nöbetçileri. Dilim kendi kendine
yeter: ilk 1024 sözcük çerçeve yığını, kalan 3072'si arena. Yeni doğan görev
dilimini sıfırlanmış devralıyor, zombiye düşen görevin imleci `O(1)` maliyetle
tabanına çekiliyor.

Denetim iki yerde eksik ve ikisi de belgeli: çerçeve yığını (prolog derleyici
tarafından üretiliyor, araya denetim sokulamıyor) ve `alloc` deyimi (arena
imlecini satır içi artırıyor). Sınır denetimi `arena_ayir` kullanan programlar
için geçerli — VPU kilidiyle aynı durum.

Aynı çekirdek **RTL'de de koşuyor.** `donanim/cekirdek.v`'ye kesme birimi
eklendi ve `coklu_gorev` programı Verilog'da altın modelle bit-tam aynı
sonucu veriyor: 174 476 komut, 141 bayt, paylaşılan günlükteki yarış deliğine
kadar. İki tasarım kararı öykünücüden ayrıldı ve ikisi de RTL'in fiziksel
kısıtından geliyor — zamanlayıcı çevrim değil **komut** sayıyor (çevrim sayısı
iki gerçeklemede farklı, dolayısıyla eşdeğerliği imkânsız kılardı) ve dökülme
ile dönüş yığını kopyalanmak yerine bir taban göstergesiyle **taşınıyor**
(256 + 3 584 sözcük için gölge yazmaç yok).

Beklenmedik kazanç: konuk artık trambolinden değil `KDON` ile giriyor ve
tahliye edilmiş pencerede uyanıyor. Şartnamenin "tabanda en fazla 4 yuva"
invaryantı sınırdan değil inşaattan sağlanıyor, `--taban-pencere` bayrağı
konuklar için gereksizleşti ve işbirlikçi sürümde dökülen `selam.flow` artık
hiç dökülmüyor.

---

## 4. Şartnamelerle çatışan yerler

Proje boyunca tekrar eden bir örüntü: şartname bir şey söylüyor, ölçüm başka
bir şey gösteriyor. Bunların hepsi uygulandı ve gerekçesiyle belgelendi.

| Şartname | Ölçüm / mimari kısıt | Sonuç |
| --- | --- | --- |
| Bütçe fonksiyon başına | `collatz_opt` "8/8" derken 89 063 kez döküyordu | Çağrı grafiği üzerinden denetim |
| Maske ROM `0x7FFF_0000`'da | Dallanma hedefi 22 bit; orada döngü kurulamaz | ROM kod bölgesinin tepesinde, yazılamaz |
| ROM ≤ 24 sözcük | Yığın makinesinde her MMIO yazması 3 komut, iki DMA döngüsü var | 76 sözcük, sınır teste sabitlendi |
| İmaj yalnızca kod taşır | Veri gelmeyince makine hiç sonlanmıyordu | Kayıt 16 sözcük, veri de DMA ile geliyor |
| `kos` klavye işleyicisinden | Trambolin anında derinlik 8, dökülme 7 138 | Ana döngüye ertelendi; derinlik 3, dökülme 0 |
| Sonuç `Y0`'da döner | Trambolin sözleşmesini bozar, çerçeve modeli kayar | Sonuç bellek hücresinde |
| Verilen paketli sabitler | Hiçbir paketleme düzeniyle uyuşmuyordu | `("yard" as pack) as cell` — derleyici hesaplıyor |
| Verilen opcode tablosu | Bu mimarininki değil (`YUKLE 0x30`, alan bit 25'te) | Gerçek kodlama; test `montaj::*` ile karşılaştırıyor |
| `loop … => yield ()` ile bekle | `.flow`'da `yield ()` **döner**, beklemez; aygıt zaten atomik | Bekleme döngüsü yazılmadı |
| Canlı HTTP/Gemini | Çekirdek bağımlılıksız olmalı; testler dışarı çıkmamalı | Takılabilir taşıyıcı + `--ag`; Gemini TLS'siz |

---

## 5. Doğrulama stratejisi

**517 birim testi** (`--no-default-features` ile 497), üç yapılandırmada da yeşil
(`default`, `--release`, `--no-default-features`); clippy hatasız, yeni araç
zincirlerinde birkaç üslup uyarısı verir.

Üç şey öğrenildi:

1. **Piksel testi tek başına yetmez.** "Beyaz piksel var mı" sorusu, dolu blok
   basan bir hatayı da geçirir. Kareyi ASCII'ye dökmek iki gerçek hatayı
   yakaladı (`&` önceliği, ters `guard` koşulu); testler artık glif içindeki
   **boş** pikselleri de sınıyor.

2. **Ölçüm iddiadan önce gelir.** Derleyicinin "dökülme yok" raporu ile
   donanım sayacının söylediği şey iki kez ayrıştı; ikisinde de sayaç haklıydı.
   Taban pencere invaryantı artık doğrudan donanım penceresinin derinliğinden
   okunuyor (`masa_kos_taban_penceresi_dort_yuvayi_asmaz`).

3. **Test, tasarım hatasını da bulur.** Ağ komutunun URL'si girdi satırından
   doğrudan veriliyordu; satır tam 20 glifken sonlandırıcı kalmıyor ve donanım
   bir sonraki sözcüğü — yanıp sönen imlecin sayacını — adrese katıyordu.
   Test bunu `"HTTP://ceky.org/\u{2}"` diye yakaladı; URL artık kendi
   tamponuna kopyalanıp açıkça sonlandırılıyor.

Testler dış dünyaya bağımlı değildir: ağ testleri `127.0.0.1:0` üzerinde
geçici bir dinleyici kaldırır, disk testleri imajı bellekte üretir, VPU
testleri pencere açmaz.

---

## 6. Bilinen sınırlar

- **TLS yok.** `https://` desteklenmiyor; `gemini://` yalnızca düz TCP
  konuşuyor (yerel sahte kapsül için). DNS çözümlemesi zaman aşımsızdır —
  `std` bunun için arayüz vermiyor.
- **Terminal adresi 16 glifle sınırlı.** Girdi satırı 20 glif, `"get "`
  dördünü yiyor.
- **Bir görevin dökülme yığını 64, dönüş yığını 32 sözcüğü aşamaz.** TCB'deki
  yedekleme alanları o boyda; aşılırsa `BAGLAM_KAYDET` yığın taşması tuzağı
  üretir. Ölçüm: masaüstü ve konuklar sıfır dökülmeyle koşuyor, sınır pratikte
  uzak.
- **Ekran kilidi zorlayıcı değil.** İşlemcide kullanıcı/denetçi ayrımı yok; bir
  konuğun VPU yazmaçlarına yazması engellenemez. Sözleşme kural olarak yazıldı:
  ekranı çizen tek süreç PID 0'dır, başkası posta kutusuna zarf bırakır.
- **Arena sınırı `alloc` deyiminde denetlenmiyor.** Kod üreteci imleci satır
  içi artırıyor; denetim `arena_ayir` kullanan programlar için geçerli.
- **Çerçeve yığını nöbetçisiz.** Taşarsa görevin kendi arenasına yürür.
- **IPC'de kaynak filtresi yok.** Posta kutusu FIFO halkadır; sırasız eleman
  çıkarmak farklı bir veri yapısı ister. Her zarf `KAYNAK_PID` taşıdığı için
  ayıklamayı alıcı yapabiliyor.
- **`ipc_gonder_bekle` zaman aşımsız.** İki görev birbirinin dolu kuyruğuna
  bloklanarak yazarsa ikisi de uyanmaz.
- **Öncelik dört sınıf ve tek boyut.** Sınıf içi sıralama round-robin; gerçek
  zamanlı garanti, son teslim tarihi veya CPU payı kotası yok.
- **Masaüstü boş kareleri de çiziyor.** Olay uykusu CPU'yu konuğa bırakıyor
  ama tavan süre dolunca kare yine çiziliyor; konuğun payı `tavan /
  (tavan + 160000)` ile sınırlı. Kirli bayrak (boş kareyi hiç çizmemek)
  uygulanmadı.
- **Bloklama öykünücüde gecikme kazandırmıyor.** Disk ve WNIC aktarımları
  atomiktir; bekleyen görev bir sonraki taramada zaten hazır bulunur. Ölçülebilir
  kazanç `UYKU` durumundadır.
- **Tuzak yordamı iç içe arıza kaldırmaz.** Çerçeve tek derinliktir: arıza
  yordamının kendisi arıza üretirse (örneğin bozuk bir görev tablosu okursa)
  makine `KESME_TASMA` ile durur. Çekirdek panik yolu da bilinçli olarak
  budur — PID 0'ın arızası kurtarılabilir değildir.
- **RTL parametreleri simülasyon içindir, sentez için değil.** Kod (32 768
  sözcük) ve veri (131 072 sözcük) bölgeleri birlikte 4 960 Kibit BSRAM ister;
  Tang Nano 9K'da 468 Kibit vardır. Karta inmek bölgeleri programın gerçek
  boyuna indirmeyi ya da harici PSRAM'i gerektirir.
- **Yığın boşalması (`StackUnderflow`) vektörsüzdür.** Beş tuzak sınıfının
  dördü vektöre gider; pencere boşalması ve kesme yığını hataları hâlâ
  doğrudan `DUR` üretir. Bunlar bir görevin değil, üreten kodun hatasıdır ve
  görevi öldürmek onları gizlerdi.
- **`IRQ4` yordamı bağlam değiştirmiyor.** Görevi `HAZIR` yapar; seçim bir
  sonraki `IRQ0`'a kalır. Doğrudan sıçrama, hat başına bir tahliye maskesi
  ister.
- **RTL'de iç içe kesme yok.** Kesme çerçevesi tek derinliktir; `SISTEM`
  yordamı içinden `SISTEM` çağırmak tuzak üretir. Öykünücü 32 çerçeve yığar.
- **RTL'de `BAGLAM_YUKLE`'den sonra `BAGLAM_KAYDET` tanımsız.** Yükleme
  yığınları `KDON`'a kadar taşımıyor; çizelgeleyici zaten önce kaydediyor.
- **RTL'de VPU ve ağ yok.** Kesme birimi, girdi bloğu (`0xFE40..0xFE44`) ve
  disk okuması (SD kart + DMA) taşındı; VPU ile WNIC hâlâ yalnızca öykünücüde
  ve RTL'de 0 dönüyor — öykünücünün boş aygıt davranışıyla aynı olduğu için
  bekleyen görevler iki gerçeklemde de aynı anda uyanıyor.
- **RTL'de disk yazma yok.** `sd_spi.v` yalnızca CMD17 (blok okuma) uygular;
  `DISK_KOMUT = 2` `DISK_HATA` döner. `DISK_KAPASITE` de karttan (CMD9/CSD)
  okunmaz, sentez parametresidir.
- **DMA ihlali RTL'de tuzak üretmez.** Öykünücü korumalı bir hedefe aktarımda
  CPU'yu tuzağa düşürür ve kısmi aktarım yapmaz; DMA motorunun çekirdeğe hata
  hattı olmadığı için RTL yalnızca `DISK_HATA` bildirir ve ihlale kadar
  yazdıklarını yazmış olur.
- **Mikro-Flow bir alt kümedir:** `cell`/`yield`, dört işlem, tek harfli
  değişkenler, parantez yok. İlk `yield` programı bitirir.
- **Özyineleme `--taban-pencere` altında reddedilir:** sıfır dökülme sözü
  statik olarak verilemez.
- **`grafik` özelliği olmadan pencere açılmaz**, ama VPU'nun tüm mantığı
  çekirdektedir ve testleri özellikten bağımsız koşar.

---

## 7. Kapanış

Projenin karakteri tek bir cümlede toplanabilir: **donanımın söylediği,
şartnamenin söylediğinden önce gelir.** 238 kararın en az yirmisi, bir
belgenin iddia ettiği şeyin ölçüldüğünde tutmadığını gösterip yerine ölçülebilir
bir alternatif koyuyor. Sıfır dökülme sözü de, W^X garantisi de, özerk açılışın
"ana bilgisayar hiç dokunmadı" iddiası da bu yüzden test edilebilir birer olgu
— slogan değil.
