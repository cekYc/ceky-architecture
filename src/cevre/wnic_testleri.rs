//! Sanal ağ kartının işlemci düzeyindeki testleri.
//!
//! Hiçbiri canlı bağlantı istemez: `WNIC_KONTROL` bit 1 (mock modu) kurulur ve
//! istekler donanımın dahili tablosuna düşer.

#![cfg(test)]

use crate::cevre::wnic::{
    Wnic, DURUM_HATA, DURUM_MESGUL, DURUM_TAMAM, KONTROL_IRQ4_IZIN, KONTROL_MOCK_MODU,
    WNIC_KOMUT_GET, WNIC_KOMUT_TEMIZLE,
};
use crate::cevre::{
    IRQ_AG, MMIO_KOD_YAZMA_IZNI, MMIO_WNIC_DURUM, MMIO_WNIC_KOMUT, MMIO_WNIC_KONTROL,
    MMIO_WNIC_RAM_HEDEF, MMIO_WNIC_URL_PTR, MMIO_WNIC_UZUNLUK,
};
use crate::cpu::Cpu;
use crate::{CpuTrap, FaultKind, KOD_BITI};

/// URL tamponunun `@data` adresi.
const URL_PTR: u32 = 0x0800;
/// Yanıt tamponunun `@data` adresi.
const HEDEF: u32 = 0x0900;

/// Mock modunda, verilen URL'yi tampona paketlemiş bir işlemci kurar.
fn wnicli_cpu(url: &str, mocklar: &[(&str, &str)]) -> Cpu {
    let mut cpu = Cpu::yeni();
    for (u, g) in mocklar {
        cpu.wnic_mock_ekle(u, g);
    }
    cpu.bellek_yaz(MMIO_WNIC_KONTROL, KONTROL_MOCK_MODU).unwrap();
    // URL'yi donanımın beklediği biçimde yaz: 4 glif/sözcük, sıfır sonlandırmalı.
    for (i, &sozcuk) in Wnic::govde_paketle(url).iter().enumerate() {
        cpu.ram_yaz(URL_PTR + i as u32, sozcuk).unwrap();
    }
    cpu.bellek_yaz(MMIO_WNIC_URL_PTR, URL_PTR).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_RAM_HEDEF, HEDEF).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_UZUNLUK, 64).unwrap();
    cpu
}

fn durum(cpu: &mut Cpu) -> u32 {
    cpu.bellek_oku(MMIO_WNIC_DURUM).unwrap()
}

// --- 1. URL glif paket çözme -------------------------------------------------

#[test]
fn url_paketli_gliflerden_cozulur() {
    // Tamponda "http://ceky.org" paketli durur; donanım onu ana makine
    // dizgisine çevirip mock tablosunda bulmalı.
    let mut cpu = wnicli_cpu("http://ceky.org", &[("http://ceky.org", "OK")]);
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET).unwrap();
    assert_eq!(durum(&mut cpu) & DURUM_TAMAM, DURUM_TAMAM);
    assert_eq!(cpu.wnic().durum_kodu(), 200);

    // Tabloda olmayan URL 404 verir: dizgi gerçekten karşılaştırılıyor.
    let mut cpu = wnicli_cpu("http://ceky.orh", &[("http://ceky.org", "OK")]);
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET).unwrap();
    assert_eq!(durum(&mut cpu) & DURUM_HATA, DURUM_HATA);
    assert_eq!(cpu.wnic().durum_kodu(), 404);
    assert_eq!(cpu.bellek_oku(MMIO_WNIC_UZUNLUK).unwrap(), 0);
}

// --- 2. Paketleme ve DMA -----------------------------------------------------

#[test]
fn yanit_dort_glifte_paketlenip_dma_ile_yazilir() {
    let mut cpu = wnicli_cpu("t", &[("t", "CEKY-31 OS")]);
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET).unwrap();

    assert_eq!(durum(&mut cpu) & DURUM_TAMAM, DURUM_TAMAM);
    assert_eq!(durum(&mut cpu) & DURUM_MESGUL, 0, "aktarim komutta biter");
    // 10 glif -> 3 sozcuk.
    assert_eq!(cpu.bellek_oku(MMIO_WNIC_UZUNLUK).unwrap(), 3);

    let sozcuk = |i: u32| cpu.ram_oku(HEDEF + i).unwrap();
    assert_eq!(sozcuk(0) & 0x7F, b'C' as u32);
    assert_eq!((sozcuk(0) >> 7) & 0x7F, b'E' as u32);
    assert_eq!((sozcuk(0) >> 21) & 0x7F, b'Y' as u32);
    assert_eq!(sozcuk(2) & 0x7F, b'O' as u32);
    assert_eq!((sozcuk(2) >> 7) & 0x7F, b'S' as u32);
    // Son sozcugun bos yuvalari sifirla dolgulanir.
    assert_eq!((sozcuk(2) >> 14) & 0x7F, 0);
    assert_eq!((sozcuk(2) >> 21) & 0x7F, 0);
    // Tamponun devami dokunulmamis olmali.
    assert_eq!(sozcuk(3), 0);
}

#[test]
fn durum_temizle_bayraklari_sifirlar() {
    let mut cpu = wnicli_cpu("t", &[("t", "AB")]);
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET).unwrap();
    assert_ne!(durum(&mut cpu), 0);
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_TEMIZLE).unwrap();
    assert_eq!(durum(&mut cpu), 0);
    assert_eq!(cpu.bellek_oku(MMIO_WNIC_UZUNLUK).unwrap(), 0);
}

// --- 3. Kapasite sınırı ------------------------------------------------------

#[test]
fn kapasite_asilirsa_413_doner() {
    // 100 sozcukluk veri (400 glif) icin 10 sozcukluk kapasite verilir.
    let govde = "X".repeat(400);
    let mut cpu = wnicli_cpu("t", &[("t", &govde)]);
    cpu.bellek_yaz(MMIO_WNIC_UZUNLUK, 10).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET).unwrap();

    assert_eq!(durum(&mut cpu) & DURUM_HATA, DURUM_HATA);
    assert_eq!(durum(&mut cpu) & DURUM_TAMAM, 0);
    assert_eq!(cpu.wnic().durum_kodu(), 413, "Payload Too Large");
    assert_eq!(cpu.bellek_oku(MMIO_WNIC_UZUNLUK).unwrap(), 0);
    // Kismi aktarim olmamali: tampon dokunulmadan kalir.
    assert_eq!(cpu.ram_oku(HEDEF).unwrap(), 0, "tek sozcuk bile yazilmamali");
}

// --- 4. W^X ve sınır koruması ------------------------------------------------

#[test]
fn kod_alanina_izinsiz_aktarim_tuzak_verir() {
    let mut cpu = wnicli_cpu("t", &[("t", "AB")]);
    cpu.bellek_yaz(MMIO_WNIC_RAM_HEDEF, KOD_BITI | 0x1000)
        .unwrap();
    assert!(
        matches!(
            cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::WriteToCode,
                ..
            })
        ),
        "KOD_YAZMA_IZNI kapaliyken kod alanina DMA tuzak vermeli"
    );
    assert_eq!(cpu.ram_oku(KOD_BITI | 0x1000).unwrap(), 0, "aktarim yapilmadi");
}

#[test]
fn izin_acikken_kod_alanina_yazabilir() {
    // Ag kartinin DMA motoru disk ve blitter ile ayni korumayi paylasir.
    let mut cpu = wnicli_cpu("t", &[("t", "AB")]);
    cpu.bellek_yaz(MMIO_KOD_YAZMA_IZNI, 1).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_RAM_HEDEF, KOD_BITI | 0x1000)
        .unwrap();
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET).unwrap();
    assert_eq!(durum(&mut cpu) & DURUM_TAMAM, DURUM_TAMAM);
    assert_eq!(
        cpu.ram_oku(KOD_BITI | 0x1000).unwrap() & 0x7F,
        b'A' as u32
    );
}

#[test]
fn bellek_disina_aktarim_tuzak_verir() {
    // Disk yumusak hata veriyor, ag karti tuzak: cikarilabilir bir aygitin
    // okuma hatasi beklenen bir olaydir, DMA hedefinin bellek disina dusmesi
    // program hatasidir.
    let mut cpu = wnicli_cpu("t", &[("t", "AB")]);
    cpu.bellek_yaz(MMIO_WNIC_RAM_HEDEF, 0x3FFF_FFF0).unwrap();
    assert!(
        matches!(
            cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::OutOfRange,
                ..
            })
        ),
        "bellek disi hedef tuzak vermeli"
    );
}

#[test]
fn maske_roma_aktarim_tuzak_verir() {
    let mut cpu = wnicli_cpu("t", &[("t", "AB")]);
    cpu.bellek_yaz(MMIO_KOD_YAZMA_IZNI, 1).unwrap();
    cpu.bellek_yaz(
        MMIO_WNIC_RAM_HEDEF,
        crate::cevre::onyukleyici::ROM_TABANI,
    )
    .unwrap();
    assert!(matches!(
        cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET),
        Err(CpuTrap::MemoryFault {
            kind: FaultKind::WriteToCode,
            ..
        })
    ));
}

// --- IRQ4 --------------------------------------------------------------------

#[test]
fn irq4_izinliyken_tetiklenir() {
    let mut cpu = wnicli_cpu("t", &[("t", "AB")]);
    cpu.bellek_yaz(MMIO_WNIC_KONTROL, KONTROL_MOCK_MODU | KONTROL_IRQ4_IZIN)
        .unwrap();
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET).unwrap();
    assert_eq!(
        cpu.bekleyen_kesmeler & IRQ_AG,
        IRQ_AG,
        "IRQ4 (vektor 20) beklemede olmali"
    );

    // Hatada da tetiklenir.
    let mut cpu = wnicli_cpu("yok", &[("t", "AB")]);
    cpu.bellek_yaz(MMIO_WNIC_KONTROL, KONTROL_MOCK_MODU | KONTROL_IRQ4_IZIN)
        .unwrap();
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET).unwrap();
    assert_eq!(cpu.bekleyen_kesmeler & IRQ_AG, IRQ_AG);
}

#[test]
fn irq4_izin_yoksa_tetiklenmez() {
    let mut cpu = wnicli_cpu("t", &[("t", "AB")]);
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET).unwrap();
    assert_eq!(cpu.bekleyen_kesmeler & IRQ_AG, 0);
}

#[test]
fn irq4_vektoru_yirmidir() {
    assert_eq!(crate::cpu::VEKTOR_IRQ0 + 4, 20);
}
