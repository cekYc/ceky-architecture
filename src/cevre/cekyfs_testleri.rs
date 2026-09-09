//! CekyFS biçim birimlerinin testleri.

#![cfg(test)]

use super::*;

#[test]
fn kayit_gidis_donusu() {
    let k = Kayit {
        ad: "BELGELER".to_string(),
        ilk_sektor: 42,
        boyut: 128,
        bayraklar: K_BAYRAK_DIZIN | K_BAYRAK_GIZLI,
        yukleme_ofseti: 0x4000,
        giris_ofseti: 0,
    };
    let s = k.sozcuklere();
    // Bayraklar ve yukleme ofseti ayni sozcugu paylasir (karar 131 duzeni).
    assert_eq!(s[K_BAYRAKLAR] & K_BAYRAK_MASKESI, 0x05);
    assert_eq!(s[K_BAYRAKLAR] >> K_YUKLEME_KAYDIRMA, 0x4000);
    assert_eq!(Kayit::sozcuklerden(&s), Some(k.clone()));
    assert!(k.dizin_mi());

    // Adi bos olan yuva kullanilmamistir.
    assert_eq!(Kayit::sozcuklerden(&[0u32; KAYIT_BOYU]), None);
}

#[test]
fn kayit_sekiz_sozcuk_ve_sektore_sekiz_tane() {
    assert_eq!(KAYIT_BOYU, 8);
    assert_eq!(KAYIT_SAYISI, 8);
    assert_eq!(AD_UZUNLUGU, 16);
}

#[test]
fn superblok_eski_boot_kaydinin_ustune_binmez() {
    // Maske ROM `@data[0x1004..0x100A]` okur; CekyFS basligi +16'dan baslar.
    // Bu esitlikler derleme zamani sabitleridir; bozulursa ROM sessizce
    // yanlis alani okumaya baslar.
    assert_eq!(SB_SIHIRBAZ, crate::cevre::DIZIN_GIRDI_BOYU);
    assert_eq!(SB_KOK_DIZIN, 20);
    assert_eq!(SB_KOK_DIZIN + 1, 21, "rezerve alan +21'den baslar");
}

#[test]
fn fat_ozel_degerleri_gecerli_lba_degil() {
    // Zincir sonu ve ayrilmis isaretleri gercek bir sektor numarasi olamaz:
    // 31-bit sozcugun en ust degerleri secildi.
    assert_eq!(FAT_SON, 0x7FFF_FFFF);
    assert_ne!(FAT_SON, FAT_AYRILMIS);
    assert_eq!(FAT_BOS, 0);
}

#[test]
fn sektor_adedi_yukari_yuvarlar() {
    assert_eq!(sektor_adedi(0), 0);
    assert_eq!(sektor_adedi(1), 1);
    assert_eq!(sektor_adedi(64), 1);
    assert_eq!(sektor_adedi(65), 2);
}
