//! CekyFS — 31-bit sözcük tabanlı, zincirli tahsisli dosya sistemi.
//!
//! Düz ve ardışık disk modelinin yerini alır: dosyalar artık parçalanabilir ve
//! dizinler iç içe geçebilir. Bayt kavramı yoktur — her şey **sözcük**tür,
//! sektör 64 sözcüktür ve tahsis tablosu doğrudan sektör numaraları (LBA)
//! taşıyan bir sözcük dizisidir.
//!
//! # Hibrit sektör 0
//!
//! Maske ROM'u sektör 0'ın ilk 16 sözcüğüne **körü körüne** bağımlıdır
//! (`onyukleyici.rs` içindeki `@data[0x1004..0x100A]` okumaları). ROM
//! donanımdır ve yazılamaz, dolayısıyla o alan olduğu gibi korunur; CekyFS
//! başlığı `+16`'dan başlar:
//!
//! ```text
//! +0..+15  eski önyükleme kaydı  (ROM buraya bakar -- DOKUNULMAZ)
//! +16      CEKYFS_SIHIRBAZ
//! +17      DISK_SEKTOR_SAYISI
//! +18      FAT_BASLANGIC
//! +19      FAT_SEKTOR_ADEDI
//! +20      KOK_DIZIN_SEKTOR
//! +21..+63 rezerve
//! ```
//!
//! Önyükleme programı **hem** eski kayıtta (ardışık uzam olarak, ROM basit bir
//! döngüyle okuyabilsin diye) **hem de** kök dizinde normal bir dosya olarak
//! görünür. Ardışık yerleşim zincirle çelişmez: böyle bir dosyanın C-FAT
//! zinciri de ardışıktır.

use crate::cevre::SEKTOR_BOYU;

/// Süperblok imzası: `0x1C31F5` — "CEKY 31 FS".
pub const CEKYFS_SIHIRBAZ_DEGERI: u32 = 0x001C_31F5;

/// Süperblok alanlarının sektör 0 içindeki ofsetleri.
pub const SB_SIHIRBAZ: usize = 16;
pub const SB_SEKTOR_SAYISI: usize = 17;
pub const SB_FAT_BASLANGIC: usize = 18;
pub const SB_FAT_SEKTOR_ADEDI: usize = 19;
pub const SB_KOK_DIZIN: usize = 20;

/// C-FAT: sektör boş.
pub const FAT_BOS: u32 = 0x0000_0000;
/// C-FAT: zincirin sonu.
pub const FAT_SON: u32 = 0x7FFF_FFFF;
/// Sektör 0 (süperblok) hiçbir zincire ait olmaz; `FAT[0]` bunu işaretler.
pub const FAT_AYRILMIS: u32 = 0x7FFF_FFFE;

/// Dizin kaydı 8 sözcüktür; bir sektöre tam 8 kayıt sığar.
pub const KAYIT_BOYU: usize = 8;
/// Bir sektördeki dizin kaydı sayısı.
pub const KAYIT_SAYISI: usize = SEKTOR_BOYU / KAYIT_BOYU;

/// Kayıt alanları.
pub const K_AD: usize = 0;
pub const K_AD_SOZCUK: usize = 4;
pub const K_ILK_SEKTOR: usize = 4;
pub const K_BOYUT: usize = 5;
/// `+6` — bayraklar (alt 8 bit) ve yükleme ofseti (bit 8 ve üstü).
///
/// Eski kaydın `+7`'siyle aynı bölüşüm (bkz. karar 131): programın kod
/// bölgesindeki yükleme adresi bir yere yazılmak zorunda ve kayıtta boş
/// sözcük yok.
pub const K_BAYRAKLAR: usize = 6;
/// `+7` — giriş noktasının yükleme tabanına göre ofseti.
///
/// Şartname burayı "damga/sağlama toplamı" için ayırıyordu; yükleyici bu
/// alan olmadan çalışamaz, damga ise henüz kimsenin ihtiyacı değil.
pub const K_GIRIS_OFSETI: usize = 7;
/// `+6` içindeki bayrak alanının maskesi.
pub const K_BAYRAK_MASKESI: u32 = 0xFF;
/// `+6` içindeki yükleme ofsetinin kaydırma miktarı.
pub const K_YUKLEME_KAYDIRMA: u32 = 8;

/// Kayıt bayrağı: bu bir dizindir.
pub const K_BAYRAK_DIZIN: u32 = 0x01;
/// Kayıt bayrağı: salt okunur.
pub const K_BAYRAK_SALT_OKUNUR: u32 = 0x02;
/// Kayıt bayrağı: gizli.
pub const K_BAYRAK_GIZLI: u32 = 0x04;

/// Ad alanına sığan glif sayısı.
pub const AD_UZUNLUGU: usize = K_AD_SOZCUK * 4;

/// Dizin kaydı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kayit {
    pub ad: String,
    /// İçeriğin başladığı sektör; boş dosyada 0.
    pub ilk_sektor: u32,
    /// Sözcük cinsinden tam boyut (son sektördeki dolgu sayılmaz).
    pub boyut: u32,
    pub bayraklar: u32,
    /// Programın yükleneceği kod bölgesi ofseti (dosya/dizinde 0).
    pub yukleme_ofseti: u32,
    /// Giriş noktasının yükleme tabanına göre ofseti.
    pub giris_ofseti: u32,
}

impl Kayit {
    pub fn dizin_mi(&self) -> bool {
        self.bayraklar & K_BAYRAK_DIZIN != 0
    }

    /// Kaydı 8 sözcüğe paketler.
    pub fn sozcuklere(&self) -> [u32; KAYIT_BOYU] {
        let mut k = [0u32; KAYIT_BOYU];
        k[K_AD..K_AD + K_AD_SOZCUK].copy_from_slice(&crate::cevre::ad_paketle(&self.ad));
        k[K_ILK_SEKTOR] = self.ilk_sektor;
        k[K_BOYUT] = self.boyut;
        k[K_BAYRAKLAR] =
            (self.bayraklar & K_BAYRAK_MASKESI) | (self.yukleme_ofseti << K_YUKLEME_KAYDIRMA);
        k[K_GIRIS_OFSETI] = self.giris_ofseti;
        k
    }

    /// 8 sözcüğü kayda çözer; adı boş olan yuva **kullanılmamıştır**.
    pub fn sozcuklerden(s: &[u32]) -> Option<Self> {
        if s.len() < KAYIT_BOYU {
            return None;
        }
        let ad = crate::cevre::ad_coz(&s[K_AD..K_AD + K_AD_SOZCUK]);
        if ad.is_empty() {
            return None;
        }
        Some(Self {
            ad,
            ilk_sektor: s[K_ILK_SEKTOR],
            boyut: s[K_BOYUT],
            bayraklar: s[K_BAYRAKLAR] & K_BAYRAK_MASKESI,
            yukleme_ofseti: s[K_BAYRAKLAR] >> K_YUKLEME_KAYDIRMA,
            giris_ofseti: s[K_GIRIS_OFSETI],
        })
    }
}

/// Bir dosyanın kaplayacağı sektör sayısı.
pub fn sektor_adedi(sozcuk: usize) -> usize {
    sozcuk.div_ceil(SEKTOR_BOYU)
}

/// Sözcük dizisi biçimindeki bir CekyFS imajı üzerinde gezinme yardımcıları.
///
/// Ana bilgisayar tarafındaki araçlar (imaj üreteci, testler) için; çekirdek
/// tarafındaki sürücü `kutuphane/cekyfs.flow` içindedir.
pub struct Imaj<'a> {
    pub sozcukler: &'a [u32],
}

impl<'a> Imaj<'a> {
    pub fn yeni(sozcukler: &'a [u32]) -> Self {
        Self { sozcukler }
    }

    pub fn sektor(&self, lba: u32) -> Option<&'a [u32]> {
        let bas = lba as usize * SEKTOR_BOYU;
        self.sozcukler.get(bas..bas + SEKTOR_BOYU)
    }

    fn superblok(&self) -> Option<&'a [u32]> {
        self.sektor(0)
    }

    pub fn gecerli_mi(&self) -> bool {
        self.superblok()
            .is_some_and(|s| s[SB_SIHIRBAZ] == CEKYFS_SIHIRBAZ_DEGERI)
    }

    pub fn fat_baslangic(&self) -> u32 {
        self.superblok().map_or(0, |s| s[SB_FAT_BASLANGIC])
    }

    pub fn kok_dizin(&self) -> u32 {
        self.superblok().map_or(0, |s| s[SB_KOK_DIZIN])
    }

    /// C-FAT'ın `lba` girdisi.
    pub fn fat(&self, lba: u32) -> Option<u32> {
        let taban = self.fat_baslangic() as usize * SEKTOR_BOYU;
        self.sozcukler.get(taban + lba as usize).copied()
    }

    /// Bir zincirin sektör listesi; döngü varsa `None`.
    pub fn zincir(&self, ilk: u32) -> Option<Vec<u32>> {
        let mut sektorler = Vec::new();
        let mut simdiki = ilk;
        while simdiki != FAT_SON {
            if sektorler.len() > self.sozcukler.len() / SEKTOR_BOYU {
                return None; // döngü
            }
            sektorler.push(simdiki);
            simdiki = self.fat(simdiki)?;
        }
        Some(sektorler)
    }

    /// Zinciri takip ederek dosyanın sözcüklerini toplar.
    pub fn oku(&self, ilk: u32, boyut: u32) -> Option<Vec<u32>> {
        let mut veri = Vec::with_capacity(boyut as usize);
        for lba in self.zincir(ilk)? {
            veri.extend_from_slice(self.sektor(lba)?);
        }
        veri.truncate(boyut as usize);
        Some(veri)
    }

    /// Bir dizindeki kayıtlar.
    pub fn dizin(&self, ilk_sektor: u32, boyut: u32) -> Option<Vec<Kayit>> {
        let sozcukler = self.oku(ilk_sektor, boyut)?;
        Some(
            sozcukler
                .chunks(KAYIT_BOYU)
                .filter_map(Kayit::sozcuklerden)
                .collect(),
        )
    }

    /// Kök dizindeki kayıtlar.
    pub fn kok(&self) -> Option<Vec<Kayit>> {
        let kok = self.kok_dizin();
        let zincir = self.zincir(kok)?;
        self.dizin(kok, (zincir.len() * SEKTOR_BOYU) as u32)
    }

    /// `/` ile ayrılmış yolu çözer.
    pub fn yol_bul(&self, yol: &str) -> Option<Kayit> {
        let mut simdiki: Option<Kayit> = None;
        for parca in yol.split('/').filter(|p| !p.is_empty()) {
            let kayitlar = match &simdiki {
                None => self.kok()?,
                Some(k) if k.dizin_mi() => self.dizin(k.ilk_sektor, k.boyut)?,
                Some(_) => return None, // dosyanın içine inilemez
            };
            simdiki = Some(kayitlar.into_iter().find(|k| k.ad == parca)?);
        }
        simdiki
    }
}

#[cfg(test)]
#[path = "cekyfs_testleri.rs"]
mod testler;
