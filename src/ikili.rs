//! Çalıştırılabilir ikili dosya biçimi (`.bin`) ve emülatöre yüklenmesi.
//!
//! Dosya, 28 baytlık bir başlık ile onu izleyen kod ve veri kelimelerinden
//! oluşur. Tüm alanlar 32-bit küçük sonlu (little-endian) tam sayıdır; kelime
//! değerleri 31 bite maskelenmiş hâlde saklanır.
//!
//! ```text
//! ofset  alan
//! 0      sihir  "CEKY"
//! 4      surum  (= 1)
//! 8      giris  (31-bit baslangic adresi, bit 30 = 1)
//! 12     kod_tabani  (31-bit adres, bit 30 = 1)
//! 16     kod_sayisi  (kelime)
//! 20     veri_tabani (31-bit adres, bit 30 = 0)
//! 24     veri_sayisi (kelime)
//! 28     kod kelimeleri, ardindan veri kelimeleri
//! ```

use std::fmt;

use crate::cpu::CpuTrap;
use crate::{Cpu, ADRES_OFSET_MASKESI, KELIME_MASKESI, KOD_BITI};

/// Dosyanın ilk dört baytı.
pub const SIHIR: [u8; 4] = *b"CEKY";
/// Desteklenen biçim sürümü.
pub const SURUM: u32 = 1;
/// Başlık uzunluğu (bayt).
pub const BASLIK_BAYT: usize = 28;

/// Yüklemeye hazır program görüntüsü.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ikili {
    /// Yürütmenin başlayacağı adres.
    pub giris: u32,
    /// Kod görüntüsünün yükleneceği ilk adres.
    pub kod_tabani: u32,
    /// Kod kelimeleri.
    pub kod: Vec<u32>,
    /// Veri görüntüsünün yükleneceği ilk adres.
    pub veri_tabani: u32,
    /// Veri kelimeleri.
    pub veri: Vec<u32>,
}

/// İkili dosya çözümlenirken bulunan biçim hataları.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IkiliHatasi {
    /// Dosya "CEKY" imzasıyla başlamıyor.
    Sihir,
    /// Bilinmeyen biçim sürümü.
    Surum(u32),
    /// Dosya başlığın veya bildirilen bölümlerin gerektirdiğinden kısa.
    Kesik { beklenen: usize, bulunan: usize },
    /// Bir kelime 31 bite sığmıyor.
    GecersizKelime { indeks: usize, deger: u32 },
    /// Bir adres alanı bulunduğu bölgeye ait değil.
    GecersizAdres { alan: &'static str, adres: u32 },
}

impl fmt::Display for IkiliHatasi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IkiliHatasi::Sihir => write!(f, "dosya CEKY imzasiyla baslamiyor"),
            IkiliHatasi::Surum(s) => write!(f, "desteklenmeyen surum: {s} (beklenen {SURUM})"),
            IkiliHatasi::Kesik { beklenen, bulunan } => write!(
                f,
                "dosya kesik: {beklenen} bayt bekleniyordu, {bulunan} bayt var"
            ),
            IkiliHatasi::GecersizKelime { indeks, deger } => write!(
                f,
                "kelime {indeks} 31 bite sigmiyor: 0x{deger:08X}"
            ),
            IkiliHatasi::GecersizAdres { alan, adres } => {
                write!(f, "{alan} alani gecersiz adres tasiyor: 0x{adres:08X}")
            }
        }
    }
}

impl std::error::Error for IkiliHatasi {}

impl Ikili {
    /// Baytların bir CEKY ikilisi gibi başlayıp başlamadığını söyler.
    ///
    /// Kaynak metnini ikiliden ayırt etmek için yeterlidir.
    pub fn imzali_mi(bayt: &[u8]) -> bool {
        bayt.len() >= SIHIR.len() && bayt[..SIHIR.len()] == SIHIR
    }

    /// Görüntüyü dosyaya yazılabilir baytlara çevirir.
    pub fn bayta_cevir(&self) -> Vec<u8> {
        let mut cikti = Vec::with_capacity(BASLIK_BAYT + 4 * (self.kod.len() + self.veri.len()));
        cikti.extend_from_slice(&SIHIR);
        for alan in [
            SURUM,
            self.giris,
            self.kod_tabani,
            self.kod.len() as u32,
            self.veri_tabani,
            self.veri.len() as u32,
        ] {
            cikti.extend_from_slice(&alan.to_le_bytes());
        }
        for &k in self.kod.iter().chain(self.veri.iter()) {
            cikti.extend_from_slice(&(k & KELIME_MASKESI).to_le_bytes());
        }
        cikti
    }

    /// Baytlardan görüntüyü çözer ve tutarlılığını denetler.
    pub fn bayttan_coz(bayt: &[u8]) -> Result<Self, IkiliHatasi> {
        if !Self::imzali_mi(bayt) {
            return Err(IkiliHatasi::Sihir);
        }
        if bayt.len() < BASLIK_BAYT {
            return Err(IkiliHatasi::Kesik {
                beklenen: BASLIK_BAYT,
                bulunan: bayt.len(),
            });
        }
        let alan = |i: usize| u32::from_le_bytes(bayt[i..i + 4].try_into().expect("4 bayt"));
        let surum = alan(4);
        if surum != SURUM {
            return Err(IkiliHatasi::Surum(surum));
        }
        let giris = alan(8);
        let kod_tabani = alan(12);
        let kod_sayisi = alan(16) as usize;
        let veri_tabani = alan(20);
        let veri_sayisi = alan(24) as usize;

        let beklenen = BASLIK_BAYT + 4 * (kod_sayisi + veri_sayisi);
        if bayt.len() < beklenen {
            return Err(IkiliHatasi::Kesik {
                beklenen,
                bulunan: bayt.len(),
            });
        }
        adres_dogrula("giris", giris, true)?;
        adres_dogrula("kod_tabani", kod_tabani, true)?;
        if veri_sayisi > 0 {
            adres_dogrula("veri_tabani", veri_tabani, false)?;
        }

        let mut kelimeler = Vec::with_capacity(kod_sayisi + veri_sayisi);
        for i in 0..kod_sayisi + veri_sayisi {
            let deger = alan(BASLIK_BAYT + 4 * i);
            if deger & !KELIME_MASKESI != 0 {
                return Err(IkiliHatasi::GecersizKelime { indeks: i, deger });
            }
            kelimeler.push(deger);
        }
        let veri = kelimeler.split_off(kod_sayisi);
        Ok(Ikili {
            giris,
            kod_tabani,
            kod: kelimeler,
            veri_tabani,
            veri,
        })
    }
}

fn adres_dogrula(alan: &'static str, adres: u32, kod_olmali: bool) -> Result<(), IkiliHatasi> {
    let gecerli = adres & !KELIME_MASKESI == 0 && (adres & KOD_BITI != 0) == kod_olmali;
    if gecerli {
        Ok(())
    } else {
        Err(IkiliHatasi::GecersizAdres { alan, adres })
    }
}

impl Cpu {
    /// Program görüntüsünü belleğe yükler ve işlemciyi sıfırlar.
    ///
    /// `SK`, kuruluysa 0 numaralı sıfırlama vektöründen, değilse görüntünün
    /// `giris` alanından yüklenir.
    pub fn ikiliyi_yukle(&mut self, ikili: &Ikili) -> Result<(), CpuTrap> {
        self.yukle(ikili.kod_tabani, &ikili.kod)?;
        self.yukle(ikili.veri_tabani, &ikili.veri)?;
        // Sifirlama vektoru kuruluysa SK oradan gelir; degilse giris alani.
        self.sifirla(ikili.giris);
        Ok(())
    }
}

/// Kod bölgesi ofsetinden tam adres üretir.
#[inline]
pub const fn kod_adresi(ofset: u32) -> u32 {
    KOD_BITI | (ofset & ADRES_OFSET_MASKESI)
}

#[cfg(test)]
mod testler {
    use super::*;

    fn ornek() -> Ikili {
        Ikili {
            giris: KOD_BITI + 1,
            kod_tabani: KOD_BITI,
            kod: vec![0x0200_0000, 0x0400_0000],
            veri_tabani: 0x100,
            veri: vec![7, 8, 9],
        }
    }

    #[test]
    fn gidis_donus() {
        let ikili = ornek();
        let bayt = ikili.bayta_cevir();
        assert_eq!(bayt.len(), BASLIK_BAYT + 4 * 5);
        assert!(Ikili::imzali_mi(&bayt));
        assert_eq!(Ikili::bayttan_coz(&bayt).unwrap(), ikili);
    }

    #[test]
    fn kaynak_metni_ikili_sayilmaz() {
        assert!(!Ikili::imzali_mi(b"; yorum\n  DUR\n"));
        assert!(!Ikili::imzali_mi(b"CEK"));
    }

    #[test]
    fn bozuk_imza_reddedilir() {
        let mut bayt = ornek().bayta_cevir();
        bayt[0] = b'X';
        assert_eq!(Ikili::bayttan_coz(&bayt), Err(IkiliHatasi::Sihir));
    }

    #[test]
    fn kesik_dosya_reddedilir() {
        let bayt = ornek().bayta_cevir();
        let kisa = &bayt[..bayt.len() - 4];
        assert!(matches!(
            Ikili::bayttan_coz(kisa),
            Err(IkiliHatasi::Kesik { .. })
        ));
    }

    #[test]
    fn yanlis_surum_reddedilir() {
        let mut bayt = ornek().bayta_cevir();
        bayt[4] = 9;
        assert_eq!(Ikili::bayttan_coz(&bayt), Err(IkiliHatasi::Surum(9)));
    }

    #[test]
    fn kod_tabani_veri_bolgesinde_olamaz() {
        let mut ikili = ornek();
        ikili.kod_tabani = 0;
        ikili.giris = 0;
        let bayt = ikili.bayta_cevir();
        assert!(matches!(
            Ikili::bayttan_coz(&bayt),
            Err(IkiliHatasi::GecersizAdres { .. })
        ));
    }

    #[test]
    fn tasan_kelime_reddedilir() {
        let mut bayt = ornek().bayta_cevir();
        // İlk kod kelimesinin bit 31'ini set et.
        bayt[BASLIK_BAYT + 3] |= 0x80;
        assert!(matches!(
            Ikili::bayttan_coz(&bayt),
            Err(IkiliHatasi::GecersizKelime { indeks: 0, .. })
        ));
    }

    #[test]
    fn islemciye_yuklenir() {
        let ikili = ornek();
        let mut cpu = Cpu::yeni();
        cpu.ikiliyi_yukle(&ikili).unwrap();
        assert_eq!(cpu.sk, ikili.giris);
        assert_eq!(cpu.bellek_oku(KOD_BITI).unwrap(), 0x0200_0000);
        assert_eq!(cpu.bellek_oku(0x101).unwrap(), 8);
        assert!(cpu.calisiyor);
    }
}
