# CEKY-31 — v1.0 Teknik Rapor

31-bit sözcüklü, sekiz yuvalık donanımsal pencereye sahip bir yığın işlemcisi; ona
ait montajcı, öykünücü, hata ayıklayıcı, disk alt sistemi, `.flow` derleyicisi ve
kabuk. Bu rapor projenin 90 mimari karar kaydını, derleyici eniyilemelerini ve
kıyaslama bulgularını özetler.

| | |
| --- | --- |
| Sürüm | 1.0 |
| Tarih | 6 Eylül 2026 |
| Depo | `yigin31` / `ceky` |
| Dil | Rust 2021 |
| Web sürümü | [claude.ai/code/artifact/fe42d0d4](https://claude.ai/code/artifact/fe42d0d4-e533-46d1-b70b-2a046bb58099) |

---

## Özet

Projenin tamamı tek bir kısıtın etrafında döner: **donanım penceresi sekiz yuvadır
ve küresel bir kaynaktır.** Bir yordam çağrıldığında çağıranın yerelleri pencerenin
altında durmaya devam eder. Bu rapordaki bulguların çoğu — kabuk altında sıfır
dökülmenin neden imkânsız göründüğü, neden mümkün olduğu ve bedelinin ne olduğu —
bu tek cümlenin sonuçlarıdır.

| Ölçü | Değer |
| --- | ---: |
| Sözcük genişliği | 31 bit |
| Pencere yuvası | 8 |
| Komut sayısı | 32 |
| MMIO yazmacı | 20 |
| Karar kaydı | 90 |
| Test | 324 |
| Rust satırı | ~14 700 |
| `.flow` / `.ceky` örneği | 14 |

---

## 1. Mimari

### Sözcük ve bölgeler

Sözcük 31 bittir (`0x7FFF_FFFF` maskesi). Adres uzayı **bit 30** ile ikiye ayrılır:
bit kuruluysa kod bölgesi, değilse veri bölgesi. İki bölge takma ad değildir —
ayrı dizilerdir, dolayısıyla aynı ofset iki farklı sözcüğe karşılık gelir.

`SK` yalnızca kod bölgesinde gezebilir, `YAZ` kod bölgesine yazamaz. Bu W^X kuralı,
diskten program yüklemeyi imkânsız hâle getirdiği noktada `KOD_YAZMA_IZNI`
yazmacıyla, tek bir aktarım süresince ve açıkça gevşetilir (karar 33).

### Pencere ve dökülme

Yığının tepesindeki sekiz sözcük `Y0..Y7` olarak adreslenir. `Yk` alanı üç bittir,
dolayısıyla sekizden ötesi **adreslenemez**. Pencere sekiz elemanlı dairesel bir
tampondur: `Y0 = pencere[tos_ptr]`, `Yk = pencere[(tos_ptr + k) % 8]`.

Dokuzuncu itmede en eski eleman RAM'deki dökülme alanına taşınır, çekme sırasında
geri doldurulur. Yazılım bunu görmez; yalnızca yavaşlar.

### Bellek haritası

| Bölge | Aralık | İçerik |
| --- | --- | --- |
| Veri | `0x0000`–`0x00FF` | Kesme vektör tablosu |
| Veri | `0x0204` | `__cerceve_ptr` — çerçeve yığını tepesi |
| Veri | `0x0300` | `__arena_ptr` — `alloc` arenası tepesi |
| Veri | `0x3000`–`0x3FFF` | Etkinleştirme çerçeveleri |
| Veri | `0x4000`– | `alloc` arenası |
| Veri | `0xF000`–`0xFDFF` | Pencere dökülme alanı |
| Veri | `0xFE00`–`0xFFFF` | MMIO penceresi (RAM'den ayrık) |
| Kod | bit 30 kurulu | Yürütülebilir sözcükler |

### Profilleme yazmaçları

Üçü kronometredir: okumak son sıfırlamadan beri birikeni verir, **herhangi bir**
değer yazmak sayacı sıfırlar.

| Adres | Yazmaç | `AL` | `YAZ` |
| --- | --- | --- | --- |
| `0xFE09` | `SAYAC_KOMUT` | yürütülen komut sayısı | sıfırlar |
| `0xFE0A` | `SAYAC_DOKULME` | RAM'e itilen sözcük | sıfırlar |
| `0xFE0B` | `SAYAC_DOLMA` | RAM'den çekilen sözcük | sıfırlar |
| `0xFE15` | `KOD_YAZMA_IZNI` | izin bayrağı | W^X'i gevşetir |

Dökülme sayaçları yalnızca pencere basıncını sayar: `BAGLAM_KAYDET`/`BAGLAM_YUKLE`
dökülme alanını toptan taşıdığı hâlde sayaçlara girmez (karar 73).

---

## 2. Araç zinciri

Ham makine kodundan etkileşimli kabuğa kadar her katman aynı depoda, harici
ayrıştırıcı ya da kod üretme kütüphanesi kullanmadan yazıldı.

| Katman | Dosya | Satır | İş |
| --- | --- | ---: | --- |
| Öykünücü | `src/cpu.rs` | 2544 | Pencere, dökülme, kesme, tuzak, MMIO |
| Kod üreteci | `src/dil/kod_uretec.rs` | 2600 | AST → montaj, çerçeve planı |
| Montajcı | `src/derleyici.rs` | 1434 | İki geçişli `.ceky` → ikili |
| Ayrıştırıcı | `src/dil/parser.rs` | 1079 | Özyinelemeli inişli, elle yazılmış |
| Hata ayıklayıcı | `src/tui.rs` | 853 | Dört panelli canlı TUI |
| Sözcükleyici | `src/dil/lexer.rs` | 818 | Jetonlar, konum bilgisi |
| Anlamsal | `src/dil/anlamsal.rs` | 768 | Tip kafesi, donanım kısıtları |
| Eniyileyici | `src/dil/eniyileme.rs` | 567 | Peephole, `KARS` füzyonu |
| Çevre birimleri | `src/cevre.rs` | 567 | MMIO, IRQ hatları, sanal disk |
| Kabuk | `ornekler/sh.flow` | 368 | Saf `.flow` ile REPL |
| Kütüphane | `kutuphane/stdlib.flow` | 147 | On akış: G/Ç ve biçimlendirme |

### `.flow` dili

Bayt varsayımı taşımayan, 31-bit sözcük tabanlı bir dil. Tip kafesi genişliğe göre
sıralanır: `glyph`(7) < `half`(15) < `imm`(22) < `cell`(31); genişletme örtük,
daraltma `as` ister. Donanım kısıtları dile sızar — çoklu bağlama sekiz hücreyle
sınırlıdır, çünkü pencere sekiz yuvadır.

```
flow divmod(cell num, cell den) -> (cell q, cell r) =>
    guard den != 0 else =>
        panic("zero division")
    [: end :]
    yield (num / den, num % den)
[: end :]
```

---

## 3. Derleyici eniyilemeleri

Kod üreteci yazmaç tahsisi yapmaz; soyut bir çerçeve tutar ve her değişkeni bir
pencere ofsetine eşler. Naif çıktıyı bir peephole geçişi toplar: sabit noktaya kadar
en fazla on tur, yorumlar kalıp eşlemede saydam, etiketler değil.

### Peephole kalıpları

| Kalıp | Sonuç |
| --- | --- |
| `YUKLE v` + `AT`, `KOP Yk` + `AT` | silinir |
| `TOPLA_S Ya, 0` | silinir |
| `TOPLA_S Ya, c1` + `TOPLA_S Ya, c2` | `TOPLA_S Ya, c1+c2` (22-bit sınırıyla) |
| `DEGIL` iki kez | silinir |
| iki sabit + ALU + `AT` | sabit katlama |
| sabit adres + `YAZ` | ofset alanına katlanır |
| `ATLA`/`DON`/`DUR` sonrası | etikete kadar budanır |
| hemen altındaki etikete `ATLA` | silinir |
| hedefi yalnız `DON`/`DUR` olan `ATLA` | o komutla değişir |

### `KARS` füzyonu

Komut kümesinde karşılaştırma dallanması yoktur; `KARS` −1/0/1 verir. Değer
konumunda bu 0/1'e maddeleştirilmek zorundadır, ama **koşul konumunda gerek yoktur**:
`KARS` sonucu doğrudan `SIFSA`/`DEGSA`/`POZSA`/`NEGSA` ile sınanır. Füzyon,
karşılaştırma ağırlıklı programlarda kazancın büyük kısmını sağlar.

### Ölçülen kazanç

| Program | Önce | Sonra | Kazanç |
| --- | ---: | ---: | ---: |
| `tam_akis` | 59 | 40 | %32,2 |
| `collatz_opt` | 251 | 241 | %4,0 |
| `bench` | 1057 | 1045 | %1,1 |
| `sh` | 2103 | 2088 | %0,7 |
| `demo_stdlib` | 422 | 420 | %0,5 |
| `divmod` | 64 | 64 | %0,0 |

Kazanç programın biçimine bağlıdır: `tam_akis` karşılaştırma yoğundur, `divmod`'da
eşleşen tek kalıp yoktur.

---

## 4. Kıyaslama bulguları

Kıyaslama paketi (`ornekler/bench.flow`) taban tabana zıt iki iş yükü koşturur.

| İş yükü | Sonuç | Komut | Dökülme | Dolma | Spill/Op |
| --- | ---: | ---: | ---: | ---: | ---: |
| `fib(18)` — özyinelemeli | 2584 | 133 775 | 37 485 | 37 485 | %28,0 |
| `collatz(1..500)` — döngüsel | 143 | 1 008 188 | 0 | 0 | %0,0 |

`Dökülme = Dolma` eşitliği rastlantı değil: iş yükü bittiğinde yığın girdiği
derinliğe döner, dolayısıyla dökülen her sözcük geri çekilmiş olmalıdır. Bu eşitlik,
dökülme motorunun LIFO bütünlüğü için ucuz ve sürekli bir denetimdir.

### Bulgu: dökülme çağırana bağlıdır

Asıl bulgu tabloda değil, tablonun tekrarındaydı. Bağımsız koşuda **sıfır** döken
Collatz, aynı ikili kabuk altından çalıştırıldığında **325 348** sözcük döktü. İş
yükü değişmedi; çağıranın çerçevesi değişti.

Bu, "in-window" etiketinin bir iş yükünün *kendi* çerçevesini anlattığını, makinenin
o andaki toplam derinliğini anlatmadığını gösterir. Aynı duyarlılık kaynak düzeyinde
de ölçüldü: Collatz'ın üst sınırı parametreyken yerel sayısı altı, tepe derinlik tam
sekizdi — sınırda pay yoktu. Sınır sabite çevrilip yerel sayısı beşe inince ölçüm
113 188'den sıfıra düştü. Tek yuvalık pay, iki uç arasındaki fark (karar 76).

### Çağrı zinciri derinlikleri

Taban pencere 0; sekizi aşan her yuva çalışma zamanında RAM'e döküldü.

| Program | Zincir | Durum |
| --- | ---: | --- |
| `collatz_opt` | 4 | sığar |
| `tam_akis` | 5 | sığar |
| `divmod` | 6 | sığar |
| `demo_stdlib` | 11 | dökülür |
| `bench` | 11 | dökülür (özyineleme: alt sınır) |
| `sh` | 17 | dökülür |

---

## 5. Pencere bütçesi ve çerçeve tahliyesi

### `--taban-pencere`

Bulgu bir araç doğurdu. `--taban-pencere <n>` derleyiciye kaç yuvanın çağırana ait
olduğunu söyler; kullanılabilir bütçe `8 - n` olur. Denetim fonksiyon başına değil,
**çağrı grafiği üzerinden** yapılır:

```
toplam(F) = max( zirve(F),
                 her çağrı için: çağrı_öncesi_derinlik + toplam(G) )
```

Fonksiyon başına denetim denendi ve yetmedi: derleyici "4 + 4 = 8/8, dökülme yok"
dedi, çalışma zamanı **89 063** dökülme gösterdi. `entry`'nin çerçeve işaretçisi,
çağırdığı akışın çerçevesinin altında duruyordu (karar 78).

### Kabuğun tabanı ölçüldü

Şartname tabanı "4–5 yuva" varsayıyordu. *L* yerelli sonda altprogramlarla yapılan
ölçüm **7** verdi — altprograma tek yuva kalıyordu ve sıfır dökülme aritmetik
olarak imkânsızdı. Kabukta iki değişiklik tabanı **4**'e indirdi:

* `read_line`'ın dönüşü bağlanmıyor; boş satır tamponun ilk glifinden anlaşılıyor.
* DMA döngüsü ayrı bir akışa taşındı, yükleme ofseti dizinden yeniden okunuyor.

### Otomatik çerçeve tahliyesi

Bütçe aşıldığında derleme durmaz: değişkenler `@data` diyarındaki bir etkinleştirme
çerçevesine taşınır. Donanımsal dökülmenin yerini deterministik, derleme zamanında
planlanmış bir yerleşim alır. Çerçeve açan akış prolog ve epilog üretir; açmayan akış
hiçbir ek komut taşımaz.

```
; prolog: 5 sozcukluk cerceve ayir
    YUKLE __cerceve_ptr        ; Y0 = &FP
    AL [Y0 +0] -> PUSH         ; Y0 = bu cercevenin tabani, Y1 = &FP
    YAZ Y0 -> [Y0 +0]          ; eski isaretci tabana yedeklenir
    TOPLA_S Y0, +5             ; tahsis tepesini ilerlet
    YAZ Y0 -> [Y1 +0]
    AT
    AT
```

Bir akış iki durumda çerçeve açar: kendi değişkenleri pencereye sığmıyorsa, **ya da**
başka bir akış çağırıyorsa ve bir taban bildirilmişse. İkincisi şart — pencerede
kalan her değişken çağrılanın çerçevesinin altında canlı kalır. Aynı nedenle
parametreler de taşınır: karma yerleşimle `print_hex` taban 4'te beş yuva istiyordu,
"hepsi ya da hiçbiri" davranışıyla zincir dörde sabitlendi (kararlar 86–87).

Yaprak akışlar (`put_glyph`, `hex_hane`) pencerede kalıp tek komutluk `KOP` yolunda
kalmaya devam eder.

### Bedeli

Tahliye bedava değildir. Çerçeve erişimi üç komuttur (`YUKLE`/`AL`/`AL`), pencere
erişimi bir (`KOP`). Aynı programın iki derlemesi birebir aynı çıktıyı üretir:

| `demo_stdlib` | Kod (kelime) | Komut (çalışma) | Kabuk altında dökülme |
| --- | ---: | ---: | ---: |
| pencereli (taban 0) | 420 | 1224 | 208 |
| tahliyeli (taban 4) | 720 | 1771 | **0** |
| fark | +%71 | +%45 | −208 |

Sıfır dökülme garantisinin fiyatı, bu programda %45 daha fazla yürütülen komuttur.
Karar dökülmenin maliyetine bağlıdır: `fib(18)` gibi komut başına %28 döken bir iş
yükünde tahliye kazandırır, ucuz bir yaprak akışta kaybettirir. Derleyici bu yüzden
tahliyeyi yalnızca gerektiğinde açar ve `--istatistik` ile ne yaptığını bildirir:

```
Pencere: 'print_int' butce 4 yuva | 4 degisken bellege tahliye edildi
Pencere: cagri zinciri 4 yuva + taban 4 = 8 / 8
Pencere: sifir dokulme garantisi
```

---

## 6. Karar kayıtları

Şartnameler birkaç noktada birden çok okumaya açıktı; bazı noktalarda ise ölçüm
şartnameyi yanlışladı. Aşağıdaki 90 kayıt seçilen davranışı özetler; **tam gerekçe
metinleri [README.md](README.md) içindedir.** Numaralandırma kronolojiktir: numara,
kararın alındığı sırayı verir.

### Çekirdek ve montaj — kayıt 1–17

Sözcük biçimi, bölge ayrımı, tuzak yüzeyi, MMIO penceresi, montaj yönergeleri.

| No | Karar |
| ---: | --- |
| 1 | Dallanma hedefi mutlaktır. |
| 2 | Kod ve veri bölgeleri takma ad değildir. |
| 3 | Kod alanından okuma serbesttir. |
| 4 | `YAZ` için P bayrağı rezervedir. |
| 5 | `YUKLE` için DST alanı rezervedir. |
| 6 | `KOP` `SRC_A`'yı iter. |
| 7 | ALU işlenenleri tüketilmez. |
| 8 | Yığın dışı yazmaç erişimi tuzaktır. |
| 9 | Kaydırma miktarı doyurulur. |
| 10 | `-2^30 / -1` sarmalar. |
| 11 | Dökülme alanı RAM'in bir parçasıdır. |
| 12 | `CpuTrap` yüzeyi İngilizce adlandırıldı. |
| 13 | MMIO penceresinin tamamı RAM'den ayrılmıştır. |
| 14 | `bellek_oku` yan etkilidir; inceleme için `ram_oku` vardır. |
| 15 | Program yükleyici MMIO penceresini reddeder. |
| 16 | `.metin` UTF-8 baytlarını yazar. |
| 17 | `kos` tanılamaları `stderr`'e gider. |

### Kesmeler — kayıt 18–26

Vektör tablosu, öncelik, maskeleme, zamanlayıcı periyodu, `KDON` bağlam semantiği.

| No | Karar |
| ---: | --- |
| 18 | İstisna, ancak vektörü kuruluysa dallanır. |
| 19 | Sıfırlama vektörü giriş noktasını belirler. |
| 20 | IRQ dallanması bir adım harcar. |
| 21 | Öncelik en küçük hat numarasındadır |
| 22 | `kesme_maskesi` açık başlar ve `0xFE06`'dan erişilir. |
| 23 | Zamanlayıcı periyodiktir. |
| 24 | Cihaz IRQ hatları yalnızca kesmeler açıkken toplanır. |
| 25 | Kesme yığınının kapasitesi vardır |
| 26 | `KDON` tüm bağlamı geri yükler. |

### Çoklu görev — kayıt 27–31

`KesmeCercevesi` alanları, TCB düzeni, pencere serileştirmesi.

| No | Karar |
| ---: | --- |
| 27 | `KesmeCercevesi`'ne `derinlik` alanı eklendi. |
| 28 | TCB'nin rezerve alanının ilk iki sözcüğü tanımlandı: |
| 29 | Pencere ham dizi olarak saklanır |
| 30 | Derin yığın verileri TCB'nin ardındadır: |
| 31 | `mini_os` 12 anahtarlamadan sonra sonlanır. |

### Disk ve yükleyici — kayıt 32–36

Ad paketleme, `KOD_YAZMA_IZNI` aracılığı, dizin girdisi alanları, imajın yalnız kod taşıması.

| No | Karar |
| ---: | --- |
| 32 | Program adları 7-bit ASCII olarak paketlenir. |
| 33 | Diskten gelen program kod bölgesine yüklenir; buna `KOD_YAZMA_IZNI` aracılık eder. |
| 34 | Disk hataları yumuşaktır, koruma ihlali sert. |
| 35 | Dizin girdisinin `+7` (rezerve) alanı yükleme ofsetini taşır. |
| 36 | Disk imajı yalnızca kod taşır. |

### Hata ayıklayıcı — kayıt 37–39

Özellik bayrağıyla bağımlılık ayrımı, imleç davranışı, toplu adım.

| No | Karar |
| ---: | --- |
| 37 | TUI bağımlılıkları özelliğe bağlandı. |
| 38 | İmleç varsayılan olarak `SK`'yi izler. |
| 39 | `--hiz 0` toplu adımlar. |

### Dil ön ucu — kayıt 40–44

Arayüz dili, işleç öncelikleri, ad çakışması çözümü, hata konumu.

| No | Karar |
| ---: | --- |
| 40 | Dil ön ucunun arayüzü İngilizce. |
| 41 | `^` için öncelik düzeyi eklendi. |
| 42 | Ad çakışmaları ok yönüyle çözülür. |
| 43 | `--` yorum işareti eksi işlecinden önce gelir. |
| 44 | Anlamsal hatalar satır/sütun taşımaz. |

### Kod üretimi — kayıt 45–49

Çağrı düzeni, karşılaştırmaların maddeleştirilmesi, kaydırma semantiği, `panic`.

| No | Karar |
| ---: | --- |
| 45 | Çağrı düzeni: argümanlar yığında, sonuçlar yerlerine. |
| 46 | Karşılaştırmalar `KARS` üzerinden 0/1'e çevrilir. |
| 47 | `>>` aritmetik kaydırmadır. |
| 48 | `entry` içindeki `yield` programı durdurur. |
| 49 | `panic` mesajı basıp 1 ile çıkar. |

### Eniyileme — kayıt 50–52

Şartname listesine eklenen kurallar, `yield` temizliğinin kısaltılması, kuyruk atlaması.

| No | Karar |
| ---: | --- |
| 50 | İki eniyileme kuralı şartname listesine eklendi. |
| 51 | `yield` temizliği `m + n` komuta indi. |
| 52 | Kuyruk atlaması `DUR` için de uygulanır. |

### Standart kütüphane — kayıt 53–60

`include` çözümü, paket bit düzeni, `print_int`'in tahsissizliği, blok çerçeve düzeltmesi.

| No | Karar |
| ---: | --- |
| 53 | Hem `include` hem çoklu kaynak desteklenir. |
| 54 | `include` yolu önce dosyanın dizinine göre çözülür. |
| 55 | `pack_null_var` ve `hex_hane` kütüphaneye eklendi. |
| 56 | `pack` düzeninde ilk glif en düşük bitlerdedir. |
| 57 | `print_hex` daima 8 hane basar, en üst hane 3 bittir. |
| 58 | `print_int` dizi kullanmaz. |
| 59 | `read_line` tampona sonlandırıcı yazar, bu yüzden `max_len + 1` sözcük ister. |
| 60 | Blok erken sonlanınca çerçeve modeli girişteki hâline geri alınır. |

### Kabuk — kayıt 61–67

Dolaylı çağrı ilkeli ve trambolin, yükleme ofseti denetimi, tek çalışma alanı.

| No | Karar |
| ---: | --- |
| 61 | Dolaylı çağrı, dile gömülü tek bir akış olarak eklendi. |
| 62 | Dolaylı çağrı kendini yamalayan bir trambolinle gerçeklendi. |
| 63 | Disk imajı hâlâ yalnızca kod taşır; veri atlaması açık bir seçimdir. |
| 64 | Yükleme ofseti kabuğun altında olmalı; kabuk bunu denetler. |
| 65 | Kabuk tamponları tek bir çalışma alanının ofsetleridir. |
| 66 | `bellek` yığın penceresini gösteremez. |
| 67 | `ls` girdi doluluğunu adın ilk sözcüğüyle anlar. |

### Altprogram kipi — kayıt 68–71

`--altprogram` bayrağı, `DON` öncesi temizlik, değer döndürme yasağı.

| No | Karar |
| ---: | --- |
| 68 | Altprogram kipi anahtar sözcük değil, üretim ayarı oldu. |
| 69 | Altprogram `DON`'dan önce yerellerini `AT` ile temizler. |
| 70 | Altprogram kipinde `entry` değer döndüremez. |
| 71 | `ornekler/selam.ceky` kaldırıldı. |

### Telemetri ve kıyaslama — kayıt 72–77

Sayaçların semantiği, kıyaslamanın `CIKIS` yazmaması, iş yükü seçimleri.

| No | Karar |
| ---: | --- |
| 72 | `SAYAC_KOMUT` ayrı bir sayaç değil, `dongu`'nun bir kesitidir. |
| 73 | Dökülme sayaçları yalnızca pencere basıncını sayar. |
| 74 | Sayaçlar `yurutmeyi_sifirla` ile temizlenir. |
| 75 | Kıyaslama `CIKIS` yazmıyor. |
| 76 | Collatz üst sınırı parametre değil sabit. |
| 77 | Kıyaslama `1..500` koşuyor. |

### Pencere bütçesi — kayıt 78–84

Çağrı grafiği üzerinden denetim, özyineleme reddi, kabuk tabanının indirilmesi.

| No | Karar |
| ---: | --- |
| 78 | Bütçe denetimi çağrı zinciri üzerinden yapılıyor. |
| 79 | `taban_pencere == 0` bütçeyi zorlamaz. |
| 80 | Özyineleme, taban bildirildiğinde hata. |
| 81 | `yazmac()` donanım sınırında kaldı, bütçe ayrı denetleniyor. |
| 82 | Kabuğun taban penceresi 7'den 4'e indirildi. |
| 83 | `--taban-pencere 5` reddediliyor, `4` kabul ediliyor. |
| 84 | `collatz_opt` sonuçlarını basmıyor. |

### Çerçeve tahliyesi — kayıt 85–90

Tahliyenin hatanın yerini alması, parametrelerin taşınması, negatif ofset adresleme.

| No | Karar |
| ---: | --- |
| 85 | Bütçe aşımı artık önce tahliyeyle karşılanıyor. |
| 86 | Çerçeve açan akışta parametreler de taşınıyor. |
| 87 | Çağrı yapan akışlar, sığsalar bile tahliye ediliyor. |
| 88 | Çerçeve, tahsis tepesine göre negatif ofsetle adreslenir. |
| 89 | Her bildirim yerine kalıcı bir çerçeve yuvası ayrılıyor. |
| 90 | `__cerceve_ptr` kullanılmasa da üretiliyor. |

---

## 7. v1.0'ın yapmadıkları

* **Özyineleme ile sıfır dökülme garantisi yok.** Çağrı grafiğindeki döngünün
  derinliği çalışma zamanında belirlenir; taban bildirildiğinde özyinelemeli akış
  reddedilir.
* **Çağrı argümanları pencereden geçmek zorunda.** İki argümanlı bir çağrı en az iki
  yuva ister; bütçe üçün altına inince tahliye de kurtaramaz.
* **Standart kütüphane dar bütçede pahalıdır.** `print_int`'in tahliyesiz çağrı
  zinciri 11 yuvadır.
* **Disk imajı yalnızca kod taşır.** Diskten yüklenen program arena ve çerçeve
  işaretçilerini kendisini çalıştıran imajdan devralır.
* **Kayan nokta, sanal bellek, ayrıcalık seviyesi yok.** Koruma tek bir bitten (W^X)
  ve tek bir izin yazmacından ibarettir.

---

## Künye

Bu rapordaki her sayı depodan üretildi; hiçbiri tahmin değildir. Kıyaslama rakamları
`ceky kos` çıktısından, pencere derinlikleri `--istatistik` bayrağından, dökülme
ölçümleri `SAYAC_DOKULME` yazmacından alındı.

```bash
cargo test                     # 324 test
cargo clippy --all-targets     # uyarısız

ceky derle-flow ornekler/bench.flow -o bench.bin
ceky kos bench.bin --adim 20000000

ceky derle-flow --kod-adres 0x2000 --altprogram --taban-pencere 4 \
    kutuphane/stdlib.flow ornekler/demo_stdlib.flow --istatistik
```

Kabuk altı dökülme ölçümleri, altprogramın kod alanına girdiği anda sayaçları
sıfırlayan entegrasyon testlerinden alındı (`src/kabuk_testleri.rs`) — kabuğun
kendi açılış dökülmesi ölçüme girmesin diye.
