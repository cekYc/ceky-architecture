# yigin31 — 31-Bit Pencereli Yığın İşlemcisi

Harici bağımlılığı olmayan (yalnızca `std`), sözcük adreslemeli, 31-bit
genişlikte deneysel bir işlemcinin Rust emülatör çekirdeği, montaj derleyicisi
ve komut satırı aracı.

```bash
cargo run                             # emülatörün iki doğrulama gösterimi
cargo test                            # 124 birim testi + 1 doküman testi
cargo run --bin ceky -- derle ornekler/merhaba.ceky
cargo run --bin ceky -- kos ornekler/merhaba.bin      # CEKY 31-BIT CALISIYOR!
cargo run --bin ceky -- kos ornekler/kesme_yanki.ceky # klavye kesmesiyle yanki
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
| `src/cevre.rs` | MMIO adres haritası, IRQ hatları, `IoArayuzu` ve G/Ç cihazları |
| `src/ornek_program.rs` | Doğrulama programlarının makine kodu |
| `src/main.rs` | Emülatör gösterim sürücüsü |
| `src/bin/ceky.rs` | `ceky` komut satırı aracı |
| `ornekler/` | Örnek montaj kaynakları |

## `ceky` komut satırı aracı

```
ceky derle <kaynak.ceky|.asm> [-o <cikti.bin>]
ceky kos   <dosya> [--adim <n>]
ceky sok   <dosya>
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

## Yığın penceresi

`pencere` 8 elemanlı dairesel tampondur: `Y0 = pencere[tos_ptr]`,
`Yk = pencere[(tos_ptr + k) % 8]`. `push` `tos_ptr`'ı geriye alır, `pop` ileriye.

* Pencere doluyken `push` yapılırsa en eski eleman (`Y7`) dökülme alanına
  taşınır; boşalan slot doğrudan yeni `Y0` slotu olur (ek kopyalama yoktur).
* `pop`/`AT` sonrasında dökülmüş eleman varsa biri geri çekilerek `Y7`'ye
  yerleşir ve pencere yeniden 8'e tamamlanır.
* Bu sayede `derinlik < 8` iken dökülme alanı daima boştur.
