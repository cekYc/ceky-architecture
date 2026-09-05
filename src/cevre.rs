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
//!
//! Aralıktaki tanımsız adresler ayrılmıştır: okumaları 0 döner, yazmaları
//! etkisizdir.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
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

/// `KONSOL_DURUM` bit 0: gönderme birimi hazır (daima set).
pub const DURUM_TX_HAZIR: u32 = 1 << 0;
/// `KONSOL_DURUM` bit 1: okunmayı bekleyen girdi var.
pub const DURUM_RX_HAZIR: u32 = 1 << 1;

/// IRQ0 hattı: zamanlayıcı taştı.
pub const IRQ_ZAMANLAYICI: u32 = 1 << 0;
/// IRQ1 hattı: konsoldan yeni bayt geldi.
pub const IRQ_UART_RX: u32 = 1 << 1;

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
