//! İşlemci çekirdeği: durum, yığın penceresi, bellek koruması ve yürütme döngüsü.

use std::fmt;

use crate::cevre::{
    mmio_mu, BosIo, DiskAygiti, IoArayuzu, DISK_BOSTA, DISK_HATA, DISK_KOMUT_OKU, DISK_KOMUT_YAZ,
    DURUM_RX_HAZIR, DURUM_TX_HAZIR, IRQ_ZAMANLAYICI, MMIO_BAGLAM_KAYDET, MMIO_BAGLAM_YUKLE,
    MMIO_CIKIS, MMIO_DISK_KAPASITE, MMIO_DISK_KOMUT, MMIO_DISK_RAM_HEDEF, MMIO_DISK_SEKTOR,
    MMIO_TUZAK_SK,
    MMIO_DISK_DURUM, MMIO_KESME_MASKESI, MMIO_KOD_YAZMA_IZNI, MMIO_KONSOL_DURUM, MMIO_KONSOL_OKU,
    MMIO_BLIT_HEDEF, MMIO_BLIT_RENK, MMIO_BLIT_UZUNLUK, MMIO_KONSOL_YAZ, MMIO_SAYAC_DOKULME,
    MMIO_SAYAC_DOLMA, MMIO_SAYAC_KOMUT, MMIO_TABANI, MMIO_TAVANI, MMIO_VPU_DURUM,
    MMIO_VPU_FB_TABAN, MMIO_VPU_FPS_LIMIT, MMIO_VPU_GENISLIK, MMIO_VPU_KARE_SAYAC,
    IRQ_AG, MMIO_ONYUKLEME_HATASI, MMIO_VPU_KONTROL, MMIO_VPU_YUKSEKLIK, MMIO_WNIC_DURUM,
    MMIO_WNIC_KOMUT, MMIO_WNIC_KONTROL, MMIO_WNIC_RAM_HEDEF, MMIO_WNIC_URL_PTR,
    MMIO_WNIC_UZUNLUK, MMIO_ZAMANLAYICI, WNIC_AZAMI_URL,
    MMIO_ZAMANLAYICI_ESIK, ONYUKLEME_DISK_YOK, SEKTOR_BOYU,
};
use crate::cevre::{
    KESME_BAYRAK_DERINLIK_KAYDIRMA, KESME_BAYRAK_IE, KESME_BAYRAK_TAHLIYE, MMIO_KESME_BAYRAK,
    MMIO_KESME_SK, MMIO_ZAMANLAYICI_KONTROL, MMIO_ZAMANLAYICI_PERIYOT, MMIO_ZAMANLAYICI_SAYAC,
    ZAMANLAYICI_ETKIN, ZAMANLAYICI_IRQ, ZAMANLAYICI_TAHLIYE,
};
use crate::cevre::onyukleyici;
use crate::cevre::wnic::{
    AgTasiyici, Sonuc, Wnic, WNIC_KOMUT_GET, WNIC_KOMUT_IPTAL, WNIC_KOMUT_TEMIZLE,
};
use crate::cevre::vpu::{Vpu, EKRAN_GENISLIK, EKRAN_YUKSEKLIK};
use crate::cevre::{
    Fare, Klavye, GIRDI_FARE_DEGISTI, GIRDI_KLAVYE_HAZIR, IRQ_VSYNC, MMIO_FARE_DURUM,
    MMIO_FARE_X, MMIO_FARE_Y, MMIO_GIRDI_DURUM, MMIO_KLAVYE_KOD,
};
use crate::komut::*;
use crate::{
    isaretli, kelime, Komut, ADRES_OFSET_MASKESI, KELIME_MASKESI, KOD_BITI, PENCERE_BOYU,
};

/// Varsayılan veri bölgesi boyu (kelime).
///
/// Çerçeve tamponları `0x0001_0000`..`0x0003_57FF` aralığındadır (bkz.
/// [`crate::cevre::vpu`]); varsayılan veri bölgesi ikisini de kapsayacak
/// kadar geniş olmalıdır.
pub const VARSAYILAN_VERI_BOYU: usize = 1 << 18;
/// Varsayılan kod bölgesi boyu (kelime).
pub const VARSAYILAN_KOD_BOYU: usize = 1 << 16;
/// Varsayılan dökülme (spill) alanı taban adresi — veri bölgesinin sonuna yakın.
pub const VARSAYILAN_DOKULME_TABANI: u32 = 0xF000;
/// Varsayılan dökülme alanı kapasitesi (kelime).
///
/// `0xF000 + 0xE00 = 0xFE00`: alan tam olarak çevre birimi penceresinin
/// başladığı yerde biter, onunla çakışmaz.
pub const VARSAYILAN_DOKULME_KAPASITESI: usize = 0x0E00;
/// Varsayılan dönüş yığını kapasitesi (kelime).
pub const VARSAYILAN_DONUS_KAPASITESI: usize = 256;
/// Varsayılan kesme yığını derinliği (iç içe kesme sayısı).
pub const VARSAYILAN_KESME_KAPASITESI: usize = 32;

// --- Vektör tablosu ----------------------------------------------------------

/// Vektör tablosunun ilk adresi (veri bölgesi).
pub const VEKTOR_TABANI: u32 = 0x0000;
/// Vektör tablosunun son adresi (dâhil).
pub const VEKTOR_TAVANI: u32 = 0x00FF;

/// 0 — sıfırlama: işlemci başlarken `SK` buradan yüklenir.
pub const VEKTOR_SIFIRLAMA: u32 = 0;
/// 1 — tanımsız opcode istisnası.
pub const VEKTOR_GECERSIZ_KOMUT: u32 = 1;
/// 2 — bellek koruma veya adres ihlali istisnası.
pub const VEKTOR_BELLEK_IHLAL: u32 = 2;
/// 3 — sıfıra bölme istisnası.
pub const VEKTOR_SIFIR_BOLME: u32 = 3;
/// 4 — yığın taşması istisnası.
pub const VEKTOR_YIGIN_TASMA: u32 = 4;
/// 5 — dönüş yığını boşalması: `DON` boş yığına uygulandı.
///
/// Ön alımlı çekirdek bunu "görev bitti" olarak kullanır. Bir görevin en dış
/// çerçevesinden dönmesi tanım gereği boş bir dönüş yığınına düşer: kimse onu
/// `CAGIR` ile çağırmamıştır, çizelgeleyici `KDON` ile fırlatmıştır. Vektör
/// kurulu değilken davranış değişmez — tuzak yayılır ve makine durur.
pub const VEKTOR_DONUS_BOSALMA: u32 = 5;
/// 16 — IRQ0 (zamanlayıcı). IRQ hattı `n`, `VEKTOR_IRQ0 + n` vektörünü kullanır.
pub const VEKTOR_IRQ0: u32 = 16;
/// 17 — IRQ1 (konsol girişi).
pub const VEKTOR_IRQ1: u32 = 17;
/// 18 — IRQ2 (VPU dikey boşluk).
pub const VEKTOR_IRQ2: u32 = 18;
/// 32 — `SISTEM` komutunun yazılımsal kesmesi.
pub const VEKTOR_SISTEM: u32 = 32;

// --- Görev kontrol bloğu (TCB) -----------------------------------------------

/// TCB başlığının sözcük sayısı.
pub const TCB_BOYU: usize = 16;
/// `+0` — program sayacı.
pub const TCB_SK: u32 = 0;
/// `+1` — dairesel pencere tepe indeksi.
pub const TCB_TOS_PTR: u32 = 1;
/// `+2..+9` — pencerenin ham sözcükleri (`Yk = pencere[(tos_ptr + k) % 8]`).
pub const TCB_PENCERE: u32 = 2;
/// `+10` — dökülme yığınındaki eleman sayısı.
pub const TCB_DOKULME_BOYUTU: u32 = 10;
/// `+11` — dönüş yığınındaki eleman sayısı.
pub const TCB_DONUS_BOYUTU: u32 = 11;
/// `+12` — penceredeki geçerli eleman sayısı (rezerve alanın tanımlı kullanımı).
///
/// Şartnamedeki `REZERVE` alanının ilk sözcüğüdür. Pencere doluluğu olmadan
/// bağlam tekrar kurulamaz: `DOKULME_BOYUTU` sıfırken derinlik 0..8 arasında
/// herhangi bir değer olabilir.
pub const TCB_DERINLIK: u32 = 12;
/// `+13` — görevin kesme etkin (IE) bayrağı; rezerve alanın ikinci sözcüğü.
pub const TCB_KESME_ETKIN: u32 = 13;
/// Her göreve ayrılan dökülme yedekleme alanının kapasitesi (sözcük).
pub const TCB_DOKULME_KAPASITESI: usize = 64;
/// Her göreve ayrılan dönüş yığını yedekleme alanının kapasitesi (sözcük).
pub const TCB_DONUS_KAPASITESI: usize = 32;
/// Dökülme yedekleme alanının TCB başına göre ofseti.
pub const TCB_DOKULME_ALANI: u32 = TCB_BOYU as u32;
/// Dönüş yığını yedekleme alanının TCB başına göre ofseti.
pub const TCB_DONUS_ALANI: u32 = TCB_DOKULME_ALANI + TCB_DOKULME_KAPASITESI as u32;
/// Bir görevin kapladığı toplam sözcük sayısı (başlık + iki yedekleme alanı).
pub const TCB_TOPLAM_BOYU: usize = TCB_BOYU + TCB_DOKULME_KAPASITESI + TCB_DONUS_KAPASITESI;

/// Kesmeye dallanırken saklanan tam işlemci bağlamı.
///
/// Kesme yordamı kesilen görevin penceresi üzerinde çalışır; `KDON` bu
/// çerçevedeki durumu geri yükler, dolayısıyla yordamın pencerede yaptığı
/// değişiklikler kalıcı olmaz. Sonuç aktarımı bellek üzerinden yapılır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KesmeCercevesi {
    /// Kesilen komuttan sonraki `SK`.
    pub donus_sk: u32,
    /// Kesilmeden önceki `kesme_etkin` durumu.
    pub onceki_ie: bool,
    /// Dairesel pencere tepe indeksi.
    pub tos_ptr: usize,
    /// Pencerenin ham sözcükleri.
    pub pencere: [u32; PENCERE_BOYU],
    /// Penceredeki geçerli eleman sayısı.
    ///
    /// Şartnamedeki alan listesinde yoktur ama zorunludur: dökülme yığını
    /// boşken pencere doluluğu başka hiçbir alandan çıkarılamaz.
    pub derinlik: usize,
    /// Görevin dönüş yığını.
    pub donus_yigini: Vec<u32>,
    /// Görevin RAM'e dökülmüş yığın elemanları (en eskiden en yeniye).
    pub dokulme_yigini: Vec<u32>,
    /// Bu kesmeye girilirken pencere tahliye edildi mi.
    ///
    /// Yalnızca bilgilendiricidir: `KDON` çerçeveyi her hâlde eksiksiz geri
    /// yükler. `KESME_BAYRAK` bunu okur.
    pub tahliye: bool,
}

/// Bellek erişim hatasının nedeni.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultKind {
    /// Adres, hedef bölgenin (kod veya veri) sınırları dışında.
    OutOfRange,
    /// `YAZ` komutu bit 30 işaretli (kod) bir adrese yazmaya çalıştı.
    WriteToCode,
    /// `SK` kod alanı dışına (bit 30 = 0) düştü.
    PcInDataSpace,
    /// Program yükleyici çevre birimi penceresine yazmaya çalıştı.
    MmioWindow,
}

/// İşlemcinin ürettiği tuzaklar (trap). Bir tuzak yürütmeyi keser; işlemci
/// durumu tuzağı üreten komutun ortasında donmuş hâlde kalır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuTrap {
    /// Tanımsız opcode.
    InvalidOpcode { opcode: u32, pc: u32 },
    /// Bellek koruması veya adres sınırı ihlali.
    MemoryFault { address: u32, kind: FaultKind },
    /// `BOL` veya `KAL` sıfır bölene uygulandı.
    DivideByZero { pc: u32 },
    /// Yığında olmayan bir eleman okundu/yazıldı ya da boş yığından çekildi.
    StackUnderflow { requested: usize, depth: usize },
    /// Dökülme alanı doldu; pencereden RAM'e taşınacak yer kalmadı.
    StackOverflow { capacity: usize },
    /// `DON` boş dönüş yığınına uygulandı.
    ReturnStackUnderflow { pc: u32 },
    /// `CAGIR` dönüş yığını kapasitesini aştı.
    ReturnStackOverflow { capacity: usize },
    /// Kesme yığını doldu; büyük olasılıkla istisna döngüsü var.
    InterruptStackOverflow { capacity: usize },
    /// `KDON` boş kesme yığınına uygulandı.
    InterruptStackUnderflow { pc: u32 },
    /// Dallanılacak vektör kurulu değil (hücre kod adresi taşımıyor).
    MissingVector { vector: u32, pc: u32 },
    /// Bağlam kaydetme/yükleme kesme çerçevesi olmadan istendi.
    MissingInterruptFrame { pc: u32 },
    /// Maske ROM'u açılışta bağlı bir disk bulamadı.
    NoBootDevice,
    /// Disk bağlı ama kök dizininde `OTOMATIK_BOOT` bayraklı kayıt yok.
    NonBootableDisk,
}

impl fmt::Display for CpuTrap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CpuTrap::InvalidOpcode { opcode, pc } => {
                write!(f, "tanimsiz opcode 0x{opcode:02X} (SK=0x{pc:08X})")
            }
            CpuTrap::MemoryFault { address, kind } => {
                let sebep = match kind {
                    FaultKind::OutOfRange => "adres bolge sinirlari disinda",
                    FaultKind::WriteToCode => "kod alanina yazma girisimi",
                    FaultKind::PcInDataSpace => "SK veri alanina dustu",
                    FaultKind::MmioWindow => "cevre birimi penceresine program yuklenemez",
                };
                write!(f, "bellek hatasi: {sebep} (adres=0x{address:08X})")
            }
            CpuTrap::DivideByZero { pc } => write!(f, "sifira bolme (SK=0x{pc:08X})"),
            CpuTrap::StackUnderflow { requested, depth } => write!(
                f,
                "yigin bosalmasi: Y{requested} istendi, gecerli derinlik {depth}"
            ),
            CpuTrap::StackOverflow { capacity } => {
                write!(f, "dokulme alani doldu (kapasite {capacity} kelime)")
            }
            CpuTrap::ReturnStackUnderflow { pc } => {
                write!(f, "bos donus yigininda DON (SK=0x{pc:08X})")
            }
            CpuTrap::ReturnStackOverflow { capacity } => {
                write!(f, "donus yigini doldu (kapasite {capacity} kelime)")
            }
            CpuTrap::InterruptStackOverflow { capacity } => {
                write!(f, "kesme yigini doldu (kapasite {capacity} cerceve)")
            }
            CpuTrap::InterruptStackUnderflow { pc } => {
                write!(f, "bos kesme yigininda KDON (SK=0x{pc:08X})")
            }
            CpuTrap::MissingVector { vector, pc } => write!(
                f,
                "{vector} numarali vektor kurulu degil (SK=0x{pc:08X})"
            ),
            CpuTrap::NoBootDevice => {
                write!(f, "onyukleme: disk bagli degil")
            }
            CpuTrap::NonBootableDisk => {
                write!(f, "onyukleme: diskin kok dizininde onyukleme kaydi yok")
            }
            CpuTrap::MissingInterruptFrame { pc } => write!(
                f,
                "baglam islemi icin kesme cercevesi yok (SK=0x{pc:08X})"
            ),
        }
    }
}

impl std::error::Error for CpuTrap {}

/// [`Cpu::calistir`] sonucunun nasıl bittiği.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalismaDurumu {
    /// `DUR` çalıştırıldı; değer yürütülen komut sayısıdır.
    Durdu(u64),
    /// Adım sınırına ulaşıldı; işlemci hâlâ çalışır durumdadır.
    SinirAsildi(u64),
}

/// 31-bit pencereli yığın işlemcisi.
///
/// ## Yığın penceresi
///
/// [`Cpu::pencere`] 8 elemanlı dairesel bir tampondur; `Y0` daima
/// `pencere[tos_ptr]`, `Yk` ise `pencere[(tos_ptr + k) % 8]`'dir. `push`
/// `tos_ptr`'ı geriye alır, `pop` ileriye. Pencere doluyken yapılan bir `push`
/// en eski elemanı (`Y7`) RAM'deki dökülme alanına taşır; `pop`/`AT` sonrasında
/// dökülmüş eleman varsa biri geri çekilerek pencere yeniden 8'e tamamlanır.
///
/// `Yk` erişimi `k >= derinlik` iken [`CpuTrap::StackUnderflow`] üretir; yani
/// hiçbir komut yığında bulunmayan bir yazmacı okuyamaz.
///
/// ## Bellek
///
/// [`Cpu::bellek`] tek parçadır: `[0, veri_boyu)` veri bölgesi, ardından kod
/// bölgesi gelir. Adresin bit 30'u bölgeyi seçtiği için iki bölge birbirine
/// takma ad olmaz. Dökülme alanı veri bölgesinin bir parçasıdır ve normal
/// `AL`/`YAZ` komutlarıyla da erişilebilir.
///
/// Veri bölgesindeki [`MMIO_TABANI`]..[`MMIO_TAVANI`] penceresi RAM değildir:
/// oradaki `AL`/`YAZ` işlemleri [`IoArayuzu`]'na, sayaçlara ve disk
/// kontrolcüsüne yönlenir. Ham belleği yan etkisiz incelemek için
/// [`Cpu::ram_oku`] kullanılır.
///
/// Kod bölgesine yazma normalde yasaktır; `KOD_YAZMA_IZNI` yazmacı açıkken
/// çekirdek diskten program yükleyebilsin diye hem `YAZ` hem de disk DMA'sı
/// kod bölgesine erişebilir.
pub struct Cpu {
    /// Donanımsal aktif pencere; dairesel tampon.
    pub pencere: [u32; PENCERE_BOYU],
    /// `Y0`'ın (TOS) pencere içindeki slot indeksi.
    pub tos_ptr: usize,
    /// Program sayacı. Daima kod bölgesinde (bit 30 = 1) olmalıdır.
    pub sk: u32,
    /// Veri ve kod bölgelerini ardışık tutan sözcük adreslemeli bellek.
    pub bellek: Vec<u32>,
    /// `CAGIR`/`DON` için dönüş adresi yığını.
    pub donus_yigini: Vec<u32>,
    /// `DUR` çalıştırılana kadar `true`.
    pub calisiyor: bool,
    /// Global kesme bayrağı (IE). Başlangıçta `false`.
    pub kesme_etkin: bool,
    /// Hangi IRQ hatlarının açık olduğunu belirten bit alanı.
    pub kesme_maskesi: u32,
    /// Henüz işlenmemiş IRQ hatları.
    pub bekleyen_kesmeler: u32,
    /// İç içe kesmelerin dönüş çerçeveleri.
    pub kesme_yigini: Vec<KesmeCercevesi>,

    /// Pencerede duran geçerli eleman sayısı (0..=8).
    derinlik: usize,
    /// RAM'e dökülmüş eleman sayısı. Sıfırdan büyükse `derinlik == 8`'dir.
    dokulme_sayisi: usize,
    veri_boyu: usize,
    kod_boyu: usize,
    dokulme_tabani: u32,
    dokulme_kapasitesi: usize,
    donus_kapasitesi: usize,
    /// Yürütülmekte olan komutun adresi; tuzak raporlarında kullanılır.
    komut_sk: u32,
    /// Son arızanın kaynağı olan komutun adresi (`TUZAK_SK`, 0xFE0D).
    tuzak_sk: u32,
    /// Bağlı çevre birimi arayüzü.
    io: Box<dyn IoArayuzu>,
    /// Yürütülen toplam komut sayısı; `ZAMANLAYICI` yazmacını besler.
    dongu: u64,
    /// `SAYAC_KOMUT`'un son sıfırlandığı `dongu` değeri.
    komut_sayac_tabani: u64,
    /// `SAYAC_DOKULME`: son sıfırlamadan beri dökülen sözcük sayısı.
    sayac_dokulme: u64,
    /// `SAYAC_DOLMA`: son sıfırlamadan beri geri çekilen sözcük sayısı.
    sayac_dolma: u64,
    /// Sanal grafik donanımı.
    vpu: Vpu,
    /// İşaretleme aygıtının durumu.
    fare: Fare,
    /// Son `GIRDI_DURUM` okumasından beri fare değişti mi.
    fare_degisti: bool,
    /// Klavyenin donanımsal glif kuyruğu.
    klavye: Klavye,
    /// `CIKIS` yazmacına yazılmışsa programın istediği çıkış kodu.
    cikis_kodu: Option<u32>,
    kesme_kapasitesi: usize,
    /// Bağlı sanal blok depolama aygıtı.
    disk: Option<DiskAygiti>,
    disk_sektor: u32,
    disk_ram_hedef: u32,
    disk_durum: u32,
    /// Açıkken kod bölgesine yazmaya (ve DMA aktarımına) izin verilir.
    kod_yazma_izni: bool,
    wnic: Wnic,
    /// Zamanlayıcı denetim bitleri (`ETKIN` / `IRQ` / `TAHLIYE`).
    zamanlayici_kontrol: u32,
    /// Zamanlayıcı periyodu (komut); 0 iken zamanlayıcı susar.
    zamanlayici_periyot: u32,
    /// Zamanlayıcının kalan geri sayımı.
    zamanlayici_sayaci: u32,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::yeni()
    }
}

impl Cpu {
    /// Varsayılan yapılandırmayla sıfırlanmış bir işlemci üretir.
    pub fn yeni() -> Self {
        Self::yapilandir(
            VARSAYILAN_VERI_BOYU,
            VARSAYILAN_KOD_BOYU,
            VARSAYILAN_DOKULME_TABANI,
            VARSAYILAN_DOKULME_KAPASITESI,
            VARSAYILAN_DONUS_KAPASITESI,
        )
    }

    /// Bellek bölgelerini ve yığın kapasitelerini elle belirleyerek üretir.
    ///
    /// Geçersiz bir yapılandırma programlama hatasıdır ve `panic!` üretir.
    pub fn yapilandir(
        veri_boyu: usize,
        kod_boyu: usize,
        dokulme_tabani: u32,
        dokulme_kapasitesi: usize,
        donus_kapasitesi: usize,
    ) -> Self {
        let bolge_ust_sinir = ADRES_OFSET_MASKESI as usize + 1;
        assert!(veri_boyu > 0 && kod_boyu > 0, "bellek bolgeleri bos olamaz");
        assert!(
            veri_boyu <= bolge_ust_sinir && kod_boyu <= bolge_ust_sinir,
            "bolge boyu 30-bit ofset alanina sigmali"
        );
        assert!(
            dokulme_tabani & KOD_BITI == 0,
            "dokulme alani veri bolgesinde olmali"
        );
        assert!(
            dokulme_tabani as usize + dokulme_kapasitesi <= veri_boyu,
            "dokulme alani veri bolgesinin disina tasiyor"
        );
        let dokulme_sonu = dokulme_tabani as usize + dokulme_kapasitesi;
        assert!(
            dokulme_kapasitesi == 0
                || dokulme_sonu <= MMIO_TABANI as usize
                || dokulme_tabani > MMIO_TAVANI,
            "dokulme alani cevre birimi penceresiyle cakisiyor"
        );
        Self {
            pencere: [0; PENCERE_BOYU],
            tos_ptr: 0,
            sk: KOD_BITI,
            bellek: vec![0; veri_boyu + kod_boyu],
            donus_yigini: Vec::new(),
            calisiyor: true,
            derinlik: 0,
            dokulme_sayisi: 0,
            veri_boyu,
            kod_boyu,
            dokulme_tabani,
            dokulme_kapasitesi,
            donus_kapasitesi,
            komut_sk: KOD_BITI,
            tuzak_sk: 0,
            io: Box::new(BosIo),
            dongu: 0,
            komut_sayac_tabani: 0,
            sayac_dokulme: 0,
            sayac_dolma: 0,
            vpu: Vpu::yeni(),
            fare: Fare::default(),
            fare_degisti: false,
            klavye: Klavye::yeni(),
            cikis_kodu: None,
            kesme_kapasitesi: VARSAYILAN_KESME_KAPASITESI,
            disk: None,
            disk_sektor: 0,
            disk_ram_hedef: 0,
            disk_durum: DISK_BOSTA,
            kod_yazma_izni: false,
            wnic: Wnic::yeni(),
            zamanlayici_kontrol: 0,
            zamanlayici_periyot: 0,
            zamanlayici_sayaci: 0,
            kesme_etkin: false,
            kesme_maskesi: KELIME_MASKESI,
            bekleyen_kesmeler: 0,
            kesme_yigini: Vec::new(),
        }
    }

    // --- Kesmeler ------------------------------------------------------------

    /// Vektör hücresindeki yordam adresi; hücre kod adresi taşımıyorsa `None`.
    ///
    /// Vektör tablosu sıradan RAM'dir; okunamayan (bellek sınırları dışında
    /// kalan) bir vektör de kurulmamış sayılır.
    pub fn vektor_oku(&self, no: u32) -> Option<u32> {
        match self.ram_oku(no) {
            Ok(hedef) if hedef & KOD_BITI != 0 => Some(hedef),
            _ => None,
        }
    }

    /// Yürütmenin o anki tam bağlamını çerçeve olarak kopyalar.
    fn cerceve_al(&self) -> KesmeCercevesi {
        KesmeCercevesi {
            donus_sk: self.sk,
            onceki_ie: self.kesme_etkin,
            tos_ptr: self.tos_ptr,
            pencere: self.pencere,
            derinlik: self.derinlik,
            donus_yigini: self.donus_yigini.clone(),
            dokulme_yigini: self.dokulme_gorunumu(),
            tahliye: false,
        }
    }

    /// Dökülme alanındaki elemanları en eskiden en yeniye okur.
    pub fn dokulme_gorunumu(&self) -> Vec<u32> {
        (0..self.dokulme_sayisi)
            .map(|i| self.bellek[self.dokulme_tabani as usize + i] & KELIME_MASKESI)
            .collect()
    }

    /// Çerçevedeki bağlamı işlemciye geri yükler.
    fn cerceveyi_geri_yukle(&mut self, cerceve: KesmeCercevesi) -> Result<(), CpuTrap> {
        if cerceve.dokulme_yigini.len() > self.dokulme_kapasitesi {
            return Err(CpuTrap::StackOverflow {
                capacity: self.dokulme_kapasitesi,
            });
        }
        if cerceve.donus_yigini.len() > self.donus_kapasitesi {
            return Err(CpuTrap::ReturnStackOverflow {
                capacity: self.donus_kapasitesi,
            });
        }
        self.sk = cerceve.donus_sk;
        self.kesme_etkin = cerceve.onceki_ie;
        self.pencere = cerceve.pencere;
        self.tos_ptr = cerceve.tos_ptr % PENCERE_BOYU;
        self.derinlik = cerceve.derinlik.min(PENCERE_BOYU);
        self.donus_yigini = cerceve.donus_yigini;
        for (i, &deger) in cerceve.dokulme_yigini.iter().enumerate() {
            self.bellek[self.dokulme_tabani as usize + i] = deger & KELIME_MASKESI;
        }
        self.dokulme_sayisi = cerceve.dokulme_yigini.len();
        // Degismez kural: dokulmus eleman varsa pencere doludur.
        if self.dokulme_sayisi > 0 {
            self.derinlik = PENCERE_BOYU;
        }
        Ok(())
    }

    /// TCB'nin tamamının veri RAM'ine sığdığını ve çevre birimi penceresine
    /// taşmadığını doğrular.
    fn tcb_dogrula(&self, tcb: u32) -> Result<(), CpuTrap> {
        for ofset in [0u32, TCB_TOPLAM_BOYU as u32 - 1] {
            let adres = kelime(tcb as i64 + ofset as i64);
            if adres & KOD_BITI != 0 {
                return Err(CpuTrap::MemoryFault {
                    address: adres,
                    kind: FaultKind::WriteToCode,
                });
            }
            if mmio_mu(adres) {
                return Err(CpuTrap::MemoryFault {
                    address: adres,
                    kind: FaultKind::MmioWindow,
                });
            }
            self.fiziksel(adres)?;
        }
        Ok(())
    }

    /// Kesme çerçevesindeki bağlamı TCB yapısına serileştirir (`BAGLAM_KAYDET`).
    fn baglami_kaydet(&mut self, tcb: u32) -> Result<(), CpuTrap> {
        let Some(cerceve) = self.kesme_yigini.last().cloned() else {
            return Err(CpuTrap::MissingInterruptFrame { pc: self.komut_sk });
        };
        self.tcb_dogrula(tcb)?;
        if cerceve.dokulme_yigini.len() > TCB_DOKULME_KAPASITESI {
            return Err(CpuTrap::StackOverflow {
                capacity: TCB_DOKULME_KAPASITESI,
            });
        }
        if cerceve.donus_yigini.len() > TCB_DONUS_KAPASITESI {
            return Err(CpuTrap::ReturnStackOverflow {
                capacity: TCB_DONUS_KAPASITESI,
            });
        }
        self.ram_yaz(tcb + TCB_SK, cerceve.donus_sk)?;
        self.ram_yaz(tcb + TCB_TOS_PTR, cerceve.tos_ptr as u32)?;
        for (k, &deger) in cerceve.pencere.iter().enumerate() {
            self.ram_yaz(tcb + TCB_PENCERE + k as u32, deger)?;
        }
        self.ram_yaz(tcb + TCB_DOKULME_BOYUTU, cerceve.dokulme_yigini.len() as u32)?;
        self.ram_yaz(tcb + TCB_DONUS_BOYUTU, cerceve.donus_yigini.len() as u32)?;
        self.ram_yaz(tcb + TCB_DERINLIK, cerceve.derinlik as u32)?;
        self.ram_yaz(tcb + TCB_KESME_ETKIN, cerceve.onceki_ie as u32)?;
        for (i, &deger) in cerceve.dokulme_yigini.iter().enumerate() {
            self.ram_yaz(tcb + TCB_DOKULME_ALANI + i as u32, deger)?;
        }
        for (i, &deger) in cerceve.donus_yigini.iter().enumerate() {
            self.ram_yaz(tcb + TCB_DONUS_ALANI + i as u32, deger)?;
        }
        Ok(())
    }

    /// TCB yapısını okuyup kesme dönüş çerçevesini günceller (`BAGLAM_YUKLE`).
    ///
    /// Bunun ardından çalıştırılan ilk `KDON`, hedef görevi kaldığı yerden
    /// uyandırır.
    fn baglami_yukle(&mut self, tcb: u32) -> Result<(), CpuTrap> {
        if self.kesme_yigini.is_empty() {
            return Err(CpuTrap::MissingInterruptFrame { pc: self.komut_sk });
        }
        self.tcb_dogrula(tcb)?;
        let donus_sk = self.ram_oku(tcb + TCB_SK)?;
        let tos_ptr = self.ram_oku(tcb + TCB_TOS_PTR)? as usize % PENCERE_BOYU;
        let mut pencere = [0u32; PENCERE_BOYU];
        for (k, hucre) in pencere.iter_mut().enumerate() {
            *hucre = self.ram_oku(tcb + TCB_PENCERE + k as u32)?;
        }
        let dokulme_boyu = self.ram_oku(tcb + TCB_DOKULME_BOYUTU)? as usize;
        let donus_boyu = self.ram_oku(tcb + TCB_DONUS_BOYUTU)? as usize;
        if dokulme_boyu > TCB_DOKULME_KAPASITESI {
            return Err(CpuTrap::StackOverflow {
                capacity: TCB_DOKULME_KAPASITESI,
            });
        }
        if donus_boyu > TCB_DONUS_KAPASITESI {
            return Err(CpuTrap::ReturnStackOverflow {
                capacity: TCB_DONUS_KAPASITESI,
            });
        }
        let derinlik = (self.ram_oku(tcb + TCB_DERINLIK)? as usize).min(PENCERE_BOYU);
        let onceki_ie = self.ram_oku(tcb + TCB_KESME_ETKIN)? != 0;
        let mut dokulme_yigini = Vec::with_capacity(dokulme_boyu);
        for i in 0..dokulme_boyu {
            dokulme_yigini.push(self.ram_oku(tcb + TCB_DOKULME_ALANI + i as u32)?);
        }
        let mut donus_yigini = Vec::with_capacity(donus_boyu);
        for i in 0..donus_boyu {
            donus_yigini.push(self.ram_oku(tcb + TCB_DONUS_ALANI + i as u32)?);
        }
        let cerceve = self.kesme_yigini.last_mut().expect("cerceve var");
        // `tahliye` bu kesmeye nasil girildigini anlatir; hangi gorevin
        // baglaminin yuklendigiyle degismez, bu yuzden korunur.
        *cerceve = KesmeCercevesi {
            donus_sk,
            onceki_ie,
            tos_ptr,
            pencere,
            derinlik,
            donus_yigini,
            dokulme_yigini,
            tahliye: cerceve.tahliye,
        };
        Ok(())
    }

    /// Vektöre dallanır; çerçeveyi iter, `IE`'yi kapatır ve `SK`'yi taşır.
    ///
    /// Vektör kurulu değilse dallanmaz ve `Ok(false)` döner.
    fn kesmeye_dal(&mut self, vektor: u32) -> Result<bool, CpuTrap> {
        let Some(hedef) = self.vektor_oku(vektor) else {
            return Ok(false);
        };
        if self.kesme_yigini.len() >= self.kesme_kapasitesi {
            return Err(CpuTrap::InterruptStackOverflow {
                capacity: self.kesme_kapasitesi,
            });
        }
        self.kesme_yigini.push(self.cerceve_al());
        self.kesme_etkin = false;
        self.sk = hedef;
        Ok(true)
    }

    /// Tuzağı ilgili istisna vektörüne yönlendirir; vektör kurulu değilse tuzak
    /// çağırana yayılır ve yürütme durur.
    ///
    /// # Arıza vektörleri ile vektör 5 arasındaki fark
    ///
    /// Vektör 5 ([`VEKTOR_DONUS_BOSALMA`]) bir arıza değil, görevin normal
    /// bitişidir. Diğer dördü (1..4) donanımsal arızadır ve iki bakımdan
    /// ayrılır:
    ///
    /// 1. Hatayı üreten komutun adresi [`MMIO_TUZAK_SK`]'ye mandallanır.
    ///    Çerçevenin `KESME_SK`'si dönüş adresi olarak kalır — oraya patlama
    ///    adresini yazmak `KDON`'u arızalı komuta geri gönderir ve yordam
    ///    hatayı düzeltemiyorsa makine sonsuz tuzak döngüsüne girer.
    /// 2. `ZAMANLAYICI_TAHLIYE` kuruluysa pencere ve dönüş yığını boşaltılır.
    ///    Arıza herhangi bir derinlikte olabilir — sekiz yuvası da dolu bir
    ///    görev sıfıra bölerse, tahliye olmadan yordam ilk `cell`'inde
    ///    dökülmeye başlardı. Ön alım yordamı bunu zaten böyle çözüyor.
    fn tuzagi_ele_al(&mut self, tuzak: CpuTrap) -> Result<(), CpuTrap> {
        if let Some(vektor) = istisna_vektoru(&tuzak) {
            let ariza = vektor != VEKTOR_DONUS_BOSALMA;
            if ariza {
                self.tuzak_sk = self.komut_sk;
            }
            if self.kesmeye_dal(vektor)? {
                if ariza && self.zamanlayici_kontrol & ZAMANLAYICI_TAHLIYE != 0 {
                    self.pencereyi_tahliye_et();
                    if let Some(cerceve) = self.kesme_yigini.last_mut() {
                        cerceve.tahliye = true;
                    }
                }
                return Ok(());
            }
        }
        Err(tuzak)
    }

    /// Zamanlayıcıyı bir komut kadar ilerletir; sıfırlanınca IRQ0 kaldırır.
    ///
    /// Sayaç yalnızca `ETKIN` biti kuruluyken ilerler; IRQ ise ayrı bir bite
    /// bağlıdır, dolayısıyla zamanlayıcı kesme üretmeden de saydırılabilir.
    fn zamanlayiciyi_ilerlet(&mut self) {
        if self.zamanlayici_kontrol & ZAMANLAYICI_ETKIN == 0 || self.zamanlayici_periyot == 0 {
            return;
        }
        self.zamanlayici_sayaci = self.zamanlayici_sayaci.saturating_sub(1);
        if self.zamanlayici_sayaci == 0 {
            // Periyodik: sayac periyottan yeniden yuklenir.
            self.zamanlayici_sayaci = self.zamanlayici_periyot;
            if self.zamanlayici_kontrol & ZAMANLAYICI_IRQ != 0 {
                self.bekleyen_kesmeler |= IRQ_ZAMANLAYICI;
            }
        }
    }

    /// Denetim yazmacını kurar; durdurmak biriken IRQ0'i da düşürür.
    ///
    /// Zamanlayıcı, kesme yordamı çalışırken de saymaya devam eder ve IE
    /// kapalıyken kalkan hat `bekleyen_kesmeler`de latch'lenir. Durdurma
    /// isteğinin ardından o latch patlasaydı, "zamanlayıcıyı kapattım" diyen
    /// yordam bir kesme daha alırdı. Durdurma bu yüzden hattı da temizler.
    fn zamanlayici_kontrolu_yaz(&mut self, deger: u32) {
        self.zamanlayici_kontrol = deger;
        if deger & ZAMANLAYICI_ETKIN == 0 {
            self.bekleyen_kesmeler &= !IRQ_ZAMANLAYICI;
        }
    }

    /// Pencereyi, dökülme yığınını ve dönüş yığınını boşaltır.
    ///
    /// Çağrılmadan hemen önce çerçeve yığılmış olmalıdır: burada silinen her
    /// şeyin kopyası orada durur ve `KDON` hepsini geri getirir.
    fn pencereyi_tahliye_et(&mut self) {
        self.pencere = [0; PENCERE_BOYU];
        self.tos_ptr = 0;
        self.derinlik = 0;
        self.dokulme_sayisi = 0;
        self.donus_yigini.clear();
    }

    /// Bekleyen ve maskeden geçen bir IRQ varsa ISR'a dallanır.
    ///
    /// `true` dönerse bu adımda komut yürütülmez.
    fn bekleyen_kesmeyi_isle(&mut self) -> Result<bool, CpuTrap> {
        if !self.kesme_etkin {
            return Ok(false);
        }
        // Cihazların biriktirdiği hatlar yalnızca kesmeler açıkken toplanır.
        self.bekleyen_kesmeler |= self.io.kesme_bitlerini_al();
        let aktif = self.bekleyen_kesmeler & self.kesme_maskesi & KELIME_MASKESI;
        if aktif == 0 {
            return Ok(false);
        }
        // En dusuk numarali hat en yuksek onceliklidir (IRQ0 > IRQ1).
        let hat = aktif.trailing_zeros();
        self.bekleyen_kesmeler &= !(1 << hat);
        let dallandi = self.kesmeye_dal(VEKTOR_IRQ0 + hat)?;
        // Tam tahliye yalnizca zamanlayici hattina baglidir: on alimin kaynagi
        // odur ve tahliyeye ihtiyaci olan tek yordam cizelgeleyicidir. Baska
        // bir IRQ'nun yordami kesilen gorevin penceresi uzerinde calismaya
        // devam eder (eski davranis).
        let tahliye_edilecek = hat == IRQ_ZAMANLAYICI.trailing_zeros()
            && self.zamanlayici_kontrol & ZAMANLAYICI_TAHLIYE != 0;
        if dallandi && tahliye_edilecek {
            self.pencereyi_tahliye_et();
            if let Some(cerceve) = self.kesme_yigini.last_mut() {
                cerceve.tahliye = true;
            }
        }
        Ok(dallandi)
    }

    // --- Çevre birimleri -----------------------------------------------------

    /// Bağlı G/Ç cihazını değiştirir ve öncekini döndürür.
    pub fn io_ayarla(&mut self, io: Box<dyn IoArayuzu>) -> Box<dyn IoArayuzu> {
        std::mem::replace(&mut self.io, io)
    }

    /// Yürütülen toplam komut sayısı.
    pub fn dongu(&self) -> u64 {
        self.dongu
    }

    /// `CIKIS` yazmacına yazılmışsa programın istediği çıkış kodu.
    pub fn cikis_kodu(&self) -> Option<u32> {
        self.cikis_kodu
    }

    /// Sanal diski bağlar; öncekini döndürür.
    pub fn disk_tak(&mut self, disk: Option<DiskAygiti>) -> Option<DiskAygiti> {
        std::mem::replace(&mut self.disk, disk)
    }

    /// Bağlı diske salt okunur erişim.
    pub fn disk(&self) -> Option<&DiskAygiti> {
        self.disk.as_ref()
    }

    /// Kod bölgesine yazma izninin açık olup olmadığı.
    pub fn kod_yazma_izni(&self) -> bool {
        self.kod_yazma_izni
    }

    /// Ağ kartı (salt okunur).
    pub fn wnic(&self) -> &Wnic {
        &self.wnic
    }

    /// Ağ kartının mock tablosuna bir yanıt ekler.
    ///
    /// Testler canlı bağlantı olmadan koşar: `WNIC_KONTROL` bit 1 kurulduğunda
    /// istekler bu tabloya düşer.
    pub fn wnic_mock_ekle(&mut self, url: &str, govde: &str) {
        self.wnic.mock_ekle(url, govde);
    }

    /// Ana bilgisayarın ağ taşıyıcısını takar.
    ///
    /// Donanımın kendi TCP/IP yığını yoktur; taşıyıcı takılı değilken istekler
    /// `503` ile döner.
    pub fn ag_tasiyici_tak(&mut self, tasiyici: Option<Box<dyn AgTasiyici>>) {
        self.wnic.tasiyici = tasiyici;
    }

    /// `DISK_KOMUT` yazmacına gelen komutu yürütür.
    ///
    /// Kod bölgesine izinsiz aktarım donanımsal koruma ihlalidir ve
    /// [`CpuTrap::MemoryFault`] üretir. Diğer geçersizlikler (disk yok, sektör
    /// aralık dışı, hedef RAM'e sığmıyor, çevre birimi penceresi) yumuşak
    /// hatadır: yalnızca `DISK_DURUM` [`DISK_HATA`] olur.
    fn disk_komutu(&mut self, komut: u32) -> Result<(), CpuTrap> {
        self.disk_durum = DISK_HATA;
        let Some(disk) = self.disk.as_ref() else {
            return Ok(());
        };
        let sektor = self.disk_sektor;
        let hedef = self.disk_ram_hedef & KELIME_MASKESI;
        match komut {
            DISK_KOMUT_OKU => {
                let Ok(veri) = disk.sektor_oku(sektor) else {
                    return Ok(());
                };
                if self.dma_yaz(hedef, &veri)?.is_some() {
                    return Ok(());
                }
            }
            DISK_KOMUT_YAZ => {
                let Some(veri) = self.dma_oku(hedef) else {
                    return Ok(());
                };
                let disk = self.disk.as_mut().expect("disk bagli");
                if disk.sektor_yaz(sektor, &veri).is_err() {
                    return Ok(());
                }
            }
            _ => return Ok(()),
        }
        self.disk_durum = DISK_BOSTA;
        Ok(())
    }

    /// `WNIC_KOMUT` yazmasını işler.
    ///
    /// Aktarım komutun içinde biter (disk denetleyicisiyle aynı model), bu
    /// yüzden `MESGUL` biti programa hiç görünmez.
    ///
    /// Hedef adres hatası burada **tuzaktır**, diskteki gibi yumuşak hata
    /// değil: çıkarılabilir bir aygıtın okuma hatası beklenen bir olaydır,
    /// DMA hedefinin bellek dışına düşmesi ise program hatasıdır.
    fn wnic_komutu(&mut self, komut: u32) -> Result<(), CpuTrap> {
        match komut {
            WNIC_KOMUT_TEMIZLE => {
                self.wnic.temizle();
                return Ok(());
            }
            WNIC_KOMUT_IPTAL => {
                // Aktarım atomik olduğu için iptal edilecek bir iş yoktur;
                // komut yine de bayrakları temizler.
                self.wnic.temizle();
                return Ok(());
            }
            WNIC_KOMUT_GET => {}
            _ => return Ok(()),
        }

        let ptr = self.wnic.url_ptr;
        let url = Wnic::url_coz(|a| self.ram_oku(a).ok(), ptr, WNIC_AZAMI_URL);
        let hedef = self.wnic.ram_hedef & KELIME_MASKESI;
        let kapasite = self.wnic.azami_kapasite;

        let sonuc = self.wnic.getir(&url);
        match sonuc {
            Sonuc::Hata { kod } => self.wnic.hata(kod),
            Sonuc::Govde { kod, sozcukler } => {
                if sozcukler.len() as u64 > kapasite as u64 {
                    // Payload Too Large: aktarım hiç başlamaz.
                    self.wnic.hata(413);
                } else {
                    match self.dma_yaz(hedef, &sozcukler)? {
                        None => self.wnic.tamamlandi(kod, sozcukler.len() as u32),
                        Some(kind) => {
                            return Err(CpuTrap::MemoryFault {
                                address: hedef,
                                kind,
                            })
                        }
                    }
                }
            }
        }
        if self.wnic.kesme_ister() {
            self.bekleyen_kesmeler |= IRQ_AG;
        }
        Ok(())
    }

    /// Veriyi RAM'e aktarır.
    ///
    /// `Ok(None)` başarı, `Ok(Some(tür))` yumuşak hata, `Err` donanımsal
    /// koruma ihlalidir. Yumuşak hatanın **türü** de döner: disk onu yalnızca
    /// `DISK_HATA` yapar, ağ kartı ise tuzağa çevirir (bkz. `wnic_komutu`).
    fn dma_yaz(&mut self, hedef: u32, veri: &[u32]) -> Result<Option<FaultKind>, CpuTrap> {
        // Once tum aralik dogrulanir; kismi aktarim olmaz.
        let mut indeksler = Vec::with_capacity(veri.len());
        for i in 0..veri.len() {
            let adres = kelime(hedef as i64 + i as i64);
            if onyukleyici::rom_icinde(adres) {
                return Err(CpuTrap::MemoryFault {
                    address: adres,
                    kind: FaultKind::WriteToCode,
                });
            }
            if adres & KOD_BITI != 0 && !self.kod_yazma_izni {
                return Err(CpuTrap::MemoryFault {
                    address: adres,
                    kind: FaultKind::WriteToCode,
                });
            }
            if mmio_mu(adres) {
                return Ok(Some(FaultKind::MmioWindow));
            }
            let Ok(indeks) = self.fiziksel(adres) else {
                return Ok(Some(FaultKind::OutOfRange));
            };
            indeksler.push(indeks);
        }
        for (&indeks, &deger) in indeksler.iter().zip(veri) {
            self.bellek[indeks] = deger & KELIME_MASKESI;
        }
        Ok(None)
    }

    /// Diske yazılacak sektörü RAM'den toplar; geçersizse `None`.
    fn dma_oku(&self, hedef: u32) -> Option<Vec<u32>> {
        let mut veri = Vec::with_capacity(SEKTOR_BOYU);
        for i in 0..SEKTOR_BOYU {
            let adres = kelime(hedef as i64 + i as i64);
            if mmio_mu(adres) {
                return None;
            }
            veri.push(self.ram_oku(adres).ok()?);
        }
        Some(veri)
    }

    fn mmio_oku(&mut self, adres: u32) -> u32 {
        match adres {
            MMIO_KONSOL_OKU => match self.io.rx_oku() {
                Some(bayt) => bayt as u32,
                // Kuyruk boşken -1: 31-bit ikiye tümleyende 0x7FFF_FFFF.
                None => KELIME_MASKESI,
            },
            MMIO_KONSOL_DURUM => {
                let rx = if self.io.rx_hazir_mi() {
                    DURUM_RX_HAZIR
                } else {
                    0
                };
                DURUM_TX_HAZIR | rx
            }
            MMIO_ZAMANLAYICI => (self.dongu as u32) & KELIME_MASKESI,
            MMIO_SAYAC_KOMUT => {
                (self.dongu.wrapping_sub(self.komut_sayac_tabani) as u32) & KELIME_MASKESI
            }
            MMIO_SAYAC_DOKULME => (self.sayac_dokulme as u32) & KELIME_MASKESI,
            MMIO_SAYAC_DOLMA => (self.sayac_dolma as u32) & KELIME_MASKESI,
            MMIO_VPU_KONTROL => self.vpu.kontrol(),
            MMIO_VPU_DURUM => self.vpu.durum(),
            MMIO_VPU_FB_TABAN => self.vpu.fb_taban & KELIME_MASKESI,
            MMIO_VPU_GENISLIK => EKRAN_GENISLIK,
            MMIO_VPU_YUKSEKLIK => EKRAN_YUKSEKLIK,
            MMIO_VPU_KARE_SAYAC => self.vpu.kare_sayaci & KELIME_MASKESI,
            MMIO_BLIT_RENK => self.vpu.blit_renk & KELIME_MASKESI,
            MMIO_BLIT_HEDEF => self.vpu.blit_hedef & KELIME_MASKESI,
            MMIO_VPU_FPS_LIMIT => self.vpu.fps_limit & KELIME_MASKESI,
            MMIO_FARE_X => self.fare.x & KELIME_MASKESI,
            MMIO_FARE_Y => self.fare.y & KELIME_MASKESI,
            MMIO_FARE_DURUM => self.fare.dugmeler & KELIME_MASKESI,
            // Yikici okuma: glif kuyruktan dusurulur.
            MMIO_KLAVYE_KOD => self.klavye.tus_cek(),
            MMIO_GIRDI_DURUM => {
                let mut durum = 0;
                if self.klavye.hazir() {
                    durum |= GIRDI_KLAVYE_HAZIR;
                }
                if self.fare_degisti {
                    durum |= GIRDI_FARE_DEGISTI;
                    // "Son yoklamadan beri" anlami: bayrak okundukca temizlenir.
                    self.fare_degisti = false;
                }
                durum
            }
            // 0xFE05 uyumluluk takma adi: okumasi canli sayaci verir.
            MMIO_ZAMANLAYICI_ESIK | MMIO_ZAMANLAYICI_SAYAC => {
                self.zamanlayici_sayaci & KELIME_MASKESI
            }
            MMIO_ZAMANLAYICI_KONTROL => self.zamanlayici_kontrol & KELIME_MASKESI,
            MMIO_ZAMANLAYICI_PERIYOT => self.zamanlayici_periyot & KELIME_MASKESI,
            MMIO_TUZAK_SK => self.tuzak_sk & KELIME_MASKESI,
            MMIO_KESME_SK => self.kesme_yigini.last().map_or(0, |c| c.donus_sk),
            MMIO_KESME_BAYRAK => match self.kesme_yigini.last() {
                None => 0,
                Some(cerceve) => {
                    let mut bayrak = (cerceve.derinlik as u32) << KESME_BAYRAK_DERINLIK_KAYDIRMA;
                    if cerceve.onceki_ie {
                        bayrak |= KESME_BAYRAK_IE;
                    }
                    if cerceve.tahliye {
                        bayrak |= KESME_BAYRAK_TAHLIYE;
                    }
                    bayrak
                }
            },
            MMIO_KESME_MASKESI => self.kesme_maskesi & KELIME_MASKESI,
            MMIO_DISK_SEKTOR => self.disk_sektor & KELIME_MASKESI,
            MMIO_DISK_RAM_HEDEF => self.disk_ram_hedef & KELIME_MASKESI,
            MMIO_DISK_DURUM => self.disk_durum,
            MMIO_DISK_KAPASITE => self
                .disk
                .as_ref()
                .map_or(0, |disk| disk.sektor_sayisi() as u32)
                & KELIME_MASKESI,
            MMIO_KOD_YAZMA_IZNI => self.kod_yazma_izni as u32,
            MMIO_WNIC_DURUM => self.wnic.durum,
            MMIO_WNIC_URL_PTR => self.wnic.url_ptr,
            MMIO_WNIC_RAM_HEDEF => self.wnic.ram_hedef,
            MMIO_WNIC_UZUNLUK => self.wnic.aktarilan_uzunluk,
            MMIO_WNIC_KONTROL => self.wnic.kontrol,
            // KONSOL_YAZ, CIKIS, DISK_KOMUT, BAGLAM_* ve ayrılmış adresler.
            _ => 0,
        }
    }

    fn mmio_yaz(&mut self, adres: u32, deger: u32) -> Result<(), CpuTrap> {
        match adres {
            MMIO_BAGLAM_KAYDET => return self.baglami_kaydet(deger),
            MMIO_BAGLAM_YUKLE => return self.baglami_yukle(deger),
            MMIO_KONSOL_YAZ => self.io.tx_yaz((deger & 0xFF) as u8),
            MMIO_CIKIS => {
                self.cikis_kodu = Some(deger);
                self.calisiyor = false;
            }
            // Uyumluluk takma adi: tek yazma periyodu kurar ve zamanlayiciyi
            // kesmeli kipte acar/kapatir. TAHLIYE biti korunur -- cekirdek onu
            // bir kez kurar, zaman dilimini degistirmek onu dusurmemeli.
            MMIO_ZAMANLAYICI_ESIK => {
                self.zamanlayici_periyot = deger;
                self.zamanlayici_sayaci = deger;
                let acik = ZAMANLAYICI_ETKIN | ZAMANLAYICI_IRQ;
                let yeni = if deger == 0 {
                    self.zamanlayici_kontrol & !acik
                } else {
                    self.zamanlayici_kontrol | acik
                };
                self.zamanlayici_kontrolu_yaz(yeni);
            }
            MMIO_ZAMANLAYICI_KONTROL => self.zamanlayici_kontrolu_yaz(deger),
            MMIO_ZAMANLAYICI_PERIYOT => self.zamanlayici_periyot = deger,
            MMIO_ZAMANLAYICI_SAYAC => self.zamanlayici_sayaci = deger,
            MMIO_KESME_MASKESI => self.kesme_maskesi = deger,
            MMIO_DISK_SEKTOR => self.disk_sektor = deger,
            MMIO_DISK_RAM_HEDEF => self.disk_ram_hedef = deger,
            MMIO_DISK_KOMUT => return self.disk_komutu(deger),
            MMIO_KOD_YAZMA_IZNI => self.kod_yazma_izni = deger != 0,
            MMIO_WNIC_KOMUT => return self.wnic_komutu(deger),
            MMIO_WNIC_URL_PTR => self.wnic.url_ptr = deger,
            MMIO_WNIC_RAM_HEDEF => self.wnic.ram_hedef = deger,
            MMIO_WNIC_UZUNLUK => self.wnic.azami_kapasite = deger,
            MMIO_WNIC_KONTROL => self.wnic.kontrol = deger,
            MMIO_ONYUKLEME_HATASI => {
                return Err(match deger {
                    ONYUKLEME_DISK_YOK => CpuTrap::NoBootDevice,
                    _ => CpuTrap::NonBootableDisk,
                })
            }
            MMIO_VPU_KONTROL => self.vpu.kontrol_yaz(deger),
            MMIO_VPU_FB_TABAN => self.vpu.fb_taban = deger & KELIME_MASKESI,
            // Yazilan deger onemsizdir; sayac sifirlanir.
            MMIO_VPU_KARE_SAYAC => self.vpu.kare_sayaci = 0,
            MMIO_BLIT_RENK => self.vpu.blit_renk = deger & KELIME_MASKESI,
            MMIO_BLIT_HEDEF => self.vpu.blit_hedef = deger & KELIME_MASKESI,
            MMIO_BLIT_UZUNLUK => self.hucre_doldur(deger)?,
            MMIO_VPU_FPS_LIMIT => self.vpu.fps_limit = deger & KELIME_MASKESI,
            // Yazilan deger onemsizdir; kronometre sifirlanir.
            MMIO_SAYAC_KOMUT => self.komut_sayac_tabani = self.dongu,
            MMIO_SAYAC_DOKULME => self.sayac_dokulme = 0,
            MMIO_SAYAC_DOLMA => self.sayac_dolma = 0,
            // KONSOL_OKU, KONSOL_DURUM, ZAMANLAYICI ve ayrılmış adresler etkisiz.
            _ => {}
        }
        Ok(())
    }

    // --- Yığın penceresi -----------------------------------------------------

    /// `Yk`'nın pencere içindeki slot indeksi.
    #[inline]
    fn slot(&self, ofset: usize) -> usize {
        (self.tos_ptr + ofset) % PENCERE_BOYU
    }

    /// Penceredeki geçerli eleman sayısı (en fazla 8).
    #[inline]
    pub fn derinlik(&self) -> usize {
        self.derinlik
    }

    /// RAM'deki dökülme alanında bekleyen eleman sayısı.
    #[inline]
    pub fn dokulme_sayisi(&self) -> usize {
        self.dokulme_sayisi
    }

    /// İşaretleme aygıtının durumu.
    #[inline]
    pub fn fare(&self) -> Fare {
        self.fare
    }

    /// İşaretleme aygıtının konumunu ve düğmelerini kurar.
    ///
    /// Konum ekran sınırlarına kırpılır: yazmaçlar hiçbir zaman geçersiz bir
    /// koordinat göstermez, dolayısıyla okuyan program sınır denetimi yapmak
    /// zorunda kalmaz.
    pub fn fare_ayarla(&mut self, x: i64, y: i64, dugmeler: u32) {
        let yeni = Fare {
            x: x.clamp(0, EKRAN_GENISLIK as i64 - 1) as u32,
            y: y.clamp(0, EKRAN_YUKSEKLIK as i64 - 1) as u32,
            dugmeler: dugmeler & KELIME_MASKESI,
        };
        if yeni != self.fare {
            self.fare_degisti = true;
        }
        self.fare = yeni;
    }

    /// Klavyenin donanımsal kuyruğuna 7-bit bir glif iter.
    ///
    /// Kuyruk doluysa tuş sessizce düşer; bekleyen girdi bozulmaz.
    pub fn klavye_tus_bas(&mut self, glif: u32) {
        self.klavye.tus_bas(glif);
    }

    /// Klavye kuyruğunun durumu.
    #[inline]
    pub fn klavye(&self) -> &Klavye {
        &self.klavye
    }

    /// Sanal grafik donanımının durumu.
    #[inline]
    pub fn vpu(&self) -> &Vpu {
        &self.vpu
    }

    /// Grafik donanımının durumuna değiştirilebilir erişim.
    ///
    /// Pencere sürücüsü, bastığı kareyi işaretlemek için kullanır.
    #[inline]
    pub fn vpu_mut(&mut self) -> &mut Vpu {
        &mut self.vpu
    }

    /// Ekrana taranan karenin `@data` dilimi; alan bellek dışına taşarsa `None`.
    pub fn tarama_karesi(&self) -> Option<&[u32]> {
        let (bas, son) = self.vpu.tarama_araligi(self.veri_boyu)?;
        Some(&self.bellek[bas..son])
    }

    /// `BLIT_UZUNLUK` yazıldığında çalışan donanımsal hücre doldurucu.
    ///
    /// Pencereli yığınla 76 800 sözcüğü döngüyle boyamak yüz binlerce komut
    /// harcar; bu blok aynı işi tek dilim yazımıyla bitirir. Hedef veri
    /// bölgesinin dışına taşarsa bellek hatası üretilir: dolgu, işlemcinin
    /// isteğiyle başladığı için hata da işlemciye aittir.
    fn hucre_doldur(&mut self, uzunluk: u32) -> Result<(), CpuTrap> {
        let uzunluk = (uzunluk & KELIME_MASKESI) as usize;
        if uzunluk == 0 {
            return Ok(());
        }
        let hedef = self.vpu.blit_hedef & KELIME_MASKESI;
        if hedef & KOD_BITI != 0 {
            return Err(CpuTrap::MemoryFault {
                address: hedef,
                kind: FaultKind::WriteToCode,
            });
        }
        let bas = hedef as usize;
        let son = bas.checked_add(uzunluk).ok_or(CpuTrap::MemoryFault {
            address: hedef,
            kind: FaultKind::OutOfRange,
        })?;
        if son > self.veri_boyu {
            return Err(CpuTrap::MemoryFault {
                address: hedef,
                kind: FaultKind::OutOfRange,
            });
        }
        self.bellek[bas..son].fill(self.vpu.blit_renk & KELIME_MASKESI);
        Ok(())
    }

    /// `SAYAC_DOKULME`: son sıfırlamadan beri RAM'e itilen sözcük sayısı.
    ///
    /// Bağlam kaydetme/yükleme (`BAGLAM_*`) dökülme alanını toptan taşır ve bu
    /// sayaca girmez: sayaçlar yürüyen kodun pencereye yaptığı basıncı ölçer.
    #[inline]
    pub fn sayac_dokulme(&self) -> u64 {
        self.sayac_dokulme
    }

    /// `SAYAC_DOLMA`: son sıfırlamadan beri RAM'den geri çekilen sözcük sayısı.
    #[inline]
    pub fn sayac_dolma(&self) -> u64 {
        self.sayac_dolma
    }

    /// Pencere ve dökülme alanı birlikte: mantıksal yığın derinliği.
    #[inline]
    pub fn toplam_derinlik(&self) -> usize {
        self.derinlik + self.dokulme_sayisi
    }

    /// Mantıksal `Y0..Y7` sırasıyla pencere görünümü.
    ///
    /// `Y0` daima yığının tepesidir. `derinlik` kadarı geçerli yığın
    /// elemanıdır; kalanlar pencerede duran eski değerlerdir.
    pub fn y_pencere_gorunumu(&self) -> [u32; PENCERE_BOYU] {
        let mut gorunum = [0u32; PENCERE_BOYU];
        for (k, hucre) in gorunum.iter_mut().enumerate() {
            *hucre = self.pencere[self.slot(k)];
        }
        gorunum
    }

    /// Belirtilen adresten başlayarak `adet` komut söker.
    ///
    /// Okunamayan adresler `kelime: None` ile işaretlenir; hata ayıklayıcı
    /// bellek sınırına dayandığında çökmek yerine bunu gösterir.
    pub fn sokum_dilimi(&self, baslangic: u32, adet: usize) -> Vec<SokumSatiri> {
        (0..adet)
            .map(|i| {
                let adres = kelime(baslangic as i64 + i as i64);
                match self.ram_oku(adres) {
                    Ok(ham) => SokumSatiri {
                        adres,
                        kelime: Some(ham),
                        metin: sokum(ham),
                    },
                    Err(_) => SokumSatiri {
                        adres,
                        kelime: None,
                        metin: "<okunamaz>".to_string(),
                    },
                }
            })
            .collect()
    }

    /// Zamanlayıcı periyodu (0 ise kapalı).
    pub fn zamanlayici_periyodu(&self) -> u32 {
        self.zamanlayici_periyot
    }

    /// Zamanlayıcı denetim bitleri.
    pub fn zamanlayici_kontrolu(&self) -> u32 {
        self.zamanlayici_kontrol
    }

    /// Zamanlayıcının kalan geri sayımı.
    pub fn zamanlayici_sayaci(&self) -> u32 {
        self.zamanlayici_sayaci
    }

    /// Disk kontrolcüsünün seçili sektörü.
    pub fn disk_sektor(&self) -> u32 {
        self.disk_sektor
    }

    /// Disk kontrolcüsünün aktarım hedefi.
    pub fn disk_ram_hedef(&self) -> u32 {
        self.disk_ram_hedef
    }

    /// Disk kontrolcüsünün son durum kodu.
    pub fn disk_durum(&self) -> u32 {
        self.disk_durum
    }

    /// Penceredeki geçerli elemanları `Y0=... Y1=...` biçiminde döker.
    pub fn pencere_dokumu(&self) -> String {
        if self.derinlik == 0 {
            return "(bos)".to_string();
        }
        (0..self.derinlik)
            .map(|k| format!("Y{k}={}", isaretli(self.pencere[self.slot(k)])))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// `Yk` yazmacını okur. `k >= derinlik` ise tuzak üretir.
    pub fn y_oku(&self, ofset: usize) -> Result<u32, CpuTrap> {
        if ofset >= self.derinlik {
            return Err(CpuTrap::StackUnderflow {
                requested: ofset,
                depth: self.derinlik,
            });
        }
        Ok(self.pencere[self.slot(ofset)])
    }

    /// `Yk` yazmacına yazar. `k >= derinlik` ise tuzak üretir.
    pub fn y_yaz(&mut self, ofset: usize, deger: u32) -> Result<(), CpuTrap> {
        if ofset >= self.derinlik {
            return Err(CpuTrap::StackUnderflow {
                requested: ofset,
                depth: self.derinlik,
            });
        }
        let slot = self.slot(ofset);
        self.pencere[slot] = deger & KELIME_MASKESI;
        Ok(())
    }

    /// Yığına iter. Pencere doluysa önce en eski eleman RAM'e dökülür.
    pub fn push(&mut self, deger: u32) -> Result<(), CpuTrap> {
        if self.derinlik == PENCERE_BOYU {
            // En eski eleman Y7'dir; dökülünce boşalan slot yeni Y0 slotu olur.
            let en_eski = self.pencere[self.slot(PENCERE_BOYU - 1)];
            self.dok(en_eski)?;
            self.derinlik -= 1;
        }
        self.tos_ptr = (self.tos_ptr + PENCERE_BOYU - 1) % PENCERE_BOYU;
        self.pencere[self.tos_ptr] = deger & KELIME_MASKESI;
        self.derinlik += 1;
        Ok(())
    }

    /// Yığından çeker. Dökülmüş eleman varsa pencere RAM'den geri doldurulur.
    pub fn pop(&mut self) -> Result<u32, CpuTrap> {
        if self.derinlik == 0 {
            return Err(CpuTrap::StackUnderflow {
                requested: 0,
                depth: 0,
            });
        }
        let deger = self.pencere[self.tos_ptr];
        // Boşalan slotu temizlemek durum dökümlerini okunur kılar; erişim zaten
        // `derinlik` ile korunduğu için doğruluk açısından gerekli değildir.
        self.pencere[self.tos_ptr] = 0;
        self.tos_ptr = (self.tos_ptr + 1) % PENCERE_BOYU;
        self.derinlik -= 1;
        if self.dokulme_sayisi > 0 {
            let geri = self.doldur();
            let slot = self.slot(self.derinlik);
            self.pencere[slot] = geri;
            self.derinlik += 1;
        }
        Ok(deger)
    }

    /// Bir kelimeyi dökülme alanına taşır (spill).
    fn dok(&mut self, deger: u32) -> Result<(), CpuTrap> {
        if self.dokulme_sayisi >= self.dokulme_kapasitesi {
            return Err(CpuTrap::StackOverflow {
                capacity: self.dokulme_kapasitesi,
            });
        }
        // Dökülme alanı yapılandırma sırasında veri bölgesi içinde doğrulandığı
        // için fiziksel indeks doğrudan adresin kendisidir.
        let indeks = self.dokulme_tabani as usize + self.dokulme_sayisi;
        self.bellek[indeks] = deger & KELIME_MASKESI;
        self.dokulme_sayisi += 1;
        self.sayac_dokulme = self.sayac_dokulme.wrapping_add(1);
        Ok(())
    }

    /// Dökülme alanından bir kelime geri çeker (fill).
    ///
    /// Çağıranın `dokulme_sayisi > 0` olduğunu garanti etmesi gerekir.
    fn doldur(&mut self) -> u32 {
        self.dokulme_sayisi -= 1;
        self.sayac_dolma = self.sayac_dolma.wrapping_add(1);
        let indeks = self.dokulme_tabani as usize + self.dokulme_sayisi;
        self.bellek[indeks] & KELIME_MASKESI
    }

    // --- Bellek --------------------------------------------------------------

    /// Mantıksal adresi `bellek` içindeki fiziksel indekse çevirir.
    ///
    /// Maske ROM aralığı buraya hiç gelmez: okumaları [`Cpu::ram_oku`] içinde
    /// ROM'dan karşılanır, yazmaları da oraya varmadan reddedilir.
    fn fiziksel(&self, adres: u32) -> Result<usize, CpuTrap> {
        let adres = adres & KELIME_MASKESI;
        let ofset = (adres & ADRES_OFSET_MASKESI) as usize;
        let (taban, boy) = if adres & KOD_BITI != 0 {
            (self.veri_boyu, self.kod_boyu)
        } else {
            (0, self.veri_boyu)
        };
        if ofset >= boy {
            return Err(CpuTrap::MemoryFault {
                address: adres,
                kind: FaultKind::OutOfRange,
            });
        }
        Ok(taban + ofset)
    }

    /// İşlemcinin gördüğü okuma: çevre birimi penceresi belleğe değil
    /// yazmaçlara yönlenir, bu yüzden yan etkilidir (`KONSOL_OKU` baytı tüketir).
    /// Kod bölgesinden okuma serbesttir.
    pub fn bellek_oku(&mut self, adres: u32) -> Result<u32, CpuTrap> {
        let adres = adres & KELIME_MASKESI;
        if mmio_mu(adres) {
            return Ok(self.mmio_oku(adres));
        }
        self.ram_oku(adres)
    }

    /// Ham RAM okuması: çevre birimlerini atlar, hiçbir yan etkisi yoktur.
    ///
    /// Hata ayıklama ve inceleme içindir; program akışı [`Cpu::bellek_oku`]
    /// kullanır.
    pub fn ram_oku(&self, adres: u32) -> Result<u32, CpuTrap> {
        if let Some(sozcuk) = onyukleyici::rom_oku(adres & KELIME_MASKESI) {
            return Ok(sozcuk);
        }
        Ok(self.bellek[self.fiziksel(adres)?] & KELIME_MASKESI)
    }

    /// Ham RAM yazması: çevre birimi penceresi bir hedef değil hatadır.
    ///
    /// Bağlam serileştirme ve ana bilgisayar tarafındaki düzenlemeler içindir;
    /// program akışı [`Cpu::bellek_yaz`] kullanır.
    pub fn ram_yaz(&mut self, adres: u32, deger: u32) -> Result<(), CpuTrap> {
        let adres = adres & KELIME_MASKESI;
        if adres & KOD_BITI != 0 {
            return Err(CpuTrap::MemoryFault {
                address: adres,
                kind: FaultKind::WriteToCode,
            });
        }
        if mmio_mu(adres) {
            return Err(CpuTrap::MemoryFault {
                address: adres,
                kind: FaultKind::MmioWindow,
            });
        }
        let indeks = self.fiziksel(adres)?;
        self.bellek[indeks] = deger & KELIME_MASKESI;
        Ok(())
    }

    /// Belleğe yazar. Kod bölgesine yazma [`FaultKind::WriteToCode`] üretir;
    /// çevre birimi penceresine yazma ilgili yazmaca yönlenir.
    pub fn bellek_yaz(&mut self, adres: u32, deger: u32) -> Result<(), CpuTrap> {
        let adres = adres & KELIME_MASKESI;
        let deger = deger & KELIME_MASKESI;
        if adres & KOD_BITI != 0 {
            // Maske ROM'u donanimda yazilamaz: KOD_YAZMA_IZNI de, DMA da onu
            // acamaz. Yukleyicinin kendi kodunu ezmesi bu yuzden imkansizdir.
            if onyukleyici::rom_icinde(adres) {
                return Err(CpuTrap::MemoryFault {
                    address: adres,
                    kind: FaultKind::WriteToCode,
                });
            }
            // Kod bolgesi yalnizca cekirdegin actigi izin penceresinde yazilabilir.
            if !self.kod_yazma_izni {
                return Err(CpuTrap::MemoryFault {
                    address: adres,
                    kind: FaultKind::WriteToCode,
                });
            }
            let indeks = self.fiziksel(adres)?;
            self.bellek[indeks] = deger;
            return Ok(());
        }
        if mmio_mu(adres) {
            return self.mmio_yaz(adres, deger);
        }
        let indeks = self.fiziksel(adres)?;
        self.bellek[indeks] = deger;
        Ok(())
    }

    /// Belleğe doğrudan yükleme yapar (program yükleyici).
    ///
    /// Yazma korumasını atlar — kod bölgesini dolduran tek yol budur — ama
    /// bölge sınırlarını denetler ve çevre birimi penceresini reddeder: oraya
    /// yüklenen veri programdan görünmez olurdu.
    pub fn yukle(&mut self, baslangic: u32, kelimeler: &[u32]) -> Result<(), CpuTrap> {
        for (i, &k) in kelimeler.iter().enumerate() {
            let adres = kelime(baslangic as i64 + i as i64);
            if onyukleyici::rom_icinde(adres) {
                return Err(CpuTrap::MemoryFault {
                    address: adres,
                    kind: FaultKind::WriteToCode,
                });
            }
            if mmio_mu(adres) {
                return Err(CpuTrap::MemoryFault {
                    address: adres,
                    kind: FaultKind::MmioWindow,
                });
            }
            let indeks = self.fiziksel(adres)?;
            self.bellek[indeks] = k & KELIME_MASKESI;
        }
        Ok(())
    }

    // --- Yürütme -------------------------------------------------------------

    /// Tek bir komutu getirir, çözer ve yürütür.
    ///
    /// İşlemci durmuşsa hiçbir şey yapmadan `Ok(())` döner.
    pub fn adimi_calistir(&mut self) -> Result<(), CpuTrap> {
        if !self.calisiyor {
            return Ok(());
        }
        // Bekleyen bir IRQ varsa bu adımda komut yerine ISR'a dallanılır.
        if self.bekleyen_kesmeyi_isle()? {
            return Ok(());
        }
        // Getir: SK kod alanı dışına çıkamaz.
        //
        // `komut_sk` denetimden **önce** kurulur: `TUZAK_SK` bunu yayımlıyor
        // ve SK'nin veri alanına düştüğü durumda da doğru adresi göstermeli.
        self.komut_sk = self.sk;
        if self.sk & KOD_BITI == 0 {
            let tuzak = CpuTrap::MemoryFault {
                address: self.sk,
                kind: FaultKind::PcInDataSpace,
            };
            return self.tuzagi_ele_al(tuzak);
        }
        let ham = match self.bellek_oku(self.sk) {
            Ok(ham) => ham,
            Err(tuzak) => return self.tuzagi_ele_al(tuzak),
        };
        let k = Komut::coz(ham);
        // Zamanlayıcı yürütülen komutu da sayar.
        self.dongu = self.dongu.wrapping_add(1);
        self.zamanlayiciyi_ilerlet();
        if self.vpu.ilerlet() {
            self.bekleyen_kesmeler |= IRQ_VSYNC;
        }
        // Varsayılan akış; dallanma komutları SK'yi yeniden yazar. Böylece
        // CAGIR ve kesme çerçevesi için `self.sk` zaten dönüş adresidir (SK+1).
        self.sk = kelime(self.sk as i64 + 1);
        match self.yurut(k) {
            Ok(()) => Ok(()),
            Err(tuzak) => self.tuzagi_ele_al(tuzak),
        }
    }

    /// Yürütme durumunu yeni bir program için sıfırlar: pencere, dökülme
    /// sayacı, dönüş yığını, komut sayacı ve çıkış kodu. Belleğe dokunmaz.
    pub fn yurutmeyi_sifirla(&mut self) {
        self.pencere = [0; PENCERE_BOYU];
        self.tos_ptr = 0;
        self.derinlik = 0;
        self.dokulme_sayisi = 0;
        self.donus_yigini.clear();
        self.dongu = 0;
        self.komut_sayac_tabani = 0;
        self.sayac_dokulme = 0;
        self.sayac_dolma = 0;
        self.vpu = Vpu::yeni();
        self.fare = Fare::default();
        self.fare_degisti = false;
        self.klavye.temizle();
        self.cikis_kodu = None;
        self.calisiyor = true;
        self.kesme_etkin = false;
        self.kesme_maskesi = KELIME_MASKESI;
        self.bekleyen_kesmeler = 0;
        self.kesme_yigini.clear();
        self.zamanlayici_kontrol = 0;
        self.zamanlayici_periyot = 0;
        self.zamanlayici_sayaci = 0;
        self.disk_sektor = 0;
        self.disk_ram_hedef = 0;
        self.disk_durum = DISK_BOSTA;
        self.kod_yazma_izni = false;
        self.wnic.temizle();
    }

    /// Maske ROM'undan açılış: yürütme durumunu temizler ve `SK`'yi
    /// [`onyukleyici::ROM_TABANI`]'na koyar.
    ///
    /// Ana bilgisayar belleğe hiçbir şey yüklemez; ROM diski okur, önyükleme
    /// kaydını doğrular ve işletim sistemini kendisi DMA ile getirir.
    pub fn onyukle(&mut self) {
        self.yurutmeyi_sifirla();
        self.sk = onyukleyici::ROM_TABANI;
        self.komut_sk = self.sk;
    }

    /// Donanımsal sıfırlama: yürütme durumunu temizler ve `SK` değerini
    /// 0 numaralı sıfırlama vektöründen yükler.
    ///
    /// Vektör kurulu değilse `yedek_giris` kullanılır; böylece vektör tablosu
    /// olmayan programlar da çalışır.
    pub fn sifirla(&mut self, yedek_giris: u32) {
        self.yurutmeyi_sifirla();
        self.sk = self.vektor_oku(VEKTOR_SIFIRLAMA).unwrap_or(yedek_giris);
    }

    /// İşlemci `DUR` görene veya adım sınırı dolana kadar çalıştırır.
    pub fn calistir(&mut self, azami_adim: u64) -> Result<CalismaDurumu, CpuTrap> {
        let mut adim = 0;
        while self.calisiyor {
            if adim >= azami_adim {
                return Ok(CalismaDurumu::SinirAsildi(adim));
            }
            self.adimi_calistir()?;
            adim += 1;
        }
        Ok(CalismaDurumu::Durdu(adim))
    }

    fn yurut(&mut self, k: Komut) -> Result<(), CpuTrap> {
        match k.opkod {
            OP_BOS => Ok(()),
            OP_DUR => {
                self.calisiyor = false;
                Ok(())
            }
            OP_AT => self.pop().map(|_| ()),
            OP_KOP => {
                let deger = self.y_oku(k.alan_a)?;
                self.push(deger)
            }
            OP_DEG => {
                let a = self.y_oku(k.alan_a)?;
                let b = self.y_oku(k.alan_b)?;
                self.y_yaz(k.alan_a, b)?;
                self.y_yaz(k.alan_b, a)
            }
            OP_SISKON => match k.alan_a as u32 {
                ALT_KES_AC => {
                    self.kesme_etkin = true;
                    Ok(())
                }
                ALT_KES_KAP => {
                    self.kesme_etkin = false;
                    Ok(())
                }
                _ => Err(CpuTrap::InvalidOpcode {
                    opcode: OP_SISKON,
                    pc: self.komut_sk,
                }),
            },
            OP_SISTEM => {
                // SK zaten sonraki komuta ilerledi; cerceve onu tasir.
                if self.kesmeye_dal(VEKTOR_SISTEM)? {
                    Ok(())
                } else {
                    Err(CpuTrap::MissingVector {
                        vector: VEKTOR_SISTEM,
                        pc: self.komut_sk,
                    })
                }
            }
            OP_KDON => {
                let cerceve = self
                    .kesme_yigini
                    .pop()
                    .ok_or(CpuTrap::InterruptStackUnderflow { pc: self.komut_sk })?;
                self.cerceveyi_geri_yukle(cerceve)
            }
            OP_TOP..=OP_KARS => self.alu(k),
            OP_AL => {
                let adres = self.etkin_adres(k)?;
                let deger = self.bellek_oku(adres)?;
                if k.p {
                    self.push(deger)
                } else {
                    self.y_yaz(k.alan_b, deger)
                }
            }
            OP_YAZ => {
                // M biçimindeki P bayrağı YAZ için anlamsızdır (rezerve).
                let adres = self.etkin_adres(k)?;
                let deger = self.y_oku(k.alan_b)?;
                self.bellek_yaz(adres, deger)
            }
            OP_ATLA | OP_SIFSA | OP_DEGSA | OP_POZSA | OP_NEGSA | OP_CAGIR | OP_DON => {
                self.dallan(k)
            }
            OP_YUKLE => {
                // I biçimindeki DST alanı YUKLE için rezervedir; push daima Y0'a olur.
                self.push(kelime(k.sabit() as i64))
            }
            OP_TOPLA_S => {
                let mevcut = self.y_oku(k.alan_a)?;
                let yeni = kelime(isaretli(mevcut) as i64 + k.sabit() as i64);
                self.y_yaz(k.alan_a, yeni)
            }
            _ => Err(CpuTrap::InvalidOpcode {
                opcode: k.opkod,
                pc: self.komut_sk,
            }),
        }
    }

    /// ALU komutları: işlenenleri pencereden okur, sonucu P bayrağına göre yazar.
    fn alu(&mut self, k: Komut) -> Result<(), CpuTrap> {
        let a = self.y_oku(k.alan_a)?;
        if k.opkod == OP_DEGIL {
            // Tek işlenenli: SRC_B okunmaz.
            return self.sonucu_yaz(k, !a & KELIME_MASKESI);
        }
        let b = self.y_oku(k.alan_b)?;
        let (ai, bi) = (isaretli(a) as i64, isaretli(b) as i64);
        let sonuc = match k.opkod {
            OP_TOP => kelime(ai + bi),
            OP_CIK => kelime(ai - bi),
            OP_CRP => kelime(ai * bi),
            OP_BOL => {
                if bi == 0 {
                    return Err(CpuTrap::DivideByZero { pc: self.komut_sk });
                }
                // -2^30 / -1 taşar; 31-bit'e indirgeme sarmalayarak çözer.
                kelime(ai / bi)
            }
            OP_KAL => {
                if bi == 0 {
                    return Err(CpuTrap::DivideByZero { pc: self.komut_sk });
                }
                kelime(ai % bi)
            }
            OP_VE => a & b,
            OP_VEY => a | b,
            OP_OZV => a ^ b,
            OP_SOL => (a << kaydirma_miktari(b)) & KELIME_MASKESI,
            OP_SAG => a >> kaydirma_miktari(b),
            OP_ASAG => kelime((isaretli(a) >> kaydirma_miktari(b)) as i64),
            OP_KARS => kelime(match ai.cmp(&bi) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            }),
            _ => unreachable!("alu yalnizca 0x08..=0x14 icin cagrilir"),
        };
        self.sonucu_yaz(k, sonuc)
    }

    /// R biçimi sonucunu P bayrağına göre yığına iter veya DST'ye yazar.
    fn sonucu_yaz(&mut self, k: Komut, sonuc: u32) -> Result<(), CpuTrap> {
        if k.p {
            self.push(sonuc)
        } else {
            self.y_yaz(k.dst, sonuc)
        }
    }

    /// M biçimi etkin adresi: `BASE_Y + işaret genişletilmiş 18-bit ofset`.
    fn etkin_adres(&self, k: Komut) -> Result<u32, CpuTrap> {
        let taban = self.y_oku(k.alan_a)?;
        // Taban bölge bitini de taşıdığı için adres aritmetiği işaretsizdir.
        Ok(kelime(taban as i64 + k.ofset() as i64))
    }

    fn dallan(&mut self, k: Komut) -> Result<(), CpuTrap> {
        // Dallanma hedefi kod bölgesi içinde 22-bit mutlak ofsettir.
        let hedef = KOD_BITI | k.imm22;
        let alinacak = match k.opkod {
            OP_ATLA => true,
            OP_CAGIR => {
                if self.donus_yigini.len() >= self.donus_kapasitesi {
                    return Err(CpuTrap::ReturnStackOverflow {
                        capacity: self.donus_kapasitesi,
                    });
                }
                // Getirme aşamasında SK zaten SK+1 olmuştu.
                self.donus_yigini.push(self.sk);
                true
            }
            OP_DON => {
                let donus = self.donus_yigini.pop().ok_or(CpuTrap::ReturnStackUnderflow {
                    pc: self.komut_sk,
                })?;
                self.sk = donus;
                return Ok(());
            }
            _ => {
                let kosul = isaretli(self.y_oku(k.alan_a)?);
                match k.opkod {
                    OP_SIFSA => kosul == 0,
                    OP_DEGSA => kosul != 0,
                    OP_POZSA => kosul > 0,
                    OP_NEGSA => kosul < 0,
                    _ => unreachable!("dallan yalnizca dallanma opcode'lari icin cagrilir"),
                }
            }
        };
        if alinacak {
            self.sk = hedef;
        }
        Ok(())
    }
}

/// Tuzağın hangi istisna vektörüne yönleneceği; vektörü olmayan tuzaklar için
/// `None` (bunlar daima çağırana yayılır).
fn istisna_vektoru(tuzak: &CpuTrap) -> Option<u32> {
    Some(match tuzak {
        CpuTrap::InvalidOpcode { .. } => VEKTOR_GECERSIZ_KOMUT,
        CpuTrap::MemoryFault { .. } => VEKTOR_BELLEK_IHLAL,
        CpuTrap::DivideByZero { .. } => VEKTOR_SIFIR_BOLME,
        CpuTrap::StackOverflow { .. } | CpuTrap::ReturnStackOverflow { .. } => VEKTOR_YIGIN_TASMA,
        CpuTrap::ReturnStackUnderflow { .. } => VEKTOR_DONUS_BOSALMA,
        // Pencere bosalmasi ve kesme yigini hatalari icin vektor tanimli degildir.
        _ => return None,
    })
}

/// Kaydırma miktarı: kelime genişliğinde doyurulur, böylece 31 ve üstü tüm
/// miktarlar tam kaydırma anlamına gelir (mod-32 sarmalı yoktur).
#[inline]
fn kaydirma_miktari(b: u32) -> u32 {
    b.min(31)
}

#[cfg(test)]
mod testler {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::cevre::{TamponIo, IRQ_UART_RX, KESME_BAYRAK_TAHLIYE, ZAMANLAYICI_TAHLIYE};
    use crate::montaj;
    use crate::{EN_BUYUK, EN_KUCUK};

    const DUR: u32 = OP_DUR << OPCODE_KAYDIRMA;

    fn cpu_ile(program: &[u32]) -> Cpu {
        let mut c = Cpu::yeni();
        c.yukle(KOD_BITI, program).expect("program kod bolgesine sigmali");
        c
    }

    fn ilk_uc(c: &Cpu) -> [u32; 3] {
        [0usize, 1, 2].map(|k| c.y_oku(k).unwrap())
    }

    /// Tek bir ALU komutunu Y1 (a) ve Y0 (b) üzerinde çalıştırır, sonucu döner.
    fn alu_dene(op: u32, a: u32, b: u32) -> Result<u32, CpuTrap> {
        let mut c = cpu_ile(&[montaj::r(op, 1, 0, false, 1), DUR]);
        c.push(a).unwrap();
        c.push(b).unwrap();
        c.adimi_calistir()?;
        c.y_oku(1)
    }

    // --- Yığın penceresi -----------------------------------------------------

    #[test]
    fn pencere_dairesel_calisir() {
        let mut c = Cpu::yeni();
        for i in 1..=8u32 {
            c.push(i).unwrap();
        }
        assert_eq!(c.derinlik(), 8);
        assert_eq!(c.dokulme_sayisi(), 0);
        // Y0 en son itilen, Y7 en eski eleman.
        for k in 0..8 {
            assert_eq!(c.y_oku(k).unwrap(), 8 - k as u32);
        }
        assert!(matches!(c.y_oku(8), Err(CpuTrap::StackUnderflow { .. })));
    }

    #[test]
    fn dokulme_ve_geri_doldurma() {
        let mut c = Cpu::yeni();
        for i in 1..=20u32 {
            c.push(i).unwrap();
        }
        assert_eq!(c.derinlik(), 8, "pencere daima dolu kalmali");
        assert_eq!(c.dokulme_sayisi(), 12, "fazlasi RAM'e dokulmeli");
        assert_eq!(c.toplam_derinlik(), 20);
        // Dökülen elemanlar itilme sırasıyla RAM'de durur.
        for i in 0..12u32 {
            let adres = VARSAYILAN_DOKULME_TABANI + i;
            assert_eq!(c.ram_oku(adres).unwrap(), i + 1);
        }
        // LIFO sırası korunmalı: 20, 19, ... 1
        for beklenen in (1..=20u32).rev() {
            assert_eq!(c.pop().unwrap(), beklenen);
        }
        assert_eq!(c.toplam_derinlik(), 0);
        assert_eq!(c.dokulme_sayisi(), 0);
    }

    #[test]
    fn geri_doldurma_pencereyi_tamamlar() {
        let mut c = Cpu::yeni();
        for i in 1..=10u32 {
            c.push(i).unwrap();
        }
        assert_eq!(c.dokulme_sayisi(), 2);
        assert_eq!(c.pop().unwrap(), 10);
        // Bir eleman geri çekildiği için pencere yine 8 dolu, 1 dökülmüş.
        assert_eq!(c.derinlik(), 8);
        assert_eq!(c.dokulme_sayisi(), 1);
        assert_eq!(c.y_oku(7).unwrap(), 2, "en derin pencere elemani geri geldi");
    }

    // --- Profilleme sayaçları --------------------------------------------------

    #[test]
    fn dokulme_sayaci_tam_olarak_tasan_kadar_artar() {
        // 8 yuva pencerede kalir; 18 itmenin 10'u RAM'e doner.
        let mut c = Cpu::yeni();
        for i in 1..=18u32 {
            c.push(i).unwrap();
        }
        assert_eq!(c.dokulme_sayisi(), 10);
        assert_eq!(c.sayac_dokulme(), 10, "SAYAC_DOKULME tasan sozcuk kadar artmali");
        assert_eq!(c.sayac_dolma(), 0, "henuz geri cekme yok");
        assert_eq!(c.bellek_oku(MMIO_SAYAC_DOKULME).unwrap(), 10);
        assert_eq!(c.bellek_oku(MMIO_SAYAC_DOLMA).unwrap(), 0);
    }

    #[test]
    fn dokulme_ve_dolma_yigin_bosalinca_esitlenir() {
        // Sartname 5.1: fonksiyon bittiginde yigin dengede olmali.
        let mut c = Cpu::yeni();
        for i in 1..=25u32 {
            c.push(i).unwrap();
        }
        while c.toplam_derinlik() > 0 {
            c.pop().unwrap();
        }
        assert_eq!(c.dokulme_sayisi(), 0);
        assert_eq!(
            c.sayac_dokulme(),
            c.sayac_dolma(),
            "dokulen her sozcuk geri cekilmeli"
        );
        assert_eq!(c.sayac_dokulme(), 17);
    }

    #[test]
    fn sayaclar_yazilinca_sifirlanir() {
        let mut c = Cpu::yeni();
        for i in 1..=12u32 {
            c.push(i).unwrap();
        }
        assert_eq!(c.sayac_dokulme(), 4);
        c.bellek_yaz(MMIO_SAYAC_DOKULME, 0).unwrap();
        assert_eq!(c.sayac_dokulme(), 0, "yazmak kronometreyi sifirlar");
        assert_eq!(c.dokulme_sayisi(), 4, "gercek dokulme alani etkilenmemeli");

        // Yazilan degerin kendisi onemsizdir.
        c.push(13).unwrap();
        assert_eq!(c.sayac_dokulme(), 1);
        c.bellek_yaz(MMIO_SAYAC_DOKULME, 0x7FFF).unwrap();
        assert_eq!(c.sayac_dokulme(), 0);
    }

    #[test]
    fn komut_sayaci_sifirlanip_yeniden_sayar() {
        // KOP komutu her adimda bir kelime iter.
        let kop = OP_KOP << OPCODE_KAYDIRMA;
        let mut c = cpu_ile(&[kop, kop, kop, DUR]);
        c.push(5).unwrap();
        c.adimi_calistir().unwrap();
        c.adimi_calistir().unwrap();
        assert_eq!(c.bellek_oku(MMIO_SAYAC_KOMUT).unwrap(), 2);
        // ZAMANLAYICI sifirlanamaz, SAYAC_KOMUT sifirlanabilir.
        c.bellek_yaz(MMIO_SAYAC_KOMUT, 0).unwrap();
        assert_eq!(c.bellek_oku(MMIO_SAYAC_KOMUT).unwrap(), 0);
        assert_eq!(c.bellek_oku(MMIO_ZAMANLAYICI).unwrap(), 2, "dongu sayaci durmaz");
        c.adimi_calistir().unwrap();
        assert_eq!(c.bellek_oku(MMIO_SAYAC_KOMUT).unwrap(), 1);
        assert_eq!(c.bellek_oku(MMIO_ZAMANLAYICI).unwrap(), 3);
    }

    #[test]
    fn sayaclar_yurutme_sifirlamasinda_temizlenir() {
        let mut c = Cpu::yeni();
        for i in 1..=12u32 {
            c.push(i).unwrap();
        }
        assert!(c.sayac_dokulme() > 0);
        c.yurutmeyi_sifirla();
        assert_eq!(c.sayac_dokulme(), 0);
        assert_eq!(c.sayac_dolma(), 0);
        assert_eq!(c.bellek_oku(MMIO_SAYAC_KOMUT).unwrap(), 0);
    }

    #[test]
    fn bos_yigindan_cekmek_tuzak_uretir() {
        let mut c = Cpu::yeni();
        assert!(matches!(
            c.pop(),
            Err(CpuTrap::StackUnderflow { depth: 0, .. })
        ));
    }

    #[test]
    fn dokulme_alani_tasabilir() {
        // 8 pencere + 2 dökülme yuvası = en fazla 10 eleman.
        let mut c = Cpu::yapilandir(32, 32, 16, 2, 8);
        for i in 0..10u32 {
            c.push(i).unwrap();
        }
        assert!(matches!(
            c.push(99),
            Err(CpuTrap::StackOverflow { capacity: 2 })
        ));
    }

    #[test]
    fn at_komutu_derinligi_dusurur() {
        let mut c = cpu_ile(&[OP_AT << OPCODE_KAYDIRMA, DUR]);
        c.push(7).unwrap();
        c.push(9).unwrap();
        c.adimi_calistir().unwrap();
        assert_eq!(c.derinlik(), 1);
        assert_eq!(c.y_oku(0).unwrap(), 7);
    }

    #[test]
    fn kop_kopyayi_iter() {
        let mut c = cpu_ile(&[montaj::r(OP_KOP, 1, 0, false, 0), DUR]);
        c.push(10).unwrap(); // Y1 olacak
        c.push(20).unwrap(); // Y0
        c.adimi_calistir().unwrap();
        assert_eq!(c.derinlik(), 3);
        assert_eq!(ilk_uc(&c), [10, 20, 10]);
    }

    #[test]
    fn deg_takas_eder() {
        let mut c = cpu_ile(&[montaj::r(OP_DEG, 0, 2, false, 0), DUR]);
        c.push(1).unwrap(); // Y2
        c.push(2).unwrap(); // Y1
        c.push(3).unwrap(); // Y0
        c.adimi_calistir().unwrap();
        assert_eq!(ilk_uc(&c), [1, 2, 3], "Y0 ile Y2 yer degistirmeli");
    }

    #[test]
    fn push_bayragi_sonucu_yigina_iter() {
        let mut c = cpu_ile(&[montaj::r(OP_TOP, 1, 0, true, 0), DUR]);
        c.push(3).unwrap();
        c.push(4).unwrap();
        c.adimi_calistir().unwrap();
        assert_eq!(c.derinlik(), 3);
        assert_eq!(c.y_oku(0).unwrap(), 7);
        assert_eq!(c.y_oku(1).unwrap(), 4);
        assert_eq!(c.y_oku(2).unwrap(), 3);
    }

    #[test]
    fn yigin_disi_yazmac_erisimi_tuzak_uretir() {
        let mut c = cpu_ile(&[montaj::r(OP_TOP, 3, 0, false, 0), DUR]);
        c.push(1).unwrap();
        assert!(matches!(
            c.adimi_calistir(),
            Err(CpuTrap::StackUnderflow {
                requested: 3,
                depth: 1
            })
        ));
    }

    // --- ALU -----------------------------------------------------------------

    #[test]
    fn alu_aritmetigi() {
        assert_eq!(alu_dene(OP_TOP, 20, 22).unwrap(), 42);
        assert_eq!(alu_dene(OP_CIK, 20, 22).unwrap(), kelime(-2));
        assert_eq!(alu_dene(OP_CRP, 6, 7).unwrap(), 42);
        assert_eq!(alu_dene(OP_BOL, kelime(-7), 2).unwrap(), kelime(-3));
        assert_eq!(alu_dene(OP_KAL, kelime(-7), 2).unwrap(), kelime(-1));
        assert_eq!(alu_dene(OP_BOL, 7, kelime(-2)).unwrap(), kelime(-3));
    }

    #[test]
    fn aritmetik_31_bitte_sarmalanir() {
        assert_eq!(alu_dene(OP_TOP, kelime(EN_BUYUK as i64), 1).unwrap(), kelime(EN_KUCUK as i64));
        assert_eq!(alu_dene(OP_CIK, kelime(EN_KUCUK as i64), 1).unwrap(), kelime(EN_BUYUK as i64));
        // -2^30 / -1 taşar ve kendisine sarmalanır.
        assert_eq!(
            alu_dene(OP_BOL, kelime(EN_KUCUK as i64), kelime(-1)).unwrap(),
            kelime(EN_KUCUK as i64)
        );
        assert_eq!(alu_dene(OP_KAL, kelime(EN_KUCUK as i64), kelime(-1)).unwrap(), 0);
    }

    #[test]
    fn sifira_bolme_tuzak_uretir() {
        assert!(matches!(
            alu_dene(OP_BOL, 5, 0),
            Err(CpuTrap::DivideByZero { .. })
        ));
        assert!(matches!(
            alu_dene(OP_KAL, 5, 0),
            Err(CpuTrap::DivideByZero { .. })
        ));
    }

    #[test]
    fn mantiksal_islemler() {
        assert_eq!(alu_dene(OP_VE, 0b1100, 0b1010).unwrap(), 0b1000);
        assert_eq!(alu_dene(OP_VEY, 0b1100, 0b1010).unwrap(), 0b1110);
        assert_eq!(alu_dene(OP_OZV, 0b1100, 0b1010).unwrap(), 0b0110);
        // DEGIL tek işlenenlidir ve sonucu 31 bite sığar.
        assert_eq!(alu_dene(OP_DEGIL, 0, 0).unwrap(), KELIME_MASKESI);
        assert_eq!(alu_dene(OP_DEGIL, KELIME_MASKESI, 0).unwrap(), 0);
    }

    #[test]
    fn kaydirmalar() {
        assert_eq!(alu_dene(OP_SOL, 1, 30).unwrap(), 0x4000_0000);
        assert_eq!(alu_dene(OP_SOL, 1, 31).unwrap(), 0, "kelime disina tasan bitler dusar");
        assert_eq!(alu_dene(OP_SAG, 0x4000_0000, 30).unwrap(), 1);
        // ASAG işareti korur: -8 >> 2 == -2
        assert_eq!(alu_dene(OP_ASAG, kelime(-8), 2).unwrap(), kelime(-2));
        assert_eq!(alu_dene(OP_SAG, kelime(-8), 2).unwrap(), (KELIME_MASKESI - 7) >> 2);
        // Miktar doyurulur: 31 ve üstü tam kaydırmadır.
        assert_eq!(alu_dene(OP_ASAG, kelime(-1), 100).unwrap(), kelime(-1));
        assert_eq!(alu_dene(OP_SAG, kelime(-1), 100).unwrap(), 0);
    }

    #[test]
    fn kars_isaretli_karsilastirir() {
        assert_eq!(alu_dene(OP_KARS, 3, 5).unwrap(), kelime(-1));
        assert_eq!(alu_dene(OP_KARS, 5, 5).unwrap(), 0);
        assert_eq!(alu_dene(OP_KARS, 5, 3).unwrap(), 1);
        // İşaretsiz yorumla 0x7FFF_FFFF > 1 olurdu; işaretli yorumda -1 < 1.
        assert_eq!(alu_dene(OP_KARS, kelime(-1), 1).unwrap(), kelime(-1));
    }

    // --- Bellek ve koruma ----------------------------------------------------

    #[test]
    fn al_yaz_gidis_donus() {
        let mut c = cpu_ile(&[
            montaj::m(OP_YAZ, 1, 0, false, 4), // [Y1+4] = Y0
            montaj::m(OP_AL, 1, 0, true, 4),   // push [Y1+4]
            DUR,
        ]);
        c.push(0x100).unwrap(); // Y1: taban adres (veri bölgesi)
        c.push(1234).unwrap(); // Y0: veri
        c.calistir(100).unwrap();
        assert_eq!(c.ram_oku(0x104).unwrap(), 1234);
        assert_eq!(c.y_oku(0).unwrap(), 1234);
        assert_eq!(c.derinlik(), 3);
    }

    #[test]
    fn negatif_ofsetli_erisim() {
        let mut c = cpu_ile(&[montaj::m(OP_AL, 0, 0, true, -2), DUR]);
        c.bellek_yaz(0x0FE, 77).unwrap();
        c.push(0x100).unwrap();
        c.adimi_calistir().unwrap();
        assert_eq!(c.y_oku(0).unwrap(), 77);
    }

    #[test]
    fn kod_alanina_yazma_tuzak_uretir() {
        let mut c = cpu_ile(&[montaj::m(OP_YAZ, 1, 0, false, 0), DUR]);
        c.push(KOD_BITI).unwrap(); // Y1: kod adresi
        c.push(0).unwrap();
        assert!(matches!(
            c.adimi_calistir(),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::WriteToCode,
                ..
            })
        ));
    }

    #[test]
    fn kod_alanindan_okuma_serbesttir() {
        let mut c = cpu_ile(&[montaj::m(OP_AL, 0, 0, true, 1), DUR]);
        c.push(KOD_BITI).unwrap();
        c.adimi_calistir().unwrap();
        assert_eq!(c.y_oku(0).unwrap(), DUR, "kod kelimesi veri olarak okunabilir");
    }

    #[test]
    fn sk_veri_alanina_duserse_tuzak_uretir() {
        let mut c = cpu_ile(&[DUR]);
        c.sk = 0x10; // kod biti yok
        assert!(matches!(
            c.adimi_calistir(),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::PcInDataSpace,
                ..
            })
        ));
    }

    #[test]
    fn bolge_disi_adres_tuzak_uretir() {
        let mut c = Cpu::yapilandir(64, 64, 32, 8, 8);
        assert!(matches!(
            c.bellek_oku(64),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::OutOfRange,
                ..
            })
        ));
        assert!(matches!(
            c.bellek_yaz(64, 1),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::OutOfRange,
                ..
            })
        ));
        // Kod bölgesi veri bölgesine takma ad olmamalı.
        c.bellek_yaz(0, 0xAA).unwrap();
        assert_eq!(c.bellek_oku(KOD_BITI).unwrap(), 0);
    }

    // --- Dallanma ------------------------------------------------------------

    #[test]
    fn kosullu_dallanmalar() {
        let durumlar: [(u32, u32, bool); 8] = [
            (OP_SIFSA, 0, true),
            (OP_SIFSA, 5, false),
            (OP_DEGSA, 0, false),
            (OP_DEGSA, kelime(-5), true),
            (OP_POZSA, 1, true),
            (OP_POZSA, kelime(-1), false),
            (OP_NEGSA, kelime(-1), true),
            (OP_NEGSA, 0, false),
        ];
        for (op, deger, atlamali) in durumlar {
            let mut c = cpu_ile(&[montaj::b(op, 0, 0x20), DUR]);
            c.push(deger).unwrap();
            c.adimi_calistir().unwrap();
            let beklenen = if atlamali { KOD_BITI + 0x20 } else { KOD_BITI + 1 };
            assert_eq!(
                c.sk,
                beklenen,
                "op=0x{op:02X} deger=0x{deger:X} atlamali={atlamali}"
            );
        }
    }

    #[test]
    fn cagir_ve_don() {
        // 0: CAGIR 3 | 1: TOPLA_S Y0,+100 | 2: DUR | 3: TOPLA_S Y0,+1 | 4: DON
        let mut c = cpu_ile(&[
            montaj::b(OP_CAGIR, 0, 3),
            montaj::i(OP_TOPLA_S, 0, 100),
            DUR,
            montaj::i(OP_TOPLA_S, 0, 1),
            OP_DON << OPCODE_KAYDIRMA,
        ]);
        c.push(0).unwrap();
        c.calistir(100).unwrap();
        assert_eq!(c.y_oku(0).unwrap(), 101, "once alt program sonra donus yolu");
        assert!(c.donus_yigini.is_empty());
    }

    #[test]
    fn bos_donus_yigini_tuzak_uretir() {
        let mut c = cpu_ile(&[OP_DON << OPCODE_KAYDIRMA]);
        assert!(matches!(
            c.adimi_calistir(),
            Err(CpuTrap::ReturnStackUnderflow { .. })
        ));
    }

    #[test]
    fn donus_yigini_tasabilir() {
        // Kendini sonsuz çağıran alt program kapasiteyi aşmalı.
        let mut c = Cpu::yapilandir(64, 64, 32, 8, 4);
        c.yukle(KOD_BITI, &[montaj::b(OP_CAGIR, 0, 0)]).unwrap();
        assert!(matches!(
            c.calistir(1000),
            Err(CpuTrap::ReturnStackOverflow { capacity: 4 })
        ));
    }

    #[test]
    fn gecersiz_opcode_tuzak_uretir() {
        let mut c = cpu_ile(&[0x3F << OPCODE_KAYDIRMA]);
        assert!(matches!(
            c.adimi_calistir(),
            Err(CpuTrap::InvalidOpcode { opcode: 0x3F, .. })
        ));
    }

    #[test]
    fn dur_sonrasi_adim_etkisizdir() {
        let mut c = cpu_ile(&[DUR, montaj::i(OP_YUKLE, 0, 5)]);
        assert_eq!(c.calistir(10).unwrap(), CalismaDurumu::Durdu(1));
        c.adimi_calistir().unwrap();
        assert_eq!(c.derinlik(), 0, "durmus islemci komut yurutmez");
    }

    #[test]
    fn adim_siniri_bildirilir() {
        let mut c = cpu_ile(&[montaj::b(OP_ATLA, 0, 0)]);
        assert_eq!(c.calistir(10).unwrap(), CalismaDurumu::SinirAsildi(10));
        assert!(c.calisiyor);
    }

    // --- Sabitler ------------------------------------------------------------

    #[test]
    fn yukle_ve_topla_s() {
        let mut c = cpu_ile(&[
            montaj::i(OP_YUKLE, 0, -5),
            montaj::i(OP_TOPLA_S, 0, 12),
            DUR,
        ]);
        c.calistir(10).unwrap();
        assert_eq!(c.y_oku(0).unwrap(), 7);
        assert_eq!(c.derinlik(), 1);
    }

    // --- Çevre birimleri (MMIO) ----------------------------------------------

    /// Programı yükler ve tampon G/Ç takar; çıkış tamponunun tutamacını döner.
    fn mmio_cpu(program: &[u32], girdi: &[u8]) -> (Cpu, Arc<Mutex<Vec<u8>>>) {
        let mut c = cpu_ile(program);
        let io = TamponIo::girdiyle(girdi);
        let cikti = io.cikti_tutamaci();
        c.io_ayarla(Box::new(io));
        (c, cikti)
    }

    #[test]
    fn varsayilan_dokulme_alani_mmio_oncesinde_biter() {
        assert_eq!(
            VARSAYILAN_DOKULME_TABANI as usize + VARSAYILAN_DOKULME_KAPASITESI,
            MMIO_TABANI as usize
        );
    }

    #[test]
    #[should_panic(expected = "cevre birimi penceresiyle cakisiyor")]
    fn dokulme_alani_mmio_ile_cakisamaz() {
        Cpu::yapilandir(1 << 16, 1 << 16, 0xFD00, 0x200, 8);
    }

    #[test]
    fn tx_yazmaci_alt_sekiz_biti_basar() {
        // YAZ Y0 -> [Y1]: Y1 = 0xFE00, Y0 = 0x141 (alt bayt 'A')
        let (mut c, cikti) = mmio_cpu(&[montaj::m(OP_YAZ, 1, 0, false, 0), DUR], b"");
        c.push(MMIO_KONSOL_YAZ).unwrap();
        c.push(0x141).unwrap();
        c.calistir(10).unwrap();
        assert_eq!(&*cikti.lock().unwrap(), b"A");
    }

    #[test]
    fn tx_okumasi_sifir_doner_ve_ram_bozulmaz() {
        let mut c = Cpu::yeni();
        assert_eq!(c.bellek_oku(MMIO_KONSOL_YAZ).unwrap(), 0);
        c.bellek_yaz(MMIO_KONSOL_YAZ, 0x41).unwrap();
        assert_eq!(
            c.ram_oku(MMIO_KONSOL_YAZ).unwrap(),
            0,
            "MMIO yazmasi arkasindaki RAM'e dokunmaz"
        );
    }

    #[test]
    fn rx_baytlari_tuketir_sonra_eksi_bir_doner() {
        let mut c = Cpu::yeni();
        c.io_ayarla(Box::new(TamponIo::girdiyle(b"Hi")));
        assert_eq!(c.bellek_oku(MMIO_KONSOL_OKU).unwrap(), b'H' as u32);
        assert_eq!(c.bellek_oku(MMIO_KONSOL_OKU).unwrap(), b'i' as u32);
        let bos = c.bellek_oku(MMIO_KONSOL_OKU).unwrap();
        assert_eq!(bos, KELIME_MASKESI);
        assert_eq!(isaretli(bos), -1, "bos kuyruk -1 doner");
    }

    #[test]
    fn rx_yazmasi_etkisizdir() {
        let mut c = Cpu::yeni();
        c.io_ayarla(Box::new(TamponIo::girdiyle(b"H")));
        c.bellek_yaz(MMIO_KONSOL_OKU, 0x5A).unwrap();
        assert_eq!(c.bellek_oku(MMIO_KONSOL_OKU).unwrap(), b'H' as u32);
    }

    #[test]
    fn durum_yazmaci_rx_hazirligini_bildirir() {
        let mut c = Cpu::yeni();
        c.io_ayarla(Box::new(TamponIo::girdiyle(b"x")));
        assert_eq!(
            c.bellek_oku(MMIO_KONSOL_DURUM).unwrap(),
            DURUM_TX_HAZIR | DURUM_RX_HAZIR
        );
        c.bellek_oku(MMIO_KONSOL_OKU).unwrap();
        assert_eq!(
            c.bellek_oku(MMIO_KONSOL_DURUM).unwrap(),
            DURUM_TX_HAZIR,
            "kuyruk bosalinca yalnizca TX biti kalir"
        );
    }

    #[test]
    fn zamanlayici_yurutulen_komutu_sayar() {
        let mut c = cpu_ile(&[
            montaj::i(OP_YUKLE, 0, MMIO_ZAMANLAYICI as i32),
            montaj::m(OP_AL, 0, 0, true, 0),
            DUR,
        ]);
        assert_eq!(c.bellek_oku(MMIO_ZAMANLAYICI).unwrap(), 0);
        c.calistir(10).unwrap();
        assert_eq!(c.dongu(), 3);
        assert_eq!(c.y_oku(0).unwrap(), 2, "AL ikinci komuttur ve kendini sayar");
    }

    #[test]
    fn cikis_yazmaci_islemciyi_durdurur() {
        // YAZ Y0 -> [Y1] ile 0xFE04'e 42 yazilir; sonraki komut calismaz.
        let (mut c, _) = mmio_cpu(
            &[
                montaj::m(OP_YAZ, 1, 0, false, 0),
                montaj::i(OP_YUKLE, 0, 99),
                DUR,
            ],
            b"",
        );
        c.push(MMIO_CIKIS).unwrap();
        c.push(42).unwrap();
        assert_eq!(c.calistir(10).unwrap(), CalismaDurumu::Durdu(1));
        assert_eq!(c.cikis_kodu(), Some(42));
        assert!(!c.calisiyor);
    }

    #[test]
    fn ayrilmis_mmio_adresleri_etkisizdir() {
        let mut c = Cpu::yeni();
        assert_eq!(c.bellek_oku(MMIO_CIKIS + 1).unwrap(), 0);
        assert_eq!(c.bellek_oku(MMIO_TAVANI).unwrap(), 0);
        c.bellek_yaz(0xFF00, 123).unwrap();
        assert_eq!(c.bellek_oku(0xFF00).unwrap(), 0);
        assert!(c.calisiyor, "ayrilmis adrese yazmak islemciyi durdurmaz");
        assert_eq!(c.cikis_kodu(), None);
    }

    #[test]
    fn kod_bolgesindeki_ayni_ofset_mmio_degildir() {
        let mut c = Cpu::yeni();
        let kod_adresi = KOD_BITI | MMIO_KONSOL_YAZ;
        c.yukle(kod_adresi, &[0x1234]).unwrap();
        assert_eq!(c.bellek_oku(kod_adresi).unwrap(), 0x1234);
    }

    #[test]
    fn yukleyici_mmio_penceresini_reddeder() {
        let mut c = Cpu::yeni();
        // Ilk kelime 0xFDFF'e sigar, ikincisi pencereye taşar.
        assert!(matches!(
            c.yukle(MMIO_TABANI - 1, &[1, 2]),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::MmioWindow,
                ..
            })
        ));
    }

    // --- Kesmeler ve vektör tablosu ------------------------------------------

    const KES_AC: u32 = (OP_SISKON << OPCODE_KAYDIRMA) | (ALT_KES_AC << 22);
    const KES_KAP: u32 = (OP_SISKON << OPCODE_KAYDIRMA) | (ALT_KES_KAP << 22);
    const SISTEM: u32 = OP_SISTEM << OPCODE_KAYDIRMA;
    const KDON: u32 = OP_KDON << OPCODE_KAYDIRMA;

    /// Vektör hücresine kod bölgesi ofsetini yordam adresi olarak yazar.
    fn vektor_kur(c: &mut Cpu, no: u32, kod_ofseti: u32) {
        c.yukle(no, &[KOD_BITI | kod_ofseti]).expect("vektor yazilmali");
    }

    #[test]
    fn kes_ac_ve_kes_kap() {
        let mut c = cpu_ile(&[KES_AC, KES_KAP, DUR]);
        assert!(!c.kesme_etkin, "kesmeler basta kapali");
        c.adimi_calistir().unwrap();
        assert!(c.kesme_etkin);
        c.adimi_calistir().unwrap();
        assert!(!c.kesme_etkin);
    }

    #[test]
    fn tanimsiz_siskon_alt_islemi_reddedilir() {
        let mut c = cpu_ile(&[(OP_SISKON << OPCODE_KAYDIRMA) | (5 << 22)]);
        assert!(matches!(
            c.adimi_calistir(),
            Err(CpuTrap::InvalidOpcode {
                opcode: OP_SISKON,
                ..
            })
        ));
    }

    #[test]
    fn sistem_ve_kdon_baglami_geri_yukler() {
        let mut c = cpu_ile(&[
            montaj::i(OP_YUKLE, 0, 1),         // 0: Y0 = 1
            SISTEM,                            // 1
            montaj::i(OP_TOPLA_S, 0, 10),      // 2: KDON buraya doner
            DUR,                               // 3
            montaj::i(OP_YUKLE, 0, 0x300),     // 4: ISR
            montaj::i(OP_YUKLE, 0, 77),        // 5
            montaj::m(OP_YAZ, 1, 0, false, 0), // 6: bellek[0x300] = 77
            KDON,                              // 7
        ]);
        vektor_kur(&mut c, VEKTOR_SISTEM, 4);
        c.kesme_etkin = true;
        c.calistir(50).unwrap();
        assert_eq!(
            c.ram_oku(0x300).unwrap(),
            77,
            "yordam sonucu bellek uzerinden birakir"
        );
        assert_eq!(
            c.y_oku(0).unwrap(),
            11,
            "yordamin pencerede yaptigi itmeler geri alinir"
        );
        assert_eq!(c.derinlik(), 1);
        assert!(c.kesme_etkin, "KDON onceki IE degerini geri yukler");
        assert!(c.kesme_yigini.is_empty());
    }

    #[test]
    fn sistem_vektorsuz_tuzak_uretir() {
        let mut c = cpu_ile(&[SISTEM]);
        assert!(matches!(
            c.adimi_calistir(),
            Err(CpuTrap::MissingVector { vector: 32, .. })
        ));
    }

    /// Boş dönüş yığınına uygulanan `DON` vektör 5'e dallanır.
    ///
    /// Ön alımlı çekirdek bunu "görev bitti" olarak kullanır: bir görevin en
    /// dış çerçevesinden dönmesi tanım gereği boş bir yığına düşer.
    #[test]
    fn donus_bosalmasi_vektore_dallanir() {
        let mut c = cpu_ile(&[
            montaj::b(OP_DON, 0, 0),   // 0: dengesiz DON
            montaj::i(OP_YUKLE, 0, 9), // 1: yordam
            DUR,                       // 2
        ]);
        vektor_kur(&mut c, VEKTOR_DONUS_BOSALMA, 1);
        c.adimi_calistir().expect("vektor kuruluyken tuzak yayilmaz");
        assert_eq!(c.sk, KOD_BITI | 1, "yordama dallandi");
        assert_eq!(
            c.bellek_oku(MMIO_KESME_SK).unwrap(),
            KOD_BITI | 1,
            "cerceve DON'dan sonraki adresi tasir"
        );
    }

    #[test]
    fn donus_bosalmasi_vektorsuz_tuzak_uretir() {
        // Vektor kurulu degilken davranis degismez: tuzak yayilir.
        let mut c = cpu_ile(&[montaj::b(OP_DON, 0, 0)]);
        assert!(matches!(
            c.adimi_calistir(),
            Err(CpuTrap::ReturnStackUnderflow { .. })
        ));
    }

    #[test]
    fn kdon_bos_yiginda_tuzak_uretir() {
        let mut c = cpu_ile(&[KDON]);
        assert!(matches!(
            c.adimi_calistir(),
            Err(CpuTrap::InterruptStackUnderflow { .. })
        ));
    }

    #[test]
    fn kesme_yigini_tasabilir() {
        // Kendini yeniden cagiran SISTEM yordamı kapasiteyi asmali.
        let mut c = cpu_ile(&[SISTEM, DUR, SISTEM]);
        vektor_kur(&mut c, VEKTOR_SISTEM, 2);
        assert!(matches!(
            c.calistir(1000),
            Err(CpuTrap::InterruptStackOverflow { .. })
        ));
    }

    /// Arıza vektörüne dallanırken pencere tahliye edilir ve patlama adresi
    /// `TUZAK_SK`'ye mandallanır.
    ///
    /// Tahliye şart: arıza herhangi bir derinlikte patlayabilir. Burada görev
    /// dört yuva doluyken sıfıra bölüyor; yordam yine de boş pencerede uyanır.
    #[test]
    fn ariza_pencereyi_tahliye_eder_ve_adresi_mandallar() {
        let mut c = cpu_ile(&[
            montaj::i(OP_YUKLE, 0, 1),         // 0
            montaj::i(OP_YUKLE, 0, 2),         // 1
            montaj::i(OP_YUKLE, 0, 3),         // 2
            montaj::i(OP_YUKLE, 0, 0),         // 3
            montaj::r(OP_BOL, 1, 0, false, 1), // 4: sifira bolme
            DUR,                               // 5
            KDON,                              // 6: yordam
        ]);
        vektor_kur(&mut c, VEKTOR_SIFIR_BOLME, 6);
        c.bellek_yaz(MMIO_ZAMANLAYICI_KONTROL, ZAMANLAYICI_TAHLIYE)
            .expect("tahliye izni");
        // Dort YUKLE, sonra BOL: besinci adim tuzagi gonderir.
        for _ in 0..5 {
            c.adimi_calistir().expect("tuzak vektore gider");
        }
        assert_eq!(
            c.bellek_oku(MMIO_TUZAK_SK).unwrap(),
            KOD_BITI + 4,
            "TUZAK_SK arizali komutu gostermeli"
        );
        assert_eq!(c.derinlik(), 0, "pencere tahliye edilmeli");
        assert_ne!(
            c.bellek_oku(MMIO_KESME_BAYRAK).unwrap() & KESME_BAYRAK_TAHLIYE,
            0,
            "cerceve tahliye edildigini bildirmeli"
        );
        // KDON kesilen baglami geri getirir.
        c.adimi_calistir().expect("KDON");
        assert_eq!(c.derinlik(), 4, "kesilen baglam geri yuklenir");
    }

    /// Tahliye izni yokken arıza yine vektöre gider ama pencere korunur.
    #[test]
    fn tahliye_izni_yokken_pencere_korunur() {
        let mut c = cpu_ile(&[
            montaj::i(OP_YUKLE, 0, 1),
            montaj::i(OP_YUKLE, 0, 0),
            montaj::r(OP_BOL, 1, 0, false, 1),
            DUR,
            KDON,
        ]);
        vektor_kur(&mut c, VEKTOR_SIFIR_BOLME, 4);
        for _ in 0..3 {
            c.adimi_calistir().expect("tuzak vektore gider");
        }
        assert_eq!(c.derinlik(), 2, "tahliye istenmedi, pencere yerinde");
        assert_eq!(c.bellek_oku(MMIO_TUZAK_SK).unwrap(), KOD_BITI + 2);
    }

    /// Vektör 5 bir arıza değil: `TUZAK_SK` ona dokunmaz.
    #[test]
    fn vektor_bes_tuzak_adresini_degistirmez() {
        let mut c = cpu_ile(&[
            montaj::i(OP_YUKLE, 0, 0),
            montaj::i(OP_DON, 0, 0),
            DUR,
            KDON,
        ]);
        vektor_kur(&mut c, VEKTOR_DONUS_BOSALMA, 3);
        c.adimi_calistir().expect("YUKLE");
        c.adimi_calistir().expect("DON bos yiginda vektor 5'e gider");
        assert_eq!(
            c.bellek_oku(MMIO_TUZAK_SK).unwrap(),
            0,
            "gorev bitisi ariza degildir"
        );
    }

    #[test]
    fn istisna_vektore_dallanir() {
        let mut c = cpu_ile(&[
            montaj::i(OP_YUKLE, 0, 1),         // 0
            montaj::i(OP_YUKLE, 0, 0),         // 1
            montaj::r(OP_BOL, 1, 0, false, 1), // 2: sifira bolme
            DUR,                               // 3
            montaj::i(OP_YUKLE, 0, 0x300),     // 4: ISR
            montaj::i(OP_YUKLE, 0, 77),        // 5
            montaj::m(OP_YAZ, 1, 0, false, 0), // 6
            KDON,                              // 7
        ]);
        vektor_kur(&mut c, VEKTOR_SIFIR_BOLME, 4);
        let durum = c.calistir(50).expect("vektor kuruluyken tuzak yayilmaz");
        assert!(matches!(durum, CalismaDurumu::Durdu(_)));
        assert_eq!(c.ram_oku(0x300).unwrap(), 77, "istisna yordami calisti");
        assert_eq!(c.derinlik(), 2, "kesilen baglam geri yuklendi");
    }

    #[test]
    fn gecersiz_komut_vektore_dallanir() {
        let mut c = cpu_ile(&[
            0x3F << OPCODE_KAYDIRMA,           // 0: tanimsiz opcode
            DUR,                               // 1
            montaj::i(OP_YUKLE, 0, 0x300),     // 2: ISR
            montaj::i(OP_YUKLE, 0, 9),         // 3
            montaj::m(OP_YAZ, 1, 0, false, 0), // 4
            KDON,                              // 5
        ]);
        vektor_kur(&mut c, VEKTOR_GECERSIZ_KOMUT, 2);
        c.calistir(50).unwrap();
        assert_eq!(c.ram_oku(0x300).unwrap(), 9);
        assert_eq!(c.derinlik(), 0, "kesilen baglam bos yiginla geri geldi");
    }

    #[test]
    fn vektorsuz_istisna_cagirana_yayilir() {
        // Vektör kurulu değilken eski davranış korunur.
        let mut c = cpu_ile(&[0x3F << OPCODE_KAYDIRMA]);
        assert!(matches!(
            c.adimi_calistir(),
            Err(CpuTrap::InvalidOpcode { opcode: 0x3F, .. })
        ));
    }

    #[test]
    fn irq0_irq1_den_onceliklidir() {
        let mut c = cpu_ile(&[DUR]);
        vektor_kur(&mut c, VEKTOR_IRQ0, 10);
        vektor_kur(&mut c, VEKTOR_IRQ1, 20);
        c.kesme_etkin = true;
        c.bekleyen_kesmeler = IRQ_ZAMANLAYICI | IRQ_UART_RX;
        c.adimi_calistir().unwrap();
        assert_eq!(c.sk, KOD_BITI + 10, "once IRQ0 islenir");
        assert_eq!(c.bekleyen_kesmeler, IRQ_UART_RX, "IRQ1 bekliyor kalir");
        assert!(!c.kesme_etkin, "ISR icinde kesmeler kapalidir");
    }

    #[test]
    fn kesme_maskesi_irqyi_engeller() {
        let mut c = cpu_ile(&[montaj::i(OP_YUKLE, 0, 5), DUR, DUR]);
        vektor_kur(&mut c, VEKTOR_IRQ1, 2);
        c.kesme_etkin = true;
        c.kesme_maskesi = 0;
        c.bekleyen_kesmeler = IRQ_UART_RX;
        c.adimi_calistir().unwrap();
        assert_eq!(c.derinlik(), 1, "komut normal calisti");
        assert_eq!(c.bekleyen_kesmeler, IRQ_UART_RX, "kesme bekliyor kaldi");
    }

    #[test]
    fn kesmeler_kapaliyken_irq_dallanmaz() {
        let mut c = cpu_ile(&[montaj::i(OP_YUKLE, 0, 5), DUR, DUR]);
        vektor_kur(&mut c, VEKTOR_IRQ1, 2);
        c.bekleyen_kesmeler = IRQ_UART_RX;
        c.adimi_calistir().unwrap();
        assert_eq!(c.derinlik(), 1);
    }

    #[test]
    fn uart_kesmesi_yankiyi_surer() {
        // 0: KES_AC | 1: ATLA 1 (yoklama yok) | 2..: UART yordami
        let (mut c, cikti) = mmio_cpu(
            &[
                KES_AC,                            // 0
                montaj::b(OP_ATLA, 0, 1),          // 1: sonsuz ana dongu
                montaj::i(OP_YUKLE, 0, 0xFE01),    // 2: ISR, Y0 = RX
                montaj::m(OP_AL, 0, 0, true, 0),   // 3: Y0 = bayt, Y1 = RX
                montaj::i(OP_YUKLE, 0, 0xFE00),    // 4: Y0 = TX
                montaj::m(OP_YAZ, 0, 1, false, 0), // 5: [TX] = bayt
                montaj::r(OP_AT, 0, 0, false, 0),  // 6
                montaj::r(OP_AT, 0, 0, false, 0),  // 7
                montaj::r(OP_AT, 0, 0, false, 0),  // 8
                KDON,                              // 9
            ],
            b"Hi",
        );
        vektor_kur(&mut c, VEKTOR_IRQ1, 2);
        assert_eq!(c.calistir(300).unwrap(), CalismaDurumu::SinirAsildi(300));
        assert_eq!(&*cikti.lock().unwrap(), b"Hi");
        assert_eq!(c.derinlik(), 0, "ISR yigini dengeledi");
        assert!(c.kesme_yigini.is_empty());
    }

    #[test]
    fn zamanlayici_irq_uretir() {
        let mut c = cpu_ile(&[
            montaj::i(OP_YUKLE, 0, MMIO_ZAMANLAYICI_ESIK as i32), // 0
            montaj::i(OP_YUKLE, 0, 3),                            // 1
            montaj::m(OP_YAZ, 1, 0, false, 0),                    // 2: esik = 3
            KES_AC,                                               // 3
            montaj::b(OP_ATLA, 0, 4),                             // 4: sonsuz dongu
            DUR,                                                  // 5
            montaj::i(OP_YUKLE, 0, 42),                           // 6: ISR
            DUR,                                                  // 7
        ]);
        vektor_kur(&mut c, VEKTOR_IRQ0, 6);
        let durum = c.calistir(200).unwrap();
        assert!(matches!(durum, CalismaDurumu::Durdu(_)), "ISR DUR ile bitti");
        assert_eq!(c.y_oku(0).unwrap(), 42, "zamanlayici yordami calisti");
    }

    #[test]
    fn zamanlayici_kontrol_periyot_ve_sayac_ayri_yazmaclardir() {
        let mut c = Cpu::yeni();
        c.bellek_yaz(MMIO_ZAMANLAYICI_PERIYOT, 40).unwrap();
        c.bellek_yaz(MMIO_ZAMANLAYICI_KONTROL, ZAMANLAYICI_ETKIN | ZAMANLAYICI_IRQ)
            .unwrap();
        c.bellek_yaz(MMIO_ZAMANLAYICI_SAYAC, 3).unwrap();
        assert_eq!(c.bellek_oku(MMIO_ZAMANLAYICI_PERIYOT).unwrap(), 40);
        assert_eq!(c.bellek_oku(MMIO_ZAMANLAYICI_SAYAC).unwrap(), 3);
        assert_eq!(
            c.bellek_oku(MMIO_ZAMANLAYICI_KONTROL).unwrap(),
            ZAMANLAYICI_ETKIN | ZAMANLAYICI_IRQ
        );
        // Periyodu bozmadan durdurup yeniden baslatmak: kritik bolge kalibi.
        c.bellek_yaz(MMIO_ZAMANLAYICI_KONTROL, 0).unwrap();
        assert_eq!(c.bellek_oku(MMIO_ZAMANLAYICI_PERIYOT).unwrap(), 40);
    }

    #[test]
    fn zamanlayici_etkin_degilken_saymaz() {
        let mut c = cpu_ile(&[montaj::b(OP_ATLA, 0, 0)]);
        c.bellek_yaz(MMIO_ZAMANLAYICI_PERIYOT, 5).unwrap();
        c.calistir(20).unwrap();
        assert_eq!(
            c.bellek_oku(MMIO_ZAMANLAYICI_SAYAC).unwrap(),
            0,
            "ETKIN kurulmadan sayac ilerlemez"
        );
        assert_eq!(c.bekleyen_kesmeler, 0);
    }

    #[test]
    fn zamanlayici_irq_biti_olmadan_kesme_uretmez() {
        let mut c = cpu_ile(&[montaj::b(OP_ATLA, 0, 0)]);
        c.bellek_yaz(MMIO_ZAMANLAYICI_PERIYOT, 4).unwrap();
        c.bellek_yaz(MMIO_ZAMANLAYICI_KONTROL, ZAMANLAYICI_ETKIN)
            .unwrap();
        c.calistir(20).unwrap();
        assert_eq!(c.bekleyen_kesmeler, 0, "IRQ biti kapaliyken hat kalkmaz");
        assert!(
            c.bellek_oku(MMIO_ZAMANLAYICI_SAYAC).unwrap() <= 4,
            "sayac yine de donuyor"
        );
    }

    #[test]
    fn zamanlayici_esigi_takma_addir() {
        let mut c = Cpu::yeni();
        // Cekirdek tahliyeyi bir kez kurar; zaman dilimini degistirmek onu
        // dusurmemeli.
        c.bellek_yaz(MMIO_ZAMANLAYICI_KONTROL, ZAMANLAYICI_TAHLIYE)
            .unwrap();
        c.bellek_yaz(MMIO_ZAMANLAYICI_ESIK, 7).unwrap();
        assert_eq!(c.bellek_oku(MMIO_ZAMANLAYICI_PERIYOT).unwrap(), 7);
        assert_eq!(
            c.bellek_oku(MMIO_ZAMANLAYICI_KONTROL).unwrap(),
            ZAMANLAYICI_ETKIN | ZAMANLAYICI_IRQ | ZAMANLAYICI_TAHLIYE
        );
        c.bellek_yaz(MMIO_ZAMANLAYICI_ESIK, 0).unwrap();
        assert_eq!(
            c.bellek_oku(MMIO_ZAMANLAYICI_KONTROL).unwrap(),
            ZAMANLAYICI_TAHLIYE,
            "0 yazmak zamanlayiciyi susturur, tahliye tercihini silmez"
        );
    }

    /// Tahliye bitiyle IRQ0'a girildiginde pencere, dokulme ve donus yigini
    /// bosalir; `KDON` ucunu de geri getirir.
    #[test]
    fn tam_tahliye_pencereyi_bosaltir_kdon_geri_yukler() {
        let mut c = cpu_ile(&[
            montaj::b(OP_ATLA, 0, 0), // 0: kesilecek gorev
            KDON,                     // 1: cizelgeleyici
        ]);
        vektor_kur(&mut c, VEKTOR_IRQ0, 1);
        // Pencereyi tasirip RAM'e dokturelim: 10 eleman = 8 pencere + 2 dokulme.
        for i in 0..10u32 {
            c.push(100 + i).unwrap();
        }
        c.donus_yigini.push(KOD_BITI | 0x40);
        assert_eq!(c.derinlik(), PENCERE_BOYU);
        assert_eq!(c.toplam_derinlik(), 10);

        c.bellek_yaz(MMIO_ZAMANLAYICI_PERIYOT, 1).unwrap();
        c.bellek_yaz(
            MMIO_ZAMANLAYICI_KONTROL,
            ZAMANLAYICI_ETKIN | ZAMANLAYICI_IRQ | ZAMANLAYICI_TAHLIYE,
        )
        .unwrap();
        c.kesme_etkin = true;

        c.adimi_calistir().unwrap(); // gorev komutu; sayac sifirlanir
        c.adimi_calistir().unwrap(); // IRQ0 gonderimi
        assert_eq!(c.sk, KOD_BITI | 1, "cizelgeleyiciye dallandi");
        assert_eq!(c.derinlik(), 0, "cizelgeleyici bos pencerede uyanir");
        assert_eq!(c.toplam_derinlik(), 0, "dokulme yigini da bosaldi");
        assert!(c.donus_yigini.is_empty(), "donus yigini da bosaldi");
        assert_eq!(
            c.bellek_oku(MMIO_KESME_BAYRAK).unwrap() & KESME_BAYRAK_TAHLIYE,
            KESME_BAYRAK_TAHLIYE
        );

        c.adimi_calistir().unwrap(); // KDON
        assert_eq!(c.toplam_derinlik(), 10, "gorevin yigini geri geldi");
        assert_eq!(c.y_oku(0).unwrap(), 109);
        assert_eq!(c.y_oku(7).unwrap(), 102);
        assert_eq!(c.donus_yigini, vec![KOD_BITI | 0x40]);
    }

    #[test]
    fn tahliye_biti_kapaliyken_pencere_korunur() {
        let mut c = cpu_ile(&[montaj::b(OP_ATLA, 0, 0), DUR]);
        vektor_kur(&mut c, VEKTOR_IRQ0, 1);
        c.push(5).unwrap();
        c.push(6).unwrap();
        c.bellek_yaz(MMIO_ZAMANLAYICI_PERIYOT, 1).unwrap();
        c.bellek_yaz(MMIO_ZAMANLAYICI_KONTROL, ZAMANLAYICI_ETKIN | ZAMANLAYICI_IRQ)
            .unwrap();
        c.kesme_etkin = true;
        c.adimi_calistir().unwrap();
        c.adimi_calistir().unwrap();
        assert_eq!(c.sk, KOD_BITI | 1);
        assert_eq!(c.derinlik(), 2, "eski davranis: yordam gorevin penceresinde");
        assert_eq!(c.bellek_oku(MMIO_KESME_BAYRAK).unwrap() & KESME_BAYRAK_TAHLIYE, 0);
    }

    #[test]
    fn kesme_sk_ve_bayrak_cerceveyi_gosterir() {
        let mut c = cpu_ile(&[
            montaj::i(OP_YUKLE, 0, 1), // 0
            SISTEM,                    // 1
            DUR,                       // 2
            DUR,                       // 3: yordam
        ]);
        vektor_kur(&mut c, VEKTOR_SISTEM, 3);
        assert_eq!(c.bellek_oku(MMIO_KESME_SK).unwrap(), 0, "cerceve yokken 0");
        c.kesme_etkin = true;
        c.adimi_calistir().unwrap();
        c.adimi_calistir().unwrap();
        assert_eq!(
            c.bellek_oku(MMIO_KESME_SK).unwrap(),
            KOD_BITI | 2,
            "kesilen gorevin donus adresi"
        );
        let bayrak = c.bellek_oku(MMIO_KESME_BAYRAK).unwrap();
        assert_eq!(bayrak & KESME_BAYRAK_IE, KESME_BAYRAK_IE);
        assert_eq!(bayrak >> KESME_BAYRAK_DERINLIK_KAYDIRMA, 1, "kesilen derinlik");
    }

    #[test]
    fn zamanlayici_esigi_ve_maske_yazmaclari() {
        let mut c = Cpu::yeni();
        c.bellek_yaz(MMIO_ZAMANLAYICI_ESIK, 7).unwrap();
        assert_eq!(c.bellek_oku(MMIO_ZAMANLAYICI_ESIK).unwrap(), 7);
        c.bellek_yaz(MMIO_KESME_MASKESI, IRQ_ZAMANLAYICI).unwrap();
        assert_eq!(c.kesme_maskesi, IRQ_ZAMANLAYICI);
        assert_eq!(c.bellek_oku(MMIO_KESME_MASKESI).unwrap(), IRQ_ZAMANLAYICI);
    }

    #[test]
    fn sifirlama_vektoru_sk_yukler() {
        let mut c = cpu_ile(&[DUR, DUR, montaj::i(OP_YUKLE, 0, 5), DUR]);
        vektor_kur(&mut c, VEKTOR_SIFIRLAMA, 2);
        c.sifirla(KOD_BITI);
        assert_eq!(c.sk, KOD_BITI + 2);
    }

    #[test]
    fn sifirlama_vektoru_yoksa_yedek_kullanilir() {
        let mut c = cpu_ile(&[DUR]);
        c.sifirla(KOD_BITI + 9);
        assert_eq!(c.sk, KOD_BITI + 9);
    }

    // --- Bağlam değiştirme (TCB) ---------------------------------------------

    #[test]
    fn kdon_pencereyi_ve_yiginlari_geri_yukler() {
        let mut c = cpu_ile(&[
            SISTEM,                            // 0
            DUR,                               // 1
            montaj::i(OP_YUKLE, 0, 111),       // 2: ISR pencereyi kirletir
            montaj::i(OP_YUKLE, 0, 222),       // 3
            montaj::r(OP_AT, 0, 0, false, 0),  // 4: dengesiz birakir
            KDON,                              // 5
        ]);
        vektor_kur(&mut c, VEKTOR_SISTEM, 2);
        c.push(7).unwrap();
        c.push(8).unwrap();
        c.calistir(50).unwrap();
        assert_eq!(c.derinlik(), 2, "yordam dengesiz biraksa da derinlik doner");
        assert_eq!(c.y_oku(0).unwrap(), 8);
        assert_eq!(c.y_oku(1).unwrap(), 7);
    }

    #[test]
    fn baglam_kaydet_ve_yukle_gorev_degistirir() {
        let mut c = cpu_ile(&[
            DUR,                       // 0
            montaj::i(OP_YUKLE, 0, 5), // 1: gorev A govdesi
            DUR,                       // 2
            montaj::i(OP_YUKLE, 0, 9), // 3: gorev B govdesi
            DUR,                       // 4
        ]);
        // Gorev B'nin TCB'sini elle kur.
        let tcb_b = 0x400u32;
        c.ram_yaz(tcb_b + TCB_SK, KOD_BITI + 3).unwrap();
        c.ram_yaz(tcb_b + TCB_KESME_ETKIN, 1).unwrap();

        // Gorev A calisirken bir kesme cercevesi olustur.
        c.sk = KOD_BITI + 1;
        c.push(42).unwrap();
        c.kesme_etkin = true;
        let cerceve = c.cerceve_al();
        c.kesme_yigini.push(cerceve);

        let tcb_a = 0x300u32;
        c.bellek_yaz(MMIO_BAGLAM_KAYDET, tcb_a).unwrap();
        assert_eq!(c.ram_oku(tcb_a + TCB_SK).unwrap(), KOD_BITI + 1);
        assert_eq!(c.ram_oku(tcb_a + TCB_DERINLIK).unwrap(), 1);
        assert_eq!(c.ram_oku(tcb_a + TCB_KESME_ETKIN).unwrap(), 1);
        let slot = c.ram_oku(tcb_a + TCB_TOS_PTR).unwrap();
        assert_eq!(c.ram_oku(tcb_a + TCB_PENCERE + slot).unwrap(), 42);

        c.bellek_yaz(MMIO_BAGLAM_YUKLE, tcb_b).unwrap();
        let cerceve = c.kesme_yigini.pop().unwrap();
        c.cerceveyi_geri_yukle(cerceve).unwrap();
        assert_eq!(c.sk, KOD_BITI + 3, "gorev B kendi SK'siyle uyandi");
        assert_eq!(c.derinlik(), 0, "gorev B bos yiginla basliyor");
        assert!(c.kesme_etkin);
    }

    #[test]
    fn baglam_dokulme_ve_donus_yiginini_tasir() {
        let mut c = cpu_ile(&[DUR]);
        for i in 1..=12u32 {
            c.push(i).unwrap();
        }
        c.donus_yigini.push(KOD_BITI + 7);
        let cerceve = c.cerceve_al();
        c.kesme_yigini.push(cerceve);

        let tcb = 0x400u32;
        c.bellek_yaz(MMIO_BAGLAM_KAYDET, tcb).unwrap();
        assert_eq!(c.ram_oku(tcb + TCB_DOKULME_BOYUTU).unwrap(), 4);
        assert_eq!(c.ram_oku(tcb + TCB_DONUS_BOYUTU).unwrap(), 1);
        assert_eq!(c.ram_oku(tcb + TCB_DOKULME_ALANI).unwrap(), 1, "en eski eleman");
        assert_eq!(c.ram_oku(tcb + TCB_DONUS_ALANI).unwrap(), KOD_BITI + 7);

        // Tum durumu sil, sonra TCB'den geri yukle.
        c.yurutmeyi_sifirla();
        let bos = c.cerceve_al();
        c.kesme_yigini.push(bos);
        c.bellek_yaz(MMIO_BAGLAM_YUKLE, tcb).unwrap();
        let cerceve = c.kesme_yigini.pop().unwrap();
        c.cerceveyi_geri_yukle(cerceve).unwrap();

        assert_eq!(c.toplam_derinlik(), 12);
        assert_eq!(c.dokulme_sayisi(), 4);
        for beklenen in (1..=12u32).rev() {
            assert_eq!(c.pop().unwrap(), beklenen, "LIFO sirasi korundu");
        }
        assert_eq!(c.donus_yigini, vec![KOD_BITI + 7]);
    }

    #[test]
    fn baglam_islemleri_cerceve_ister() {
        let mut c = Cpu::yeni();
        assert!(matches!(
            c.bellek_yaz(MMIO_BAGLAM_KAYDET, 0x400),
            Err(CpuTrap::MissingInterruptFrame { .. })
        ));
        assert!(matches!(
            c.bellek_yaz(MMIO_BAGLAM_YUKLE, 0x400),
            Err(CpuTrap::MissingInterruptFrame { .. })
        ));
    }

    #[test]
    fn tcb_cevre_birimi_penceresinde_olamaz() {
        let mut c = cpu_ile(&[DUR]);
        let cerceve = c.cerceve_al();
        c.kesme_yigini.push(cerceve);
        assert!(matches!(
            c.bellek_yaz(MMIO_BAGLAM_KAYDET, MMIO_TABANI),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::MmioWindow,
                ..
            })
        ));
        // TCB'nin kuyrugu pencereye tasarsa da reddedilir.
        let sinir = MMIO_TABANI - TCB_TOPLAM_BOYU as u32 + 1;
        assert!(matches!(
            c.bellek_yaz(MMIO_BAGLAM_KAYDET, sinir),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::MmioWindow,
                ..
            })
        ));
    }

    // --- Sanal disk -----------------------------------------------------------

    /// İçeriği bilinen tek sektörlük bir disk takar.
    fn diskli_cpu(sektor: u32, veri: &[u32]) -> Cpu {
        let mut c = cpu_ile(&[DUR]);
        let mut disk = DiskAygiti::bellekte(4);
        let mut tam = vec![0u32; SEKTOR_BOYU];
        tam[..veri.len()].copy_from_slice(veri);
        disk.sektor_yaz(sektor, &tam).unwrap();
        c.disk_tak(Some(disk));
        c
    }

    #[test]
    fn disk_sektoru_rame_okur() {
        let mut c = diskli_cpu(2, &[11, 22, 33]);
        c.bellek_yaz(MMIO_DISK_SEKTOR, 2).unwrap();
        c.bellek_yaz(MMIO_DISK_RAM_HEDEF, 0x400).unwrap();
        c.bellek_yaz(MMIO_DISK_KOMUT, DISK_KOMUT_OKU).unwrap();
        assert_eq!(c.bellek_oku(MMIO_DISK_DURUM).unwrap(), DISK_BOSTA);
        assert_eq!(c.ram_oku(0x400).unwrap(), 11);
        assert_eq!(c.ram_oku(0x402).unwrap(), 33);
        assert_eq!(c.ram_oku(0x400 + SEKTOR_BOYU as u32 - 1).unwrap(), 0);
        assert_eq!(c.bellek_oku(MMIO_DISK_KAPASITE).unwrap(), 4);
    }

    #[test]
    fn disk_ramden_sektore_yazar() {
        let mut c = diskli_cpu(0, &[]);
        for i in 0..SEKTOR_BOYU as u32 {
            c.ram_yaz(0x500 + i, i + 1).unwrap();
        }
        c.bellek_yaz(MMIO_DISK_SEKTOR, 3).unwrap();
        c.bellek_yaz(MMIO_DISK_RAM_HEDEF, 0x500).unwrap();
        c.bellek_yaz(MMIO_DISK_KOMUT, DISK_KOMUT_YAZ).unwrap();
        assert_eq!(c.bellek_oku(MMIO_DISK_DURUM).unwrap(), DISK_BOSTA);
        let geri = c.disk().unwrap().sektor_oku(3).unwrap();
        assert_eq!(geri[0], 1);
        assert_eq!(geri[SEKTOR_BOYU - 1], SEKTOR_BOYU as u32);
    }

    #[test]
    fn disk_kod_bolgesine_izinsiz_yazamaz() {
        let mut c = diskli_cpu(1, &[7]);
        c.bellek_yaz(MMIO_DISK_SEKTOR, 1).unwrap();
        c.bellek_yaz(MMIO_DISK_RAM_HEDEF, KOD_BITI | 0x800).unwrap();
        assert!(matches!(
            c.bellek_yaz(MMIO_DISK_KOMUT, DISK_KOMUT_OKU),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::WriteToCode,
                ..
            })
        ));
        assert_eq!(c.ram_oku(KOD_BITI | 0x800).unwrap(), 0, "aktarim yapilmadi");
    }

    #[test]
    fn disk_izinliyken_kod_bolgesine_yazar() {
        let mut c = diskli_cpu(1, &[7, 8]);
        c.bellek_yaz(MMIO_KOD_YAZMA_IZNI, 1).unwrap();
        c.bellek_yaz(MMIO_DISK_SEKTOR, 1).unwrap();
        c.bellek_yaz(MMIO_DISK_RAM_HEDEF, KOD_BITI | 0x800).unwrap();
        c.bellek_yaz(MMIO_DISK_KOMUT, DISK_KOMUT_OKU).unwrap();
        assert_eq!(c.bellek_oku(MMIO_DISK_DURUM).unwrap(), DISK_BOSTA);
        assert_eq!(c.ram_oku(KOD_BITI | 0x800).unwrap(), 7);
        assert_eq!(c.ram_oku(KOD_BITI | 0x801).unwrap(), 8);
        // Izin kapatilinca koruma geri gelir.
        c.bellek_yaz(MMIO_KOD_YAZMA_IZNI, 0).unwrap();
        assert!(matches!(
            c.bellek_yaz(KOD_BITI | 0x800, 99),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::WriteToCode,
                ..
            })
        ));
    }

    #[test]
    fn kod_yazma_izni_yaz_komutunu_da_acar() {
        let mut c = cpu_ile(&[DUR]);
        c.bellek_yaz(MMIO_KOD_YAZMA_IZNI, 1).unwrap();
        c.bellek_yaz(KOD_BITI | 0x900, 1234).unwrap();
        assert_eq!(c.ram_oku(KOD_BITI | 0x900).unwrap(), 1234);
        assert!(c.kod_yazma_izni());
    }

    #[test]
    fn disk_gecersiz_sektor_hata_verir() {
        let mut c = diskli_cpu(0, &[1]);
        c.bellek_yaz(MMIO_DISK_SEKTOR, 99).unwrap();
        c.bellek_yaz(MMIO_DISK_RAM_HEDEF, 0x400).unwrap();
        c.bellek_yaz(MMIO_DISK_KOMUT, DISK_KOMUT_OKU).unwrap();
        assert_eq!(c.bellek_oku(MMIO_DISK_DURUM).unwrap(), DISK_HATA);
        assert_eq!(c.ram_oku(0x400).unwrap(), 0, "aktarim yapilmadi");
    }

    #[test]
    fn disk_gecersiz_hedef_hata_verir() {
        let mut c = diskli_cpu(0, &[1]);
        c.bellek_yaz(MMIO_DISK_SEKTOR, 0).unwrap();
        // Cevre birimi penceresine aktarim yumusak hatadir.
        c.bellek_yaz(MMIO_DISK_RAM_HEDEF, MMIO_TABANI).unwrap();
        c.bellek_yaz(MMIO_DISK_KOMUT, DISK_KOMUT_OKU).unwrap();
        assert_eq!(c.bellek_oku(MMIO_DISK_DURUM).unwrap(), DISK_HATA);
        // Veri bolgesinin sonunu asan aktarim da yumusak hatadir.
        c.bellek_yaz(MMIO_DISK_RAM_HEDEF, VARSAYILAN_VERI_BOYU as u32 - 4)
            .unwrap();
        c.bellek_yaz(MMIO_DISK_KOMUT, DISK_KOMUT_OKU).unwrap();
        assert_eq!(c.bellek_oku(MMIO_DISK_DURUM).unwrap(), DISK_HATA);
    }

    #[test]
    fn disk_yokken_kapasite_sifir_ve_komut_hata() {
        let mut c = cpu_ile(&[DUR]);
        assert_eq!(c.bellek_oku(MMIO_DISK_KAPASITE).unwrap(), 0);
        c.bellek_yaz(MMIO_DISK_KOMUT, DISK_KOMUT_OKU).unwrap();
        assert_eq!(c.bellek_oku(MMIO_DISK_DURUM).unwrap(), DISK_HATA);
    }

    #[test]
    fn bilinmeyen_disk_komutu_hata_verir() {
        let mut c = diskli_cpu(0, &[1]);
        c.bellek_yaz(MMIO_DISK_KOMUT, 9).unwrap();
        assert_eq!(c.bellek_oku(MMIO_DISK_DURUM).unwrap(), DISK_HATA);
    }

    // --- Bütünleşik programlar -----------------------------------------------

    #[test]
    fn bir_den_ona_toplam_55() {
        let mut c = cpu_ile(&crate::ornek_program::toplam_1_10());
        let durum = c.calistir(10_000).expect("program tuzaksiz bitmeli");
        assert!(matches!(durum, CalismaDurumu::Durdu(_)));
        assert!(!c.calisiyor);
        assert_eq!(c.y_oku(0).unwrap(), 55);
        assert_eq!(c.derinlik(), 1, "yiginda yalnizca toplam kalmali");
    }

    #[test]
    fn dokulmeyi_zorlayan_program() {
        // 12 eleman: pencere taşar, 4'ü RAM'e dökülür, toplama sırasında hepsi
        // geri çekilir. 1 + 2 + ... + 12 = 78.
        let mut c = cpu_ile(&crate::ornek_program::dokulmeli_toplam(12));
        c.calistir(10_000).unwrap();
        assert_eq!(c.y_oku(0).unwrap(), 78);
        assert_eq!(c.toplam_derinlik(), 1);
        assert_eq!(c.dokulme_sayisi(), 0, "tum dokulmus elemanlar geri cekilmeli");
    }
}
