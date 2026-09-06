//! VPU testleri: renk modeli, donanımsal dolgu, çift tampon takası ve IRQ2.

use super::*;
use crate::cevre::{IRQ_VSYNC, MMIO_BLIT_HEDEF, MMIO_BLIT_RENK, MMIO_BLIT_UZUNLUK};
use crate::cevre::{MMIO_VPU_DURUM, MMIO_VPU_FB_TABAN, MMIO_VPU_GENISLIK};
use crate::cevre::{MMIO_VPU_KARE_SAYAC, MMIO_VPU_KONTROL, MMIO_VPU_YUKSEKLIK};
use crate::cpu::{Cpu, VEKTOR_IRQ2};

// --- Renk modeli --------------------------------------------------------------

#[test]
fn renk_kur_bilesenleri_dogru_yerlestirir() {
    // Sartname: R bit 0..9, G bit 10..19, B bit 20..29, Z bit 30.
    assert_eq!(renk_kur(0x3FF, 0, 0, false), 0x0000_03FF);
    assert_eq!(renk_kur(0, 0x3FF, 0, false), 0x000F_FC00);
    assert_eq!(renk_kur(0, 0, 0x3FF, false), 0x3FF0_0000);
    assert_eq!(renk_kur(0, 0, 0, true), 0x4000_0000);

    // Bilesenler 10 bite kirpilir; tasan bitler komsu alana sizmaz.
    assert_eq!(renk_kur(0xFFFF, 0, 0, false), 0x0000_03FF);
    assert_eq!(renk_kur(1000, 500, 50, false), (50 << 20) | (500 << 10) | 1000);

    // Tum alanlar dolu bir sozcuk 31 bite sigar.
    let hepsi = renk_kur(0x3FF, 0x3FF, 0x3FF, true);
    assert_eq!(hepsi, 0x7FFF_FFFF);
    assert_eq!(hepsi & !crate::KELIME_MASKESI, 0, "31 biti asmamali");
}

#[test]
fn renk_cevirici_on_bitten_sekiz_bite_iner() {
    // 1023 >> 2 = 255: en parlak bilesen ana makinede de en parlaktir.
    assert_eq!(renk_cevir_31den_rgb888(renk_kur(1023, 0, 0, false)), 0x00FF_0000);
    assert_eq!(renk_cevir_31den_rgb888(renk_kur(0, 1023, 0, false)), 0x0000_FF00);
    assert_eq!(renk_cevir_31den_rgb888(renk_kur(0, 0, 1023, false)), 0x0000_00FF);
    assert_eq!(renk_cevir_31den_rgb888(renk_kur(1023, 1023, 1023, false)), 0x00FF_FFFF);

    // Katman biti ana makine bicimine sizmamalidir.
    assert_eq!(
        renk_cevir_31den_rgb888(renk_kur(1023, 1023, 1023, true)),
        0x00FF_FFFF
    );

    // Ara degerler: 4'e bolunerek iner.
    assert_eq!(renk_cevir_31den_rgb888(renk_kur(1000, 500, 50, false)), 0x00FA_7D0C);
    assert_eq!(renk_cevir_31den_rgb888(0), 0);
}

#[test]
fn tampon_adresleri_ardisik_ve_cakismasiz() {
    assert_eq!(KARE_SOZCUK, 76_800);
    assert_eq!(ON_TAMPON, 0x0001_0000);
    assert_eq!(ARKA_TAMPON, 0x0002_2C00);
    assert_eq!(ARKA_TAMPON + KARE_SOZCUK as u32, 0x0003_5800);
    // Iki tampon da varsayilan veri bolgesine sigmali.
    assert!(
        (ARKA_TAMPON as usize + KARE_SOZCUK) <= crate::cpu::VARSAYILAN_VERI_BOYU,
        "cerceve tamponlari veri bolgesine sigmali"
    );
}

// --- Donanımsal dolgu ---------------------------------------------------------

#[test]
fn blit_uzunluk_yazilinca_alan_dolar() {
    let mut c = Cpu::yeni();
    let renk = renk_kur(1000, 500, 50, false);
    c.bellek_yaz(MMIO_BLIT_RENK, renk).unwrap();
    c.bellek_yaz(MMIO_BLIT_HEDEF, ARKA_TAMPON).unwrap();
    c.bellek_yaz(MMIO_BLIT_UZUNLUK, KARE_SOZCUK as u32).unwrap();

    assert_eq!(c.ram_oku(ARKA_TAMPON).unwrap(), renk, "ilk sozcuk");
    assert_eq!(
        c.ram_oku(ARKA_TAMPON + KARE_SOZCUK as u32 - 1).unwrap(),
        renk,
        "son sozcuk"
    );
    // Sinirlarin disi dokunulmamis olmali.
    assert_eq!(c.ram_oku(ARKA_TAMPON - 1).unwrap(), 0, "hedeften onceki sozcuk");
    assert_eq!(
        c.ram_oku(ARKA_TAMPON + KARE_SOZCUK as u32).unwrap(),
        0,
        "alandan sonraki sozcuk"
    );
    // Dolgu ayni adimda biter; mesgul biti hicbir zaman gorunmez.
    assert_eq!(c.bellek_oku(MMIO_VPU_DURUM).unwrap() & DURUM_BLIT_MESGUL, 0);
}

#[test]
fn blit_sifir_uzunlukta_etkisizdir() {
    let mut c = Cpu::yeni();
    c.bellek_yaz(MMIO_BLIT_RENK, 0x1234).unwrap();
    c.bellek_yaz(MMIO_BLIT_HEDEF, ARKA_TAMPON).unwrap();
    c.bellek_yaz(MMIO_BLIT_UZUNLUK, 0).unwrap();
    assert_eq!(c.ram_oku(ARKA_TAMPON).unwrap(), 0);
}

#[test]
fn blit_bellek_disina_tasamaz() {
    let mut c = Cpu::yeni();
    c.bellek_yaz(MMIO_BLIT_HEDEF, crate::cpu::VARSAYILAN_VERI_BOYU as u32 - 4)
        .unwrap();
    let sonuc = c.bellek_yaz(MMIO_BLIT_UZUNLUK, 16);
    assert!(
        matches!(
            sonuc,
            Err(crate::cpu::CpuTrap::MemoryFault {
                kind: crate::cpu::FaultKind::OutOfRange,
                ..
            })
        ),
        "tasan dolgu tuzak uretmeli: {sonuc:?}"
    );
}

#[test]
fn blit_kod_bolgesine_yazamaz() {
    let mut c = Cpu::yeni();
    c.bellek_yaz(MMIO_BLIT_HEDEF, crate::KOD_BITI).unwrap();
    let sonuc = c.bellek_yaz(MMIO_BLIT_UZUNLUK, 1);
    assert!(
        matches!(
            sonuc,
            Err(crate::cpu::CpuTrap::MemoryFault {
                kind: crate::cpu::FaultKind::WriteToCode,
                ..
            })
        ),
        "dolgu W^X kuralini delemez: {sonuc:?}"
    );
}

// --- Salt okunur yazmaçlar ----------------------------------------------------

#[test]
fn cozunurluk_yazmaclari_sabittir() {
    let mut c = Cpu::yeni();
    assert_eq!(c.bellek_oku(MMIO_VPU_GENISLIK).unwrap(), 320);
    assert_eq!(c.bellek_oku(MMIO_VPU_YUKSEKLIK).unwrap(), 240);
    // Yazma etkisizdir.
    c.bellek_yaz(MMIO_VPU_GENISLIK, 640).unwrap();
    c.bellek_yaz(MMIO_VPU_YUKSEKLIK, 480).unwrap();
    assert_eq!(c.bellek_oku(MMIO_VPU_GENISLIK).unwrap(), 320);
    assert_eq!(c.bellek_oku(MMIO_VPU_YUKSEKLIK).unwrap(), 240);
}

// --- Çift tampon takası -------------------------------------------------------

#[test]
fn takas_sonraki_vblank_te_gerceklesir() {
    let mut vpu = Vpu::yeni();
    vpu.kontrol_yaz(KONTROL_AKTIF);
    assert_eq!(vpu.fb_taban, ON_TAMPON);
    assert_eq!(vpu.arka_tampon(), ARKA_TAMPON);

    // Takas istegi birakilir; hemen degil, V-Blank'te islenir.
    vpu.kontrol_yaz(KONTROL_AKTIF | KONTROL_TAKAS);
    assert_eq!(vpu.fb_taban, ON_TAMPON, "istek aninda takas olmamali");

    for _ in 0..VSYNC_PERIYODU - 1 {
        vpu.ilerlet();
    }
    assert_eq!(vpu.fb_taban, ON_TAMPON, "periyot dolmadan takas olmamali");
    vpu.ilerlet();
    assert_eq!(vpu.fb_taban, ARKA_TAMPON, "V-Blank'te takas olmali");
    assert!(!vpu.takas_bekliyor, "istek tuketilmeli");
    assert_eq!(vpu.arka_tampon(), ON_TAMPON, "cizim hedefi de yer degistirir");

    // Ikinci takas geri dondurur.
    vpu.kontrol_yaz(KONTROL_AKTIF | KONTROL_TAKAS);
    for _ in 0..VSYNC_PERIYODU {
        vpu.ilerlet();
    }
    assert_eq!(vpu.fb_taban, ON_TAMPON);
}

#[test]
fn takas_istegi_olmadan_tampon_sabit_kalir() {
    let mut vpu = Vpu::yeni();
    vpu.kontrol_yaz(KONTROL_AKTIF);
    for _ in 0..VSYNC_PERIYODU * 3 {
        vpu.ilerlet();
    }
    assert_eq!(vpu.fb_taban, ON_TAMPON);
    assert_eq!(vpu.kare_sayaci, 3, "uc kare taranmis olmali");
}

#[test]
fn pasif_vpu_kare_uretmez() {
    let mut vpu = Vpu::yeni();
    for _ in 0..VSYNC_PERIYODU * 2 {
        assert!(!vpu.ilerlet(), "kapali VPU kesme firlatmaz");
    }
    assert_eq!(vpu.kare_sayaci, 0);
    assert!(!vpu.kare_hazir);
}

#[test]
fn kare_sayaci_yazilinca_sifirlanir() {
    let mut c = Cpu::yeni();
    c.bellek_yaz(MMIO_VPU_KONTROL, KONTROL_AKTIF).unwrap();
    for _ in 0..VSYNC_PERIYODU {
        c.vpu_mut().ilerlet();
    }
    assert_eq!(c.bellek_oku(MMIO_VPU_KARE_SAYAC).unwrap(), 1);
    c.bellek_yaz(MMIO_VPU_KARE_SAYAC, 0).unwrap();
    assert_eq!(c.bellek_oku(MMIO_VPU_KARE_SAYAC).unwrap(), 0);
}

#[test]
fn fb_taban_dogrudan_da_secilebilir() {
    let mut c = Cpu::yeni();
    assert_eq!(c.bellek_oku(MMIO_VPU_FB_TABAN).unwrap(), ON_TAMPON);
    c.bellek_yaz(MMIO_VPU_FB_TABAN, ARKA_TAMPON).unwrap();
    assert_eq!(c.bellek_oku(MMIO_VPU_FB_TABAN).unwrap(), ARKA_TAMPON);
    assert_eq!(c.vpu().arka_tampon(), ON_TAMPON);
}

// --- Tarama ve IRQ2 -----------------------------------------------------------

#[test]
fn tarama_karesi_dolgunun_yazdigini_gosterir() {
    let mut c = Cpu::yeni();
    let renk = renk_kur(16, 32, 64, false);
    c.bellek_yaz(MMIO_BLIT_RENK, renk).unwrap();
    c.bellek_yaz(MMIO_BLIT_HEDEF, ON_TAMPON).unwrap();
    c.bellek_yaz(MMIO_BLIT_UZUNLUK, KARE_SOZCUK as u32).unwrap();

    let kare = c.tarama_karesi().expect("tarama alani gecerli");
    assert_eq!(kare.len(), KARE_SOZCUK);
    assert!(kare.iter().all(|&p| p == renk));
}

#[test]
fn tarama_bellek_disini_gostermez() {
    let mut vpu = Vpu::yeni();
    vpu.fb_taban = crate::cpu::VARSAYILAN_VERI_BOYU as u32 - 4;
    assert!(vpu.tarama_araligi(crate::cpu::VARSAYILAN_VERI_BOYU).is_none());
}

#[test]
fn vsync_irq2_vektorune_dallanir() {
    // IRQ hatti n, VEKTOR_IRQ0 + n vektorunu kullanir: IRQ2 -> 18 (0x12).
    assert_eq!(VEKTOR_IRQ2, 18);
    assert_eq!(IRQ_VSYNC, 1 << 2);

    let mut vpu = Vpu::yeni();
    vpu.kontrol_yaz(KONTROL_AKTIF | KONTROL_VSYNC_IRQ);
    for _ in 0..VSYNC_PERIYODU - 1 {
        assert!(!vpu.ilerlet());
    }
    assert!(vpu.ilerlet(), "periyot dolunca IRQ2 istenmeli");
    assert!(vpu.vblank, "V-Blank durumu gorunmeli");

    // Izin kapaliyken kare yine taranir ama kesme istenmez.
    let mut sessiz = Vpu::yeni();
    sessiz.kontrol_yaz(KONTROL_AKTIF);
    for _ in 0..VSYNC_PERIYODU {
        assert!(!sessiz.ilerlet());
    }
    assert_eq!(sessiz.kare_sayaci, 1);
}

#[test]
fn vblank_yalnizca_bir_adim_surer() {
    let mut vpu = Vpu::yeni();
    vpu.kontrol_yaz(KONTROL_AKTIF);
    for _ in 0..VSYNC_PERIYODU {
        vpu.ilerlet();
    }
    assert!(vpu.vblank);
    vpu.ilerlet();
    assert!(!vpu.vblank, "V-Blank sonraki adimda dusmeli");
}
