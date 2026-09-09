//! CekyFS imaj üretecinin testleri.

#![cfg(test)]

use super::*;
use crate::cevre::cekyfs::Imaj;
use crate::derleyici::derle;

fn ornek_ikili(kod: &str) -> Ikili {
    derle(kod).expect("derlenir")
}

fn kucuk_program() -> Ikili {
    ornek_ikili(".kod\n    YUKLE 42\n    DUR\n")
}

#[test]
fn superblok_ve_kok_dizin_kurulur() {
    let kok = Dugum::dizin().ekle(
        "NOT",
        Dugum::Dosya {
            veri: vec![1, 2, 3],
        },
    );
    let imaj = imaj_uret(&kok, 64, 0).expect("imaj");
    let g = Imaj::yeni(&imaj.sozcukler);

    assert!(g.gecerli_mi(), "sihirbaz imzasi yazilmali");
    assert_eq!(imaj.sozcukler[SB_SEKTOR_SAYISI], 64);
    assert_eq!(imaj.sozcukler[SB_FAT_BASLANGIC], 1);
    assert_eq!(g.kok_dizin(), imaj.kok_sektor);

    let kayitlar = g.kok().expect("kok okunur");
    assert_eq!(kayitlar.len(), 1);
    assert_eq!(kayitlar[0].ad, "NOT");
    assert_eq!(kayitlar[0].boyut, 3);
    assert_eq!(g.oku(kayitlar[0].ilk_sektor, 3), Some(vec![1, 2, 3]));
}

#[test]
fn parcalanmis_dosya_zincirle_okunur() {
    // delik_araligi = 1: ayirici her ikinci sektoru atlar, dosya zorunlu
    // olarak parcalanir. Zincir dogru orulmusse icerik yine bozulmaz.
    let veri: Vec<u32> = (0..200).collect();
    let kok = Dugum::dizin().ekle("BUYUK", Dugum::Dosya { veri: veri.clone() });
    let imaj = imaj_uret(&kok, 128, 1).expect("imaj");
    let g = Imaj::yeni(&imaj.sozcukler);

    let k = &g.kok().unwrap()[0];
    let zincir = g.zincir(k.ilk_sektor).expect("zincir");
    assert_eq!(zincir.len(), 4, "200 sozcuk -> 4 sektor");
    // Sektorler gercekten ardisik OLMAMALI.
    assert!(
        zincir.windows(2).any(|p| p[1] != p[0] + 1),
        "delikli ayirici parcalanma uretmeli: {zincir:?}"
    );
    assert_eq!(g.oku(k.ilk_sektor, k.boyut), Some(veri));
}

#[test]
fn alt_dizinler_ic_ice_gecer() {
    let kok = Dugum::dizin()
        .ekle(
            "BELGELER",
            Dugum::dizin()
                .ekle("A", Dugum::Dosya { veri: vec![10] })
                .ekle(
                    "ICERDE",
                    Dugum::dizin().ekle("B", Dugum::Dosya { veri: vec![20, 21] }),
                ),
        )
        .ekle("KOK_DOSYA", Dugum::Dosya { veri: vec![99] });

    let imaj = imaj_uret(&kok, 128, 0).expect("imaj");
    let g = Imaj::yeni(&imaj.sozcukler);

    let kok_kayitlar = g.kok().unwrap();
    assert_eq!(kok_kayitlar.len(), 2);
    let belgeler = kok_kayitlar.iter().find(|k| k.ad == "BELGELER").unwrap();
    assert!(belgeler.dizin_mi());

    // Yol cozumu
    let a = g.yol_bul("BELGELER/A").expect("BELGELER/A");
    assert_eq!(g.oku(a.ilk_sektor, a.boyut), Some(vec![10]));
    let b = g.yol_bul("BELGELER/ICERDE/B").expect("iki kademe alt dizin");
    assert_eq!(g.oku(b.ilk_sektor, b.boyut), Some(vec![20, 21]));

    assert!(g.yol_bul("BELGELER/YOK").is_none());
    assert!(g.yol_bul("KOK_DOSYA/A").is_none(), "dosyanin icine inilemez");
}

#[test]
fn onyukleme_kaydi_ardisik_ve_eski_bicimde() {
    let ikili = kucuk_program();
    let kok = Dugum::dizin()
        .ekle("MASA", Dugum::onyukleme(ikili.clone()))
        .ekle("BASKA", Dugum::program(ikili.clone()));
    let imaj = imaj_uret(&kok, 128, 1).expect("imaj");

    // Maske ROM'un baktigi eski kayit alanlari dolu olmali.
    assert_eq!(
        imaj.sozcukler[DIZIN_BAYRAKLAR] & crate::cevre::DIZIN_BAYRAK_MASKESI,
        BAYRAK_OTOMATIK_BOOT
    );
    let (ad, lba, adet) = imaj.onyukleme.clone().expect("onyukleme ozeti");
    assert_eq!(ad, "MASA");
    assert_eq!(imaj.sozcukler[DIZIN_BASLANGIC], lba);
    assert_eq!(imaj.sozcukler[DIZIN_SEKTOR_SAYISI], adet);

    // Delikli ayiriciya ragmen onyukleme uzami ARDISIK olmali: ROM zincir
    // takip edemez, dogrudan lba+i okur.
    let g = Imaj::yeni(&imaj.sozcukler);
    let zincir = g.zincir(lba).expect("zincir");
    assert_eq!(zincir.len(), adet as usize);
    for (i, &s) in zincir.iter().enumerate() {
        assert_eq!(s, lba + i as u32, "onyukleme uzami ardisik olmali");
    }

    // Ayni dosya kok dizinde de normal bir kayit olarak gorunur.
    let kayitlar = g.kok().unwrap();
    let masa = kayitlar.iter().find(|k| k.ad == "MASA").unwrap();
    assert_eq!(masa.ilk_sektor, lba);
    assert_eq!(masa.boyut as usize, ikili.kod.len());
    assert_eq!(g.oku(masa.ilk_sektor, masa.boyut), Some(ikili.kod.clone()));
}

#[test]
fn hatalar_yakalanir() {
    let ikili = kucuk_program();
    assert!(matches!(
        imaj_uret(&Dugum::dizin().ekle("", Dugum::Dosya { veri: vec![1] }), 32, 0),
        Err(FsHatasi::GecersizAd(_))
    ));
    assert!(matches!(
        imaj_uret(
            &Dugum::dizin().ekle("0123456789ABCDEFG", Dugum::Dosya { veri: vec![1] }),
            32,
            0
        ),
        Err(FsHatasi::GecersizAd(_))
    ));
    // Disk dolu
    assert!(matches!(
        imaj_uret(
            &Dugum::dizin().ekle("B", Dugum::Dosya { veri: vec![0; 10_000] }),
            16,
            0
        ),
        Err(FsHatasi::DiskDolu { .. })
    ));
    // Onyukleme girisi kod tabaninda olmali
    let mut kaydirilmis = ikili.clone();
    kaydirilmis.giris = kaydirilmis.kod_tabani + 4;
    assert!(matches!(
        imaj_uret(&Dugum::dizin().ekle("M", Dugum::onyukleme(kaydirilmis)), 64, 0),
        Err(FsHatasi::OnyuklemeGirisi { ofset: 4, .. })
    ));
    // Iki onyukleme kaydi
    assert!(matches!(
        imaj_uret(
            &Dugum::dizin()
                .ekle("A", Dugum::onyukleme(ikili.clone()))
                .ekle("B", Dugum::onyukleme(ikili.clone())),
            64,
            0
        ),
        Err(FsHatasi::CokFazlaOnyukleme)
    ));
}

#[test]
fn fat_sektor_0_ve_kendisini_ayrilmis_isaretler() {
    let imaj = imaj_uret(&Dugum::dizin(), 64, 0).expect("imaj");
    let g = Imaj::yeni(&imaj.sozcukler);
    // Superblok hicbir zincire ait degil.
    assert_eq!(g.fat(0), Some(FAT_AYRILMIS));
    // C-FAT'in kendi sektoru de.
    assert_eq!(g.fat(1), Some(FAT_AYRILMIS));
    // Kok dizin bir zincirin basi.
    assert_eq!(g.fat(g.kok_dizin()), Some(FAT_SON));
}
