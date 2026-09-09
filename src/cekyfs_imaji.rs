//! CekyFS disk imajı üreteci.
//!
//! Eski üreteç (`disk_imaji.rs`) dosyaları peş peşe diziyor ve hepsini sektör
//! 0'daki dört kayıtlık düz dizine yazıyordu. Bu üreteç dinamik bir C-FAT örer,
//! dosyaları parçalanmış hâlde yerleştirebilir ve iç içe dizinleri destekler.
//!
//! Maske ROM'un sektör 0'ın ilk 16 sözcüğüne körü körüne bağımlılığı korunur:
//! önyükleme programı **ardışık** yerleştirilir ve eski kayıt biçimiyle
//! anlatılır. Aynı dosya kök dizinde normal bir kayıt olarak da görünür.

use std::collections::BTreeMap;
use std::fmt;

use crate::cevre::cekyfs::*;
use crate::cevre::{ad_paketle, dizin_bayrak_sozcugu, BAYRAK_OTOMATIK_BOOT, SEKTOR_BOYU};
use crate::cevre::{
    DIZIN_AD, DIZIN_AD_SOZCUK, DIZIN_BASLANGIC, DIZIN_BAYRAKLAR,
    DIZIN_GIRIS_OFSETI, DIZIN_SEKTOR_SAYISI, DIZIN_VERI_BASLANGIC, DIZIN_VERI_SEKTOR_SAYISI,
    DIZIN_VERI_TABANI,
};
use crate::ikili::Ikili;
use crate::{ADRES_OFSET_MASKESI, KELIME_MASKESI};

/// İmaj üretilirken bulunan hatalar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsHatasi {
    /// Ad boş, ASCII değil ya da 16 karakteri aşıyor.
    GecersizAd(String),
    /// Aynı dizinde iki kez aynı ad.
    YinelenenAd(String),
    /// Diskte yer kalmadı.
    DiskDolu { istenen: usize, kalan: usize },
    /// Önyükleme programının girişi kod tabanında değil.
    OnyuklemeGirisi { ad: String, ofset: u32 },
    /// Birden fazla önyükleme kaydı.
    CokFazlaOnyukleme,
    /// Program boş bir kod görüntüsüne sahip.
    BosProgram(String),
}

impl fmt::Display for FsHatasi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FsHatasi::GecersizAd(ad) => write!(
                f,
                "ad en fazla {AD_UZUNLUGU} ASCII karakter olmali ve bos olmamali: '{ad}'"
            ),
            FsHatasi::YinelenenAd(ad) => write!(f, "ayni dizinde yinelenen ad: '{ad}'"),
            FsHatasi::DiskDolu { istenen, kalan } => {
                write!(f, "disk dolu: {istenen} sektor istendi, {kalan} kaldi")
            }
            FsHatasi::OnyuklemeGirisi { ad, ofset } => write!(
                f,
                "onyukleme programi '{ad}' kod tabaninin +{ofset} ofsetinden basliyor; \
                 maske ROM'u ATLA 0 ile devreder, giris ofseti 0 olmali"
            ),
            FsHatasi::CokFazlaOnyukleme => write!(f, "yalnizca bir onyukleme kaydi olabilir"),
            FsHatasi::BosProgram(ad) => write!(f, "'{ad}' bos bir kod goruntusune sahip"),
        }
    }
}

impl std::error::Error for FsHatasi {}

/// İmaja konacak bir düğüm.
#[derive(Debug, Clone)]
pub enum Dugum {
    /// Ham sözcük içeriği olan dosya.
    Dosya { veri: Vec<u32> },
    /// Diskten yüklenebilir program (kod görüntüsü + isteğe bağlı veri).
    Program { ikili: Box<Ikili>, onyukleme: bool },
    /// Alt dizin.
    Dizin { icerik: BTreeMap<String, Dugum> },
}

impl Dugum {
    /// Bir `.bin`'i program düğümüne çevirir.
    pub fn program(ikili: Ikili) -> Self {
        Dugum::Program {
            ikili: Box::new(ikili),
            onyukleme: false,
        }
    }

    /// Önyüklenebilir program düğümü.
    pub fn onyukleme(ikili: Ikili) -> Self {
        Dugum::Program {
            ikili: Box::new(ikili),
            onyukleme: true,
        }
    }

    /// Boş bir dizin.
    pub fn dizin() -> Self {
        Dugum::Dizin {
            icerik: BTreeMap::new(),
        }
    }

    /// Dizine bir düğüm ekler (zincirlemeli).
    pub fn ekle(mut self, ad: &str, dugum: Dugum) -> Self {
        if let Dugum::Dizin { icerik } = &mut self {
            icerik.insert(ad.to_string(), dugum);
        }
        self
    }
}

/// Üretilmiş imaj.
#[derive(Debug, Clone)]
pub struct CekyFsImaji {
    pub sozcukler: Vec<u32>,
    /// Kök dizinin başlangıç sektörü.
    pub kok_sektor: u32,
    /// Önyükleme programının ardışık uzamı (LBA, sektör sayısı).
    pub onyukleme: Option<(String, u32, u32)>,
}

impl CekyFsImaji {
    pub fn sektor_sayisi(&self) -> usize {
        self.sozcukler.len() / SEKTOR_BOYU
    }

    pub fn bayta_cevir(&self) -> Vec<u8> {
        let mut cikti = Vec::with_capacity(self.sozcukler.len() * 4);
        for &d in &self.sozcukler {
            cikti.extend_from_slice(&(d & KELIME_MASKESI).to_le_bytes());
        }
        cikti
    }
}

/// Sektör tahsis eden basit ayırıcı.
struct Ayirici {
    fat: Vec<u32>,
    sonraki: u32,
    /// Parçalanmayı zorlamak için: sıfırdan büyükse her *n*. sektör atlanır.
    delik_araligi: u32,
    sayac: u32,
}

impl Ayirici {
    fn yeni(sektor_sayisi: usize, ilk_bos: u32, delik_araligi: u32) -> Self {
        let mut fat = vec![FAT_BOS; sektor_sayisi];
        // Süperblok ve C-FAT'ın kendisi hiçbir zincire ait değildir.
        for f in fat.iter_mut().take(ilk_bos as usize) {
            *f = FAT_AYRILMIS;
        }
        Self {
            fat,
            sonraki: ilk_bos,
            delik_araligi,
            sayac: 0,
        }
    }

    /// Sıradaki boş sektörü bulur.
    fn bos_bul(&mut self) -> Option<u32> {
        while (self.sonraki as usize) < self.fat.len() {
            let aday = self.sonraki;
            self.sonraki += 1;
            if self.fat[aday as usize] != FAT_BOS {
                continue;
            }
            // Parçalanma benzetimi: araya kasten delik bırak.
            if self.delik_araligi > 0 {
                self.sayac += 1;
                if self.sayac.is_multiple_of(self.delik_araligi + 1) {
                    self.fat[aday as usize] = FAT_AYRILMIS;
                    continue;
                }
            }
            return Some(aday);
        }
        None
    }

    /// `adet` sektörlük bir zincir tahsis eder; ilk sektörü döndürür.
    fn zincir_ayir(&mut self, adet: usize) -> Result<u32, FsHatasi> {
        let mut sektorler = Vec::with_capacity(adet);
        for _ in 0..adet {
            let s = self.bos_bul().ok_or(FsHatasi::DiskDolu {
                istenen: adet,
                kalan: 0,
            })?;
            sektorler.push(s);
        }
        for i in 0..sektorler.len() {
            self.fat[sektorler[i] as usize] = if i + 1 == sektorler.len() {
                FAT_SON
            } else {
                sektorler[i + 1]
            };
        }
        Ok(sektorler[0])
    }

    /// `adet` sektörü **ardışık** tahsis eder (maske ROM için).
    fn ardisik_ayir(&mut self, adet: usize) -> Result<u32, FsHatasi> {
        let mut bas = self.sonraki;
        'dis: loop {
            if (bas as usize) + adet > self.fat.len() {
                return Err(FsHatasi::DiskDolu {
                    istenen: adet,
                    kalan: self.fat.len().saturating_sub(bas as usize),
                });
            }
            for i in 0..adet {
                if self.fat[bas as usize + i] != FAT_BOS {
                    bas += 1;
                    continue 'dis;
                }
            }
            break;
        }
        for i in 0..adet {
            self.fat[bas as usize + i] = if i + 1 == adet {
                FAT_SON
            } else {
                bas + i as u32 + 1
            };
        }
        if bas + adet as u32 > self.sonraki {
            self.sonraki = bas + adet as u32;
        }
        Ok(bas)
    }
}

fn adi_dogrula(ad: &str) -> Result<(), FsHatasi> {
    if ad.is_empty() || ad.len() > AD_UZUNLUGU || !ad.is_ascii() || ad.contains('/') {
        return Err(FsHatasi::GecersizAd(ad.to_string()));
    }
    Ok(())
}

/// Yerleştirilen bir düğümün kök dizine yazılacak kaydı.
struct Yerlesim {
    kayit: Kayit,
    /// Program düğümlerinde ROM için gereken bilgiler.
    onyukleme: Option<OnyuklemeBilgisi>,
}

struct OnyuklemeBilgisi {
    ad: String,
    kod_lba: u32,
    kod_sektor: u32,
    giris_ofseti: u32,
    yukleme_ofseti: u32,
    veri_tabani: u32,
    veri_lba: u32,
    veri_sektor: u32,
}

/// Verilen ağaçtan bir CekyFS imajı üretir.
///
/// `sektor_sayisi` diskin toplam kapasitesi, `delik_araligi` ise parçalanma
/// benzetimidir: sıfırdan büyükse ayırıcı her *n*. sektörü atlar ve dosyalar
/// zorunlu olarak parçalanır — zincir takibini sınamanın en doğrudan yolu.
pub fn imaj_uret(
    kok: &Dugum,
    sektor_sayisi: usize,
    delik_araligi: u32,
) -> Result<CekyFsImaji, FsHatasi> {
    // C-FAT her sektör için bir sözcük tutar.
    let fat_sektor_adedi = sektor_adedi(sektor_sayisi);
    let fat_baslangic = 1u32;
    let ilk_bos = fat_baslangic + fat_sektor_adedi as u32;

    let mut ayirici = Ayirici::yeni(sektor_sayisi, ilk_bos, delik_araligi);
    let mut govde: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut onyukleme: Option<OnyuklemeBilgisi> = None;

    let kok_sektor = dizini_yerlestir(
        kok,
        &mut ayirici,
        &mut govde,
        &mut onyukleme,
    )?;

    // --- İmajı ör -----------------------------------------------------------
    let mut sozcukler = vec![0u32; sektor_sayisi * SEKTOR_BOYU];

    // C-FAT
    let fat_taban = fat_baslangic as usize * SEKTOR_BOYU;
    sozcukler[fat_taban..fat_taban + sektor_sayisi].copy_from_slice(&ayirici.fat);

    // Veri sektörleri
    for (lba, veri) in &govde {
        let bas = *lba as usize * SEKTOR_BOYU;
        sozcukler[bas..bas + veri.len()].copy_from_slice(veri);
    }

    // Süperblok başlığı
    sozcukler[SB_SIHIRBAZ] = CEKYFS_SIHIRBAZ_DEGERI;
    sozcukler[SB_SEKTOR_SAYISI] = sektor_sayisi as u32;
    sozcukler[SB_FAT_BASLANGIC] = fat_baslangic;
    sozcukler[SB_FAT_SEKTOR_ADEDI] = fat_sektor_adedi as u32;
    sozcukler[SB_KOK_DIZIN] = kok_sektor;

    // Eski önyükleme kaydı (ROM buna bakar)
    let onyukleme_ozeti = onyukleme.as_ref().map(|b| {
        sozcukler[DIZIN_AD..DIZIN_AD + DIZIN_AD_SOZCUK].copy_from_slice(&ad_paketle(&b.ad));
        sozcukler[DIZIN_BASLANGIC] = b.kod_lba;
        sozcukler[DIZIN_SEKTOR_SAYISI] = b.kod_sektor;
        sozcukler[DIZIN_GIRIS_OFSETI] = b.giris_ofseti;
        sozcukler[DIZIN_BAYRAKLAR] =
            dizin_bayrak_sozcugu(BAYRAK_OTOMATIK_BOOT, b.yukleme_ofseti);
        sozcukler[DIZIN_VERI_TABANI] = b.veri_tabani;
        sozcukler[DIZIN_VERI_BASLANGIC] = b.veri_lba;
        sozcukler[DIZIN_VERI_SEKTOR_SAYISI] = b.veri_sektor;
        (b.ad.clone(), b.kod_lba, b.kod_sektor)
    });

    Ok(CekyFsImaji {
        sozcukler,
        kok_sektor,
        onyukleme: onyukleme_ozeti,
    })
}

/// Bir dizini (ve altındaki her şeyi) yerleştirir; dizinin ilk sektörünü döner.
fn dizini_yerlestir(
    dugum: &Dugum,
    ayirici: &mut Ayirici,
    govde: &mut BTreeMap<u32, Vec<u32>>,
    onyukleme: &mut Option<OnyuklemeBilgisi>,
) -> Result<u32, FsHatasi> {
    let Dugum::Dizin { icerik } = dugum else {
        unreachable!("dizini_yerlestir yalnizca dizinle cagrilir");
    };

    // Önce çocukları yerleştir: kayıtlar onların sektörlerine ihtiyaç duyar.
    let mut kayitlar = Vec::new();
    for (ad, cocuk) in icerik {
        adi_dogrula(ad)?;
        let yerlesim = dugumu_yerlestir(ad, cocuk, ayirici, govde, onyukleme)?;
        if let Some(b) = yerlesim.onyukleme {
            if onyukleme.is_some() {
                return Err(FsHatasi::CokFazlaOnyukleme);
            }
            *onyukleme = Some(b);
        }
        kayitlar.push(yerlesim.kayit);
    }

    // Kayıtları sektörlere böl.
    let mut sozcukler = Vec::new();
    for k in &kayitlar {
        sozcukler.extend_from_slice(&k.sozcuklere());
    }
    // Boş dizin bile bir sektör tutar: zincirin bir başı olmalı.
    let sektor = sektor_adedi(sozcukler.len()).max(1);
    sozcukler.resize(sektor * SEKTOR_BOYU, 0);

    let ilk = ayirici.zincir_ayir(sektor)?;
    yerlestir(ayirici, govde, ilk, &sozcukler);
    Ok(ilk)
}

fn dugumu_yerlestir(
    ad: &str,
    dugum: &Dugum,
    ayirici: &mut Ayirici,
    govde: &mut BTreeMap<u32, Vec<u32>>,
    onyukleme: &mut Option<OnyuklemeBilgisi>,
) -> Result<Yerlesim, FsHatasi> {
    match dugum {
        Dugum::Dizin { .. } => {
            let ilk = dizini_yerlestir(dugum, ayirici, govde, onyukleme)?;
            let zincir_uzunlugu = ayirici_zincir_uzunlugu(ayirici, ilk);
            Ok(Yerlesim {
                kayit: Kayit {
                    ad: ad.to_string(),
                    ilk_sektor: ilk,
                    boyut: (zincir_uzunlugu * SEKTOR_BOYU) as u32,
                    bayraklar: K_BAYRAK_DIZIN,
                    yukleme_ofseti: 0,
                    giris_ofseti: 0,
                },
                onyukleme: None,
            })
        }

        Dugum::Dosya { veri } => {
            let sektor = sektor_adedi(veri.len()).max(1);
            let ilk = ayirici.zincir_ayir(sektor)?;
            let mut dolgulu = veri.clone();
            dolgulu.resize(sektor * SEKTOR_BOYU, 0);
            yerlestir(ayirici, govde, ilk, &dolgulu);
            Ok(Yerlesim {
                kayit: Kayit {
                    ad: ad.to_string(),
                    ilk_sektor: ilk,
                    boyut: veri.len() as u32,
                    bayraklar: 0,
                    yukleme_ofseti: 0,
                    giris_ofseti: 0,
                },
                onyukleme: None,
            })
        }

        Dugum::Program { ikili, onyukleme: boot } => {
            if ikili.kod.is_empty() {
                return Err(FsHatasi::BosProgram(ad.to_string()));
            }
            let giris_ofseti = ikili.giris.wrapping_sub(ikili.kod_tabani) & KELIME_MASKESI;
            if *boot && giris_ofseti != 0 {
                return Err(FsHatasi::OnyuklemeGirisi {
                    ad: ad.to_string(),
                    ofset: giris_ofseti,
                });
            }

            let kod_sektor = sektor_adedi(ikili.kod.len());
            // Onyukleme programi ARDISIK olmali: maske ROM basit bir dongu ile
            // okur, C-FAT'i takip edemez.
            let kod_lba = if *boot {
                ayirici.ardisik_ayir(kod_sektor)?
            } else {
                ayirici.zincir_ayir(kod_sektor)?
            };
            let mut kod = ikili.kod.clone();
            kod.resize(kod_sektor * SEKTOR_BOYU, 0);
            yerlestir(ayirici, govde, kod_lba, &kod);

            // Onyukleme kaydinin verisi de tasinir; digerlerinde veri
            // cagiran imajdan devralinir (bkz. karar 132).
            let (veri_lba, veri_sektor) = if *boot && !ikili.veri.is_empty() {
                let n = sektor_adedi(ikili.veri.len());
                let lba = ayirici.ardisik_ayir(n)?;
                let mut veri = ikili.veri.clone();
                veri.resize(n * SEKTOR_BOYU, 0);
                yerlestir(ayirici, govde, lba, &veri);
                (lba, n as u32)
            } else {
                (0, 0)
            };

            Ok(Yerlesim {
                kayit: Kayit {
                    ad: ad.to_string(),
                    ilk_sektor: kod_lba,
                    boyut: ikili.kod.len() as u32,
                    bayraklar: 0,
                    yukleme_ofseti: ikili.kod_tabani & ADRES_OFSET_MASKESI,
                    giris_ofseti,
                },
                onyukleme: boot.then(|| OnyuklemeBilgisi {
                    ad: ad.to_string(),
                    kod_lba,
                    kod_sektor: kod_sektor as u32,
                    giris_ofseti,
                    yukleme_ofseti: ikili.kod_tabani & ADRES_OFSET_MASKESI,
                    veri_tabani: if veri_sektor > 0 { ikili.veri_tabani } else { 0 },
                    veri_lba,
                    veri_sektor,
                }),
            })
        }
    }
}

/// Zinciri takip ederek sözcükleri sektörlere dağıtır.
fn yerlestir(
    ayirici: &Ayirici,
    govde: &mut BTreeMap<u32, Vec<u32>>,
    ilk: u32,
    sozcukler: &[u32],
) {
    let mut lba = ilk;
    for parca in sozcukler.chunks(SEKTOR_BOYU) {
        govde.insert(lba, parca.to_vec());
        let sonraki = ayirici.fat[lba as usize];
        if sonraki == FAT_SON {
            break;
        }
        lba = sonraki;
    }
}

fn ayirici_zincir_uzunlugu(ayirici: &Ayirici, ilk: u32) -> usize {
    let mut n = 0;
    let mut lba = ilk;
    loop {
        n += 1;
        let sonraki = ayirici.fat[lba as usize];
        if sonraki == FAT_SON {
            return n;
        }
        lba = sonraki;
    }
}

#[cfg(test)]
#[path = "cekyfs_imaji_testleri.rs"]
mod testler;
