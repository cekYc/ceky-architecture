//! **ESKİ BİÇİM** — düz, ardışık disk imajı.
//!
//! Yerini [`crate::cekyfs_imaji`] aldı: `disk-olustur`, `masa.flow` ve
//! `sh.flow` artık CekyFS kullanıyor (dinamik C-FAT, parçalanabilir dosyalar,
//! iç içe dizinler). Bu modül yalnızca `ornekler/yukleyici_os.ceky` için
//! duruyor — sektör 0'daki düz dizini montaj diliyle okuyan pedagojik
//! yükleyici. CekyFS'in hibrit sektör 0'ı o kaydı zaten koruduğu için ikisi
//! aynı diskte yan yana yaşayabilir.
//!
//! Derlenmiş programlardan önyüklenebilir disk imajı üretir.
//!
//! İmaj ham sektör dizisidir: sektör 0 kök dizin tablosu, ardından programların
//! kod görüntüleri gelir. Her dizin girdisi 8 sözcüktür ve sektör 0 en fazla
//! [`DIZIN_GIRDI_SAYISI`] program taşır.
//!
//! ```text
//! sektor 0 : [girdi 0][girdi 1][girdi 2][girdi 3]   (16 sozcukluk kayitlar)
//! sektor 1+: program kod sozcukleri, ardindan (varsa) veri sozcukleri
//!            (her bolum sektor sinirina kadar sifirla doldurulur)
//! ```
//!
//! Veri görüntüsü yalnızca gerektiğinde yazılır: kabuğun altında koşan bir
//! program arena ve çerçeve işaretçilerini kendisini çalıştıran imajdan
//! devralır, dolayısıyla `--veriyi-atla` onun verisini imaja almaz. Önyükleme
//! kaydının devralacağı kimse yoktur; onun verisi her hâlükârda taşınır.
//!
//! Girdideki `+7` alanı iki şeyi birden taşır: alt 8 bit önyükleme
//! bayraklarıdır (bit 0 `OTOMATIK_BOOT`, bit 1 `SISTEM_KORUMALI`), üstü ise
//! programın yükleneceği kod bölgesi ofsetidir. Kayıt 8 sözcüktür ve boş
//! sözcüğü yoktur; maske ROM'u önyükleme bitini `@data[0x1007] & 0x01` diye
//! sınadığı için bayraklar alt bitlere kondu.

use std::fmt;

use crate::cevre::{
    ad_coz, ad_paketle, dizin_bayrak_sozcugu, BAYRAK_OTOMATIK_BOOT, DIZIN_AD, DIZIN_AD_SOZCUK,
    DIZIN_AD_UZUNLUGU, DIZIN_BASLANGIC, DIZIN_BAYRAKLAR, DIZIN_BAYRAK_MASKESI, DIZIN_GIRDI_BOYU,
    DIZIN_GIRDI_SAYISI, DIZIN_GIRIS_OFSETI, DIZIN_SEKTOR_SAYISI, DIZIN_VERI_BASLANGIC,
    DIZIN_VERI_SEKTOR_SAYISI, DIZIN_VERI_TABANI, DIZIN_YUKLEME_KAYDIRMA, SEKTOR_BOYU,
};
use crate::ikili::Ikili;
use crate::{ADRES_OFSET_MASKESI, KELIME_MASKESI};

/// İmaj üretilirken bulunan hatalar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImajHatasi {
    /// Sektör 0'daki dizin tablosu dolu.
    CokFazlaProgram { istenen: usize, sinir: usize },
    /// Program adı dizin girdisine sığmıyor ya da ASCII değil.
    GecersizAd(String),
    /// Program bir veri bölümü içeriyor; bu basit imaj biçimi yalnızca kod taşır.
    VeriBolumu { ad: String, sozcuk: usize },
    /// Programın kod görüntüsü boş.
    BosProgram(String),
    /// Önyükleme programının giriş noktası kod tabanında değil.
    OnyuklemeGirisi { ad: String, ofset: u32 },
}

impl fmt::Display for ImajHatasi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImajHatasi::CokFazlaProgram { istenen, sinir } => write!(
                f,
                "kok dizin en fazla {sinir} program alir, {istenen} verildi"
            ),
            ImajHatasi::GecersizAd(ad) => write!(
                f,
                "program adi en fazla {DIZIN_AD_UZUNLUGU} ASCII karakter olmali: '{ad}'"
            ),
            ImajHatasi::VeriBolumu { ad, sozcuk } => write!(
                f,
                "'{ad}' {sozcuk} sozcukluk veri bolumu tasiyor; disk imaji yalnizca kod tasir"
            ),
            ImajHatasi::BosProgram(ad) => write!(f, "'{ad}' bos bir kod goruntusune sahip"),
            ImajHatasi::OnyuklemeGirisi { ad, ofset } => write!(
                f,
                "onyukleme programi '{ad}' kod tabaninin +{ofset} ofsetinden basliyor; \
                 maske ROM'u ATLA 0 ile devreder, giris ofseti 0 olmali"
            ),
        }
    }
}

impl std::error::Error for ImajHatasi {}

/// Kök dizindeki tek bir program kaydı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DizinGirdisi {
    /// Program adı (en fazla 16 ASCII karakter).
    pub ad: String,
    /// Programın başladığı sektör (LBA).
    pub baslangic: u32,
    /// Programın kapladığı sektör sayısı.
    pub sektor_sayisi: u32,
    /// Giriş noktasının yükleme tabanına göre ofseti.
    pub giris_ofseti: u32,
    /// Programın yükleneceği kod bölgesi ofseti.
    pub yukleme_ofseti: u32,
    /// Önyükleme ve sistem bayrakları (`+7`'nin alt 8 biti).
    pub bayraklar: u32,
    /// Veri görüntüsünün yükleneceği `@data` adresi (veri yoksa 0).
    pub veri_tabani: u32,
    /// Veri görüntüsünün başladığı sektör (veri yoksa 0).
    pub veri_baslangic: u32,
    /// Veri görüntüsünün sektör sayısı; 0 ise veri taşınmıyordur.
    pub veri_sektor_sayisi: u32,
}

impl DizinGirdisi {
    /// Girdiyi 8 sözcüklük dizin biçimine çevirir.
    pub fn sozcuklere(&self) -> [u32; DIZIN_GIRDI_BOYU] {
        let mut girdi = [0u32; DIZIN_GIRDI_BOYU];
        girdi[DIZIN_AD..DIZIN_AD + DIZIN_AD_SOZCUK].copy_from_slice(&ad_paketle(&self.ad));
        girdi[DIZIN_BASLANGIC] = self.baslangic & KELIME_MASKESI;
        girdi[DIZIN_SEKTOR_SAYISI] = self.sektor_sayisi & KELIME_MASKESI;
        girdi[DIZIN_GIRIS_OFSETI] = self.giris_ofseti & KELIME_MASKESI;
        girdi[DIZIN_BAYRAKLAR] = dizin_bayrak_sozcugu(self.bayraklar, self.yukleme_ofseti);
        girdi[DIZIN_VERI_TABANI] = self.veri_tabani & KELIME_MASKESI;
        girdi[DIZIN_VERI_BASLANGIC] = self.veri_baslangic & KELIME_MASKESI;
        girdi[DIZIN_VERI_SEKTOR_SAYISI] = self.veri_sektor_sayisi & KELIME_MASKESI;
        girdi
    }

    /// 8 sözcüklük girdiyi çözer; sektör sayısı 0 ise girdi boştur.
    pub fn sozcuklerden(girdi: &[u32]) -> Option<Self> {
        if girdi.len() < DIZIN_GIRDI_BOYU || girdi[DIZIN_SEKTOR_SAYISI] == 0 {
            return None;
        }
        Some(Self {
            ad: ad_coz(&girdi[DIZIN_AD..DIZIN_AD + DIZIN_AD_SOZCUK]),
            baslangic: girdi[DIZIN_BASLANGIC],
            sektor_sayisi: girdi[DIZIN_SEKTOR_SAYISI],
            giris_ofseti: girdi[DIZIN_GIRIS_OFSETI],
            yukleme_ofseti: girdi[DIZIN_BAYRAKLAR] >> DIZIN_YUKLEME_KAYDIRMA,
            bayraklar: girdi[DIZIN_BAYRAKLAR] & DIZIN_BAYRAK_MASKESI,
            veri_tabani: girdi[DIZIN_VERI_TABANI],
            veri_baslangic: girdi[DIZIN_VERI_BASLANGIC],
            veri_sektor_sayisi: girdi[DIZIN_VERI_SEKTOR_SAYISI],
        })
    }
}

/// Yazılmaya hazır disk imajı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskImaji {
    /// İmajın tüm sözcükleri (sektör 0 dizin tablosudur).
    pub sozcukler: Vec<u32>,
    /// Kök dizine yazılan kayıtlar.
    pub girdiler: Vec<DizinGirdisi>,
}

impl DiskImaji {
    /// İmajın sektör sayısı.
    pub fn sektor_sayisi(&self) -> usize {
        self.sozcukler.len() / SEKTOR_BOYU
    }

    /// Dosyaya yazılabilir baytlar (küçük sonlu `u32` dizisi).
    pub fn bayta_cevir(&self) -> Vec<u8> {
        let mut cikti = Vec::with_capacity(self.sozcukler.len() * 4);
        for &deger in &self.sozcukler {
            cikti.extend_from_slice(&(deger & KELIME_MASKESI).to_le_bytes());
        }
        cikti
    }
}

/// Derlenmiş programlardan önyüklenebilir imaj üretir.
///
/// Her program kendi `kod_tabani` ofseti için derlenmiş olmalıdır: dallanma
/// hedefleri mutlak kod ofseti taşıdığı için görüntü başka bir adrese
/// yüklenemez. Bu ofset dizin girdisinin `+7` alanına yazılır.
pub fn imaj_olustur(programlar: &[(String, Ikili)]) -> Result<DiskImaji, ImajHatasi> {
    imaj_olustur_secenekli(programlar, false)
}

/// `veriyi_atla` açıkken veri bölümü taşıyan programlar reddedilmez; yalnızca
/// kod görüntüsü imaja girer.
///
/// `.flow` programlarının kod üreteci her zaman bir arena işaretçisi sözcüğü
/// yayar. Diskten yüklenen bir program kabuğun altında çalıştığı için bu
/// sözcüğü yeniden yüklemek kabuğun arenasını sıfırlardı; doğru davranış onu
/// kabuktan devralmaktır. Veri bölümü bundan fazlasını taşıyorsa program
/// diskten çalışmaz, bu yüzden atlama sessiz değil açık bir seçimdir.
pub fn imaj_olustur_secenekli(
    programlar: &[(String, Ikili)],
    veriyi_atla: bool,
) -> Result<DiskImaji, ImajHatasi> {
    imaj_olustur_bayrakli(programlar, veriyi_atla, &[])
}

/// Kayıt başına bayrak vererek imaj üretir.
///
/// `bayraklar[i]`, `programlar[i]`'nin `+7` alanının alt 8 bitine yazılır;
/// dizi kısaysa kalan kayıtlar bayraksızdır. `BAYRAK_OTOMATIK_BOOT` taşıyan
/// bir kaydın giriş noktası kod tabanında olmalıdır: maske ROM'u `ATLA 0` ile
/// devreder ve kendini yamalayamaz.
pub fn imaj_olustur_bayrakli(
    programlar: &[(String, Ikili)],
    veriyi_atla: bool,
    bayraklar: &[u32],
) -> Result<DiskImaji, ImajHatasi> {
    if programlar.len() > DIZIN_GIRDI_SAYISI {
        return Err(ImajHatasi::CokFazlaProgram {
            istenen: programlar.len(),
            sinir: DIZIN_GIRDI_SAYISI,
        });
    }

    let mut dizin = vec![0u32; SEKTOR_BOYU];
    let mut govde: Vec<u32> = Vec::new();
    let mut girdiler = Vec::new();
    let mut sonraki_sektor = 1u32;

    for (ad, ikili) in programlar {
        if ad.is_empty() || ad.len() > DIZIN_AD_UZUNLUGU || !ad.is_ascii() {
            return Err(ImajHatasi::GecersizAd(ad.clone()));
        }
        if ikili.kod.is_empty() {
            return Err(ImajHatasi::BosProgram(ad.clone()));
        }
        let girdi_bayraklari = bayraklar.get(girdiler.len()).copied().unwrap_or(0);
        // Veri gorüntüsü yalnizca onyukleme kaydi icin tasinir. Kabugun
        // altinda kosan bir programin verisi yuklenseydi ana bilgisayarin
        // arena ve cerceve isaretcilerini ezerdi; onyukleme kaydinin ise
        // devralacagi kimse yoktur.
        let onyukleme = girdi_bayraklari & BAYRAK_OTOMATIK_BOOT != 0;
        let veriyi_tasi = !ikili.veri.is_empty() && onyukleme;
        if !ikili.veri.is_empty() && !onyukleme && !veriyi_atla {
            return Err(ImajHatasi::VeriBolumu {
                ad: ad.clone(),
                sozcuk: ikili.veri.len(),
            });
        }

        let sektor_sayisi = ikili.kod.len().div_ceil(SEKTOR_BOYU);
        let giris_ofseti = ikili.giris.wrapping_sub(ikili.kod_tabani) & KELIME_MASKESI;
        if girdi_bayraklari & BAYRAK_OTOMATIK_BOOT != 0 && giris_ofseti != 0 {
            return Err(ImajHatasi::OnyuklemeGirisi {
                ad: ad.clone(),
                ofset: giris_ofseti,
            });
        }
        let veri_sektor_sayisi = if veriyi_tasi {
            ikili.veri.len().div_ceil(SEKTOR_BOYU)
        } else {
            0
        };
        let girdi = DizinGirdisi {
            ad: ad.clone(),
            baslangic: sonraki_sektor,
            sektor_sayisi: sektor_sayisi as u32,
            giris_ofseti,
            yukleme_ofseti: ikili.kod_tabani & ADRES_OFSET_MASKESI,
            bayraklar: girdi_bayraklari & DIZIN_BAYRAK_MASKESI,
            veri_tabani: if veriyi_tasi { ikili.veri_tabani } else { 0 },
            veri_baslangic: if veriyi_tasi {
                sonraki_sektor + sektor_sayisi as u32
            } else {
                0
            },
            veri_sektor_sayisi: veri_sektor_sayisi as u32,
        };

        let bas = girdiler.len() * DIZIN_GIRDI_BOYU;
        dizin[bas..bas + DIZIN_GIRDI_BOYU].copy_from_slice(&girdi.sozcuklere());

        govde.extend(ikili.kod.iter().map(|&k| k & KELIME_MASKESI));
        govde.resize(govde.len().next_multiple_of(SEKTOR_BOYU), 0);
        if veriyi_tasi {
            govde.extend(ikili.veri.iter().map(|&k| k & KELIME_MASKESI));
            govde.resize(govde.len().next_multiple_of(SEKTOR_BOYU), 0);
        }

        sonraki_sektor += (sektor_sayisi + veri_sektor_sayisi) as u32;
        girdiler.push(girdi);
    }

    dizin.extend(govde);
    Ok(DiskImaji {
        sozcukler: dizin,
        girdiler,
    })
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::cevre::{DiskAygiti, BAYRAK_SISTEM_KORUMALI, DISK_HATA};
    use crate::derleyici::derle;
    use crate::{CalismaDurumu, Cpu, TamponIo, KOD_BITI};

    fn kullanici_ikilisi() -> Ikili {
        derle(include_str!("../ornekler/kullanici_prog.ceky")).expect("kullanici programi derlenir")
    }

    #[test]
    fn ad_paketleme_gidis_donusu() {
        let sozcukler = ad_paketle("KULLANICI_PROG");
        assert_eq!(ad_coz(&sozcukler), "KULLANICI_PROG");
        // Her sözcük 31 bite sığar (4 x 7 bit).
        assert!(sozcukler.iter().all(|&s| s <= KELIME_MASKESI));
        // Tam 16 karakter de sığar.
        assert_eq!(ad_coz(&ad_paketle("0123456789ABCDEF")), "0123456789ABCDEF");
    }

    #[test]
    fn dizin_girdisi_gidis_donusu() {
        let girdi = DizinGirdisi {
            ad: "PROG".to_string(),
            baslangic: 1,
            sektor_sayisi: 5,
            giris_ofseti: 0,
            yukleme_ofseti: 0x2000,
            bayraklar: BAYRAK_OTOMATIK_BOOT | BAYRAK_SISTEM_KORUMALI,
            veri_tabani: 0x204,
            veri_baslangic: 6,
            veri_sektor_sayisi: 4,
        };
        let sozcukler = girdi.sozcuklere();
        // Bayrak ve yukleme ofseti ayni sozcukte, birbirini bozmadan.
        assert_eq!(sozcukler[DIZIN_BAYRAKLAR] & 0xFF, 0x03);
        assert_eq!(sozcukler[DIZIN_BAYRAKLAR] >> 8, 0x2000);
        assert_eq!(DizinGirdisi::sozcuklerden(&sozcukler), Some(girdi));
        // Bos girdi cozulmez.
        assert_eq!(DizinGirdisi::sozcuklerden(&[0u32; DIZIN_GIRDI_BOYU]), None);
    }

    #[test]
    fn imaj_yerlesimi() {
        let ikili = kullanici_ikilisi();
        let sektor_sayisi = ikili.kod.len().div_ceil(SEKTOR_BOYU);
        let imaj = imaj_olustur(&[("KULLANICI".to_string(), ikili.clone())]).unwrap();

        assert_eq!(imaj.sektor_sayisi(), 1 + sektor_sayisi, "dizin + program");
        let girdi = &imaj.girdiler[0];
        assert_eq!(girdi.baslangic, 1);
        assert_eq!(girdi.sektor_sayisi, sektor_sayisi as u32);
        assert_eq!(girdi.yukleme_ofseti, ikili.kod_tabani & ADRES_OFSET_MASKESI);
        assert_eq!(girdi.giris_ofseti, ikili.giris - ikili.kod_tabani);

        // Sektor 0 dizin tablosudur; program 1. sektorden baslar.
        let coz = DizinGirdisi::sozcuklerden(&imaj.sozcukler[..DIZIN_GIRDI_BOYU]).unwrap();
        assert_eq!(&coz, girdi);
        assert_eq!(imaj.sozcukler[SEKTOR_BOYU], ikili.kod[0]);
    }

    #[test]
    fn imaj_bayt_gidis_donusu() {
        let imaj = imaj_olustur(&[("P".to_string(), kullanici_ikilisi())]).unwrap();
        let disk = DiskAygiti::imajdan(&imaj.bayta_cevir()).unwrap();
        assert_eq!(disk.sektor_sayisi(), imaj.sektor_sayisi());
        assert_eq!(disk.sektor_oku(0).unwrap(), imaj.sozcukler[..SEKTOR_BOYU]);
    }

    #[test]
    fn imaj_hatalari() {
        let ikili = kullanici_ikilisi();
        let cok = vec![("P".to_string(), ikili.clone()); DIZIN_GIRDI_SAYISI + 1];
        assert!(matches!(
            imaj_olustur(&cok),
            Err(ImajHatasi::CokFazlaProgram { .. })
        ));
        assert!(matches!(
            imaj_olustur(&[("".to_string(), ikili.clone())]),
            Err(ImajHatasi::GecersizAd(_))
        ));
        assert!(matches!(
            imaj_olustur(&[("0123456789ABCDEFG".to_string(), ikili.clone())]),
            Err(ImajHatasi::GecersizAd(_))
        ));
        // Veri bolumu olan program reddedilir.
        let veri_ikilisi = derle(".veri\n.kelime 1\n.kod\nDUR").unwrap();
        assert!(matches!(
            imaj_olustur(&[("P".to_string(), veri_ikilisi)]),
            Err(ImajHatasi::VeriBolumu { .. })
        ));
    }

    // --- Uçtan uca: diskten program yükleme ----------------------------------

    #[test]
    fn yukleyici_diskten_programi_calistirir() {
        let kullanici = kullanici_ikilisi();
        let imaj = imaj_olustur(&[("KULLANICI".to_string(), kullanici.clone())])
            .expect("imaj uretilir");
        let disk = DiskAygiti::sozcuklerden(imaj.sozcukler.clone()).expect("disk kurulur");

        let cekirdek = derle(include_str!("../ornekler/yukleyici_os.ceky")).expect("cekirdek derlenir");
        let mut cpu = Cpu::yeni();
        let io = TamponIo::yeni();
        let cikti = io.cikti_tutamaci();
        cpu.io_ayarla(Box::new(io));
        cpu.disk_tak(Some(disk));
        cpu.ikiliyi_yukle(&cekirdek).expect("cekirdek yuklenir");

        let durum = cpu.calistir(200_000).expect("program tuzaksiz bitmeli");
        assert!(matches!(durum, CalismaDurumu::Durdu(_)), "bulunan: {durum:?}");
        assert_eq!(cpu.cikis_kodu(), Some(42), "kullanici programi 42 ile cikti");

        let metin = String::from_utf8(cikti.lock().unwrap().clone()).expect("ASCII cikti");
        assert_eq!(
            metin.matches("[DISK_PROGRAMI_CALISIYOR]").count(),
            3,
            "beklenmeyen cikti: {metin:?}"
        );

        // Program gercekten kod bolgesine yuklenmis olmali.
        let taban = KOD_BITI | (kullanici.kod_tabani & ADRES_OFSET_MASKESI);
        assert_eq!(cpu.ram_oku(taban).unwrap(), kullanici.kod[0]);
        // Yukleme bitince izin kapatilmis olmali.
        assert!(!cpu.kod_yazma_izni(), "cekirdek kod yazma iznini kapatmali");
    }

    #[test]
    fn disksiz_sistemde_yukleyici_hata_durumu_gorur() {
        let cekirdek = derle(include_str!("../ornekler/yukleyici_os.ceky")).expect("cekirdek derlenir");
        let mut cpu = Cpu::yeni();
        cpu.ikiliyi_yukle(&cekirdek).unwrap();
        // Disk yokken ilk sektor okumasi HATA doner; cekirdek yine de tuzak
        // uretmeden ilerler ve bos dizinle bir yere varamaz.
        cpu.calistir(50_000).expect("disk yoklugu tuzak uretmemeli");
        assert_eq!(cpu.bellek_oku(crate::cevre::MMIO_DISK_DURUM).unwrap(), DISK_HATA);
        assert_eq!(cpu.bellek_oku(crate::cevre::MMIO_DISK_KAPASITE).unwrap(), 0);
    }
}
