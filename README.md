# yigin31 — 31-Bit Pencereli Yığın İşlemcisi

Sözcük adreslemeli, 31-bit genişlikte deneysel bir işlemcinin Rust emülatör
çekirdeği, montaj derleyicisi, komut satırı aracı ve canlı TUI hata
ayıklayıcısı.

Emülatör çekirdeği harici bağımlılık kullanmaz; `ratatui` ve `crossterm`
yalnızca `ceky izle` hata ayıklayıcısı içindir ve varsayılan `tui` özelliğine
bağlıdır. `cargo build --no-default-features --lib` saf, bağımlılıksız
çekirdeği derler.

```bash
cargo run                             # emülatörün iki doğrulama gösterimi
cargo test                            # 247 birim testi + 1 doküman testi
cargo run --bin ceky -- derle ornekler/merhaba.ceky
cargo run --bin ceky -- kos ornekler/merhaba.bin      # CEKY 31-BIT CALISIYOR!
cargo run --bin ceky -- kos ornekler/kesme_yanki.ceky # klavye kesmesiyle yanki
cargo run --bin ceky -- kos ornekler/mini_os.ceky     # AAAAAABBBBBBAAAAAA...
cargo run --bin ceky -- izle ornekler/toplam.ceky     # canli hata ayiklayici
cargo run --bin ceky -- derle-flow ornekler/tam_akis.flow  # .flow -> .bin
```

## Kaynak düzeni

| Dosya | İçerik |
| --- | --- |
| `src/lib.rs` | Kelime sabitleri, işaret genişletme yardımcıları |
| `src/komut.rs` | Opcode sabitleri, bit parselleme (`Komut::coz`), sökme (`sokum`) |
| `src/cpu.rs` | `Cpu`, `CpuTrap`, yığın penceresi, bellek koruması, `adimi_calistir` |
| `src/montaj.rs` | R/I/M/B biçimleri için makine kodu kodlayıcıları |
| `src/derleyici.rs` | `.ceky` / `.asm` metnini ikiliye çeviren iki geçişli derleyici |
| `src/ikili.rs` | Çalıştırılabilir dosya biçimi ve emülatöre yüklenmesi |
| `src/cevre.rs` | MMIO adres haritası, IRQ hatları, `IoArayuzu`, G/Ç cihazları ve sanal disk |
| `src/disk_imaji.rs` | Derlenmiş programlardan önyüklenebilir disk imajı üretir |
| `src/tui.rs` | `ceky izle` canlı hata ayıklayıcısı (yalnızca `tui` özelliğiyle) |
| `src/dil/lexer.rs` | Yüksek seviyeli dilin sözcükleyicisi (jetonlar, konum bilgisi) |
| `src/dil/ast.rs` | Soyut sözdizim ağacının veri modelleri |
| `src/dil/parser.rs` | Özyinelemeli inişli ayrıştırıcı ve mimari kısıt denetimleri |
| `src/dil/anlamsal.rs` | Sembol tablosu, tip denetimi ve donanım kısıtları |
| `src/dil/kod_uretec.rs` | AST'den `.ceky` montaj metni üreten arka yüz |
| `src/dil/eniyileme.rs` | Komut düzeyinde peephole eniyileme geçişi |
| `ornekler/mini_os.ceky` | Zaman dilimli iki görevli mini çekirdek |
| `ornekler/yukleyici_os.ceky` | Diskten program yükleyen çekirdek |
| `ornekler/kullanici_prog.ceky` | Diskten yüklenen bağımsız kullanıcı programı |
| `src/ornek_program.rs` | Doğrulama programlarının makine kodu |
| `src/main.rs` | Emülatör gösterim sürücüsü |
| `src/bin/ceky.rs` | `ceky` komut satırı aracı |
| `ornekler/` | Örnek montaj kaynakları |

## `ceky` komut satırı aracı

```
ceky derle        <kaynak.ceky|.asm> [-o <cikti.bin>]
ceky derle-flow   <kaynak.flow> [-o <cikti>] [--asm] [--no-opt] [--istatistik]
ceky kos          <dosya> [--adim <n>] [--disk <imaj.img>]
ceky sok          <dosya>
ceky izle         <dosya> [--disk <imaj.img>] [--hiz <ms>]
ceky disk-olustur --cikis <imaj.img> <program>...
```

`kos` ve `sok` hem derlenmiş `.bin` dosyalarını hem de kaynak metni kabul eder:
dosya `CEKY` imzasıyla başlıyorsa ikili, aksi hâlde kaynak olarak işlenir.
`-o` verilmezse çıktı, kaynağın yanında `.bin` uzantısıyla oluşur.

`kos` sırasında programın konsol çıkışı `stdout`'a, emülatörün durum satırları
`stderr`'e gider; böylece program çıktısı boru hattında temiz kalır. Program
`CIKIS` yazmacına yazarak kendi çıkış kodunu belirleyebilir (işletim sistemine
alt 8 bit ulaşır).

Derleme hataları dosya adı ve satır numarasıyla bildirilir, çıkış kodu 1 olur:

```
ceky: hatali.asm: satir 3: hedef Y0..Y7 veya PUSH olmali, 'Y9' bulundu
```

Çalışma zamanı tuzakları da hatayı üreten `SK` ile birlikte raporlanır:

```
Bitis: TUZAK - sifira bolme (SK=0x40000002)
```

## Montaj dili

Her satır isteğe bağlı etiketler, ardından bir komut veya yönerge içerir. `;`
veya `#` sonrası satır sonuna kadar yorumdur. Mnemonikler, yazmaç adları
(`Y0`..`Y7`), `PUSH` ve yönergeler büyük/küçük harfe duyarsız; etiketler
duyarlıdır. Sayılar ondalık, `0x` onaltılık veya `0b` ikilik yazılır; okunurluk
için `_` ayırıcı kullanılabilir.

```
dongu:  TOP Y1, Y0 -> Y1     ; sonucu Y1'e yaz  (P = 0)
        TOP Y1, Y0 -> PUSH   ; sonucu yigina it (P = 1)
        DEGIL Y1 -> Y0       ; tek islenenli
        KOP Y0
        DEG Y0, Y2
        AL  [Y1 +4] -> Y0    ; ofset istege baglidir: [Y1] de gecerlidir
        YAZ Y0 -> [Y1 -2]
        SIFSA Y0, dongu
        ATLA dongu
        YUKLE -7
        TOPLA_S Y0, +1
        DUR
```

### Yönergeler

| Yönerge | Anlamı |
| --- | --- |
| `.kod` | Sonraki satırlar kod bölgesine (varsayılan) |
| `.veri` | Sonraki satırlar veri bölgesine |
| `.adres <n>` | Bulunulan bölümün konum sayacını `n` yapar |
| `.kelime <d>[, <d>...]` | Sabit kelimeler yerleştirir |
| `.ayir <n>` | `n` kelimelik yer atlar (dosyaya yazılmaz) |
| `.metin "..."` | Metni sözcük başına bir bayt olarak yazar, sonuna `0x00` ekler |
| `.vektor <no>, <hedef>` | Vektör tablosunun `no` hücresine yordam adresi yazar |
| `.giris <etiket>` | Giriş noktasını belirler (varsayılan: sıfırlama vektörü) |

Metin sabitleri `\n`, `\t`, `\r`, `\0`, `\\`, `\"` ve `\xNN` kaçışlarını
destekler. Etiket, metnin ilk karakterinin adresini gösterir:

```
.veri
.adres 0x200
METIN:  .metin "CEKY 31-BIT CALISIYOR!\n"
```

Kod bölümündeki etiketler tam adrestir (bit 30 set); veri bölümündekiler çıplak
ofsettir. Dallanma komutları her iki gösterimi de kabul eder ve 22 bitlik alana
kod bölgesi ofsetini yazar.

Sökme çıktısı bu sözdiziminin bir alt kümesidir: bir ikili `ceky sok` ile
sökülüp yeniden derlendiğinde bayt bayt aynı dosyayı verir.

## İkili dosya biçimi

28 baytlık başlık ve ardından gelen kod/veri kelimeleri. Tüm alanlar 32-bit
küçük sonlu; kelimeler 31 bite maskelenmiş olarak saklanır.

```text
ofset  alan
0      sihir  "CEKY"
4      surum  (= 1)
8      giris        (31-bit baslangic adresi, bit 30 = 1)
12     kod_tabani   (31-bit adres, bit 30 = 1)
16     kod_sayisi   (kelime)
20     veri_tabani  (31-bit adres, bit 30 = 0)
24     veri_sayisi  (kelime)
28     kod kelimeleri, ardindan veri kelimeleri
```

Çözümleme sırasında imza, sürüm, dosya uzunluğu, adreslerin doğru bölgede olması
ve her kelimenin 31 bite sığması denetlenir.

## Çevre birimleri (MMIO)

Veri bölgesindeki `0xFE00`..`0xFFFF` aralığı (512 sözcük) RAM değil, çevre
birimi penceresidir. Buraya yapılan `AL`/`YAZ` işlemleri belleğe hiç dokunmaz;
pencere, yapılandırılan RAM boyutundan bağımsız olarak daima eşlenmiştir.

| Adres | Ad | `AL` | `YAZ` |
| --- | --- | --- | --- |
| `0xFE00` | `KONSOL_YAZ` | daima 0 | alt 8 biti konsola basar ve boşaltır |
| `0xFE01` | `KONSOL_OKU` | bir bayt; kuyruk boşsa -1 (`0x7FFF_FFFF`) | etkisiz |
| `0xFE02` | `KONSOL_DURUM` | bit 0 = TX hazır (daima 1), bit 1 = RX hazır | etkisiz |
| `0xFE03` | `ZAMANLAYICI` | yürütülen komut sayısı | etkisiz |
| `0xFE04` | `CIKIS` | daima 0 | işlemciyi durdurur, değer çıkış kodu olur |
| `0xFE05` | `ZAMANLAYICI_ESIK` | kalan geri sayım | IRQ0 periyodunu kurar (0 = kapalı) |
| `0xFE06` | `KESME_MASKESI` | etkin IRQ maskesi | maskeyi değiştirir |
| `0xFE07` | `BAGLAM_KAYDET` | daima 0 | kesme çerçevesini yazılan TCB adresine kaydeder |
| `0xFE08` | `BAGLAM_YUKLE` | daima 0 | kesme çerçevesini yazılan TCB'den yükler |
| `0xFE10` | `DISK_SEKTOR` | hedef sektör (LBA) | hedef sektörü seçer |
| `0xFE11` | `DISK_RAM_HEDEF` | aktarım adresi | aktarımın RAM tarafını belirler |
| `0xFE12` | `DISK_KOMUT` | daima 0 | 1 = diskten oku, 2 = diske yaz |
| `0xFE13` | `DISK_DURUM` | 0 boşta, 1 meşgul, 2 hata | etkisiz |
| `0xFE14` | `DISK_KAPASITE` | sektör sayısı (disk yoksa 0) | etkisiz |
| `0xFE15` | `KOD_YAZMA_IZNI` | izin bayrağı | 0 dışında bir değer kod bölgesine yazmayı açar |

Aralıktaki tanımsız adresler ayrılmıştır: okumaları 0 döner, yazmaları etkisizdir.

### G/Ç soyutlaması

İşlemci dış dünyaya `Box<dyn IoArayuzu>` üzerinden bağlanır:

```rust
pub trait IoArayuzu {
    fn tx_yaz(&mut self, bayt: u8);
    fn rx_oku(&mut self) -> Option<u8>;
    fn rx_hazir_mi(&self) -> bool;
    /// Cihazın biriktirdiği IRQ hatları; okununca temizlenir (varsayılan: 0).
    fn kesme_bitlerini_al(&mut self) -> u32 { 0 }
}
```

Üç hazır uygulama vardır: `BosIo` (varsayılan; çıkış yutulur, giriş boştur),
`TamponIo` (testler için bellek içi tamponlar; `cikti_tutamaci()` ile yazılanlar
okunur) ve `TerminalIo` (`ceky kos`'un kullandığı gerçek terminal).
`cpu.io_ayarla(Box::new(...))` cihazı değiştirir.

`TerminalIo`, `stdin`'i ayrı bir iş parçacığında okuyup kuyruğa aldığı için
`rx_oku` hiçbir zaman bloklamaz; okuyucu, program `KONSOL_OKU` veya
`KONSOL_DURUM` yazmacına ilk kez dokunana kadar başlatılmaz. Terminal satır
arabellekli olduğundan baytlar kuyruğa ancak Enter'a basıldığında girer; ham
(raw) kip işletim sistemi çağrıları gerektirir ve bu proje harici bağımlılık
kullanmaz.

## Kesmeler, istisnalar ve vektör tablosu

Veri belleğinin ilk 256 sözcüğü (`0x0000`..`0x00FF`) vektör tablosudur. Her
hücre bir yordamın kod adresini (bit 30 set) tutar; hücre kod adresi
taşımıyorsa vektör "kurulmamış" sayılır.

| No | Tür | Tetikleyen |
| --- | --- | --- |
| 0 | Sıfırlama | İşlemci başlarken `SK` buradan yüklenir |
| 1 | İstisna | Tanımsız opcode |
| 2 | İstisna | Bellek koruma veya adres ihlali |
| 3 | İstisna | `BOL` / `KAL` sıfır bölen |
| 4 | İstisna | Yığın taşması (dökülme alanı veya dönüş yığını) |
| 16 | IRQ0 | Zamanlayıcı periyodu doldu |
| 17 | IRQ1 | Konsoldan yeni bayt geldi |
| 32 | Yazılım | `SISTEM` komutu |

### Yeni komutlar

| Mnemonik | Opcode | İşlev |
| --- | --- | --- |
| `KES_AC` | `0x07` alt 1 | `kesme_etkin = true` |
| `KES_KAP` | `0x07` alt 2 | `kesme_etkin = false` |
| `SISTEM` | `0x32` | 32 numaralı vektöre yazılımsal kesme |
| `KDON` | `0x33` | Kesme yordamından dönüş (IRET) |

`0x07` ailesinde alt işlem kodu `SRC_A` alanındadır; tanımsız alt işlemler
`InvalidOpcode` üretir.

### Yürütme döngüsü

Her adımın başında bekleyen ve maskeden geçen bir IRQ varsa o adımda komut
yürütülmez: `KesmeCercevesi { donus_sk, onceki_ie }` kesme yığınına itilir,
`kesme_etkin` kapatılır ve `SK` vektördeki adrese taşınır. `KDON` çerçeveyi
geri yükler. Komut bir tuzak üretirse aynı mekanizma ilgili istisna vektörünü
kullanır.

```
BASLA:  KES_AC              ; kesmeleri ac
BEKLE:  ATLA BEKLE          ; ana dongu: hicbir yoklama yok

UART_ISR:
        YUKLE 0xFE01
        AL [Y0 +0] -> PUSH  ; gelen bayti oku
        ...
        KDON                ; kesildigi yere don
```

`ornekler/kesme_yanki.ceky` bunun tam çalışan hâlidir.

### Bağlam ve `KDON`

Kesme çerçevesi tam bağlam taşır: `SK`, `IE`, pencere, `tos_ptr`, pencere
derinliği, dönüş yığını ve RAM'e dökülmüş yığın elemanları. `KDON` bunların
hepsini geri yükler. Bunun iki sonucu vardır:

* Kesme yordamı yığını dengelemek zorunda değildir; kesilen görevin penceresini
  serbestçe kullanabilir.
* Yordamın pencerede yaptığı değişiklikler kesilen göreve **sızmaz**. Sonuç
  aktarımı bellek üzerinden yapılır.

## Çoklu görev ve görev kontrol bloğu (TCB)

Zamanlama mantığı tamamen assembly'de yazılabilsin diye iki MMIO yazmacı
bağlamı RAM'e serileştirir. Her görev ardışık 112 sözcük kaplar:

| Ofset | Alan | Açıklama |
| --- | --- | --- |
| `+0` | `SK` | Program sayacı (bit 30 set) |
| `+1` | `TOS_PTR` | Dairesel pencere tepe indeksi |
| `+2..+9` | Pencere | Pencerenin **ham** sözcükleri (`Yk = pencere[(tos_ptr + k) % 8]`) |
| `+10` | `DOKULME_BOYUTU` | Dökülme yığınındaki eleman sayısı |
| `+11` | `DONUS_BOYUTU` | Dönüş yığınındaki eleman sayısı |
| `+12` | `DERINLIK` | Penceredeki geçerli eleman sayısı |
| `+13` | `KESME_ETKIN` | Görevin `IE` bayrağı |
| `+14..+15` | Rezerve | Kullanılmıyor (0) |
| `+16..+79` | Dökülme yedeği | Göreve özel 64 sözcük |
| `+80..+111` | Dönüş yedeği | Göreve özel 32 sözcük |

Derin yığın verileri TCB başlığının hemen ardındaki göreve özel alanlarda
durur, bu yüzden görevler birbirinin yığınını ezmez.

`BAGLAM_KAYDET` (`0xFE07`) o anki kesme çerçevesini bu yapıya yazar;
`BAGLAM_YUKLE` (`0xFE08`) çerçeveyi yapıdan doldurur. İkisi de kesme çerçevesi
yokken `MissingInterruptFrame`, TCB çevre birimi penceresine taşarsa
`MemoryFault` üretir.

Zamanlayıcı kesmesi içinde tipik sıra şudur:

```
YAZ tcb_mevcut -> [0xFE07]      ; kesilen gorevi kaydet
...                              ; sirayi degistir
YAZ tcb_siradaki -> [0xFE08]    ; siradakini cerceveye yukle
YAZ dilim -> [0xFE05]           ; zaman dilimini yeniden kur
KDON                             ; yeni gorevi uyandir
```

`ornekler/mini_os.ceky` iki sonsuz görevi bu şekilde 100 komutluk dilimlerle
dönüşümlü koşturur:

```
$ ceky kos ornekler/mini_os.bin
AAAAAABBBBBBBAAAAAAABBBBBBAAAAAABBBBBBAAAAAABBBBBB...
```

## Yüksek seviyeli dil ön ucu (`src/dil/`)

31-bit sözcük tabanlı, bayt varsayımı taşımayan bir dilin sözcükleyicisi,
soyut sözdizim ağacı ve elle yazılmış özyinelemeli inişli ayrıştırıcısı.
Harici ayrıştırıcı kütüphanesi kullanmaz.

```
flow divmod(cell num, cell den) -> (cell q, cell r) =>
    guard den != 0 else =>
        panic("zero division")
    [: end :]
    yield (num / den, num % den)
[: end :]

entry main =>
    alloc buffer[16] in @data
    divmod(42, 5) ~> (cell quotient, cell remainder)
    @io[0xFE00] <~ ('0' + remainder) as glyph
    yield (quotient)
[: end :]
```

Kullanımı:

```rust
let program = yigin31::dil::parse(kaynak, "divmod.flow")?;
```

### Sözcüksel kurallar

| Öğe | Yazımı |
| --- | --- |
| Tipler | `cell` (31-bit), `imm` (22-bit), `half` (15-bit), `glyph` (7-bit), `pack` (4×7-bit), `fixed` (15.16) |
| Diyarlar | `@data`, `@code`, `@io` |
| Blok ayraçları | `=>` başlatır, `[: end :]` kapatır |
| Veri akış okları | `~>` atama, `<~` G/Ç yazma, `->` dönüş tipi |
| Sayı sabitleri | `42`, `0x2A`, `0b101010`, `_` ayırıcı; 31-bit sınırında |
| Karakter / metin | `'A'` (7-bit ASCII), `"TEXT"`; `\n \t \r \0 \\ \' \" \xNN` kaçışları |
| Yorum | `--` ile satır sonuna kadar |

Her jeton `satir` ve `sutun` taşır; hatalar
`dosya.flow:2:5: Beklenmeyen sembol: '#'` biçiminde raporlanır.

### İfade öncelikleri

Gevşekten sıkıya: `as` < `|` < `^` < `&` < `==` `!=` < `<` `<=` `>` `>=` <
`<<` `>>` < `+` `-` < `*` `/` `%` < tekli `-` `~` < birincil.

### Ayrıştırma anındaki mimari denetimler

* `yield` listesi 8 elemanı aşamaz (donanımsal pencere `Y0..Y7`); aşarsa
  `Hardware stack window limits maximum yield to 8 cells` hatası verilir.
* `alloc` yalnızca `@data` diyarına yapılabilir.
* `<~` yalnızca `@io[...]` hedefine yazabilir.

### Anlamsal çözümleme

Tamsayı benzeri tipler genişliklerine göre sıralanır:
`glyph` (7) < `half` (15) < `imm` (22) < `cell` (31). Genişletme örtük,
daraltma `as` ister. `pack` ve `fixed` bu sıralamanın dışındadır; tamsayılarla
dönüşümsüz karıştırılamazlar. Tamsayı sabitleri sığdıkları en dar tipi alır,
böylece `65 ~> glyph c` dönüşüm istemeden çalışır.

Denetlenenler: tanımsız değişken/akış, çağrı ve `yield` sayı uyumu, çoklu
bağlamanın 8 sınırı (`Hardware stack window limits return bindings to 8 cells`),
tek `entry` kuralı, yinelenen akış adı, kapsam kapanışı ve diyar güvenliği.

### Kod üretimi

Yazmaç tahsisi yoktur; üreteç soyut bir çerçeve tutar ve her değişkeni bir
pencere ofsetine eşler. Her ifade sonucunu `Y0`'da bırakır.

| Yapı | Üretilen kalıp |
| --- | --- |
| `val ~> cell x` | değer hesaplanır, üstteki yuva `x` adını alır |
| `val ~> x` | `DEG Y0, Yk` ile yuvaya takas, geçici `AT` ile atılır |
| `f(a, b)` | argümanlar itilir, `CAGIR akis_f` |
| `yield (r0, r1)` | sonuçlar itilir, altındaki çerçeve `DEG`/`AT` ile çekilir, `DON` |
| `guard c else` | `SIFSA Y0, aksi` ile dallanma |
| `loop c` | `dongu_bas` etiketi, `SIFSA Y0, dongu_son`, `ATLA dongu_bas` |
| `alloc b[n]` | `__arena_ptr` okunur, `b`'ye verilir, `n` kadar ilerletilir |
| `@io[r] <~ v` | `YAZ Y1 -> [Y0 +0]` |
| `b[i]` | `TOP` ile adres, `AL [Y0 +0] -> Y0` |

`Yk` alanı 3 bittir: yalnızca en üstteki 8 yuva adreslenebilir. Daha derin bir
erişim gerekirse üreteç açık bir hata verir
(`Value lives N slots deep; the hardware window addresses only 8`).

Örnek boru hattı:

```bash
ceky derle-flow ornekler/tam_akis.flow --asm -o tam_akis.ceky   # montaj metni
ceky derle-flow ornekler/tam_akis.flow -o tam_akis.bin          # tek adimda ikili
ceky kos tam_akis.bin
```

```
OK
Bitis: CIKIS kodu 0 (34 komut yurutuldu)
```

### Eniyileme

Kod üreteci komutları önce ara temsil (`KomutTaslagi`) olarak biriktirir;
`dil/eniyileme.rs` bu liste üzerinde sabit noktaya kadar (en çok 10 geçiş)
peephole kuralları işletir. Eniyileme varsayılan olarak açıktır; `--no-opt`
kapatır, `--istatistik` kazancı `stderr`'e yazar.

```
$ ceky derle-flow ornekler/tam_akis.flow --istatistik
Eniyileme: 59 komut -> 40 komut (%32.2 kazanc)
```

**Koşul füzyonu (kod üreteci).** `guard` ve `loop` koşulları ara `0/1`
değerine dönüştürülmez. `KARS a, b` sonucu (`a<b` → -1, `a==b` → 0, `a>b` → 1)
doğrudan sınanır; koşul **yanlışken** aksi dala gidilir:

| Koşul | Üretilen dallanma(lar) |
| --- | --- |
| `a == b` | `DEGSA` |
| `a != b` | `SIFSA` |
| `a < b` | `POZSA` + `SIFSA` |
| `a > b` | `NEGSA` + `SIFSA` |
| `a <= b` | `POZSA` |
| `a >= b` | `NEGSA` |

Koşul bir karşılaştırma değilse (`guard bayrak else`) değer hesaplanır ve
`SIFSA` ile sınanır. Değer konumundaki karşılaştırmalar (`(a < b) as glyph`)
`0/1` üretmeye devam eder.

**Peephole kuralları.**

| Kalıp | Sonuç |
| --- | --- |
| `YUKLE v` + `AT`, `KOP Yk` + `AT` | silinir |
| `TOPLA_S Ya, 0` | silinir |
| `TOPLA_S Ya, c1` + `TOPLA_S Ya, c2` | `TOPLA_S Ya, c1+c2` (22-bit sınırıyla) |
| `DEGIL Ya -> Ya` iki kez | silinir |
| `YUKLE x` + `YUKLE y` + `ALU Y1, Y0 -> Y1` + `AT` | `YUKLE f(x,y)` |
| `YUKLE v` + `YUKLE adr` + `YAZ Y1 -> [Y0 +0]` + `AT` + `AT` | `YUKLE v` + `YAZ Y0 -> [Y0 +adr-v]` + `AT` |
| `ATLA`/`DON`/`DUR` sonrası etikete kadar | budanır |
| Hemen altındaki etikete `ATLA` | silinir |
| Hedefinde yalnızca `DON`/`DUR` olan `ATLA` | o komutla değişir |

Yorumlar kalıp eşlemede saydamdır; etiketler değildir (başka bir yoldan
gelinen nokta kalıbı böler).

## Canlı hata ayıklayıcı (`ceky izle`)

Emülatörü adım adım yürüten, durumu dört panelde gösteren TUI. Program çıktısı
gerçek terminale değil arayüzdeki sanal konsol tamponuna gider, böylece ekran
bozulmaz.

```
┌ 1. Kod ve Sokum (SK'ye kilitli) ───────────────┐┌ 2. Yigin Penceresi ────────────────────────────┐
│    0x40000004  06000000  KOP Y0                ││  Y0 (TOS) : 0x00000007 (7)                     │
│ -> 0x40000005  623FFFF5  TOPLA_S Y0, -11       ││  Y1       : 0x00000007 (7)                     │
│    0x40000006  52000009  SIFSA Y0, 0x000009    ││  Y3       : 0x00000000 (0)  (yigin disi)       │
│*   0x40000007  04000000  AT                    ││tos_ptr    : 5  (fiziksel slot)                 │
│    0x40000008  50000002  ATLA 0x000002         ││Derinlik   : 3 / 8   Toplam: 3                  │
└────────────────────────────────────────────────┘└────────────────────────────────────────────────┘
┌ 3. Islemci Durumu ve MMIO ─────────────────────┐┌ 4. Sanal Konsol (0 bayt) ──────────────────────┐
│SK: 0x40000005   Adim: 40   CALISIYOR           ││>                                               │
│IE: KAPALI       Maske: 0x7FFFFFFF              ││                                                │
│Bekleyen IRQ: [ - ]                             ││                                                │
│Kod Yazma Izni: KAPALI                          ││                                                │
│Disk: bagli degil (Bosta)                       ││                                                │
└────────────────────────────────────────────────┘└────────────────────────────────────────────────┘
┌ Kesme noktasinda durdu: 0x40000009 ──────────────────────────────────────────────────────────────┐
│[BOSLUK] Adim  [C] Devam  [P] Duraklat  [B] Kesme  [R] Sifirla  [^/v] Gezin  [G] SK  [Q] Cikis    │
└──────────────────────────────────────────────────────────────────────────────────────────────────┘
```

| Tuş | İşlev |
| --- | --- |
| `Boşluk` / `s` | Tek komut adımı |
| `c` | Kesme noktasına kadar sürekli yürüt |
| `p` | Duraklat |
| `b` | Seçili adreste kesme noktasını aç/kapat |
| `r` | İşlemciyi sıfırla ve programı yeniden yükle |
| `↑` `↓` `PgUp` `PgDn` | Kod panelinde `SK`'den bağımsız gezin |
| `g` / `Home` | İmleci `SK`'ye kilitle |
| `q` / `Esc` | Çık |

Aktif komut `->` ve renkli arka planla, kesme noktaları `*` ile işaretlenir.
`--hiz`, devam kipinde adımlar arası gecikmedir (varsayılan 50 ms); `--hiz 0`
azami hızda çalıştırır. `DUR` veya `CIKIS`'a ulaşıldığında hata ayıklayıcı
çökmez, durumu alt çubukta bildirir: `DURDU (CIKIS 42) - Komut Sayisi: 699`.

Terminal `ratatui::try_init`'in kurduğu panik kancasına ek olarak bir RAII
kapsülüyle korunur; hata ayıklayıcı nasıl sonlanırsa sonlansın ham kipten
çıkılır ve ekran geri verilir.

## Sanal blok depolama ve dinamik yükleyici

Sektör 64 sözcüktür. İmaj dosyası ham sektör dizisidir; her sözcük 4 baytlık
küçük sonlu `u32` olarak saklanır. Sektör 0 kök dizindir ve 8 sözcüklük
girdilerle en fazla 8 program taşır:

| Ofset | Alan |
| --- | --- |
| `+0..+3` | Program adı — sözcük başına 4 adet 7-bit ASCII, toplam 16 karakter |
| `+4` | Başlangıç sektörü (LBA) |
| `+5` | Sektör sayısı |
| `+6` | Giriş noktasının yükleme tabanına göre ofseti |
| `+7` | Programın yükleneceği kod bölgesi ofseti |

Aktarımlar eşzamanlı tamamlanır, bu yüzden `DISK_DURUM` yalnızca `BOSTA` veya
`HATA` görünür; yoklama döngüleri yine de doğru çalışır.

### Kod yükleme ve W^X

`SK` yalnızca kod bölgesinde gezebildiği için diskten gelen program kod
bölgesine yazılmak zorundadır — ama kod bölgesine yazmak normalde yasaktır.
Çözüm `KOD_YAZMA_IZNI` (`0xFE15`) yazmacıdır: çekirdek izni açar, sektörleri
DMA ile aktarır, izni kapatır. İzin kapalıyken kod bölgesine yapılan hem `YAZ`
hem de DMA denemesi `FaultKind::WriteToCode` üretir.

### Uçtan uca doğrulama

```bash
ceky derle ornekler/kullanici_prog.ceky -o kullanici_prog.bin
ceky disk-olustur --cikis disk.img kullanici_prog.bin
ceky derle ornekler/yukleyici_os.ceky -o yukleyici_os.bin
ceky kos --disk disk.img yukleyici_os.bin
```

```
disk bagli: disk.img (6 sektor)
[DISK_PROGRAMI_CALISIYOR]
[DISK_PROGRAMI_CALISIYOR]
[DISK_PROGRAMI_CALISIYOR]
Bitis: CIKIS kodu 42 (699 komut yurutuldu)
```

## Şartname belirsizliklerinde verilen kararlar

Şartname birkaç noktada birden çok okumaya açıktı. Seçilen davranışlar:

1. **Dallanma hedefi mutlaktır.** B biçimindeki 22-bit alan, kod bölgesi
   içindeki mutlak ofset olarak yorumlanır; yürütme sırasında bit 30 eklenir
   (`SK = 0x4000_0000 | hedef`). Şartname "mutlak veya bağıl" diyordu; mutlak
   seçildi.

2. **Kod ve veri bölgeleri takma ad değildir.** `bellek` tek bir `Vec<u32>`'tür
   ama `[0, veri_boyu)` aralığı veri, sonrası kod bölgesidir. Adresin bit 30'u
   bölgeyi seçer, bit 29..0 bölge içi ofsettir. Aynı fiziksel hücreye iki
   bölgeden erişilemez; aksi hâlde koruma anlamsız olurdu.

3. **Kod alanından okuma serbesttir.** Şartname yalnızca `YAZ`'ın kod alanına
   yazamayacağını söylüyor. `AL` kod bölgesinden okuyabilir, böylece sabit
   tablolar kodun yanına gömülebilir.

4. **`YAZ` için P bayrağı rezervedir.** M biçiminde P tanımlı olsa da `YAZ`'ın
   bir "sonucu" yoktur; bayrak yok sayılır. `AL` içinse P=1 sonucu yığına iter,
   P=0 `DATA_Y`'ye yazar.

5. **`YUKLE` için DST alanı rezervedir.** Şartname "22-bit değeri Y0'a push et"
   dediği için I biçimindeki DST alanı yok sayılır. `TOPLA_S` ise aynı alanı
   hedef yazmaç olarak kullanır.

6. **`KOP` `SRC_A`'yı iter.** Şartname Y0'ı kopyaladığını söylüyor; `SRC_A = 0`
   iken davranış tam olarak budur. Diğer `SRC_A` değerleri kodlamanın doğal
   genişlemesidir. `KOP` daima iter, P bayrağı rezervedir.

7. **ALU işlenenleri tüketilmez.** R biçimi `SRC_A`/`SRC_B`'yi yazmaç gibi okur;
   `P = 1` sonucu yığının üstüne ekler, işlenenleri çekmez.

8. **Yığın dışı yazmaç erişimi tuzaktır.** `Yk`'ya `k >= derinlik` iken erişmek
   `StackUnderflow` üretir. Böylece hiçbir komut yığında bulunmayan bir
   yazmaçtan artık değer okuyamaz.

9. **Kaydırma miktarı doyurulur.** `SOL`/`SAG`/`ASAG` için miktar 31'de
   doyurulur (mod-32 sarmalı yoktur); 31 ve üstü tam kaydırma anlamına gelir.

10. **`-2^30 / -1` sarmalar.** 31-bit'te temsil edilemeyen bu sonuç modulo
    `2^31` indirgenir ve `-2^30` olarak kalır; tuzak üretmez.

11. **Dökülme alanı RAM'in bir parçasıdır.** Varsayılan olarak veri bölgesinde
    `0xF000`..`0xFDFF` arasındaki 3584 kelimelik alandır ve `AL`/`YAZ` ile de
    görülebilir. Kapasitesi dolarsa `StackOverflow` üretilir. Alan, MMIO
    penceresinin başladığı `0xFE00`'de biter; `Cpu::yapilandir` çakışmayı
    doğrular ve çakışan yapılandırmada `panic!` üretir.

12. **`CpuTrap` yüzeyi İngilizce adlandırıldı.** Şartname `CpuTrap::MemoryFault`
    adını birebir verdiği için tuzak türünün tüm varyantları aynı dilde
    tutuldu; kodun geri kalanı (`Cpu`, `pencere`, `sk`, `bellek`, ...) Türkçedir.

13. **MMIO penceresinin tamamı RAM'den ayrılmıştır.** Şartname `0xFE00`..`0xFFFF`
    aralığını çevre birimlerine ayırdığı için pencerenin tamamı belleğe
    yönlenmez. Tanımlı beş yazmaç dışındaki adresler ayrılmıştır: okuma 0
    döner, yazma etkisizdir.

14. **`bellek_oku` yan etkilidir; inceleme için `ram_oku` vardır.** `KONSOL_OKU`
    okumak baytı tükettiği için işlemcinin gördüğü okuma `&mut self` alır.
    Hata ayıklama ve testler, çevre birimlerini atlayan `ram_oku(&self)`
    kullanır.

15. **Program yükleyici MMIO penceresini reddeder.** `.veri` bölümü pencereye
    taşarsa `FaultKind::MmioWindow` üretilir; aksi hâlde oraya yüklenen veri
    programdan hiç görünmezdi.

16. **`.metin` UTF-8 baytlarını yazar.** Her sözcük bir bayt taşır. ASCII metinde
    bu "bir karakter = bir sözcük" ile aynıdır; ASCII dışı karakterlerde ise
    `KONSOL_YAZ`'ın alt 8 biti kullanmasıyla uyumlu tek yorumdur. `\xNN` kaçışı
    tek bir ham bayt üretir.

17. **`kos` tanılamaları `stderr`'e gider.** Programlar artık gerçek çıktı
    ürettiği için emülatörün durum satırları program çıktısına karışmaz.

18. **İstisna, ancak vektörü kuruluysa dallanır.** Vektör hücresi kod adresi
    taşımıyorsa tuzak eskisi gibi `Err(CpuTrap)` olarak çağırana yayılır ve
    yürütme durur. Böylece vektör tablosu olmayan programların davranışı
    değişmez, olanlar ise istisnayı kendileri ele alabilir.

19. **Sıfırlama vektörü giriş noktasını belirler.** `ikiliyi_yukle`, `SK`
    değerini 0 numaralı vektörden okur; hücre kod adresi taşımıyorsa görüntünün
    `giris` alanına düşer. Derleyicide `.vektor 0` giriş noktasını da ayarlar,
    ama açık bir `.giris` yazıldıysa o önceliklidir.

20. **IRQ dallanması bir adım harcar.** Kesme alınan çevrimde komut
    yürütülmez; sayaç (`ZAMANLAYICI`) yalnızca gerçekten yürütülen komutları
    sayar.

21. **Öncelik en küçük hat numarasındadır** (IRQ0 > IRQ1). Alınan hattın
    bekleyen biti temizlenir, diğerleri bekler.

22. **`kesme_maskesi` açık başlar ve `0xFE06`'dan erişilir.** Şartname bu alanı
    istiyor ama onu değiştirecek bir yol tanımlamıyordu; maske varsayılan
    olarak tüm hatları açık tutar (aksi hâlde `KES_AC` tek başına yetmezdi) ve
    yeni `KESME_MASKESI` yazmacıyla programdan değiştirilebilir.

23. **Zamanlayıcı periyodiktir.** `0xFE05`'e yazılan değer hem eşik hem de ilk
    geri sayımdır; sayaç sıfırlanınca IRQ0 kalkar ve eşikten yeniden yüklenir.
    0 yazmak zamanlayıcıyı kapatır. Okuma kalan geri sayımı verir.

24. **Cihaz IRQ hatları yalnızca kesmeler açıkken toplanır.** Cihazlar olayları
    kendi içlerinde biriktirdiği için hiçbiri kaybolmaz; buna karşılık
    `TerminalIo`, kesme kullanmayan programlarda `stdin`'e hiç dokunmaz.

25. **Kesme yığınının kapasitesi vardır** (varsayılan 32 çerçeve). Aşılırsa
    `InterruptStackOverflow` üretilir; bu, kendini besleyen istisna
    döngülerini yakalar. Bu tuzağın ve yığın boşalması tuzaklarının vektörü
    yoktur, daima çağırana yayılırlar.

26. **`KDON` tüm bağlamı geri yükler.** Bağlam değiştirme bunu gerektiriyor:
    kesme yordamı kesilen görevin penceresinde çalıştığı için, dönüşte pencere
    de eski hâline gelmelidir. Bunun görünür sonucu, yordamın pencerede yaptığı
    değişikliklerin kesilen göreve sızmamasıdır; sonuçlar bellekten aktarılır.

27. **`KesmeCercevesi`'ne `derinlik` alanı eklendi.** Şartnamedeki alan listesi
    pencere doluluğunu içermiyordu, ama dökülme yığını boşken derinlik başka
    hiçbir alandan çıkarılamaz; onsuz bağlam tekrar kurulamazdı.

28. **TCB'nin rezerve alanının ilk iki sözcüğü tanımlandı:** `+12` derinlik,
    `+13` görevin `IE` bayrağı. Şartname bu alanı "gelecek kullanım /
    bayraklar" olarak bırakmıştı; ikisi de bağlamın zorunlu parçasıdır.

29. **Pencere ham dizi olarak saklanır**, mantıksal `Y0..Y7` sırasıyla değil.
    `TOS_PTR` ile birlikte tam gidiş-dönüş sağlar; `TOS_PTR = 0` iken ham slot
    `k` zaten `Yk`'dır, dolayısıyla elle kurulan TCB'lerde fark yoktur.

30. **Derin yığın verileri TCB'nin ardındadır:** `+16..+79` dökülme,
    `+80..+111` dönüş yığını. Başlıkta yalnızca boyutlar tutulduğu için veri bir
    yere konmalıydı; göreve özel alan, "görevler birbirinin yığınını ezmemeli"
    kuralını doğrudan karşılar.

31. **`mini_os` 12 anahtarlamadan sonra sonlanır.** İki görev de şartnamedeki
    gibi sonsuz döngüdür; sonlandırma kararı çekirdektedir. Aksi hâlde varsayılan
    adım sınırına kadar on binlerce karakter basılır ve çıktı okunamaz olurdu.

32. **Program adları 7-bit ASCII olarak paketlenir.** Şartname 4 sözcükte
    16 karakter istiyordu; 8-bit paketleme 31-bitlik sözcüğe sığmazdı
    (4 × 8 = 32 bit). 7-bit ASCII ile 4 × 7 = 28 bit kullanılır ve alan tam
    16 karakter taşır.

33. **Diskten gelen program kod bölgesine yüklenir; buna `KOD_YAZMA_IZNI`
    aracılık eder.** Şartname programı veri alanına (`0x2000`) yüklemekten söz
    ediyor, ama `SK` yalnızca kod bölgesinde gezebilir — veri alanından kod
    çalıştırılamaz. Şartnamenin izin verdiği "çekirdeğin izin verdiği dinamik
    tampon" yorumunu uyguladım: `0xFE15` açıkken kod bölgesi yazılabilir,
    kapalıyken W^X eskisi gibi geçerlidir. `0x2000` kod bölgesi ofseti olarak
    kullanılır.

34. **Disk hataları yumuşaktır, koruma ihlali sert.** Geçersiz sektör, aralık
    dışı hedef, çevre birimi penceresi, disk yokluğu ve bilinmeyen komut
    yalnızca `DISK_DURUM`'u `HATA` yapar. Kod bölgesine izinsiz DMA ise
    şartnamenin adını verdiği `CpuTrap::MemoryFault`'u üretir. Aktarım önce
    tüm aralığı doğrular; kısmi aktarım olmaz.

35. **Dizin girdisinin `+7` (rezerve) alanı yükleme ofsetini taşır.** Dallanma
    hedefleri mutlak kod ofseti olduğu için bir program yalnızca derlendiği
    adrese yüklenebilir; yükleyicinin bu adresi tahmin etmesi yerine dizinden
    okuması gerekir.

36. **Disk imajı yalnızca kod taşır.** Veri bölümü olan bir program
    `ImajHatasi::VeriBolumu` ile reddedilir — sessizce veri kaybetmektense
    açıkça hata vermek doğru. Kullanıcı programı metnini kod bölgesine koyar;
    `AL` kod alanından okuyabildiği için bu çalışır.

37. **TUI bağımlılıkları özelliğe bağlandı.** Proje bugüne kadar harici
    bağımlılık kullanmıyordu; `ratatui`/`crossterm` isteğe bağlı yapılıp
    varsayılan `tui` özelliğine bağlandı ve `ceky` ikilisine
    `required-features` olarak eklendi. Böylece çekirdek
    `--no-default-features` ile hâlâ bağımlılıksız derlenir.

38. **İmleç varsayılan olarak `SK`'yi izler.** Ok tuşları imleci serbest
    bırakır (şartnamedeki "SK'dan bağımsız gezinme"); `g`/`Home` yeniden
    kilitler. Kesme noktası daima imlecin bulunduğu adrese konur.

39. **`--hiz 0` toplu adımlar.** Çizim aralığı başına tek adım, 50 ms'lik
    varsayılan gecikmede doğru davranıştır ama azami hızda saniyede 20 adım
    demek olurdu. `hiz` sıfırken bir aralıkta en çok 20.000 adım yürütülür;
    kesme noktası, tuzak veya `DUR` döngüyü hemen kırar.

40. **Dil ön ucunun arayüzü İngilizce.** Şartname AST tiplerini ve dosya
    adlarını (`lexer.rs`, `ast.rs`, `parser.rs`) birebir verdiği için bunlar
    korunmuştur; modülün geri kalanı (`src/dil/`) ve tüm belgeler Türkçedir.
    Hata iletileri de Türkçedir; tek istisna şartnamenin kelimesi kelimesine
    dayattığı `yield` sınırı iletisidir.

41. **`^` için öncelik düzeyi eklendi.** EBNF zincirinde bit düzeyi özel VEYA
    yer almıyordu, ama hem jeton kümesinde hem `BinaryOp` içinde tanımlıydı.
    Alışılmış C sırasına uyularak `|` ile `&` arasına yerleştirildi.

42. **Ad çakışmaları ok yönüyle çözülür.** `@io[x] <~ y`, `expr ~> hedef` ve
    çıplak ifade deyimi aynı önekle başlar; ayrıştırıcı önce ifadeyi okur,
    sonra gelen oka bakar. `<~` solunda `@io[...]` yoksa açık hata verilir.

43. **`--` yorum işareti eksi işlecinden önce gelir.** `a--b` yazımı yorum
    başlatır; çıkarma için `a - -b` gibi boşluk gerekir. Dilbilgisi satır
    sonuna duyarsız olduğu için deyimler ayırıcı istemez, sınır ifadenin
    bitmesiyle belirlenir.

44. **Anlamsal hatalar satır/sütun taşımaz.** Şartnamenin sabitlediği AST
    düğümlerinde `Span` alanı yoktur, dolayısıyla ayrıştırma sonrası hatalar
    kapsayan bildirimin adıyla raporlanır
    (`dosya.flow: giris 'main': Undeclared identifier: 'x'`). Sözdizim
    hataları konumlu kalmaya devam eder. Kesin konum istenirse AST düğümlerine
    `Span` eklenmesi gerekir; bu, önceki turda teslim edilen AST sözleşmesini
    değiştirirdi.

45. **Çağrı düzeni: argümanlar yığında, sonuçlar yerlerine.** Argümanlar soldan
    sağa itilir; çağrılan akış `yield` sırasında sonuçları tepede bırakıp kendi
    parametre ve yerellerini `DEG`/`AT` ile aradan çeker. Böylece çağıran, `k`
    argümanın yerinde `m` sonuç bulur ve yığın dengesi korunur.

46. **Karşılaştırmalar `KARS` üzerinden 0/1'e çevrilir.** Komut kümesinde
    koşullu atama yoktur; `KARS` -1/0/1 üretir ve dallanmayla 0/1'e indirgenir.
    `<=` ve `>=` iki dallanma gerektirir (`NEGSA`+`SIFSA`, `POZSA`+`SIFSA`).

47. **`>>` aritmetik kaydırmadır.** Sözcükler 31-bit işaretli olduğu için
    `ASAG` üretilir; mantıksal kaydırma isteyen `as` ile daraltabilir.

48. **`entry` içindeki `yield` programı durdurur.** Giriş noktasının döneceği
    bir çağıran yoktur; çerçeve temizlenir ve `DUR` üretilir.

49. **`panic` mesajı basıp 1 ile çıkar.** Metin `.veri` bölümüne `.metin` olarak
    konur, satır içi bir döngüyle konsola basılır, ardından `CIKIS` yazmacına 1
    yazılır.

50. **İki eniyileme kuralı şartname listesine eklendi.** Yalnızca listedeki
    kurallarla `tam_akis` hedefine (≤ 45 sözcük) ulaşılamıyordu; ikisi de
    "sabit katlama" ailesindendir. (a) İki sabit üzerindeki ALU işlemi derleme
    zamanında hesaplanır — sıfıra bölme katlanmaz, çalışma zamanı tuzağı
    korunur. (b) Sabit değerin sabit adrese yazılması `YAZ`'ın 18-bit ofset
    alanına katlanır: `YAZ Y0 -> [Y0 + (adr - v)]` aynı yazmacı hem taban hem
    veri olarak kullanır ve iki komut kazandırır.

51. **`yield` temizliği `m + n` komuta indi.** Eskiden her artık yuva sonuçların
    tepesine kabartılıyordu (`n × (m+1)` komut). Sonuçları yüksekten alçağa
    takas etmek (`for i in (0..m).rev(): DEG Yi, Y(i+n)`) aynı işi `m + n`
    komutta yapar; ters sıra, hedef yuvaların daima artık veri tutmasını
    garanti eder.

52. **Kuyruk atlaması `DUR` için de uygulanır.** Şartname yalnızca `DON`
    diyordu; hedefinde `DUR` bulunan `ATLA` da aynı gerekçeyle doğrudan `DUR`
    ile değiştirilebilir.

## Yığın penceresi

`pencere` 8 elemanlı dairesel tampondur: `Y0 = pencere[tos_ptr]`,
`Yk = pencere[(tos_ptr + k) % 8]`. `push` `tos_ptr`'ı geriye alır, `pop` ileriye.

* Pencere doluyken `push` yapılırsa en eski eleman (`Y7`) dökülme alanına
  taşınır; boşalan slot doğrudan yeni `Y0` slotu olur (ek kopyalama yoktur).
* `pop`/`AT` sonrasında dökülmüş eleman varsa biri geri çekilerek `Y7`'ye
  yerleşir ve pencere yeniden 8'e tamamlanır.
* Bu sayede `derinlik < 8` iken dökülme alanı daima boştur.
