//! # 31-Bit Pencereli Yığın (Stack Windowing) İşlemcisi — Emülatör Çekirdeği
//!
//! Sözcük adreslemeli, 31-bit genişlikte, endianness'ı olmayan deneysel bir
//! mimarinin emülatörü. Harici bağımlılık yoktur.
//!
//! ## Sayı gösterimi
//!
//! Her kelime `u32` içinde tutulur ve daima [`KELIME_MASKESI`] ile sınırlanır;
//! bit 31 hiçbir zaman set edilmez. Aritmetik karşılaştırmalar, bölme, işaretli
//! kaydırma ve dallanma koşulları kelimeyi 31-bit ikiye tümleyen işaretli sayı
//! olarak yorumlar: geçerli aralık `-2^30 ..= 2^30 - 1`.
//!
//! ## Adres alanı (hibrit koruma)
//!
//! Adresin bit 30'u ([`KOD_BITI`]) bölge seçicisidir: 1 ise kod, 0 ise veri.
//! Kalan bit 29..0 bölge içi ofsettir. İki bölge tek bir `Vec<u32>` üzerinde
//! ardışık tutulur; birbirlerine takma ad (alias) olmazlar. Koruma kuralları:
//!
//! * `SK` yalnızca kod bölgesinde gezebilir; veri alanına düşerse tuzak üretir.
//! * Veri bölgesindeki `0xFE00`..`0xFFFF` penceresi RAM değil çevre birimidir;
//!   bkz. [`cevre`].
//! * `YAZ` kod bölgesine yazamaz. (Okuma serbesttir: `AL` kod alanından okuyabilir,
//!   bu sayede sabit tabloları kodun yanına gömülebilir.)
//!
//! ## Modüller
//!
//! * [`komut`] — komut biçimleri, opcode sabitleri, bit parselleme ve sökme.
//! * [`cpu`] — işlemci durumu, yığın penceresi, bellek ve yürütme döngüsü.
//! * [`montaj`] — makine kodu üreten kodlayıcı yardımcıları.
//! * [`ornek_program`] — doğrulama programlarının makine kodu.
//! * [`derleyici`] — `.ceky` / `.asm` metnini ikiliye çeviren iki geçişli derleyici.
//! * [`ikili`] — çalıştırılabilir dosya biçimi ve emülatöre yüklenmesi.
//! * [`cevre`] — MMIO adres haritası, G/Ç arayüzü ve sanal disk aygıtı.
//! * [`disk_imaji`] — derlenmiş programlardan önyüklenebilir disk imajı üretir.
//! * [`dil`] — yüksek seviyeli dilin sözcükleyici, ayrıştırıcı ve AST modülleri.
//! * `tui` — `ceky izle` hata ayıklayıcısı (`tui` özelliği açıkken).

pub mod cevre;
pub mod cpu;
pub mod derleyici;
pub mod dil;
pub mod cekyfs_imaji;
pub mod disk_imaji;
pub mod ikili;
#[cfg(test)]
mod kabuk_testleri;
pub mod komut;
pub mod montaj;
pub mod ornek_program;
#[cfg(feature = "grafik")]
pub mod grafik;
#[cfg(test)]
mod grafik_testleri;
#[cfg(test)]
mod gorev_testleri;
#[cfg(test)]
mod donanim_vektor;
#[cfg(test)]
mod onyukleme_testleri;
#[cfg(feature = "tui")]
pub mod tui;

pub use cevre::{BosIo, DiskAygiti, IoArayuzu, TamponIo, TerminalIo};
pub use cpu::{CalismaDurumu, Cpu, CpuTrap, FaultKind};
pub use derleyici::{derle, DerlemeHatasi};
pub use disk_imaji::{imaj_olustur, DiskImaji, DizinGirdisi, ImajHatasi};
pub use ikili::{Ikili, IkiliHatasi};
pub use komut::Komut;

/// Kelime genişliği (bit).
pub const KELIME_BITI: u32 = 31;

/// 31-bit kelime maskesi. Tüm kelime değerleri bu maskeden geçirilir.
pub const KELIME_MASKESI: u32 = 0x7FFF_FFFF;

/// Adresin kod bölgesini işaretleyen biti (bit 30).
pub const KOD_BITI: u32 = 0x4000_0000;

/// Adresin bölge içi ofset kısmı (bit 29..0).
pub const ADRES_OFSET_MASKESI: u32 = 0x3FFF_FFFF;

/// Donanımsal aktif pencerenin eleman sayısı (Y0..Y7).
pub const PENCERE_BOYU: usize = 8;

/// En büyük işaretli kelime değeri (`2^30 - 1`).
pub const EN_BUYUK: i32 = (1 << 30) - 1;

/// En küçük işaretli kelime değeri (`-2^30`).
pub const EN_KUCUK: i32 = -(1 << 30);

/// `bit_sayisi` genişliğindeki bir alanı ikiye tümleyen işaret genişletmesiyle
/// `i32`'ye çevirir. Alan dışındaki üst bitler yok sayılır.
///
/// `bit_sayisi` 1..=32 aralığında olmalıdır.
///
/// ```
/// # use yigin31::isaret_genislet;
/// assert_eq!(isaret_genislet(0x3F_FFFF, 22), -1);
/// assert_eq!(isaret_genislet(0x20_0000, 22), -(1 << 21));
/// assert_eq!(isaret_genislet(0x00_0001, 22), 1);
/// ```
#[inline]
pub const fn isaret_genislet(deger: u32, bit_sayisi: u32) -> i32 {
    let kaydirma = 32 - bit_sayisi;
    ((deger << kaydirma) as i32) >> kaydirma
}

/// 22-bit sabit alanını (I ve B biçimleri) işaret genişletir.
#[inline]
pub const fn isaret_genislet_22(deger: u32) -> i32 {
    isaret_genislet(deger, 22)
}

/// 18-bit ofset alanını (M biçimi) işaret genişletir.
#[inline]
pub const fn isaret_genislet_18(deger: u32) -> i32 {
    isaret_genislet(deger, 18)
}

/// 31-bit kelimeyi işaretli tam sayı olarak yorumlar.
#[inline]
pub const fn isaretli(kelime: u32) -> i32 {
    isaret_genislet(kelime, KELIME_BITI)
}

/// Geniş bir ara sonucu 31-bit kelimeye indirger (modulo `2^31`).
#[inline]
pub const fn kelime(deger: i64) -> u32 {
    (deger as u32) & KELIME_MASKESI
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn isaret_genisletme_sinirlari() {
        // 22-bit
        assert_eq!(isaret_genislet_22(0), 0);
        assert_eq!(isaret_genislet_22(0x1F_FFFF), (1 << 21) - 1);
        assert_eq!(isaret_genislet_22(0x20_0000), -(1 << 21));
        assert_eq!(isaret_genislet_22(0x3F_FFFF), -1);
        // 18-bit
        assert_eq!(isaret_genislet_18(0), 0);
        assert_eq!(isaret_genislet_18(0x1_FFFF), (1 << 17) - 1);
        assert_eq!(isaret_genislet_18(0x2_0000), -(1 << 17));
        assert_eq!(isaret_genislet_18(0x3_FFFF), -1);
    }

    #[test]
    fn alan_disi_ust_bitler_yok_sayilir() {
        // 22-bit alanın üstünde kalan bitler sonucu etkilememeli.
        assert_eq!(isaret_genislet_22(0xFFC0_0001), 1);
        assert_eq!(isaret_genislet_18(0xFFFC_0001), 1);
    }

    #[test]
    fn kelime_yorumu() {
        assert_eq!(isaretli(0), 0);
        assert_eq!(isaretli(1), 1);
        assert_eq!(isaretli(KELIME_MASKESI), -1);
        assert_eq!(isaretli(0x3FFF_FFFF), EN_BUYUK);
        assert_eq!(isaretli(0x4000_0000), EN_KUCUK);
    }

    #[test]
    fn kelime_indirgeme_modulo_2_31() {
        assert_eq!(kelime(-1), KELIME_MASKESI);
        assert_eq!(kelime(0), 0);
        assert_eq!(kelime(EN_BUYUK as i64 + 1), 0x4000_0000); // taşma sarmalı
        assert_eq!(kelime(EN_KUCUK as i64 - 1), 0x3FFF_FFFF);
        assert_eq!(isaretli(kelime(EN_BUYUK as i64 + 1)), EN_KUCUK);
    }
}
