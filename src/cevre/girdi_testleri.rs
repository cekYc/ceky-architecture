//! Klavye kuyruğu ve girdi durum yazmaçlarının testleri.

use super::*;
use crate::cevre::{MMIO_FARE_DURUM, MMIO_GIRDI_DURUM, MMIO_KLAVYE_KOD};
use crate::cpu::Cpu;

// --- FIFO bütünlüğü -----------------------------------------------------------

#[test]
fn kuyruk_sirayi_korur_ve_bosalinca_sifir_doner() {
    let mut c = Cpu::yeni();
    assert_eq!(
        c.bellek_oku(MMIO_GIRDI_DURUM).unwrap() & GIRDI_KLAVYE_HAZIR,
        0,
        "acilista kuyruk bos"
    );
    assert_eq!(c.bellek_oku(MMIO_KLAVYE_KOD).unwrap(), 0, "bos kuyruk sifir doner");

    for glif in [b'A', b'B', b'C'] {
        c.klavye_tus_bas(glif as u32);
    }
    assert_eq!(c.klavye().bekleyen(), 3);

    for beklenen in [b'A', b'B', b'C'] {
        assert_eq!(
            c.bellek_oku(MMIO_GIRDI_DURUM).unwrap() & GIRDI_KLAVYE_HAZIR,
            GIRDI_KLAVYE_HAZIR,
            "okunmamis tus varken bayrak kalkik olmali"
        );
        assert_eq!(c.bellek_oku(MMIO_KLAVYE_KOD).unwrap(), beklenen as u32);
    }

    assert_eq!(
        c.bellek_oku(MMIO_GIRDI_DURUM).unwrap() & GIRDI_KLAVYE_HAZIR,
        0,
        "kuyruk bosalinca bayrak dusmeli"
    );
    assert_eq!(c.bellek_oku(MMIO_KLAVYE_KOD).unwrap(), 0);
}

#[test]
fn okuma_yikicidir() {
    let mut c = Cpu::yeni();
    c.klavye_tus_bas(b'Z' as u32);
    assert_eq!(c.bellek_oku(MMIO_KLAVYE_KOD).unwrap(), b'Z' as u32);
    assert_eq!(
        c.bellek_oku(MMIO_KLAVYE_KOD).unwrap(),
        0,
        "ayni glif ikinci kez okunmamali"
    );
}

#[test]
fn kuyruk_tasmasi_bekleyeni_bozmaz() {
    let mut c = Cpu::yeni();
    // 20 tus bas: ilk 16 korunur, sonraki 4 dusurulur.
    for i in 0..20u32 {
        c.klavye_tus_bas(b'a' as u32 + i);
    }
    assert_eq!(c.klavye().bekleyen(), KLAVYE_KUYRUK_BOYU);
    assert_eq!(c.klavye().dusen, 4, "tasan tuslar sayilmali");

    for i in 0..KLAVYE_KUYRUK_BOYU as u32 {
        assert_eq!(
            c.bellek_oku(MMIO_KLAVYE_KOD).unwrap(),
            b'a' as u32 + i,
            "ilk 16 tus sirasiyla korunmali"
        );
    }
    assert_eq!(c.bellek_oku(MMIO_KLAVYE_KOD).unwrap(), 0);
}

#[test]
fn glif_yedi_bite_maskelenir_ve_sifir_kabul_edilmez() {
    let mut c = Cpu::yeni();
    c.klavye_tus_bas(0x180 | b'Q' as u32);
    assert_eq!(c.bellek_oku(MMIO_KLAVYE_KOD).unwrap(), b'Q' as u32);

    // Sifir glif kuyruga girmez: bos kuyruk da sifir dondugu icin ayirt
    // edilemezdi.
    c.klavye_tus_bas(0);
    c.klavye_tus_bas(0x80);
    assert_eq!(c.klavye().bekleyen(), 0);
    assert_eq!(
        c.bellek_oku(MMIO_GIRDI_DURUM).unwrap() & GIRDI_KLAVYE_HAZIR,
        0
    );
}

#[test]
fn ozel_tuslar_gecer() {
    let mut c = Cpu::yeni();
    for glif in [8u32, 10, 27, 32, 126] {
        c.klavye_tus_bas(glif);
    }
    for beklenen in [8u32, 10, 27, 32, 126] {
        assert_eq!(c.bellek_oku(MMIO_KLAVYE_KOD).unwrap(), beklenen);
    }
}

#[test]
fn sifirlama_kuyrugu_bosaltir() {
    let mut c = Cpu::yeni();
    c.klavye_tus_bas(b'X' as u32);
    c.yurutmeyi_sifirla();
    assert_eq!(c.klavye().bekleyen(), 0);
    assert_eq!(c.bellek_oku(MMIO_KLAVYE_KOD).unwrap(), 0);
}

// --- Fare değişim bayrağı -----------------------------------------------------

#[test]
fn fare_degisti_bayragi_okununca_temizlenir() {
    let mut c = Cpu::yeni();
    assert_eq!(
        c.bellek_oku(MMIO_GIRDI_DURUM).unwrap() & GIRDI_FARE_DEGISTI,
        0,
        "acilista degisiklik yok"
    );

    c.fare_ayarla(10, 20, FARE_SOL);
    assert_eq!(
        c.bellek_oku(MMIO_GIRDI_DURUM).unwrap() & GIRDI_FARE_DEGISTI,
        GIRDI_FARE_DEGISTI
    );
    assert_eq!(
        c.bellek_oku(MMIO_GIRDI_DURUM).unwrap() & GIRDI_FARE_DEGISTI,
        0,
        "bayrak okundukca temizlenir"
    );

    // Ayni degeri yeniden yazmak degisiklik sayilmaz.
    c.fare_ayarla(10, 20, FARE_SOL);
    assert_eq!(
        c.bellek_oku(MMIO_GIRDI_DURUM).unwrap() & GIRDI_FARE_DEGISTI,
        0
    );
    // Konum yazmaclari yine okunabilir.
    assert_eq!(c.bellek_oku(MMIO_FARE_DURUM).unwrap(), FARE_SOL);
}

#[test]
fn girdi_yazmaclarina_yazmak_etkisizdir() {
    let mut c = Cpu::yeni();
    c.klavye_tus_bas(b'K' as u32);
    c.bellek_yaz(MMIO_KLAVYE_KOD, 0).unwrap();
    c.bellek_yaz(MMIO_GIRDI_DURUM, 0xFF).unwrap();
    assert_eq!(
        c.bellek_oku(MMIO_KLAVYE_KOD).unwrap(),
        b'K' as u32,
        "yazma kuyrugu bozmamali"
    );
}
