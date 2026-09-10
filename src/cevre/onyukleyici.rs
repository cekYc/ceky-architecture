//! Donanımsal maske ROM: sıfırıncı aşama önyükleyici (IPL).
//!
//! `RESET` anında `SK` doğrudan buraya konur. ROM diskin sektör 0'ındaki kök
//! dizini okur, önyükleme bayrağını doğrular ve işletim sistemini DMA ile kod
//! bölgesinin başına döküp denetimi ona devreder. Ana bilgisayarın belleğe
//! hiçbir müdahalesi yoktur: `ceky baslat` yalnızca imajı disk denetleyicisine
//! bağlar ve işlemciyi serbest bırakır.
//!
//! # ROM neden kod bölgesinin tepesinde?
//!
//! Şartname ROM'u `0x7FFF_0000`'a koyuyordu. Bu komut kümesiyle mümkün değil:
//! `ATLA`, `CAGIR` ve koşullu dallanmalar hedefi **22 bitlik mutlak kod
//! ofseti** olarak taşır (`imm22`), dolayısıyla `0x3FFF_0000` ofsetindeki bir
//! yordam kendi içinde ne döngü kurabilir ne de bir koşulu sınayabilirdi —
//! IPL'in ikisine de ihtiyacı var. ROM bu yüzden kod bölgesinin **son 64
//! sözcüğüne** ([`ROM_TABANI`]) yerleştirildi.
//!
//! Şartnamenin asıl güvenlik gerekçesi korunuyor, hatta güçleniyor: ROM
//! aralığı donanımda **yazılamaz**. `KOD_YAZMA_IZNI` açıkken bile, DMA ile
//! bile oraya yazılamaz; dolayısıyla yükleyici hiçbir koşulda kendi kodunu
//! ezemez.

use crate::derleyici::derle;
use crate::KOD_BITI;

use std::sync::OnceLock;

/// ROM'un sözcük sayısı.
pub const ROM_BOYU: usize = 128;
/// ROM'un kod bölgesindeki ofseti (varsayılan 65536 sözcüklük bölgenin sonu).
pub const ROM_OFSETI: u32 = 0x1_0000 - ROM_BOYU as u32;
/// `RESET` vektörünün gösterdiği adres.
pub const ROM_TABANI: u32 = KOD_BITI | ROM_OFSETI;

/// Kök dizinin DMA ile okunduğu `@data` tamponu.
pub const DIZIN_TAMPONU: u32 = 0x0000_1000;

/// Maske ROM'unun kaynağı.
///
/// Şartnamedeki yedi adımın karşılığıdır; tek eklenti adım 5'in ikinci
/// yarısıdır: işletim sisteminin **veri** görüntüsü de diskten getirilir.
/// Kod bölgesi yüklenmiş olsa bile arena ve çerçeve işaretçileri sıfır
/// kalırsa program ilk `alloc`'ta çöker — ana bilgisayar aracılı yüklemede bu
/// sözcükleri `ikiliyi_yukle` koyuyordu, özerk açılışta koyacak kimse yok.
///
/// Yorumlardaki `; dN` o noktadaki pencere derinliğidir. ROM hiçbir çalışma
/// alanı kullanmaz ve devretmeden önce pencereyi **tamamen boşaltır**:
/// bırakılan her yuva işletim sisteminin yuvasından çalınırdı.
///
/// # Neden `DISK_DURUM` yoklanıyor?
///
/// Öykünülen denetleyicide aktarım `DISK_KOMUT` yazmasının içinde biter;
/// silikonda bitmez. `donanim/disk_denetleyici.v` bir sektörü yaklaşık 8500
/// çevrimde getirir ve o süre boyunca `MESGUL` biti yukarıda kalır. Yoklama
/// olmasaydı ROM henüz yazılmamış belleği okurdu. Öykünücüde bedeli üç
/// komuttur: durum zaten `BOSTA` olduğu için döngü ilk turda çıkar. `HATA`
/// (2) de döngüyü kırar — ROM hatada asılmaz, önceki davranışını sürdürür.
pub const ROM_KAYNAGI: &str = r#"
.kod
    .adres 0xFF80

IPL:
    ; --- 1. Disk denetimi ---------------------------------------------------
    ; Kart ilklendirmesi surerken denetleyici MESGUL der; once o biter.
    ; Kart yoksa SPI zaman asimina girer, MESGUL duser ve kapasite 0 okunur.
    YUKLE 0xFE10                    ; d1: Y0 = disk yazmac tabani (kalici)
    YUKLE 0                         ; d2: yoklama icin gecici yuva
ILK_BEKLE:
    AL [Y1 +3] -> Y0                ; Y0 = DISK_DURUM
    TOPLA_S Y0, -1                  ; MESGUL(1) -> 0
    SIFSA Y0, ILK_BEKLE
    AL [Y1 +4] -> Y0                ; Y0 = DISK_KAPASITE
    SIFSA Y0, DISK_YOK
    AT                              ; d1: Y0 = 0xFE10

    ; --- 2. Kok dizini oku: sektor 0 -> @data[0x1000] -----------------------
    YUKLE 0                         ; d2
    YAZ Y0 -> [Y1 +0]               ; DISK_SEKTOR = 0
    YUKLE 0x1000                    ; d3
    YAZ Y0 -> [Y2 +1]               ; DISK_RAM_HEDEF = 0x1000
    YUKLE 1                         ; d4
    YAZ Y0 -> [Y3 +2]               ; DISK_KOMUT = OKU
KOK_BEKLE:
    AL [Y3 +3] -> Y0                ; Y0 = DISK_DURUM (sabit 1 artik gereksiz)
    TOPLA_S Y0, -1                  ; MESGUL(1) -> 0; BOSTA ve HATA dongudan cikar
    SIFSA Y0, KOK_BEKLE
    AT
    AT
    AT                              ; d1: Y0 = 0xFE10

    ; --- 3. Onyukleme kaydini dogrula ---------------------------------------
    YUKLE 0x1007                    ; d2: kayit 0'in bayrak sozcugu
    AL [Y0 +0] -> Y0                ; Y0 = bayraklar | (yukleme << 8)
    YUKLE 1                         ; d3
    VE Y1, Y0 -> Y1                 ; Y1 = bayraklar & OTOMATIK_BOOT
    AT                              ; d2: Y0 = bayrak biti, Y1 = 0xFE10
    SIFSA Y0, ONYUKLENEMEZ
    AT                              ; d1

    ; --- 4. W^X kapisini ac -------------------------------------------------
    YUKLE 1                         ; d2
    YAZ Y0 -> [Y1 +5]               ; KOD_YAZMA_IZNI (0xFE15) = 1
    AT                              ; d1

    ; --- 5a. Kod bolumu: sektorleri 0x40000000'a dok ------------------------
    YUKLE 0x1005                    ; d2
    AL [Y0 +0] -> Y0                ; Y0 = kod sektor adedi
    YUKLE 0x1004                    ; d3
    AL [Y0 +0] -> Y0                ; Y0 = LBA
    YUKLE 1                         ; d4
    YUKLE 30                        ; d5
    SOL Y1, Y0 -> Y1                ; Y1 = 1 << 30 = kod bolgesi tabani
    AT                              ; d4: Y0=hedef Y1=LBA Y2=adet Y3=0xFE10
KOD_DONGUSU:
    YAZ Y1 -> [Y3 +0]               ; DISK_SEKTOR = LBA
    YAZ Y0 -> [Y3 +1]               ; DISK_RAM_HEDEF = hedef
    YUKLE 1                         ; d5
    YAZ Y0 -> [Y4 +2]               ; DISK_KOMUT = OKU
KOD_BEKLE:
    AL [Y4 +3] -> Y0
    TOPLA_S Y0, -1
    SIFSA Y0, KOD_BEKLE
    AT                              ; d4
    TOPLA_S Y0, 64
    TOPLA_S Y1, 1
    TOPLA_S Y2, -1
    DEGSA Y2, KOD_DONGUSU

    ; --- 6. W^X kapisini kilitle --------------------------------------------
    YUKLE 0                         ; d5
    YAZ Y0 -> [Y4 +5]               ; KOD_YAZMA_IZNI = 0
    AT
    AT
    AT
    AT                              ; d1: Y0 = 0xFE10

    ; --- 5b. Veri bolumu: kod bolgesi disinda, izin gerektirmez -------------
    YUKLE 0x100A                    ; d2
    AL [Y0 +0] -> Y0                ; Y0 = veri sektor adedi
    SIFSA Y0, VERI_BITTI            ; 0 ise bu programin verisi yok
    YUKLE 0x1009                    ; d3
    AL [Y0 +0] -> Y0                ; Y0 = veri LBA
    YUKLE 0x1008                    ; d4
    AL [Y0 +0] -> Y0                ; Y0 = veri tabani (hedef)
VERI_DONGUSU:
    YAZ Y1 -> [Y3 +0]               ; DISK_SEKTOR = LBA
    YAZ Y0 -> [Y3 +1]               ; DISK_RAM_HEDEF = hedef
    YUKLE 1                         ; d5
    YAZ Y0 -> [Y4 +2]               ; DISK_KOMUT = OKU
VERI_BEKLE:
    AL [Y4 +3] -> Y0
    TOPLA_S Y0, -1
    SIFSA Y0, VERI_BEKLE
    AT                              ; d4
    TOPLA_S Y0, 64
    TOPLA_S Y1, 1
    TOPLA_S Y2, -1
    DEGSA Y2, VERI_DONGUSU
    AT
    AT                              ; d2: iki dal da burada bulusur
VERI_BITTI:
    AT
    AT                              ; d0: pencere isletim sistemine bos devredilir

    ; --- 7. Kontrolu devret -------------------------------------------------
    ; Giris ofseti daima 0'dir: `ATLA` hedefi gomulu bir sabittir, maske ROM'u
    ; da kendini yamalayamaz. `disk-olustur --boot` bunu uretim aninda
    ; dogrular, dolayisiyla burada denetim gerekmez.
    ATLA 0

DISK_YOK:
    YUKLE 0xFE16
    YUKLE 1
    YAZ Y0 -> [Y1 +0]               ; ONYUKLEME_HATASI = DISK_YOK
    DUR

ONYUKLENEMEZ:
    YUKLE 0xFE16
    YUKLE 2
    YAZ Y0 -> [Y1 +0]               ; ONYUKLEME_HATASI = ONYUKLENEMEZ
    DUR
"#;

/// ROM'un sözcükleri; ilk çağrıda kaynaktan üretilir.
///
/// Süreç başına bir kez montajlanır: ROM'u elle kodlanmış sözcük dizisi olarak
/// tutmak kaynağıyla sessizce ayrışabilirdi.
pub fn rom() -> &'static [u32] {
    static ROM: OnceLock<Vec<u32>> = OnceLock::new();
    ROM.get_or_init(|| {
        let ikili = derle(ROM_KAYNAGI).expect("maske ROM kaynagi derlenmeli");
        assert_eq!(
            ikili.kod_tabani, ROM_TABANI,
            "ROM kaynagi ROM_TABANI'na yerlesmeli"
        );
        assert!(
            ikili.kod.len() <= ROM_BOYU,
            "maske ROM {} sozcuk, sinir {ROM_BOYU}",
            ikili.kod.len()
        );
        let mut kod = ikili.kod;
        kod.resize(ROM_BOYU, 0);
        kod
    })
}

/// Adres maske ROM'unun içinde mi?
#[inline]
pub fn rom_icinde(adres: u32) -> bool {
    adres >= ROM_TABANI && adres < ROM_TABANI + ROM_BOYU as u32
}

/// ROM sözcüğünü okur; adres aralık dışıysa `None`.
#[inline]
pub fn rom_oku(adres: u32) -> Option<u32> {
    rom_icinde(adres).then(|| rom()[(adres - ROM_TABANI) as usize])
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::komut::{
        Komut, OP_AL, OP_AT, OP_ATLA, OP_DEGSA, OP_DUR, OP_SIFSA, OP_SOL, OP_TOPLA_S, OP_YUKLE,
    };

    #[test]
    fn rom_sinira_sigar() {
        let ikili = derle(ROM_KAYNAGI).expect("derlenmeli");
        // Sartnamenin "en fazla 24 sozcuk" hedefi bu komut kumesinde tutmuyor:
        // yigin makinesinde her MMIO yazmasi YUKLE + YAZ + AT ister ve IPL iki
        // DMA dongusu isletir. 76 sozcuktu; uc DISK_DURUM yoklamasi (her biri
        // uc komut) 85'e, kart ilklendirmesini bekleyen acilis yoklamasi da
        // 88'e cikardi. Sinir bekciligi burada.
        assert_eq!(ikili.kod.len(), 88, "IPL boyu beklenmedik sekilde degisti");
        assert!(ikili.kod.len() <= ROM_BOYU);
        assert_eq!(rom().len(), ROM_BOYU, "ROM tam boyuna dolgulanir");
    }

    #[test]
    fn rom_beklenen_komutlarla_baslar() {
        // Kaynak ile sozcukler arasindaki bagi sinar: ROM once disk yazmac
        // tabanini kurar, denetleyici MESGUL demeyi birakana kadar bekler,
        // sonra kapasiteye bakip sifirsa dallanir.
        let opkodlar: Vec<u32> = rom().iter().map(|&k| Komut::coz(k).opkod).collect();
        assert_eq!(opkodlar[0], OP_YUKLE, "YUKLE 0xFE10");
        assert_eq!(opkodlar[1], OP_YUKLE, "yoklama icin gecici yuva");
        assert_eq!(opkodlar[2], OP_AL, "AL [Y1 +3] -> Y0 (DISK_DURUM)");
        assert_eq!(opkodlar[3], OP_TOPLA_S, "MESGUL(1) -> 0");
        assert_eq!(opkodlar[4], OP_SIFSA, "mesgulse bekle");
        assert_eq!(opkodlar[5], OP_AL, "AL [Y1 +4] -> Y0 (DISK_KAPASITE)");
        assert_eq!(opkodlar[6], OP_SIFSA, "disk yoksa dallan");
        assert_eq!(opkodlar[7], OP_AT);
        // Dongu ve devretme komutlari da uretilmis olmali.
        assert!(opkodlar.contains(&OP_DEGSA), "DMA dongusu");
        assert!(opkodlar.contains(&OP_SOL), "kod bolgesi tabani");
        assert!(opkodlar.contains(&OP_TOPLA_S), "sektor sayaci");
        assert!(opkodlar.contains(&OP_DUR), "hata dallarinda DUR");
        let devret = rom()
            .iter()
            .map(|&k| Komut::coz(k))
            .find(|k| k.opkod == OP_ATLA)
            .expect("devretme komutu");
        assert_eq!(devret.imm22, 0, "ATLA 0: giris ofseti daima kod tabaninda");
    }

    #[test]
    fn rom_adres_araligi_dogrudur() {
        assert!(rom_icinde(ROM_TABANI));
        assert!(rom_icinde(ROM_TABANI + ROM_BOYU as u32 - 1));
        assert!(!rom_icinde(ROM_TABANI - 1));
        assert!(!rom_icinde(ROM_TABANI + ROM_BOYU as u32));
        assert!(!rom_icinde(KOD_BITI));
        assert_eq!(rom_oku(ROM_TABANI), Some(rom()[0]));
        assert_eq!(rom_oku(KOD_BITI), None);
    }
}
