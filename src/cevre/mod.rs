//! Çevre birimleri: MMIO adres haritası ve G/Ç arayüzü.
//!
//! Veri bölgesindeki `0xFE00`..`0xFFFF` aralığı (512 sözcük) RAM değil, çevre
//! birimi penceresidir. Bu aralığa yapılan `AL`/`YAZ` işlemleri belleğe değil
//! aşağıdaki yazmaçlara gider; pencere, RAM boyutundan bağımsız olarak daima
//! eşlenmiştir.
//!
//! | Adres | Ad | `AL` | `YAZ` |
//! | --- | --- | --- | --- |
//! | `0xFE00` | `KONSOL_YAZ` | daima 0 | alt 8 biti konsola basar |
//! | `0xFE01` | `KONSOL_OKU` | bir bayt, kuyruk boşsa -1 | etkisiz |
//! | `0xFE02` | `KONSOL_DURUM` | bit 0 = TX hazır, bit 1 = RX hazır | etkisiz |
//! | `0xFE03` | `ZAMANLAYICI` | yürütülen komut sayacı | etkisiz |
//! | `0xFE04` | `CIKIS` | daima 0 | işlemciyi durdurur, değer çıkış kodudur |
//! | `0xFE05` | `ZAMANLAYICI_ESIK` | kalan geri sayım | periyodu kurar (0 = kapalı) |
//! | `0xFE06` | `KESME_MASKESI` | etkin IRQ maskesi | maskeyi değiştirir |
//! | `0xFE07` | `BAGLAM_KAYDET` | daima 0 | kesme çerçevesini yazılan TCB adresine kaydeder |
//! | `0xFE08` | `BAGLAM_YUKLE` | daima 0 | kesme çerçevesini yazılan TCB'den yükler |
//! | `0xFE09` | `SAYAC_KOMUT` | son sıfırlamadan beri yürütülen komut sayısı | sayacı sıfırlar |
//! | `0xFE0A` | `SAYAC_DOKULME` | pencereden RAM'e dökülen sözcük sayısı | sayacı sıfırlar |
//! | `0xFE0B` | `SAYAC_DOLMA` | RAM'den pencereye çekilen sözcük sayısı | sayacı sıfırlar |
//! | `0xFE0D` | `TUZAK_SK` | son arızayı üreten komutun adresi | etkisiz |
//! | `0xFE0E` | `KESME_SK` | kesilen görevin `SK`'si (çerçeve yoksa 0) | etkisiz |
//! | `0xFE0F` | `KESME_BAYRAK` | bit 0 önceki IE, bit 1 tahliye edildi, bit 8+ kesilen derinlik | etkisiz |
//! | `0xFE10` | `DISK_SEKTOR` | hedef sektör (LBA) | hedef sektörü seçer |
//! | `0xFE11` | `DISK_RAM_HEDEF` | aktarım adresi | aktarım adresini belirler |
//! | `0xFE12` | `DISK_KOMUT` | daima 0 | 1 = diskten oku, 2 = diske yaz |
//! | `0xFE13` | `DISK_DURUM` | 0 boşta, 1 meşgul, 2 hata | etkisiz |
//! | `0xFE14` | `DISK_KAPASITE` | disk sektör sayısı (disk yoksa 0) | etkisiz |
//! | `0xFE15` | `KOD_YAZMA_IZNI` | izin bayrağı | 0 dışında bir değer kod bölgesine yazmayı açar |
//! | `0xFE16` | `ONYUKLEME_HATASI` | daima 0 | önyükleme ROM'unun ölümcül hata bildirimi (1 disk yok, 2 önyüklenemez) |
//! | `0xFE20` | `WNIC_KOMUT` | daima 0 | 1 = GET, 2 = iptal, 3 = durumu temizle |
//! | `0xFE21` | `WNIC_DURUM` | bit 0 meşgul, bit 1 tamam, bit 2 hata, bit 3.. protokol kodu | etkisiz |
//! | `0xFE22` | `WNIC_URL_PTR` | URL tamponunun adresi | adresi kurar |
//! | `0xFE23` | `WNIC_RAM_HEDEF` | yanıt gövdesinin hedefi | hedefi kurar |
//! | `0xFE24` | `WNIC_UZUNLUK` | aktarılan sözcük sayısı | tamponun azami sözcük kapasitesi |
//! | `0xFE25` | `WNIC_KONTROL` | bit 0 IRQ4 izni, bit 1 mock modu | denetimi kurar |
//! | `0xFE30` | `VPU_KONTROL` | denetim bitleri | bit 0 etkin, bit 1 IRQ2, bit 2 takas strobe |
//! | `0xFE31` | `VPU_DURUM` | bit 0 V-Blank, bit 1 dolgu meşgul | etkisiz |
//! | `0xFE32` | `VPU_FB_TABAN` | taranan tamponun adresi | tamponu doğrudan seçer |
//! | `0xFE33` | `VPU_GENISLIK` | 320 | etkisiz |
//! | `0xFE34` | `VPU_YUKSEKLIK` | 240 | etkisiz |
//! | `0xFE35` | `VPU_KARE_SAYAC` | taranan kare sayısı | sayacı sıfırlar |
//! | `0xFE36` | `BLIT_RENK` | dolgu rengi | dolgu rengini kurar |
//! | `0xFE37` | `BLIT_HEDEF` | dolgu hedefi | dolgu hedefini kurar |
//! | `0xFE38` | `BLIT_UZUNLUK` | daima 0 | dolguyu başlatır (yazıldığı an biter) |
//! | `0xFE39` | `VPU_FPS_LIMIT` | hedef kare hızı | hızı kurar (0 = sınırsız) |
//! | `0xFE40` | `FARE_X` | imlecin yatay konumu | etkisiz |
//! | `0xFE41` | `FARE_Y` | imlecin dikey konumu | etkisiz |
//! | `0xFE42` | `FARE_DURUM` | bit 0 sol, bit 1 sağ düğme | etkisiz |
//! | `0xFE43` | `KLAVYE_KOD` | kuyruktaki en eski glif (okuma onu düşürür) | etkisiz |
//! | `0xFE44` | `GIRDI_DURUM` | bit 0 klavye hazır, bit 1 fare değişti | etkisiz |
//! | `0xFE50` | `ZAMANLAYICI_KONTROL` | denetim bitleri | bit 0 etkin, bit 1 IRQ0 izni, bit 2 tam tahliye |
//! | `0xFE51` | `ZAMANLAYICI_PERIYOT` | kesme periyodu (komut) | periyodu kurar |
//! | `0xFE52` | `ZAMANLAYICI_SAYAC` | kalan geri sayım | sayacı doğrudan kurar |
//!
//! Aralıktaki tanımsız adresler ayrılmıştır: okumaları 0 döner, yazmaları
//! etkisizdir.

pub mod ag_tasiyici;
pub mod cekyfs;
pub mod girdi;
pub mod onyukleyici;
pub mod vpu;
pub mod wnic;

use std::collections::VecDeque;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Once};

/// Çevre birimi penceresinin ilk adresi.
pub const MMIO_TABANI: u32 = 0x0000_FE00;
/// Çevre birimi penceresinin son adresi (dâhil).
pub const MMIO_TAVANI: u32 = 0x0000_FFFF;

/// Konsol çıkışı (UART TX).
pub const MMIO_KONSOL_YAZ: u32 = 0x0000_FE00;
/// Konsol girişi (UART RX).
pub const MMIO_KONSOL_OKU: u32 = 0x0000_FE01;
/// Konsol durum yazmacı.
pub const MMIO_KONSOL_DURUM: u32 = 0x0000_FE02;
/// Komut sayacı (zamanlayıcı).
pub const MMIO_ZAMANLAYICI: u32 = 0x0000_FE03;
/// Çıkış yazmacı.
pub const MMIO_CIKIS: u32 = 0x0000_FE04;
/// Zamanlayıcı kesme periyodu (komut sayısı); 0 yazmak zamanlayıcıyı kapatır.
pub const MMIO_ZAMANLAYICI_ESIK: u32 = 0x0000_FE05;
/// Etkin IRQ hatlarının maskesi.
pub const MMIO_KESME_MASKESI: u32 = 0x0000_FE06;
/// Kesilen görevin bağlamını yazılan TCB adresine kaydeder.
pub const MMIO_BAGLAM_KAYDET: u32 = 0x0000_FE07;
/// Kesme dönüş çerçevesini yazılan TCB adresinden yükler.
pub const MMIO_BAGLAM_YUKLE: u32 = 0x0000_FE08;

// --- Kesme çerçevesi penceresi -----------------------------------------------
//
// İkisi de salt okunurdur ve kesme yığınının **tepesindeki** çerçeveye bakar.
// Çizelgeleyici bağlamı `BAGLAM_KAYDET` ile TCB'ye döktüğü için bu iki yazmaç
// olmadan da çalışır; kesilen görevin nerede olduğunu TCB'yi okumadan
// öğrenmek (izleme, çekirdek-içi kesildi mi denetimi) için vardır.

/// Son arızanın (vektör 1..4) kaynağı olan komutun adresi.
///
/// `KESME_SK` ile karıştırılmamalı: orası `KDON`'un **döneceği** adrestir ve
/// arıza yordamı için bir komut ileridedir. Teşhis mesajının göstermesi
/// gereken adres burasıdır. Değer bir sonraki arızaya kadar durur; hiç arıza
/// olmadıysa 0'dır.
pub const MMIO_TUZAK_SK: u32 = 0x0000_FE0D;
/// Kesilen görevin `SK`'si; kesme çerçevesi yoksa 0.
pub const MMIO_KESME_SK: u32 = 0x0000_FE0E;
/// Kesme çerçevesinin bayrakları.
pub const MMIO_KESME_BAYRAK: u32 = 0x0000_FE0F;

/// `KESME_BAYRAK` bit 0: kesilmeden önceki IE değeri.
pub const KESME_BAYRAK_IE: u32 = 1 << 0;
/// `KESME_BAYRAK` bit 1: bu kesmeye girilirken pencere tahliye edildi.
pub const KESME_BAYRAK_TAHLIYE: u32 = 1 << 1;
/// `KESME_BAYRAK` bit 8+: kesilen görevin pencere derinliği.
pub const KESME_BAYRAK_DERINLIK_KAYDIRMA: u32 = 8;

// --- Profilleme sayaçları ----------------------------------------------------
//
// Üçü de kronometre gibidir: okumak son sıfırlamadan beri biriken değeri verir,
// herhangi bir değer yazmak sayacı sıfırlar. `ZAMANLAYICI` (0xFE03) aksine
// `SAYAC_KOMUT` yazılımdan sıfırlanabildiği için ölçüm penceresi programın
// kendi seçimidir.

/// Son sıfırlamadan beri yürütülen komut sayısı (alt 31 bit).
pub const MMIO_SAYAC_KOMUT: u32 = 0x0000_FE09;
/// Pencere taştığı için RAM'e itilen (spill) toplam sözcük sayısı.
pub const MMIO_SAYAC_DOKULME: u32 = 0x0000_FE0A;
/// Yığın küçülürken RAM'den geri çekilen (fill) toplam sözcük sayısı.
pub const MMIO_SAYAC_DOLMA: u32 = 0x0000_FE0B;

// --- Sanal blok depolama -----------------------------------------------------

/// Hedef sektör numarası (LBA).
pub const MMIO_DISK_SEKTOR: u32 = 0x0000_FE10;
/// Aktarımın RAM tarafındaki taban adresi.
pub const MMIO_DISK_RAM_HEDEF: u32 = 0x0000_FE11;
/// Disk komutu: [`DISK_KOMUT_OKU`] veya [`DISK_KOMUT_YAZ`].
pub const MMIO_DISK_KOMUT: u32 = 0x0000_FE12;
/// Son işlemin sonucu: [`DISK_BOSTA`], [`DISK_MESGUL`] veya [`DISK_HATA`].
pub const MMIO_DISK_DURUM: u32 = 0x0000_FE13;
/// Bağlı diskin sektör sayısı; disk yoksa 0.
pub const MMIO_DISK_KAPASITE: u32 = 0x0000_FE14;
/// Sıfırdan farklı bir değer kod bölgesine yazmayı açar.
pub const MMIO_KOD_YAZMA_IZNI: u32 = 0x0000_FE15;

/// Önyükleme ROM'unun ölümcül hata kapısı.
///
/// Maske ROM'u dallanamayacağı bir duruma düştüğünde (disk yok, disk
/// önyüklenemez) buraya bir kod yazar ve işlemci ilgili tuzağı üretir. Kendi
/// başına bir "hata çıkışı" komutu eklemek yerine MMIO seçildi: ROM sıradan
/// kod olarak kalır, tuzağın adı ve mesajı ise donanım tarafında durur.
pub const MMIO_ONYUKLEME_HATASI: u32 = 0x0000_FE16;

/// `ONYUKLEME_HATASI`: hiçbir disk bağlı değil.
pub const ONYUKLEME_DISK_YOK: u32 = 1;
/// `ONYUKLEME_HATASI`: disk var ama kök dizinde önyükleme kaydı yok.
pub const ONYUKLEME_ONYUKLENEMEZ: u32 = 2;

// --- Sanal ağ kartı (WNIC) ---------------------------------------------------

/// Ağ komutu: [`wnic::WNIC_KOMUT_GET`], `_IPTAL` ya da `_TEMIZLE`.
pub const MMIO_WNIC_KOMUT: u32 = 0x0000_FE20;
/// Bayraklar ve protokol durum kodu.
pub const MMIO_WNIC_DURUM: u32 = 0x0000_FE21;
/// URL tamponunun `@data` adresi (sıfır sonlandırmalı 7-bit glif paketleri).
pub const MMIO_WNIC_URL_PTR: u32 = 0x0000_FE22;
/// Yanıt gövdesinin yazılacağı `@data` adresi.
pub const MMIO_WNIC_RAM_HEDEF: u32 = 0x0000_FE23;
/// Yazılırken azami kapasite, okunurken aktarılan sözcük sayısı.
pub const MMIO_WNIC_UZUNLUK: u32 = 0x0000_FE24;
/// IRQ izni ve mock modu.
pub const MMIO_WNIC_KONTROL: u32 = 0x0000_FE25;

/// URL tamponundan okunacak azami glif sayısı.
///
/// Sınır donanımdadır: sıfır sonlandırıcısı olmayan bir tampon, aksi hâlde
/// veri bölgesinin tamamını dizgiye çevirirdi.
pub const WNIC_AZAMI_URL: usize = 256;

// --- Sanal grafik donanımı ---------------------------------------------------

/// VPU denetim bitleri (etkin / IRQ2 / takas strobe).
pub const MMIO_VPU_KONTROL: u32 = 0x0000_FE30;
/// VPU durum bitleri (V-Blank / dolgu meşgul).
pub const MMIO_VPU_DURUM: u32 = 0x0000_FE31;
/// Ekrana taranan tamponun taban adresi.
pub const MMIO_VPU_FB_TABAN: u32 = 0x0000_FE32;
/// Ekran genişliği (salt okunur).
pub const MMIO_VPU_GENISLIK: u32 = 0x0000_FE33;
/// Ekran yüksekliği (salt okunur).
pub const MMIO_VPU_YUKSEKLIK: u32 = 0x0000_FE34;
/// Taranan kare sayısı; yazmak sıfırlar.
pub const MMIO_VPU_KARE_SAYAC: u32 = 0x0000_FE35;
/// Donanımsal dolgunun kullanacağı 31-bit piksel değeri.
pub const MMIO_BLIT_RENK: u32 = 0x0000_FE36;
/// Donanımsal dolgunun başlayacağı `@data` adresi.
pub const MMIO_BLIT_HEDEF: u32 = 0x0000_FE37;
/// Doldurulacak sözcük adedi; yazıldığı an dolgu tamamlanır.
pub const MMIO_BLIT_UZUNLUK: u32 = 0x0000_FE38;
/// Hedef tazeleme hızı; 0 sınırsız demektir.
pub const MMIO_VPU_FPS_LIMIT: u32 = 0x0000_FE39;

// --- İşaretleme aygıtı -------------------------------------------------------

/// İmlecin yatay konumu (0..`EKRAN_GENISLIK`-1).
pub const MMIO_FARE_X: u32 = 0x0000_FE40;
/// İmlecin dikey konumu (0..`EKRAN_YUKSEKLIK`-1).
pub const MMIO_FARE_Y: u32 = 0x0000_FE41;
/// Düğme maskesi: bit 0 sol, bit 1 sağ.
pub const MMIO_FARE_DURUM: u32 = 0x0000_FE42;
/// Klavye kuyruğundaki en eski glif; **okumak onu kuyruktan düşürür**.
pub const MMIO_KLAVYE_KOD: u32 = 0x0000_FE43;
/// Girdi durum bitleri: bit 0 klavye hazır, bit 1 fare değişti.
///
/// Fare bayrağı okundukça temizlenir; "son yoklamadan beri değişti" anlamı
/// taşır.
pub const MMIO_GIRDI_DURUM: u32 = 0x0000_FE44;

// --- Zamanlayıcı bloğu -------------------------------------------------------
//
// Zamanlayıcının kendisi `ZAMANLAYICI_ESIK` (0xFE05) ile birlikte gelmişti;
// orada denetim, periyot ve sayaç tek yazmaca sıkışıktı. Ön alımlı (preemptive)
// çizelgeleme üçünü ayırmayı gerektirdi: çekirdek zamanlayıcıyı periyodu
// unutmadan durdurabilmeli (kritik bölge), kesme üretmeden saydırabilmeli
// (yoklamalı ölçüm) ve sayacı doğrudan kurabilmeli (bir görevin zaman dilimini
// uzatmak). 0xFE05 bu blok üzerinde çalışan bir uyumluluk takma adı olarak
// kaldı.
//
// Sayaç birimi **yürütülen komuttur**, saat vuruşu değil: öykünücünün tek
// zaman ölçüsü komut sayacıdır (bkz. `ZAMANLAYICI`, 0xFE03).

/// Zamanlayıcı denetim bitleri.
pub const MMIO_ZAMANLAYICI_KONTROL: u32 = 0x0000_FE50;
/// Kesmenin kaç komutta bir tetikleneceği; 0 zamanlayıcıyı susturur.
pub const MMIO_ZAMANLAYICI_PERIYOT: u32 = 0x0000_FE51;
/// Canlı geri sayım değeri; okunabilir ve yazılabilir.
pub const MMIO_ZAMANLAYICI_SAYAC: u32 = 0x0000_FE52;

/// `ZAMANLAYICI_KONTROL` bit 0: sayaç ilerlesin.
pub const ZAMANLAYICI_ETKIN: u32 = 1 << 0;
/// `ZAMANLAYICI_KONTROL` bit 1: sayaç sıfırlandığında IRQ0 kaldırılsın.
pub const ZAMANLAYICI_IRQ: u32 = 1 << 1;
/// `ZAMANLAYICI_KONTROL` bit 2: IRQ0'a dallanırken pencere tam tahliye edilsin.
///
/// Ön alımlı çekirdeğin tek donanım isteği budur. Bit kapalıyken kesme
/// yordamı kesilen görevin penceresi üzerinde çalışır — derinlik 0..8 arasında
/// herhangi bir şey olabilir ve çizelgeleyicinin ittiği her yuva görevin
/// verisini RAM'e döker. Bit açıkken çerçeve yığıldıktan **sonra** pencere,
/// dökülme yığını ve dönüş yığını boşaltılır: çizelgeleyici daima derinlik
/// 0'da, tertemiz bir yığınla uyanır. `KDON` üçünü de çerçeveden geri yükler.
pub const ZAMANLAYICI_TAHLIYE: u32 = 1 << 2;

pub use girdi::{
    Fare, Klavye, FARE_SAG, FARE_SOL, GIRDI_FARE_DEGISTI, GIRDI_KLAVYE_HAZIR,
    KLAVYE_KUYRUK_BOYU, TUS_ASAGI, TUS_KOS, TUS_SAG, TUS_SOL, TUS_YUKARI,
};

/// `DISK_KOMUT`: sektörü diskten RAM'e oku.
pub const DISK_KOMUT_OKU: u32 = 1;
/// `DISK_KOMUT`: RAM'den diske yaz.
pub const DISK_KOMUT_YAZ: u32 = 2;

/// `DISK_DURUM`: hazır.
pub const DISK_BOSTA: u32 = 0;
/// `DISK_DURUM`: aktarım sürüyor. Öykünülen kontrolcü eşzamanlı çalıştığı için
/// program bu değeri hiçbir zaman gözlemleyemez; yoklama döngüleri yine de
/// doğru çalışır.
pub const DISK_MESGUL: u32 = 1;
/// `DISK_DURUM`: geçersiz sektör, geçersiz hedef adres veya disk yok.
pub const DISK_HATA: u32 = 2;

/// Bir sektördeki sözcük sayısı.
pub const SEKTOR_BOYU: usize = 64;
/// Bir sektörün dosyadaki bayt uzunluğu.
pub const SEKTOR_BAYT: usize = SEKTOR_BOYU * 4;

// --- Kök dizin (sektör 0) ----------------------------------------------------

/// Bir dizin girdisinin sözcük sayısı.
///
/// Kayıt 8 sözcükten 16'ya çıktı: özerk açılışta işletim sisteminin **veri**
/// görüntüsünü de diskten getirmek gerekiyor (kod bölgesi yüklenmiş olsa bile
/// arena ve çerçeve işaretçileri sıfır kalırsa program ilk `alloc`'ta çöker),
/// 8 sözcüklük kayıtta ise boş alan yoktu. Karşılığında kök dizin 8 değil 4
/// program taşır — maske ROM'unun baktığı `@data[0x1007]` yeri değişmez,
/// çünkü kayıt 0 her iki düzende de tamponun başındadır.
pub const DIZIN_GIRDI_BOYU: usize = 16;
/// Sektör 0'a sığan dizin girdisi sayısı.
pub const DIZIN_GIRDI_SAYISI: usize = SEKTOR_BOYU / DIZIN_GIRDI_BOYU;
/// Girdi içinde ad alanının başlangıcı (`+0..+3`).
pub const DIZIN_AD: usize = 0;
/// Ad alanının sözcük sayısı.
pub const DIZIN_AD_SOZCUK: usize = 4;
/// Ad alanına sığan karakter sayısı: sözcük başına 4 adet 7-bit ASCII.
///
/// 8-bit paketleme 31-bitlik sözcüğe sığmazdı (4 × 8 = 32 bit); 7-bit ASCII ile
/// 4 × 7 = 28 bit kullanılır ve alan 16 karakter taşır.
pub const DIZIN_AD_UZUNLUGU: usize = DIZIN_AD_SOZCUK * 4;
/// `+4` — programın başlangıç sektörü (LBA).
pub const DIZIN_BASLANGIC: usize = 4;
/// `+5` — programın kapladığı sektör sayısı.
pub const DIZIN_SEKTOR_SAYISI: usize = 5;
/// `+6` — giriş noktasının yükleme tabanına göre ofseti.
pub const DIZIN_GIRIS_OFSETI: usize = 6;
/// `+7` — bayraklar (alt 8 bit) ve yükleme ofseti (bit 8 ve üstü).
///
/// Kayıt 8 sözcüktür ve yedisi doludur; hem yükleyicinin ihtiyaç duyduğu
/// yükleme ofseti hem de önyükleme bayrakları aynı sözcükte durur. Bölüşüm
/// bayrakları **alt** bitlere koyar, çünkü maske ROM'u önyükleme bitini
/// `@data[0x1007] & 0x01` diye sınar; ofset 22 bitlik kod ofsetidir ve
/// 8 bit kaydırılınca 30 bite sığar.
pub const DIZIN_BAYRAKLAR: usize = 7;
/// `+7` içindeki bayrak alanının maskesi.
pub const DIZIN_BAYRAK_MASKESI: u32 = 0xFF;
/// `+7` içindeki yükleme ofsetinin kaydırma miktarı.
pub const DIZIN_YUKLEME_KAYDIRMA: u32 = 8;
/// `+8` — veri görüntüsünün yükleneceği ilk `@data` adresi.
pub const DIZIN_VERI_TABANI: usize = 8;
/// `+9` — veri görüntüsünün başladığı sektör (LBA).
pub const DIZIN_VERI_BASLANGIC: usize = 9;
/// `+10` — veri görüntüsünün sektör sayısı; 0 ise veri taşınmıyordur.
pub const DIZIN_VERI_SEKTOR_SAYISI: usize = 10;

/// Bayrak biti 0: sistem açılışta bu kaydı yükler.
pub const BAYRAK_OTOMATIK_BOOT: u32 = 0x01;
/// Bayrak biti 1: kayıt kabuktan silinemez/yazılamaz.
///
/// Tanımlıdır ama henüz uygulayıcısı yoktur: dizin girdisi silen ya da
/// üzerine yazan bir komut mevcut değil. Bitin yeri şimdiden ayrıldı ki
/// böyle bir komut eklendiğinde imaj biçimi değişmesin.
pub const BAYRAK_SISTEM_KORUMALI: u32 = 0x02;

/// `+7` sözcüğünü bayrak ve yükleme ofsetinden kurar.
pub fn dizin_bayrak_sozcugu(bayraklar: u32, yukleme_ofseti: u32) -> u32 {
    (bayraklar & DIZIN_BAYRAK_MASKESI) | (yukleme_ofseti << DIZIN_YUKLEME_KAYDIRMA)
}

/// Adı dizin girdisinin 4 sözcüklük alanına paketler (7-bit ASCII, sola dayalı).
pub fn ad_paketle(ad: &str) -> [u32; DIZIN_AD_SOZCUK] {
    let mut baytlar = [0u8; DIZIN_AD_UZUNLUGU];
    for (hedef, kaynak) in baytlar.iter_mut().zip(ad.bytes().filter(u8::is_ascii)) {
        *hedef = kaynak & 0x7F;
    }
    let mut sozcukler = [0u32; DIZIN_AD_SOZCUK];
    for (i, sozcuk) in sozcukler.iter_mut().enumerate() {
        for k in 0..4 {
            *sozcuk = (*sozcuk << 7) | baytlar[i * 4 + k] as u32;
        }
    }
    sozcukler
}

/// Paketlenmiş adı geri çözer; boş (0) karakterler atlanır.
pub fn ad_coz(sozcukler: &[u32]) -> String {
    let mut cikti = String::new();
    for &sozcuk in sozcukler.iter().take(DIZIN_AD_SOZCUK) {
        for k in (0..4).rev() {
            let bayt = ((sozcuk >> (7 * k)) & 0x7F) as u8;
            if bayt != 0 {
                cikti.push(bayt as char);
            }
        }
    }
    cikti
}

/// Disk aygıtının ürettiği hatalar.
#[derive(Debug)]
pub enum DiskHatasi {
    /// İstenen sektör diskin kapasitesi dışında.
    GecersizSektor { sektor: u32, kapasite: usize },
    /// İmaj dosyası sektör boyunun katı değil ya da boş.
    Bicim(String),
    /// Dosya erişim hatası.
    Giris(io::Error),
}

impl fmt::Display for DiskHatasi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DiskHatasi::GecersizSektor { sektor, kapasite } => write!(
                f,
                "gecersiz sektor {sektor} (disk {kapasite} sektor)"
            ),
            DiskHatasi::Bicim(mesaj) => write!(f, "disk imaji bozuk: {mesaj}"),
            DiskHatasi::Giris(hata) => write!(f, "disk dosyasi hatasi: {hata}"),
        }
    }
}

impl std::error::Error for DiskHatasi {}

impl From<io::Error> for DiskHatasi {
    fn from(hata: io::Error) -> Self {
        DiskHatasi::Giris(hata)
    }
}

/// Sektör tabanlı sanal blok depolama aygıtı.
///
/// İmajın tamamı bellekte tutulur; bir dosyaya bağlıysa yazmalar aynı anda
/// dosyaya da işlenir (write-through).
#[derive(Debug)]
pub struct DiskAygiti {
    sozcukler: Vec<u32>,
    sektor_sayisi: usize,
    dosya: Option<File>,
}

impl DiskAygiti {
    /// Sıfırlanmış, dosyaya bağlı olmayan disk (testler ve geçici kullanım).
    pub fn bellekte(sektor_sayisi: usize) -> Self {
        Self {
            sozcukler: vec![0; sektor_sayisi * SEKTOR_BOYU],
            sektor_sayisi,
            dosya: None,
        }
    }

    /// Sözcük dizisinden disk üretir; dizi sektör boyunun katı olmalıdır.
    pub fn sozcuklerden(sozcukler: Vec<u32>) -> Result<Self, DiskHatasi> {
        if sozcukler.is_empty() || !sozcukler.len().is_multiple_of(SEKTOR_BOYU) {
            return Err(DiskHatasi::Bicim(format!(
                "{} sozcuk {SEKTOR_BOYU} katı degil",
                sozcukler.len()
            )));
        }
        let sektor_sayisi = sozcukler.len() / SEKTOR_BOYU;
        Ok(Self {
            sozcukler,
            sektor_sayisi,
            dosya: None,
        })
    }

    /// Ham imaj baytlarından disk üretir (küçük sonlu `u32` dizisi).
    pub fn imajdan(baytlar: &[u8]) -> Result<Self, DiskHatasi> {
        if baytlar.is_empty() || !baytlar.len().is_multiple_of(SEKTOR_BAYT) {
            return Err(DiskHatasi::Bicim(format!(
                "{} bayt {SEKTOR_BAYT} katı degil",
                baytlar.len()
            )));
        }
        let sozcukler = baytlar
            .chunks_exact(4)
            .map(|d| u32::from_le_bytes([d[0], d[1], d[2], d[3]]) & 0x7FFF_FFFF)
            .collect();
        Self::sozcuklerden(sozcukler)
    }

    /// İmaj dosyasını açar ve yazmalar için tutamacı saklar.
    pub fn dosyadan(yol: &Path) -> Result<Self, DiskHatasi> {
        let mut dosya = OpenOptions::new().read(true).write(true).open(yol)?;
        let mut baytlar = Vec::new();
        dosya.read_to_end(&mut baytlar)?;
        let mut disk = Self::imajdan(&baytlar)?;
        disk.dosya = Some(dosya);
        Ok(disk)
    }

    /// Diskin sektör sayısı.
    pub fn sektor_sayisi(&self) -> usize {
        self.sektor_sayisi
    }

    /// Bir sektörün içeriğini kopyalayarak döndürür.
    pub fn sektor_oku(&self, sektor: u32) -> Result<Vec<u32>, DiskHatasi> {
        let bas = self.sektor_basi(sektor)?;
        Ok(self.sozcukler[bas..bas + SEKTOR_BOYU].to_vec())
    }

    /// Bir sektörü yazar; disk bir dosyaya bağlıysa dosyaya da işler.
    pub fn sektor_yaz(&mut self, sektor: u32, veri: &[u32]) -> Result<(), DiskHatasi> {
        if veri.len() != SEKTOR_BOYU {
            return Err(DiskHatasi::Bicim(format!(
                "{} sozcuk yazilamaz, sektor {SEKTOR_BOYU} sozcuk",
                veri.len()
            )));
        }
        let bas = self.sektor_basi(sektor)?;
        for (hedef, &deger) in self.sozcukler[bas..bas + SEKTOR_BOYU].iter_mut().zip(veri) {
            *hedef = deger & 0x7FFF_FFFF;
        }
        if let Some(dosya) = self.dosya.as_mut() {
            let mut tampon = Vec::with_capacity(SEKTOR_BAYT);
            for &deger in veri {
                tampon.extend_from_slice(&(deger & 0x7FFF_FFFF).to_le_bytes());
            }
            dosya.seek(SeekFrom::Start((sektor as u64) * SEKTOR_BAYT as u64))?;
            dosya.write_all(&tampon)?;
            dosya.flush()?;
        }
        Ok(())
    }

    /// Diskin tamamını imaj baytlarına çevirir.
    pub fn bayta_cevir(&self) -> Vec<u8> {
        let mut cikti = Vec::with_capacity(self.sozcukler.len() * 4);
        for &deger in &self.sozcukler {
            cikti.extend_from_slice(&(deger & 0x7FFF_FFFF).to_le_bytes());
        }
        cikti
    }

    fn sektor_basi(&self, sektor: u32) -> Result<usize, DiskHatasi> {
        let indeks = sektor as usize;
        if indeks >= self.sektor_sayisi {
            return Err(DiskHatasi::GecersizSektor {
                sektor,
                kapasite: self.sektor_sayisi,
            });
        }
        Ok(indeks * SEKTOR_BOYU)
    }
}

/// `KONSOL_DURUM` bit 0: gönderme birimi hazır (daima set).
pub const DURUM_TX_HAZIR: u32 = 1 << 0;
/// `KONSOL_DURUM` bit 1: okunmayı bekleyen girdi var.
pub const DURUM_RX_HAZIR: u32 = 1 << 1;

/// IRQ0 hattı: zamanlayıcı taştı.
pub const IRQ_ZAMANLAYICI: u32 = 1 << 0;
/// IRQ1 hattı: konsoldan yeni bayt geldi.
pub const IRQ_UART_RX: u32 = 1 << 1;
/// IRQ2 hattı: VPU dikey boşluğa (V-Blank) girdi.
pub const IRQ_VSYNC: u32 = 1 << 2;
/// IRQ4 — ağ aktarımı bitti ya da hata verdi (vektör 20).
pub const IRQ_AG: u32 = 1 << 4;

/// Adresin çevre birimi penceresine düşüp düşmediğini söyler.
///
/// Pencere veri bölgesindedir; bit 30 işaretli kod adresleri aralığın dışında
/// kaldığı için ayrıca denetlenmeleri gerekmez.
#[inline]
pub const fn mmio_mu(adres: u32) -> bool {
    adres >= MMIO_TABANI && adres <= MMIO_TAVANI
}

/// İşlemcinin dış dünyaya bağlandığı arayüz.
///
/// Testlerde tampon, gerçek çalıştırmada terminal takılabilsin diye
/// [`Cpu`](crate::Cpu) bu arayüzü `Box<dyn IoArayuzu>` olarak tutar.
pub trait IoArayuzu {
    /// Bir baytı çıkışa gönderir.
    fn tx_yaz(&mut self, bayt: u8);
    /// Bekleyen bir bayt varsa tüketip döner; yoksa `None` (bloklamaz).
    fn rx_oku(&mut self) -> Option<u8>;
    /// Kuyrukta okunmayı bekleyen bayt olup olmadığını söyler.
    fn rx_hazir_mi(&self) -> bool;

    /// Cihazın son çağrıdan bu yana biriktirdiği IRQ hatları; okununca temizlenir.
    ///
    /// Varsayılan uygulama kesme üretmez; yalnızca kesme kaynağı olan cihazlar
    /// bunu geçersiz kılar. İşlemci bu yoklamayı ancak kesmeler etkinken yapar,
    /// bu yüzden cihaz olayları kendi içinde biriktirmeli, kaybetmemelidir.
    fn kesme_bitlerini_al(&mut self) -> u32 {
        0
    }
}

/// Hiçbir şey yapmayan G/Ç cihazı: çıkış yutulur, giriş daima boştur.
///
/// [`Cpu::yeni`](crate::Cpu::yeni) varsayılan olarak bunu kullanır; böylece
/// kütüphaneyi kullanan kod açıkça istemedikçe terminale dokunulmaz.
#[derive(Debug, Default, Clone, Copy)]
pub struct BosIo;

impl IoArayuzu for BosIo {
    fn tx_yaz(&mut self, _bayt: u8) {}

    fn rx_oku(&mut self) -> Option<u8> {
        None
    }

    fn rx_hazir_mi(&self) -> bool {
        false
    }
}

/// Bellek içi tamponlarla çalışan G/Ç cihazı (testler ve gömme için).
#[derive(Debug)]
pub struct TamponIo {
    girdi: VecDeque<u8>,
    cikti: Arc<Mutex<Vec<u8>>>,
    /// Henüz IRQ olarak bildirilmemiş giriş baytı sayısı.
    bildirilmemis: usize,
}

impl TamponIo {
    /// Girdisi boş bir tampon cihazı üretir.
    pub fn yeni() -> Self {
        Self::girdiyle(&[])
    }

    /// Verilen baytları giriş kuyruğuna koyarak üretir.
    pub fn girdiyle(girdi: &[u8]) -> Self {
        Self {
            girdi: girdi.iter().copied().collect(),
            cikti: Arc::new(Mutex::new(Vec::new())),
            bildirilmemis: girdi.len(),
        }
    }

    /// Çıkış tamponunun paylaşılan tutamacı.
    ///
    /// Cihaz işlemciye taşındıktan sonra da yazılanlar bu tutamaçtan okunur.
    pub fn cikti_tutamaci(&self) -> Arc<Mutex<Vec<u8>>> {
        Arc::clone(&self.cikti)
    }
}

impl Default for TamponIo {
    fn default() -> Self {
        Self::yeni()
    }
}

impl IoArayuzu for TamponIo {
    fn tx_yaz(&mut self, bayt: u8) {
        self.cikti.lock().expect("cikti kilidi").push(bayt);
    }

    fn rx_oku(&mut self) -> Option<u8> {
        self.girdi.pop_front()
    }

    fn rx_hazir_mi(&self) -> bool {
        !self.girdi.is_empty()
    }

    /// Her giriş baytı için bir kez IRQ1 üretir; böylece kesme güdümlü
    /// programlar testlerde gerçek terminaldeki gibi bayt başına uyanır.
    fn kesme_bitlerini_al(&mut self) -> u32 {
        if self.bildirilmemis > 0 {
            self.bildirilmemis -= 1;
            IRQ_UART_RX
        } else {
            0
        }
    }
}

/// Gerçek terminale bağlanan G/Ç cihazı.
///
/// Çıkış her baytta `stdout`'a yazılıp boşaltılır. Giriş, `stdin`'i ayrı bir
/// iş parçacığında okuyup kuyruğa alan bir okuyucudan beslenir; böylece
/// `rx_oku` hiçbir zaman bloklamaz. Okuyucu, program `KONSOL_OKU` veya
/// `KONSOL_DURUM` yazmacına ilk kez dokunana kadar başlatılmaz.
///
/// Terminal satır arabellekli olduğu için baytlar kuyruğa ancak kullanıcı
/// Enter'a bastığında girer; ham (raw) kip için işletim sistemi çağrıları
/// gerekir ve bu çekirdek harici bağımlılık kullanmaz.
pub struct TerminalIo {
    kuyruk: Arc<Mutex<VecDeque<u8>>>,
    /// Okuyucunun kuyruğa attığı, henüz IRQ olarak bildirilmemiş bayt sayısı.
    bildirilmemis: Arc<AtomicU32>,
    baslatici: Once,
}

impl TerminalIo {
    /// Okuyucusu henüz başlatılmamış bir terminal cihazı üretir.
    pub fn yeni() -> Self {
        Self {
            kuyruk: Arc::new(Mutex::new(VecDeque::new())),
            bildirilmemis: Arc::new(AtomicU32::new(0)),
            baslatici: Once::new(),
        }
    }

    fn okuyucuyu_baslat(&self) {
        let kuyruk = Arc::clone(&self.kuyruk);
        let bildirilmemis = Arc::clone(&self.bildirilmemis);
        self.baslatici.call_once(move || {
            std::thread::spawn(move || {
                let mut tampon = [0u8; 256];
                let mut girdi = io::stdin();
                loop {
                    match girdi.read(&mut tampon) {
                        Ok(0) | Err(_) => break, // EOF veya okuma hatası
                        Ok(n) => {
                            kuyruk
                                .lock()
                                .expect("kuyruk kilidi")
                                .extend(&tampon[..n]);
                            // Her gelen bayt bir IRQ1 olayidir.
                            bildirilmemis.fetch_add(n as u32, Ordering::Release);
                        }
                    }
                }
            });
        });
    }
}

impl Default for TerminalIo {
    fn default() -> Self {
        Self::yeni()
    }
}

impl IoArayuzu for TerminalIo {
    fn tx_yaz(&mut self, bayt: u8) {
        let mut cikti = io::stdout();
        // Konsola yazamamak programı durdurmaz; boru kapanmış olabilir.
        let _ = cikti.write_all(&[bayt]);
        let _ = cikti.flush();
    }

    fn rx_oku(&mut self) -> Option<u8> {
        self.okuyucuyu_baslat();
        self.kuyruk.lock().expect("kuyruk kilidi").pop_front()
    }

    fn rx_hazir_mi(&self) -> bool {
        self.okuyucuyu_baslat();
        !self.kuyruk.lock().expect("kuyruk kilidi").is_empty()
    }

    fn kesme_bitlerini_al(&mut self) -> u32 {
        // Kesme gudumlu programlar rx_oku'yu ISR icinde cagirir; okuyucunun
        // burada da baslatilmasi gerekir, aksi halde hic IRQ gelmez.
        self.okuyucuyu_baslat();
        let dustu = self
            .bildirilmemis
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1));
        if dustu.is_ok() {
            IRQ_UART_RX
        } else {
            0
        }
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn pencere_sinirlari() {
        assert!(!mmio_mu(MMIO_TABANI - 1));
        assert!(mmio_mu(MMIO_TABANI));
        assert!(mmio_mu(MMIO_TAVANI));
        assert!(!mmio_mu(MMIO_TAVANI + 1));
        // Kod adresleri pencereye düşmez.
        assert!(!mmio_mu(crate::KOD_BITI | MMIO_KONSOL_YAZ));
    }

    #[test]
    fn bos_cihaz_sessizdir() {
        let mut io = BosIo;
        io.tx_yaz(b'x');
        assert_eq!(io.rx_oku(), None);
        assert!(!io.rx_hazir_mi());
    }

    #[test]
    fn tampon_cihaz_gidis_donus() {
        let mut io = TamponIo::girdiyle(b"ab");
        let cikti = io.cikti_tutamaci();
        assert!(io.rx_hazir_mi());
        assert_eq!(io.rx_oku(), Some(b'a'));
        assert_eq!(io.rx_oku(), Some(b'b'));
        assert!(!io.rx_hazir_mi());
        assert_eq!(io.rx_oku(), None);
        io.tx_yaz(b'H');
        io.tx_yaz(b'i');
        assert_eq!(&*cikti.lock().unwrap(), b"Hi");
    }
}
