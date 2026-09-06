//! `kutuphane/grafik.flow` ve `ornekler/demo_grafik.flow` için uçtan uca testler.
//!
//! Boru hattının tamamı kurulur: `.flow` kaynağı derlenir, montaj ikiliye
//! çevrilir, öykünücü koşturulur ve çerçeve tamponu `@data`'dan okunarak
//! piksel piksel denetlenir. Pencere açılmaz; VPU'nun mantığı `grafik`
//! özelliğinden bağımsızdır.

#![cfg(test)]

use std::path::PathBuf;

use crate::cevre::vpu::{
    renk_kur, ARKA_TAMPON, EKRAN_GENISLIK, KARE_SOZCUK, ON_TAMPON,
};
use crate::cevre::{FARE_SOL, MMIO_VPU_FB_TABAN, MMIO_VPU_KARE_SAYAC};
use crate::cpu::Cpu;
use crate::dil::UretimAyarlari;

/// `grafik.flow` ile birlikte verilen gövdeyi derleyip koşturur.
///
/// Dönen işlemci üzerinden çerçeve tamponu okunabilir.
fn grafikli_kos(govde: &str, azami_adim: u64) -> Cpu {
    let program = format!("include \"kutuphane/grafik.flow\"\n\nentry main =>\n{govde}\n[: end :]\n");
    let gecici = std::env::temp_dir().join(format!(
        "ceky_grafik_{}_{}.flow",
        std::process::id(),
        govde.len()
    ));
    std::fs::write(&gecici, &program).expect("gecici kaynak yazilir");
    let sonuc = crate::dil::derle_dosyalari_ayarli(
        std::slice::from_ref(&gecici),
        UretimAyarlari::default(),
    );
    let _ = std::fs::remove_file(&gecici);
    let (montaj, _) = sonuc.unwrap_or_else(|h| panic!("derleme basarili olmali: {h}"));

    let ikili = crate::derleyici::derle(&montaj)
        .unwrap_or_else(|h| panic!("uretilen montaj derlenmeli: {h}"));
    let mut cpu = Cpu::yeni();
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
    cpu.calistir(azami_adim).expect("tuzaksiz bitmeli");
    cpu
}

/// Tampondaki `(x, y)` pikselini okur.
fn piksel_oku(cpu: &Cpu, tampon: u32, x: u32, y: u32) -> u32 {
    cpu.ram_oku(tampon + y * EKRAN_GENISLIK + x)
        .expect("tampon icinde")
}

// --- Renk modeli --------------------------------------------------------------

#[test]
fn renk_rgb_sartnamedeki_bit_duzenini_uretir() {
    // Kutuphanedeki renk_rgb, Rust tarafindaki renk_kur ile ayni sozcugu
    // vermelidir; iki uygulama birbirini dogrular.
    let cpu = grafikli_kos(
        "    renk_rgb(1000, 500, 50) ~> (cell a)\n    \
         0x10000 ~> cell t\n    \
         a ~> t[0]\n    \
         renk_katman(1023, 0, 0) ~> (cell b)\n    \
         b ~> t[1]",
        200_000,
    );
    assert_eq!(
        cpu.ram_oku(ON_TAMPON).unwrap(),
        renk_kur(1000, 500, 50, false)
    );
    assert_eq!(
        cpu.ram_oku(ON_TAMPON + 1).unwrap(),
        renk_kur(1023, 0, 0, true),
        "renk_katman bit 30'u kurmali"
    );
}

// --- Donanımsal temizleme -----------------------------------------------------

#[test]
fn ekran_temizle_tum_tamponu_boyar() {
    let cpu = grafikli_kos(
        "    renk_rgb(16, 32, 64) ~> (cell lacivert)\n    \
         ekran_temizle(0x22C00, lacivert)",
        200_000,
    );
    let lacivert = renk_kur(16, 32, 64, false);
    assert_eq!(piksel_oku(&cpu, ARKA_TAMPON, 0, 0), lacivert);
    assert_eq!(piksel_oku(&cpu, ARKA_TAMPON, 319, 239), lacivert);
    // On tampon dokunulmamis olmali.
    assert_eq!(piksel_oku(&cpu, ON_TAMPON, 0, 0), 0);
    assert_eq!(
        cpu.ram_oku(ARKA_TAMPON + KARE_SOZCUK as u32).unwrap(),
        0,
        "dolgu tampon sinirinda durmali"
    );
}

// --- Çizim --------------------------------------------------------------------

#[test]
fn kutu_doldur_dogru_dikdortgeni_boyar() {
    let cpu = grafikli_kos(
        "    renk_rgb(1000, 500, 50) ~> (cell turuncu)\n    \
         kutu_doldur(0x22C00, 110, 70, 100, 100, turuncu)",
        4_000_000,
    );
    let turuncu = renk_kur(1000, 500, 50, false);

    // Dort kose icerde.
    for (x, y) in [(110, 70), (209, 70), (110, 169), (209, 169)] {
        assert_eq!(
            piksel_oku(&cpu, ARKA_TAMPON, x, y),
            turuncu,
            "({x},{y}) kutunun icinde olmali"
        );
    }
    // Hemen disi bos.
    for (x, y) in [(109, 70), (210, 70), (110, 69), (110, 170)] {
        assert_eq!(
            piksel_oku(&cpu, ARKA_TAMPON, x, y),
            0,
            "({x},{y}) kutunun disinda olmali"
        );
    }
}

#[test]
fn piksel_ekran_disini_kirpar() {
    let cpu = grafikli_kos(
        "    renk_rgb(1023, 1023, 1023) ~> (cell beyaz)\n    \
         piksel(0x22C00, 5, 7, beyaz)\n    \
         piksel(0x22C00, 0 - 1, 7, beyaz)\n    \
         piksel(0x22C00, 320, 7, beyaz)\n    \
         piksel(0x22C00, 5, 240, beyaz)\n    \
         piksel(0x22C00, 5, 0 - 3, beyaz)",
        200_000,
    );
    let beyaz = renk_kur(1023, 1023, 1023, false);
    assert_eq!(piksel_oku(&cpu, ARKA_TAMPON, 5, 7), beyaz);
    // Kirpilan yazmalar hicbir yere dusmemeli: tamponda tek bir dolu sozcuk var.
    let dolu = (0..KARE_SOZCUK)
        .filter(|i| cpu.ram_oku(ARKA_TAMPON + *i as u32).unwrap() != 0)
        .count();
    assert_eq!(dolu, 1, "yalnizca gecerli piksel yazilmali");
}

#[test]
fn kutu_ekran_kenarinda_kirpilir() {
    // Sol ve sag kenardan tasan bir kutu; tasan kisim komsu satira sizmamali.
    let cpu = grafikli_kos(
        "    renk_rgb(1023, 0, 0) ~> (cell kirmizi)\n    \
         kutu_doldur(0x22C00, 0 - 10, 0 - 5, 30, 20, kirmizi)",
        2_000_000,
    );
    let kirmizi = renk_kur(1023, 0, 0, false);
    // y < 0 satirlari cizilmez; ilk gorunur satir y = 0.
    assert_eq!(piksel_oku(&cpu, ARKA_TAMPON, 0, 0), kirmizi);
    assert_eq!(piksel_oku(&cpu, ARKA_TAMPON, 19, 0), kirmizi);
    assert_eq!(piksel_oku(&cpu, ARKA_TAMPON, 20, 0), 0, "genislik kirpilmali");
    // Onceki satirin sonuna sizinti olmamali (satir 0 zaten ilk satir).
    assert_eq!(piksel_oku(&cpu, ARKA_TAMPON, 319, 14), 0);
    assert_eq!(piksel_oku(&cpu, ARKA_TAMPON, 0, 15), 0, "yukseklik kirpilmali");
}

// --- Çift tampon --------------------------------------------------------------

#[test]
fn kareyi_sun_tamponlari_takas_eder() {
    let mut cpu = grafikli_kos(
        "    vpu_ac()\n    \
         arka_tampon() ~> (cell t)\n    \
         renk_rgb(0, 1023, 0) ~> (cell yesil)\n    \
         ekran_temizle(t, yesil)\n    \
         kareyi_sun()",
        1_000_000,
    );
    // Baslangicta on tampon taraniyordu; takas sonrasi arka tampon tarani.
    assert_eq!(cpu.bellek_oku(MMIO_VPU_FB_TABAN).unwrap(), ARKA_TAMPON);
    // Cizim arka tampona gitmisti ve simdi ekranda.
    let kare = cpu.tarama_karesi().expect("tarama alani gecerli");
    assert!(kare.iter().all(|&p| p == renk_kur(0, 1023, 0, false)));
    // Bir sonraki cizim hedefi yeniden yer degistirdi.
    assert_eq!(cpu.vpu().arka_tampon(), ON_TAMPON);
    assert!(cpu.bellek_oku(MMIO_VPU_KARE_SAYAC).unwrap() >= 1);
}

// --- Gösterim programı --------------------------------------------------------

#[test]
fn demo_grafik_kareleri_cizip_sonlanir() {
    let yollar = [
        PathBuf::from("kutuphane/grafik.flow"),
        PathBuf::from("ornekler/demo_grafik.flow"),
    ];
    let (montaj, _) = crate::dil::derle_dosyalari_ayarli(&yollar, UretimAyarlari::default())
        .expect("demo derlenmeli");
    let ikili = crate::derleyici::derle(&montaj).expect("montaj derlenmeli");
    let mut cpu = Cpu::yeni();
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
    let durum = cpu.calistir(60_000_000).expect("tuzaksiz bitmeli");
    assert!(
        matches!(durum, crate::CalismaDurumu::Durdu(_)),
        "demo sonlanmali: {durum:?}"
    );

    // VPU acik ve kareler taranmis olmali.
    assert!(cpu.vpu().aktif);
    assert!(
        cpu.bellek_oku(MMIO_VPU_KARE_SAYAC).unwrap() > 100,
        "yuzden fazla kare taranmali"
    );

    // Son karede lacivert arka plan ve turuncu kutu bulunmali.
    let lacivert = renk_kur(16, 32, 64, false);
    let turuncu = renk_kur(1000, 500, 50, false);
    let kare = cpu.tarama_karesi().expect("tarama alani gecerli").to_vec();
    assert_eq!(kare.len(), KARE_SOZCUK);
    assert_eq!(kare[0], lacivert, "sol ust kose arka plan olmali");
    let turuncu_adet = kare.iter().filter(|&&p| p == turuncu).count();
    assert_eq!(turuncu_adet, 60 * 60, "60x60 kutu tam olarak cizilmeli");
    let lacivert_adet = kare.iter().filter(|&&p| p == lacivert).count();
    assert_eq!(
        turuncu_adet + lacivert_adet,
        KARE_SOZCUK,
        "karede baska renk olmamali"
    );
}


// --- Pencereli masaüstü (ornekler/masa.flow) ----------------------------------

/// Masaüstünün `@data` çalışma alanındaki alan ofsetleri.
const WS_Z: u32 = 64;
const WS_DURUM: u32 = 70;
const WS_AKTIF_PID: u32 = 71;
const WS_ESKI_TIK: u32 = 74;
/// Pencere kaydı adım aralığı.
const PENCERE_ADIM: u32 = 16;

/// Fare olayı: konum, düğme maskesi ve bu durumda koşturulacak komut sayısı.
struct FareAdimi {
    x: i64,
    y: i64,
    dugme: u32,
    komut: u64,
}

fn adim(x: i64, y: i64, dugme: u32, komut: u64) -> FareAdimi {
    FareAdimi { x, y, dugme, komut }
}

/// Masaüstünü verilen fare olaylarıyla koşturur.
///
/// Program 300 kare çizip sonlanır; buradaki adımların toplamı bunun altında
/// kaldığı sürece masaüstü hâlâ döngüdedir.
fn masa_kos(adimlar: &[FareAdimi]) -> Cpu {
    let yollar = [
        PathBuf::from("kutuphane/grafik.flow"),
        PathBuf::from("ornekler/masa.flow"),
    ];
    let (montaj, _) = crate::dil::derle_dosyalari_ayarli(&yollar, UretimAyarlari::default())
        .expect("masa derlenmeli");
    let ikili = crate::derleyici::derle(&montaj).expect("montaj derlenmeli");
    let mut cpu = Cpu::yeni();
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");

    for a in adimlar {
        cpu.fare_ayarla(a.x, a.y, a.dugme);
        for _ in 0..a.komut {
            if !cpu.calisiyor {
                break;
            }
            cpu.adimi_calistir().expect("tuzaksiz yurumeli");
        }
    }
    cpu
}

/// Çalışma alanının tabanı: `alloc ws[128]` arenadan alındığı için arena
/// işaretçisinden geriye sayılır; adres sabit yazılmaz.
fn ws_tabani(cpu: &Cpu) -> u32 {
    cpu.ram_oku(crate::dil::kod_uretec::VERI_TABANI).expect("arena") - 128
}

fn ws_oku(cpu: &Cpu, ofset: u32) -> u32 {
    cpu.ram_oku(ws_tabani(cpu) + ofset).expect("calisma alani")
}

/// Pencere kaydındaki alanı okur.
fn pencere_alani(cpu: &Cpu, id: u32, alan: u32) -> u32 {
    ws_oku(cpu, id * PENCERE_ADIM + alan)
}

/// Ekrandaki pikseli okur (VPU'nun taradığı tampondan).
fn ekran_pikseli(cpu: &Cpu, x: u32, y: u32) -> u32 {
    let kare = cpu.tarama_karesi().expect("tarama alani gecerli");
    kare[(y * EKRAN_GENISLIK + x) as usize]
}

/// İki kareden biraz fazlası: girdi kenar tetiklemesi güvenle görülür.
const KARE: u64 = 250_000;

#[test]
fn masa_iki_pencereyi_ust_uste_cizer() {
    let cpu = masa_kos(&[adim(300, 200, 0, KARE)]);
    let zemin = renk_kur(60, 90, 150, false);
    let govde0 = renk_kur(180, 200, 240, false);
    let govde1 = renk_kur(240, 220, 190, false);

    // Arka plan.
    assert_eq!(ekran_pikseli(&cpu, 5, 5), zemin, "masaustu zemini");
    // Pencere 0 (24,40 130x90) govdesi.
    assert_eq!(ekran_pikseli(&cpu, 60, 80), govde0, "pencere 0 govdesi");
    // Pencere 1 (150,110 140x100) govdesi.
    assert_eq!(ekran_pikseli(&cpu, 200, 160), govde1, "pencere 1 govdesi");

    // Ortusme bolgesi: pencere 1 odakta (Z=3) oldugu icin ustte olmali.
    assert_eq!(
        ekran_pikseli(&cpu, 152, 120),
        renk_kur(900, 400, 200, false),
        "ortusmede on pencerenin baslik cubugu gorunmeli"
    );
}

#[test]
fn masa_baslik_ve_kapatma_dugmesi_cizilir() {
    let cpu = masa_kos(&[adim(300, 200, 0, KARE)]);
    // Pencere 0 pasif: mat kursuni baslik.
    assert_eq!(
        ekran_pikseli(&cpu, 100, 45),
        renk_kur(360, 380, 420, false),
        "pasif pencerenin basligi mat olmali"
    );
    // Pencere 1 aktif: kendi baslik rengi.
    assert_eq!(
        ekran_pikseli(&cpu, 200, 115),
        renk_kur(900, 400, 200, false),
        "aktif pencerenin basligi parlak olmali"
    );
    // Kapatma dugmesi: baslik cubugunun saginda 8x8 kirmizi.
    let kirmizi = renk_kur(950, 200, 180, false);
    assert_eq!(ekran_pikseli(&cpu, 24 + 130 - 6, 40 + 5), kirmizi, "kapatma dugmesi");

    // Baslik glifleri: baslik cubugunda beyaz piksel bulunmali.
    let beyaz = renk_kur(1000, 1000, 1000, false);
    // 'K' glifinin ilk satiri `#..#`: 27 dolu, 28-29 bos, 30 dolu.
    // Bos pikselleri de sinamak sart -- dolu blok basan bir hata da beyaz
    // piksel uretir ve yalnizca "beyaz var mi" sorusu onu yakalamaz.
    assert_eq!(ekran_pikseli(&cpu, 27, 43), beyaz, "'K' sol dikey cizgisi");
    assert_eq!(ekran_pikseli(&cpu, 30, 43), beyaz, "'K' sag ust kolu");
    assert_ne!(ekran_pikseli(&cpu, 28, 43), beyaz, "glif ici bos kalmali");
    assert_ne!(ekran_pikseli(&cpu, 29, 43), beyaz, "glif ici bos kalmali");
}

#[test]
fn masa_imleci_katman_bitiyle_cizer() {
    let cpu = masa_kos(&[adim(200, 60, 0, KARE)]);
    let imlec = ekran_pikseli(&cpu, 200, 60);
    assert_eq!(
        imlec & (1 << 30),
        1 << 30,
        "imlec pikselleri katman bitini tasimali"
    );
    // Okun sol ust kosesi dolu, sagi bos.
    assert_ne!(ekran_pikseli(&cpu, 200, 60) & 0x3FF_FFFF, 0);
    assert_eq!(ekran_pikseli(&cpu, 204, 60) & (1 << 30), 0, "ilk satir tek piksel");
}

#[test]
fn masa_baslik_tiklamasi_pencereyi_surukler() {
    // Pencere 1'in baslik cubugu (150,110)-(290,122); (200,115) guvenli.
    let cpu = masa_kos(&[
        adim(200, 115, 0, KARE),      // basmadan once
        adim(200, 115, FARE_SOL, KARE), // bas: surukleme baslar
        adim(230, 145, FARE_SOL, KARE), // 30 piksel sag-asagi tasi
    ]);
    assert_eq!(ws_oku(&cpu, WS_DURUM), 1, "surukleme durumu acik olmali");
    assert_eq!(ws_oku(&cpu, WS_AKTIF_PID), 1, "surüklenen pencere 1");
    assert_eq!(pencere_alani(&cpu, 1, 1), 180, "X 150 + 30 olmali");
    assert_eq!(pencere_alani(&cpu, 1, 2), 140, "Y 110 + 30 olmali");

    // Birakinca durum bosta.
    let cpu = masa_kos(&[
        adim(200, 115, 0, KARE),
        adim(200, 115, FARE_SOL, KARE),
        adim(230, 145, FARE_SOL, KARE),
        adim(230, 145, 0, KARE),
    ]);
    assert_eq!(ws_oku(&cpu, WS_DURUM), 0, "birakinca surukleme bitmeli");
    assert_eq!(pencere_alani(&cpu, 1, 1), 180, "konum korunmali");
}

#[test]
fn masa_govde_tiklamasi_one_alir_ama_suruklemez() {
    // Pencere 0'in govdesi (baslik cubugunun altinda): (60, 80).
    let cpu = masa_kos(&[
        adim(60, 80, 0, KARE),
        adim(60, 80, FARE_SOL, KARE),
    ]);
    assert_eq!(ws_oku(&cpu, WS_DURUM), 0, "govde tiklamasi surukleme baslatmaz");
    assert_eq!(ws_oku(&cpu, WS_Z + 3), 0, "tiklanan pencere one gelmeli");
    // Konum degismemis olmali.
    assert_eq!(pencere_alani(&cpu, 0, 1), 24);
    assert_eq!(pencere_alani(&cpu, 0, 2), 40);
}

#[test]
fn masa_kapatma_dugmesi_pencereyi_kapatir() {
    // Pencere 1'in kapatma dugmesi: x >= 150 + 140 - 12 = 278, baslik cubugunda.
    let cpu = masa_kos(&[
        adim(284, 115, 0, KARE),
        adim(284, 115, FARE_SOL, KARE),
    ]);
    assert_eq!(pencere_alani(&cpu, 1, 0), 0, "pencere kapanmali");
    assert_eq!(ws_oku(&cpu, WS_DURUM), 0, "kapatma surukleme baslatmaz");

    // Kapali pencere artik cizilmez: yerinde zemin olmali.
    assert_eq!(
        ekran_pikseli(&cpu, 200, 160),
        renk_kur(60, 90, 150, false),
        "kapali pencerenin yeri zemin olmali"
    );
}

#[test]
fn masa_z_sirasi_odakla_guncellenir() {
    // Baslangicta z_sirasi_one_al(ws, 1) cagrildi: [0, 2, 3, 1].
    let cpu = masa_kos(&[adim(300, 200, 0, KARE)]);
    assert_eq!(ws_oku(&cpu, WS_Z + 3), 1, "acilista pencere 1 odakta");

    // Pencere 0'in govdesine tiklaninca o one gelir, digerleri kayar.
    let cpu = masa_kos(&[
        adim(60, 80, 0, KARE),
        adim(60, 80, FARE_SOL, KARE),
    ]);
    assert_eq!(ws_oku(&cpu, WS_Z + 3), 0, "tiklanan pencere en one");
    assert_eq!(ws_oku(&cpu, WS_Z + 2), 1, "onceki odak bir geriye kayar");
    // Tablo hâlâ dort ayri kimlik tasimali.
    let mut kimlikler: Vec<u32> = (0..4).map(|z| ws_oku(&cpu, WS_Z + z)).collect();
    kimlikler.sort_unstable();
    assert_eq!(kimlikler, vec![0, 1, 2, 3], "Z tablosu izin kaybetmemeli");
}

#[test]
fn masa_tiklama_kenar_tetiklemeli() {
    // Dugme basili tutuldugunda ikinci kare yeni bir tiklama saymamalidir:
    // ilk tiklama pencere 0'i one alir, sonrasinda odak degismez.
    let cpu = masa_kos(&[
        adim(60, 80, 0, KARE),
        adim(60, 80, FARE_SOL, KARE),
        adim(200, 160, FARE_SOL, KARE), // basili tutarak pencere 1'in uzerine git
    ]);
    assert_eq!(
        ws_oku(&cpu, WS_Z + 3),
        0,
        "basili tutmak yeni tiklama saymamali"
    );
    assert_eq!(ws_oku(&cpu, WS_ESKI_TIK), 1, "onceki tik biti korunur");
}

