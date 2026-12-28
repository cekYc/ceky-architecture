# yigin31 — 31-Bit Pencereli Yığın İşlemcisi

Sözcük adreslemeli, 31-bit genişlikte deneysel bir işlemcinin Rust emülatör
çekirdeği, montaj derleyicisi, komut satırı aracı ve canlı TUI hata
ayıklayıcısı.

Emülatör çekirdeği harici bağımlılık kullanmaz; `ratatui` ve `crossterm`
yalnızca `ceky izle` hata ayıklayıcısı içindir ve varsayılan `tui` özelliğine
bağlıdır. `cargo build --no-default-features --lib` saf, bağımlılıksız
çekirdeği derler.

> **[TEKNIK_RAPOR.md](TEKNIK_RAPOR.md)** — v2.1 teknik raporu: 238 karar
> kaydının yedi katmana gruplandığı özet, ölçüm tabloları ve şartnamelerle
> çatışan yerlerin dizini. Bu dosya kararların tam gerekçe metinlerini tutar;
> rapor onları gruplandırıp aralarındaki bağı kurar.
> [RAPOR.md](RAPOR.md) ilk 90 kararın v1.0 anlık görüntüsüdür.
>
> **[DONANIM_PLANI.md](DONANIM_PLANI.md)** — FPGA (Tang Nano) portu için RTL
> sözleşmesi: dört çekirdek modülün sinyal arayüzü, kesin adres haritası ve
> öykünücünün ölçülmüş davranışıyla çelişen noktalar.
>
> **[donanim/](donanim/OKUBENI.md)** — Verilog uygulaması: döner pencere, ALU,
> bölücü, çekirdek, kesme birimi, bellek/MMIO, UART ve üst modül. Testbench'ler
> beklenen değerleri kendi hesaplamaz; öykünücüden üretilen altın model
> vektörlerini kullanır ve sekiz gerçek `.flow` programını bit-tam koşturur —
> ön alımlı çizelgeleyici ve gönüllü askıya alma dâhil.

```bash
cargo run                             # emülatörün iki doğrulama gösterimi
cargo test                            # 517 birim testi + 1 doküman testi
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
| `src/cevre/mod.rs` | MMIO adres haritası, IRQ hatları, `IoArayuzu`, G/Ç cihazları ve sanal disk |
| `src/cevre/vpu.rs` | Sanal grafik donanımı: 31-bit piksel, çift tampon, hücre doldurucu |
| `src/cevre/girdi.rs` | İşaretleme aygıtı ve klavye FIFO kuyruğu |
| `src/cevre/onyukleyici.rs` | Donanımsal maske ROM (IPL): sıfırıncı aşama önyükleyici |
| `src/cevre/wnic.rs` | Sanal ağ kartı: sözcük tabanlı URL/gövde, DMA, mock tablosu |
| `src/cevre/ag_tasiyici.rs` | `std::net` ile HTTP/1.0 sürücüsü (bağımlılıksız) |
| `src/cevre/cekyfs.rs` | CekyFS biçimi: süperblok, C-FAT, dizin kaydı |
| `src/cekyfs_imaji.rs` | CekyFS imaj üreteci: dinamik tahsis, alt dizinler |
| `src/grafik.rs` | `minifb` pencere sürücüsü (yalnızca `grafik` özelliğiyle) |
| `src/disk_imaji.rs` | Derlenmiş programlardan önyüklenebilir disk imajı üretir |
| `src/tui.rs` | `ceky izle` canlı hata ayıklayıcısı (yalnızca `tui` özelliğiyle) |
| `src/dil/lexer.rs` | Yüksek seviyeli dilin sözcükleyicisi (jetonlar, konum bilgisi) |
| `src/dil/ast.rs` | Soyut sözdizim ağacının veri modelleri |
| `src/dil/parser.rs` | Özyinelemeli inişli ayrıştırıcı ve mimari kısıt denetimleri |
| `src/dil/anlamsal.rs` | Sembol tablosu, tip denetimi ve donanım kısıtları |
| `src/dil/kod_uretec.rs` | AST'den `.ceky` montaj metni üreten arka yüz |
| `src/dil/eniyileme.rs` | Komut düzeyinde peephole eniyileme geçişi |
| `kutuphane/stdlib.flow` | `.flow` standart kütüphanesi (G/Ç ve biçimlendirme) |
| `kutuphane/grafik.flow` | VPU sürücüsü: renk, çift tampon, çizim |
| `kutuphane/ag.flow` | WNIC sürücüsü: `ag_istek_get`, durum kodu, glif okuma |
| `kutuphane/cekyfs.flow` | CekyFS sürücüsü: süperblok, C-FAT zinciri, dizin arama |
| `kutuphane/gorev.flow` | Ön alımlı çekirdek: PCB tablosu, çizelgeleyici, görev başına muhasebe |
| `kutuphane/ipc.flow` | Zarf tabanlı posta kutusu: adresli, tipli, geri baskılı IPC |
| `kutuphane/bellek.flow` | Görev başına arena dilimleri ve sınır denetimli tahsis |
| `src/kabuk_testleri.rs` | `sh.flow` kabuğunun uçtan uca testleri |
| `ornekler/mini_os.ceky` | Zaman dilimli iki görevli mini çekirdek |
| `ornekler/yukleyici_os.ceky` | Diskten program yükleyen çekirdek |
| `ornekler/kullanici_prog.ceky` | Diskten yüklenen bağımsız kullanıcı programı |
| `ornekler/demo_stdlib.flow` | Standart kütüphanenin uçtan uca gösterimi |
| `ornekler/sh.flow` | Etkileşimli işletim sistemi kabuğu |
| `ornekler/selam.flow` | Kabuğa `DON` ile geri dönen örnek altprogram |
| `ornekler/bench.flow` | Dökülme baskısını ölçen hız kıyaslama paketi |
| `ornekler/collatz_opt.flow` | Taban pencere bütçesine derlenmiş, sıfır dökülen iş yükü |
| `ornekler/demo_grafik.flow` | Çift tamponlu VPU animasyonu |
| `ornekler/masa.flow` | Pencereli masaüstü: sürükleme, odak, mini terminal, `kos`, canlı kod düzenleyici |
| `ornekler/ag_getir.flow` | WNIC ile yerel bir HTTP sunucusundan gövde çeker |
| `ornekler/coklu_gorev.flow` | Ön alımlı çizelgelemenin kendi başına gösterimi (üç görev) |
| `ornekler/gorev_selam.flow` | Çıktısını IPC zarflarıyla masaüstü konsoluna yazan konuk |
| `ornekler/uyuyan_gorev.flow` | Gönüllü askıya alma: uyuyan görev zaman dilimi harcamıyor |
| `src/ornek_program.rs` | Doğrulama programlarının makine kodu |
| `src/main.rs` | Emülatör gösterim sürücüsü |
| `src/bin/ceky.rs` | `ceky` komut satırı aracı |
| `ornekler/` | Örnek montaj kaynakları |

## `ceky` komut satırı aracı

```
ceky derle        <kaynak.ceky|.asm> [-o <cikti.bin>]
ceky derle-flow   <kaynak.flow>... [-o <cikti>] [--asm] [--no-opt]
                  [--istatistik] [--kod-adres <adres>] [--altprogram]
                  [--taban-pencere <n>]
ceky kos          <dosya> [--adim <n>] [--disk <imaj.img>] [--grafik]
ceky sok          <dosya>
ceky izle         <dosya> [--disk <imaj.img>] [--hiz <ms>]
ceky disk-olustur --cikis <imaj.img> [--veriyi-atla] <program>...
```

`kos` ve `sok` hem derlenmiş `.bin` dosyalarını hem de kaynak metni kabul eder:
dosya `CEKY` imzasıyla başlıyorsa ikili, aksi hâlde kaynak olarak işlenir.
`-o` verilmezse çıktı, kaynağın yanında `.bin` uzantısıyla oluşur;
`derle-flow` birden çok kaynak alırsa varsayılan ad **son** kaynaktan türetilir.

`--kod-adres` kod bölümünü verilen ofsete yerleştirir (`.kod` içine `.adres`
yazar); kabuğun diskten yükleyeceği programlar kabuğun kodunun üzerine
binmemek için böyle derlenir. `--altprogram` (eş adı `--subprogram`) `entry`'yi
`DUR` yerine `DON` ile bitirir, böylece program kabuğa geri döner.
`--taban-pencere <n>` (eş adı `--base-window`) çağıranın pencerede tuttuğu
yuva sayısını bildirir; üretilen kod `8 - n` yuvayı aşarsa derleme, sessizce
dökülmek yerine hata verir (bkz.
[Taban pencere bütçesi](#taban-pencere-bütçesi)).
`--istatistik` çağrı zincirinin en derin anını da yazar.
`disk-olustur --veriyi-atla`, veri bölümü taşıyan programları reddetmek yerine
yalnızca kodunu imaja yazar.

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

### Özerk açılış: `ceky baslat`

```bash
ceky derle-flow kutuphane/grafik.flow ornekler/masa.flow -o masa.bin
ceky disk-olustur --boot masa.bin --ekle COLLATZ.bin --cikis sistem.img --veriyi-atla
ceky baslat sistem.img --grafik
```

`baslat`, `kos`'tan bir şeyi yapmamasıyla ayrılır: ana bilgisayarın dosya
sisteminden belleğe hiçbir program yüklemez. Yalnızca imajı disk
denetleyicisine bağlar ve işlemciyi maske ROM'undan serbest bırakır.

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
| `0xFE09` | `SAYAC_KOMUT` | son sıfırlamadan beri yürütülen komut sayısı | sayacı sıfırlar |
| `0xFE0A` | `SAYAC_DOKULME` | pencereden RAM'e itilen sözcük sayısı | sayacı sıfırlar |
| `0xFE0B` | `SAYAC_DOLMA` | RAM'den pencereye çekilen sözcük sayısı | sayacı sıfırlar |
| `0xFE0D` | `TUZAK_SK` | son arızayı üreten komutun adresi | etkisiz |
| `0xFE0E` | `KESME_SK` | kesilen görevin `SK`'si (çerçeve yoksa 0) | etkisiz |
| `0xFE0F` | `KESME_BAYRAK` | bit 0 önceki IE, bit 1 tahliye edildi, bit 8+ kesilen derinlik | etkisiz |
| `0xFE10` | `DISK_SEKTOR` | hedef sektör (LBA) | hedef sektörü seçer |
| `0xFE11` | `DISK_RAM_HEDEF` | aktarım adresi | aktarımın RAM tarafını belirler |
| `0xFE12` | `DISK_KOMUT` | daima 0 | 1 = diskten oku, 2 = diske yaz |
| `0xFE13` | `DISK_DURUM` | 0 boşta, 1 meşgul, 2 hata | etkisiz |
| `0xFE14` | `DISK_KAPASITE` | sektör sayısı (disk yoksa 0) | etkisiz |
| `0xFE15` | `KOD_YAZMA_IZNI` | izin bayrağı | 0 dışında bir değer kod bölgesine yazmayı açar |
| `0xFE16` | `ONYUKLEME_HATASI` | daima 0 | maske ROM'un ölümcül hata kapısı: 1 → `NoBootDevice`, 2 → `NonBootableDisk` |
| `0xFE30` | `VPU_KONTROL` | denetim bitleri | bit 0 etkin, bit 1 IRQ2, bit 2 takas strobe |
| `0xFE31` | `VPU_DURUM` | bit 0 V-Blank, bit 1 dolgu meşgul | etkisiz |
| `0xFE32` | `VPU_FB_TABAN` | taranan tamponun adresi | tamponu doğrudan seçer |
| `0xFE33` | `VPU_GENISLIK` | 320 | etkisiz |
| `0xFE34` | `VPU_YUKSEKLIK` | 240 | etkisiz |
| `0xFE35` | `VPU_KARE_SAYAC` | taranan kare sayısı | sayacı sıfırlar |
| `0xFE36` | `BLIT_RENK` | dolgu rengi | dolgu rengini kurar |
| `0xFE37` | `BLIT_HEDEF` | dolgu hedefi | dolgu hedefini kurar |
| `0xFE38` | `BLIT_UZUNLUK` | daima 0 | dolguyu başlatır (yazıldığı an biter) |
| `0xFE39` | `VPU_FPS_LIMIT` | hedef kare hızı | hızı kurar (0 = sınırsız) |
| `0xFE40` | `FARE_X` | imlecin yatay konumu | etkisiz |
| `0xFE41` | `FARE_Y` | imlecin dikey konumu | etkisiz |
| `0xFE42` | `FARE_DURUM` | bit 0 sol, bit 1 sağ düğme | etkisiz |
| `0xFE43` | `KLAVYE_KOD` | kuyruktaki en eski glif (**okumak düşürür**) | etkisiz |
| `0xFE44` | `GIRDI_DURUM` | bit 0 klavye hazır, bit 1 fare değişti | etkisiz |
| `0xFE50` | `ZAMANLAYICI_KONTROL` | denetim bitleri | bit 0 etkin, bit 1 IRQ0 izni, bit 2 tam tahliye |
| `0xFE51` | `ZAMANLAYICI_PERIYOT` | kesme periyodu (komut) | periyodu kurar |
| `0xFE52` | `ZAMANLAYICI_SAYAC` | kalan geri sayım | sayacı doğrudan kurar |

Aralıktaki tanımsız adresler ayrılmıştır: okumaları 0 döner, yazmaları etkisizdir.

### Profilleme sayaçları

`0xFE09`..`0xFE0B` üçü de kronometre gibidir: okumak son sıfırlamadan beri
birikeni verir, **herhangi bir** değer yazmak sayacı sıfırlar. Böylece ölçüm
penceresini programın kendisi seçer:

```
@io[0xFE0A] <~ 0        -- once dokulme/dolma
@io[0xFE0B] <~ 0
@io[0xFE09] <~ 0        -- komut sayaci en sona: digerlerinin sifirlanmasi
fib(18) ~> (cell r)     --   olculen komut sayisina girmesin
@io[0xFE09] ~> cell komut
```

`SAYAC_DOKULME` ve `SAYAC_DOLMA` yalnızca pencere taşması kaynaklıdır: `dok`
ve `doldur` yordamları tek geçiş noktasıdır. `BAGLAM_KAYDET`/`BAGLAM_YUKLE`
dökülme alanını toptan taşır ve sayaçlara girmez — sayaçlar yürüyen kodun
pencereye yaptığı basıncı ölçer, bağlam aktarımını değil.

`ZAMANLAYICI` (`0xFE03`) aksine `SAYAC_KOMUT` sıfırlanabilir; içeride ayrı bir
sayaç tutulmaz, `dongu`'nun son sıfırlama anındaki değeri saklanır ve fark
okunur. Her ikisi de yürütülmekte olan komutu sayar, dolayısıyla ölçüm kendi
okuma komutunu da içerir.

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
| 5 | İstisna | Dönüş yığını boşalması — `DON` boş yığına uygulandı |
| 16 | IRQ0 | Zamanlayıcı periyodu doldu |
| 17 | IRQ1 | Konsoldan yeni bayt geldi |
| 18 | IRQ2 | VPU dikey boşluğa (V-Blank) girdi |
| 32 | Yazılım | `SISTEM` komutu |

Vektör 5 ön alımlı çekirdek için eklendi: bir görevin en dış çerçevesinden
dönmesi tanım gereği boş bir dönüş yığınına düşer — kimse onu `CAGIR` ile
çağırmamış, çizelgeleyici `KDON` ile fırlatmıştır. Çekirdek bunu "görev bitti"
olarak ele alır (bkz. *Ön alımlı çoklu görev*). Vektör kurulu değilken davranış
değişmez: tuzak yayılır ve makine durur.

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

### Arıza vektörleri: donanım hatası görevi öldürür, makineyi değil

Dört donanımsal arıza sınıfı kendi vektörüne gider: geçersiz komut (1), bellek
ihlali (2), sıfıra bölme (3), yığın taşması (4). Vektör kurulu değilse eski
davranış sürer — makine durur; tek başına koşan bir program için doğru olan da
budur. `kutuphane/tuzak.flow` dâhil edildiğinde ise arıza **görevi** öldürür:
TCB `ZOMBI` işaretlenir, hata kodu `BEKLEME_KODU`'na yazılır, ölüm ilmuhaberi
PID 0'ın posta kutusuna düşer ve çizelgeleyici sıradaki göreve geçer. Öykünücü
ile RTL bunu aynı komut sınırında yapar (`donanim/tb/tuzak_gorev.flow`,
bit-tam).

İki ayrıntı bu tasarımı taşıyor:

* **Patlama adresi ayrı bir yazmaçta.** `KESME_SK` (0xFE0E) `KDON`'un döneceği
  adrestir; teşhis adresini oraya yazmak arızalı komutu sonsuza kadar tekrar
  ettirirdi. `TUZAK_SK` (0xFE0D) bu yüzden ayrı: hangi komutun patladığını
  söyler, akışa karışmaz.
* **Arızada pencere tahliye edilir.** IRQ0 komut sınırında gelir ve derinliği
  öngörülebilir; arıza sekiz yuvası da dolu bir görevde patlayabilir. Tahliye
  olmasa yordam daha ilk yerel değişkeninde dökülmeye başlardı. `ZAMANLAYICI`
  denetiminin `TAHLIYE` biti ikisini birden yönetiyor.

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

## Ön alımlı çoklu görev (`kutuphane/gorev.flow`)

Yukarıdaki TCB, zamanlamanın **yapılabilir** olduğunu gösterir. Bu bölüm onu
işletim sistemine bağlar: `masa.flow` masaüstü artık düz bir döngü değil, PID
0'dır ve `kos` ile yüklenen program PID 1 olarak onunla aynı işlemciyi
paylaşır.

### Neden döner pencerede zor

Bağlam geçişi, klasik mimarilerde birkaç yazmacı yığına itmektir. Burada
işlemcinin içinde o an hangi derinlikte olduğu belli olmayan 8 yuvalık dairesel
bir pencere, ona bağlı bir dökülme yığını ve ayrı bir dönüş yığını durur.
Üçünü de kaydetmek gerekir — ve kesme yordamının kendisi de aynı pencerede
çalışır.

İki donanım eklentisi bunu çözer:

**1. Ayrık zamanlayıcı bloğu (`0xFE50..0xFE52`).** Eski `ZAMANLAYICI_ESIK`
(`0xFE05`) denetimi, periyodu ve sayacı tek yazmaca sıkıştırıyordu. Ön alımlı
çekirdek üçünü ayrı ister: zamanlayıcıyı periyodu unutmadan durdurabilmek
(kritik bölge), kesme üretmeden saydırabilmek (yoklamalı ölçüm), sayacı
doğrudan kurabilmek (bir görevin dilimini uzatmak). `0xFE05` bu blok üzerinde
çalışan bir uyumluluk takma adı olarak kaldı; birim **yürütülen komuttur**,
saat vuruşu değil.

**2. Tam pencere tahliyesi (`KONTROL` bit 2).** Bit kapalıyken kesme yordamı
kesilen görevin penceresi üzerinde uyanır: derinlik 0 ile 8 arasında herhangi
bir şey olabilir ve çizelgeleyicinin ittiği her yuva görevin verisini RAM'e
döker. Bit açıkken donanım, çerçeveyi yığdıktan **sonra** pencereyi, dökülme
yığınını ve dönüş yığınını boşaltır. Çizelgeleyici daima derinlik 0'da uyanır;
`KDON` üçünü de çerçeveden geri getirir. Bit yalnızca IRQ0'a bağlıdır — ön
alımın kaynağı odur ve tahliyeye ihtiyacı olan tek yordam çizelgeleyicidir.

`KESME_SK` (`0xFE0E`) ve `KESME_BAYRAK` (`0xFE0F`) kesme yığınının tepesindeki
çerçeveye salt okunur bakar: kesilen görevin `SK`'si, önceki `IE` değeri,
tahliye edilip edilmediği ve kesildiği andaki pencere derinliği.

### Dilde kesme yordamı

`.flow` dilinde `kesme <vektor>` bildirimi bir donanım kesme yordamı tanımlar.
`flow`dan üç noktada ayrılır ve üçü de donanımdan gelir:

```
kesme 16 =>
    ...
[: end :]
```

1. `DON` ile değil `KDON` ile biter — dönüş adresi dönüş yığınında değil, kesme
   çerçevesindedir. `yield` bu yüzden yasaktır.
2. Çağrılamaz; parametresi ve dönüşü yoktur. Tek çağıranı donanımdır. Kod
   üreteci vektör hücresini (`.vektor n, kesme_n`) kendisi yazar.
3. `@data` etkinleştirme çerçevesi **açamaz**. Prolog kesilen görevin çerçeve
   yığınına biner ama `KDON`'dan önce epilog çalışmaz; açılan çerçeve sonsuza
   dek sızardı. Yerelleri sekiz yuvaya sığmayan bir yordam derleme hatasıdır.

Üç gömülü akış eşlik eder: `kesme_ac()` / `kesme_kapat()` küresel `IE`
bayrağını çevirir (`IE` bir yazmaç değil, işlemcinin iç durumudur; `@io`'da
karşılığı yoktur) ve `akis_adresi(ad)` bir akışın kod adresini değer olarak
verir — görev girişi, geri çağırma ve atlama tablosu için gereken tek ilkel.

### Görev bloğu (120 sözcük)

İlk 112 sözcük donanımın TCB'sidir (biçimini `0xFE07`/`0xFE08` dayatır); geri
kalanı yazılımındır:

| Ofset | Alan |
| --- | --- |
| `+0..+111` | Donanım TCB'si |
| `+112` | `DURUM`: 0 boş, 1 hazır, 2 bitti |
| `+113` | Görevin `__cerceve_ptr` değeri |
| `+114` | Görevin `__arena_ptr` değeri |
| `+115` | Görevin giriş adresi |
| `+116` | Görevin yürüttüğü toplam komut |
| `+117` | Görevin sebep olduğu toplam dökülme |
| `+118` | `ENGEL_ARG` — uykuda kalan komut / beklenen aygıt işlemi |
| `+119` | `BEKLEME_KODU` — aygıtın döndürdüğü durum kodu |
| `+120` | `ONCELIK_TABAN` — doğumda verilen kalıcı sınıf (0..3) |
| `+121` | `ONCELIK_ETKIN` — yaşlandırmadan sonraki anlık öncelik |
| `+122` | `AC_KALMA_DILIMI` — CPU alamadan geçen ardışık döngü |
| `+123` | `POSTA_BAS` — okunacak zarfın indeksi (0..7) |
| `+124` | `POSTA_SON` — yazılacak zarfın indeksi (0..7) |
| `+125` | `POSTA_SAYISI` — bekleyen zarf sayısı (0..8) |
| `+126` | `ARENA_TABAN` — görevin dinamik bölgesinin başı (nöbetçi) |
| `+127` | `ARENA_TAVAN` — aşılamayacak üst sınır (nöbetçi) |

128 sözcüklük blok bu ikisiyle tamamen doldu.

Blok 120 sözcükten **128**'e çıktı. Şartname öncelik alanlarını `+114..+116`'ya
koyuyordu ama o üç hücre `__arena_ptr`, giriş adresi ve komut sayacı
tarafından tutuluyor; 120 sözcüklük blokta boş hücre kalmamıştı. 128 ayrıca
ikinin kuvvetidir: blok adresi artık çarpma değil kaydırma
(`taban + pid << 7`), sıra da bölme değil kaydırmayla geri hesaplanıyor.

`+113` ve `+114` isteğe bağlı değildir. `__cerceve_ptr` (0x0204) ve
`__arena_ptr` (0x0300) **tek** küresel hücrelerdir; iki görev onları paylaşsa
etkinleştirme çerçeveleri ve tahsisleri iç içe girerdi. Çekirdek küresellerinin
tabanı bu yüzden `0x0200` seçildi: `cek[4]` tam olarak `__cerceve_ptr`,
`cek[256]` tam olarak `__arena_ptr`. Kesme yordamı parametre alamaz, durumu
sabit adreslerden okumak zorundadır.

### Görev durumları

İkili model (hazır/bitti) yetmiyordu: aygıt bekleyen bir görev 20 000 komutluk
zaman dilimini bir yoklama döngüsünde harcıyordu. Yedi duruma ayrıldı:

| Kod | Durum | Anlamı |
| --- | --- | --- |
| 0 | `BOS` | Blok tahsis edilmemiş |
| 1 | `HAZIR` | Çalıştırılabilir, CPU bekliyor |
| 2 | `KOSUYOR` | İşlemcide aktif |
| 3 | `BLOKLU_DISK` | Sektör aktarımını bekliyor |
| 4 | `BLOKLU_AG` | WNIC yanıtını bekliyor |
| 5 | `UYKU` | `ENGEL_ARG` komut kadar askıda |
| 6 | `ZOMBI` | En dış çerçeveden döndü, temizlik bekliyor |
| 7 | `BLOKLU_GIRDI` | Girdi olayını ya da tavan süreyi bekliyor |
| 8 | `BLOKLU_IPC_AL` | Posta kutusuna zarf gelmesini bekliyor |
| 9 | `BLOKLU_IPC_VER` | Hedef posta kutusunda yer açılmasını bekliyor |

Çizelgeleyici yalnızca `HAZIR` görevleri sıraya alır; diğerleri tek koşul
sınamasıyla atlanır. Koşan görev arama başında `HAZIR`'a döndürülür, böylece
"tek koşabilir görev kaldı" hâli kendiliğinden doğru çalışır — arama tam tur
atıp ona geri döner.

### Öncelik sınıfları ve yaşlandırma

Küçük sayı yüksek öncelik demektir:

| Sınıf | Ad | Kullanım |
| --- | --- | --- |
| 0 | Kritik / etkileşim | Masaüstü çekirdeği (PID 0), girdi işleyicileri |
| 1 | Yüksek / G/Ç | Aygıt bloklamasından yeni uyanan görev |
| 2 | Normal | Varsayılan kullanıcı süreci |
| 3 | Arka plan | CPU yoğun hesaplama |

Seçim tek geçişlidir: tarama hem yaşlandırmayı yapar hem en küçük
`ONCELIK_ETKIN` değerini bulur. Seçimin durumu yerel değil küresel
(`cek[13]` en iyi öncelik, `cek[14]` en iyi blok) — dördüncü bir yerel pencere
zirvesini sekizin üstüne çıkarır ve çizelgeleyicinin kendisi dökülürdü.

**Açlık önleme.** Seçilmeyen her `HAZIR` görevin `AC_KALMA_DILIMI` sayacı
artar; 4'e ulaşınca `ONCELIK_ETKIN` bir kademe yükselir ve sayaç sıfırlanır.
Görev koştuğu an önceliği tabanına geri düşer. Sınıf 3 bir görev en geç
3 × 4 = 12 döngüde sınıf 0'a tırmanır.

Aygıt bloklamasından uyanan görev ayrıca sınıf 1'e terfi eder: tamponunu
hızlıca boşaltması gerekiyor. O da koştuğu an tabanına döner.

**Şartnamedeki açlık hatası.** Şartname seçimi `ONCELIK_ETKIN < en_iyi` ile
yapıyor ve taramayı tablonun başından başlatıyordu. Sınıf 0'a tırmanan bir
görev PID 0 ile berabere kalır ve **hiçbir zaman seçilemezdi** — açlık önleme
tam olarak önlemeye çalıştığı şeyi üretirdi. Tarama burada aktif görevin bir
sonrasından başlıyor, dolayısıyla eşit öncelikliler arasında sıra dönüyor.

| Akış | İşlev |
| --- | --- |
| `gorev_oncelik_kur(pid, sinif)` | Taban ve anlık önceliği kurar |
| `gorev_onceligi(pid)` | Anlık (yaşlandırılmış) öncelik |
| `gorev_aclik_dilimi(pid)` | CPU alamadan geçen ardışık döngü |

### Arena dilimleri (`kutuphane/bellek.flow`)

İşlemcide MPU/MMU yok: bütün görevler tek bir `@data` uzamını paylaşıyor ve
donanım hiçbir erişimi engellemiyor. Yalıtım bu yüzden **yerleşimle** sağlanıyor
— her göreve ayrık bir adres aralığı, TCB'nin son iki hücresi de o aralığın
nöbetçisi.

| Aralık | Sahip |
| --- | --- |
| `0x0204` / `0x0300` | `__cerceve_ptr` / `__arena_ptr` sistem sözcükleri |
| `0x0301..0x2FFF` | Üretilen veri bölümü |
| `0x3000..0x3FFF` | PID 0'ın çerçeve yığını (`CERCEVE_TABANI`) |
| `0x4000..0x6FFF` | PID 0 arenası — 12 288 sözcük |
| `0x7000..0xDFFF` | PID 1..7 dilimleri — görev başına tam 4 096 sözcük |
| `0xE000..0xEFFF` | Rezerve sistem tamponu |
| `0xF000..0xFDFF` | Donanımsal dökülme yığını |
| `0xFE00..0xFFFF` | MMIO |

Dilim tabanı `0x7000 + ((pid - 1) << 12)` ile bulunur; çarpma ve bölme yok.
Konuk diliminin ilk 1024 sözcüğü çerçeve yığını, kalan 3072'si arena.

**Şartnameden sapma:** şartname PID 0'a `0x2000..0x6FFF` veriyordu.
`0x3000..0x3FFF` derleyicinin çerçeve yığını ve `0x4000` da onun arena
başlangıcı; PID 0'ın arenası bu yüzden `0x4000`'den başlıyor.

| Akış | İşlev |
| --- | --- |
| `gorev_dogur(pid, giris)` | Standart dilimi uygular, nöbetçileri kurar, arenayı temizler |
| `arena_ayir(sozcuk)` | Sınır denetimli tahsis; yer yoksa 0 |
| `arena_isaret()` / `arena_geri(m)` | Geçici tahsisleri toplu bırakma |
| `arena_sifirla()` | Bütün dinamik alanı `O(1)` geri verir |
| `arena_kalan()` | Kalan sözcük; sınır kurulmamışsa −1 |

**İki sınır denetlenmiyor ve bunu bilmek gerekiyor.**

Birincisi çerçeve yığını: prolog derleyici tarafından üretiliyor ve araya bir
denetim sokulamıyor. Taşarsa arenaya yürür. 1024 sözcük ölçümden geldi.

İkincisi `alloc` deyimi: arena imlecini **satır içi** artırıyor
(`src/dil/kod_uretec.rs`, `alloc_uret`) ve nöbetçiye bakmıyor. Sınır denetimi
bu yüzden `arena_ayir` kullanan programlar için geçerli — VPU kilidiyle aynı
durum, donanımda ayrıcalık yokken kural kural olarak kalıyor. `alloc`'u da
denetlemek kod üretecini değiştirmeyi **ve** taşmada ne yapılacağına karar
vermeyi ister: `alloc` bir deyim olduğu için hata döndüremez, ancak tuzak
üretebilir — ve çok görevli bir sistemde tek bir görevin taşması yüzünden
makineyi durdurmak yanlış olurdu.

**Çöp toplama:** görev vektör 5 ile zombiye düştüğünde çekirdek `TCB[+114]`'ü
`TCB[+126]` seviyesine geri çekiyor. Bump-pointer modelinde parçalanma yok,
maliyet `O(1)`.

### Zarf tabanlı IPC (`kutuphane/ipc.flow`)

Önceki `mesaj.flow` tek yönlü bir glif halkasıydı: konuk yazar, masaüstü okur.
Adres yok, tip yok, geri baskı yok. Yerini posta kutusu aldı ve eski modül
kaldırıldı — iki paralel IPC mekanizması tutmak, ikisini de yarım bırakmak
olurdu.

**Zarf sekiz sözcüktür** ve bu kasıtlı: ikinin kuvveti olduğu için indeksleme
çarpma değil kaydırma (`<< 3`), ve zarfın tamamı tek seferde pencereye sığar.

| Ofset | Alan |
| --- | --- |
| `+0` | `KAYNAK_PID` — gönderen (çekirdek doldurur) |
| `+1` | `HEDEF_PID` — alıcı (çekirdek doldurur) |
| `+2` | `MESAJ_TIPI` — 1 metin, 2 komut, 3 veri, 4 blok |
| `+3` | `YUK_BOYU` — geçerli yük sözcüğü sayısı (0..4) |
| `+4..+7` | `YUK` — doğrudan veri alanı |

Kısa mesajlar — glif paketleri, koordinatlar, sayılar — işaretçi kullanmadan
doğrudan yükte taşınır. Her görev için 8 zarflık dairesel kuyruk (64 sözcük)
ayrılır; zarf adresi `TABAN + (pid << 6) + (indeks << 3)`, çarpma ve bölme yok.

| Akış | İşlev |
| --- | --- |
| `ipc_kur(taban)` | Posta kutusu alanını kurar (`sayi << 6` sözcük) |
| `ipc_gonder(hedef, zarf)` | 0 kuyruk dolu, 1 bırakıldı, 2 posta kutusu yok |
| `ipc_gonder_bekle(hedef, zarf)` | Yer açılana kadar bloklanır (geri baskı) |
| `ipc_al(zarf)` | Kendi kutusundan bir zarf; boşsa 0 |
| `ipc_al_bekle(zarf, tavan)` | Zarf gelene ya da tavan dolana kadar bekler |
| `ipc_metin_gonder(hedef, zarf, pack)` | Dört glifi `IPC_METIN` olarak yollar |
| `ipc_sayi_gonder(hedef, zarf, v, basamak)` | Sayıyı dörtlü glif paketlerine böler |

**Uyandırma çizelgeleyiciden geçmez.** `ipc_gonder` alıcıyı, `ipc_al` da
bekleyen göndericiyi doğrudan `HAZIR` yapar. Gecikme bir zaman dilimi değil,
birkaç komut. Çizelgeleyicinin tek işi `BLOKLU_IPC_AL` için zaman aşımını
işletmek — `BLOKLU_IPC_VER` taramaya hiç girmez.

**Posta kutusu kurulu değilken gönderim 2 döner ve zarf düşürülür.** Koruma
şart: taban 0 üzerinden yazmak doğrudan vektör tablosunu ezerdi ve `ipc.flow`
içeren bir konuğun çekirdek olmadan (kabuk altında) koşabilmesi gerekiyor.

**Şartnameden sapma: kaynak PID filtresi yok.** Şartname `ipc_al`'a bir filtre
veriyordu ama FIFO halkadan sırasız eleman çıkarmak farklı bir veri yapısı
ister. Posta kutusu zaten görev başına ayrı ve her zarf `KAYNAK_PID` taşıyor;
ayıklamayı alıcı yapabiliyor.

**Kilitlenme uyarısı:** `ipc_gonder_bekle` zaman aşımsızdır. İki görev
birbirinin dolu kuyruğuna bloklanarak yazarsa ikisi de uyanmaz. Bloklamayan
`ipc_gonder` bu yüzden temel yoldur; metin akışında ise geri baskı bilinçli
seçim — bir satırın ortasından glif kaybetmek sessiz bir bozulma olurdu.

Masaüstü entegrasyonu: konuklar `PID 0`'a `IPC_METIN` zarfı atar, olay döngüsü
her karede posta kutusunu yoklar ve metni terminal penceresine yazar. Konuk
hiçbir VPU yazmacına dokunmaz. `ornekler/gorev_selam.flow` on zarf yolluyor ve
kutu sekiz alıyor, dolayısıyla geri baskı yolu o testte de koşuyor.

### Gönüllü çekilme ve askıya alma

| Akış | İşlev |
| --- | --- |
| `gorev_birak()` | Kalan dilimi bırakır, durum değişmez |
| `gorev_uyut(komut)` | `UYKU`, verilen komut bütçesi kadar |
| `gorev_disk_bekle(lba)` | `BLOKLU_DISK` |
| `gorev_ag_bekle(hedef)` | `BLOKLU_AG` |
| `gorev_bekleme_kodu(pid)` | Uyandıran aygıtın durum kodu |
| `gorev_girdi_bekle(tavan)` | `BLOKLU_GIRDI`, girdi olayına ya da tavana kadar |
| `gorev_girdi_kodu(pid)` | Uyandıran olay: bit 0 klavye, bit 1 fare, 4 tavan |
| `gorev_hazir_sayisi()` | PID 0 dışındaki koşabilir görev sayısı |
| `gorev_kosullu_blokla(durum, arg)` | PID 0'ı ancak koşabilir görev varsa askıya alır |

Erken bağlam geçişi için ayrı bir "çizelgele" komutu yok: `gorev_birak`
zamanlayıcı sayacını (`0xFE52`) 1'e çeker ve bir sonraki komutta IRQ0 kalkar.
Var olan ön alım yolu yeniden kullanılıyor.

Uyandırma çizelgeleyicinin içindedir. Her bağlam geçişinde `UYKU` görevlerinin
`ENGEL_ARG` değerinden geçen dilim süresi düşülür, `BLOKLU_DISK` için
`DISK_DURUM`, `BLOKLU_AG` için `WNIC_DURUM` okunur; aygıtın durum sözcüğü
`BEKLEME_KODU`'na kopyalanır, böylece görev uyandığında yoklama yapmadan
sonucu öğrenir.

**Bekleyen yoksa tarama hiç koşmaz.** `cek[12]` bekleyen görev sayısıdır;
`gorev_blokla` artırır, uyandıran her yol azaltır. Sayaç sıfırken çizelgeleyici
döngüyü kurmaz bile.

**Boş görev PID 0'dır** ve `gorev_blokla` onun için sessizce etkisizdir.
Böylece "çalıştırılabilir hiçbir görev yok" hâli oluşamaz.

Tek istisna `gorev_girdi_bekle`dir ve kural orada da bozulmaz, koşula bağlanır:
PID 0 ancak sistemde koşabilir başka bir görev varken uykuya girer, yoksa çağrı
etkisizdir. Uyanma koşulu **veya**dır — klavye/fare olayı ya da tavan sürenin
dolması.

`GIRDI_DURUM` (`0xFE44`) yıkıcı okunur: bit 1 (fare değişti) okundukça
temizlenir. Çizelgeleyici onu tek yerde ve yalnızca girdi bekleyen bir görev
varken okur, okuduğu değeri de atmaz — görevin `BEKLEME_KODU`'na yazar.
Sözleşme: girdi bekleyen görev fare kenarını çizelgeleyiciden öğrenir, `0xFE44`'ü
kendisi yoklamaz. Fare **konumu** (`0xFE40..0xFE42`) seviye sinyalidir,
etkilenmez.

Şartname bu tarama için `0xFE43` ve `0xFE40` adreslerini veriyordu; ikisi de
yanlış. `0xFE43` klavye kuyruğunun kendisidir ve okumak bir tuşu **düşürür** —
çizelgeleyici kullanıcının tuşlarını yerdi. `0xFE40` ise farenin X konumu.

`IRQ4` (vektör 20) erken uyandırma hattıdır: WNIC işi bitirdiğinde bir sonraki
`IRQ0`'ı beklemeden `BLOKLU_AG` görevi `HAZIR` yapılır. İki sapma var —
yordam derinlik 0'da uyanmaz (tam tahliye biti `IRQ0` hattına bağlıdır, hat
başına bir tahliye maskesi ister) ve bağlam değiştirmez.

### Görev nasıl biter

Görevin dönüş yığını **boş** başlatılır. En dış çerçevesinden döndüğünde `DON`
boş yığına düşer ve donanım `ReturnStackUnderflow` üretir. Bu tuzağa yeni bir
vektör verildi (`5`); çekirdek onu "görev bitti" olarak ele alır, bloğu
`ZOMBI` işaretler ve sırayı devreder. Vektör kurulu değilken davranış
değişmez: tuzak yayılır ve makine durur.

Bir görevi başlatmak için ayrı bir "iş parçacığı fırlat" komutu yoktur:
`gorev_kur` sıfırlanmış bir işlemci durumu yazar (pencere boş, dökülme boş,
dönüş yığını boş, `SK` = giriş, `IE` = 1) ve ilk zamanlayıcı kesmesinde
çizelgeleyici o bloğu `BAGLAM_YUKLE` + `KDON` ile canlandırır.

### Ölçülen maliyetler

| Ölçü | Değer |
| --- | --- |
| Bağlam geçişi (bekleyen yokken) | **463 komut** (kaydet + yaşlandır + seç + muhasebe + yükle) |
| Uyandırma taraması | Bekleyen varken görev başına birkaç on komut |
| Taban zaman dilimi | 2000 komut (`gorev_on_alim_ac` alttan kırpar) |
| Masaüstünün kullandığı dilim | 20000 komut (~%1 ek yük) |
| Görev başına dökülme yedeği | 64 sözcük |
| Görev başına dönüş yığını yedeği | 32 sözcük |

Taban periyot bir kaza sonucu bulundu: ilk sürümde 50 komut verilmişti ve
makine kilitlendi. Zaman dilimi geçişin kendisinden kısa olunca IRQ0
çizelgeleyicinin içinde yeniden kalkıyor, `KDON`'dan sonra hemen tekrar
dallanıyor ve hiçbir görev tek komut bile yürütemiyor.

Geçiş maliyeti iki adımda 208'den 463'e çıktı: önce yedi durumlu model (koşan
görevin durumunun çevrilmesi, sarma denetimi, sıranın blok adresinden geri
hesaplanması) 369'a, sonra öncelik taraması ve yaşlandırma 463'e taşıdı. Taban
periyot da bu yüzden 1000'den 2000'e alındı.

**Çizelgeleyici hâlâ dökülmüyor** ve bu ucu ucuna sağlandı. `cizelge_sec` üç
yerelle yazılmak zorunda: dördüncüsü (sıranın kendisi) zirveyi yediye çıkarıyor
ve kesme yordamının iki yuvasıyla birlikte sekizi aşıyordu — ölçmeye çalıştığı
şeyi bozan bir ölçüm aleti. Sıra artık taşınmıyor, sondaki tek bölmeyle blok
adresinden geri hesaplanıyor. Görev tablosunun bitiş adresi de bu yüzden ayrı
bir küresel (`cek[11]`): sarma denetimi onsuz bir çarpma, çarpma da pencerede
bir yuva daha ister.

### Öncelik gerçekten sıraya yansıyor mu?

Aynı gövdeyi koşan iki görev, tek farkları öncelik sınıfı. Ölçüm gözetmen de
dâhil (o da bir görev ve sınıf 2'de):

| Görev | Sınıf | Yürüttüğü komut |
| --- | --- | --- |
| PID 1 | 1 | 1 020 970 |
| PID 0 (gözetmen) | 2 | 407 378 |
| PID 2 | 3 | 202 650 |

İki iddia birlikte sınanıyor. Yalnızca oran sınansaydı yaşlandırmayı tamamen
kaldırmak testi geçerdi; yalnızca alt sınır sınansaydı önceliği yok saymak
geçerdi. Sınıf 3 görev en düşük payı alıyor ama **aç kalmıyor**.

Yaşlandırmanın kendisi ayrı ölçülüyor: gözetmen koşu boyunca gördüğü en düşük
`ONCELIK_ETKIN` değerini saklıyor. Ölçülen değer 1 — sıfır değil, çünkü sınıf
0'a terfi ile seçilme aynı tarama geçişinde oluyor ve sınıf 0 dışarıdan hiç
gözlemlenemiyor.

### Masaüstünde bunun bedeli ve olay uykusu

`gorev_baslat` PID 0'ı sınıf 0'a koyar (şartname: kritik/etkileşim) ve
`gorev_kur` konukları sınıf 2'ye. Masaüstünün render döngüsü hiç bitmediği
için konuk sekiz döngüden birini alıyordu. Çözüm, döngünün her karenin sonunda
`gorev_girdi_bekle(400000)` çağırması:

| | İşbirlikçi | Round-robin | Öncelikli | Olay uykusu |
| --- | --- | --- | --- | --- |
| `kos COLLATZ` duvar saati | ~2,1 M | ~4,3 M | ~17 M | **~3,2 M** komut |

Konuğun kendi işi hiç değişmiyor (2,13 M komut); değişen, ona düşen pay.

**Tavan süre neden 400 000?** Girdi geldiğinde uyanma zaten anında; tavan
yalnızca hiçbir şey olmazken ne kadar bekleneceğini söyler, yani bedeli
tepkisellik değil animasyon hızıdır. Bir kare çizimi ~160 000 komut tuttuğu
için konuğun payı `tavan / (tavan + 160000)` oranında çıkıyor — ölçülen eğri:

| Tavan | 40 000 | 120 000 | 400 000 | 1 200 000 |
| --- | --- | --- | --- | --- |
| Konuğun payı | %24 | %42 | %64 | %80 |

Şartnamenin önerdiği 40 000 %24'te kalıyor ve beklediği %90-95'e ulaşmıyor;
o oran için boş karelerin **hiç çizilmemesi** (kirli bayrak) gerekir. Onu
uygulamadım: masaüstünün her durum değişikliğini işaretlemesi gerekir ve
otuzdan fazla piksel testi bu yolun üstünde duruyor. 400 000, konuk koşarken
kare hızını ~2,5 kat düşürüp konuğa CPU'nun üçte ikisini veriyor ve mesaj
kuyruğu (32 glif) taşmadan boşaltılıyor.

Politika yine de tek çağrıyla değişir — `gorev_oncelik_kur(0, 2)` eski dengeyi
geri getirir. Yoklama yapan bir gözetmen için doğru sınıf zaten 3'tür;
`ornekler/coklu_gorev.flow` ve `ornekler/uyuyan_gorev.flow` kendi PID 0'larını
böyle çekiyor.

### Uyku gerçekten dilim kazandırıyor mu?

`ornekler/uyuyan_gorev.flow` iki görevi aynı duvar saati boyunca canlı tutar.
Biri hep hesaplar, diğeri az iş yapıp `gorev_uyut(6000)` ile çekilir:

```
$ ceky kos uyuyan_gorev.bin
yog:208461
uyk:24889
bag:174
```

Sayılar görevlerin **gerçekten yürüttüğü** komutlardır (çizelgeleyici her
geçişte donanım sayacının artışını kesilen görevin bloğunda biriktirir). Uyku
olmasaydı round-robin ikisine de yaklaşık eşit dilim verirdi; uykucu %12'sinde
kalıyor.

Bir muhasebe ayrıntısı: geçişin kendi maliyeti, kesilen değil **sonraki**
göreve yazılır (sayaç çizelgeleyicinin içinde güncelleniyor). Uykucunun 24 889
komutunun büyük kısmı kendi işi değil, uyandığı ~20 dilimin geçiş bedelidir.

### Görev başına muhasebe

Donanımda tek bir komut ve tek bir dökülme sayacı var; ikisi de kimin adına
saydığını bilmiyor. Çizelgeleyici her geçişte iki sayacın son geçişten beri
artışını kesilen görevin bloğunda biriktirir. Masaüstünün özet satırındaki
`K` ve `D` alanları bu yüzden konuğun **kendi** payıdır, geçen süre değil.

### Uçtan uca: `kos`

```
> kos COLLATZ
KOSUYOR.
...            <- masaustu bu sirada kare cizmeye devam eder
TAMAM D:0000  K:0151
```

`komut_kos` artık programı çağırmaz, **başlatır**: DMA ile kod bölgesine döker,
`gorev_kur` ile PID 1'i kurar ve döner. Ana döngü her karede `kos_bitisini_yokla`
ile durumu yoklar. Kanıt `masa_kos_konuk_kosarken_masaustu_kare_cizmeye_devam_eder`
testindedir: konuk görevin doğduğu ve öldüğü anlar yakalanır, arada VPU'nun
taradığı kare sayısının arttığı doğrulanır.

Beklenmedik bir kazanç: konuk artık trambolinden değil `KDON` ile giriyor ve
donanım pencereyi tahliye ettiği için **derinlik 0**'da uyanıyor. Şartnamenin
"tabanda en fazla 4 yuva kalsın" invaryantı sınırdan değil inşaattan
sağlanıyor; `--taban-pencere` bayrağı konuklar için gereksizleşti. `selam.flow`
işbirlikçi sürümde döküldüğü hâlde artık hiç dökülmüyor.

### Ekranın tek sahibi

İşlemcide kullanıcı/denetçi ayrımı yok, dolayısıyla bir konuğun VPU
yazmaçlarına yazması **engellenemez**. Sözleşme bu yüzden zorlayıcı değil
kurumsaldır: ekranı donanım düzeyinde çizen tek süreç masaüstü çekirdeğidir
(PID 0), başkası söylemek istediğini PID 0'ın posta kutusuna `IPC_METIN`
zarfıyla bırakır (bkz. [Zarf tabanlı IPC](#zarf-tabanlı-ipc-kutuphaneipcflow)).

`ornekler/gorev_selam.flow` bunu kullanır ve hiçbir VPU yazmacına dokunmadan
terminal penceresine yazar.

### Aynısı RTL'de

Çekirdek yalnızca öykünücüde değil, `donanim/` altındaki Verilog uygulamasında
da koşuyor. `cekirdek.v`'ye kesme birimi eklendi (IE, IRQ0 gönderimi, `KDON`,
`SISTEM`, vektör 5, bağlam serileştirme), `bellek.v`'ye zamanlayıcı bloğu,
kesme çerçevesi penceresi ve girdi bloğu (`0xFE40..0xFE44`). `coklu_gorev` programı RTL'de **174 476 komut**
yürütüp 141 baytı altın modelle bit-tam aynı basıyor — paylaşılan günlükteki
yarış deliğine kadar.

İki tasarım kararı öykünücüden ayrıldı ve ikisi de RTL'in fiziksel kısıtından
geliyor:

- **Zamanlayıcı çevrim değil komut sayar.** Aynı program iki gerçeklemede
  farklı çevrim sayısında koşar; çevrim tabanlı bir sayaç farklı komutta
  keserdi. 3 çevrimlik bellek gecikmesiyle `coklu_gorev` 1 069 022 yerine
  1 633 190 çevrim sürüyor ama aynı 174 476 komutu yürütüyor.
- **Dökülme ve dönüş yığını kopyalanmaz, taşınır.** 256 dönüş + 3 584 dökülme
  sözcüğü için gölge yazmaç yok; tahliyede taban gösterge kayar, `KDON`'da geri
  konur. Kesme yordamı kesilen görevin verisinin üstüne değil ardına yazar.

Klavye ve fare de RTL'de: fare konumu seviye, klavye 16 gliflik bir FIFO ve
`0xFE44` ikisinin durumunu tek yazmaçta toplar. Yıkıcı iki okuma — `0xFE43`
glifi düşürür, `0xFE44` fare mandalını temizler — istek kenarına değil
`hazir` üretilen çevrime bağlı; yoksa bellek gecikmesi olayı vaktinden önce
yerdi. Sonuç: `GOREV_BLOKLU_GIRDI` durumundaki bir görev artık RTL'de de
gerçek girdiyle uyanıyor. `donanim/tb/girdi_uyku.flow` öykünücüde tavan
süreyle **8 706 346** komutta uyanırken RTL'de pinden gelen olayla **18 343**
komutta bitiyor — 475 katlık fark, uyanmanın zaman aşımından gelmediğinin
kanıtı.

Disk de RTL'de: `sd_spi.v` MicroSD kartın SPI kipini yürütür (CMD0, CMD8,
CMD55/ACMD41, sonra CMD17), `disk_denetleyici.v` bir CekyFS sektörünü SD
bloğuna çevirir (`SD_blok = LBA >> 1`, çünkü 512 baytlık blok tam iki 256
baytlık sektör taşır) ve gelen baytları sözcüğe çözüp DMA ile RAM'e döker. DMA
çekirdekle aynı bellek portunu paylaşır ve önceliklidir; geri baskı iki
yönlüdür — DMA beklerken SPI hattı bayt sınırında dondurulur, DMA belleği
kullandığı çevrimde de çekirdek duraklar.

Bunun bir bedeli var: öykünücüde disk okuması `DISK_KOMUT` yazmasının içinde
biter, silikonda bir sektör ~8500 çevrim sürer. Maske ROM ile
`kutuphane/cekyfs.flow` bu farkı `DISK_DURUM`'un meşgul bitini yoklayarak
kapatıyor — öykünücüde döngü ilk turda çıktığı için davranış değişmedi.

Sonuç, makinenin **gerçek SPI çevrimleriyle SD karttan açılması**:
`donanim/tb/onyukleme_tb.v` içinde `kod_ram` ve `veri_ram` sıfırla başlar,
yalnızca maske ROM doludur, ve diskten gelen 458 kod + 253 veri sözcüğüyle
program öykünücüyle **aynı metni** basar.

Ayrıntı ve bilinen sınırlar: [donanim/OKUBENI.md](donanim/OKUBENI.md).

### Kendi başına örnek: `ornekler/coklu_gorev.flow`

Masaüstü olmadan, üç görevle:

```
$ ceky kos coklu_gorev.bin
AAABBBAABBAABBAABBAABBAABBAABB AABBBAABBAABBAABBAABB...
gec:56
bag:73
yar:1
```

A ve B birbirini beklemez, birbirine haber vermez ve gönüllü olarak bırakmaz:
ikisi de düz bir sayma döngüsüdür. Günlükteki her `A`→`B` değişimi bu yüzden
bir ön alımın kanıtıdır.

Üçüncü sayı (`yar`) paylaşılan günlükteki hiç yazılmamış yuvaları sayar.
`gunluk_yaz` kilitsizdir ve ön alım iki satırının arasına düşebilir: A indeksi
hesaplar, B araya girip birkaç glif yazar, A uyanıp eski indekse yazdıktan
sonra sayacı kendi hesabıyla ilerletir — aradaki bir yuva hiç yazılmadan
atlanır. Değerler zamanlamaya bağlıdır; öykünücü deterministik olduğu için aynı
ikili her koşuda aynı sayıyı verir, ama çizelgeleyici bir komut kısaldığında
değişirler. Testler bu yüzden tam eşitlik değil, eşik sınar.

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

Sembol tablosuna kullanıcı akışlarından önce **gömülü akışlar** girer.
Gövdeleri yalnızca kod üretecinde vardır ve kaynakta aynı adı tanımlamak
`Duplicate flow definition` verir:

| Gömülü akış | İşlev |
| --- | --- |
| `kod_cagir(cell adres)` | Kod bölgesindeki bir adrese dolaylı çağrı (bkz. [`kod_cagir` ve yükleme protokolü](#kod_cagir-ve-yükleme-protokolü)) |
| `akis_adresi(ad) -> cell` | Bir akışın kod adresi; argümanı ifade değil **akış adıdır** |
| `kesme_ac()` / `kesme_kapat()` | Küresel `IE` bayrağı (`KES_AC` / `KES_KAP`) |

Üçü de aynı boşluğu doldurur: dilde kod adresi bir değer değildir ve `IE` bir
`@io` yazmacı değildir, ama ön alımlı çekirdek ikisine de erişmek zorundadır.

Bildirim düzeyinde `flow` ve `entry`'nin yanına `kesme <vektor>` eklendi;
donanım kesme yordamı tanımlar ve `KDON` ile biter (bkz.
[Ön alımlı çoklu görev](#ön-alımlı-çoklu-görev-kutuphanegorevflow)).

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

## Standart kütüphane ve çoklu dosya

`kutuphane/stdlib.flow` konsol G/Ç ve sayı biçimlendirmesini `.flow` dilinin
kendisiyle yazılmış on akış olarak sunar. Derleyiciye gömülü değildir; sıradan
bir kaynak dosyadır ve kullanıcı kodu gibi derlenir.

| Akış | İmza | İş |
| --- | --- | --- |
| `put_glyph` | `(glyph c)` | Tek glifi `@io[0xFE00]`'a yazar |
| `print_nl` | `()` | Satır sonu (10) basar |
| `print_pack` | `(pack p)` | Paketteki 4 glifi sırayla basar, ilk null'da durur |
| `pack_null_var` | `(pack p) -> (cell var)` | Pakette null glif varsa 1, yoksa 0 |
| `print_str` | `(cell str_ptr, cell max_words)` | Paketli dizgiyi null'a ya da sınıra kadar basar |
| `hex_hane` | `(cell n) -> (glyph h)` | 0..15'i `'0'..'9'`/`'A'..'F'`'e çevirir |
| `print_hex` | `(cell val)` | Sözcüğü 8 haneli sabit genişlikte onaltılık basar |
| `print_int` | `(cell val)` | İşaretli onluk basar; 0 için `"0"`, negatifte `-` öneki |
| `get_glyph` | `() -> (glyph c)` | UART hazır olana dek dönerek bekler, glifi okur |
| `read_line` | `(cell buf_ptr, cell max_len) -> (cell count)` | Enter'a kadar okur, yankılar, tampona yazar |

`pack_null_var` ve `hex_hane` şartnamenin listesinde yoktu; `print_pack`,
`print_str` ve `print_hex` bunların üzerine kurulduğu için ayrı akış olarak
yazıldılar (bkz. karar 55).

**Paket düzeni.** Bir `pack` dört 7-bitlik glif taşır; glif *i* `(p >> (7*i)) &
0x7F` konumundadır, yani **ilk karakter en düşük bitlerdedir** ve 0 değeri
sonlandırıcıdır. `"CEKY" as pack` derleme anında `kod_uretec::paketle` ile aynı
düzende sabitlenir, dolayısıyla `print_pack("CEKY" as pack)` `CEKY` basar.

**`read_line` sözleşmesi.** En çok `max_len` glif okur, her birini yankılar ve
dizinin sonuna sonlandırıcı 0 yazar; bu yüzden tampon `max_len + 1` sözcük
olmalıdır. Enter (`10`) tampona yazılmaz ve yankılanmaz, sayıma da girmez.

**`print_int` tahsis yapmaz.** `alloc ... in @data` serbest bırakmayan bir
bump ayırıcıdır, bu yüzden çağrı başına dizi ayıran bir sürüm birkaç bin
çağrıdan sonra dökülme alanına girip tuzağa düşerdi. Bunun yerine önce
`v / bol < 10` olana dek onun kuvveti büyütülür ve haneler soldan sağa
bölünerek basılır; kütüphane akışları böylece döngüde sınırsız kez
çağrılabilir (bkz. karar 58).

**`print_hex` ve 31-bit sözcük.** Sözcük 31 bit olduğu için en üst hane yalnızca
3 bit taşır: ilk hane `(val >> 28) & 7`, kalan yedi hane 4'er bittir. Böylece
çıktı daima 8 hanedir ve `0x7FFFFFFF` `7FFFFFFF` olarak basılır.

### `include` ve birden çok kaynak

Kaynağı birleştirmenin iki yolu vardır ve ikisi de aynı boruya girer:

```
include "kutuphane/stdlib.flow"
```

```
ceky derle-flow kutuphane/stdlib.flow ornekler/program.flow
```

`include` yalnızca dosyanın en üst düzeyinde, bildirimlerin arasında geçebilir;
ayrıştırıcı bunu AST'ye koymaz, `Parser::icerilenler()` ile ayrı toplar.
Dosya sistemine `dil::dosyadan_program` dokunur: yol önce **içeren dosyanın
dizinine**, bulunamazsa **çalışma dizinine** göre çözülür. Aynı dosya
kanonikleştirilmiş yoluyla bir kez dahil edilir, bu yüzden karşılıklı
`include`'lar sonsuz döngüye girmez. Dahil edilen dosyanın bildirimleri
içerenin bildirimlerinden **önce** yerleşir; komut satırındaki dosyalar da
verildikleri sırada birleşir.

Birleşme yalnızca bildirim düzeyindedir: ortak bir ad alanı vardır, aynı adı iki
kez tanımlamak anlamsal çözümlemede hatadır ve `entry` yine tek olmalıdır.

```rust
let (montaj, ist) = yigin31::dil::derle_dosyalari(&yollar, true)?;
```

`ornekler/demo_stdlib.flow` kütüphaneyi `include` ile çeker ve şu çıktıyı verir:

```
CEKY
7F00ABCD
0
123456
-9876
```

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

> **Not:** Aşağıdaki düz biçim artık yalnızca `ornekler/yukleyici_os.ceky`
> (montaj diliyle yazılmış pedagojik yükleyici) için duruyor. `disk-olustur`,
> `masa.flow` ve `sh.flow` **CekyFS** kullanıyor — bkz. bir sonraki bölüm.
> CekyFS'in hibrit sektör 0'ı bu kaydı koruduğu için ikisi aynı diskte yan
> yana yaşayabilir.

Sektör 64 sözcüktür. İmaj dosyası ham sektör dizisidir; her sözcük 4 baytlık
küçük sonlu `u32` olarak saklanır. Sektör 0 kök dizindir ve 16 sözcüklük
girdilerle 4 program taşır:

| Ofset | Alan |
| --- | --- |
| `+0..+3` | Program adı — sözcük başına 4 adet 7-bit ASCII, toplam 16 karakter |
| `+4` | Kod görüntüsünün başlangıç sektörü (LBA) |
| `+5` | Kod sektör sayısı |
| `+6` | Giriş noktasının yükleme tabanına göre ofseti |
| `+7` | Bayraklar (alt 8 bit) \| yükleme ofseti (bit 8 ve üstü) |
| `+8` | Veri görüntüsünün yükleneceği `@data` adresi (yoksa 0) |
| `+9` | Veri görüntüsünün başlangıç sektörü |
| `+10` | Veri sektör sayısı; 0 ise veri taşınmıyordur |
| `+11..+15` | Rezerve |

Bayraklar: bit 0 `OTOMATIK_BOOT` (sistem açılışta bu kaydı yükler), bit 1
`SISTEM_KORUMALI` (tanımlı; dizin girdisi silen bir komut henüz yok).
Bayraklar **alt** bitlerdedir çünkü maske ROM'u önyükleme bitini
`@data[0x1007] & 0x01` diye sınar; yükleme ofseti 22 bitliktir ve 8 bit
kaydırılınca aynı sözcüğe sığar.

Veri görüntüsü **yalnızca önyükleme kaydı** için taşınır. Kabuğun altında
koşan bir programın verisi yüklenseydi ana bilgisayarın arena ve çerçeve
işaretçilerini ezerdi; önyükleme kaydının ise devralacağı kimse yoktur.

Aktarımlar eşzamanlı tamamlanır, bu yüzden `DISK_DURUM` yalnızca `BOSTA` veya
`HATA` görünür; yoklama döngüleri yine de doğru çalışır.

## Özerk açılış: maske ROM (IPL)

`RESET` anında `SK` doğrudan donanımsal maske ROM'una konur
([`Cpu::onyukle`]). ROM diski okur, önyükleme kaydını doğrular ve işletim
sistemini kendisi getirir; ana bilgisayarın belleğe hiçbir müdahalesi yoktur.

```text
[ RESET ] SK = 0x4000FF80
    ├─ DISK_KAPASITE == 0 ?            → ONYUKLEME_HATASI 1 → CpuTrap::NoBootDevice
    ├─ sektör 0 → @data[0x1000]        (DMA)
    ├─ @data[0x1007] & 1 == 0 ?        → ONYUKLEME_HATASI 2 → CpuTrap::NonBootableDisk
    ├─ KOD_YAZMA_IZNI <~ 1
    ├─ kod sektörleri → 0x4000_0000    (DMA döngüsü)
    ├─ KOD_YAZMA_IZNI <~ 0
    ├─ veri sektörleri → @data[+8]     (izin gerekmez)
    └─ ATLA 0                          (pencere boş devredilir)
```

### ROM neden kod bölgesinin tepesinde?

Şartname ROM'u `0x7FFF_0000`'a koyuyordu; bu komut kümesiyle mümkün değil.
`ATLA`, `CAGIR` ve koşullu dallanmalar hedefi **22 bitlik mutlak kod ofseti**
olarak taşır, dolayısıyla `0x3FFF_0000` ofsetindeki bir yordam kendi içinde ne
döngü kurabilir ne de bir koşulu sınayabilirdi — IPL'in ikisine de ihtiyacı
var. ROM bu yüzden kod bölgesinin **son 128 sözcüğüne** (`0x4000_FF80`)
yerleştirildi; karşılığında sıradan programlar kod bölgesinin son 128
sözcüğünü kullanamaz (en büyük örnek 6696 sözcüktür).

Şartnamenin güvenlik gerekçesi korunuyor, hatta güçleniyor: ROM aralığı
donanımda **yazılamaz**. `KOD_YAZMA_IZNI` açıkken bile, DMA ile bile, ana
bilgisayarın yükleyicisiyle bile oraya yazılamaz — yükleyicinin kendi kodunu
ezmesi hiçbir koşulda mümkün değildir.

### Veri görüntüsü de diskten gelir

Şartnamenin akışı yalnızca kodu yüklüyordu. Ölçüm bunun yetmediğini gösterdi:
kod bölgesi dolu olsa bile `__arena_ptr` ve `__cerceve_ptr` sıfır kalıyor,
masaüstü ilk `alloc`'ta çalışma alanını adres 0'a açıyor ve makine 200 milyon
komut boyunca hiç sonlanmadan dönüyordu. Ana bilgisayar aracılı yüklemede bu
sözcükleri `ikiliyi_yukle` koyuyordu; özerk açılışta koyacak kimse yok, o
yüzden kayıt `+8..+10` alanlarını kazandı ve ROM ikinci bir DMA döngüsü
işletiyor. Veri bölgesi kod bölgesi olmadığı için bu döngü `KOD_YAZMA_IZNI`
istemez.

### Pencere boş devredilir

ROM, `ATLA 0`'dan önce donanım penceresini tamamen boşaltır. Bırakılan her
yuva işletim sisteminin yuvasından çalınırdı ve masaüstünün `kos` komutu
tabanda 4 yuvadan azını bırakma sözü veriyor (bkz. taban pencere invaryantı).
`onyukleme_testleri::rom_pencereyi_bos_devreder` devretme anındaki derinliği
doğrudan donanımdan okur.

### Uçtan uca

```
$ ceky baslat sistem.img
disk bagli: sistem.img (114 sektor)
RESET: SK = 0x4000FF80 (maske ROM)
Bitis: DUR (30000037 komut yurutuldu)
```

`onyukleme_testleri::ozerk_masaustu_kendini_diskten_acar` bundan fazlasını
sınar: özerk açılan makinenin çerçeve tamponu, aynı ikiliyi ana bilgisayar
yükleyerek koşturan makineninkiyle **sözcük sözcük aynıdır**.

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

## Etkileşimli kabuk (`ornekler/sh.flow`)

Diski tarayan, program yükleyen ve komut satırı işleten kabuk `.flow` ile
yazılmıştır; standart kütüphaneyi `include` ile çeker.

```bash
ceky derle-flow ornekler/sh.flow -o sh.bin
ceky derle-flow ornekler/demo_stdlib.flow --kod-adres 0x2000 -o DEMO.bin
ceky derle-flow ornekler/selam.flow --kod-adres 0x2000 --altprogram -o SELAM.bin
ceky disk-olustur --cikis disk.img --veriyi-atla DEMO.bin SELAM.bin
ceky kos sh.bin --disk disk.img
```

```
CEKY-OS hazir.
ceky-os> ls
[PROGRAMLAR]
  1. DEMO     (7 sektor)
  2. SELAM    (7 sektor)
ceky-os> kos SELAM
[SELAM: .flow ile calisiyorum]
ceky-os> bellek
[BELLEK]
  arena     : 0x000040CC
  kullanilan: 204
  bos       : 44852
  yigin dok : 0x0000F000
ceky-os> cikis
```

| Komut | İş |
| --- | --- |
| `yardim` | Komut listesini basar |
| `ls` / `liste` | Sektör 0'ı DMA ile okur, program adlarını ve sektör sayılarını listeler |
| `kos <ad>` | Programı dizinde arar, kod bölgesine yükler ve alt yordam olarak çağırır |
| `bellek` | Arena işaretçisini, kullanılan/boş sözcük sayısını ve dökülme tabanını gösterir |
| `cikis` | `CIKIS` yazmacına 0 yazarak sistemi kapatır |

Satır `read_line` ile okunur, `sozcuk_al` komutu ve argümanı ayırır, komut adı
`str_pack_eq` ile sabitlerle karşılaştırılır. Boş satırlar sessizce yok
sayılır; tanınmayan komut `bilinmeyen komut: <ad>` ile bildirilir.

**Tek çalışma alanı.** Donanım penceresi 8 yuvadır ve `alloc` serbest
bırakmayan bir bump ayırıcıdır. Kabuk bu yüzden tamponlarını ayrı yereller
yerine tek bir 204 sözcüklük alanın sabit ofsetleri olarak tutar; `main` üç
yerelden fazlasını canlı tutmaz ve komutlar arasında yeniden tahsis olmaz.

| Ofset | Tampon |
| --- | --- |
| `+0` | Kök dizin (64 sözcük) |
| `+64` | Okunan komut satırı (80) |
| `+144` | Ayrıştırılmış komut (16) |
| `+160` | Ayrıştırılmış argüman (24) |
| `+184` | Ad çözme tamponu (20) |

**Ad düzeni.** Disk dizinindeki adlar `cevre::ad_paketle` düzenindedir: sözcük
başına 4 glif, **ilk glif en yüksek bitlerde**. `pack` sabitleri ise stdlib
düzenindedir (ilk glif en düşük bitlerde). Kabuk bu yüzden iki ayrı yordam
taşır: dizin adlarını `ad_coz` açar, komut adlarını `pack4_eq` karşılaştırır
(bkz. karar 56).

### `kod_cagir` ve yükleme protokolü

`kos`, dizinden `+4..+7` alanlarını okur, `KOD_YAZMA_IZNI`'ni açıp sektörleri
`KOD_BITI | (yukleme + i*64)` adresine DMA ile aktarır, izni kapatır ve
`kod_cagir(yukleme + giris)` ile programa dallanır.

`.flow` dilinde çalışma zamanında hesaplanan bir adrese dallanma yoktu:
`ATLA`/`CAGIR` hedefi komuta gömülü sabittir ve komut kümesinde yazmaç dolaylı
dal bulunmaz. Kod üreteci bu tek eksiği **gömülü bir akışla** kapatır:

```
kod_cagir(cell adres)
```

Kaynakta tanımlanmaz, imzası çözümleyicide kayıtlıdır ve aynı adı tanımlamak
`Duplicate flow definition` hatası verir. Üretilen kodun sonunda tek bir
trambolin durur:

```
__kod_cagir_trambolin:
    CAGIR 0          ; hedef alani calisma aninda yamalanir
    DON
```

Çağrı yerinde `KOD_YAZMA_IZNI` açılır, `CAGIR 0` sözcüğü hedefin kod ofsetiyle
VEYA'lanıp yerine yazılır, izin kapatılır ve trambolin çağrılır. Ofset,
adresin 9 sola sonra 9 sağa kaydırılmasıyla süzülür: sözcük 31 bit olduğu için
bu, kod bitini ve üstteki her şeyi düşürüp tam olarak `adres & 0x3FFFFF`
verir — `CAGIR`'ın hedef alanı da 22 bittir. Trambolin yalnızca `kod_cagir`
kullanıldığında üretilir.

### Yerleşim ve dönüş sözleşmesi

Üretilen kod **konum bağımlıdır**: dallanma hedefleri mutlak kod ofsetidir, bu
yüzden bir program ancak derlendiği tabana yüklenebilir. Kabuk yaklaşık 2070
sözcük tuttuğundan diskteki programlar `--kod-adres 0x2000` ile derlenir;
`kos`, yükleme ofseti `0x1000`'in altında olan girdiyi
`[YUKLEME OFSETI KABUGA CAKISIR]` diyerek reddeder, yoksa kabuk kendi kodunu
DMA ile ezerdi.

Program `DON` ile biterse denetim kabuğa döner ve istem yeniden basılır;
`DUR` veya `CIKIS` ile biterse makine orada durur. `.flow` `entry`'si
varsayılan olarak `DUR` ile biter (karar 48); `--altprogram` bunu `DON`'a
çevirir, böylece kabuk altprogramları da saf `.flow` ile yazılabilir
(`ornekler/selam.flow`).

**Altprogram kipi.** `UretimAyarlari::altprogram` açıkken `entry` gövdesinin
düştüğü yerde kod üreteci önce canlı yerelleri `AT` ile atar, sonra `DON` eder;
`entry` içindeki `yield ()` de `DUR` yerine `DON` üretir. Temizlik zorunludur:
çağıranın yerelleri pencerede altprogramın yerellerinin altında durur, geride
bırakılan her yuva onları kaydırır. Aynı nedenle altprogram kipinde `entry`
değer döndüremez (`Subprogram entry cannot yield ...`) — bağımsız kipte
`yield (x)` hâlâ programı `DUR` ile bitirir.

```
$ ceky derle-flow --kod-adres 0x2000 --altprogram ornekler/selam.flow --asm
...
    CAGIR akis_print_pack
    DON                       <-- --altprogram olmadan burada DUR olurdu
akis_put_glyph:
```

Disk imajı yalnızca kod taşır. `.flow` kod üreteci her programa bir arena
işaretçisi sözcüğü yaydığından `disk-olustur --veriyi-atla` gerekir: diskten
yüklenen program kabuğun altında çalışır ve o sözcüğü kabuktan devralır — onu
yeniden yüklemek kabuğun arenasını sıfırlardı (karar 63).

### Uçtan uca doğrulama

Şartnamedeki senaryo (`src/kabuk_testleri.rs`, `sartname_senaryosu_...`):

```
$ printf 'ls\nkos DEMO\ncikis\n' | ceky kos sh.bin --disk disk.img
CEKY-OS hazir.
ceky-os> ls
[PROGRAMLAR]
  1. DEMO     (7 sektor)
  2. SELAM    (1 sektor)
ceky-os> kos DEMO
CEKY
7F00ABCD
0
123456
-9876
Bitis: CIKIS kodu 0
```

DEMO (`demo_stdlib.flow`) kendi `CIKIS` yazmacını yazdığı için makineyi o
durdurur; kabuk 0 koduyla sonlanır ama son `cikis` satırı okunmadan kalır.
Kabuğun kendi `cikis` komutuyla kapandığı tam tur için dönen bir altprogram
gerekir:

```
$ printf 'kos SELAM\nls\ncikis\n' | ceky kos sh.bin --disk disk.img
...
ceky-os> kos SELAM
[SELAM: .flow ile calisiyorum]
ceky-os> ls
[PROGRAMLAR]
...
ceky-os> cikis
Bitis: CIKIS kodu 0
```

## Hız kıyaslama paketi (`ornekler/bench.flow`)

Donanım telemetrisini okuyan, taban tabana zıt iki iş yükünü koşturan saf
`.flow` paketi. Hem bağımsız hem de kabuk altında çalışır.

```bash
ceky derle-flow ornekler/bench.flow -o bench.bin
ceky kos bench.bin --adim 20000000

ceky derle-flow --kod-adres 0x2000 --altprogram ornekler/bench.flow -o BENCH.bin
ceky disk-olustur --veriyi-atla --cikis disk.img BENCH.bin
```

```
========================================
   CEKY 31-BIT BENCHMARK SUITE
========================================
[1/2] Spill-Heavy: fib(18)
  Sonuc    : 2584
  Komut    : 133775
  Dokulme  : 37485
  Dolma    : 37485
  Spill/Op : % 28.0

[2/2] In-Window: collatz(1..500)
  En Uzun  : 143 adim
  Komut    : 1008188
  Dokulme  : 0
  Dolma    : 0
  Spill/Op : % 0.0
========================================
BENCHMARK TAMAMLANDI (CIKIS: 0)
```

| İş yükü | Karakteristik |
| --- | --- |
| **Spill-Heavy** — özyinelemeli `fib(18)` | Her katman çağıranın yerellerini pencerede aşağı iter; 8 yuva sürekli aşılır. Komut başına ~%28 dökülme. |
| **In-Window** — `collatz(1..500)` | Yalnızca döngüsel ALU işi; kendi çerçevesi 5 yuvada, tepe derinlik 7'de kalır. Sıfır dökülme. |

`Dokulme == Dolma` eşitliği iş yükü bittiğinde yığın girdiği derinliğe döndüğü
için beklenir; testler bunu doğruluyor. `Spill/Op`, `binde()` ile bindelik
hesaplanıp bir ondalık haneyle basılır — çarpım 31 bite sığmazsa pay ve payda
birlikte ölçeklenir.

Program `CIKIS` yazmacına **yazmaz**: yazsaydı altprogram kipinde makineyi
durdurup kabuğa dönemezdi. Bağımsız kipte gövde düşünce `DUR` çalışır ve
emülatör zaten 0 ile sonlanır.

### Pencere küresel bir kaynaktır

Bir iş yükünün dökülüp dökülmediği, kendi derinliği kadar **çağıranın**
derinliğine de bağlıdır. Aynı `BENCH.bin` kabuk altında koşturulduğunda 2.
test de dökülür:

```
ceky-os> kos BENCH
...
[2/2] In-Window: collatz(1..500)
  Dokulme  : 325348
```

Kabuğun kendi çerçevesi altta 4 yuva tuttuğu için, iş yükünün 7 yuvalık çağrı
zinciri pencereyi taşırır (4 + 7 = 11 > 8). Ölçüm
hatası değil, mimarinin kendisidir; `bench_kabuk_altinda_in_window_is_yuku_de_dokulur`
testi bunu bilerek kilitler.

Aynı duyarlılık kaynak düzeyinde de görüldü: `collatz_en_uzun` üst sınırı
parametre olarak alırken yerel sayısı 6, tepe derinlik tam 8'di (yani sınırın
üstünde pay yoktu) ve yalın bir çağıranın altında bile **113188** dökülme
ölçüldü. Sınır sabite çevrilip yerel sayısı 5'e inince aynı ölçüm sıfıra
düştü — tek bir yuvalık pay, iki uç arasındaki fark.

## Taban pencere bütçesi

Donanım penceresi 8 yuvadır ve **küresel** bir kaynaktır: bir altprogram
çağrıldığında çağıranın yerelleri pencerenin altında durmaya devam eder.
`--taban-pencere <n>` derleyiciye kaç yuvanın çağırana ait olduğunu söyler:

```
kullanilabilir = 8 - taban_pencere
```

`n` 0..7 aralığındadır; dışına çıkarsa derleme başlamadan reddedilir:

```
$ ceky derle-flow --taban-pencere 8 ornekler/selam.flow
ceky: Taban pencere degeri 0 ile 7 arasinda olmalidir (verilen: 8)
```

`n = 0` (varsayılan) "tüm pencere benim" demektir. `n > 0` ise sıfır-dökülme
sözü ister. Bütçeye sığmayan akışlar önce **otomatik çerçeve tahliyesine**
sokulur (aşağıya bakın); tahliye de yetmiyorsa derleme hata verir:

```
$ ceky derle-flow --taban-pencere 5 ornekler/collatz_opt.flow
ceky: collatz_opt.flow: giris 'main': Function 'main' exceeds window budget:
      requires 4 slots, but base window leaves only 3 (8 - 5)
```

### Bütçe çağrı zinciri üzerinden hesaplanır

Yalnızca akışın kendi yerellerine bakmak yanıltıcıdır. `F` bir `G` çağırdığında
`F`'in çağrı anındaki çerçevesi pencerede kalır, dolayısıyla o noktadaki gerçek
derinlik `çağrı_öncesi_derinlik + toplam(G)`'dir. Kod üreteci her akış için
zirvesini ve çağrı yerlerini kaydeder, sonra çağrı grafiğini çözer:

```
toplam(F) = max( zirve(F), her çağrı için: çağrı_öncesi_derinlik + toplam(G) )
```

`--istatistik` bu sayıyı yazar:

```
Pencere: cagri zinciri 4 yuva + taban 4 = 8 / 8
Pencere: cagri zinciri 11 yuva + taban 0 = 11 / 8  (dokulme olur)
```

Grafikte döngü varsa (özyineleme) derinlik çalışma zamanında belirlenir; geri
kenar sıfır katkıyla kesilir, sonuç alt sınır olarak işaretlenir ve
`taban_pencere > 0` iken özyineleme reddedilir:

```
Function 'fib' is recursive; window budget cannot be guaranteed under a base window of 2
```

Ölçülen çağrı zinciri derinlikleri (taban 0):

| Program | Zincir |
| --- | --- |
| `tam_akis.flow` | 5 |
| `divmod.flow` | 6 |
| `collatz_opt.flow` | 4 |
| `demo_stdlib.flow` / `selam.flow` | 11 |
| `sh.flow` | 17 |
| `bench.flow` | 18 (özyineleme: alt sınır) |

Stdlib'in `print_int` gibi yordamları tek başına 11 yuvalık zincir kurar; bu
yüzden dar bir bütçede standart kütüphane kullanılamaz.

### Kabuğun taban penceresi ölçüldü: 4

Şartname tabanı "4-5 yuva" varsayıyordu. Ölçüm önce **7** verdi: kabuğun
`main`'i `ws`, `uzunluk`, `tanindi`; `komut_kos`'u `ws`, `t`, `yukleme`, `i`
tutuyordu. Bu, altprograma **tek** yuva bırakır — tek yerelli bir program bile
dökülür.

İki küçük değişiklik tabanı 4'e indirdi:

* `read_line`'ın dönüşü bağlanmıyor; boş satır tamponun ilk glifinden anlaşılıyor
  (`uzunluk` düştü).
* DMA döngüsü `sektorleri_yukle` akışına taşındı ve yükleme ofseti dizinden
  yeniden okunuyor (`i` ve `yukleme` düştü).

Ölçüm, `L` yerelli bir sonda altprogramla yapıldı; dökülmenin `L = 4`'te
başlaması tabanın 4 olduğunu gösterir.

### Sıfır dökülme: `ornekler/collatz_opt.flow`

`bench.flow`'daki Collatz iş yükünün çağrı zinciri 7 yuvadır; kabuğun 4 yuvalık
tabanıyla 11 eder ve kabuk altında **325 348** sözcük döker. `collatz_opt.flow`
aynı algoritmayı çalıştırır ama bütün durumu `@data` arenasındaki bir çerçeve
dizisinde tutar:

```bash
ceky derle-flow --kod-adres 0x2000 --altprogram --taban-pencere 4 \
    ornekler/collatz_opt.flow -o COLLATZ.bin
ceky disk-olustur --veriyi-atla --cikis disk.img COLLATZ.bin
ceky kos sh.bin --disk disk.img
```

```
ceky-os> kos COLLATZ
.
ceky-os> cikis
```

`collatz_opt_kabuk_altinda_hic_dokulmez` testi çerçeveyi `@data`'dan okur:
`SAYAC_DOKULME = 0`, `SAYAC_DOLMA = 0`, en uzun zincir 143.

Dört yuva çok dardır ve program bunu her satırında gösterir:

* Standart kütüphane dahil edilemez (zinciri 11 yuva).
* İş yükü ayrı bir akışa bile konulamaz: çerçeve işaretçisini argüman olarak
  geçirmek bir yuva, akışın kendi geçicileri üç yuva eder; toplam beş olur.
  Bu yüzden döngü doğrudan `entry` gövdesindedir.
* Sonuçlar basılmaz, çerçevede bırakılır: bir sayıyı onluk basmak tek başına
  dört yuvadan fazlasını ister.

## Otomatik çerçeve tahliyesi

Pencere yuvaları tükendiğinde derleyici pes etmez: değişkenleri `@data`
diyarındaki bir **etkinleştirme çerçevesine** taşır. Donanımsal dökülmenin
yerini deterministik, derleme zamanında planlanmış bir yerleşim alır.

### Çerçeve işaretçisi ve protokol

| Adres | İçerik |
| --- | --- |
| `0x0204` | `__cerceve_ptr` — tahsis tepesi, başlangıç `0x3000` |
| `0x3000`..`0x4000` | Çerçeve yığını (arenanın altında) |
| `0x4000`.. | `alloc` arenası |

`__cerceve_ptr` kullanılmasa bile **daima** üretilir: diskten yüklenen bir
program yalnız kodunu taşır ve işaretçiyi kendisini çalıştıran imajdan
devralır — arena işaretçisiyle aynı gerekçe (karar 63).

Çerçeve açan bir akış prolog ve epilog üretir; açmayan akış hiçbir ek komut
taşımaz.

```
    ; prolog: 5 sozcukluk cerceve ayir
    YUKLE __cerceve_ptr        ; Y0 = &FP
    AL [Y0 +0] -> PUSH         ; Y0 = bu cercevenin tabani, Y1 = &FP
    YAZ Y0 -> [Y0 +0]          ; eski isaretci cercevenin tabanina yedeklenir
    TOPLA_S Y0, +5             ; tahsis tepesini ilerlet
    YAZ Y0 -> [Y1 +0]
    AT
    AT
```

```
    ; epilog: cerceveyi birak
    YUKLE __cerceve_ptr
    AL [Y0 +0] -> PUSH         ; Y0 = tahsis tepesi
    AL [Y0 -5] -> Y0           ; tabandaki eski isaretci
    YAZ Y0 -> [Y1 +0]          ; O(1) geri sarma
    AT
    AT
```

Değişkenler tahsis tepesine göre **negatif** ofsetle adreslenir (`ofset -
boyut`), çünkü işaretçi gövde boyunca tepeyi gösterir. Erişim şablonları:

```
    ; okuma: x
    YUKLE __cerceve_ptr
    AL [Y0 +0] -> Y0
    AL [Y0 -4] -> Y0

    ; yazma: deger Y0'da
    YUKLE __cerceve_ptr
    AL [Y0 +0] -> Y0
    YAZ Y1 -> [Y0 -4]
    AT
    AT
```

Yazma yığın derinliğini **artırmaz**: değer çerçeveye gider ve yuva hemen
serbest kalır.

### Yerleşim kararı

Bir akış şu iki durumdan birinde çerçeve açar:

1. Kendi değişkenleri pencereye sığmıyor: `parametre + yerel + 2 > bütçe`
   (2 yuva iki terimli ALU işlemlerine ayrılmıştır).
2. Akış başka bir akış çağırıyor **ve** bir taban pencere bildirilmiş.

İkinci kural şart: pencerede kalan her değişken çağrılanın çerçevesinin
altında canlı kalır, dolayısıyla tek başına sığan akışlar bile zinciri
büyütür. Ölçüldü — karma yerleşimle (parametreler pencerede, taşan yereller
çerçevede) `print_hex` taban 4'te 5 yuva istiyordu; çağrı yapan akışların
**bütün** değişkenleri (parametreler dâhil) taşınınca zincir 4'te sabitlendi.
Parametreler prologdan hemen sonra pencereden çerçeveye kopyalanır.

Yaprak akışlar (çağrı yapmayan, sığan) pencerede kalır: `put_glyph` ve
`hex_hane` hâlâ tek komutluk `KOP` ile çalışır.

### Büyük kanıt: stdlib dar pencerede sıfır dökülme

```bash
ceky derle-flow --kod-adres 0x2000 --altprogram --taban-pencere 4 \
    kutuphane/stdlib.flow ornekler/demo_stdlib.flow --istatistik -o DEMO.bin
```

```
Pencere: 'print_pack' butce 4 yuva | 4 degisken bellege tahliye edildi
Pencere: 'pack_null_var' butce 4 yuva | 3 degisken bellege tahliye edildi
Pencere: 'print_str' butce 4 yuva | 4 degisken bellege tahliye edildi
Pencere: 'print_hex' butce 4 yuva | 2 degisken bellege tahliye edildi
Pencere: 'print_int' butce 4 yuva | 4 degisken bellege tahliye edildi
Pencere: 'read_line' butce 4 yuva | 4 degisken bellege tahliye edildi
Pencere: cagri zinciri 4 yuva + taban 4 = 8 / 8
Pencere: sifir dokulme garantisi
```

Kabuk altında koşturulduğunda çıktı aynıdır ve `SAYAC_DOKULME` **sıfır**dır.
`stdlib_kabuk_altinda_cerceveyle_hic_dokulmez` testi ölçümü altprogramın kod
alanına girdiği anda sıfırlayarak yapar; `stdlib_cercevesiz_ayni_kabuk_altinda_dokulur`
aynı programın taban bildirilmeden derlenmiş hâlinin döküldüğünü kilitler.

Bu, önceki turdaki `collatz_opt.flow`'un elle yaptığı işin derleyiciye
taşınmış hâlidir: orada değişkenler kaynakta `@data` dizisine elle
konulmuştu, burada aynı yerleşimi kod üreteci planlıyor.

### Sınırlar

* Çerçeve erişimi üç komuttur (`YUKLE`/`AL`/`AL`), pencere erişimi bir
  (`KOP`). Tahliye hızdan ödün verir; bu yüzden yalnızca gerektiğinde açılır.
* Çağrı argümanları pencereden geçmek zorundadır: iki argümanlı bir çağrı en
  az iki yuva ister. Bütçe 3'ün altına indiğinde tahliye de kurtaramaz ve
  derleme hata verir.
* Özyineleme, taban bildirildiğinde hâlâ reddedilir (karar 80); taban 0'da
  tahliyeli özyineleme çalışır ve her etkinleştirme kendi çerçevesini alır.

## Sanal grafik donanımı (VPU)

Bayt dizilimi ve 24/32-bit hizalama olmadan, mimarinin kendi sözcüğüne sadık
bir görüntü birimi.

### 31-bit piksel (10-10-10-Z)

```text
 30   29         20 19         10 9           0
+---+--------------+--------------+--------------+
| Z |   Mavi (B)   |   Yesil (G)  |  Kirmizi (R) |
+---+--------------+--------------+--------------+
```

Her bileşen 10 bittir (0..1023); bit 30 katman maskesidir. Ana makineye
basılırken bileşenler iki bit sağa kayar ve `0x00RRGGBB` olur — katman biti
düşer, çünkü ana makine biçiminde karşılığı yoktur.

`kutuphane/grafik.flow`'un `renk_rgb`'si ile `cevre::vpu::renk_kur` aynı
sözcüğü üretir; `renk_rgb_sartnamedeki_bit_duzenini_uretir` testi iki
uygulamayı birbirine karşı doğrular.

### Çift tampon

Çözünürlük sabit `320 x 240 = 76 800` sözcüktür.

| Tampon | Aralık |
| --- | --- |
| Ön (VPU tarar) | `0x0001_0000`..`0x0002_2BFF` |
| Arka (program çizer) | `0x0002_2C00`..`0x0003_57FF` |

Takas `O(1)`'dir: yalnızca `VPU_FB_TABAN` değişir. `VPU_KONTROL` bit 2 bir
strobe'dur — takası **isteğe** kaydeder, istek bir sonraki V-Blank'te işlenir.
Böylece ekran ortasında tampon değişmez (tearing olmaz).

Çerçeve tamponları veri bölgesinin `0x10000` üstünde durduğu için varsayılan
veri bölgesi `1 << 18` sözcüğe çıkarıldı (karar 94).

### V-Blank ve IRQ2

V-Blank duvar saatiyle değil **komut sayısıyla** ölçülür (`VSYNC_PERIYODU`,
20 000 komut). Öykünücünün geri kalanı zaten böyle çalışır ve kare sınırları
testlerde yinelenebilir olur. Gerçek 60 Hz temposu pencerenin işidir.

`VPU_KONTROL` bit 1 açıkken her V-Blank IRQ2 fırlatır; IRQ hattı `n`,
`VEKTOR_IRQ0 + n` vektörünü kullandığı için IRQ2 vektör 18'e (`0x12`) dallanır.

### Hücre doldurucu (blitter)

Bu mimaride bir piksel yazmak **~24 komuttur** (adres hesabı + `YAZ` + döngü),
dolayısıyla `320 x 240` ekranı elle boyamak ~1,8 milyon komut eder. `BLIT_*`
üçlüsü aynı işi tek dilim yazımıyla bitirir:

```
@io[0xFE36] <~ renk      -- BLIT_RENK
@io[0xFE37] <~ tampon    -- BLIT_HEDEF
@io[0xFE38] <~ 76800     -- BLIT_UZUNLUK: yazildigi an dolgu biter
```

Dolgu işlemcinin isteğiyle başladığı için hataları da işlemciye aittir: veri
bölgesinin dışına taşan bir hedef `OutOfRange`, kod bölgesine bakan bir hedef
`WriteToCode` tuzağı üretir. Dolgu W^X kuralını delemez.

### Sürücü ve gösterim

`kutuphane/grafik.flow` renk kurma, tampon seçimi, donanımsal temizleme,
kırpmalı piksel ve dikdörtgen çizimini sağlar. Sıcak döngü (`yatay_cizgi`)
bilerek dört parametre ve tek yerel tutar: beş değişken + iki yuvalık ifade
payı tam sekize sığar, dolayısıyla akış pencerede kalır ve her piksel tek
`KOP` ile adreslenir. Bir değişken daha eklemek onu çerçeve tahliyesine sokar
ve piksel başına üç bellek erişimi daha getirir (karar 97).

```bash
ceky derle-flow kutuphane/grafik.flow ornekler/demo_grafik.flow -o demo.bin
ceky kos demo.bin --adim 30000000                       # penceresiz
cargo run --release --features grafik -- \
    kos --grafik demo.bin --adim 30000000               # 320x240 pencere
```

`ornekler/demo_grafik.flow` 120 kare boyunca lacivert arka plan üzerinde
turuncu bir kutuyu sağa-sola gezdirir. Penceresiz koşu 12 milyon komutta
sonlanır; `demo_grafik_kareleri_cizip_sonlanir` testi son karede tam olarak
`60 x 60 = 3600` turuncu piksel bulunduğunu ve karede başka renk olmadığını
doğrular.

### Çekirdek bağımsızlığı

`minifb` yalnızca `grafik` özelliğinin arkasındadır ve **`src/grafik.rs`**
içinde kalır; `src/cevre/vpu.rs` hiçbir pencereleme bağımlılığı taşımaz.
`cargo build --no-default-features --lib` VPU'nun tamamını derler ve
`cargo test --no-default-features` 497 birim testini geçirir — grafik boru hattının
piksel doğruluğu pencere olmadan sınanır.

## CekyFS — zincirli tahsisli dosya sistemi

Düz ve ardışık disk modelinin yerini alır: dosyalar **parçalanabilir**,
dizinler **iç içe** geçebilir. Bayt kavramı yoktur; sektör 64 sözcüktür ve
tahsis tablosu doğrudan sektör numarası (LBA) taşıyan bir sözcük dizisidir.

### Hibrit sektör 0

En büyük kısıt maske ROM'un donanım oluşudur: `@data[0x1004..0x100A]`
okumaları silikondadır, değiştirilemez. Sektör 0'ın ilk 16 sözcüğü bu yüzden
**olduğu gibi** korunur; CekyFS başlığı `+16`'dan başlar.

| Ofset | Alan |
| --- | --- |
| `+0..+15` | Eski önyükleme kaydı — **ROM buraya bakar, dokunulmaz** |
| `+16` | `CEKYFS_SIHIRBAZ` = `0x1C31F5` |
| `+17` | Disk sektör sayısı |
| `+18` | `FAT_BASLANGIC` |
| `+19` | `FAT_SEKTOR_ADEDI` |
| `+20` | `KOK_DIZIN_SEKTOR` |
| `+21..+63` | Rezerve |

Önyükleme programı **hem** eski kayıtta (ardışık uzam olarak) **hem de** kök
dizinde normal bir dosya olarak görünür. Çelişki yok: ardışık yerleşen bir
dosyanın C-FAT zinciri de ardışıktır. Ayırıcı parçalanmayı zorlarken bile
önyükleme uzamını ardışık ayırır — ROM zincir takip edemez, `lba + i` diye
okur.

### C-FAT

Her sektör için bir sözcük. `0` boş, `0x7FFF_FFFF` zincir sonu,
`0x7FFF_FFFE` ayrılmış (süperblok ve C-FAT'ın kendisi), başka her değer
zincirdeki bir sonraki LBA. 512 sektörlük bir disk 512 sözcüklük — yani
8 sektörlük — bir tablo ister.

### Dizin kaydı (8 sözcük, sektöre 8 tane)

| Ofset | Alan |
| --- | --- |
| `+0..+3` | `AD_PACK` — 16 karaktere kadar, ilk glif en yüksek bitlerde |
| `+4` | `ILK_SEKTOR` — C-FAT zincirinin başı |
| `+5` | `BOYUT_SOZCUK` — son sektördeki dolgu sayılmaz |
| `+6` | Bayraklar (alt 8 bit) \| yükleme ofseti (bit 8+) |
| `+7` | Giriş noktası ofseti |

Bayraklar: bit 0 dizin, bit 1 salt okunur, bit 2 gizli. Alt dizinler mimari
olarak **sadece bir bayrak taşıyan normal dosyalardır**; kök dizin de bir
dosyadır, dolayısıyla zincir uzadıkça kayıt sayısı da uzar — eski düz dizinin
"dört program" sınırı kalktı.

### Sürücü: `kutuphane/cekyfs.flow`

```
fs_baglan          süperbloğu okur, sihirbaz imzasını doğrular
fs_dizin_ara       dizin zincirini gezip adı arar (O(1) sözcük karşılaştırması)
fs_fat_sonraki     C-FAT'ın bir sonrakini verir; FAT sektörünü önbelleğe alır
fs_zincir_yukle    zinciri takip ederek dosyayı hedefe DMA ile döker
```

Sürücü **tek** bir 64 sözcüklük tampon kullanır: dizin taraması bittikten
sonra aynı tampon C-FAT önbelleği olur. Önbellek bu yüzden kırılgandır —
tamponun üzerine yazan her yol `onbellek[0]`'ı sıfırlamak zorundadır. Bu
tam olarak bir kez unutuldu ve kabuğun `ls` komutu sonsuz döngüye girdi.

### Uçtan uca

```bash
ceky disk-olustur --boot masa.bin --ekle COLLATZ.bin \
    --dizin ARACLAR --ekle SELAM.bin --cikis sistem.img --delik 2
```

```
CekyFS imaji: sistem.img (512 sektor, 131072 bayt)
  onyukleme : MASA @ sektor 26 (167 sektor, ardisik)
  kok dizin : sektor 198
  /ARACLAR/
  /ARACLAR/SELAM               445 sozcuk  7 sektor  (parcali)
  /COLLATZ             242 sozcuk  4 sektor  (parcali)
  /MASA              10674 sozcuk  167 sektor
```

`--delik n` parçalanma benzetimidir: ayırıcı her *n*. sektörü atlar ve
dosyalar zorunlu olarak parçalanır. Testler bu kipte koşar — sürücü zinciri
gerçekten takip etmek zorunda kalsın diye.
`masa_kos_parcalanmis_dosyayi_zincirle_yukler`, parçalı yüklenen programın
kod bölgesindeki görüntüsünü ikilinin kendisiyle **sözcük sözcük**
karşılaştırır ve dökülmenin sıfır kaldığını doğrular.

## Sanal ağ kartı (WNIC)

Çekirdek TCP el sıkışması, paket kaybı, pencere boyutu ya da TLS ile
ilgilenmez: taşıma ve uygulama katmanının tamamı donanım tarafındadır.
Çekirdeğin gördüğü tek şey **sözcük** düzeyinde bir arayüzdür — 8 bitlik oktet
akışı mimariye hiç girmez.

```text
URL   : @data'da 4 glif/sözcük paketli, sıfır glif ile sonlanır
Yanıt : @data'ya 4 glif/sözcük paketli olarak DMA ile dökülür
```

Sözcük düzeni stdlib'inkiyle aynıdır (glif *i*, `7*i` bitinden başlar), bu
yüzden gelen gövde doğrudan `ciz_paket` ile ekrana basılabilir; ara bir
dönüşüm katmanı yoktur.

### Taşıma katmanı takılabilir

Donanım yalnızca "şu URL'yi getir" der; taşıma protokolü `AgTasiyici`
arayüzünün arkasındadır. Üç seçenek var:

| Yapılandırma | Davranış |
| --- | --- |
| Taşıyıcı yok, mock kapalı | İstek `503` döner — makine dışarı bağlanmaz |
| `WNIC_KONTROL` bit 1 (mock) | Dahili tablo yanıtlar (`Cpu::wnic_mock_ekle`) |
| `StandartAgTasiyici` takılı | Gerçek TCP soketi açılır (`--ag`) |

Ağ erişimi **varsayılan olarak kapalıdır**: `ceky kos`/`ceky baslat` yalnızca
`--ag` verildiğinde soket sürücüsünü takar. Bayrak yoksa makine kendiliğinden
dışarı bağlantı açmaz ve testler determinist kalır.

`masa.flow` `WNIC_KONTROL`'e **hiç dokunmaz**: taşıma politikası işletim
sisteminin değil, makineyi kuran tarafın kararıdır.

### `StandartAgTasiyici`: bağımlılıksız HTTP/1.0

Sürücü yalnızca `std::net::TcpStream` kullanır; `--no-default-features` ile
derlenen çekirdek onu da içerir.

```text
[ 1. Soket ]   TcpStream::connect_timeout(konak:port, 1500 ms)
                 └─ başarısız → 504
[ 2. İstek ]   "GET /yol HTTP/1.0\r\nHost: …\r\nConnection: close\r\n\r\n"
[ 3. Oku ]     read_to_end (azami 64 KiB)
[ 4. Ayrıştır ] durum satırının ikinci alanı → kod; ilk "\r\n\r\n" sonrası → gövde
                 └─ başlık bozuksa → 502
[ 5. Normalize ] '\r' düşer, ASCII olmayan baytlar süzülür (7-bit glif saflığı)
```

**Neden senkron ve HTTP/1.0?** Öykünücü döngüsü tek iş parçacıklı ve
deterministiktir; arka planda dönen bir çalışma zamanı ikisini de bozardı.
HTTP/1.1'in `chunked` gövde kodlaması gövdenin nerede bittiğini anlamak için
ayrı bir durum makinesi ister; 1.0 + `Connection: close` ile "dosyanın sonu"
ile "gövdenin sonu" aynı şeydir.

**Bilinen sınırlar.** TLS yok, dolayısıyla `https://` desteklenmez.
`gemini://` yalnızca **düz TCP** üzerinden konuşur (standart Gemini TLS zorunlu
kılar) — yerel bir sahte kapsül içindir; iki haneli Gemini kodu terminalin üç
haneli alanına ×10 ile ölçeklenir (`20` → `200`). DNS çözümlemesi zaman
aşımsızdır: `std` bunun için arayüz vermiyor, IP adresi verildiğinde bu adım
hiç çalışmaz.

Testler dış internete çıkmaz: her biri `127.0.0.1:0` üzerinde geçici bir
`TcpListener` kaldırır, işletim sisteminin verdiği boş porta bağlanır ve
dinleyici tek isteği yanıtlayıp kapanır.

```bash
ceky derle-flow kutuphane/stdlib.flow kutuphane/ag.flow \
    ornekler/ag_getir.flow -o ag_getir.bin
ceky kos ag_getir.bin --ag
```

```
ag acik: HTTP/1.0, zaman asimi 1500 ms (TLS yok)
KOD 200
SOZCUK 4
MERHABA CEKY-31
```

`--ag` verilmezse aynı program `KOD 503` / `AG HATASI` basar ve düzgün çıkar.

### DMA ve koruma

Ağ kartının DMA motoru disk ve blitter ile aynı koruma yolundan geçer: maske
ROM'a yazma, izinsiz kod bölgesi yazması `FaultKind::WriteToCode` üretir.
Bellek dışına düşen bir hedef ise **tuzaktır** (`FaultKind::OutOfRange`),
diskteki gibi yumuşak hata değil — çıkarılabilir bir aygıtın okuma hatası
beklenen bir olaydır, DMA hedefinin bellek dışına düşmesi program hatasıdır.

Gövde `WNIC_UZUNLUK` ile verilen kapasiteyi aşarsa aktarım **hiç başlamaz**:
`HATA` biti kalkar, durum kodu `413` olur ve tampona tek sözcük bile yazılmaz
(kısmi aktarım yok, disk DMA'sıyla aynı ilke).

Aktarım `WNIC_KOMUT` yazmasının içinde biter, bu yüzden `MESGUL` biti programa
hiç görünmez — disk denetleyicisiyle aynı model. `WNIC_KONTROL` bit 0
kuruluysa iş bitiminde (ya da hatada) IRQ4 (vektör 20) tetiklenir; masaüstü
yoklamak yerine kesmeyle uyanabilir.

### Yükün pencereye maliyeti sıfır

Gövde donanım tarafından RAM'e dökülür; tek bir sözcüğü bile yığın
penceresinden geçmez. `masa_get_yuku_pencereye_hic_girmez` testi bunu
ölçüyor: 5 sözcüklük ve 64 sözcüklük yanıt **aynı** dökülme sayacını üretiyor.

### `.flow` sürücüsü

```
ag_istek_get(ws + o + 11, ws + 208, 64) ~> (cell basarili, cell adet)
ag_durum_kodu() ~> (cell kod)
```

Bekleme döngüsü yoktur; şartnamenin önerdiği `loop … => yield () [: end :]`
`.flow`'da beklemez, akıştan döner (disk sürücüsündeki aynı gerekçe).

### Terminal komutu: `get <URL>`

`"get "` tam dört gliftir, dolayısıyla argüman sözcük sınırına oturur:
`GIRDI_PACK[1..4]` donanımın beklediği paketli, sıfır sonlandırmalı biçimde
zaten hazırdır — kopyalamaya gerek yok. Yanıt kök dizin tamponuyla ortak olan
`ws[208..271]`'e dökülür (ikisi de yalnızca kendi komutu sürerken canlıdır).

```
ceky-os> get TEST
CEKY-31 OS
AG: TAMAM 200
```

Hata durumunda `AG: HATA 404` (bulunamadı), `AG: HATA 413` (tampona sığmadı),
`AG: HATA 504` (bağlanılamadı) ya da `AG: HATA 503` (taşıyıcı takılı değil).

Girdi satırı 20 gliftir ve `"get "` dördünü yer: terminalden verilebilecek en
uzun adres **16 gliftir**, fazlası kırpılır. URL donanıma verilmeden önce
kendi tamponuna kopyalanıp açıkça sıfırla sonlandırılır — satır tam doluyken
`GIRDI_PACK`'in ardındaki sözcük (`IMLEC_SAYAC`) adrese karışırdı.

## Pencereli masaüstü (`ornekler/masa.flow`)

31-bit sözcükler üzerinde, harici kütüphane olmadan çalışan pencere yöneticisi.
Pencereleri arkadan öne boyar, başlık çubuğu isabet testiyle sürükleme durum
makinesini işletir ve bütün durumunu tek bir `@data` bloğunda tutar. Pencere 1
düz bir metin kutusu değil, kendi komut yorumlayıcısı olan bir **mini
terminaldir**.

```bash
ceky derle-flow kutuphane/grafik.flow ornekler/masa.flow -o masa.bin
cargo run --release --features grafik -- kos --grafik masa.bin --adim 200000000
```

### Çalışma alanı

Dil henüz yapı (struct) tanımlamadığı için pencereler `ws[297]` içinde ardışık
**32 sözcüklük** kayıtlar hâlinde durur. Büyük veri asla yığına açılmaz: her
yordam taban adresi argüman olarak alır. `+9..+20` alanları **kipe göre**
anlam değiştirir; `+16` kipin kendisidir.

| Ofset | Alan |
| --- | --- |
| `+0` | `DURUM` — 0 kapalı, 1 görünür |
| `+1` `+2` | X, Y |
| `+3` `+4` | Genişlik, yükseklik |
| `+5` `+6` | Başlık ve gövde rengi |
| `+7` `+8` | Paketli başlık (2 × 4 glif) |
| `+16` | `KIP` — 0 boş, 1 terminal, 2 düzenleyici |

Terminal kipi (`KIP == 1`):

| Ofset | Alan |
| --- | --- |
| `+9` | `GIRDI_UZUNLUK` — 0..20 |
| `+10..+14` | `GIRDI_PACK` — aktif girdi satırı, 5 sözcük × 4 glif |
| `+15` | `IMLEC_SAYAC` — yanıp sönme sayacı |
| `+17..+21` | `SATIR1` — en eski geçmiş satırı |
| `+22..+26` | `SATIR2` |
| `+27..+31` | `SATIR3` — en yeni çıktı |

Düzenleyici kipi (`KIP == 2`):

| Ofset | Alan |
| --- | --- |
| `+9` | `AKTIF_SATIR` — 0..3 |
| `+10` | `IMLEC_SUTUN` — 0..19 |
| `+11..+14` | `SATIR_BOYU` — dört satırın glif uzunluğu |
| `+15` | `IMLEC_SAYAC` |
| `+17..+20` | `DURUM_PACK` — durum/sonuç satırı (16 glif) |
| `+31` | `DURUM_KODU` — 0 hazır, 1 koştu, 2 derleme hatası |
| `ws[128..131]` | Z tablosu: `[0]` en arka, `[3]` odak |
| `ws[134..138]` | Durum makinesi: durum, pid, tutma ofsetleri, önceki tık |
| `ws[139]` `ws[140]` | Son `kos` koşusunun komut ve dökülme sayaçları |
| `ws[141]` | Bekleyen `kos` komutu: pencere ofseti + 1 (0 = yok) |
| `ws[142..159]` | Mikro-derleyicinin ayrıştırma ve üretim durumu |
| `ws[144..150]` | 5×7 imleç satırları |
| `ws[160..203]` | 4×6 glif tablosu (boşluk, A–Z, 0–9, `>`, `:`, `~`, `+`, `-`, `*`, `/`) |
| `ws[208..271]` | Kök dizin sektör / ağ yanıt tamponu (64 sözcük) |
| `ws[272..291]` | Düzenleyicinin kod tamponu: 4 satır × 5 sözcük |
| `ws[292..296]` | Mikro-VM değişken hücreleri ve sonuç hücresi |

Sektör tamponu ayrı bir `alloc` değil, çalışma alanının kuyruğudur: ikinci bir
taban adresi çağrı zinciri boyunca taşınsaydı her akışta bir yuva daha tutardı.

Adım 16'dan 32'ye çıktı: terminalin geçmişi pencere başına 15 sözcük daha
istiyordu ve 2'nin kuvveti olan adım, `id * 32` çarpımını tek kaydırmaya
indiriyor.

Odak değişimi `O(1)`'dir: pencere verisi taşınmaz, yalnızca dört sözcüklük Z
tablosu kaydırılır.

### Glif tablosu

Bir glif **tek bir 31-bit sözcüktür**: 4 sütun × 6 satır = 24 bit, bit
`satır*4 + sütun`. 5×7 gibi daha büyük bir hücre 35 bit ister ve sözcüğe
sığmazdı — çözünürlük mimariden çıktı, mimariye dayatılmadı.

```
...#..#..##..#..#..###..##..#...
...#.#..#..#.##.#.#....#..#.#...
...##...#..#.####..##..#..#.#...
...##...#..#.#.##....#.#..#.#...
...#.#..#..#.#..#....#.#..#.#...
...#..#..##..#..#.###...##..####
```

### İşaretleme aygıtı

Üç yazmaç programa salt okunurdur: `FARE_X`, `FARE_Y` ve düğme maskesi.
Pencereli kipte `minifb`'den, testlerde `Cpu::fare_ayarla` ile sürülür. Konum
donanımda ekran sınırlarına kırpılır, dolayısıyla okuyan program sınır denetimi
yapmak zorunda kalmaz.

Tıklama **kenar tetiklemelidir**: `ws[138]` önceki karenin sol tuş bitini tutar,
böylece basılı tutmak her karede yeni bir tıklama sayılmaz.

### Klavye

Klavye 16 sözcüklük donanımsal bir FIFO kuyruğudur. `KLAVYE_KOD` okuması
**yıkıcıdır**: en eski glifi verir ve kuyruktan düşürür; kuyruk boşken `0`
döner. Kuyruk dolduğunda yeni tuşlar sessizce düşer — bekleyen girdinin
bozulması, kaybolmasından beterdir.

Sıfır glif kuyruğa girmez. `KLAVYE_KOD` boş kuyruk için de sıfır döndüğünden,
kuyrukta duran bir sıfır "veri var ama değeri yok" gibi okunurdu.

ASCII karşılığı olmayan tuşlar, yazdırılabilir aralığın altındaki boş denetim
kodlarına eşlendi; program onları sıradan glif gibi okur:

| Tuş | Glif | Anlamı |
| --- | ---: | --- |
| `F5` | 5 | Düzenleyicideki kodu derle ve çalıştır |
| `←` `→` | 17, 18 | İmleci sütunlar arasında gezdir |
| `↑` `↓` | 19, 20 | İmleci satırlar arasında gezdir |

`GIRDI_DURUM` bit 1 "son yoklamadan beri fare değişti" bayrağıdır ve okundukça
temizlenir; aynı değeri yeniden yazmak değişiklik sayılmaz.

Masaüstü her karede kuyruğu tamamen boşaltır ve tuşları **yalnızca odaktaki**
pencereye (`Z_TABLOSU[3]`) yollar:

```
flow klavyeyi_isle(cell ws) =>
    loop (@io[0xFE44] & 1) == 1 =>
        @io[0xFE43] ~> cell tus
        pencere_tus_isle(ws, ws[131], tus)
    [: end :]
[: end :]
```

### Girdi satırı

Aktif girdi `+9..+15` alanında durur. Paket düzeni stdlib ile aynıdır (glif
*i*, `(i%4)*7` bitinden başlar), dolayısıyla başlık çizen `ciz_paket` doğrudan
kullanılabilir. Yazdırılabilir ASCII (32..126) sona eklenir, geri silme (8)
uzunluğu azaltıp boşalan yuvayı `~(0x7F << kaydırma)` ile temizler; Esc her
zaman, Enter ise yalnızca konsol dışı pencerelerde yok sayılır.

Küçük harfler büyük harf glifine düşürülür: 4×6 hücrede iki ayrı alfabe font
tablosunu ikiye katlardı ve bu boyutta ayırt edilemezlerdi. Depolanan glif
değişmez — `topl 3 4` küçük harfle saklanır, büyük harfle çizilir.

Odaktaki pencerede metnin sağına 4×6 bir imleç bloğu çizilir ve on karede bir
yanıp söner.

```
...###.####.#..#.#..#......###...#...
..#....#....#.#..#..#.........#.##...
..#....###..##....##........##...#...
..#....#....##....#...........#..#...
..#....#....#.#...#........#..#..#...
...###.####.#..#..#.........##..###..
```

### Mini terminal (REPL)

`KONSOL_MODU` 1 olan pencere üç satırlık bir geçmiş, bir ayraç ve `>` istemli
bir girdi satırı çizer:

```
     y+16  SATIR1     (en eski)
     y+24  SATIR2
     y+32  SATIR3     (en yeni çıktı)
     y+40  ────────── ayraç
     y+44  > girdi▮
```

Enter, girdi boş değilse `konsol_komut_calistir` çağırır. Yankı önce SATIR3'e
kopyalanır, sonra çıktı yazılırken bir satır daha kaydırılır; kullanıcı
komutunu ve sonucunu alt alta görür.

**Ayrıştırma `O(1)`'dir.** Girdinin ilk dört glifi zaten tek bir 31-bit
sözcükte paketli durduğu için komut adı karakter karakter karşılaştırılmaz,
doğrudan bir sabitle eşitlenir:

```
ws[o + 10] ~> cell ad
guard ad != (("yard" as pack) as cell) else => ... yield () [: end :]
```

Sabitler elle yazılmaz: `("yard" as pack) as cell` derleme anında `ciz_paket`'in
okuduğu düzenin aynısını üretir, dolayısıyla ekrandaki metinle karşılaştırılan
değer tanım gereği uyumludur. (Çift parantez zorunlu: `as` dildeki **en gevşek**
işleçtir, `ad != ("yard" as pack) as cell` ifadesi `(ad != pack) as cell` diye
ayrışır.)

| Komut | Etki |
| --- | --- |
| `yard` | Komut listesini iki satıra basar |
| `sil` | Üç geçmiş satırını da temizler |
| `bilg` | `KMT:` + `SAYAC_KOMUT`'un altı hanesi |
| `topl X Y` | Beşinci ve yedinci glifleri tek haneli sayı olarak toplar |
| `renk` | Gövde rengini üç tema arasında döndürür |
| `kos <AD>` | Diskteki programı yükleyip altprogram olarak koşturur |
| `get <URL>` | Sanal ağ kartından kaynağı çeker, ilk satırını geçmişe döker |
| başka | `BILINMEYEN` |

Tanınmayan komutta bile yankı korunur: sessiz kalmak, kullanıcıya tuşun
kaydedilip kaydedilmediğini söylemez.

### Diskten program koşturma (`kos <AD>`)

```bash
ceky derle-flow --kod-adres 0x4000 --altprogram --taban-pencere 4 \
    ornekler/collatz_opt.flow -o COLLATZ.bin
ceky disk-olustur --cikis disk.img --veriyi-atla COLLATZ.bin
ceky derle-flow kutuphane/grafik.flow ornekler/masa.flow -o masa.bin
cargo run --release --features grafik -- kos --grafik masa.bin --disk disk.img \
    --adim 200000000
```

Kod bölgesinin haritası:

```text
0x4000_0000  masa.flow çekirdeği (9694 sözcük)
0x4000_4000  altprogram yükleme alanı  (--kod-adres 0x4000)
0x4000_5000  canlı kod alanı (düzenleyicinin ürettiği kod, 64 sözcük)
0x4000_FF80  maske ROM (donanımda yazılamaz)
```

**Kök dizin araması `O(1)`'dir ama iki paketleme düzeni terstir.** Girdi
satırında glif *i* `7*i` bitinden başlar (stdlib düzeni); disk kök dizininde
**ilk glif en yüksek bitlerdedir**. `kos ` tam dört glif olduğu için argüman
sözcük sınırına oturur: `GIRDI_PACK[1..4]` doğrudan dizin adının dört
sözcüğüdür. `ad_sozcugu` bir sözcüğün dört glifini ters çevirir ve küçük
harfleri büyütür (dizin adları `program_adi` gereği daima büyük harftir);
karşılaştırma yine sözcük başına tek `==`'dir.

**DMA ve W^X protokolü.** Kilit yalnızca aktarım süresince açılır:

```
@io[0xFE15] <~ 1                    -- KOD_YAZMA_IZNI
  her sektör s: 0xFE10 <~ lba+s ; 0xFE11 <~ 0x40002000 + s*64 ; 0xFE12 <~ 1
@io[0xFE15] <~ 0
```

Denetleyici aktarımı `DISK_KOMUT` yazmasının içinde bitirir, `DISK_DURUM`
hiçbir zaman MEŞGUL okunmaz; bu yüzden bekleme döngüsü yoktur. Kilit
kapalıyken kod bölgesine DMA `WriteToCode` tuzağıdır — donanım koruması
yazılımın nezaketine bağlı değildir.

Çağrı, derleyicinin `kod_cagir` gömülü akışıyla yapılır: kodun sonundaki
`__kod_cagir_trambolin`'deki `CAGIR 0` komutunun 22-bit hedef alanı çalışma
zamanında yamanır (kilit yine açılıp hemen kapanır). Altprogram `DON` ile
masaüstüne döner.

**Özet satırı** tam 20 glif ve sözcük hizalıdır; her dört gliflik sözcük ya düz
metin ya da dört hanedir:

```
TAMAM D:0000  K:2074      dökülme yok
BITTI D:0157  K:0001      dökülme var
HATA: Bulunamadi
```

`D:` dökülen sözcük sayısı, `K:` bin komut cinsinden yürütülen iş.

**Taban pencere invaryantı.** Trambolinden altprograma geçildiğinde donanım
penceresinde duran her yuva konuğun yuvasından çalınır. Komut bu yüzden klavye
işleyicisinin içinde değil, **ana döngüde** koşturulur (`ws[141]` bekleyen
komutu tutar): klavye zinciri dört kademe derindir ve altprogram oradan
çağrıldığında ölçülen derinlik 8'di — pencere tamamen doluydu ve `collatz_opt`
7138 sözcük döküyordu. Ana döngüden çağrıldığında derinlik **3**'tür (`ws`,
`kare` ve `programi_calistir`'ın tek argümanı); `komut_kos` yedi değişkeni ve
beş argümanlı `hata_yaz` çağrısıyla pencereye sığmadığı için derleyici onu
`@data` çerçevesine tahliye eder ve pencerede hiç yuva tutmaz.

Sonuç ölçülebilir: `--taban-pencere 4` ile derlenmiş `collatz_opt` masaüstü
altında **sıfır** dökülmeyle koşar; aynı disk üzerindeki, bütçe bildirmeden
derlenmiş `selam` 157 sözcük döker. Fark bütçelemenin ta kendisidir ve
`masa_kos_taban_penceresi_dort_yuvayi_asmaz` testi invaryantı doğrudan
donanım penceresinin derinliğinden okur.

### Canlı kod düzenleyici (mini IDE)

Pencere 0 (`EDIT`) dört satırlık bir kod düzenleyicidir. Yazılan kaynak
**bellekte** 31-bit makine koduna derlenir, W^X kapısı açılıp
`@code[0x4000_5000]`'e enjekte edilir ve trambolinden çalıştırılır.

```text
win.y + 0..11  başlık çubuğu       EDIT              [>] [X]
win.y + 14     satır 0             cell a ~> 20
win.y + 22     satır 1             cell b ~> 22
win.y + 30     satır 2             yield a + b
win.y + 38     satır 3
win.y + 46     ayraç
win.y + 50     durum               SONUC: 0042   (yeşil) / HATA: Sozdizim (kırmızı)
```

Kod iki yolla çalışır: başlık çubuğundaki yeşil `[>]` düğmesi (kapatma
düğmesinin solundaki 12 piksellik şerit) ya da `F5`. İkisi de işi doğrudan
yapmaz, `ws[141]`'e bir eylem bırakır; iş **ana döngüde** koşar (bkz. taban
pencere invaryantı).

#### Mikro-Flow

Tam `.flow` derleyicisini makineye gömmek yerine dilin bir alt kümesi seçildi:

```
cell <ad> ~> <ifade>          -- <ad> tek küçük harf, en fazla 4 değişken
yield <ifade>
<ifade> := <terim> (('+' | '-') <terim>)*
<terim> := <çarpan> (('*' | '/') <çarpan>)*
<çarpan> := <ondalık sayı> | <ad>
```

İlk `yield` programı bitirir. Tanınmayan bir anahtar sözcük, tanımsız bir
değişken ya da eksik `~>` `HATA: Sozdizim` verir.

#### Üretilen kod

Üretim yığın makinesinin doğal biçimidir: her çarpan değerini pencereye iter,
her işleç `Y1` ile `Y0`'ı katlayıp birini atar. `cell a ~> 20; cell b ~> 22;
yield a + b` şunu üretir:

```
0x4000_5000  YUKLE 20              ; a'nin degeri
0x4000_5001  YUKLE <&a>            ; degisken hucresi ws[292]
0x4000_5002  YAZ Y1 -> [Y0 +0]
0x4000_5003  AT
0x4000_5004  AT
             ... b icin ayni bes komut ...
0x4000_500A  YUKLE <&a>
0x4000_500B  AL [Y0 +0] -> Y0      ; a
0x4000_500C  YUKLE <&b>
0x4000_500D  AL [Y0 +0] -> Y0      ; b
0x4000_500E  TOP Y1, Y0 -> Y1      ; a + b
0x4000_500F  AT
0x4000_5010  YUKLE <&sonuc>        ; ws[296]
0x4000_5011  YAZ Y1 -> [Y0 +0]
0x4000_5012  AT
0x4000_5013  AT
0x4000_5014  DON                   ; trambolinden masaustune don
```

`masa_duzenleyici_uretilen_makine_kodu_dogru` testi bu sözcükleri
`montaj::i/m/r` kodlayıcılarının ürettikleriyle **birebir** karşılaştırır: iki
bağımsız uygulama birbirini doğrular.

**Sonuç `Y0`'da bırakılmaz.** Şartname öyle öneriyordu ama trambolinin
sözleşmesi "pencereyi bulduğun gibi bırak"tır: `kod_cagir` çağrı yerinde
yalnızca argümanı tükettiğini varsayar, geride kalan bir değer çağıranın
çerçeve modelini bir yuva kaydırırdı. Üretilen kod sonucu `ws[296]`'ya yazar
ve pencereyi boşaltarak döner.

**Değişkenler de pencerede tutulmaz**, `ws[292..295]`'te durur. Böylece
değişken sayısı pencere bütçesini hiç etkilemez ve üretilen kod her değişkeni
mutlak adresten okur.

#### Sıfır dökülme

İfade zirvesi en fazla 3 yuvadır (`a + b * c`: iki işlenen itilir, üçüncüsü
katlanır). Ana döngü 2 yuva (`ws`, `kare`), `mikro_calistir` 1 yuva tutar;
`duzenleyiciyi_calistir` dört değişkeni ve beş argümanlı `satira_sayi_yaz`
çağrısıyla pencereye sığmadığı için `@data` çerçevesine tahliye edilir ve hiç
yuva tutmaz. Toplam **3 + 3 = 6 ≤ 8**: canlı kod donanımsal dökülme
üretmez ve `masa_duzenleyici_canli_kod_dokulmesiz_kosar` testi
`SAYAC_DOKULME`'yi koşunun hemen ardından okuyup bunu tescil eder.

### Çizim hattı ve ölçülen maliyetler

```
[ zemin ] -> [ Z=0..3 pencereler ] -> [ imleç ] -> [ takas ]
  blitter      gövde/başlık/düğme/     5x7 ok      0xFE30 <~ 5
               metin/çerçeve           (Z biti)
```

Ölçüm, çizim yordamlarının nasıl yazılacağını belirledi:

| İşlem | Maliyet |
| --- | ---: |
| Tüm ekranı temizle (blitter) | 26 komut |
| Bir satır dolgusu (blitter) | ~110 komut |
| Tek piksel (`piksel`, kırpmalı) | 61 komut |
| 130×90 kutu | 10 162 komut |

Bir ekran satırı `@data`'da bitişik olduğu için satır dolgusu donanıma verildi:
130 piksellik bir satır yazılımla ~3120 komut, blitter'la ~110 komuttur. Sütun
bitişik olmadığından dikey çizgiler yazılımsal kalır (`dikey_cizgi`, piksel
başına ~14 komut); aynı işi 1 piksel genişliğinde `kutu_doldur` ile yapmak
satır başına 191 komuttu.

`satir_doldur` kırpmayı yerel değişken açmadan, parametrelerin üzerine yazarak
yapar. Nedeni ölçüldü: beş parametre + iki yerel dokuz yuva eder ve akışı
çerçeve tahliyesine sokar; o hâlde bir satır 272 komuta çıkıyordu.

Masaüstü karesi bu düzenlemelerle 160 000 komuttan ~80 000'e indi; terminalin
üç geçmiş satırı, ayracı, istemi ve düzenleyicinin dört kod satırı
eklendikten sonra kare ~160 000 komuttur (300 karelik koşu 48 020 037 komut).
Çağrı zinciri 21 yuva istiyor ama çerçeve tahliyesi sayesinde donanımsal
dökülme sayacı koşu sonunda **0**'dır.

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

53. **Hem `include` hem çoklu kaynak desteklenir.** Şartname "ve/veya" diyordu.
    `include` kütüphane bağımlılığını kaynağın kendisinde belgelediği için
    varsayılan yoldur; komut satırı biçimi ise kaynağı değiştirmeden derlemeye
    (ve testlerde geçici dosya birleştirmeye) izin verir. İkisi aynı boruya
    girer, birlikte kullanılabilirler.

54. **`include` yolu önce dosyanın dizinine göre çözülür.** Bulunamazsa çalışma
    dizini denenir. Böylece taşınan bir kaynak ağacı kendi içindeki göreceli
    yolları korur, `kutuphane/stdlib.flow` gibi kök-göreli yollar da paket
    kökünden çalışmaya devam eder. Aynı dosya kanonik yoluyla bir kez dahil
    edilir; karşılıklı `include`'lar sonsuz döngüye girmez.

55. **`pack_null_var` ve `hex_hane` kütüphaneye eklendi.** Şartnamenin listesinde
    yoktular. `print_pack`/`print_str` "paket içinde sonlandırıcı var mı"
    sorusunu, `print_hex` de "4 biti glife çevir" işini paylaşıyor; ayrı akış
    olarak yazmak hem tekrarı hem kod boyutunu düşürdü ve ikisi de bağımsız
    test edilebilir hâle geldi.

56. **`pack` düzeninde ilk glif en düşük bitlerdedir.** Şartname `(p >> (7*i)) &
    0x7F` diyor, dolayısıyla `kod_uretec::paketle` bu göreve kadar kullandığı
    ters sırayı bıraktı. `cevre::ad_paketle` (disk kök dizinindeki dosya adları)
    kendi içinde tutarlı ayrı bir biçim olduğu ve ikili disk imajlarını
    bozmamak gerektiği için değişmedi.

57. **`print_hex` daima 8 hane basar, en üst hane 3 bittir.** Sözcük 31 bit
    olduğu için sekiz tam nibble yoktur; ilk hane `(val >> 28) & 7`, kalanlar
    4'er bittir. Sabit genişlik, hizalı döküm almayı kolaylaştırır ve `0`
    için `00000000` üretir.

58. **`print_int` dizi kullanmaz.** İlk sürüm haneleri `alloc hane[12]` ile
    biriktiriyordu; `alloc` bump ayırıcı olduğundan bu, çağrı başına 12 sözcük
    sızdırıyor ve ~5000 çağrıdan sonra veri alanı dökülme bölgesine taşarak
    programı tuzağa düşürüyordu. Önce en yüksek onun kuvvetini bulup soldan
    sağa bölen sürüm tahsissizdir; `bol * 10` yalnızca `bol * 10 <= v` iken
    hesaplandığı için taşma da olmaz.

59. **`read_line` tampona sonlandırıcı yazar, bu yüzden `max_len + 1` sözcük
    ister.** Dizginin nerede bittiğini çağıranın ayrıca saklamasını gerektirmemek
    için sonlandırıcı zorunlu tutuldu; dönen sayaç yine de verilir. Enter
    yankılanmaz ve tampona girmez.

60. **Blok erken sonlanınca çerçeve modeli girişteki hâline geri alınır.**
    `yield` çerçeveyi `drain` ile boşalttığı için blok çıkışında `truncate`
    yetmiyordu: `guard ... else => yield (...)` içeren bir akıştan sonra dış
    bloğun yerelleri "tanımsız tanıtıcı" hatası veriyordu. Blok girişinde
    çerçeve klonlanıp erken çıkışta geri yükleniyor.

61. **Dolaylı çağrı, dile gömülü tek bir akış olarak eklendi.** Kabuğun
    `kos` komutu çalışma zamanında hesaplanan bir adrese dallanmak zorundadır;
    `ATLA`/`CAGIR` hedefi ise komuta gömülü sabittir ve komut kümesinde yazmaç
    dolaylı dal yoktur. Seçenekler: (a) yeni bir sözdizimi, (b) yeni bir komut,
    (c) gömülü bir akış. Şartname 8'de AST tipleri birebir sabitlendiği için
    (a) elendi; (b) mimariyi değiştirirdi. `kod_cagir(cell adres)` yalnızca kod
    üretecinde yaşar, AST'ye dokunmaz ve kaynakta yeniden tanımlanamaz.

62. **Dolaylı çağrı kendini yamalayan bir trambolinle gerçeklendi.**
    Alternatif, `yukleyici_os.ceky`'deki gibi TCB kurup `SISTEM` + `BAGLAM_YUKLE`
    + `KDON` ile geçmekti; ama o yol denetimi bir daha geri vermez ve `SISTEM`
    komutu `.flow`'dan yayılamaz. Trambolin `CAGIR`/`DON` çiftini koruduğu için
    program kabuğa geri döner. Yamama süresince `KOD_YAZMA_IZNI` açılıp hemen
    kapatılır, yani W^X yalnızca tek bir sözcük için ve tek komut boyunca
    gevşetilir.

63. **Disk imajı hâlâ yalnızca kod taşır; veri atlaması açık bir seçimdir.**
    `.flow` kod üreteci her programa bir arena işaretçisi sözcüğü yayar, bu
    yüzden hiçbir `.flow` programı veri bölümü yasağını geçemiyordu. Yasağı
    kaldırmak yerine `--veriyi-atla` eklendi: diskten yüklenen program kabuğun
    altında çalışır ve arena işaretçisini kabuktan devralır — onu yeniden
    yüklemek kabuğun tahsislerini sıfırlardı. Atlanan her sözcük `stderr`'e
    uyarı olarak bildirilir.

64. **Yükleme ofseti kabuğun altında olmalı; kabuk bunu denetler.**
    Üretilen kod konum bağımlıdır, bu yüzden programlar `--kod-adres 0x2000`
    ile derlenir. `kos`, `+7` alanı `0x1000`'in altında olan girdiyi reddeder;
    aksi hâlde DMA, çalışmakta olan kabuğun kendi kodunu ezerdi. Sınır kabuğun
    şu anki boyutuna (≈2070 sözcük) değil, ondan büyük yuvarlak bir değere
    bağlandı.

65. **Kabuk tamponları tek bir çalışma alanının ofsetleridir.** Beş ayrı
    `alloc` beş yerel demekti ve `main` sekiz yuvalık pencereyi taşırıyordu
    (`Value lives 8 slots deep`). Tek bir 204 sözcüklük alan hem pencereyi
    rahatlattı hem de `alloc`'un bump ayırıcı olmasını zararsız kıldı: tahsis
    bir kez yapılır, komutlar arasında arena büyümez.

66. **`bellek` yığın penceresini gösteremez.** Şartname "yığın durumu" istiyor;
    ancak `tos_ptr` ile pencere derinliği donanım içi durumdur ve programa
    görünmez (`.flow` bir yana, komut kümesinde de okunamaz). Komut bunun
    yerine arena işaretçisini, kullanılan ve boş sözcük sayısını ve dökülme
    alanının tabanını basar.

67. **`ls` girdi doluluğunu adın ilk sözcüğüyle anlar.** Kök dizin girdileri
    sıfırla doldurulur ve `ad_paketle` boş karakterleri **sona** yazar, bu
    yüzden dolu bir girdinin ilk ad sözcüğü sıfır olamaz. Ayrı bir "geçerli"
    bayrağı eklemek disk biçimini değiştirirdi.

68. **Altprogram kipi anahtar sözcük değil, üretim ayarı oldu.** `entry`'nin
    `DUR` mü `DON` mu edeceği kaynağın değil, programın nasıl paketlendiğinin
    özelliğidir: aynı `.flow` dosyası hem bağımsız hem de kabuk altprogramı
    olarak derlenebilmelidir. Bir anahtar sözcük (`entry sub main`) AST
    sözleşmesini de değiştirirdi. Ayar `UretimAyarlari`'na girdi; `eniyile` ve
    `kod_tabani` da oraya taşındı, böylece `uret_*`/`derle_dosyalari_*`
    imzaları her yeni seçenekte uzamıyor.

69. **Altprogram `DON`'dan önce yerellerini `AT` ile temizler.** Kabuk
    altprogramı `CAGIR` ile çağırır ve kendi yerelleri pencerede onun
    yerellerinin **altında** kalır; geride bırakılan her yuva çağıranın
    değişkenlerini kaydırır. Bir mutasyon denemesi bunu doğruladı: temizlik
    kaldırıldığında çağıran kendi `7, 9` değerleri yerine altprogramın artığı
    `11, 22`'yi okuyor (`altprogram_yerelleri_cagiranin_penceresini_bozmaz`).

70. **Altprogram kipinde `entry` değer döndüremez.** `yield (x)` bağımsız
    kipte programı `DUR` ile bitirir (karar 48); altprogram kipinde ise `x`
    pencerede kalacağı için çağıranı bozardı. Sessizce atmak yerine üretim
    hatası veriliyor: `Subprogram entry cannot yield N value(s)`. `yield ()`
    ise geçerlidir ve `DON` üretir.

71. **`ornekler/selam.ceky` kaldırıldı.** Montaj sürümü yalnızca `.flow`
    `entry`'si `DON` edemediği için vardı; `--altprogram` bu boşluğu
    kapattığından kabuk altprogramı artık saf `.flow`
    (`ornekler/selam.flow`). Kabuk testlerinin sektör sayısı beklentileri de
    sabit yazılmak yerine ikilinin uzunluğundan hesaplanıyor.

72. **`SAYAC_KOMUT` ayrı bir sayaç değil, `dongu`'nun bir kesitidir.** Sıcak
    yolda ikinci bir artırma yapmak yerine son sıfırlama anındaki `dongu`
    saklanıyor ve fark okunuyor. Davranış aynı, komut başına maliyet sıfır.

73. **Dökülme sayaçları yalnızca pencere basıncını sayar.** `dok`/`doldur`
    tek geçiş noktasıdır; `BAGLAM_KAYDET`/`BAGLAM_YUKLE` dökülme alanını
    toptan taşıdığı hâlde sayaçlara girmez. Ölçülmek istenen, yürüyen kodun
    8 yuvalık pencereye yaptığı baskıdır; bağlam aktarımı onu maskelerdi.

74. **Sayaçlar `yurutmeyi_sifirla` ile temizlenir.** Hata ayıklayıcının `r`
    tuşu ve yeniden yükleme, komut sayacını zaten sıfırlıyordu; telemetrinin
    de aynı anlamı taşıması için üçü birlikte sıfırlanıyor.

75. **Kıyaslama `CIKIS` yazmıyor.** Şartnamedeki rapor satırı `(CIKIS: 0)`
    diyor, ama `CIKIS` yazmak altprogram kipinde makineyi durdurur ve kabuğa
    dönüşü imkânsız kılardı. Satır metin olarak basılıyor; bağımsız kipte
    gövde `DUR` ile bitiyor ve emülatörün çıkış kodu gerçekten 0 oluyor.

76. **Collatz üst sınırı parametre değil sabit.** Parametreli sürümde yerel
    sayısı 6, tepe derinlik tam 8 oluyordu; sınırda pay kalmadığı için yalın
    bir çağıranın altında bile 113188 dökülme ölçüldü. Sabit, yerel sayısını
    5'e ve tepeyi 7'ye indirip ölçümü sıfıra çekti. Şartnamedeki "4 yerel"
    hedefine en yakın, algoritmayı bozmayan biçim bu.

77. **Kıyaslama `1..500` koşuyor.** Şartnamenin §2 metni "1'den 5000'e"
    diyor, §3'teki beklenen çıktı ise `collatz(1..500)` ve `143 adim`. İkisi
    çelişiyor; doğrulanabilir olan ikincisi seçildi (1..500 için en uzun
    zincir gerçekten 143 adımdır, n = 327). 5000'e kadar da taşma olmazdı
    (tepe değer 1.570.824 < 2^30), yalnızca süre uzardı.

78. **Bütçe denetimi çağrı zinciri üzerinden yapılıyor.** Şartname bütçeyi
    fonksiyon başına ("yerel sayısı + 2") tanımlıyordu. Öyle uygulandığında
    `collatz_opt` "4 + 4 = 8/8, dökülme yok" raporluyor ama çalışırken 89 063
    kez döküyordu: `entry`'nin çerçeve işaretçisi, çağrılan akışın çerçevesinin
    altında duruyor. Fonksiyon başına denetim sıfır-dökülme sözünü tutamaz, bu
    yüzden kod üreteci çağrı yerlerini de kaydedip grafiği çözüyor.

79. **`taban_pencere == 0` bütçeyi zorlamaz.** Dökülme bu mimaride bir hata
    değil, donanımın hizmetidir. Bütçe denetimini varsayılan olarak açmak
    `sh.flow` (zincir 17) ve `bench.flow` (18) gibi geçerli programları
    reddederdi. Sıfırdan büyük bir taban bildirmek ise açık bir sıfır-dökülme
    talebidir; asıl denetim orada devreye girer.

80. **Özyineleme, taban bildirildiğinde hata.** Çağrı grafiğindeki döngünün
    derinliği çalışma zamanında belirlenir; hiçbir statik bütçe onu
    sınırlayamaz. Taban 0'da özyineleme serbesttir ve `--istatistik` çıktısı
    "alt sınır" diye işaretlenir.

81. **`yazmac()` donanım sınırında kaldı, bütçe ayrı denetleniyor.** İkisini
    birleştirmek dar bir bütçede "adreslenemiyor" diyordu; oysa sorun
    adresleme değil bütçedir. `Yk` alanı 3 bit olduğu için 8 sınırı her
    hâlükârda geçerli; bütçe aşımı üretim bittiğinde şartnamedeki mesajla
    bildiriliyor.

82. **Kabuğun taban penceresi 7'den 4'e indirildi.** Şartname "4-5 yuva"
    varsayıyordu, ölçüm 7 verdi — altprograma tek yuva kalıyordu ve §5.B'nin
    istediği sıfır-dökülme aritmetik olarak imkânsızdı. `sh.flow`'da iki
    değişiklik (`read_line`'ın dönüşünü bağlamamak, DMA döngüsünü ayrı akışa
    almak) tabanı 4'e indirdi. Bu, her altprogramın işine yarar.

83. **`--taban-pencere 5` reddediliyor, `4` kabul ediliyor.** Şartnamenin
    §5.B'si `collatz_opt`'u 5 ile derlemeyi söylüyor; ölçülen taban 4 olduğu
    ve iş yükü 4 yuva istediği için 5 (kullanılabilir 3) doğru biçimde
    reddediliyor. Doğrulama gerçek tabanla, yani 4 ile yapılıyor.

84. **`collatz_opt` sonuçlarını basmıyor.** Dört yuvalık bütçede onluk
    yazdırma bile sığmıyor (bir sayıyı basmak dörtten fazla yuva ister).
    Program ölçümleri `@data` çerçevesinde bırakıyor; test çerçeveyi arena
    işaretçisinden geriye sayarak okuyor, adres sabit yazılmıyor.

85. **Bütçe aşımı artık önce tahliyeyle karşılanıyor.** Şartname bunu istedi
    ve yan etkisi şu: `Value lives 8 slots deep` hatası pratikte ortadan
    kalktı — dokuz yerelli bir akış artık hata vermiyor, çerçeve açıyor.
    Donanım sınırı (`Yk` alanı 3 bit) yerinde duruyor, yalnızca ona
    dayanmıyoruz.

86. **Çerçeve açan akışta parametreler de taşınıyor.** Şartname §2.2
    parametrelerin pencerede kalmasını söylüyordu. Öyle uygulandığında
    `print_hex` taban 4'te 5 yuva istiyor ve §5.B'nin sıfır-dökülme kanıtı
    çöküyordu: pencerede kalan her değişken çağrılanın çerçevesinin altında
    canlı kalır. Çerçeve açan akış "hepsi ya da hiçbiri" davranıyor; ölçüm
    zinciri 11'den 4'e indirdi.

87. **Çağrı yapan akışlar, sığsalar bile tahliye ediliyor.** Yalnızca "kendi
    değişkenleri sığmıyor" ölçütü zinciri görmüyor. Taban bildirildiğinde
    çağrı yapan her akış çerçeve açar; yaprak akışlar (`put_glyph`,
    `hex_hane`) pencerede kalıp hızlı yolda kalmaya devam eder.

88. **Çerçeve, tahsis tepesine göre negatif ofsetle adreslenir.** Değişken
    ofsetleri gövde üretilmeden önce bilinmek zorunda; bu yüzden bildirim
    sayısı anlamsal çözümlemede önceden çıkarılıyor (`akis_olcusu`) ve çerçeve
    boyutu akışa girmeden sabitleniyor.

89. **Her bildirim yerine kalıcı bir çerçeve yuvası ayrılıyor.** Blok
    kapsamları ad çözümlemesinde geri alınıyor ama yuva sayacı geri
    alınmıyor: aynı adı kullanan farklı bloklar birbirinin değerini ezmesin
    diye. Döngü içindeki bildirim tek yuva kullanır ve her yineleme değeri
    tazeler.

90. **`__cerceve_ptr` kullanılmasa da üretiliyor.** Diskten yüklenen program
    yalnız kodunu taşır; işaretçiyi kendisini çalıştıran imajdan devralması
    gerekir. Arena işaretçisiyle aynı gerekçe (karar 63).

91. **V-Blank duvar saatiyle değil komut sayısıyla ölçülüyor.** 60 Hz'i gerçek
    zamandan türetmek öykünücüyü deterministik olmaktan çıkarır ve kare
    sınırlarını testlerde yinelenemez kılardı. `VSYNC_PERIYODU` 20 000
    komuttur; gerçek tempo `VPU_FPS_LIMIT` üzerinden pencerenin işidir.

92. **Pencere çekirdeğin dışında.** Şartname `minifb` penceresini `Vpu`
    yapısında `cfg` ile öneriyordu; bunun yerine `src/cevre/vpu.rs` saf kaldı
    ve pencere `src/grafik.rs`'e taşındı. Böylece `--no-default-features`
    çekirdeği VPU'nun tamamını derler ve grafik boru hattı pencere olmadan
    test edilebilir.

93. **Blitter tuzak üretebilir.** Dolgu bir DMA gibi görünse de işlemcinin
    `YAZ` komutuyla başlar; taşan ya da kod bölgesine bakan bir hedef sessizce
    kırpılmak yerine `OutOfRange`/`WriteToCode` verir. Donanımsal hızlandırıcı
    W^X kuralının istisnası değildir.

94. **Varsayılan veri bölgesi `1 << 18` sözcüğe çıkarıldı.** Çerçeve
    tamponları `0x10000`..`0x357FF` aralığındadır; eski `1 << 16` sınırı tam
    ön tamponun başladığı yerde bitiyordu. MMIO penceresi (`0xFE00`) ve
    dökülme alanı (`0xF000`) bu sınırın altında olduğu için düzen değişmedi.

95. **`.flow`'da mutlak adrese yazma işaretçi üzerinden yapılıyor.**
    Şartnamenin örnek kodu `@data[adres] <~ deger` diyor, ama `<~` yalnızca
    `@io` hedefini kabul eder; `and` işleci de dilde yok. Sürücü, adresi bir
    `cell` içinde tutup `deger ~> tampon[ofset]` yazarak ve bileşik koşulları
    art arda iki `guard`'a bölerek aynı kodu üretir. Dile yeni sözdizimi
    eklemek yerine mevcut deyimler kullanıldı.

96. **Yerleşim planı çağrı argüman sayısını da sayıyor.** Argümanlar
    değişkenlerin üstüne itilir; altı argümanlı bir çağrı altı yuva ister.
    Yalnızca "değişkenler + 2" ölçütü bunu görmüyordu ve `kutu_doldur`
    çağrısı "Value lives 8 slots deep" hatası veriyordu. Ölçüt
    `değişken + max(ifade_payı, azami_argüman)` oldu; tahliye artık kendi
    kendine devreye giriyor.

97. **Sıcak döngü bilerek pencerede tutuldu.** `yatay_cizgi` dört parametre ve
    tek yerelle tam sekiz yuvaya sığar. İlk sürümde kırpma da aynı akıştaydı,
    yedi değişken ediyor ve tahliyeye giriyordu: piksel başına üç bellek
    erişimi daha. Kırpma `satir_doldur`'a alındı — satır başına bir kez
    çalışır, piksel başına değil.

98. **Cargo varsayılanı değişmedi.** Şartname `default = []` diyordu; `ceky`
    ikilisi `tui` özelliğine bağlı olduğu için varsayılan `["tui"]` kaldı ve
    `grafik` yanına eklendi. `--no-default-features` yine saf çekirdeği verir.

99. **Gösterim sonlu sayıda kare çiziyor.** Sonsuz animasyon penceresiz koşuda
    hiç bitmez ve testten geçemezdi. `demo_grafik.flow` 120 kare çizip
    sonlanır; pencere son kareyi göstermeye devam eder ve kullanıcı `Esc` ya
    da pencereyi kapatarak çıkar.

100. **Fare yazmaçları programa salt okunur.** Konum ve düğmeler dışarıdan
     gelen bir aygıtın durumudur; programın yazması anlamsız olurdu. Testler
     `Cpu::fare_ayarla` ile sürer, pencereli kip `minifb`'den aktarır. Konum
     donanımda ekran sınırlarına kırpılır.

101. **Glif hücresi 4×6 seçildi.** Bir glif tek bir 31-bit sözcüğe sığsın
     diye: 4 × 6 = 24 bit sığar, 5 × 7 = 35 bit sığmazdı. Yazı tipinin
     çözünürlüğü mimariden çıktı, mimariye dayatılmadı.

102. **Satır dolgusu donanıma verildi, sütun dolgusu yazılımda kaldı.** Bir
     ekran satırı `@data`'da bitişiktir, sütun değildir. Ölçüm: 130 piksellik
     satır yazılımla ~3120, blitter'la ~110 komut; dikey çizgi piksel başına
     ~14 komut. `yatay_cizgi` yazılımsal karşılık olarak kütüphanede kaldı.

103. **`satir_doldur` kırpmayı parametreler üzerinde yapıyor.** İki yerel
     eklemek akışı dokuz yuvaya çıkarıp çerçeve tahliyesine sokuyordu ve satır
     maliyeti 272 komuta fırlıyordu. Yerel açmadan kırpmak akışı pencerede
     tuttu.

104. **`&` işleci karşılaştırmadan gevşek; bu bir hataya yol açtı.**
     `(desen >> i) & 1 == 0` ifadesi `x & (1 == 0)` diye ayrışıyor ve daima
     sıfır veriyor: glifler ve imleç dolu blok olarak çiziliyordu. "Beyaz
     piksel var mı" diye soran test bunu yakalayamadı — dolu blok da beyazdır.
     Testler artık glif içindeki **boş** pikselleri de sınıyor.

105. **Masaüstü de sonlu kare çiziyor.** `masa.flow` 300 kare sonra sonlanır;
     testler pencereden bağımsız olarak fare olaylarını enjekte edip çalışma
     alanını `@data`'dan okuyabiliyor (karar 99 ile aynı gerekçe).

106. **Klavye kuyruğu sıfır glif kabul etmiyor.** `KLAVYE_KOD` boş kuyruk için
     sıfır döndüğünden, kuyrukta duran bir sıfır "veri var ama değeri yok" gibi
     okunurdu. `klavye_tus_bas` 7 bite maskeledikten sonra sıfırı düşürür.

107. **Kuyruk taşınca yeni tuşlar düşer, eskiler korunur.** Bekleyen girdinin
     bozulması kaybolmasından beterdir: kullanıcı yazdığını yarım görür.
     Düşen tuş sayısı tanılama için sayılır (`Klavye::dusen`).

108. **`GIRDI_DURUM` bit 1 okundukça temizleniyor.** Şartname bayrağı "mevcut"
     sayıyordu ama yoktu. "Son yoklamadan beri değişti" anlamı seçildi: aynı
     fare durumunu yeniden yazmak bayrağı kaldırmaz, okumak temizler.

109. **Girdi aygıtları `src/cevre/girdi.rs`'e toplandı.** Fare `mod.rs`
     içindeydi; klavye eklenince ikisi de "dışarıdan sürülen, programa salt
     okunur aygıt" tanımına girdiği için tek modülde birleştiler.

110. **Testler `src/grafik_testleri.rs` içinde kaldı.** Şartname
     `tests/masa_testleri.rs` öneriyordu; masaüstü testleri `Cpu`'nun
     çerçeve tamponuna ve çalışma alanına doğrudan bakıyor, bu da `crate::`
     içi erişim istiyor. Ayrı bir entegrasyon hedefi için bu erişimlerin
     tamamını yayımlamak gerekirdi.

111. **İmleç yanıp sönme koşulu ters yazılmıştı.** Guard'ın `!koşul`
     çalıştığını atlayıp `== 0` yazmıştım; imleç hiç görünmüyordu. Testler
     yalnızca metni sınıyordu, kareyi metne dökünce görüldü. Artık
     `masa_metin_imleci_odakta_yanip_soner` testi imlecin hem göründüğü hem
     söndüğü kareleri sınıyor.

112. **Şartnamedeki paketli komut sabitleri kullanılmadı.** Verilen
     `0x32398679` gibi değerler ne düşük-önce ne yüksek-önce 7 bitlik
     paketlemeyle uyuşuyordu (beşinin de eleme sonucu "eşleşmiyor"). Sabit
     elle yazılmak yerine `("yard" as pack) as cell` ile derleyiciye
     hesaplatıldı: böylece karşılaştırılan değer, `ciz_paket`'in ekrana bastığı
     düzenle tanım gereği aynı kalıyor.

113. **`as` dilin en gevşek işlecidir.** `ad != ("yard" as pack) as cell`
     ifadesi `(ad != pack) as cell` diye ayrıştı ve "cell ile pack
     birleştirilemez" hatası verdi. Çözüm dilde değil çağrı yerinde: sabit
     `(("yard" as pack) as cell)` diye çift parantezlenir. Öncelik tablosu
     `&`'in `==`'den gevşek olmasıyla birlikte README'nin dil bölümünde durur.

114. **Pencere kaydı 16'dan 32 sözcüğe çıktı.** Terminalin üç geçmiş
     satırı pencere başına 15 sözcük daha istiyordu. Adımı 2'nin kuvveti
     tutmak `id * 32` çarpımını tek kaydırmaya indiriyor; ara değer için
     yuva açmayan bir çarpım, pencere bütçesi 8 yuva olan bir mimaride
     bedava değildir.

115. **Konsol yankısı çıktıdan önce kaydırılıyor.** `konsol_komut_calistir`
     önce kaydırıp girdiyi SATIR3'e kopyalar, komut çıktısını yazarken bir kez
     daha kaydırır. Alternatif (yankıyı hiç basmamak) üç satırlık geçmişte bir
     satır kazandırırdı ama kullanıcı hangi komutun hangi sonucu ürettiğini
     göremezdi.

116. **Tanınmayan komut sessiz kalmıyor.** `BILINMEYEN` yazmak bir satır
     harcıyor; sessizlik ise "tuş kaydedilmedi mi, komut mu bilinmiyor"
     sorusunu ayırt edilemez bırakıyordu.

117. **Küçük harfler büyük harf glifine düşürüldü.** 4×6 hücrede iki ayrı
     alfabe font tablosunu ikiye katlardı ve bu boyutta ayrı ayrı okunamazlardı.
     Düşürme yalnızca çizimde olur: `+10` sözcüğünde `topl` küçük harfle
     durur, dolayısıyla komut sabitleriyle karşılaştırma bozulmaz.

118. **`komut_topla` satırı yazmadan önce sıfırlıyor.** `satir_glif_yaz`
     yuvaya OR'lar; SATIR3'te duran komut yankısı (örn. `topl 3 4 xxxx`)
     hane yuvasını kirletip sonucu bozabilirdi. Çözüm beş sözcüklük bir
     `satir_temizle` — beş YAZ komutu, hatanın bedeline göre ücretsiz.

119. **Enter yalnızca konsol kipinde komut çalıştırıyor.** Düz metin
     kutusunda Enter'ın hiçbir anlamı yok, dolayısıyla yok sayılır.
     `masa_ozel_tuslar_metne_girmez` testi bu yüzden pencere 0'a taşındı:
     terminalde aynı tuş dizisi artık — doğru olarak — komut çalıştırıyor.

120. **`kos` komutu ana döngüye ertelendi.** Şartname komutu klavye
     işleyicisinden çağırmayı ima ediyordu; ölçüm bunu çürüttü. O zincir
     (`main → klavyeyi_isle → pencere_tus_isle → konsol_komut_calistir →
     komut_kos`) trambolin anında pencereyi tamamen doldurdu (derinlik 8) ve
     `collatz_opt` 7138 sözcük döktü. `ws[141]` bekleyen komutu tutar, ana
     döngü çalıştırır; derinlik 3'e indi ve dökülme sıfırlandı.

121. **Sektör tamponu ayrı bir `alloc` değil.** Şartname
     `alloc disk_tampon[64] in @data` diyordu. İkinci bir taban adresi çağrı
     zinciri boyunca argüman olarak taşınırdı ve her akışta bir yuva daha
     tutardı; tampon çalışma alanının kuyruğuna (`ws[208..271]`) alındı.

122. **Girdi ve dizin paketlemesi ters; sözcük çevrilerek karşılaştırılıyor.**
     Girdi satırında glif *i* `7*i` bitinden başlar, disk kök dizininde ilk
     glif en yüksek bitlerdedir. Şartnamenin "dört sözcük doğrudan `==`"
     iddiası bu yüzden olduğu gibi tutmuyordu. `ad_sozcugu` dört glifi sabit
     maliyetle ters çevirir; arama hâlâ sözcük başına tek karşılaştırmadır.

123. **Program adı karşılaştırmadan önce büyütülüyor.** Dizin adları
     `program_adi` gereği daima büyük harftir, terminal ise zaten büyük harf
     çiziyor: `kos selam` ile `kos SELAM` arasında görünür bir fark yokken
     birinin çalışmaması yalnızca kafa karıştırırdı.

124. **Şartnamenin `kos ` sabiti de kullanılmadı.** Verilen `0x103E_5F6B`,
     şartnamenin kendi formülünün (`'k' | 'o'<<7 | 's'<<14 | ' '<<21`)
     sonucuyla uyuşmuyor. Karar 112'deki gibi sabit derleyiciye
     hesaplatıldı: `("kos " as pack) as cell`.

125. **Özet satırı sabit alanlı ve sözcük hizalı.** Şartnamenin
     `"TAMAM DOK:0 K:1008K"` biçimi değişken genişlikte ve sabit alanlı
     hâlinde 20 glifi aşıyordu. Satır `TAMAM D:` + dört hane + `  K:` + dört
     hane olarak kuruldu: her dört gliflik sözcük ya düz metin ya da dört
     hanedir, dolayısıyla `satir_glif_yaz`'ın OR'ladığı yuvalar temiz kalır ve
     test tam eşitlikle sınayabilir.

126. **Yardım iki satıra yayıldı.** Altı komut 20 glife sığmıyordu. Yankı bir
     satır daha yukarı kayar; üç satırlık geçmişte yardım metni yankıdan daha
     değerlidir.

127. **DMA bekleme döngüsü yazılmadı.** Şartname
     `loop @io[0xFE13] == 1 => yield () [: end :]` öneriyordu. Denetleyici
     aktarımı `DISK_KOMUT` yazmasının içinde bitirir, `DISK_DURUM` hiçbir
     zaman MEŞGUL okunmaz; üstelik `.flow` içinde gövdesi `yield ()` olan bir
     döngü beklemez, akıştan döner.

128. **Maske ROM `0x7FFF_0000`'a konulamadı.** `ATLA`, `CAGIR` ve koşullu
     dallanmalar hedefi 22 bitlik mutlak kod ofseti olarak taşır; oradaki bir
     yordam ne döngü kurabilir ne koşul sınayabilirdi, IPL'in ikisi de gerek.
     ROM kod bölgesinin son 128 sözcüğüne (`0x4000_FF80`) yerleşti. Şartnamenin
     asıl gerekçesi — "DMA çalışan kodu ezemesin" — daha güçlü karşılandı: ROM
     aralığı donanımda yazılamaz, `KOD_YAZMA_IZNI` açıkken bile.

129. **ROM 24 değil 76 sözcük.** Şartnamenin yedi adımı bu komut kümesinde 24
     sözcüğe sığmıyor: yığın makinesinde her MMIO yazması bir `YUKLE` + `YAZ` +
     `AT` üçlüsü ister ve iki DMA döngüsü var. Aralık 128 sözcüğe ayrıldı;
     `rom_sinira_sigar` testi sınırı bekçiliyor.

130. **Dizin kaydı 8'den 16 sözcüğe çıktı.** Özerk açılış işletim sisteminin
     **veri** görüntüsünü de istiyor: kod yüklense bile `__arena_ptr` ve
     `__cerceve_ptr` sıfır kalınca masaüstü ilk `alloc`'ta çalışma alanını
     adres 0'a açıyor ve makine hiç sonlanmıyordu (ölçüldü: 200 milyon komut,
     sonlanma yok). 8 sözcüklük kayıtta boş alan yoktu. Bedeli kök dizinin 8
     yerine 4 program taşıması; maske ROM'un baktığı `@data[0x1007]` yeri
     değişmedi, çünkü kayıt 0 her iki düzende de tamponun başındadır.

131. **Bayraklar `+7`'nin alt bitlerinde, yükleme ofseti üstünde.** Şartname
     `+7`'yi "rezerve" sayıp bayraklara veriyordu, ama karar 100'de o sözcük
     yükleme ofsetine tahsis edilmişti ve yükleyicinin ona ihtiyacı var.
     İkisi aynı sözcüğü paylaşıyor: bayraklar alta konuldu ki ROM'un
     `& 0x01` sınaması şartnamedeki gibi kalsın, 22 bitlik ofset de 8 bit
     kaydırılınca 30 bite sığıyor.

132. **Veri görüntüsü yalnızca önyükleme kaydı için taşınıyor.** Kabuğun
     altında koşan bir konuğun verisi yüklenseydi ana bilgisayarın arena ve
     çerçeve işaretçilerini ezerdi — `--veriyi-atla` tam olarak bunun için
     vardı. Önyükleme kaydının devralacağı kimse olmadığı için onun verisi her
     hâlükârda yazılır.

133. **Giriş ofseti önyükleme kaydında 0 olmak zorunda.** ROM `ATLA 0` ile
     devreder: `ATLA` hedefi gömülü bir sabittir ve maske ROM'u kendini
     yamalayamaz (`kod_cagir`'ın trambolin numarası burada işlemez).
     `disk-olustur --boot` bunu üretim anında `ImajHatasi::OnyuklemeGirisi`
     ile reddeder — çalışma anında sessizce yanlış yere atlamaktansa.

134. **Ölümcül önyükleme hataları MMIO ile bildiriliyor.** ROM sıradan koddur
     ve keyfi bir tuzak üretemez. `ONYUKLEME_HATASI` (`0xFE16`) yazmacına 1 ya
     da 2 yazmak `CpuTrap::NoBootDevice` / `CpuTrap::NonBootableDisk` üretir.
     Alternatif — yeni bir "hata çıkışı" komutu — komut kümesini önyükleme
     ayrıntısıyla kirletirdi.

135. **ROM pencereyi boşaltarak devrediyor.** Bırakılan her yuva işletim
     sisteminin yuvasından çalınır ve masaüstünün `kos` komutu tabanda 4
     yuvadan azını bırakma sözü veriyor (karar 120). İki DMA döngüsünün
     dalları farklı derinliklerde bitiyordu; ortak buluşma noktası
     eklenerek her yol `d0` ile `ATLA`'ya varıyor.

136. **Şartnamenin opcode tablosu kullanılmadı.** Verilen değerler
     (`YUKLE 0x02`, `TOPLA 0x05`, `DON 0x03`…) bu mimarininkiler değil;
     gerçekte `YUKLE 0x30`, `TOP 0x08`, `DON 0x2E` ve opcode alanı bit 25'ten
     başlıyor. Üretilen sözcükler `montaj::i/m/r` kodlayıcılarıyla test içinde
     birebir karşılaştırılıyor, böylece iki uygulama birbirini doğruluyor.

137. **Sonuç `Y0`'da değil `ws[296]`'da dönüyor.** Trambolinin sözleşmesi
     "pencereyi bulduğun gibi bırak"tır: `kod_cagir` çağrı yerinde yalnızca
     argümanı tükettiğini varsayar. `Y0`'da bırakılan bir değer çağıranın
     çerçeve modelini bir yuva kaydırır ve sonraki her değişken erişimini
     bozardı. Üretilen kod sonucu bir bellek hücresine yazıp pencereyi
     boşaltarak dönüyor.

138. **Kod tamponu pencere kaydının içinde değil.** Şartname iki satırı
     kayda, iki satırı bir uzantıya koymayı öneriyordu. Dört satır 20 sözcük
     tutuyor, kayıtta ise 11 sözcük boş. Bitişik tek blok (`ws[272..291]`)
     satır tabanını `272 + s*5` gibi tek çarpmaya indiriyor ve her erişimden
     bir dallanmayı kaldırıyor.

139. **`DURUM_KODU` `+16`'ya değil `+31`'e kondu.** `+16` zaten pencerenin
     kipiydi (terminal/düzenleyici ayrımı oradan yapılıyor); şartname o
     sözcüğü boş sanıyordu.

140. **Kod haritası yukarı kaydı.** Düzenleyici masaüstünü 6696'dan 9694
     sözcüğe çıkardı ve konukların eski yükleme alanı (`0x2000`) çekirdeğin
     ortasına düştü. Konuklar `0x4000`'e, canlı kod `0x5000`'e taşındı;
     `komut_kos`'un yükleme ofseti denetimi de `>= 0x4000` oldu.

141. **Font işleç glifleriyle genişletildi.** `~ + - * /` tabloda yoktu ve
     düzenleyicideki kod ekranda `CELL A   20` diye görünüyordu — okunamayan
     bir kaynak, düzenlenemeyen bir kaynaktır. Tablo 39..43 indekslerini
     kazandı; mikro-VM hücreleri bu yüzden çalışma alanının sonuna taşındı.

142. **Yazma "üstüne yazma".** Araya sokuşturma (insert) satırın kalanını
     kaydırmayı gerektirirdi; 20 gliflik bir satırda getirisi maliyetini
     karşılamıyor. Geri silme de simetrik davranıp satırı imleçten kırpar.

143. **ASCII olmayan tuşlar denetim kodlarına eşlendi.** Kuyruk 7 bitlik glif
     taşır; `F5` ve ok tuşlarının ASCII karşılığı yok. Yazdırılabilir aralığın
     (32..126) altında, sistemde başka anlamı olmayan kodlar seçildi (5, 17,
     18, 19, 20) — böylece klavye yolu tek tipli kaldı, ikinci bir olay
     kanalı açılmadı.

144. **Ağ kartı kendi başına dışarı bağlanmıyor.** Şartname HTTP/Gemini'den
     veri çekmeyi tarif ediyordu; donanım tamamlandı ama taşıma katmanı
     `AgTasiyici` arayüzünün arkasına alındı. İki gerekçe: çekirdek
     bağımlılıksızdır (gerçek bir HTTP istemcisi DNS + TLS + zaman aşımı taşır)
     ve şartnamenin kendisi bütün testleri mock üzerinden tanımlıyor —
     öykünücü testleri koşarken kendiliğinden dışarı bağlantı açmamalı.
     Taşıyıcı takılı değilken istek `503` döner.

145. **Taşıma politikası işletim sisteminin kararı değil.** `masa.flow`
     `WNIC_KONTROL`'e hiç dokunmuyor: mock modunu ve IRQ iznini makineyi kuran
     taraf (test, ya da gerçek bir firmware) kuruyor. İlk taslakta
     `masa_baslat` mock modunu açıyordu; bu, işletim sistemine ait olmayan bir
     kararı koda gömmek olurdu.

146. **Ağ DMA'sında sınır aşımı tuzak, diskte yumuşak hata.** İkisi de aynı
     `dma_yaz` yolundan geçiyor ama sonucu farklı yorumluyorlar: çıkarılabilir
     bir aygıtın okuma hatası beklenen bir olaydır ve `DISK_HATA` ile
     bildirilir; DMA hedefinin bellek dışına düşmesi ise program hatasıdır ve
     `FaultKind::OutOfRange` üretir. `dma_yaz` bu yüzden `bool` yerine yumuşak
     hatanın **türünü** döndürüyor.

147. **Kapasite aşımında kısmi aktarım yok.** Gövde `WNIC_UZUNLUK`'u aşarsa
     tampona tek sözcük bile yazılmaz; yalnızca `HATA` biti ve `413` kurulur.
     Disk DMA'sıyla aynı ilke: yarım yazılmış bir tampon, hiç yazılmamış bir
     tampondan beterdir.

148. **`MESGUL` biti tanımlı ama gözlemlenemez.** Aktarım `WNIC_KOMUT`
     yazmasının içinde bitiyor (disk denetleyicisiyle aynı model), dolayısıyla
     yoklama döngüleri doğru çalışır ama biti hiç görmez. Şartnamenin önerdiği
     `loop (@io[0xFE21] & 1) == 1 => yield () [: end :]` üstelik `.flow`'da
     beklemez, akıştan döner — sürücüye yazılmadı.

149. **Ağ tamponu disk tamponuyla ortak.** `ws[208..271]` ikisi tarafından da
     kullanılıyor: her ikisi de yalnızca kendi komutu sürerken canlı, ikinci
     bir 64 sözcüklük alan boşuna dururdu.

150. **ASCII olmayan baytlar gövdeden düşürülüyor.** Paket 7 bitlik glif
     taşır; UTF-8'in çok baytlı dizileri bu düzende anlamsız olurdu.
     Alternatif (baytı ikiye bölmek) 8 bitlik oktet akışını mimariye geri
     sokardı — kartın var oluş sebebi tam olarak bunu engellemek.

151. **Gerçek taşıyıcı `std::net` ile yazıldı.** Karar 144'te açılan
     `AgTasiyici` seamine bağımlılıksız bir HTTP/1.0 sürücüsü kondu:
     `TcpStream::connect_timeout` + kısa zaman aşımları. Böylece
     `--no-default-features --lib` derlemesi bozulmadı ve öykünücü tek iş
     parçacıklı, deterministik kaldı.

152. **HTTP/1.0 + `Connection: close`.** HTTP/1.1'in `chunked` gövde
     kodlaması ve kalıcı bağlantıları, gövdenin nerede bittiğini anlamak için
     ayrı bir durum makinesi ister. 1.0'da "dosyanın sonu" ile "gövdenin
     sonu" aynı şeydir; `read_to_end` yeter.

153. **Ağ erişimi `--ag` bayrağının arkasında.** Bayrak verilmedikçe taşıyıcı
     takılmaz ve WNIC `503` döner. Bir öykünücü, kullanıcı açıkça istemeden
     dışarı bağlantı açmamalı; testler de bu sayede determinist kalıyor.

154. **`gemini://` düz TCP konuşuyor.** Standart Gemini TLS zorunlu kılar;
     çekirdeğe TLS eklemek yüzlerce satırlık bir bağımlılık demekti.
     Şartnamenin ikinci rotası seçildi: yerel, TLS'siz sahte kapsül. İki
     haneli Gemini kodu terminalin üç haneli alanına ×10 ile ölçekleniyor
     (`20` → `200`, `51` → `510`), böylece başarı kodları görsel olarak
     HTTP'ninkilerle hizalı kalıyor.

155. **Zaman aşımına uğrayan okuma kısmi gövdeyi döndürüyor.** `Connection:
     close` protokolünde yarım okunmuş bir yanıt da anlamlı bir gövdedir;
     elde ne varsa onunla devam etmek, hiç veri vermemekten iyidir. Bağlantı
     hiç kurulamadıysa `504` döner.

156. **Gövde 64 KiB'de kesiliyor.** Sonsuz bir akış öykünücünün belleğini
     doldurabilirdi; WNIC'in kendi kapasite denetimi (`413`) bunun üstüne
     biner.

157. **Terminaldeki URL kendi tamponuna kopyalanıyor.** İlk sürüm adresi
     doğrudan `GIRDI_PACK`'ten veriyordu. Girdi satırı tam 20 glifken
     `+11..+14`'ün ardında sonlandırıcı sıfır kalmıyor ve donanım bir sonraki
     sözcüğü — `IMLEC_SAYAC`'ı — adrese katıyordu; test bunu
     `"HTTP://ceky.org/\u{2}"` diye yakaladı. Dört sözcük artık `ws[297..301]`
     tamponuna kopyalanıp açıkça sonlandırılıyor. Aynı sınır belgelendi:
     terminalden verilebilecek en uzun adres 16 gliftir.

158. **Sektör 0 hibrit yapıldı, ROM'a dokunulmadı.** Maske ROM
     `@data[0x1004..0x100A]` okumalarıyla silikondadır. İlk 16 sözcük olduğu
     gibi korundu, CekyFS başlığı `+16`'dan başlatıldı. Alternatif — ROM'u
     değiştirmek — donanımı yazılım uğruna değiştirmek olurdu.

159. **Önyükleme programı hem ardışık hem zincirli.** ROM basit bir `lba + i`
     döngüsüyle okur, C-FAT takip edemez; işletim sistemi ise onu kök dizinde
     normal bir dosya olarak görür. Ayırıcı bu yüzden önyükleme uzamını
     parçalanma zorlaması altında bile ardışık ayırır. Çelişki yok: ardışık
     bir dosyanın zinciri de ardışıktır.

160. **Yükleme ve giriş ofseti dizin kaydına girdi.** Şartname `+7`'yi
     "damga/sağlama toplamı" için ayırıyordu. Yükleyici o alan olmadan
     çalışamaz: programın kod bölgesindeki adresi ve giriş noktası bir yere
     yazılmak zorunda. `+6` bayraklarla yükleme ofsetini paylaşıyor (karar
     131'deki bölüşümün aynısı), `+7` giriş ofseti oldu. Damga henüz
     kimsenin ihtiyacı değil.

161. **Kök dizin artık dört kayıtla sınırlı değil.** Eski düz dizin sektör
     0'a sığan dört kayıttı. CekyFS'te kök dizin bir **dosyadır**: zinciri
     uzadıkça kayıt sayısı da uzar. Test yirmi kaydı üç sektöre yayıp
     doğruluyor.

162. **Sürücü tek tampon kullanıyor — ve bu bir hataya mal oldu.** Dizin
     taraması bittikten sonra aynı 64 sözcüklük tampon C-FAT önbelleği olur;
     ikinci bir tampon çalışma alanını boşuna büyütürdü. Ama önbellek
     "yüklü" derken tamponda dizin verisi durabiliyor: kabuğun `ls` komutu
     sonsuz döngüye girdi ve süperbloğu dizin sanıp listeledi. Kural artık
     açık: tamponun üzerine yazan her yol `onbellek[0]`'ı sıfırlar.

163. **`ad_coz` 17 sözcük yazıyor.** Kabuğun çalışma alanında C-FAT durum
     hücrelerini ad çözme tamponunun hemen ardına koymuştum; ilk ad çözümü
     onları eziyordu. Hücreler `ws[201..203]`'e taşındı ve tamponun gerçek
     boyu yorumda yazıldı.

164. **Parçalanma testlerde varsayılan.** `--delik n` ayırıcıyı her *n*.
     sektörü atlamaya zorlar. Bütün disk testleri bu kipte koşuyor: sürücü
     zinciri gerçekten takip etmek zorunda kalsın diye. Ardışık yerleşimle
     sınamak, zincir mantığını hiç çalıştırmadan "geçti" derdi.

165. **Eski düz biçim silinmedi.** `ornekler/yukleyici_os.ceky` sektör
     0'daki düz dizini montaj diliyle okuyan pedagojik bir yükleyici;
     CekyFS'in hibrit sektör 0'ı o kaydı zaten koruduğu için ikisi aynı
     diskte yan yana yaşayabiliyor. `disk_imaji.rs` bu yüzden duruyor ve
     başlığında "eski biçim" olarak işaretli.

166. **Zamanlayıcı üç yazmaca ayrıldı, eskisi takma ad oldu.**
     `ZAMANLAYICI_ESIK` (`0xFE05`) denetimi, periyodu ve sayacı tek yazmaçta
     birleştiriyordu. Ön alımlı çekirdek üçünü ayrı ister: periyodu unutmadan
     durdurmak (kritik bölge), kesme üretmeden saydırmak (yoklamalı ölçüm),
     sayacı doğrudan kurmak (dilimi uzatmak). `0xFE05` yeni blok üzerinde
     çalışan bir uyumluluk takma adı olarak kaldı ve `TAHLIYE` bitini
     korur — zaman dilimini değiştirmek tahliye tercihini düşürmemeli.

167. **Pencere tahliyesi bir bit, varsayılan kapalı.** Şartname tahliyeyi
     zamanlayıcı kesmesinin ayrılmaz parçası olarak anlatıyordu. Koşulsuz
     yapmak, kesilen görevin penceresini okuyan her yordamı sessizce bozardı —
     `SISTEM` yazılım kesmesi argümanlarını tam oradan alıyor. Tahliye bu
     yüzden `ZAMANLAYICI_KONTROL` bit 2'ye bağlandı ve yalnızca IRQ0
     gönderiminde uygulanıyor: ön alımın kaynağı odur ve tahliyeye ihtiyacı
     olan tek yordam çizelgeleyicidir.

168. **Dökülme `__cerceve_ptr`'a değil kesme çerçevesine yapılıyor.**
     Şartname donanımın pencereleri görevin `__cerceve_ptr` adresine
     dökmesini istiyordu. Bu mimaride dökülme alanı zaten küresel ve sabittir
     (`0xF000`); kesmeye dallanırken çerçeve onun tamamının kopyasını alır ve
     `BAGLAM_KAYDET` birkaç komut sonra hepsini görevin TCB'sine yazar. Aynı
     sonuç, ikinci bir adres yolu açmadan.

169. **`0xFE0E`/`0xFE0F` salt okunur pencere oldu, dönüş kapısı değil.**
     Şartnamedeki çizelgeleyici `ATLA @io[0xFE0E]` ile geri dönüyordu. Burada
     dönüş `KDON`'dur ve o, `SK` ile birlikte pencereyi, dökülme yığınını ve
     dönüş yığınını da geri yükler — `ATLA` yalnızca `SK`'yi taşırdı. İki
     yazmaç yine de eklendi ama izleme için: kesilen görevin `SK`'si, önceki
     `IE`'si, tahliye edilip edilmediği ve kesildiği andaki derinlik.

170. **Dile `kesme <n>` bildirimi eklendi.** Bir kesme yordamı `flow` olarak
     yazılamıyordu: `DON` ile değil `KDON` ile bitmeli, çağrılabilir
     olmamalı ve vektör hücresine adresi yazılmalı. Üçü de derleyicinin işi.
     Ayrı bir bildirim, `@data` çerçevesi açmayı da derleme zamanında
     yasaklamayı mümkün kıldı.

171. **Kesme yordamı çerçeve açamaz.** Prolog kesilen görevin çerçeve yığınına
     biner ama `KDON`'dan önce epilog çalışmaz; açılan çerçeve sonsuza dek
     sızardı. Yerelleri sekiz yuvaya sığmayan yordam derleme hatasıdır ve
     hata mesajı işi bir `flow`a taşımayı söyler. Çizelgeleyici tam olarak
     böyle bölündü: kaydetme ve yükleme yordamda, seçim ayrı bir akışta.

172. **Bağlam geçişinin iki yarısı arasına yalnızca çerçeveye dokunmayan
     çağrı girebilir.** Çizelgeleyici `__cerceve_ptr`'ı kesilen görevin
     değerinden seçilen görevinkine çevirir. Arada çağrılan bir akışın prologu
     bir yığında, epilogu başka bir yığında çalışsaydı yanlış görevin
     tabanından okurdu. Kaydetme (1) ve yükleme (3) bu yüzden yordamın
     kendisinde; ortadaki `cizelge_sec` yalnızca aktif PID'i değiştirir.

173. **`akis_adresi(ad)` gömülü akışı eklendi.** Bir görevin girişi kod
     adresidir ve dilde kod adresi bir değer değildi — `CAGIR`/`ATLA` hedefi
     komuta gömülüdür. `kod_cagir` zaten böyle bir adresi çalışma zamanında
     bekliyordu; onu üretecek ilkel eksikti. Adres, trambolinde olduğu gibi
     bir veri sözcüğüne konur: `YUKLE` sabiti 22 bittir, kod adresi sığmaz.

174. **Görevin bitişi bir tuzaktır.** Görevin dönüş yığını boş başlatılır;
     en dış çerçevesinden döndüğünde `DON` boş yığına düşer. Alternatif,
     yığına bir "çıkış tıkacının" adresini koymaktı — ama o adres yine dilde
     ifade edilemiyordu. `ReturnStackUnderflow`'a vektör 5 verildi; kurulu
     değilken davranış hiç değişmiyor, kurulduğunda "görev bitti" oluyor.

175. **Zaman dilimi 1000 komutun altına inemez.** İlk denemede 50 verildi ve
     makine kilitlendi: o sürümde ölçülen bağlam geçişi 208 komut, dilim ondan kısa
     olunca IRQ0 çizelgeleyicinin içinde yeniden kalkıyor ve hiçbir görev tek
     komut yürütemiyor. `gorev_on_alim_ac` periyodu sessizce alttan kırpar —
     hatayı bildirecek bir yol yok, kilitlenmek ise en kötü sonuç.

176. **Zamanlayıcıyı durdurmak biriken IRQ0'ı da düşürür.** Sayaç kesme
     yordamı çalışırken de ilerler ve `IE` kapalıyken kalkan hat latch'lenir.
     "Zamanlayıcıyı kapattım" diyen yordam bu yüzden bir kesme daha alıyordu;
     testte tam beş kesme beklenirken altı sayıldı. Durdurma artık hattı da
     temizliyor.

177. **Görev başına muhasebe yazılımda yapıldı.** Donanımda tek komut ve tek
     dökülme sayacı var; ikisi de kimin adına saydığını bilmiyor. Ön alımdan
     sonra masaüstünün özet satırı konuğun yükü yerine geçen süreyi ölçmeye
     başladı (`D:9042`). Çizelgeleyici artık her geçişte iki sayacın artışını
     kesilen görevin bloğunda biriktiriyor; `K` ve `D` yeniden konuğun kendi
     payı. Serbest koşan `0xFE03` kullanılıyor ki `bilg` komutunun okuduğu
     `SAYAC_KOMUT` bozulmasın.

178. **Konuğa taban pencere vergisi kalktı.** Trambolinden girilen konuk
     pencerede çağıranın üç yuvasını buluyordu; `--taban-pencere 4` bu yüzden
     vardı. Görev olarak başlatılan konuk `KDON` ile ve tahliye edilmiş
     pencereyle giriyor: derinlik 0. `selam.flow` işbirlikçi sürümde
     döküldüğü hâlde artık hiç dökülmüyor ve bayrak konuklar için
     gereksizleşti. İlgili test "en fazla 4" yerine "tam 0" diyor artık.

179. **Ekran kilidi zorlayıcı değil kurumsal.** İşlemcide kullanıcı/denetçi
     ayrımı yok; bir konuğun VPU yazmaçlarına yazması engellenemez. Zorlayıcı
     koruma için komut kümesine ayrıcalık seviyesi eklemek gerekirdi — ayrı
     ve büyük bir iş. Sözleşme bu yüzden kural olarak yazıldı: ekranı çizen
     tek süreç PID 0'dır, başkası posta kutusuna zarf bırakır (o sürümde
     `kutuphane/mesaj.flow` halkası, karar 209'dan sonra `kutuphane/ipc.flow`).
     Kuyruk dolu olduğunda beklemek de yasak: konuk beklerken masaüstü de
     bekleyemez.

180. **Ön alım yalnızca konuk koşarken açık.** Masaüstü tek başınayken
     zamanlayıcı susuyor. Böylece konuksuz davranış bit birebir eskisiyle
     aynı kalıyor, çizelgeleyicinin bedeli hiç ödenmiyor ve mevcut otuz
     masaüstü testi zamanlamadan etkilenmiyor.

181. **RTL çekirdeği ön alımı destekliyor.** Kayıt ilk yazıldığında
     `donanim/cekirdek.v` kesme birimini hiç içermiyordu; bring-up
     gerekçesi "`.flow` programları kesme kullanmaz" idi ve ön alım o
     gerekçeyi düşürdü. Birim sonradan eklendi: `IE`, IRQ0 gönderimi,
     zamanlayıcı bloğu, tam tahliye, `KDON`, `SISTEM`, vektör 5 ve bağlam
     serileştirme. `coklu_gorev` artık RTL'de de koşuyor — 174 476 komut,
     141 bayt, altın modelle bit-tam aynı (kararlar 182-188).

182. **RTL zamanlayıcısı çevrim değil komut sayıyor.** Çevrim tabanlı bir
     sayaç eşdeğerliği imkânsız kılardı: aynı program öykünücüde ve RTL'de
     farklı çevrim sayısında koşar, dolayısıyla farklı komutta kesilirdi.
     `komut_bitti` darbesi çekirdekten gelir. Ölçüm bunu doğruluyor: 3
     çevrimlik bellek gecikmesiyle `coklu_gorev` 1 069 022 yerine 1 633 190
     çevrim sürüyor ama **aynı 174 476 komutu** yürütüyor ve aynı baytları
     basıyor.

183. **RTL'de dökülme ve dönüş yığını kopyalanmıyor, taşınıyor.** Öykünücünün
     kesme çerçevesi ikisini de bir `Vec`'e kopyalar; RTL'de 256 dönüş +
     3 584 dökülme sözcüğü için gölge yazmaç yok. İkisi de bir taban
     göstergesiyle yeniden konumlandırılıyor — tahliyede `taban += sayac`,
     `KDON`'da geri. Kesme yordamı kesilen görevin verisinin üstüne değil
     ardına yazıyor; kopyalama sıfır. Görünür tek fark, yordam koşarken
     dökülme kapasitesinin kesilen görevin işgali kadar az olması. Fiziksel
     gerçeğe öykünücüden daha yakın.

184. **RTL'de kesme çerçevesi tek derinlik.** Öykünücü 32 çerçeve yığar;
     RTL'de bir tane var ve iç içe kesme tuzak üretiyor. Gerekçe ölçüm: IRQ
     gönderimi `IE`'yi kapattığı için iç içe kesme yalnızca yordam içinden
     `SISTEM` veya vektör 5 ile olabilir ve çizelgeleyici ikisini de yapmaz.
     Gerçek bir yığın RAM'e serileştirme ister — `BAGLAM_KAYDET` altyapısı
     zaten orada, iş bir sonraki adıma bırakıldı.

185. **`BAGLAM_YUKLE` yığınları hemen taşımıyor.** Yükleme dökülme ve dönüş
     sözcüklerini o an kopyalasaydı, kesme yordamının kendi bölgesini ezerdi
     (yeni görevin yığını eskisinden büyük olabilir). RTL onları `KDON`
     sırasında getiriyor, yordamın durumu zaten atılırken. Bedeli bir
     sınırdır: `BAGLAM_YUKLE`'den sonra `BAGLAM_KAYDET` tanımsız.
     Çizelgeleyici zaten önce kaydedip sonra yüklüyor.

186. **Tahliye biti şartnamede yanlış adresteydi.** Verilen plan
     `tam_tahliye_izni`'ni `0xFE00` bit 2'ye koyuyordu; `0xFE00` bu
     mimaride UART verici yazmacıdır ve planın kendi başlığı biti
     `ZAMANLAYICI_KONTROL` altında sayıyordu. Öykünücüdeki yer esas alındı:
     `0xFE50` bit 2.

187. **`KESME_SK`/`KESME_BAYRAK` çekirdek yazmacı değil, çerçeve penceresi.**
     Plan bu ikisini "çekirdek tarafından yazılan MMIO hücreleri" diye
     tarifliyordu. Öykünücüde ikisi de kesme yığınının tepesindeki çerçeveye
     bakan salt okunur görünümlerdir ve çerçeve yokken 0 döner. RTL de öyle
     yapıldı: `bellek.v` değeri çekirdekten tel üzerinden okuyor. Aradaki
     fark gözlemlenebilir — `KDON`'dan sonra hücre 0'a dönmeli, mandal
     olsaydı eski değeri tutardı. `donanim/tb/kesme.flow` bunu sınıyor.

188. **Pin seviyesinde ayrı bir testbench yazıldı.** Çıktı eşitliği "doğru
     sonuç" der; bir çizelgeleyici kesme hiç gönderilmeden de tesadüfen
     doğru çıktıyı üretebilirdi. `coklu_gorev_tb.v` yolu sınıyor: gönderim
     sayısı, her gönderimde vektör 16'nın dolaylı okunması, `BAGLAM_KAYDET`/
     `BAGLAM_YUKLE` çağrıları, iki vektör 5 (görev bitişi) ve tahliyeli her
     gönderimde yordamın **derinlik 0'da** uyanması — 67 ölçüm, 0 ihlal.

189. **`ENGEL_ARG` ve `BEKLEME_KODU` şartnamedeki ofsetlere konmadı.**
     Şartname ikisini `+112` ve `+113`'e koyuyor ve bloğu 114 sözcük
     sayıyordu; o iki ofset burada `DURUM` ve `__cerceve_ptr` tarafından
     tutuluyor — ikisi de çalışan kodun temeli. Yeni alanlar bloğun zaten
     rezerve olan son iki sözcüğüne (`+118`, `+119`) yerleşti; blok 120
     sözcük kaldı ve masaüstü ile testler yeniden numaralanmadı.

190. **`KOSUYOR` ayrı bir durum oldu.** Koşan görevi `HAZIR` bırakmak daha
     ucuzdu ama "hangi görev şu an işlemcide" sorusunun cevabı yalnızca
     `AKTIF_PID`'de kalırdı. Ayrı durum, arama döngüsünü de basitleştiriyor:
     koşan görev başta `HAZIR`'a çevriliyor, dolayısıyla "tek koşabilir görev
     kaldı" hâli özel bir dal istemiyor — arama tam tur atıp ona dönüyor.

191. **Erken bağlam geçişi için yeni komut eklenmedi.** `gorev_birak`
     zamanlayıcı sayacını (`0xFE52`) 1'e çekiyor; bir sonraki komutta IRQ0
     kalkıyor ve var olan ön alım yolu işliyor. Ayrı bir "çizelgele" komutu
     ISA'ya bir opcode, RTL'e bir durum daha eklerdi. Bedeli bir sınırdır:
     ön alım kapalıyken çekilme etkisizdir ve görev bir sonraki `IRQ0`'a
     kadar koşmaya devam eder.

192. **Bekleyen görev sayısı ayrı bir sayaçta tutuluyor.** Uyandırma taraması
     `O(görev)`; her bağlam geçişinde koşsaydı hiç kimse beklemezken bile
     bedeli ödenirdi. `cek[12]` bekleyen sayısıdır ve sıfırken döngü
     kurulmaz. Değişmez kural dar: sayaç yalnızca `gorev_blokla` (artırır) ve
     uyandıran yollar (azaltır) tarafından değişir, bir görev bloklu duruma
     yalnızca `gorev_blokla` ile girer.

193. **Çizelgeleyici üç yerelle yazılmak zorunda kaldı.** Dördüncü yerel
     (sıranın kendisi) pencere zirvesini yediye çıkarıyor ve kesme yordamının
     iki yuvasıyla birlikte sekizi aşıyordu; çizelgeleyicinin kendisi
     dökülüyordu — ölçmeye çalıştığı şeyi bozan bir ölçüm aleti. Sıra artık
     taşınmıyor, sondaki tek bölmeyle blok adresinden geri hesaplanıyor.
     Görev tablosunun bitiş adresi de bu yüzden ayrı bir küresel: sarma
     denetimi onsuz bir çarpma, çarpma da bir yuva daha ister.

194. **Bloklama öykünücüde gecikme kazandırmıyor, yalnızca yoklamayı
     kaldırıyor.** Hem disk hem WNIC aktarımları atomiktir — komutu yazan
     komut dönmeden iş biter. `BLOKLU_DISK`/`BLOKLU_AG` görevleri bu yüzden
     bir sonraki taramada zaten hazır bulunuyor. Mekanizma gerçek donanım
     için doğru kurulmuştur; ölçülebilir kazanç `UYKU` durumundadır ve
     `ornekler/uyuyan_gorev.flow` onu gösteriyor: uykucu görev, yoğun görevin
     %8'i kadar komut yürütüyor.

195. **`IRQ4` yordamı bağlam değiştirmiyor.** Şartname "`KDON` ile doğrudan
     ağ görevine sıçra" diyordu. Tam tahliye biti `IRQ0` hattına bağlıdır
     (karar 167) ve `IRQ4`'e de uygulamak hat başına bir tahliye maskesi
     ister; tahliyesiz bir çizelgeleyici ise derin pencerede koşar. Yordam
     yalnızca görevi `HAZIR` yapıyor, seçim bir sonraki `IRQ0`'a kalıyor.
     Öykünücüde zaten yarışı çoğunlukla periyodik tarama kazanıyor: WNIC
     `IRQ4`'ü, görev daha `BLOKLU_AG` işaretlenmeden kaldırıyor.

196. **PID 0 boş görevdir ve bloklanamaz.** `gorev_blokla` onun için sessizce
     etkisiz. Alınabilseydi çalıştırılabilir hiçbir görevin kalmadığı bir
     durum oluşur ve çizelgeleyicinin `KDON` ile döneceği yer kalmazdı.
     Ayrı bir boş görev, kod adresi ve bir PID daha isterdi; masaüstü
     çekirdeği beklerken zaten girdiyi yokluyor ve ekranı tazeliyor.

197. **Görev bloğu 120'den 128 sözcüğe çıktı.** Şartname öncelik alanlarını
     "kullanılmayan `+114..+116`"ya koyuyordu; o üç hücre `__arena_ptr`,
     giriş adresi ve komut sayacı tarafından tutuluyor ve 120 sözcüklük
     blokta boş hücre kalmamıştı. 128 ikinin kuvveti olduğu için ayrıca
     kazanç: blok adresi çarpma değil kaydırma, sıra da bölme değil
     kaydırmayla geri hesaplanıyor.

198. **Şartnamenin açlık önleme modeli açlık üretiyordu.** Seçim
     `ONCELIK_ETKIN < en_iyi` ile yapılıyor ve tarama tablonun başından
     başlıyordu: sınıf 0'a tırmanan bir görev PID 0 ile berabere kalır ve
     hiçbir zaman seçilemezdi. Tarama aktif görevin bir sonrasından
     başlatıldı — eşit öncelikliler arasında sıra dönüyor ve tırmanan görev
     bir sonraki turda PID 0'dan önce görülüyor.

199. **Seçim durumu küresellerde tutuluyor.** "En iyi öncelik" ve "en iyi
     blok" yerel olsaydı `cizelge_sec` beş yerele çıkar, pencere zirvesi
     sekizi aşar ve çizelgeleyicinin kendisi dökülürdü — karar 193'te bir kez
     bu duvara toslanmıştı. `cek[13]` ve `cek[14]` bu yüzden var; şartname de
     aynı çözümü öneriyordu.

200. **Tarama artık erken çıkmıyor.** Round-robin ilk `HAZIR` görevi bulunca
     duruyordu; öncelikli seçim en küçüğü aramak zorunda, dolayısıyla tabloyu
     sonuna kadar geziyor. Maliyet bunun için ödendi: geçiş 369'dan 463
     komuta çıktı. Şartname 4 görev için ~425 tahmin ediyordu; ölçülen değer
     tek görevli tabloda 463.

201. **Aygıttan uyanan görev sınıf 1'e terfi ediyor.** Şartnamenin sınıf
     tanımı ("G/Ç'den yeni uyanan") bir durum değil bir olaydır; uyandırma
     taraması `ONCELIK_ETKIN`'i 1 yapıyor, görev koştuğu an tabanına dönüyor.
     Tabanı zaten 0 olan bir görev düşürülmüyor.

202. **Sınıf 0'a terfi dışarıdan gözlemlenemiyor.** Terfi ile karşılaştırma
     aynı tarama geçişinde, terfi önce yapılıyor: sınıf 1'den 0'a çıkan görev
     o geçişte seçiliyor ve önceliği hemen tabanına dönüyor. Yaşlandırma
     testi bu yüzden "en düşük gözlemlenen değer 1" diyor, 0 değil — ölçüm
     modeli düzeltildi, mekanizma değil.

203. **Masaüstünün render döngüsünü kritik sınıfa koymanın bedeli ölçüldü.**
     `gorev_baslat` PID 0'ı sınıf 0'a koyuyor (şartname böyle diyor) ve konuk
     sınıf 2'de kalıyor; konuk sekiz döngüden birini alıyor ve `kos COLLATZ`
     duvar saati 4,3 milyondan ~17 milyon komuta çıkıyor. Konuğun kendi işi
     değişmiyor (2,13 milyon). Test bütçeleri buna göre büyütüldü. Karar
     bilinçli: politika tek çağrıyla değişir (`gorev_oncelik_kur(0, 2)`) ve
     yoklama yapan gözetmenler için doğru sınıf zaten 3'tür — iki örnek
     programda kendi PID 0'ları böyle çekiliyor.

204. **PID 0'ın bloklanamaması kuralı kaldırılmadı, koşula bağlandı.**
     Kural (karar 196) çalıştırılabilir hiçbir görev kalmamasını önlüyordu.
     `gorev_girdi_bekle` aynı güvenceyi koruyor: PID 0 ancak sistemde
     koşabilir başka bir görev varken uykuya giriyor, yoksa çağrı sessizce
     etkisiz. `gorev_blokla` ise değişmedi — genel API'nin güvenlik özelliği
     bozulmadan kaldı.

205. **Şartnamenin verdiği iki girdi adresi yanlıştı.** Tarama için `0xFE43`
     ve `0xFE40` deniyordu. `0xFE43` klavye kuyruğunun kendisidir ve okumak
     bir tuşu **düşürür**: çizelgeleyici kullanıcının tuşlarını yerdi.
     `0xFE40` ise farenin X konumu, bir durum yazmacı değil. İkisi için de
     doğru yazmaç `0xFE44` (`GIRDI_DURUM`). Test bunu ayrıca sınıyor: uyanma
     sonrası tuş hâlâ kuyrukta.

206. **`GIRDI_DURUM` yıkıcı okunduğu için tek yerden okunuyor.** Bit 1 (fare
     değişti) okundukça temizlenir — "son yoklamadan beri" anlamı taşır.
     Çizelgeleyici onu yalnızca girdi bekleyen bir görev varken okuyor ve
     okuduğu değeri atmıyor, görevin `BEKLEME_KODU`'na yazıyor. Sözleşme:
     girdi bekleyen görev fare kenarını çizelgeleyiciden öğrenir. Fare konumu
     seviye sinyali olduğu için etkilenmiyor ve `masa.flow` zaten konumu
     okuyor.

207. **`BEKLEME_KODU` bit maskesi oldu.** Şartname 1 klavye / 2 fare /
     3 zaman aşımı diyordu ama "ikisi birden" ile "zaman aşımı" aynı değeri
     alıyordu. Bit 0 klavye, bit 1 fare, 4 tavan süre: kayıpsız ve ilk iki
     değer şartnameyle aynı.

208. **Şartnamenin %90-95 hedefi tavan süreyle tutmuyor.** Konuğun payı
     `tavan / (tavan + kare_maliyeti)` oranında çıkıyor ve bir kare çizimi
     ~160 000 komut tutuyor; şartnamenin önerdiği 40 000 tavan %24 veriyor.
     Ölçülen eğri: 40 000 → %24, 120 000 → %42, 400 000 → %64,
     1 200 000 → %80. %90 için boş karelerin hiç çizilmemesi (kirli bayrak)
     gerekir — masaüstünün her durum değişikliğini işaretlemesi ve otuzdan
     fazla piksel testinin yeniden dengelenmesi demek; uygulanmadı. Seçilen
     değer 400 000: `kos COLLATZ` duvar saati ~17 milyondan ~3,2 milyona
     iniyor, kare hızı konuk koşarken ~2,5 kat düşüyor ve 32 gliflik mesaj
     kuyruğu taşmadan boşaltılıyor.

209. **`mesaj.flow` silindi, yerini `ipc.flow` aldı.** Eski glif halkası tek
     yönlü, adressiz ve tipsizdi; posta kutusu onun üstünü örtmüyor,
     kapsıyor. İki paralel IPC mekanizmasını yan yana tutmak ikisini de yarım
     bırakmak olurdu. `masa.flow` ve `ornekler/gorev_selam.flow` yeni yola
     taşındı.

210. **Zarf sekiz sözcük ve bu ölçü tesadüf değil.** İkinin kuvveti olduğu
     için posta kutusu indekslemesi çarpma değil kaydırma (`<< 3`), kutu
     tabanı da `pid << 6`. Sekiz sözcük ayrıca tek seferde pencereye sığar,
     dolayısıyla kopyalama düz satır (unrolled) yazılabiliyor — döngü sayacı
     bir yuva daha tutardı.

211. **Uyandırma çizelgeleyiciden geçmiyor.** `ipc_gonder` alıcıyı, `ipc_al`
     da bekleyen göndericiyi doğrudan `HAZIR` yapıyor. Periyodik taramaya
     bırakılsaydı gecikme bir zaman dilimi olurdu; böyle birkaç komut.
     Çizelgeleyicinin tek işi `BLOKLU_IPC_AL` için zaman aşımını işletmek;
     `BLOKLU_IPC_VER` taramaya hiç girmiyor.

212. **Posta kutusu kurulu değilken gönderim zarfı düşürüyor.** İlk sürümde
     `ipc_gonder` tabanı denetlemiyordu: `ipc.flow` içeren bir konuk çekirdek
     olmadan (kabuk altında) koşarsa `cek[15]` sıfır kalıyor ve zarf doğrudan
     **vektör tablosuna** yazılıyordu. Dönüş değeri bu yüzden üç durumlu:
     0 kuyruk dolu (yeniden dene), 1 bırakıldı, 2 posta kutusu yok (deneme).
     Ayrı bir test vektör tablosunun bozulmadığını sınıyor.

213. **Kaynak PID filtresi uygulanmadı.** Şartname `ipc_al`'a bir filtre
     veriyordu ama FIFO halkadan sırasız eleman çıkarmak farklı bir veri
     yapısı ister — halka artık halka olmaz. Posta kutusu zaten görev başına
     ayrı ve her zarf `KAYNAK_PID` taşıyor; ayıklamayı alıcı yapabiliyor.

214. **Metin gönderimi geri baskılı, ham gönderim değil.** `ipc_metin_gonder`
     kuyruk doluyken bloklanıyor: bir satırın ortasından glif kaybetmek
     sessiz bir bozulma olurdu. Bu `ornekler/gorev_selam.flow`'da gerçekten
     tetikleniyor — konuk on zarf yolluyor, kutu sekiz alıyor. Bloklamayan
     `ipc_gonder` yine de temel yol; `ipc_gonder_bekle` zaman aşımsız olduğu
     için iki görev birbirinin dolu kuyruğuna yazarsa kilitlenir.

215. **PID 0'ın koşullu bloklanması ortaklaştırıldı.** Olay uykusu (karar
     204) bunu kendi içinde yapıyordu; IPC beklemesi de aynı kurala ihtiyaç
     duyunca `gorev_kosullu_blokla` çıkarıldı. `gorev_blokla` değişmedi —
     genel API'nin "PID 0 hiç bloklanmaz" güvencesi duruyor, koşullu izin
     ayrı bir kapıdan veriliyor.

216. **PID 0'ın arenası `0x2000`'den değil `0x4000`'den başlıyor.** Şartname
     ona `0x2000..0x6FFF` veriyordu ama `0x3000..0x3FFF` derleyicinin çerçeve
     yığını (`CERCEVE_TABANI`) ve `0x4000` da onun arena başlangıcı
     (`ARENA_BASLANGICI`). Aralık bu yüzden `0x4000..0x6FFF`; `0x2000..0x2FFF`
     boş bırakıldı. Konuk dilimleri şartnamedeki gibi `0x7000`'den başlıyor.

217. **Konuk dilimi ikiye bölündü: çerçeve yığını + arena.** Şartname
     yalnızca arenayı konumlandırıyordu ama çerçeve yığınının da bir yeri
     olmalı; önceki sürümde çerçeve tamponlarının üstündeydi (`0x36000`).
     Dilimin ilk 1024 sözcüğü çerçeve, kalan 3072'si arena oldu — dilim
     böylece kendi kendine yeter. Konuk artık `0x7000..0x7FFF` içinde
     tamamen kapalı.

218. **Çerçeve yığını nöbetçisiz.** Prolog derleyici tarafından üretiliyor
     ve araya bir denetim sokulamıyor; taşarsa arenaya yürür. 1024 sözcük
     ölçümden geldi. Denetlemek prolog üretimini değiştirmeyi ister ve o da
     her programın her çağrısına maliyet bindirir.

219. **`alloc` denetlenmedi, `arena_ayir` denetleniyor.** Derleyicinin `alloc`
     deyimi arena imlecini satır içi artırıyor ve nöbetçiye bakmıyor; sınır
     denetimi bu yüzden kütüphaneyi kullanan programlar için geçerli.
     `alloc`'u denetlemek iki karar daha gerektirirdi: kod üretecini
     değiştirmek ve taşmada ne yapılacağını seçmek. `alloc` bir deyim olduğu
     için hata döndüremez, ancak tuzak üretebilir — çok görevli bir sistemde
     tek görevin taşması yüzünden makineyi durdurmak yanlış olurdu. VPU
     kilidiyle aynı durum: donanımda ayrıcalık yokken kural kural kalıyor.

220. **`arena_sifirla` tabana kadar iniyor ve bu bir tuzak.** Test yazarken
     çıktı: masaüstü çalışma alanını arenadan alıyor, dolayısıyla sıfırlama
     onu da geçersizleştiriyor. Sınır denetimini geçen ama canlı veriyi yok
     eden bir API iyi API değil; `arena_isaret`/`arena_geri` çifti eklendi.
     `arena_sifirla` yerinde kaldı ama uyarısıyla birlikte, ve test artık
     ikisinin farkını açıkça ölçüyor.

221. **Yeni doğan görev dilimini sıfırlanmış devralıyor.** Önceki sakininin
     verisi okunabilir kalmasın diye; maliyet konuk için 3072 sözcük. Yalıtım
     iddiasının ikinci yarısı bu — birincisi ayrık aralık, ikincisi geçmişin
     silinmesi. Test dilime çöp bırakıp `gorev_dogur` sonrası temizliğini
     sınıyor.

222. **Yıkıcı okuma istek kenarına değil `hazir` çevrimine bağlandı.**
     `bellek.v` isteği `BEKLEME` çevrim boyunca yüksek tutar; `0xFE43`'ün
     kuyruğu düşürmesini ya da `0xFE44`'ün fare mandalını temizlemesini istek
     kenarına bağlasaydık, veri henüz çekirdeğe ulaşmadan olay yenirdi ve
     `./sina.sh 3` ile `./sina.sh` farklı davranırdı. `girdi_tb.v` bu yüzden
     her iki gecikmede de koşuyor: geçmesi, yıkıcı etkinin gerçekten işlemin
     tamamlandığı çevrime bağlı olduğunun kanıtı.

223. **Klavye biti seviye, fare biti kenar — çünkü soru farklı.**
     `0xFE44` bit 0 "kuyrukta glif var mı" diye sorar; bunun cevabı durum,
     dolayısıyla `0xFE44` okumak tuşu düşürmez — yalnızca `0xFE43` düşürür.
     Bit 1 ise "fare son bakıştan beri oynadı mı" diye sorar; bunun cevabı
     olay, dolayısıyla okunduğunda tükenir. Konumun kendisi (`0xFE40`/`0xFE41`)
     yine seviyedir: mandal tükense de son konum okunabilir. Üç farklı
     semantik tek yazmaçta, çünkü üç farklı soru var; öykünücü de aynen
     böyle yapıyor.

224. **Aynı çevrimde okuma ile olay çarpışırsa olay kazanır.** `bellek.v`
     içinde temizlik kenar algılamanın önüne yazıldı, dolayısıyla o çevrimde
     gelen fare hareketi mandalı yeniden kaldırır. Bir olayı iki kez
     bildirmek çizelgeleyiciyi bir kez fazladan uyandırır ve o kadar; hiç
     bildirmemek görevi tavan süresi boyunca uyutur. Kayıpsızlık, tekillikten
     önemli.

225. **Testbench'in uyarıcısı çevrim sayısına değil, `0xFE44` okumasına
     bağlı.** Fareyi sabit bir çevrimde oynatsaydık test iki yönden kırılırdı:
     `BEKLEME` değişince zamanlama kayardı, ve olay görev henüz uyumadan
     gelirse "uyandırma" iddiası boşa çıkardı — program yine biterdi, ama
     sınanan şey olmazdı. `girdi_uyku_tb.v` çizelgeleyicinin `0xFE44`'ü
     yoklamasını bekliyor; o yoklama yalnızca girdi bekleyen bir görev varken
     oluştuğu için uyarıcı tanım gereği doğru anda geliyor.

226. **`girdi_uyku` altın modelle karşılaştırılmıyor; ölçülen şey süre.**
     Öykünücüde girdi sürülmüyor, dolayısıyla program orada tavan süreyle
     — **8 706 346** komutta — uyanıyor; RTL'de olay pinden geldiği için aynı
     ikili **18 343** komutta bitiyor. İki sayının eşit olmaması hatanın değil,
     testin ta kendisi: `girdi_uyku_beklenen.txt` üretildi ama karşılaştırmaya
     sokulmuyor, testbench bunun yerine `dongu < 100000` denetliyor. 475
     katlık farkı zaman aşımı yolu üretemez, dolayısıyla geçen test
     "uyanma olaydan geldi" demektir.

227. **Bayt motoru durum geçişinde fazladan bir bayt daha başlatıyordu.**
     "Meşgul değilsen yeni bayt başlat" koşulu, bir baytın bittiği çevrimde de
     doğruydu; o çevrimde durum makinesi sayaçlarını henüz güncellememişti.
     Çoğu durumda zararsızdı (fazladan gönderilen bayt da 0xFF oluyordu),
     ama işlem sonunda felaketti: CS yükseldikten sonra başlayan bayt, CS bir
     sonraki komut için düştüğünde hâlâ hatta oluyor ve kartın bit hizasını
     kaydırıyordu. Kart o noktadan sonra hiçbir komutu tanımıyor. Koşullara
     `!bayt_bitti` eklendi — bayt sınırında bir çevrimlik boşluk, bu sınıfın
     tamamını kapatıyor. Hata yalnızca 3 çevrimlik bellek gecikmesinde ortaya
     çıkmıştı: 0 çevrimde komut, hizayı bozacak pencere kapanmadan geliyordu.

228. **Atomik disk okuması bir öykünücü özelliğiydi, mimari özellik değil.**
     `DISK_KOMUT` yazması öykünücüde aktarımı bitirir; SD kartta bir sektör
     ~8500 çevrim sürer. Maske ROM ile `fs_sektor_oku` bu varsayıma
     yaslanıyordu ve ikisi de artık `DISK_DURUM`'un meşgul bitini yokluyor.
     Öykünücüde bedeli üç komuttur (döngü ilk turda çıkar), silikonda ise
     doğruluğun kendisi. Çizelgeleyicinin `GOREV_BLOKLU_DISK` durumu ve
     `masa.flow`'un disk denetimi zaten bu dünyaya göre yazılmıştı — eksik
     olan tek katman sürücüydü.

229. **İlklendirme süren aygıt meşguldür; kapasitesi 0 değildir.** Kart el
     sıkışması ~44 000 çevrim sürüyor ve işlemci o sırada çoktan koşuyor;
     `DISK_KAPASITE`'yi o pencerede okuyan ROM "disk yok" deyip duruyordu.
     Kapasiteyi erkenden uydurmak yalan olurdu. Bunun yerine `DISK_DURUM` o
     pencerede `MESGUL` döner: ROM'un zaten eklenen yoklama kalıbı kartın
     hazır olmasını da bekler, kart gerçekten yoksa SPI zaman aşımına girer ve
     eski `DISK_YOK` yoluna dönülür. Tek mekanizma iki sorunu çözüyor.

230. **İptal olan aktarımın baytları bir sonrakine akıyordu.** DMA koruma
     ihlaliyle durduğunda SD kart bunu bilmez; bloğun kalan baytlarını
     göndermeye devam eder. Sayaçlar sıfırlanıp yeni komut kabul edilince o
     baytlar yeni aktarımın sözcüklerine giriyor ve sektörü bir sözcük
     kaydırıyordu. `aktif` bayrağı eklendi: bayt yalnızca isteği verilmiş ve
     hâlâ süren bir aktarıma aitse toplanır. Testte bu, "hatadan sonra
     kurtarılmalı" adımının ilk sözcüğünün yanlış çıkmasıyla yakalandı.

231. **DMA ihlali RTL'de tuzak değil `DISK_HATA`.** Öykünücü aktarımı komutun
     içinde yaptığı için suçlu komut bellidir ve CPU'yu tuzağa düşürebilir;
     DMA motorunun çekirdeğe hata hattı yok. Bunun bir bedeli var ve saklamak
     yerine yazıyoruz: öykünücü aralığın tamamını önce doğrular ve kısmi
     aktarım yapmaz, RTL ise ihlale kadar yazdıklarını yazmış olur. İkisi de
     `DISK_HATA` bildirir, ama RAM'in durumu aynı değildir.

232. **Arıza vektörleri zaten vardı; eksik olan öldürecek çekirdekti.**
     `istisna_vektoru` beş tuzak sınıfını vektöre yönlendireli çok oldu, ama
     hiçbir program vektör 1..4'ü kurmuyordu, dolayısıyla her arıza `DUR`'la
     bitiyordu. İş bu yüzden "donanıma tuzak gönderimi eklemek" değil, üç
     ayrı boşluğu kapatmak oldu: RTL'de gönderim (orada gerçekten `DUR`
     vardı), arızada tam tahliye, ve `kutuphane/tuzak.flow`. Şartnamenin
     istediği vektör numaraları (1 bölme, 3 bellek) var olanların bir
     permütasyonuydu; aynı dört sınıf olduğu için numaralar korundu —
     değiştirmek gözlenebilir hiçbir şey kazandırmadan iki gerçeklemi birden
     kırardı.

233. **Patlama adresi `KESME_SK`'ye yazılamaz.** Şartname adresi 0xFE0E'ye
     koyduruyordu. Orası `KDON`'un döneceği adrestir: test bunu hemen gösterdi
     — arızalı komutun adresi oraya konunca `KDON` o komuta geri döndü ve
     yordam hatayı düzeltemediği için makine sonsuz tuzak döngüsüne girdi.
     Çekirdek yordamı görevi öldürdüğü için oraya hiç dönmez, ama vektör 1..4
     çekirdeğe ait değil: kullanıcı yordamı da kurabilir. Donanım bu yüzden
     ikinci bir yazmaç yayımlıyor (`TUZAK_SK`, 0xFE0D) ve iki alanın her biri
     tek bir anlam taşıyor.

234. **Tuzak yordamı da tam tahliye ister.** Ön alımda tahliyenin gerekçesi
     "çizelgeleyici boş pencerede uyansın"dı ve IRQ0'a bağlanmıştı. Arıza için
     gerekçe daha güçlü: IRQ0 komut sınırında gelir, arıza ise **herhangi** bir
     derinlikte patlar. `tuzak_gorev.flow` konuğu dört yuva doluyken bilerek
     patlatıyor ve `tuzak_tb.v` yordamın derinlik 0'da uyandığını pin
     seviyesinde ölçüyor.

235. **Ölüm ilmuhaberi metin değil, yapılandırılmış zarf.** Şartname
     "PID 2: SIFIRA BOLME @ 0x40001234" gibi bir `IPC_METIN` istiyordu. Zarfın
     yükü dört sözcük = 16 gliftir; o metin 32 karakter. Zarf bu yüzden
     `IPC_VERI` (tip 3) olarak gidiyor ve iki sözcük taşıyor: hata kodu ve
     patlama adresi. Metni PID 0 üretiyor — masaüstünün özet satırı artık
     "OLDU H:257" yazıyor. Sayı taşımak zarfın zaten en iyi yaptığı iş.

236. **Ölçüm yanlış ikiliyle yapılınca 149 sözcük hayalet dökülme gösterdi.**
     Tuzak yordamının bütçesini ölçerken `target/release/ceky` güncel değildi:
     tahliye ve `TUZAK_SK` o ikilide yoktu, dolayısıyla yordam dolu pencerede
     uyanıyor ve dökülüyordu. Yapıyı üç kez yeniden düzenledikten sonra
     yeniden derleyince gerçek sayı çıktı: arızasız yola göre **1 sözcük**.
     Ders ölçüm hijyeni: bir sayı beklenmedik çıktığında önce ölçüm aletini
     doğrula. Düzleştirilmiş yapı yine de korundu — daha okunur, ve dört
     `kesme` gövdesi artık aynı dört çağrıyı sıralıyor.

237. **Kod alanı sıkışması RAM boyunda değil, yerleşimdeydi.** `masa.flow`
     15 224 sözcüğe çıkınca "kod belleği %93 dolu" gibi görünüyordu, ama
     masaüstünün sınırı `KOD_BITI_SAY`'ın verdiği 16 384 değil, kendi kod
     haritasındaki `0x4000` (diskten gelen konukların yükleme tabanı). Çekirdek
     ona 1160 sözcük kala duruyor. Parametreyi 15'e çıkarmak bu payı
     büyütmez — asıl kazandırdığı başka bir şey: `0x4000` ve `0x5000` (canlı
     kod) 14 bitte kod bölgesinin **dışındaydı**, yani `kos <AD>` ile yüklenen
     bir konuk RTL'de daha ilk erişimde aralık dışı tuzağı üretirdi. Öykünücü
     bunu görmüyordu çünkü orada kod bölgesi 65 536 sözcük. Sessiz bir
     ayrışmaydı; `kod_alani_tb.v` artık iki `bellek` örneğini yan yana
     koşturup sınırın gerçekten parametreye bağlı olduğunu ölçüyor.

238. **`bellek.v`'nin varsayılanı zaten 15'ten büyüktü.** Şartname "parametreyi
     14'ten 15'e çıkar" diyordu; `bellek.v`'de o değer 16'ydı (65 536 sözcük,
     öykünücüyle aynı) ve 14 yalnızca üst modüldeydi. Modül varsayılanını 15'e
     çekmek bir genişletme değil daraltma olurdu, üstelik her örnekleme
     parametreyi zaten açıkça veriyor. Değişiklik bu yüzden `ceky31.v` ile onu
     yansıtan iki testbench'le sınırlı kaldı; sekiz altın program `bellek`'i
     doğrudan 16 bitle örneklediği için komut ve dökülme sayıları tanım gereği
     değişmedi.

## Yığın penceresi

`pencere` 8 elemanlı dairesel tampondur: `Y0 = pencere[tos_ptr]`,
`Yk = pencere[(tos_ptr + k) % 8]`. `push` `tos_ptr`'ı geriye alır, `pop` ileriye.

* Pencere doluyken `push` yapılırsa en eski eleman (`Y7`) dökülme alanına
  taşınır; boşalan slot doğrudan yeni `Y0` slotu olur (ek kopyalama yoktur).
* `pop`/`AT` sonrasında dökülmüş eleman varsa biri geri çekilerek `Y7`'ye
  yerleşir ve pencere yeniden 8'e tamamlanır.
* Bu sayede `derinlik < 8` iken dökülme alanı daima boştur.
