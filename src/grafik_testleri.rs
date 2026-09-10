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
use crate::ikili::Ikili;
use crate::cevre::wnic::AgTasiyici;
use crate::DiskAygiti;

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
const WS_Z: u32 = 128;
const WS_DURUM: u32 = 134;
const WS_AKTIF_PID: u32 = 135;
const WS_ESKI_TIK: u32 = 138;
/// Pencere kaydı adım aralığı.
const PENCERE_ADIM: u32 = 32;

/// Girdi olayı: fare durumu, kuyruğa itilecek tuşlar ve koşturulacak komut
/// sayısı.
struct FareAdimi {
    x: i64,
    y: i64,
    dugme: u32,
    tuslar: &'static str,
    komut: u64,
}

fn adim(x: i64, y: i64, dugme: u32, komut: u64) -> FareAdimi {
    FareAdimi {
        x,
        y,
        dugme,
        tuslar: "",
        komut,
    }
}

/// Fareye dokunmadan tuş gönderen adım.
fn tus_adimi(tuslar: &'static str, komut: u64) -> FareAdimi {
    FareAdimi {
        x: 300,
        y: 200,
        dugme: 0,
        tuslar,
        komut,
    }
}

/// Masaüstünü verilen fare olaylarıyla koşturur.
///
/// Program 300 kare çizip sonlanır; buradaki adımların toplamı bunun altında
/// kaldığı sürece masaüstü hâlâ döngüdedir.
fn masa_kos(adimlar: &[FareAdimi]) -> Cpu {
    masa_kos_diskli(adimlar, None)
}

/// Masaüstünü, isteğe bağlı bir sanal disk takılıyken koşturur.
fn masa_kos_diskli(adimlar: &[FareAdimi], disk: Option<DiskAygiti>) -> Cpu {
    masa_kos_tam(adimlar, disk, &[])
}

/// Masaüstünü gerçek soket sürücüsü takılıyken koşturur.
fn masa_kos_tasiyicili(adimlar: &[FareAdimi], tasiyici: Box<dyn AgTasiyici>) -> Cpu {
    masa_kur_kos(adimlar, None, &[], Some(tasiyici))
}

/// Masaüstünü disk ve ağ mock tablosuyla birlikte koşturur.
///
/// `mocklar` boş değilse ağ kartı mock moduna alınır. Politikayı makineyi
/// kuran taraf belirler: `masa.flow` `WNIC_KONTROL`'e hiç dokunmaz.
fn masa_kos_tam(
    adimlar: &[FareAdimi],
    disk: Option<DiskAygiti>,
    mocklar: &[(&str, &str)],
) -> Cpu {
    masa_kur_kos(adimlar, disk, mocklar, None)
}

fn masa_kur_kos(
    adimlar: &[FareAdimi],
    disk: Option<DiskAygiti>,
    mocklar: &[(&str, &str)],
    tasiyici: Option<Box<dyn AgTasiyici>>,
) -> Cpu {
    let yollar = [
        PathBuf::from("kutuphane/grafik.flow"),
        PathBuf::from("ornekler/masa.flow"),
    ];
    let (montaj, _) = crate::dil::derle_dosyalari_ayarli(&yollar, UretimAyarlari::default())
        .expect("masa derlenmeli");
    let ikili = crate::derleyici::derle(&montaj).expect("montaj derlenmeli");
    let mut cpu = Cpu::yeni();
    cpu.disk_tak(disk);
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
    if !mocklar.is_empty() {
        for (url, govde) in mocklar {
            cpu.wnic_mock_ekle(url, govde);
        }
        cpu.bellek_yaz(
            crate::cevre::MMIO_WNIC_KONTROL,
            crate::cevre::wnic::KONTROL_MOCK_MODU,
        )
        .expect("mock modu");
    }
    if tasiyici.is_some() {
        cpu.ag_tasiyici_tak(tasiyici);
    }

    for a in adimlar {
        cpu.fare_ayarla(a.x, a.y, a.dugme);
        for glif in a.tuslar.bytes() {
            cpu.klavye_tus_bas(glif as u32);
        }
        for _ in 0..a.komut {
            if !cpu.calisiyor {
                break;
            }
            cpu.adimi_calistir().expect("tuzaksiz yurumeli");
        }
    }
    cpu
}

/// Çalışma alanının tabanı: `alloc ws[272]` arenadan alındığı için arena
/// işaretçisinden geriye sayılır; adres sabit yazılmaz.
///
/// Arena işaretçisi koşu sırasında ilerleyebilir (diskten yüklenen bir
/// altprogram kendi `alloc`'unu yapar), bu yüzden başlangıç değerinden
/// hesaplanır: `ws` masaüstünün ilk ve tek tahsisidir.
fn ws_tabani(_cpu: &Cpu) -> u32 {
    crate::dil::kod_uretec::ARENA_BASLANGICI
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

/// Dört kare: girdi kenar tetiklemesi güvenle görülür (kare ≈ 100 bin komut).
const KARE: u64 = 400_000;

// Pencere geometrisi (`masa_baslat`); testler koordinatı elle yazmak yerine
// buradan türetir.
//   0 "EDIT"   canlı kod düzenleyici, (20, 30) 130x60
//   1 "KONSOL" terminal,             (120, 70) 160x62 -- açılışta odakta
const W0_X: u32 = 20;
const W0_Y: u32 = 30;
const W0_W: u32 = 130;
const W1_X: u32 = 120;
const W1_Y: u32 = 70;
const W1_W: u32 = 160;

/// Terminalin istemci alanı: geçmiş satırları +16/+24/+32, ayraç +40, istem +44.
const KONSOL_SATIR3_Y: u32 = W1_Y + 32;
const KONSOL_AYRAC_Y: u32 = W1_Y + 40;
const KONSOL_ISTEM_Y: u32 = W1_Y + 44;
/// İstem simgesinin ve geçmiş satırların sol kenarı; aktif girdi 6 piksel sağında.
const KONSOL_X: u32 = W1_X + 6;
const KONSOL_GIRDI_X: u32 = W1_X + 12;

#[test]
fn masa_iki_pencereyi_ust_uste_cizer() {
    let cpu = masa_kos(&[adim(300, 200, 0, KARE)]);
    let zemin = renk_kur(60, 90, 150, false);
    let govde = renk_kur(180, 200, 240, false);

    // Arka plan.
    assert_eq!(ekran_pikseli(&cpu, 5, 5), zemin, "masaustu zemini");
    // Iki pencerenin de govdesi (ikisi de ayni baslangic temasini kullanir).
    assert_eq!(ekran_pikseli(&cpu, 60, 60), govde, "pencere 0 govdesi");
    assert_eq!(ekran_pikseli(&cpu, 200, 128), govde, "pencere 1 govdesi");

    // Ortusme bolgesi (x 120..149, y 70..89): terminal odakta (Z=3) oldugu
    // icin ustte olmali; altta kalsaydi burada pencere 0'in govdesi gorunurdu.
    assert_eq!(
        ekran_pikseli(&cpu, 147, 79),
        renk_kur(900, 400, 200, false),
        "ortusmede on pencerenin baslik cubugu gorunmeli"
    );
}

#[test]
fn masa_baslik_ve_kapatma_dugmesi_cizilir() {
    let cpu = masa_kos(&[adim(300, 200, 0, KARE)]);
    // Pencere 0 pasif: mat kursuni baslik.
    assert_eq!(
        ekran_pikseli(&cpu, 100, W0_Y + 6),
        renk_kur(360, 380, 420, false),
        "pasif pencerenin basligi mat olmali"
    );
    // Terminal aktif: kendi baslik rengi.
    assert_eq!(
        ekran_pikseli(&cpu, 200, W1_Y + 6),
        renk_kur(900, 400, 200, false),
        "aktif pencerenin basligi parlak olmali"
    );
    // Kapatma dugmesi: baslik cubugunun saginda 8x8 kirmizi.
    let kirmizi = renk_kur(950, 200, 180, false);
    assert_eq!(
        ekran_pikseli(&cpu, W0_X + W0_W - 6, W0_Y + 5),
        kirmizi,
        "kapatma dugmesi"
    );

    // Baslik glifleri: "EDIT" -- 'E' ilk satiri `####`, ikinci satiri `#...`.
    // Bos pikselleri de sinamak sart: dolu blok basan bir hata da beyaz piksel
    // uretir ve yalnizca "beyaz var mi" sorusu onu yakalamaz.
    let beyaz = renk_kur(1000, 1000, 1000, false);
    assert_eq!(ekran_pikseli(&cpu, W0_X + 3, W0_Y + 3), beyaz, "'E' ust cizgisi");
    assert_eq!(ekran_pikseli(&cpu, W0_X + 6, W0_Y + 3), beyaz, "'E' ust cizgisi");
    assert_eq!(ekran_pikseli(&cpu, W0_X + 3, W0_Y + 4), beyaz, "'E' sol dikeyi");
    assert_ne!(ekran_pikseli(&cpu, W0_X + 5, W0_Y + 4), beyaz, "glif ici bos kalmali");
    assert_ne!(ekran_pikseli(&cpu, W0_X + 6, W0_Y + 4), beyaz, "glif ici bos kalmali");

    // Duzenleyicinin [>] kos dugmesi kapatma dugmesinin solunda, yesil.
    assert_eq!(
        ekran_pikseli(&cpu, W0_X + 130 - 18, W0_Y + 5),
        renk_kur(200, 850, 300, false),
        "kos dugmesi"
    );
}

#[test]
fn masa_imleci_katman_bitiyle_cizer() {
    let cpu = masa_kos(&[adim(200, 20, 0, KARE)]);
    let imlec = ekran_pikseli(&cpu, 200, 20);
    assert_eq!(
        imlec & (1 << 30),
        1 << 30,
        "imlec pikselleri katman bitini tasimali"
    );
    // Okun sol ust kosesi dolu, sagi bos.
    assert_ne!(ekran_pikseli(&cpu, 200, 20) & 0x3FF_FFFF, 0);
    assert_eq!(ekran_pikseli(&cpu, 204, 20) & (1 << 30), 0, "ilk satir tek piksel");
}

#[test]
fn masa_baslik_tiklamasi_pencereyi_surukler() {
    // Terminalin baslik cubugu (120,70)-(280,82); (200,76) guvenli.
    let cpu = masa_kos(&[
        adim(200, 76, 0, KARE),        // basmadan once
        adim(200, 76, FARE_SOL, KARE), // bas: surukleme baslar
        adim(230, 96, FARE_SOL, KARE), // 30 sag, 20 asagi tasi
    ]);
    assert_eq!(ws_oku(&cpu, WS_DURUM), 1, "surukleme durumu acik olmali");
    assert_eq!(ws_oku(&cpu, WS_AKTIF_PID), 1, "suruklenen pencere 1");
    assert_eq!(pencere_alani(&cpu, 1, 1), W1_X + 30, "X 30 piksel kaymali");
    assert_eq!(pencere_alani(&cpu, 1, 2), W1_Y + 20, "Y 20 piksel kaymali");

    // Birakinca durum bosta.
    let cpu = masa_kos(&[
        adim(200, 76, 0, KARE),
        adim(200, 76, FARE_SOL, KARE),
        adim(230, 96, FARE_SOL, KARE),
        adim(230, 96, 0, KARE),
    ]);
    assert_eq!(ws_oku(&cpu, WS_DURUM), 0, "birakinca surukleme bitmeli");
    assert_eq!(pencere_alani(&cpu, 1, 1), W1_X + 30, "konum korunmali");
}

#[test]
fn masa_govde_tiklamasi_one_alir_ama_suruklemez() {
    // Pencere 0'in govdesi (baslik cubugunun altinda): (60, 60).
    let cpu = masa_kos(&[adim(60, 60, 0, KARE), adim(60, 60, FARE_SOL, KARE)]);
    assert_eq!(ws_oku(&cpu, WS_DURUM), 0, "govde tiklamasi surukleme baslatmaz");
    assert_eq!(ws_oku(&cpu, WS_Z + 3), 0, "tiklanan pencere one gelmeli");
    // Konum degismemis olmali.
    assert_eq!(pencere_alani(&cpu, 0, 1), W0_X);
    assert_eq!(pencere_alani(&cpu, 0, 2), W0_Y);
}

#[test]
fn masa_kapatma_dugmesi_pencereyi_kapatir() {
    // Terminalin kapatma dugmesi: x >= 120 + 160 - 12 = 268, baslik cubugunda.
    let cpu = masa_kos(&[adim(274, 76, 0, KARE), adim(274, 76, FARE_SOL, KARE)]);
    assert_eq!(pencere_alani(&cpu, 1, 0), 0, "pencere kapanmali");
    assert_eq!(ws_oku(&cpu, WS_DURUM), 0, "kapatma surukleme baslatmaz");

    // Kapali pencere artik cizilmez: yerinde zemin olmali.
    assert_eq!(
        ekran_pikseli(&cpu, 200, 128),
        renk_kur(60, 90, 150, false),
        "kapali pencerenin yeri zemin olmali"
    );
}

#[test]
fn masa_z_sirasi_odakla_guncellenir() {
    // Baslangicta terminal odaga alinir: [0, 2, 3, 1].
    let cpu = masa_kos(&[adim(300, 200, 0, KARE)]);
    assert_eq!(ws_oku(&cpu, WS_Z + 3), 1, "acilista terminal odakta");

    // Pencere 0'in govdesine tiklaninca o one gelir, digerleri kayar.
    let cpu = masa_kos(&[adim(60, 60, 0, KARE), adim(60, 60, FARE_SOL, KARE)]);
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
        adim(60, 60, 0, KARE),
        adim(60, 60, FARE_SOL, KARE),
        adim(200, 128, FARE_SOL, KARE), // basili tutarak terminalin uzerine git
    ]);
    assert_eq!(
        ws_oku(&cpu, WS_Z + 3),
        0,
        "basili tutmak yeni tiklama saymamali"
    );
    assert_eq!(ws_oku(&cpu, WS_ESKI_TIK), 1, "onceki tik biti korunur");
}

// --- Klavye, istemci metni ve terminal ----------------------------------------

/// Pencere kaydındaki metin alanları.
const WS_GIRDI_UZUNLUK: u32 = 9;
const WS_GIRDI_PACK: u32 = 10;
const WS_IMLEC_SAYAC: u32 = 15;
/// Pencerenin istemci kipi: 0 boş, 1 terminal, 2 düzenleyici.
const WS_KIP: u32 = 16;
/// Düzenleyici alanları.
const WS_AKTIF_SATIR: u32 = 9;
const WS_IMLEC_SUTUN: u32 = 10;
const WS_SATIR_BOYU: u32 = 11;
const WS_DURUM_KODU: u32 = 31;
/// Düzenleyicinin kod tamponu: 4 satır × 5 sözcük, pencereden bağımsız.
const WS_KOD_TAMPONU: u32 = 272;
const WS_SATIR1: u32 = 17;
const WS_SATIR2: u32 = 22;
const WS_SATIR3: u32 = 27;
/// Gövde rengi: `renk` komutu bunu döndürür.
const WS_GOVDE_RENK: u32 = 6;

/// Paketli sözcükleri metne çözer (glif *i*, `(i%4)*7` bitinden başlar).
fn paketi_coz(cpu: &Cpu, id: u32, taban: u32, uzunluk: u32) -> String {
    let mut metin = String::new();
    for i in 0..uzunluk {
        let sozcuk = pencere_alani(cpu, id, taban + i / 4);
        let glif = (sozcuk >> ((i % 4) * 7)) & 0x7F;
        metin.push(if glif == 0 { '\0' } else { glif as u8 as char });
    }
    metin
}

/// Pencerenin aktif girdi satırı.
fn istemci_metni(cpu: &Cpu, id: u32) -> String {
    let uzunluk = pencere_alani(cpu, id, WS_GIRDI_UZUNLUK);
    paketi_coz(cpu, id, WS_GIRDI_PACK, uzunluk)
}

/// Konsolun beş sözcüklük (20 glif) geçmiş satırı; sondaki boşlar atılır.
fn satir_metni(cpu: &Cpu, id: u32, taban: u32) -> String {
    paketi_coz(cpu, id, taban, 20)
        .trim_end_matches('\0')
        .to_string()
}

#[test]
fn masa_odakli_pencereye_metin_yazar() {
    // Açılışta terminal odakta.
    let cpu = masa_kos(&[tus_adimi("CEKY", KARE)]);
    assert_eq!(pencere_alani(&cpu, 1, WS_GIRDI_UZUNLUK), 4);
    assert_eq!(istemci_metni(&cpu, 1), "CEKY");
    assert_eq!(
        pencere_alani(&cpu, 0, WS_GIRDI_UZUNLUK),
        0,
        "odakta olmayan pencere yazi almamali"
    );

    // Metin istem satirina cizilmis olmali: 'C' glifinin ilk satiri `.###`.
    let murekkep = renk_kur(80, 90, 120, false);
    assert_ne!(
        ekran_pikseli(&cpu, KONSOL_GIRDI_X, KONSOL_ISTEM_Y),
        murekkep,
        "'C' sol ustu bos kalmali"
    );
    assert_eq!(
        ekran_pikseli(&cpu, KONSOL_GIRDI_X + 1, KONSOL_ISTEM_Y),
        murekkep,
        "'C' ust cizgisi"
    );
}

#[test]
fn masa_geri_silme_son_glifi_kaldirir() {
    let cpu = masa_kos(&[tus_adimi("ABC", KARE), tus_adimi("\u{8}", KARE)]);
    assert_eq!(pencere_alani(&cpu, 1, WS_GIRDI_UZUNLUK), 2);
    assert_eq!(istemci_metni(&cpu, 1), "AB");
    // Bosalan glif yuvasi gercekten temizlenmeli: uzunlugu elle uzatmak eski
    // glifi geri getirmemeli.
    let sozcuk = pencere_alani(&cpu, 1, WS_GIRDI_PACK);
    assert_eq!((sozcuk >> 14) & 0x7F, 0, "silinen glif yuvasi sifirlanmali");

    // Bos metinde geri silme zararsizdir.
    let cpu = masa_kos(&[tus_adimi("\u{8}\u{8}", KARE)]);
    assert_eq!(pencere_alani(&cpu, 1, WS_GIRDI_UZUNLUK), 0);
}

#[test]
fn masa_metin_yirmi_glifte_durur() {
    // 20 sinirindan sonrasi sessizce dusmeli; kuyruk 16 sozcuk oldugu icin
    // tuslar iki adima bolunur.
    let cpu = masa_kos(&[
        tus_adimi("ABCDEFGHIJKLMNOP", KARE),
        tus_adimi("QRSTUVWX", KARE),
    ]);
    assert_eq!(pencere_alani(&cpu, 1, WS_GIRDI_UZUNLUK), 20);
    assert_eq!(istemci_metni(&cpu, 1), "ABCDEFGHIJKLMNOPQRST");
}

#[test]
fn masa_yazi_odagi_izler() {
    // Once odaktaki terminale yaz, sonra duzenleyicinin govdesine tikla ve
    // yeni tuslarin ona gittigini dogrula.
    let cpu = masa_kos(&[
        tus_adimi("AB", KARE),
        adim(60, 60, 0, KARE),
        adim(60, 60, FARE_SOL, KARE),
        adim(60, 60, 0, KARE),
        tus_adimi("CD", KARE),
    ]);
    assert_eq!(ws_oku(&cpu, WS_Z + 3), 0, "tiklanan pencere odaga gelmeli");
    assert_eq!(istemci_metni(&cpu, 1), "AB", "terminalin metni korunmali");
    assert_eq!(
        &duzenleyici_satiri(&cpu, 0)[..2],
        "CD",
        "yeni tuslar duzenleyiciye gitmeli"
    );
}

#[test]
fn masa_kapali_pencereye_yazilamaz() {
    // Terminali kapat; odak onda kalsa bile tus yazilmamali.
    let cpu = masa_kos(&[
        adim(274, 76, 0, KARE),
        adim(274, 76, FARE_SOL, KARE),
        tus_adimi("XY", KARE),
    ]);
    assert_eq!(pencere_alani(&cpu, 1, 0), 0, "pencere kapali olmali");
    assert_eq!(pencere_alani(&cpu, 1, WS_GIRDI_UZUNLUK), 0);
}

#[test]
fn masa_metin_imleci_odakta_yanip_soner() {
    let murekkep = renk_kur(80, 90, 120, false);
    // "CEKY" sonrasi imlec x = KONSOL_GIRDI_X + 4*5, y = istem satiri.
    let imlec_x = KONSOL_GIRDI_X + 20;
    let cpu = masa_kos(&[tus_adimi("CEKY", KARE)]);
    assert!(
        pencere_alani(&cpu, 1, WS_IMLEC_SAYAC) < 10,
        "ilk on karede imlec gorunur olmali"
    );
    assert_eq!(
        ekran_pikseli(&cpu, imlec_x + 1, KONSOL_ISTEM_Y + 2),
        murekkep,
        "imlec blogu cizilmeli"
    );

    // Sayac onu gectiginde imlec soner.
    let cpu = masa_kos(&[tus_adimi("CEKY", KARE), adim(300, 200, 0, KARE * 4)]);
    let sayac = pencere_alani(&cpu, 1, WS_IMLEC_SAYAC);
    let gorunur = ekran_pikseli(&cpu, imlec_x + 1, KONSOL_ISTEM_Y + 2) == murekkep;
    assert_eq!(
        gorunur,
        (sayac / 10).is_multiple_of(2),
        "imlec sayaca gore yanip sonmeli (sayac {sayac})"
    );

    // Odakta olmayan pencerede imlec cizilmez.
    assert_ne!(
        ekran_pikseli(&cpu, W0_X + 7, W0_Y + 20),
        murekkep,
        "pasif pencerede imlec olmamali"
    );
}

// --- Mini terminal (REPL) -----------------------------------------------------

#[test]
fn masa_konsol_acilis_afisi_gosterir() {
    let cpu = masa_kos(&[adim(300, 200, 0, KARE)]);
    assert_eq!(
        pencere_alani(&cpu, 1, WS_KIP),
        1,
        "pencere 1 konsol kipinde olmali"
    );
    assert_eq!(
        pencere_alani(&cpu, 0, WS_KIP),
        2,
        "pencere 0 duzenleyici kipinde olmali"
    );
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR1), "CEKY-OS MINI REPL");
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR2), "");
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "");

    // Afis ekrana da basilmali: 'C' ilk satiri `.###`.
    let murekkep = renk_kur(80, 90, 120, false);
    assert_ne!(
        ekran_pikseli(&cpu, KONSOL_X, W1_Y + 16),
        murekkep,
        "'C' sol ustu bos kalmali"
    );
    assert_eq!(
        ekran_pikseli(&cpu, KONSOL_X + 1, W1_Y + 16),
        murekkep,
        "'C' ust cizgisi"
    );
}

#[test]
fn masa_konsol_enter_komutu_yankilar_ve_kaydirir() {
    // Taninmayan komut: girdi once yankilanir, sonra "BILINMEYEN" alta yazilir
    // ve yanki bir satir yukari kayar.
    let cpu = masa_kos(&[tus_adimi("TEST\n", KARE)]);
    assert_eq!(
        pencere_alani(&cpu, 1, WS_GIRDI_UZUNLUK),
        0,
        "Enter girdi satirini temizler"
    );
    assert_eq!(istemci_metni(&cpu, 1), "");
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR2), "TEST", "komut yankisi");
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "BILINMEYEN");
    assert_eq!(
        satir_metni(&cpu, 1, WS_SATIR1),
        "",
        "iki kaydirmada acilis afisi disari cikmali"
    );
}

#[test]
fn masa_konsol_bos_girdide_enter_yoksayilir() {
    let cpu = masa_kos(&[tus_adimi("\n\n", KARE)]);
    assert_eq!(
        satir_metni(&cpu, 1, WS_SATIR1),
        "CEKY-OS MINI REPL",
        "bos Enter gecmisi kaydirmamali"
    );
    assert_eq!(pencere_alani(&cpu, 1, WS_GIRDI_UZUNLUK), 0);
}

#[test]
fn masa_konsol_yard_komutu_komut_listesini_basar() {
    // Alti komut 20 glife sigmadigi icin yardim iki satira yayilir; yanki
    // ustteki satira cikar.
    let cpu = masa_kos(&[tus_adimi("yard\n", KARE)]);
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR1), "yard", "komut yankilanir");
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR2), "YARD SIL BILG TOPL");
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "RENK KOS GET ADR");
    assert_eq!(pencere_alani(&cpu, 1, WS_GIRDI_UZUNLUK), 0);
}

#[test]
fn masa_konsol_sil_komutu_gecmisi_temizler() {
    let cpu = masa_kos(&[tus_adimi("yard\n", KARE), tus_adimi("sil\n", KARE)]);
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR1), "");
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR2), "");
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "");
    assert_eq!(pencere_alani(&cpu, 1, WS_GIRDI_UZUNLUK), 0);

    // Ekranda da iz kalmamali: gecmis satirlarinda murekkep piksel olmamali.
    let murekkep = renk_kur(80, 90, 120, false);
    for x in KONSOL_X..(W1_X + W1_W - 6) {
        assert_ne!(
            ekran_pikseli(&cpu, x, KONSOL_SATIR3_Y + 1),
            murekkep,
            "silinen gecmis satirinda piksel kalmis (x={x})"
        );
    }
}

#[test]
fn masa_konsol_bilg_komutu_telemetri_basar() {
    let cpu = masa_kos(&[tus_adimi("bilg\n", KARE)]);
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR2), "bilg");
    let satir = satir_metni(&cpu, 1, WS_SATIR3);
    assert_eq!(satir.len(), 10, "\"KMT:\" + alti hane bekleniyor: {satir}");
    assert!(satir.starts_with("KMT:"), "telemetri onadi: {satir}");
    let sayi: u64 = satir[4..].parse().expect("alti hane onluk sayi olmali");
    assert!(
        sayi > 1000,
        "komut sayaci en az bir kare kadar ilerlemis olmali: {sayi}"
    );
}

#[test]
fn masa_konsol_topl_komutu_iki_haneyi_toplar() {
    let cpu = masa_kos(&[tus_adimi("topl 3 4\n", KARE)]);
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "SONUC: 07");
    assert_eq!(pencere_alani(&cpu, 1, WS_GIRDI_UZUNLUK), 0);

    // Elde: 9 + 8 = 17 iki haneli yazilir.
    let cpu = masa_kos(&[tus_adimi("topl 9 8\n", KARE)]);
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "SONUC: 17");
}

#[test]
fn masa_konsol_renk_komutu_temayi_dondurur() {
    let lacivert = renk_kur(180, 200, 240, false);
    let fume = renk_kur(230, 230, 235, false);
    let yesil = renk_kur(190, 240, 200, false);

    let cpu = masa_kos(&[tus_adimi("renk\n", KARE)]);
    assert_eq!(pencere_alani(&cpu, 1, WS_GOVDE_RENK), fume, "birinci tema");
    assert_eq!(ekran_pikseli(&cpu, 200, 128), fume, "govde yeni temayla cizilmeli");

    let cpu = masa_kos(&[tus_adimi("renk\nrenk\n", KARE)]);
    assert_eq!(pencere_alani(&cpu, 1, WS_GOVDE_RENK), yesil, "ikinci tema");

    let cpu = masa_kos(&[tus_adimi("renk\nrenk\nrenk\n", KARE)]);
    assert_eq!(
        pencere_alani(&cpu, 1, WS_GOVDE_RENK),
        lacivert,
        "ucuncu adimda basa donmeli"
    );
    // Pencere 0 etkilenmemeli.
    assert_eq!(pencere_alani(&cpu, 0, WS_GOVDE_RENK), lacivert);
}

#[test]
fn masa_konsol_istem_ve_gecmisi_cizer() {
    let murekkep = renk_kur(80, 90, 120, false);
    let cpu = masa_kos(&[tus_adimi("TEST\n", KARE)]);

    // Istem simgesi '>' pencerenin y+44 satirinda: kose kose acilan bir ok.
    assert_eq!(
        ekran_pikseli(&cpu, KONSOL_X, KONSOL_ISTEM_Y),
        murekkep,
        "'>' ilk satiri x+0"
    );
    assert_ne!(
        ekran_pikseli(&cpu, KONSOL_X + 1, KONSOL_ISTEM_Y),
        murekkep,
        "'>' ilk satirinda tek piksel olmali"
    );
    assert_eq!(
        ekran_pikseli(&cpu, KONSOL_X + 1, KONSOL_ISTEM_Y + 1),
        murekkep,
        "'>' ikinci satiri x+1"
    );

    // Ucuncu gecmis satiri "BILINMEYEN": 'B' ilk satiri `###.`.
    assert_eq!(ekran_pikseli(&cpu, KONSOL_X, KONSOL_SATIR3_Y), murekkep, "'B' x+0");
    assert_eq!(
        ekran_pikseli(&cpu, KONSOL_X + 2, KONSOL_SATIR3_Y),
        murekkep,
        "'B' x+2"
    );
    assert_ne!(
        ekran_pikseli(&cpu, KONSOL_X + 3, KONSOL_SATIR3_Y),
        murekkep,
        "'B' sag ust kosesi bos"
    );

    // Ayrac cizgisi gecmis ile istem satirini ayirir.
    assert_eq!(
        ekran_pikseli(&cpu, KONSOL_X, KONSOL_AYRAC_Y),
        murekkep,
        "ayrac cizgisi"
    );
}

// --- Diskten altprogram koşma (`kos <AD>`) -----------------------------------

/// Diskten yüklenen programların kod tabanı; masaüstünün ~9600 sözcüklük
/// kodunun üzerinde durur (bkz. `masa.flow` bellek haritası).
const DISK_KOD_TABANI: u32 = 0x4000;

/// Masaüstünün altında koşacak bir programın ikilisi: `DON` ile döner ve
/// kendi kodunu masaüstünün üzerine yerleştirir.
fn altprogram(yol: &str, taban_pencere: usize) -> Ikili {
    let yollar = [PathBuf::from(yol)];
    let ayarlar = UretimAyarlari {
        kod_tabani: DISK_KOD_TABANI,
        altprogram: true,
        taban_pencere,
        ..Default::default()
    };
    let (montaj, _) =
        crate::dil::derle_dosyalari_ayarli(&yollar, ayarlar).expect("altprogram derlenmeli");
    crate::derleyici::derle(&montaj).expect("montaj derlenmeli")
}

/// Testlerin diski: SELAM kısa bir altprogram, COLLATZ ise
/// `--taban-pencere 4` ile derlenmiş dökülme ölçümü.
///
/// **Parçalanmış** bir CekyFS imajıdır (`delik = 1`): ayırıcı her ikinci
/// sektörü atlar, dolayısıyla dosyalar ardışık değildir ve sürücü C-FAT
/// zincirini gerçekten takip etmek zorundadır.
fn masa_diski() -> DiskAygiti {
    masa_diski_delikli(1)
}

/// Kasıtlı olarak sıfıra bölen bir konuk taşıyan disk.
fn bozuk_disk() -> DiskAygiti {
    use crate::cekyfs_imaji::{imaj_uret, Dugum};
    let kok = Dugum::dizin().ekle(
        "BOZUK",
        Dugum::program(altprogram("ornekler/bozuk_gorev.flow", 0)),
    );
    let imaj = imaj_uret(&kok, 512, 1).expect("imaj uretilmeli");
    DiskAygiti::imajdan(&imaj.bayta_cevir()).expect("imaj okunmali")
}

/// `masa_diski`'na ek olarak mesaj kuyruğunu kullanan konuğu da taşır.
fn mesajli_disk() -> DiskAygiti {
    use crate::cekyfs_imaji::{imaj_uret, Dugum};
    let kok = Dugum::dizin().ekle(
        "SELAMG",
        Dugum::program(altprogram("ornekler/gorev_selam.flow", 0)),
    );
    let imaj = imaj_uret(&kok, 512, 1).expect("imaj uretilmeli");
    DiskAygiti::imajdan(&imaj.bayta_cevir()).expect("imaj okunmali")
}

/// Konuk, ekrana kendisi yazmaz: PID 0'ın posta kutusuna zarf bırakır.
///
/// "Ekranı donanım düzeyinde çizen tek süreç PID 0'dır" kuralının uçtan uca
/// kanıtı. Konuk hiçbir VPU yazmacına dokunmaz; yine de yazdığı metin terminal
/// penceresinde belirir. Konuk on zarf yolluyor ve posta kutusu sekiz alıyor,
/// dolayısıyla geri baskı yolu (durum 9) da bu testte koşuyor — metin
/// delinmeden geliyor.
#[test]
fn masa_konuk_ciktisini_posta_kutusundan_konsola_doker() {
    let cpu = masa_kos_diskli(
        &[
            tus_adimi("kos SELAMG\n", KOS_ADIMI),
            adim(300, 200, 0, KARE),
        ],
        Some(mesajli_disk()),
    );
    // Konugun ilk satiri konsolda gorunmeli. Ozet satiri (SATIR3) en son
    // yazildigi icin konugun metni yukari kaymis olur.
    let satirlar = [
        satir_metni(&cpu, 1, WS_SATIR1),
        satir_metni(&cpu, 1, WS_SATIR2),
        satir_metni(&cpu, 1, WS_SATIR3),
    ];
    assert!(
        satirlar.iter().any(|s| s.contains("GOREV 1: SELAM")),
        "konugun mesaji konsola dokulmeli: {satirlar:?}"
    );
    assert!(
        satirlar.iter().any(|s| s.contains("TOPLAM 07998000")),
        "konugun hesabi konsola dokulmeli: {satirlar:?}"
    );
}

fn masa_diski_delikli(delik: u32) -> DiskAygiti {
    use crate::cekyfs_imaji::{imaj_uret, Dugum};
    let kok = Dugum::dizin()
        .ekle("SELAM", Dugum::program(altprogram("ornekler/selam.flow", 0)))
        .ekle(
            "COLLATZ",
            Dugum::program(altprogram("ornekler/collatz_opt.flow", 4)),
        )
        .ekle(
            "ARACLAR",
            Dugum::dizin().ekle(
                "ALTTA",
                Dugum::program(altprogram("ornekler/selam.flow", 0)),
            ),
        );
    let imaj = imaj_uret(&kok, 512, delik).expect("imaj uretilmeli");
    DiskAygiti::imajdan(&imaj.bayta_cevir()).expect("imaj okunmali")
}

/// Altprogram koşusu için adım bütçesi: COLLATZ tek başına ~1,4 milyon
/// komut yürütüyor, sonrasında masaüstü birkaç kare daha çizmeli.
const KOS_ADIMI: u64 = 8_000_000;

/// Konuğun **bitmesini** bekleyen koşuların adım bütçesi.
///
/// `collatz_opt` kendi başına 2,13 milyon komut sürüyor. Masaüstü her karenin
/// sonunda `gorev_girdi_bekle(400000)` ile CPU'yu bırakıyor, dolayısıyla konuk
/// duvar saatinin ~%67'sini alıyor ve ~3,2 milyon komutta bitiyor.
///
/// Ölçülen tarih: işbirlikçi sürümde ~4,3 M; öncelik sınıfları gelince (render
/// döngüsü sınıf 0'da, konuk sınıf 2'de) ~17 M; olay uykusuyla ~3,2 M.
const KOS_BITIS_ADIMI: u64 = 6_000_000;

/// Konuk görevin arenasının tabanı.
///
/// Standart bellek haritasında PID 1'in dilimi `0x7000..0x7FFF`; ilk 1024
/// sözcük çerçeve yığını, arena `+0x400`'den başlıyor
/// (bkz. `kutuphane/bellek.flow`).
const KONUK_ARENA: u32 = 0x7400;

#[test]
fn masa_kos_bilinmeyen_programi_bildirir() {
    let cpu = masa_kos_diskli(
        &[tus_adimi("kos YOKPROG\n", KARE)],
        Some(masa_diski()),
    );
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "HATA: Bulunamadi");
    assert_eq!(
        satir_metni(&cpu, 1, WS_SATIR2),
        "kos YOKPROG",
        "komut yankilanmali"
    );
    assert_eq!(pencere_alani(&cpu, 1, WS_GIRDI_UZUNLUK), 0);
}

#[test]
fn masa_kos_disksiz_makinede_hata_basar() {
    // Disk yokken sektor okumasi yumusak hatadir: tampon sifir kalir, CekyFS
    // sihirbaz imzasi bulunamaz -- tuzak yok, gorunur bir hata.
    let cpu = masa_kos(&[tus_adimi("kos SELAM\n", KARE)]);
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "HATA: Disk");
}

#[test]
fn masa_kos_kucuk_harfli_adi_da_bulur() {
    // Dizin adlari daima buyuk harftir; girdi karsilastirmadan once buyutulur.
    let cpu = masa_kos_diskli(
        &[tus_adimi("kos selam\n", KOS_ADIMI)],
        Some(masa_diski()),
    );
    let satir = satir_metni(&cpu, 1, WS_SATIR3);
    assert_eq!(satir.len(), 20, "ozet satiri yazilmali: {satir}");
    assert!(!satir.starts_with("HATA"), "kucuk harfli ad bulunmali: {satir}");

    // SELAM `--taban-pencere` olmadan derlendi ve isbirlikci surumde
    // dokuluyordu: trambolinden girildiginde pencerenin tabaninda cagiranin
    // uc yuvasi duruyor, standart kutuphanenin cagri zinciri kalan bese
    // sigmiyordu. Gorev olarak baslatilan konuk ise **bos** pencerede uyanir
    // (donanim tahliyesi), sekiz yuvanin tamami onundur ve ayni program artik
    // hic dokulmez. Taban pencere vergisi kalkti.
    assert!(satir.starts_with("TAMAM D:0000"), "dokulme kalmamali: {satir}");
}

#[test]
fn masa_kos_kodu_dma_ile_yukleyip_kilidi_kapatir() {
    let ikili = altprogram("ornekler/selam.flow", 0);
    let cpu = masa_kos_diskli(
        &[tus_adimi("kos SELAM\n", KOS_ADIMI)],
        Some(masa_diski()),
    );

    // Program gercekten kod bolgesine aktarilmis olmali.
    let taban = crate::KOD_BITI | DISK_KOD_TABANI;
    for (i, &sozcuk) in ikili.kod.iter().enumerate() {
        assert_eq!(
            cpu.ram_oku(taban + i as u32).expect("kod bolgesi"),
            sozcuk,
            "kod sozcugu {i} DMA ile yazilmali"
        );
    }

    // W^X kilidi aktarim bitince yeniden kapanmali.
    assert!(!cpu.kod_yazma_izni(), "KOD_YAZMA_IZNI acik kalmamali");
    let mut cpu = cpu;
    assert!(
        matches!(
            cpu.bellek_yaz(taban, 0),
            Err(crate::CpuTrap::MemoryFault {
                kind: crate::FaultKind::WriteToCode,
                ..
            })
        ),
        "kilit kapaliyken kod bolgesine yazma tuzak vermeli"
    );
}

/// Konuk donanımsal bir arızayla ölür; masaüstü yaşamaya devam eder.
///
/// Bu testin ölçtüğü şey `kutuphane/tuzak.flow`'un varlık sebebidir: tuzak
/// vektörleri kurulu olmasa aynı bölme tüm makineyi `DUR`'a kilitlerdi ve
/// aşağıdaki hiçbir denetim koşamazdı.
#[test]
fn masa_arizali_konugu_budar_ve_cizmeye_devam_eder() {
    let cpu = masa_kos_diskli(
        &[
            tus_adimi("kos BOZUK\n", KOS_BITIS_ADIMI),
            adim(300, 200, 0, KARE),
        ],
        Some(bozuk_disk()),
    );

    // 1. Makine ayakta: masaüstü fare olayını işlemeye devam ediyor.
    assert!(
        cpu.cikis_kodu().is_none(),
        "masaustu durmamali (cikis kodu {:?})",
        cpu.cikis_kodu()
    );

    // 2. Özet satırı ölüm sebebini yazıyor: 0x101 = sıfıra bölme.
    let satir = satir_metni(&cpu, 1, WS_SATIR3);
    // Ikinci paket uc glif (" H:"); dorduncu yuva bos kalir, o yuzden
    // karsilastirma parca parca.
    assert!(
        satir.starts_with("OLDU") && satir.contains("0257"),
        "ozet satiri olum sebebini yazmali: {satir}"
    );

    // 3. Konuk arızadan sonra devam etmedi: "SNRA" hiç basılmadı.
    let konsol = satir_metni(&cpu, 1, WS_SATIR3 - 27);
    assert!(
        !konsol.contains("SNRA"),
        "konuk arizadan sonra kosmaya devam etmemeli: {konsol}"
    );

}

#[test]
fn masa_kos_altprogrami_calistirip_geri_doner() {
    let disk = masa_diski();
    let cpu = masa_kos_diskli(
        &[
            tus_adimi("kos COLLATZ\n", KOS_BITIS_ADIMI),
            adim(300, 200, 0, KARE),
        ],
        Some(disk),
    );

    // Ozet satiri: sifir dokulme "TAMAM", D: alani dort sifir.
    let satir = satir_metni(&cpu, 1, WS_SATIR3);
    assert!(
        satir.starts_with("TAMAM D:0000"),
        "sifir dokulme beklenirdi: {satir}"
    );
    assert_eq!(satir.len(), 20, "ozet satiri tam 20 glif: {satir}");
    // "  K:" alanindaki bin komut sayisi altprogramin gercek yukunu yansitmali.
    let bin_komut: u32 = satir[16..].parse().expect("dort hane onluk");
    assert!(bin_komut > 100, "COLLATZ en az 100 bin komut yurutmeli: {satir}");

    // Altprogram COLLATZ zincirini gercekten hesaplamis olmali: en uzun zincir
    // 1..500 icin 143'tur (n = 327). Konugun `alloc`'u masaustunun arenasindan
    // degil kendi arenasindan yer alir.
    let f = cpu.ram_oku(KONUK_ARENA).expect("collatz cercevesi");
    assert_eq!(f, 143, "1..500 arasindaki en uzun Collatz zinciri");

    // Masaustu dongusu kirilmadan devam etmeli.
    assert!(cpu.calisiyor, "masaustu hala kosuyor olmali");
    assert_eq!(
        ekran_pikseli(&cpu, 5, 5),
        renk_kur(60, 90, 150, false),
        "sonraki kare cizilmeye devam etmeli"
    );
}

#[test]
fn masa_kos_pencere_butunlugunu_bozmaz() {
    let cpu = masa_kos_diskli(
        &[
            tus_adimi("kos COLLATZ\n", KOS_ADIMI),
            adim(300, 200, 0, KARE),
        ],
        Some(masa_diski()),
    );

    // Z sirasi, pencere kayitlari ve konsol kipi yerinde.
    assert_eq!(ws_oku(&cpu, WS_Z + 3), 1, "terminal hala odakta");
    let mut kimlikler: Vec<u32> = (0..4).map(|z| ws_oku(&cpu, WS_Z + z)).collect();
    kimlikler.sort_unstable();
    assert_eq!(kimlikler, vec![0, 1, 2, 3], "Z tablosu bozulmamali");
    assert_eq!(pencere_alani(&cpu, 1, 1), W1_X, "terminal yerinde");
    assert_eq!(pencere_alani(&cpu, 1, 2), W1_Y);
    assert_eq!(pencere_alani(&cpu, 1, WS_KIP), 1);
    assert_eq!(pencere_alani(&cpu, 0, 0), 1, "pencere 0 hala acik");

    // Baslik cubugu ve istem satiri yeniden ciziliyor.
    assert_eq!(
        ekran_pikseli(&cpu, 200, W1_Y + 6),
        renk_kur(900, 400, 200, false),
        "terminal basligi"
    );
    let murekkep = renk_kur(80, 90, 120, false);
    assert_eq!(
        ekran_pikseli(&cpu, KONSOL_X, KONSOL_ISTEM_Y),
        murekkep,
        "'>' istemi yerinde"
    );
}

/// Görev tablosundaki `pid` bloğunun `+alan` sözcüğü.
///
/// Tablo çalışma alanının kuyruğundadır (`masa.flow`: `ws[303..542]`).
fn gorev_alani(cpu: &Cpu, pid: u32, alan: u32) -> u32 {
    ws_oku(cpu, 303 + pid * 128 + alan)
}

/// Ön alımın asıl kanıtı: masaüstü, konuk koşarken kare çizmeye devam eder.
///
/// İşbirlikçi sürümde `kos` denetimi konuk dönene kadar masaüstünden çıkarırdı
/// — ekran donardı. Test konuk görevin doğduğu ve öldüğü anları yakalar ve
/// arada masaüstünün kaç kare taradığını sayar.
#[test]
fn masa_kos_konuk_kosarken_masaustu_kare_cizmeye_devam_eder() {
    let mut cpu = masa_kos_diskli(&[], Some(masa_diski()));
    for glif in "kos COLLATZ\n".bytes() {
        cpu.klavye_tus_bas(glif as u32);
    }

    let mut baslangic_kare = None;
    let mut bitis_kare = None;
    let mut azami_gecis = 0u32;
    for _ in 0..20_000_000 {
        if !cpu.calisiyor {
            break;
        }
        cpu.adimi_calistir().expect("tuzaksiz yurumeli");
        // Cekirdegin baglam gecisi sayaci (gorev.flow: cek[3]).
        azami_gecis = azami_gecis.max(cpu.ram_oku(0x203).unwrap_or(0));
        // Durum kodlari: 1 HAZIR (gorev dogdu), 6 ZOMBI (gorev bitti).
        // Bkz. kutuphane/gorev.flow durum tablosu.
        let durum = gorev_alani(&cpu, 1, 112);
        let kare = cpu.bellek_oku(MMIO_VPU_KARE_SAYAC).unwrap_or(0);
        if durum == 1 && baslangic_kare.is_none() {
            baslangic_kare = Some(kare);
        }
        if durum == 6 && baslangic_kare.is_some() && bitis_kare.is_none() {
            bitis_kare = Some(kare);
            break;
        }
    }

    let bas = baslangic_kare.expect("konuk gorevi hic dogmadi");
    let son = bitis_kare.expect("konuk gorevi hic bitmedi");
    assert!(
        son > bas,
        "konuk kosarken masaustu en az bir kare cizmeliydi ({bas} -> {son})"
    );
    assert!(
        azami_gecis >= 4,
        "konugun omru boyunca birkac baglam gecisi olmali: {azami_gecis}"
    );
}

/// Konuk çalışırken ikinci bir `kos` reddedilir.
///
/// DMA çalışan konuğun kodunun üzerine yazardı; dahası W^X kapısı açıkken o
/// konuk çizelgelenebilirdi.
#[test]
fn masa_kos_kosan_konuk_varken_ikinci_istegi_reddeder() {
    let cpu = masa_kos_diskli(
        &[
            tus_adimi("kos COLLATZ\n", 220_000),
            tus_adimi("kos SELAM\n", 220_000),
        ],
        Some(masa_diski()),
    );
    assert_eq!(
        satir_metni(&cpu, 1, WS_SATIR3),
        "HATA: Mesgul",
        "kosan konuk varken ikinci istek reddedilmeli"
    );
}

/// Altprograma girildigi andaki pencere derinligini olcer.
///
/// Masaustu tek adim yurutulur; SK ilk kez altprogramin kod araligina
/// girdiginde donanim penceresinin derinligi okunur. Bu, altprograma kalan
/// yuva sayisini (8 - derinlik) dogrudan verir.
fn altprograma_giris_derinligi(tuslar: &'static str) -> usize {
    let cpu_kur = masa_kos_diskli(&[], Some(masa_diski()));
    let mut cpu = cpu_kur;
    for glif in tuslar.bytes() {
        cpu.klavye_tus_bas(glif as u32);
    }
    let taban = crate::KOD_BITI | DISK_KOD_TABANI;
    for _ in 0..20_000_000 {
        if !cpu.calisiyor {
            break;
        }
        cpu.adimi_calistir().expect("tuzaksiz yurumeli");
        if cpu.sk >= taban && cpu.sk < taban + 0x1000 {
            return cpu.derinlik();
        }
    }
    panic!("altprograma hic girilmedi");
}

#[test]
fn masa_kos_parcalanmis_dosyayi_zincirle_yukler() {
    // Sartname §4: dosya artik ardisik durmuyor; surucu C-FAT zincirini
    // takip ederek 64 sozcukluk bloklar halinde kod bolgesine doker.
    let disk = masa_diski_delikli(1);
    let cpu = masa_kos_diskli(
        &[
            tus_adimi("kos COLLATZ\n", KOS_BITIS_ADIMI),
            adim(300, 200, 0, KARE),
        ],
        Some(disk),
    );
    let satir = satir_metni(&cpu, 1, WS_SATIR3);
    assert!(
        satir.starts_with("TAMAM D:0000"),
        "parcali dosya sifir dokulmeyle kosmali: {satir}"
    );

    // Konugun cercevesi: en uzun Collatz zinciri 1..500 icin 143'tur.
    let f = cpu.ram_oku(KONUK_ARENA).expect("konuk cercevesi");
    assert_eq!(f, 143, "parcali yuklenen program dogru calismali");

    // Yuklenen kod ikilinin kendisiyle sozcuk sozcuk ayni olmali.
    let ikili = altprogram("ornekler/collatz_opt.flow", 4);
    let taban = crate::KOD_BITI | DISK_KOD_TABANI;
    for (i, &sozcuk) in ikili.kod.iter().enumerate() {
        assert_eq!(
            cpu.ram_oku(taban + i as u32).unwrap(),
            sozcuk,
            "sozcuk {i} zincirden dogru gelmeli"
        );
    }
}

#[test]
fn masa_kos_cekyfs_olmayan_diski_reddeder() {
    // Sihirbaz imzasi yoksa surucu diski CekyFS saymaz.
    let bos = vec![0u8; 64 * 4 * 8];
    let disk = DiskAygiti::imajdan(&bos).expect("imaj");
    let cpu = masa_kos_diskli(&[tus_adimi("kos COLLATZ\n", KARE)], Some(disk));
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "HATA: Disk");
}

#[test]
fn masa_kos_alt_dizindeki_dosyayi_kok_dizinde_aramaz() {
    // ARACLAR/ALTTA kok dizinde degildir; "kos ALTTA" bulamamali.
    let cpu = masa_kos_diskli(&[tus_adimi("kos ALTTA\n", KARE)], Some(masa_diski()));
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "HATA: Bulunamadi");

    // Ama alt dizinin kendisi kok dizinde bir kayittir (dizin bayrakli).
    let cpu = masa_kos_diskli(&[tus_adimi("kos ARACLAR\n", KARE)], Some(masa_diski()));
    // Dizin kaydinin yukleme ofseti 0'dir -> "ofset" hatasi.
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "HATA: Ofset");
}

#[test]
fn masa_kos_masaustunun_uzerine_yuklemeyi_reddeder() {
    // 0x1000, masaustunun 6693 sozcukluk kodunun ortasina denk gelir; boyle
    // bir programi yuklemek calisan cekirdegin ustune yazmak demektir.
    let yollar = [PathBuf::from("ornekler/selam.flow")];
    let ayarlar = UretimAyarlari {
        kod_tabani: 0x1000,
        altprogram: true,
        ..Default::default()
    };
    let (montaj, _) =
        crate::dil::derle_dosyalari_ayarli(&yollar, ayarlar).expect("derlenmeli");
    let ikili = crate::derleyici::derle(&montaj).expect("montaj derlenmeli");
    let kok = crate::cekyfs_imaji::Dugum::dizin()
        .ekle("SELAM", crate::cekyfs_imaji::Dugum::program(ikili));
    let imaj = crate::cekyfs_imaji::imaj_uret(&kok, 128, 0).expect("imaj uretilmeli");
    let disk = DiskAygiti::imajdan(&imaj.bayta_cevir()).expect("imaj okunmali");

    let cpu = masa_kos_diskli(&[tus_adimi("kos SELAM\n", KOS_ADIMI)], Some(disk));
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "HATA: Ofset");

    // Cekirdek kodu dokunulmamis olmali: giris noktasi hala yerinde.
    assert!(cpu.calisiyor, "masaustu kosmaya devam etmeli");
}

#[test]
fn masa_kos_konuga_bos_pencereyle_girilir() {
    // Sartname invaryanti trambolin icin "tabanda en fazla 4 yuva" diyordu:
    // --taban-pencere 4 ile derlenmis konuklarin sifir dokulme sozu masaustu
    // altinda da gecerli olsun diye. Isbirlikci surumde olculen deger 3'tu
    // (ana dongunun `ws` ve `kare` yerelleri arti trambolinin argumani).
    //
    // Konuk artik trambolinden degil `KDON` ile giriliyor ve donanim IRQ0'a
    // dallanirken pencereyi tahliye ettigi icin gorev blogunun pencere
    // derinligi 0'dir. Invaryant sinirdan degil, insaattan saglaniyor.
    let derinlik = altprograma_giris_derinligi("kos SELAM\n");
    assert_eq!(
        derinlik, 0,
        "gorev olarak baslatilan konuk bos pencerede uyanmali"
    );
}

// --- Canli kod duzenleyici (mini IDE) ----------------------------------------

/// Uretilen canlı kodun tabanı (`masa.flow`: `mikro_kod_tabani`).
const MIKRO_KOD_TABANI: u32 = 0x5000;

/// Düzenleyicinin `s`. satırını metne çevirir (SATIR_BOYU kadar glif).
fn duzenleyici_satiri(cpu: &Cpu, satir: u32) -> String {
    let taban = ws_tabani(cpu) + WS_KOD_TAMPONU + satir * 5;
    let uzunluk = pencere_alani(cpu, 0, WS_SATIR_BOYU + satir);
    let mut metin = String::new();
    for i in 0..uzunluk {
        let sozcuk = cpu.ram_oku(taban + i / 4).expect("kod tamponu");
        let glif = (sozcuk >> ((i % 4) * 7)) & 0x7F;
        metin.push(glif as u8 as char);
    }
    metin
}

/// Düzenleyicinin durum satırı (`DURUM_PACK`, 16 glif).
fn durum_metni(cpu: &Cpu) -> String {
    paketi_coz(cpu, 0, WS_SATIR1, 16)
        .trim_end_matches('\0')
        .to_string()
}

/// Pencere 0'ı odağa alıp verilen tuşları gönderen adım dizisi.
fn duzenleyiciye_yaz(tuslar: &'static str) -> Vec<FareAdimi> {
    vec![
        adim(60, 60, 0, KARE),
        adim(60, 60, FARE_SOL, KARE),
        adim(60, 60, 0, KARE),
        tus_adimi(tuslar, KARE),
    ]
}

#[test]
fn masa_duzenleyici_acilista_ornek_programi_tasir() {
    let cpu = masa_kos(&[adim(300, 200, 0, KARE)]);
    assert_eq!(duzenleyici_satiri(&cpu, 0), "cell a ~> 20");
    assert_eq!(duzenleyici_satiri(&cpu, 1), "cell b ~> 22");
    assert_eq!(duzenleyici_satiri(&cpu, 2), "yield a + b");
    assert_eq!(duzenleyici_satiri(&cpu, 3), "");
    assert_eq!(pencere_alani(&cpu, 0, WS_AKTIF_SATIR), 0);
    assert_eq!(pencere_alani(&cpu, 0, WS_IMLEC_SUTUN), 0);
    assert_eq!(pencere_alani(&cpu, 0, WS_DURUM_KODU), 0, "henuz kosmadi");

    // Kod satirlari ekrana da basilmali: 'c' glifinin ilk satiri `.###`
    // (kucuk harf buyuk harf glifine dusurulur), y+14'te.
    let murekkep = renk_kur(80, 90, 120, false);
    assert_ne!(ekran_pikseli(&cpu, W0_X + 6, W0_Y + 14), murekkep, "'C' sol ustu bos");
    assert_eq!(ekran_pikseli(&cpu, W0_X + 7, W0_Y + 14), murekkep, "'C' ust cizgisi");
    // Ayrac cizgisi y+46'da.
    assert_eq!(ekran_pikseli(&cpu, W0_X + 6, W0_Y + 46), murekkep, "ayrac cizgisi");
}

#[test]
fn masa_duzenleyici_cok_satirli_metin_girisi() {
    // Sartname senaryosu 1: satir 0'a yazip Enter'a basinca imlec satir 1'e
    // iner ve satir 0 korunur.
    let cpu = masa_kos(&duzenleyiciye_yaz("cell a ~> 10\n"));
    assert_eq!(ws_oku(&cpu, WS_Z + 3), 0, "duzenleyici odakta");
    assert_eq!(duzenleyici_satiri(&cpu, 0), "cell a ~> 10", "satir 0 korunur");
    assert_eq!(pencere_alani(&cpu, 0, WS_AKTIF_SATIR), 1, "imlec satir 1'de");
    assert_eq!(pencere_alani(&cpu, 0, WS_IMLEC_SUTUN), 0, "sutun basa doner");
    assert_eq!(duzenleyici_satiri(&cpu, 1), "cell b ~> 22", "satir 1 dokunulmaz");
}

#[test]
fn masa_duzenleyici_geri_silme_ve_ok_tuslari() {
    // Geri silme satiri kirpar; sutun 0'da bir ust satirin sonuna cikar.
    let cpu = masa_kos(&duzenleyiciye_yaz("\u{12}\u{12}\u{12}\u{8}"));
    assert_eq!(pencere_alani(&cpu, 0, WS_IMLEC_SUTUN), 2, "sag sag sag, bir sil");
    assert_eq!(duzenleyici_satiri(&cpu, 0), "ce", "satir imlecten kirpilir");

    // Asagi ok satir degistirir, sutun satir sonunu asamaz.
    let cpu = masa_kos(&duzenleyiciye_yaz("\u{14}\u{14}\u{14}"));
    assert_eq!(pencere_alani(&cpu, 0, WS_AKTIF_SATIR), 3);
    assert_eq!(pencere_alani(&cpu, 0, WS_IMLEC_SUTUN), 0, "bos satirda sutun 0");

    // Yukari ok geri doner; dorduncu satirdan asagi inilemez.
    let cpu = masa_kos(&duzenleyiciye_yaz("\u{14}\u{14}\u{14}\u{14}\u{13}"));
    assert_eq!(pencere_alani(&cpu, 0, WS_AKTIF_SATIR), 2);

    // Satir 0'da sutun 0'dayken geri silme bir sey bozmamali.
    let cpu = masa_kos(&duzenleyiciye_yaz("\u{8}\u{8}"));
    assert_eq!(pencere_alani(&cpu, 0, WS_AKTIF_SATIR), 0);
    assert_eq!(pencere_alani(&cpu, 0, WS_IMLEC_SUTUN), 0);
    assert_eq!(duzenleyici_satiri(&cpu, 0), "cell a ~> 20");
}

#[test]
fn masa_duzenleyici_ozel_tuslar_metne_girmez() {
    // Esc (27) yok sayilir; bosluk (32) yazilir; Enter satir atlatir.
    let cpu = masa_kos(&duzenleyiciye_yaz("A\u{1b} B"));
    // Ustune yazma: ilk uc glif degisir, satirin kalani ("l a ~> 20") durur.
    assert_eq!(duzenleyici_satiri(&cpu, 0), "A Bl a ~> 20", "Esc yazilmamali");
    assert_eq!(pencere_alani(&cpu, 0, WS_IMLEC_SUTUN), 3);
}

#[test]
fn masa_duzenleyici_kos_dugmesi_kodu_calistirir() {
    // Sartname senaryosu 2 + 4: baslik cubugundaki [>] dugmesine tiklanmasi
    // acilistaki ornegi (20 + 22) derleyip calistirmali.
    let dugme_x = W0_X + 130 - 18;
    let cpu = masa_kos(&[
        adim(dugme_x as i64, (W0_Y + 5) as i64, 0, KARE),
        adim(dugme_x as i64, (W0_Y + 5) as i64, FARE_SOL, KARE),
    ]);
    assert_eq!(pencere_alani(&cpu, 0, WS_DURUM_KODU), 1, "kod kosmus olmali");
    assert_eq!(durum_metni(&cpu), "SONUC: 0042");
    assert_eq!(ws_oku(&cpu, WS_Z + 3), 0, "kos dugmesi pencereyi one alir");

    // Kapatma dugmesinin solundaki serit disina tiklamak calistirmaz.
    let cpu = masa_kos(&[
        adim(60, (W0_Y + 5) as i64, 0, KARE),
        adim(60, (W0_Y + 5) as i64, FARE_SOL, KARE),
    ]);
    assert_eq!(pencere_alani(&cpu, 0, WS_DURUM_KODU), 0, "baslik ortasi calistirmaz");
}

#[test]
fn masa_duzenleyici_f5_kodu_calistirir() {
    let cpu = masa_kos(&duzenleyiciye_yaz("\u{5}"));
    assert_eq!(pencere_alani(&cpu, 0, WS_DURUM_KODU), 1);
    assert_eq!(durum_metni(&cpu), "SONUC: 0042");
}

#[test]
fn masa_duzenleyici_uretilen_makine_kodu_dogru() {
    // Sartname senaryosu 3: uretilen 31-bit sozcukler beklenen komutlar olmali.
    let cpu = masa_kos(&duzenleyiciye_yaz("\u{5}"));
    let taban = crate::KOD_BITI | MIKRO_KOD_TABANI;
    let oku = |i: u32| cpu.ram_oku(taban + i).expect("canli kod alani");

    // Degisken hucreleri ws[292..295], sonuc ws[203].
    let ws = ws_tabani(&cpu);
    use crate::komut::{OP_AL, OP_AT, OP_DON, OP_TOP, OP_YAZ, OP_YUKLE};
    use crate::montaj::{i, m, r};

    // cell a ~> 20
    assert_eq!(oku(0), i(OP_YUKLE, 0, 20), "YUKLE 20");
    assert_eq!(oku(1), i(OP_YUKLE, 0, (ws + 292) as i32), "a'nin adresi");
    assert_eq!(oku(2), m(OP_YAZ, 0, 1, false, 0), "YAZ Y1 -> [Y0 +0]");
    assert_eq!(oku(3), r(OP_AT, 0, 0, false, 0));
    assert_eq!(oku(4), r(OP_AT, 0, 0, false, 0));
    // cell b ~> 22
    assert_eq!(oku(5), i(OP_YUKLE, 0, 22), "YUKLE 22");
    assert_eq!(oku(6), i(OP_YUKLE, 0, (ws + 293) as i32), "b'nin adresi");
    // yield a + b
    assert_eq!(oku(10), i(OP_YUKLE, 0, (ws + 292) as i32));
    assert_eq!(oku(11), m(OP_AL, 0, 0, false, 0), "AL [Y0 +0] -> Y0");
    assert_eq!(oku(12), i(OP_YUKLE, 0, (ws + 293) as i32));
    assert_eq!(oku(13), m(OP_AL, 0, 0, false, 0));
    assert_eq!(oku(14), r(OP_TOP, 1, 0, false, 1), "TOP Y1, Y0 -> Y1");
    assert_eq!(oku(15), r(OP_AT, 0, 0, false, 0));
    assert_eq!(oku(16), i(OP_YUKLE, 0, (ws + 296) as i32), "sonuc hucresi");
    assert_eq!(oku(17), m(OP_YAZ, 0, 1, false, 0));
    assert_eq!(oku(20), r(OP_DON, 0, 0, false, 0), "trambolinden don");

    // Sonuc hucresi gercekten 42 tasimali.
    assert_eq!(cpu.ram_oku(ws + 296).unwrap(), 42);
}

#[test]
fn masa_duzenleyici_carpma_onceligini_uygular() {
    // "yield 2 + 3 * 4" -> 14, toplama degil carpma once baglanir.
    //
    // Ilk `yield` bir DON basar ve programi bitirir, bu yuzden yeni ifade
    // dorduncu satira degil mevcut `yield` satirinin (satir 2) ustune yazilir.
    let mut tuslar = duzenleyiciye_yaz("\u{14}\u{14}");
    tuslar.push(tus_adimi("yield 2 + 3 * 4\u{5}", KARE));
    let cpu = masa_kos(&tuslar);
    assert_eq!(duzenleyici_satiri(&cpu, 2), "yield 2 + 3 * 4");
    assert_eq!(durum_metni(&cpu), "SONUC: 0014");
}

#[test]
fn masa_duzenleyici_sozdizimi_hatasini_bildirir() {
    // Tanimsiz degisken: "yield z" -- z hic tanimlanmadi.
    let mut tuslar = duzenleyiciye_yaz("\u{14}\u{14}");
    tuslar.push(tus_adimi("yield z\u{5}", KARE));
    let cpu = masa_kos(&tuslar);
    assert_eq!(pencere_alani(&cpu, 0, WS_DURUM_KODU), 2);
    assert_eq!(durum_metni(&cpu), "HATA: Sozdizim");

    // Bilinmeyen anahtar sozcuk de hatadir.
    let cpu = masa_kos(&duzenleyiciye_yaz("zort\u{5}"));
    assert_eq!(pencere_alani(&cpu, 0, WS_DURUM_KODU), 2);
    assert_eq!(durum_metni(&cpu), "HATA: Sozdizim");
}

#[test]
fn masa_duzenleyici_canli_kod_dokulmesiz_kosar() {
    // Sartname invaryanti: canli kod trambolinden cagrildiginda taban en fazla
    // 4 yuva tutar, ifade zirvesi 3'tur; donanimsal dokulme 0 kalmalidir.
    let cpu = masa_kos(&duzenleyiciye_yaz("\u{5}"));
    assert_eq!(
        ws_oku(&cpu, 140),
        0,
        "canli kod donanimsal dokulme uretmemeli"
    );

    // Kod alani calistiktan sonra yeniden korumali olmali.
    assert!(!cpu.kod_yazma_izni(), "W^X kapisi kapali kalmali");
}

#[test]
fn masa_duzenleyici_kos_sonrasi_masaustu_bozulmaz() {
    let cpu = masa_kos(&[
        adim(60, 60, 0, KARE),
        adim(60, 60, FARE_SOL, KARE),
        adim(60, 60, 0, KARE),
        tus_adimi("\u{5}", KARE),
        adim(300, 200, 0, KARE),
    ]);
    // Z sirasi, pencereler ve terminal yerinde.
    let mut kimlikler: Vec<u32> = (0..4).map(|z| ws_oku(&cpu, WS_Z + z)).collect();
    kimlikler.sort_unstable();
    assert_eq!(kimlikler, vec![0, 1, 2, 3]);
    assert_eq!(pencere_alani(&cpu, 1, 0), 1, "terminal hala acik");
    assert_eq!(pencere_alani(&cpu, 1, WS_KIP), 1);
    assert!(cpu.calisiyor, "masaustu dongusu devam etmeli");

    // Duzenleyici one geldigi icin terminalin ust yarisini ortuyor; ortusmeyen
    // istem satiri (y+44) hala ciziliyor olmali.
    let murekkep = renk_kur(80, 90, 120, false);
    assert_eq!(
        ekran_pikseli(&cpu, KONSOL_X, KONSOL_ISTEM_Y),
        murekkep,
        "'>' istemi"
    );
}

// --- Terminalden ag istegi (`get <URL>`) -------------------------------------

/// Ağ yanıt tamponu: kök dizin tamponuyla ortak (`ws[208..271]`).
const WS_AG_TAMPONU: u32 = 208;

#[test]
fn masa_get_mock_yaniti_terminale_doker() {
    // Sartname senaryosu 5: "get TEST" mock yanitini konsola akitir.
    let cpu = masa_kos_tam(
        &[tus_adimi("get TEST\n", KARE)],
        None,
        &[("TEST", "CEKY-31 OS\nikinci satir")],
    );
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "AG: TAMAM 200");
    assert_eq!(
        satir_metni(&cpu, 1, WS_SATIR2),
        "CEKY-31 OS",
        "yanitin ilk satiri gecmise duser"
    );
    assert_eq!(pencere_alani(&cpu, 1, WS_GIRDI_UZUNLUK), 0, "girdi temizlenir");

    // Govde gercekten DMA ile tampona yazilmis olmali.
    let taban = ws_tabani(&cpu) + WS_AG_TAMPONU;
    assert_eq!(cpu.ram_oku(taban).unwrap() & 0x7F, b'C' as u32);
    assert_eq!((cpu.ram_oku(taban).unwrap() >> 7) & 0x7F, b'E' as u32);

}

#[test]
fn masa_get_yuku_pencereye_hic_girmez() {
    // Gelen govde DMA ile RAM'e dokulur; tek bir sozcugu bile donanim
    // penceresinden gecmez. Kanit: 5 sozcukluk ve 64 sozcukluk yanit ayni
    // dokulme sayacini uretir. (Masaustunun kendi cizim zinciri dokuluyor;
    // olculen sey aradaki *fark*.)
    let kisa = "B".repeat(20);
    let uzun = "B".repeat(256);
    let dokulme = |govde: &str| {
        let mut cpu = masa_kos_tam(
            &[tus_adimi("get TEST\n", KARE)],
            None,
            &[("TEST", govde)],
        );
        assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "AG: TAMAM 200");
        cpu.bellek_oku(crate::cevre::MMIO_SAYAC_DOKULME).unwrap()
    };
    assert_eq!(
        dokulme(&kisa),
        dokulme(&uzun),
        "yuk buyudukce pencere baskisi artmamali"
    );
}

#[test]
fn masa_get_bilinmeyen_adresi_bildirir() {
    let cpu = masa_kos_tam(
        &[tus_adimi("get YOK\n", KARE)],
        None,
        &[("TEST", "CEKY-31 OS")],
    );
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "AG: HATA 404");
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR2), "get YOK", "komut yankilanir");
}

#[test]
fn masa_get_tasiyicisiz_makinede_503_verir() {
    // Mock modu kurulmamis bir makinede donanimin TCP/IP yigini yoktur.
    let cpu = masa_kos(&[tus_adimi("get TEST\n", KARE)]);
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "AG: HATA 503");
}

#[test]
fn masa_get_uzun_yaniti_tampona_sigdirir() {
    // Tampon 64 sozcuk; 300 glif (75 sozcuk) sinirin ustunde -> 413.
    let uzun = "A".repeat(300);
    let cpu = masa_kos_tam(&[tus_adimi("get BUYUK\n", KARE)], None, &[("BUYUK", &uzun)]);
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "AG: HATA 413");

    // Tam sinirdaki yanit (64 sozcuk = 256 glif) gecmeli.
    let tam = "B".repeat(256);
    let cpu = masa_kos_tam(&[tus_adimi("get TAM\n", KARE)], None, &[("TAM", &tam)]);
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "AG: TAMAM 200");
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR2), "BBBBBBBBBBBBBBBBBBBB");
}

#[test]
fn masa_get_sonrasi_terminal_calismaya_devam_eder() {
    // Ag istegi terminali bozmamali: ardindan gelen komut normal isler.
    let cpu = masa_kos_tam(
        &[tus_adimi("get TEST\n", KARE), tus_adimi("topl 3 4\n", KARE)],
        None,
        &[("TEST", "CEKY-31 OS")],
    );
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "SONUC: 07");
    assert!(cpu.calisiyor, "masaustu dongusu devam etmeli");
}

#[test]
fn masa_get_takili_tasiyiciyi_kullanir() {
    // Mock tablosu degil, ana bilgisayarin taktigi tasiyici devrede olmali.
    // (Gercek soket yolu `ag_tasiyici` testlerinde WNIC ile ucu uca sinaniyor;
    // burada sinanan sey masaustunun hangi kanali kullandigi.)
    struct SahteTasiyici {
        gorulen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    }
    impl AgTasiyici for SahteTasiyici {
        fn getir(&mut self, url: &str) -> Result<(u32, String), u32> {
            self.gorulen.lock().unwrap().push(url.to_string());
            Ok((201, "MERHABA CEKY\nikinci".to_string()))
        }
    }

    let gorulen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let cpu = masa_kos_tasiyicili(
        &[tus_adimi("get TEST\n", KARE)],
        Box::new(SahteTasiyici {
            gorulen: gorulen.clone(),
        }),
    );

    assert_eq!(
        gorulen.lock().unwrap().as_slice(),
        ["TEST".to_string()],
        "tasiyici cozulmus URL'yi gormeli"
    );
    // Sunucunun kendi kodu aynen korunur.
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "AG: TAMAM 201");
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR2), "MERHABA CEKY");
}

#[test]
fn masa_get_adresi_girdi_satirina_sigmali() {
    // Girdi satiri 20 gliftir ve "get " dordunu yer: terminalden verilebilecek
    // en uzun adres 16 gliftir. Daha uzugu kirpilir ve tasiyici kirpik adresi
    // gorur -- sessiz yanlis baglanti yerine gorunur bir 404/504 uretir.
    struct KayitTasiyici {
        gorulen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    }
    impl AgTasiyici for KayitTasiyici {
        fn getir(&mut self, url: &str) -> Result<(u32, String), u32> {
            self.gorulen.lock().unwrap().push(url.to_string());
            Err(504)
        }
    }

    let gorulen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let cpu = masa_kos_tasiyicili(
        // 24 gliflik komut: kuyruk 16 sozcuk oldugu icin iki adima bolunur,
        // girdi satiri da 20 glifte doldugu icin fazlasi dusurulur.
        &[
            tus_adimi("get HTTP://ceky.", KARE),
            tus_adimi("org/uzun\n", KARE),
        ],
        Box::new(KayitTasiyici {
            gorulen: gorulen.clone(),
        }),
    );
    assert_eq!(
        gorulen.lock().unwrap().as_slice(),
        ["HTTP://ceky.org/".to_string()],
        "adres 16 glifte kirpilir"
    );
    assert_eq!(satir_metni(&cpu, 1, WS_SATIR3), "AG: HATA 504");
}
