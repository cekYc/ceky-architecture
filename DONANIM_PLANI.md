# CEKY-31 → FPGA: RTL Tasarım Belgesi

**Hedef:** Tang Nano (Gowin EDA). Bu belge, verilen dört modül planını
öykünücünün **ölçülmüş** davranışına oturtur ve RTL yazmadan önce kapatılması
gereken yedi çelişkiyi işaretler.

## 0. Durum

Bu belge yazıldığında ortamda HDL aracı yoktu; sonrasında Icarus Verilog
kuruldu ve **RTL yazılıp doğrulandı**. Kod ve sonuçlar:
[`donanim/`](donanim/OKUBENI.md).

- **Doğrulanan:** Döner pencere (dökülme/dolma dâhil), ALU + bölücü (3 757
  altın model vektörü), çekirdek (sekiz gerçek `.flow` programı bit-tam),
  bellek/MMIO, UART ve uçtan uca üst modül. Duraklatma ağı 3 çevrimlik bellek
  gecikmesiyle sınandı.
- **Hâlâ doğrulanamayan:** Sentez, yerleşim, zamanlama kapanışı, LUT/DSP
  kullanımı — Gowin EDA kurulu değil. Bu belgedeki hiçbir kaynak sayısı ya da
  `ns` değeri ölçüm değildir; hepsi araç raporundan alınmalıdır.

Aşağıdaki bölümler RTL'in **sözleşmesidir** ve uygulama bu sözleşmeye göre
yazılmıştır; §2'deki yedi çelişkinin hepsi kapatıldı.

---

## 1. Referans model: RTL neyi geçmek zorunda?

Öykünücü bir taslak değil, **altın model**. 517 test bu davranışı kilitliyor;
RTL'in doğruluk ölçütü "makul bir CPU olmak" değil, **`masa.flow`'u aynı
çerçeve tamponuyla koşturmak**.

Somut kabul ölçütü şu üçlüdür:

1. `ornekler/bench.flow` aynı dökülme sayılarını üretmeli (fib(18) → 37 485,
   collatz → 0). Dökülme sayacı mikro-mimarinin **gözlemlenebilir** çıktısıdır;
   farklı bir pencere tasarımı bu sayıyı değiştirir.
2. `ceky baslat sistem.img` maske ROM'dan açılıp 300 kare çizmeli.
3. Özerk açılışın çerçeve tamponu, ana bilgisayarın yüklediği koşununkiyle
   sözcük sözcük aynı olmalı (`ozerk_masaustu_kendini_diskten_acar`).

---

## 2. Plandaki yedi çelişki

Bunlar üslup farkı değil; plan olduğu gibi uygulanırsa ortaya çıkan CPU
mevcut ikilileri **koşturamaz**.

### 2.1 Dökülme bir tuzak değil, olağan hizmettir ⚠ en kritik

> Plan: "Taban + 8 > 64 karşılaştırması yapılır… sınır aşılırsa anında Tuzak
> sinyali gönderilir."

Referansta pencere **8 fiziksel yuvadır** (`PENCERE_BOYU`), 64 değil. Dolu
pencereye `push` yapıldığında en eski eleman (`Y7`) **RAM'e** taşınır ve
program kesintisiz sürer (`src/cpu.rs:1197`):

```rust
if self.derinlik == PENCERE_BOYU {
    let en_eski = self.pencere[self.slot(PENCERE_BOYU - 1)];
    self.dok(en_eski)?;          // 0xF000'e yaz
    self.derinlik -= 1;
}
```

`fib(18)` kıyaslaması **37 485 kez** döküyor ve doğru sonucu veriyor.
Dökülmede tuzak üreten bir donanım, kıyaslama paketinin yarısını ve `sh.flow`
(zincir 17 yuva) ile `bench.flow` (18) gibi bütün derin programları anında
öldürürdü.

**Tuzak yalnızca RAM'deki dökülme alanı dolduğunda** üretilir:
`0xF000..0xFDFF`, 0x0E00 = 3 584 sözcük → `StackOverflow`.

**RTL sonucu:** Pencere modülü bir tuzak hattı değil, bir **bellek portu ve
duraklatma hattı** ister. Dökülme/dolma birer bellek işlemidir; boru hattı
bunlar sürerken durmalıdır. Bu, modülün arayüzünü plandakinden temelden
ayırır.

### 2.2 Pencere tabanı `CAGIR`/`DON` ile değil, `push`/`pop` ile kayar

> Plan: "CAGIR/DON tetikleyicileri, kaydırma miktarı (N)"

Bu mimaride `CAGIR` **pencereye hiç dokunmaz**; dönüş adresi ayrı bir dönüş
yığınına gider (256 sözcük, `VARSAYILAN_DONUS_KAPASITESI`). Taban göstergesi
(`tos_ptr`) yalnızca `push`/`pop` ile bir adım kayar:

```
push: tos_ptr = (tos_ptr + 7) % 8   ; derinlik++
pop : tos_ptr = (tos_ptr + 1) % 8   ; derinlik--
```

Bu ayrım tesadüf değil, projenin merkezî kararı: pencere **yalnızca canlı
değişkenleri** taşır. SPARC tarzı "çağrıda pencere döndür" modeli farklı bir
makinedir ve `.flow` kod üretecinin çerçeve modeliyle uyuşmaz.

**RTL sonucu:** Kaydırma miktarı `N` diye bir girdi yok; tek adımlık artır/azalt
var. Tetikleyiciler `push`/`pop` mikro-işlemleridir (`YUKLE`, `KOP`, `AT`,
`AL … -> PUSH`, ALU'nun `p` biti…), `CAGIR`/`DON` değil.

### 2.3 `pop` bir **dolma** (fill) tetikleyicisidir

Plan bu yolu hiç anmıyor. `pop` sırasında RAM'de dökülmüş eleman varsa biri
geri çekilip `Y7`'ye yerleşir (`src/cpu.rs:1224`). Yani `pop` da bir bellek
işlemi olabilir ve duraklatma gerektirir.

`Dokulme == Dolma` eşitliği testlerle kilitli: iş yükü bittiğinde yığın
girdiği derinliğe döner.

### 2.4 Opcode alanı 6 bit, 5 değil

> Plan: "5-bitlik İşlem Kodu (Opcode)"

`OPCODE_KAYDIRMA = 25`, `OPCODE_MASKESI = 0x3F` → **bit 30:25, 6 bit**. En
büyük opcode `KDON = 0x33` (51); 5 bite sığmaz.

Komut biçimleri (hepsinde opcode 30:25, ilk yazmaç alanı 24:22):

| Biçim | 30:25 | 24:22 | 21:19 | 18 | 17:15 | 17:0 / 21:0 |
| --- | --- | --- | --- | --- | --- | --- |
| R | op | src_a | src_b | p | dst | — |
| I | op | dst | — | — | — | imm22 (21:0, işaretli) |
| M | op | base_y | data_y | p | — | ofset18 (17:0, işaretli) |
| B | op | cond_y | — | — | — | hedef22 (21:0, mutlak kod ofseti) |

`p` biti "sonucu yığına it" demektir (`dst`'e yazmak yerine `push`). Kod
çözücünün pencere modülüne verdiği `push_en` sinyali doğrudan budur.

### 2.5 Z/N bayrağı yok

> Plan: "Çıktılar: 31-bit Sonuç, Sıfır (Z) ve Negatif (N) bayrakları."

Bu mimarinin bayrak yazmacı **yoktur**. `KARS a, b` sonucu (`a<b` → −1,
`a==b` → 0, `a>b` → 1) sıradan bir değer olarak pencereye yazılır; dallanmalar
bir **pencere yuvasını** sınar (`src/cpu.rs:1661`):

```rust
OP_SIFSA => kosul == 0,     // Y[cond_y] == 0
OP_DEGSA => kosul != 0,
OP_POZSA => kosul > 0,
OP_NEGSA => kosul < 0,
```

**RTL sonucu:** Dallanma birimi ALU'dan bayrak almaz; pencereden `cond_y`
okur. Bu, bayrak bağımlılığı olmadığı için boru hattını **basitleştirir** — ama
dallanma bir okuma portu daha ister (ya da mevcut iki porttan biri).

### 2.6 Kesme "vektör adresine sıçramaz", vektörün **içeriğine** sıçrar

> Plan: "Tuzak/Kesme → Vektör adresine (0x0000_0014 vb.) sıçrar."

Vektörler **indekstir**, hedef değil. `0x14` = 20 adresindeki veri hücresi
işleyicinin adresini *taşır* (`src/cpu.rs:438`):

```rust
match self.ram_oku(no) {
    Ok(hedef) if hedef & KOD_BITI != 0 => Some(hedef),
    _ => None,     // vektör kurulu değil
}
```

Hücre kod biti taşımıyorsa vektör **kurulmamış** sayılır ve tuzak yukarı
kabarır (`MissingVector`). Yani kesme yolu bir **dolaylı sıçramadır** ve bir
bellek okuması içerir — SK çoklayıcısı için ek bir çevrim ya da duraklatma
demektir.

Vektör tablosu `0x0000..0x00FF` veri bölgesindedir; `VEKTOR_IRQ0 = 16`, IRQ *n*
→ vektör `16 + n`.

### 2.7 `KOD_YAZMA_IZNI` yürütmeyi değil **yazmayı** yönetir

> Plan: "0x4000_0000 üzeri çalıştırılırken KOD_YAZMA_IZNI açıksa donanım anında
> tuzak üretir."

Ters. İzin **kapalıyken kod bölgesine yazma** tuzaktır; açıkken yazmaya izin
verilir. Yürütme buna hiç bakmaz — bakılsaydı diskten program yükleyen
`sh.flow`, `masa.flow` ve maske ROM'un kendisi çalışamazdı (ROM izni açar,
DMA yapar, kapatır, sonra yüklediği koda atlar).

Doğru koruma kuralı üç maddedir:

1. `SK` kod bölgesi dışına düşerse → `PcInDataSpace`.
2. Kod bölgesine yazma, `KOD_YAZMA_IZNI == 0` iken → `WriteToCode`.
   (Yazan ister `YAZ`, ister disk DMA, ister ağ DMA, ister blitter olsun.)
3. **Maske ROM aralığı hiçbir koşulda yazılamaz** — izin açıkken de, DMA ile
   de. Bu, yükleyicinin kendi kodunu ezmesini fiziksel olarak imkânsız kılar.

---

## 3. Modül 1 — Döner pencere

Plandaki LUTRAM kararı doğru: asenkron okuma şart, çünkü kod çözme ile aynı
çevrimde iki operand okunuyor. 8 × 31 bit = 248 bit; bu boyut zaten BRAM'e
değil dağıtılmış belleğe uygun.

### Arayüz (düzeltilmiş)

```
girdi   clk, rst
girdi   oku_a[2:0], oku_b[2:0]          // mantiksal Yk
cikti   veri_a[30:0], veri_b[30:0]      // asenkron
girdi   yaz_en, yaz_y[2:0], yaz_veri[30:0]
girdi   push_en, pop_en                 // tek adimlik; N yok
cikti   derinlik[3:0]                   // 0..8
cikti   tuzak_bosalma                   // Yk erisimi, k >= derinlik
// --- dokulme/dolma bellek portu (plan bunu hic anmiyor) ---
cikti   bellek_istek, bellek_yaz_mi
cikti   bellek_adres[30:0]              // 0xF000 + dokulme_sayisi
cikti   bellek_yaz_veri[30:0]
girdi   bellek_oku_veri[30:0], bellek_hazir
cikti   mesgul                          // boru hattini duraklatir
cikti   tuzak_tasma                     // dokulme_sayisi >= 0x0E00
```

### Mantıksal → fiziksel çeviri

```
fiziksel(k) = (taban + k) mod 8
```

`mod 8` üç bitte bedava (toplayıcının taşması atılır) — plandaki
"donanımsal toplayıcı" fikri doğru, yalnızca modül 8, modül 64 değil.

### Erişim koruması

`k >= derinlik` iken okuma/yazma `StackUnderflow` üretir. Bu, RTL'de
`oku_a >= derinlik` karşılaştırmasıdır ve **her erişimde** yapılmalıdır;
öykünücüde `y_oku`/`y_yaz` bunu koşulsuz uygular.

### Dökülme/dolma durum makinesi

```
BOSTA ──push_en & derinlik==8──► DOK   : bellek[0xF000+n] <= Y7 ; n++ ; derinlik--
      ──pop_en  & n>0──────────► DOLDUR: Y[derinlik] <= bellek[0xF000+n-1] ; n-- ; derinlik++
```

İkisi de `mesgul` çeker. `n` (dökülmüş sözcük sayısı) modülün içinde bir
sayaçtır; `SAYAC_DOKULME`/`SAYAC_DOLMA` MMIO sayaçları buradan beslenir ve
kabul ölçütü 1'i (kıyaslama sayıları) bu sayaçlar taşır.

---

## 4. Modül 2 — ALU

Plandaki saf kombinasyonel yaklaşım ve DSP kaskadı gözlemi makul. Eklenecek
üç nokta:

**İşlem kümesi.** `TOP, CIK, CRP, BOL, KAL, VE, VEY, OZV, DEGIL, SOL, SAG,
ASAG, KARS` (opcode `0x08..0x14`). Kod çözücü `OP_TOP..=OP_KARS` aralığını tek
blok olarak ALU'ya yönlendirir.

**Bölme tuzaklıdır.** `BOL`/`KAL` sıfır bölene `DivideByZero` üretir; ALU'nun
bir tuzak çıkışı olmalı. Bölme ayrıca 31-bit **işaretli** bölmedir ve tek
çevrimde kapanmaz — burada boru hattı ya da çok çevrimli bir birim
kaçınılmazdır. Plan yalnızca çarpmayı zamanlama riski sayıyor; **asıl risk
bölmedir.**

**Kaydırma doyurulur.** `kaydirma_miktari(b) = min(b, 31)`: 31 ve üstü tüm
miktarlar tam kaydırmadır, mod-32 sarmalı **yoktur**. Verilog'un `<<`
operatörü bunu kendiliğinden yapmaz; açık doyurma gerekir.

**İşaret genişletme.** Operandlar 31 bitlik işaretli değerlerdir (`isaretli()`
bit 30'dan genişletir). RTL'de 32 bitlik yola taşınırken bit 30 çoğaltılmalı,
bit 31 değil.

---

## 5. Modül 3 — SK ve getirme kontrolcüsü

Plandaki öncelik ağı doğru kurulmuş, iki düzeltmeyle:

| Öncelik | Kaynak | Hedef |
| --- | --- | --- |
| 1 | Reset | `0x4000_FF80` (maske ROM tabanı) |
| 2 | Tuzak / IRQ | **`bellek[vektör_no]`** — dolaylı, bir okuma çevrimi |
| 3 | Dallanma | `KOD_BITI \| hedef22` (mutlak kod ofseti; SK'ya eklenmez) |
| 4 | Varsayılan | `SK + 1` |

**Dallanma hedefi göreli değil mutlaktır.** Plan "22-bitlik ofset hedef adrese
eklenir" diyor; `b()` kodlayıcısı ve `ATLA` yürütmesi hedefi doğrudan kod
ofseti olarak kullanır. Bu, `ATLA 0`'ın maske ROM'dan işletim sisteminin
başına sıçramasını mümkün kılan şeydir.

**Reset adresi kod boyuna bağlıdır:** `ROM_OFSETI = 0x1_0000 − 128`. Kod
bölgesi FPGA'da 64 K sözcükten küçük tutulursa ROM adresi de kayar; RTL'de
parametre olmalı.

### Adres kod çözücü (kesin harita)

| Aralık | Bölge | Not |
| --- | --- | --- |
| `0x0000_0000..0x0000_00FF` | Vektör tablosu | Sıradan RAM |
| `0x0000_0204` | `__cerceve_ptr` | `.flow` sistem sözcüğü |
| `0x0000_0300` | `__arena_ptr` | `.flow` sistem sözcüğü |
| `0x0000_1000..0x0000_103F` | IPL dizin tamponu | Maske ROM kullanır |
| `0x0001_0000` / `0x0002_2C00` | Ön / arka çerçeve tamponu | 320×240 |
| `0x0000_F000..0x0000_FDFF` | Dökülme alanı | 3 584 sözcük |
| `0x0000_FE00..0x0000_FFFF` | **MMIO** | 42 yazmaç; RAM'den önce süzülür |
| `0x4000_0000..0x4000_FF7F` | Kod bölgesi | W^X kapısı |
| `0x4000_FF80..0x4000_FFFF` | **Maske ROM** | Salt okunur, DMA da yazamaz |

Dökülme alanının üst sınırı (`0xF000 + 0x0E00 = 0xFE00`) tam olarak MMIO
penceresinin başıdır; bu bir tesadüf değil, yapılandırma doğrulaması bunu
zorunlu kılıyor.

---

## 6. Modül 4 — Boru hattı ve duraklatma

Plandaki 3 aşama (Getir → Çöz/Oku → Yürüt/Yazgeri) bu ISA'ya uygun, çünkü
bayrak bağımlılığı yok (bkz. 2.5). Ama **duraklatma kaynakları plandakinden
fazladır**:

| Kaynak | Neden |
| --- | --- |
| Komut getirme | Harici PSRAM/Flash gecikmesi (plandaki tek kaynak) |
| **Pencere dökülmesi** | `push` doluyken RAM yazması (2.1) |
| **Pencere dolması** | `pop` sonrası RAM okuması (2.3) |
| **Veri erişimi** | `AL`/`YAZ` aynı belleği kullanır |
| **Kesme vektörü** | Dolaylı sıçramanın okuması (2.6) |
| **Disk / ağ / blitter DMA** | Öykünücüde atomik; RTL'de çok çevrimli |
| **Bölme** | Tek çevrimde kapanmaz (§4) |

`Stall` yüksekken: SK artmaz, pencereye yazılmaz, dönüş yığınına itilmez,
MMIO yan etkileri tetiklenmez. Son madde önemli: `KONSOL_OKU` ve `KLAVYE_KOD`
okumaları **yıkıcıdır** (kuyruktan düşürür); duraklatma sırasında tekrar
okunurlarsa veri kaybolur.

### Öykünücüde atomik olan, RTL'de olmayan işler

Öykünücü şunları tek komutun içinde bitirir; RTL'de hepsi çok çevrimlidir ve
`MESGUL` bitleri **gerçekten** gözlemlenebilir hâle gelir:

- Disk sektör aktarımı (`DISK_DURUM` bit 0)
- Ağ isteği (`WNIC_DURUM` bit 0) — üstelik ağ gecikmesi milisaniyeler
- Blitter dolgusu (`VPU_DURUM` bit 1)
- Bağlam kaydet/yükle (112 sözcüklük TCB kopyası)

Yazılım tarafı buna **zaten hazır**: `.flow` sürücüleri yoklama döngüsü
yazmıyor ama MMIO sözleşmesi bitleri tanımlıyor. RTL'e geçerken `ag.flow` ve
disk sürücüsüne yoklama döngüleri eklemek gerekecek — ve `yield ()`'in
`.flow`'da **döndüğü**, beklemediği unutulmamalı (karar 127); döngü gövdesi
boş bir ifade olmalı.

**Disk için bu gerçekleşti.** SD kart denetleyicisi taşınırken iki yer bu
tahmini doğruladı: maske ROM (`onyukleyici.rs`) ve `fs_sektor_oku`
(`kutuphane/cekyfs.flow`). İkisi de `DISK_DURUM`'un meşgul bitini yokluyor
artık; öykünücüde döngü ilk turda çıktığı için davranış değişmedi. Bir tahmin
daha tuttu ve bir tanesi tutmadı: sürücüde yeni bir hücre gerekmedi (yoklama
sayacı ölü bir parametrenin üstüne yazılıyor), ama **açılışta kartın hazır
olmaması** planda hiç anılmıyordu — ilklendirme ~44 000 çevrim sürüyor ve o
pencerede `DISK_KAPASITE` 0 okunuyor. Çözüm aynı yoklama kalıbının kartı da
beklemesi oldu (bkz. karar 229).

---

## 7. Doğrulama planı

Altın model elde olduğu için RTL doğrulaması pahalı olmak zorunda değil:

1. **Komut düzeyi eş-simülasyon.** Öykünücüye her komuttan sonra durumu
   (SK, pencere, `tos_ptr`, derinlik, dökülme sayacı) döken bir iz çıkışı
   eklenir; testbench aynı izi RTL'den üretip karşılaştırır. `Cpu` alanlarının
   çoğu zaten `pub` ve `pencere_dokumu()` mevcut.
2. **Kıyaslama eşitliği.** `bench.flow` RTL'de aynı dökülme sayılarını
   vermeli. Bu, mikro-mimarinin en hassas göstergesi.
3. **Açılış zinciri.** `sistem.img` ile maske ROM → DMA → masaüstü. Geçerse
   disk denetleyicisi, W^X, dolaylı sıçrama ve pencere yönetimi birlikte
   çalışıyor demektir.
4. **Çerçeve tamponu karşılaştırması.** 300 kare sonunda 76 800 sözcüklük
   tamponun özeti (checksum) öykünücününkiyle aynı olmalı.

---

## 8. Uygulama ve sonraki adım

Sözleşme uygulandı; modüller ve doğrulama sonuçları
[`donanim/OKUBENI.md`](donanim/OKUBENI.md) içindedir.

| Modül | Durum |
| --- | --- |
| `pencere.v` | ✅ dökülme/dolma durum makinesi dâhil |
| `alu.v`, `bolucu.v` | ✅ 3 757 altın model vektörü, 0 hata |
| `cekirdek.v` | ✅ dört `.flow` programı bit-tam |
| `bellek.v` | ✅ adres kod çözücü, W^X, MMIO |
| `uart_tx.v`, `ceky31.v` | ✅ pinden çıkan bayt dizisi doğrulandı |
| Kesme birimi | ✅ IRQ0/`KDON`/`SISTEM`, bağlam serileştirme, tam tahliye |
| Boru hattı | ⛔ çok çevrimli FSM ile bring-up yapıldı |
| Disk okuma (SD + DMA) | ✅ maske ROM makineyi karttan açıyor |
| Disk yazma / VPU / ağ | ⛔ RTL'e taşınmadı |

### Kesme birimi (sonradan eklendi)

Bring-up sırasında kapsam dışı bırakılmıştı: `SISTEM`/`KDON`/IRQ tuzak
üretiyordu ve gerekçe "`.flow` programları kesme kullanmaz" idi. Öykünücü ön
alımlı çizelgelemeye geçince bu gerekçe düştü ve birim eklendi:

| Parça | Adres / komut | Durum |
| --- | --- | --- |
| Küresel `IE` | `KES_AC` / `KES_KAP` | ✅ |
| IRQ0 gönderimi (vektörden dolaylı sıçrama) | vektör 16 | ✅ |
| Zamanlayıcı bloğu | `0xFE50..0xFE52` (+`0xFE05` takma ad) | ✅ |
| Tam pencere tahliyesi | `KONTROL` bit 2 | ✅ |
| Kesme çerçevesi penceresi | `0xFE0E` / `0xFE0F` | ✅ |
| Bağlam serileştirme | `0xFE07` / `0xFE08` | ✅ |
| Kesmeden dönüş | `KDON` | ✅ |
| Görev bitişi (dönüş yığını boşalması) | vektör 5 | ✅ |
| Yazılım kesmesi | `SISTEM` → vektör 32 | ✅ |
| İç içe kesme | — | ⛔ çerçeve tek derinlik |

Üç tasarım kararı plandan ayrıldı ve gerekçeleri
[`donanim/OKUBENI.md`](donanim/OKUBENI.md) içindedir: sayacın çevrim yerine
**komut** sayması, dökülme/dönüş yığınlarının kopyalanmak yerine bir taban
göstergesiyle **taşınması**, ve çerçevenin tek derinlik olması.

Doğrulama iki katmanlıdır. `coklu_gorev` programı altın modelle bit-tam aynı
koşar (174 476 komut, 141 bayt); `coklu_gorev_tb.v` ise pin seviyesinde
gönderim sayısını, vektör okumasını ve çizelgeleyicinin derinlik 0'da uyanıp
uyanmadığını sınar.

**Boru hattı neden ertelendi?** Bu ISA'da komutların çoğu zaten duraklatıyor
(§6): pencere dökülmesi, veri erişimi, bölme, kesme vektörü. Nerdeyse her
komutun duraklattığı bir boru hattı, çok çevrimli bir çekirdeğin üzerine
yalnızca tehlike mantığı ekler. Önce altın modele bit-tam eşitlik kilitlendi;
boru hattı artık aynı `sina.sh` altında güvenle eklenebilir — eşitlik bozulursa
test söyler.
