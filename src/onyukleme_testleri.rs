//! Özerk açılışın (maske ROM + `ceky baslat`) uçtan uca testleri.
//!
//! Ana bilgisayarın belleğe hiçbir müdahalesi yoktur: her test yalnızca bir
//! disk imajı bağlar ve işlemciyi [`Cpu::onyukle`] ile ROM'dan serbest
//! bırakır. Kod bölgesini dolduran tek şey ROM'un DMA döngüsüdür.

#![cfg(test)]

use std::path::PathBuf;

use crate::cevre::onyukleyici::{rom, ROM_BOYU, ROM_TABANI};
use crate::cevre::vpu::{renk_kur, EKRAN_GENISLIK};
use crate::cevre::BAYRAK_OTOMATIK_BOOT;
use crate::cpu::Cpu;
use crate::dil::UretimAyarlari;
use crate::cekyfs_imaji::{imaj_uret, Dugum, FsHatasi};
use crate::ikili::Ikili;
use crate::{CalismaDurumu, CpuTrap, DiskAygiti, FaultKind, KOD_BITI};

/// Masaüstünün ikilisi: önyükleme imajının işletim sistemi.
fn masa_ikilisi() -> Ikili {
    let yollar = [
        PathBuf::from("kutuphane/grafik.flow"),
        PathBuf::from("ornekler/masa.flow"),
    ];
    let (montaj, _) = crate::dil::derle_dosyalari_ayarli(&yollar, UretimAyarlari::default())
        .expect("masa derlenmeli");
    crate::derleyici::derle(&montaj).expect("montaj derlenmeli")
}

/// Kabuğun altında koşan bir konuk program (kendi kod tabanında, `DON` ile
/// dönen).
fn konuk_ikilisi() -> Ikili {
    let yollar = [PathBuf::from("ornekler/collatz_opt.flow")];
    let ayarlar = UretimAyarlari {
        kod_tabani: 0x4000,
        altprogram: true,
        taban_pencere: 4,
        ..Default::default()
    };
    let (montaj, _) =
        crate::dil::derle_dosyalari_ayarli(&yollar, ayarlar).expect("konuk derlenmeli");
    crate::derleyici::derle(&montaj).expect("montaj derlenmeli")
}

/// Verilen kayıtlardan **parçalanmış** bir CekyFS diski üretir.
///
/// `delik = 1`: ayırıcı her ikinci sektörü atlar. Önyükleme programı buna
/// rağmen ardışık yerleşmelidir — maske ROM C-FAT'ı takip edemez, `lba + i`
/// diye okur.
fn diski_kur(programlar: &[(String, Ikili)], bayraklar: &[u32]) -> DiskAygiti {
    let mut kok = Dugum::dizin();
    for (i, (ad, ikili)) in programlar.iter().enumerate() {
        let onyukleme = bayraklar.get(i).copied().unwrap_or(0) & BAYRAK_OTOMATIK_BOOT != 0;
        kok = kok.ekle(
            ad,
            if onyukleme {
                Dugum::onyukleme(ikili.clone())
            } else {
                Dugum::program(ikili.clone())
            },
        );
    }
    let imaj = imaj_uret(&kok, 512, 1).expect("imaj uretilmeli");
    DiskAygiti::imajdan(&imaj.bayta_cevir()).expect("imaj okunmali")
}

/// `ceky baslat` ile aynı sıra: disk tak, ROM'dan serbest bırak.
fn makineyi_baslat(disk: Option<DiskAygiti>) -> Cpu {
    let mut cpu = Cpu::yeni();
    cpu.disk_tak(disk);
    cpu.onyukle();
    cpu
}

/// Önyüklenebilir sistem imajı: MASA açılış kaydı, COLLATZ konuk.
fn sistem_diski() -> DiskAygiti {
    diski_kur(
        &[
            ("MASA".to_string(), masa_ikilisi()),
            ("COLLATZ".to_string(), konuk_ikilisi()),
        ],
        &[BAYRAK_OTOMATIK_BOOT, 0],
    )
}

/// Maske ROM'undan çıkıp işletim sisteminin ilk komutuna varana kadar yürütür.
fn devretmeye_kadar(cpu: &mut Cpu) {
    for _ in 0..20_000 {
        cpu.adimi_calistir().expect("ROM tuzaksiz kosmali");
        if cpu.sk < ROM_TABANI {
            return;
        }
    }
    panic!("ROM denetimi devretmedi");
}

fn ekran_pikseli(cpu: &Cpu, x: u32, y: u32) -> u32 {
    let kare = cpu.tarama_karesi().expect("tarama alani gecerli");
    kare[(y * EKRAN_GENISLIK + x) as usize]
}

// --- 1. Disksiz başlatma tuzağı ----------------------------------------------

#[test]
fn disksiz_makine_onyukleme_cihazi_bulamaz() {
    let mut cpu = makineyi_baslat(None);
    assert_eq!(cpu.sk, ROM_TABANI, "RESET vektoru maske ROM'unu gosterir");

    let sonuc = cpu.calistir(1_000);
    assert!(
        matches!(sonuc, Err(CpuTrap::NoBootDevice)),
        "beklenen NoBootDevice, bulunan: {sonuc:?}"
    );
    // Hicbir kod yuklenmemis olmali.
    assert_eq!(cpu.ram_oku(KOD_BITI).unwrap(), 0, "kod bolgesi bos kalmali");
}

// --- 2. Önyükleme bayrağı olmayan disk ---------------------------------------

#[test]
fn bayraksiz_disk_onyuklenemez() {
    // Icinde program var, ama kayit 0'in OTOMATIK_BOOT biti kurulu degil.
    let disk = diski_kur(&[("MASA".to_string(), masa_ikilisi())], &[0]);
    let mut cpu = makineyi_baslat(Some(disk));

    let sonuc = cpu.calistir(1_000);
    assert!(
        matches!(sonuc, Err(CpuTrap::NonBootableDisk)),
        "beklenen NonBootableDisk, bulunan: {sonuc:?}"
    );
    // Sektor 0 okundu ama kod bolgesine tek sozcuk bile aktarilmadi.
    // Kanit: CekyFS sihirbaz imzasi tamponda (0x1000 + 16).
    assert_eq!(
        cpu.ram_oku(0x1010).unwrap(),
        crate::cevre::cekyfs::CEKYFS_SIHIRBAZ_DEGERI,
        "superblok tampona alinmali"
    );
    assert_eq!(cpu.ram_oku(KOD_BITI).unwrap(), 0, "kod bolgesi bos kalmali");
    assert!(!cpu.kod_yazma_izni(), "W^X kapisi hic acilmamali");
}

#[test]
fn onyukleme_kaydinin_girisi_kod_tabaninda_olmali() {
    // Maske ROM'u `ATLA 0` ile devreder ve kendini yamalayamaz; giris ofseti
    // sifir olmayan bir imaj uretim aninda reddedilir.
    let mut ikili = masa_ikilisi();
    ikili.giris = ikili.kod_tabani + 4;
    let kok = Dugum::dizin().ekle("MASA", Dugum::onyukleme(ikili));
    let sonuc = imaj_uret(&kok, 512, 0);
    assert!(
        matches!(sonuc, Err(FsHatasi::OnyuklemeGirisi { ofset: 4, .. })),
        "bulunan: {sonuc:?}"
    );
}

// --- 3. Kendi kendini ezmeme ve W^X bütünlüğü --------------------------------

#[test]
fn maske_rom_donanimda_yazilamaz() {
    let mut cpu = makineyi_baslat(Some(sistem_diski()));

    // Izin acikken bile ROM yazilamaz.
    cpu.bellek_yaz(crate::cevre::MMIO_KOD_YAZMA_IZNI, 1).unwrap();
    assert!(cpu.kod_yazma_izni());
    assert!(
        matches!(
            cpu.bellek_yaz(ROM_TABANI, 0),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::WriteToCode,
                ..
            })
        ),
        "KOD_YAZMA_IZNI acikken bile ROM yazilamamali"
    );
    // DMA da giremez.
    cpu.bellek_yaz(crate::cevre::MMIO_DISK_SEKTOR, 1).unwrap();
    cpu.bellek_yaz(crate::cevre::MMIO_DISK_RAM_HEDEF, ROM_TABANI)
        .unwrap();
    assert!(
        matches!(
            cpu.bellek_yaz(crate::cevre::MMIO_DISK_KOMUT, crate::cevre::DISK_KOMUT_OKU),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::WriteToCode,
                ..
            })
        ),
        "DMA motoru ROM'u ezememeli"
    );
    // Ana bilgisayarin yukleyicisi de.
    assert!(cpu.yukle(ROM_TABANI, &[0]).is_err(), "host yuklemesi de reddedilir");
    assert_eq!(cpu.ram_oku(ROM_TABANI).unwrap(), rom()[0], "ROM degismedi");
}

#[test]
fn onyukleme_bitince_wx_kilidi_geri_gelir() {
    let mut cpu = makineyi_baslat(Some(sistem_diski()));
    devretmeye_kadar(&mut cpu);

    let masa = masa_ikilisi();
    for (i, &sozcuk) in masa.kod.iter().enumerate().take(64) {
        assert_eq!(
            cpu.ram_oku(KOD_BITI + i as u32).unwrap(),
            sozcuk,
            "kod sozcugu {i} DMA ile yazilmali"
        );
    }
    // Veri gorüntüsü de gelmis olmali: arena ve cerceve isaretcileri.
    assert_eq!(
        cpu.ram_oku(crate::dil::kod_uretec::VERI_TABANI).unwrap(),
        crate::dil::kod_uretec::ARENA_BASLANGICI,
        "arena isaretcisi diskten gelmeli"
    );
    assert_eq!(
        cpu.ram_oku(crate::dil::kod_uretec::CERCEVE_PTR).unwrap(),
        crate::dil::kod_uretec::CERCEVE_TABANI,
        "cerceve isaretcisi diskten gelmeli"
    );

    assert!(!cpu.kod_yazma_izni(), "ROM kilidi devretmeden once kapatmali");
    assert!(
        matches!(
            cpu.bellek_yaz(KOD_BITI, 0),
            Err(CpuTrap::MemoryFault {
                kind: FaultKind::WriteToCode,
                ..
            })
        ),
        "devrettikten sonra kod alani yine korumali"
    );
}

#[test]
fn rom_pencereyi_bos_devreder() {
    let mut cpu = makineyi_baslat(Some(sistem_diski()));
    devretmeye_kadar(&mut cpu);
    assert_eq!(cpu.sk, KOD_BITI, "devretme kod tabanina olmali");
    assert_eq!(
        cpu.derinlik(),
        0,
        "birakilan her yuva isletim sisteminin yuvasindan calinir"
    );
}

// --- 4. Uçtan uca özerk masaüstü ---------------------------------------------

#[test]
fn ozerk_masaustu_kendini_diskten_acar() {
    let mut cpu = makineyi_baslat(Some(sistem_diski()));
    let durum = cpu.calistir(60_000_000).expect("acilis tuzaksiz olmali");
    assert!(
        matches!(durum, CalismaDurumu::Durdu(_)),
        "masaustu 300 kare sonra sonlanmali: {durum:?}"
    );

    // Ekranda konsol penceresi tam olarak cizilmis olmali. Koordinatlar
    // masa.flow'un yerlesimidir: terminal (120,70) 160x62.
    let murekkep = renk_kur(80, 90, 120, false);
    assert_eq!(
        ekran_pikseli(&cpu, 5, 5),
        renk_kur(60, 90, 150, false),
        "masaustu zemini"
    );
    assert_eq!(
        ekran_pikseli(&cpu, 200, 76),
        renk_kur(900, 400, 200, false),
        "terminalin baslik cubugu"
    );
    // '>' istemi (126, 114): ilk satirinda tek piksel.
    assert_eq!(ekran_pikseli(&cpu, 126, 114), murekkep, "'>' istemi");
    assert_ne!(ekran_pikseli(&cpu, 127, 114), murekkep, "'>' ici bos");
    // Yanip sonen imlec istemin sagindaki 4x6 blok.
    assert_eq!(ekran_pikseli(&cpu, 133, 116), murekkep, "metin imleci");
    // Acilis afisi ilk gecmis satirinda: 'C' ilk satiri `.###`.
    assert_ne!(ekran_pikseli(&cpu, 126, 86), murekkep, "'C' sol ustu bos");
    assert_eq!(ekran_pikseli(&cpu, 127, 86), murekkep, "'C' ust cizgisi");

    // Ozerk acilan makine ana bilgisayarin yukledigi makineyle ayni kareyi
    // uretmeli: ikisinin cerceve tamponu sozcuk sozcuk ayni olmali.
    let mut host = Cpu::yeni();
    host.ikiliyi_yukle(&masa_ikilisi()).expect("ikili yuklenmeli");
    host.calistir(60_000_000).expect("tuzaksiz");
    assert_eq!(
        cpu.tarama_karesi().expect("ozerk kare"),
        host.tarama_karesi().expect("host kare"),
        "ozerk acilis ile host aracili yukleme ayni kareyi uretmeli"
    );
}

#[test]
fn ozerk_masaustu_diskten_altprogram_kosturur() {
    // Ozerk acilan masaustu, ayni diskteki konugu `kos` ile calistirabilmeli:
    // ROM'un yukledigi cekirdek, kendi yukleyicisiyle birlikte calisiyor.
    let mut cpu = makineyi_baslat(Some(sistem_diski()));
    for glif in "kos COLLATZ\n".bytes() {
        cpu.klavye_tus_bas(glif as u32);
    }
    // Konuk oncelik sinifi 2'de, masaustu 0'da: yaslandirma konugu sekiz
    // donguden birinde siraya getiriyor ve `collatz_opt` kendi basina 2,13
    // milyon komut suruyor.
    for _ in 0..24_000_000 {
        if !cpu.calisiyor {
            break;
        }
        cpu.adimi_calistir().expect("tuzaksiz yurumeli");
    }

    // Konugun cercevesi: en uzun Collatz zinciri 1..500 icin 143'tur. Konuk
    // ayri bir gorev olarak kostugu icin `alloc`'u masaustunun arenasindan
    // degil kendi arenasindan (`masa.flow`: konuk_arena_tabani) yer alir.
    let f = cpu.ram_oku(0x3_7000).expect("konuk cercevesi");
    assert_eq!(f, 143, "altprogram gercekten kosmus olmali");
    assert!(cpu.calisiyor, "masaustu dongusu devam etmeli");
}

// --- Kök dizin kapasitesi ----------------------------------------------------

#[test]
fn kok_dizin_artik_dort_kayitla_sinirli_degil() {
    // Eski duz dizin sektor 0'a sigan dort kayitla siniriydi. CekyFS kok
    // dizini bir dosyadir: zincir uzadikca kayit sayisi da uzar.
    let ikili = konuk_ikilisi();
    let mut kok = Dugum::dizin();
    for i in 0..20 {
        kok = kok.ekle(&format!("P{i}"), Dugum::program(ikili.clone()));
    }
    let imaj = imaj_uret(&kok, 512, 0).expect("yirmi kayit sigmali");
    let g = crate::cevre::cekyfs::Imaj::yeni(&imaj.sozcukler);
    assert_eq!(g.kok().expect("kok").len(), 20);
    // Kok dizin birden fazla sektore yayildi.
    assert!(g.zincir(imaj.kok_sektor).expect("zincir").len() >= 3);
}

#[test]
fn rom_kod_bolgesinin_tepesinde_durur() {
    assert_eq!(ROM_TABANI, KOD_BITI | (0x1_0000 - ROM_BOYU as u32));
    // ROM sıradan kod olarak okunabilir ama belleğe hiç yazılmamıştır: taze
    // bir işlemcide bile ROM sözcükleri görünür.
    let cpu = Cpu::yeni();
    assert_eq!(cpu.ram_oku(ROM_TABANI).unwrap(), rom()[0]);
    assert_eq!(
        cpu.ram_oku(ROM_TABANI + ROM_BOYU as u32 - 1).unwrap(),
        rom()[ROM_BOYU - 1]
    );
}
