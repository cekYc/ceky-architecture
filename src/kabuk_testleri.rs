//! `ornekler/sh.flow` kabuğunun uçtan uca testleri.
//!
//! Her test gerçek boruyu kurar: `.flow` kaynağı derlenir, `.ceky` montajı
//! ikiliye çevrilir, diskten bir imaj üretilir, emülatör diski takar ve komut
//! satırı UART kuyruğundan beslenir. Kaynaklar dosya sisteminden okunur;
//! `cargo test` paket kökünde koştuğu için göreceli yollar çözülür.

#![cfg(test)]

use std::path::PathBuf;

use crate::cevre::TamponIo;
use crate::dil::UretimAyarlari;
use crate::ikili::Ikili;
use crate::{CalismaDurumu, Cpu, DiskAygiti};

/// Diskten yüklenen programların kod tabanı; kabuğun kodunun üstünde durur.
const DISK_KOD_TABANI: u32 = 0x2000;

/// `.flow` kaynaklarını verilen ayarlarla derleyip ikiliye çevirir.
fn flow_ikili(yollar: &[&str], ayarlar: UretimAyarlari) -> Ikili {
    let yollar: Vec<PathBuf> = yollar.iter().map(PathBuf::from).collect();
    let (montaj, _) = crate::dil::derle_dosyalari_ayarli(&yollar, ayarlar)
        .unwrap_or_else(|h| panic!("derleme basarili olmali: {h}"));
    crate::derleyici::derle(&montaj)
        .unwrap_or_else(|h| panic!("uretilen montaj derlenmeli: {h}\n{montaj}"))
}

/// Kabuğun altında koşacak bir programın ayarları: kabuğun üstüne yerleşir ve
/// `DON` ile denetimi geri verir.
fn altprogram_ayarlari() -> UretimAyarlari {
    UretimAyarlari {
        kod_tabani: DISK_KOD_TABANI,
        altprogram: true,
        ..Default::default()
    }
}

/// Kabuğun ikilisi.
fn kabuk() -> Ikili {
    flow_ikili(&["ornekler/sh.flow"], UretimAyarlari::default())
}

/// Testlerin kullandığı disk: DEMO bağımsız program olarak derlendiği için
/// kendi `CIKIS`'ini yazıp makineyi durdurur; SELAM ise `--altprogram` ile
/// derlendiği için `DON` ederek kabuğa geri döner.
fn disk() -> DiskAygiti {
    diski_kur(&[
        ("DEMO".to_string(), demo_ikili()),
        ("SELAM".to_string(), selam_ikili()),
    ])
}

/// Bağımsız program: kendi `CIKIS`'ini yazar.
fn demo_ikili() -> Ikili {
    flow_ikili(
        &["ornekler/demo_stdlib.flow"],
        UretimAyarlari {
            kod_tabani: DISK_KOD_TABANI,
            ..Default::default()
        },
    )
}

/// Saf `.flow` ile yazılmış, kabuğa dönen altprogram.
fn selam_ikili() -> Ikili {
    flow_ikili(&["ornekler/selam.flow"], altprogram_ayarlari())
}

/// `selam.flow`'un konsola bastığı metin.
const SELAM_METNI: &str = "[SELAM: .flow ile calisiyorum]";

/// Programın kaç sektör tuttuğu; beklenen `ls` çıktısı buradan kurulur.
fn sektor_adedi(ikili: &Ikili) -> usize {
    ikili.kod.len().div_ceil(crate::cevre::SEKTOR_BOYU)
}

/// Kabuğun diski: **parçalanmış** bir CekyFS imajı.
///
/// `delik = 1` ile ayırıcı her ikinci sektörü atlar; kabuk dosyaları ardışık
/// varsayamaz, C-FAT zincirini takip etmek zorundadır.
fn diski_kur(programlar: &[(String, Ikili)]) -> DiskAygiti {
    use crate::cekyfs_imaji::{imaj_uret, Dugum};
    let mut kok = Dugum::dizin();
    for (ad, ikili) in programlar {
        kok = kok.ekle(ad, Dugum::program(ikili.clone()));
    }
    let imaj = imaj_uret(&kok, 256, 1).expect("imaj uretilmeli");
    DiskAygiti::imajdan(&imaj.bayta_cevir()).expect("imaj okunmali")
}

/// Kabuğu verilen komut dizisiyle çalıştırır; (çıktı, çıkış kodu) döner.
fn kabugu_kos(komutlar: &str) -> (String, Option<u32>) {
    kabugu_diskle_kos(komutlar, disk())
}

fn kabugu_diskle_kos(komutlar: &str, disk: DiskAygiti) -> (String, Option<u32>) {
    let ikili = kabuk();
    let mut cpu = Cpu::yeni();
    let io = TamponIo::girdiyle(komutlar.as_bytes());
    let cikti = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.disk_tak(Some(disk));
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
    let durum = cpu.calistir(5_000_000).unwrap_or_else(|t| panic!("tuzak: {t}"));
    assert!(
        matches!(durum, CalismaDurumu::Durdu(_)),
        "kabuk durmadi: {durum:?}"
    );
    let metin = String::from_utf8(cikti.lock().unwrap().clone()).expect("ASCII cikti");
    (metin, cpu.cikis_kodu())
}

// --- Şartnamedeki doğrulama senaryosu ----------------------------------------

#[test]
fn sartname_senaryosu_ls_kos_demo_cikis() {
    let (metin, kod) = kabugu_kos("ls\nkos DEMO\ncikis\n");

    // 1) Kabuk acilir ve istem basar.
    assert!(metin.starts_with("CEKY-OS hazir.\nceky-os> "), "{metin}");
    // 2) ls, diskteki programlari sartnamedeki bicimde listeler.
    // CekyFS kaydi dosyanin TAM boyutunu sozcuk cinsinden tutar; eski duz
    // dizin yalnizca sektor adedini biliyordu.
    let demo_satiri = format!("  1. DEMO     ({} sozcuk)\n", demo_ikili().kod.len());
    assert!(metin.contains("[PROGRAMLAR]\n"), "{metin}");
    assert!(metin.contains(&demo_satiri), "{metin}");
    let selam_satiri = format!("  2. SELAM    ({} sozcuk)\n", selam_ikili().kod.len());
    assert!(metin.contains(&selam_satiri), "{metin}");
    // 3) Diskten yuklenen programin ciktisi konsolda gorunur.
    assert!(metin.contains("CEKY\n7F00ABCD\n0\n123456\n-9876\n"), "{metin}");
    // 4) Kabuk 0 koduyla sonlanir. DEMO kendi CIKIS'ini yazdigi icin makineyi
    //    o durdurur; sondaki "cikis" satiri okunmadan kalir.
    assert_eq!(kod, Some(0));
}

#[test]
fn donen_program_sonrasi_kabuk_devam_eder() {
    // SELAM `--altprogram` ile derlendigi icin DUR/CIKIS yerine DON eder ve
    // denetim kabuga geri gelir.
    let (metin, kod) = kabugu_kos("kos SELAM\nls\ncikis\n");
    assert!(metin.contains(&format!("{SELAM_METNI}\n")), "{metin}");
    // Programdan sonra istem yeniden basilmis ve ls islenmis olmali.
    let sonrasi = metin.split(SELAM_METNI).nth(1).unwrap_or("");
    assert!(sonrasi.contains("[PROGRAMLAR]"), "kabuk devam etmedi: {metin}");
    assert_eq!(kod, Some(0), "kabuk kendi 'cikis' komutuyla kapanmali");
}

#[test]
fn altprogram_kipi_olmadan_kabuk_kilitlenir() {
    // Ayni kaynak bagimsiz kipte derlenirse `entry` DUR ile biter: program
    // ciktisini basar ama makine orada durur, kabuk devam edemez.
    let bagimsiz = flow_ikili(
        &["ornekler/selam.flow"],
        UretimAyarlari {
            kod_tabani: DISK_KOD_TABANI,
            ..Default::default()
        },
    );
    let disk = diski_kur(&[("SELAM".to_string(), bagimsiz)]);
    let (metin, _) = kabugu_diskle_kos("kos SELAM\nls\ncikis\n", disk);
    assert!(metin.contains(SELAM_METNI), "{metin}");
    let sonrasi = metin.split(SELAM_METNI).nth(1).unwrap_or("");
    assert!(
        !sonrasi.contains("[PROGRAMLAR]"),
        "DUR ile biten program kabugu durdurmaliydi: {metin}"
    );
}

// --- ls / liste ---------------------------------------------------------------

#[test]
fn ls_bos_diskte_yalnizca_basligi_basar() {
    let disk = diski_kur(&[("SELAM".to_string(), selam_ikili())]);
    let (metin, _) = kabugu_diskle_kos("ls\ncikis\n", disk);
    let satir = format!(
        "[PROGRAMLAR]\n  1. SELAM    ({} sozcuk)\n",
        selam_ikili().kod.len()
    );
    assert!(metin.contains(&satir), "{metin}");
    assert!(!metin.contains("  2. "), "tek girdi olmali: {metin}");
}

#[test]
fn liste_ls_ile_ayni_ciktiyi_verir() {
    let (a, _) = kabugu_kos("ls\ncikis\n");
    let (b, _) = kabugu_kos("liste\ncikis\n");
    let ls_bolumu = |m: &str| m.split("[PROGRAMLAR]").nth(1).unwrap_or("").to_string();
    assert_eq!(ls_bolumu(&a), ls_bolumu(&b));
}

// --- kos ----------------------------------------------------------------------

#[test]
fn kos_bilinmeyen_programi_bildirir() {
    let (metin, kod) = kabugu_kos("kos YOKPROG\ncikis\n");
    assert!(metin.contains("[YOK] YOKPROG\n"), "{metin}");
    assert_eq!(kod, Some(0));
}

#[test]
fn kos_argumansiz_cagrilirsa_bos_adi_arar() {
    let (metin, kod) = kabugu_kos("kos\ncikis\n");
    assert!(metin.contains("[YOK] \n"), "{metin}");
    assert_eq!(kod, Some(0));
}

#[test]
fn kos_kabuga_cakisan_yukleme_ofsetini_reddeder() {
    // Kod tabani 0 olan program kabugun kendi kodunun uzerine binerdi.
    let disk = diski_kur(&[(
        "SIFIR".to_string(),
        flow_ikili(&["ornekler/demo_stdlib.flow"], UretimAyarlari::default()),
    )]);
    let (metin, kod) = kabugu_diskle_kos("kos SIFIR\ncikis\n", disk);
    assert!(metin.contains("[YUKLEME OFSETI KABUGA CAKISIR]\n"), "{metin}");
    // Kabuk hayatta kaldi ve kendi cikisiyla kapandi.
    assert_eq!(kod, Some(0));
}

#[test]
fn kos_fazla_bosluga_dayanir() {
    let (metin, _) = kabugu_kos("   kos    SELAM   \ncikis\n");
    assert!(metin.contains(SELAM_METNI), "{metin}");
}

// --- yardim / bellek ----------------------------------------------------------

#[test]
fn yardim_tum_komutlari_listeler() {
    let (metin, _) = kabugu_kos("yardim\ncikis\n");
    assert!(metin.contains("[KOMUTLAR]\n"), "{metin}");
    for komut in ["yardim", "ls / liste", "kos <ad>", "bellek", "cikis"] {
        assert!(metin.contains(komut), "'{komut}' listelenmedi: {metin}");
    }
}

#[test]
fn bellek_arena_isaretcisini_gosterir() {
    let (metin, _) = kabugu_kos("bellek\ncikis\n");
    assert!(metin.contains("[BELLEK]\n"), "{metin}");
    // Kabuk 204 sozcukluk tek bir calisma alani ayirir: 0x4000 + 0xCC.
    assert!(metin.contains("arena     : 0x000040CC\n"), "{metin}");
    assert!(metin.contains("kullanilan: 204\n"), "{metin}");
    assert!(metin.contains("bos       : 44852\n"), "{metin}");
}

#[test]
fn bellek_kos_sonrasi_degismez() {
    // Kabuk arenayi bir kez ayirir; komutlar yeniden tahsis etmemeli.
    let (metin, _) = kabugu_kos("bellek\nkos SELAM\nls\nbellek\ncikis\n");
    let adet = metin.matches("arena     : 0x000040CC\n").count();
    assert_eq!(adet, 2, "arena isaretcisi kaymis: {metin}");
}

// --- Ayrıştırma ve kenar durumlar ---------------------------------------------

#[test]
fn bos_satirlar_yoksayilir() {
    let (metin, kod) = kabugu_kos("\n\n\ncikis\n");
    assert_eq!(metin.matches("ceky-os> ").count(), 4, "{metin}");
    assert!(!metin.contains("bilinmeyen"), "{metin}");
    assert_eq!(kod, Some(0));
}

#[test]
fn bilinmeyen_komut_bildirilir() {
    let (metin, kod) = kabugu_kos("zipzip\ncikis\n");
    assert!(metin.contains("bilinmeyen komut: zipzip\n"), "{metin}");
    assert_eq!(kod, Some(0));
}

#[test]
fn komut_onekleri_yanlislikla_eslesmez() {
    // "l" ile "lsx", "ls"e; "cik" de "cikis"a benzemez.
    let (metin, kod) = kabugu_kos("lsx\ncik\ncikis\n");
    assert!(metin.contains("bilinmeyen komut: lsx\n"), "{metin}");
    assert!(metin.contains("bilinmeyen komut: cik\n"), "{metin}");
    assert_eq!(kod, Some(0));
}

#[test]
fn cikis_sistemi_sifir_koduyla_kapatir() {
    let (metin, kod) = kabugu_kos("cikis\n");
    assert!(metin.ends_with("ceky-os> cikis\n"), "{metin}");
    assert_eq!(kod, Some(0));
}

// --- kod_cagir ilkelinin kendisi ----------------------------------------------

/// `.flow` kaynağını diskle birlikte koşturur.
fn diskli_kos(kaynak: &str, disk: DiskAygiti) -> (String, Option<u32>) {
    let gecici = std::env::temp_dir().join(format!(
        "ceky_kodcagir_{}_{}.flow",
        std::process::id(),
        kaynak.len()
    ));
    std::fs::write(&gecici, kaynak).expect("gecici kaynak yazilir");
    let sonuc = std::panic::catch_unwind(|| {
        flow_ikili(
            &[gecici.to_str().expect("utf-8 yol")],
            UretimAyarlari::default(),
        )
    });
    let _ = std::fs::remove_file(&gecici);
    let ikili = sonuc.unwrap_or_else(|_| panic!("kaynak derlenmeli"));

    let mut cpu = Cpu::yeni();
    let io = TamponIo::yeni();
    let cikti = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.disk_tak(Some(disk));
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
    cpu.calistir(1_000_000).expect("tuzaksiz bitmeli");
    let metin = String::from_utf8(cikti.lock().unwrap().clone()).expect("ASCII");
    (metin, cpu.cikis_kodu())
}

/// `kod_cagir` testleri icin **parcalanmamis** CekyFS diski.
///
/// Bu testler dosya sistemini degil dolayli cagriyi siniyor, bu yuzden
/// zincir takibi yerine ardisik okuma yetiyor; `delik = 0` ayiriciyi
/// pes pese yerlestirmeye zorlar.
fn ardisik_disk(ad: &str, ikili: &Ikili) -> (DiskAygiti, u32) {
    use crate::cekyfs_imaji::{imaj_uret, Dugum};
    let kok = Dugum::dizin().ekle(ad, Dugum::program(ikili.clone()));
    let imaj = imaj_uret(&kok, 256, 0).expect("imaj uretilmeli");
    let g = crate::cevre::cekyfs::Imaj::yeni(&imaj.sozcukler);
    let ilk = g
        .kok()
        .expect("kok dizin")
        .into_iter()
        .find(|k| k.ad == ad)
        .expect("kayit")
        .ilk_sektor;
    let disk = DiskAygiti::imajdan(&imaj.bayta_cevir()).expect("imaj okunmali");
    (disk, ilk)
}

/// SELAM'i 0x2000'e yukleyen `.flow` parcasi; ilk sektor ve adet imajdan gelir.
fn selami_yukle_kaynagi(ilk: u32, adet: usize) -> String {
    format!(
        "    @io[0xFE15] <~ 1\n    \
         0 ~> cell i\n    \
         loop i < {adet} =>\n        \
         @io[0xFE10] <~ ({ilk} + i)\n        \
         @io[0xFE11] <~ (0x40002000 + (i * 64))\n        \
         @io[0xFE12] <~ 1\n        \
         i + 1 ~> i\n    \
         [: end :]\n    \
         @io[0xFE15] <~ 0\n"
    )
}

#[test]
fn kod_cagir_diskten_yuklenen_programa_dalip_geri_doner() {
    let selam = selam_ikili();
    let (disk, ilk) = ardisik_disk("SELAM", &selam);
    let kaynak = format!(
        "include \"kutuphane/stdlib.flow\"\n\
         entry main =>\n    \
         print_pack(\"ONCE\" as pack)\n    \
         print_nl()\n\
         {}    \
         kod_cagir(0x2000)\n    \
         print_pack(\"SONR\" as pack)\n    \
         print_nl()\n    \
         @io[0xFE04] <~ 0\n[: end :]\n",
        selami_yukle_kaynagi(ilk, sektor_adedi(&selam))
    );
    let (metin, kod) = diskli_kos(&kaynak, disk);
    assert_eq!(metin, format!("ONCE\n{SELAM_METNI}\nSONR\n"));
    assert_eq!(kod, Some(0), "kod_cagir sonrasi akis devam etmeli");
}

#[test]
fn kod_cagir_ust_uste_cagrilabilir() {
    // Trambolin her cagrida yeniden yamalanir; ikinci cagri da calismali.
    let selam = selam_ikili();
    let (disk, ilk) = ardisik_disk("SELAM", &selam);
    let kaynak = format!(
        "entry main =>\n\
         {}    \
         kod_cagir(0x2000)\n    \
         kod_cagir(0x2000)\n    \
         @io[0xFE04] <~ 0\n[: end :]\n",
        selami_yukle_kaynagi(ilk, sektor_adedi(&selam))
    );
    let (metin, kod) = diskli_kos(&kaynak, disk);
    assert_eq!(metin.matches(SELAM_METNI).count(), 2, "{metin}");
    assert_eq!(kod, Some(0));
}

#[test]
fn altprogram_yerelleri_cagiranin_penceresini_bozmaz() {
    // Altprogram uc yerel birakarak biter; DON'dan onceki AT temizligi
    // olmasa cagiranin yerelleri kayar ve yanlis deger basilirdi.
    let gecici = std::env::temp_dir().join(format!("ceky_altyerel_{}.flow", std::process::id()));
    std::fs::write(
        &gecici,
        "include \"kutuphane/stdlib.flow\"\n         entry main =>\n             11 ~> cell a\n             22 ~> cell b\n             33 ~> cell c\n             print_int(a + b + c)\n             print_nl()\n[: end :]\n",
    )
    .expect("gecici kaynak yazilir");
    let alt = flow_ikili(
        &[gecici.to_str().expect("utf-8 yol")],
        altprogram_ayarlari(),
    );
    let _ = std::fs::remove_file(&gecici);

    let (disk, ilk) = ardisik_disk("SELAM", &alt);
    let kaynak = format!(
        "include \"kutuphane/stdlib.flow\"\n\
         entry main =>\n    \
         7 ~> cell x\n    \
         9 ~> cell y\n\
         {}    \
         kod_cagir(0x2000)\n    \
         print_int(x)\n    \
         print_int(y)\n    \
         print_nl()\n    \
         @io[0xFE04] <~ 0\n[: end :]\n",
        selami_yukle_kaynagi(ilk, sektor_adedi(&alt))
    );
    let (metin, kod) = diskli_kos(&kaynak, disk);
    assert_eq!(metin, "66\n79\n", "cagiranin yerelleri bozuldu: {metin}");
    assert_eq!(kod, Some(0));
}

// --- Kıyaslama paketi (ornekler/bench.flow) -----------------------------------
//
// Bağımsız koşular da burada duruyor: derleme/disk/emülatör boru hattını kuran
// yardımcılar bu modülde.

/// `.flow` ikilisini diske gerek duymadan koşturur.
fn ikiliyi_kos(ikili: &Ikili, azami_adim: u64) -> (String, Option<u32>) {
    let mut cpu = Cpu::yeni();
    let io = TamponIo::yeni();
    let cikti = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.ikiliyi_yukle(ikili).expect("ikili yuklenmeli");
    let durum = cpu
        .calistir(azami_adim)
        .unwrap_or_else(|t| panic!("tuzak: {t}"));
    assert!(
        matches!(durum, CalismaDurumu::Durdu(_)),
        "program durmadi: {durum:?}"
    );
    let metin = String::from_utf8(cikti.lock().unwrap().clone()).expect("ASCII cikti");
    (metin, cpu.cikis_kodu())
}

/// Rapordaki `  <etiket> ... : <sayi>` satırından sayıyı çeker.
fn olcum(blok: &str, etiket: &str) -> i64 {
    let satir = blok
        .lines()
        .find(|l| l.trim_start().starts_with(etiket))
        .unwrap_or_else(|| panic!("'{etiket}' satiri yok:\n{blok}"));
    let (_, deger) = satir.rsplit_once(':').expect("iki nokta");
    deger
        .trim()
        .trim_end_matches(" adim")
        .parse()
        .unwrap_or_else(|e| panic!("'{satir}' sayiya cevrilemedi: {e}"))
}

/// Raporu iki teste ayırır.
fn bloklar(metin: &str) -> (String, String) {
    let (bir, iki) = metin
        .split_once("[2/2]")
        .unwrap_or_else(|| panic!("ikinci test blogu yok:\n{metin}"));
    (bir.to_string(), iki.to_string())
}

#[test]
fn bench_bagimsiz_rapor_uretir() {
    let (metin, _) = ikiliyi_kos(&flow_ikili(&["ornekler/bench.flow"], UretimAyarlari::default()), 30_000_000);

    assert!(metin.starts_with(&format!("{}\n   CEKY 31-BIT BENCHMARK SUITE\n", "=".repeat(40))), "{metin}");
    assert!(metin.contains("[1/2] Spill-Heavy: fib(18)\n"), "{metin}");
    assert!(metin.contains("[2/2] In-Window: collatz(1..500)\n"), "{metin}");
    assert!(metin.ends_with("BENCHMARK TAMAMLANDI (CIKIS: 0)\n"), "{metin}");

    let (bir, iki) = bloklar(&metin);
    // Sartnamedeki dogrulanabilir degerler.
    assert_eq!(olcum(&bir, "Sonuc"), 2584, "fib(18)");
    assert_eq!(olcum(&iki, "En Uzun"), 143, "1..500 icin en uzun Collatz zinciri");
}

#[test]
fn bench_fib_dokulme_dolma_dengesini_korur() {
    let (metin, _) = ikiliyi_kos(&flow_ikili(&["ornekler/bench.flow"], UretimAyarlari::default()), 30_000_000);
    let (bir, _) = bloklar(&metin);

    let dokulme = olcum(&bir, "Dokulme");
    let dolma = olcum(&bir, "Dolma");
    assert!(dokulme > 1000, "ozyinelemeli fib pencereyi tasirmali: {dokulme}");
    // Yigin cagri oncesindeki derinligine dondugu icin her dokulen sozcuk
    // geri cekilmis olmalidir.
    assert_eq!(dokulme, dolma, "dokulme/dolma dengesi bozuldu:\n{bir}");

    let komut = olcum(&bir, "Komut");
    assert!(komut > dokulme, "komut sayisi dokulmeden buyuk olmali");
}

#[test]
fn bench_collatz_bagimsiz_kosuda_dokulmez() {
    let (metin, _) = ikiliyi_kos(&flow_ikili(&["ornekler/bench.flow"], UretimAyarlari::default()), 30_000_000);
    let (_, iki) = bloklar(&metin);

    assert_eq!(olcum(&iki, "Dokulme"), 0, "in-window is yuku dokulmemeli:\n{iki}");
    assert_eq!(olcum(&iki, "Dolma"), 0, "{iki}");
    assert!(iki.contains("Spill/Op : % 0.0"), "{iki}");
}

#[test]
fn bench_olcumler_toplam_komut_sayisinin_altinda_kalir() {
    // Sayac sifirlanmasaydi ikinci olcum birincisini de icerir ve iki olcumun
    // toplami makinenin toplam komut sayisini asardi.
    let ikili = flow_ikili(&["ornekler/bench.flow"], UretimAyarlari::default());
    let (metin, _) = ikiliyi_kos(&ikili, 30_000_000);
    let (bir, iki) = bloklar(&metin);

    let mut cpu = Cpu::yeni();
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
    cpu.calistir(30_000_000).expect("tuzaksiz bitmeli");
    let toplam = cpu.dongu() as i64;

    let birinci = olcum(&bir, "Komut");
    let ikinci = olcum(&iki, "Komut");
    assert!(birinci > 0 && ikinci > 0);
    assert!(
        birinci + ikinci < toplam,
        "olcumler birikmis gorunuyor: {birinci} + {ikinci} >= {toplam}"
    );
}

#[test]
fn sayac_sifirlamasi_flow_katmanindan_gorunur() {
    // Ayni is yuku iki kez olculur; arada SAYAC_KOMUT sifirlanir. Sifirlama
    // calismasaydi ikinci olcum birincinin yaklasik iki kati olurdu.
    let gecici = std::env::temp_dir().join(format!("ceky_sayac_{}.flow", std::process::id()));
    std::fs::write(
        &gecici,
        "include \"kutuphane/stdlib.flow\"\n\
         flow yuk() =>\n    \
         0 ~> cell i\n    \
         loop i < 200 =>\n        i + 1 ~> i\n    [: end :]\n[: end :]\n\
         entry main =>\n    \
         @io[0xFE09] <~ 0\n    \
         yuk()\n    \
         @io[0xFE09] ~> cell a\n    \
         @io[0xFE09] <~ 0\n    \
         yuk()\n    \
         @io[0xFE09] ~> cell b\n    \
         print_int(a)\n    \
         print_nl()\n    \
         print_int(b)\n    \
         print_nl()\n[: end :]\n",
    )
    .expect("gecici kaynak yazilir");
    let ikili = flow_ikili(
        &[gecici.to_str().expect("utf-8 yol")],
        UretimAyarlari::default(),
    );
    let _ = std::fs::remove_file(&gecici);

    let (metin, _) = ikiliyi_kos(&ikili, 1_000_000);
    let sayilar: Vec<i64> = metin
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.parse().expect("sayi"))
        .collect();
    assert_eq!(sayilar.len(), 2, "{metin}");
    let (a, b) = (sayilar[0], sayilar[1]);
    assert!(a > 200, "is yuku olculmus olmali: {a}");
    // Ikinci olcum, arada birkac komut fark disinda birincinin aynisi olmali.
    assert!(
        (a - b).abs() <= 8,
        "sayac sifirlanmamis gorunuyor: {a} -> {b}"
    );
}

#[test]
fn bench_kabuk_altinda_kosup_geri_doner() {
    // Sartname 4: kos BENCH bitince istem guvenle geri gelmelidir.
    let bench = flow_ikili(&["ornekler/bench.flow"], altprogram_ayarlari());
    let disk = diski_kur(&[("BENCH".to_string(), bench)]);
    let (metin, kod) = kabugu_diskle_kos("kos BENCH\nls\nbellek\ncikis\n", disk);

    assert!(metin.contains("CEKY 31-BIT BENCHMARK SUITE"), "{metin}");
    assert!(metin.contains("BENCHMARK TAMAMLANDI (CIKIS: 0)\n"), "{metin}");

    // Sartname 5.2: kabugun penceresi kaymamis olmali.
    let sonrasi = metin
        .split("BENCHMARK TAMAMLANDI (CIKIS: 0)")
        .nth(1)
        .unwrap_or("");
    assert!(sonrasi.contains("[PROGRAMLAR]\n  1. BENCH"), "ls bozuldu: {metin}");
    assert!(sonrasi.contains("arena     : 0x000040CC\n"), "arena kaydi: {metin}");
    assert_eq!(kod, Some(0), "kabuk kendi 'cikis' komutuyla kapanmali");
}

#[test]
fn bench_kabuk_altinda_in_window_is_yuku_de_dokulur() {
    // Pencere kuresel bir kaynaktir: kabugun kendi cercevesi (~5 yuva) altta
    // durdugu icin bagimsiz kosuda sifir dokulen is yuku burada dokulur.
    // Bu bir gerileme degil, mimarinin olculen davranisidir.
    let bench = flow_ikili(&["ornekler/bench.flow"], altprogram_ayarlari());
    let disk = diski_kur(&[("BENCH".to_string(), bench)]);
    let (metin, _) = kabugu_diskle_kos("kos BENCH\ncikis\n", disk);
    let (_, iki) = bloklar(&metin);

    assert_eq!(olcum(&iki, "En Uzun"), 143, "sonuc yine dogru olmali");
    assert!(
        olcum(&iki, "Dokulme") > 0,
        "derin cagiran altinda dokulme beklenir:\n{iki}"
    );
}

// --- Taban pencere bütçesi (ornekler/collatz_opt.flow) ------------------------

/// Kabuğun altprograma bıraktığı taban yuva sayısı.
///
/// `main`'in `ws`'i ve `tanindi`'si + `komut_kos`'un `ws`'i ve `t`'si.
/// `src/dil/kod_uretec.rs` bu değeri `--taban-pencere` ile alır.
const KABUK_TABAN_PENCERESI: usize = 4;

/// Kabuğun altında koşan, bütçeye derlenmiş bir programın ayarları.
fn butceli_altprogram_ayarlari() -> UretimAyarlari {
    UretimAyarlari {
        kod_tabani: DISK_KOD_TABANI,
        altprogram: true,
        taban_pencere: KABUK_TABAN_PENCERESI,
        ..Default::default()
    }
}

/// Kabuğu koşturur ve programın `@data` çerçevesini de geri verir.
///
/// Çerçeve `alloc` ile arenadan alındığı için tabanı arena işaretçisinden
/// geriye sayılarak bulunur; adres sabit yazılmaz.
fn kabugu_kosup_cerceve_oku(
    komutlar: &str,
    disk: DiskAygiti,
    cerceve_boyu: u32,
) -> (String, Vec<u32>) {
    let ikili = kabuk();
    let mut cpu = Cpu::yeni();
    let io = TamponIo::girdiyle(komutlar.as_bytes());
    let cikti = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.disk_tak(Some(disk));
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
    cpu.calistir(40_000_000).expect("tuzaksiz bitmeli");

    let arena = cpu.bellek_oku(crate::dil::kod_uretec::VERI_TABANI).expect("arena");
    let taban = arena - cerceve_boyu;
    let cerceve = (0..cerceve_boyu)
        .map(|i| cpu.bellek_oku(taban + i).expect("cerceve sozcugu"))
        .collect();
    let metin = String::from_utf8(cikti.lock().unwrap().clone()).expect("ASCII");
    (metin, cerceve)
}

#[test]
fn collatz_opt_kabuk_altinda_hic_dokulmez() {
    // Sartname 5.B: ayni is yuku butcesiz surumde 325348 sozcuk dokuyor.
    let ikili = flow_ikili(&["ornekler/collatz_opt.flow"], butceli_altprogram_ayarlari());
    let disk = diski_kur(&[("COLLATZ".to_string(), ikili)]);
    let (metin, f) = kabugu_kosup_cerceve_oku("kos COLLATZ\ncikis\n", disk, 8);

    assert!(metin.contains("kos COLLATZ\n.\n"), "program calismadi: {metin}");
    assert_eq!(f[0], 143, "1..500 icin en uzun Collatz zinciri");
    assert_eq!(f[5], 0, "SAYAC_DOKULME sifir olmali (olculen: {})", f[5]);
    assert_eq!(f[6], 0, "SAYAC_DOLMA sifir olmali (olculen: {})", f[6]);
    assert!(f[7] > 100_000, "is yuku gercekten kosmus olmali: {}", f[7]);
}

#[test]
fn butcesiz_surum_ayni_kabuk_altinda_dokulur() {
    // Karsilastirma noktasi: bench.flow'daki collatz cagri zinciri 7 yuvadir,
    // kabugun 4 yuvalik tabaniyla toplam 11 eder ve dokulme kacinilmazdir.
    let bench = flow_ikili(&["ornekler/bench.flow"], altprogram_ayarlari());
    let disk = diski_kur(&[("BENCH".to_string(), bench)]);
    let (metin, _) = kabugu_diskle_kos("kos BENCH\ncikis\n", disk);
    let (_, iki) = bloklar(&metin);
    assert!(
        olcum(&iki, "Dokulme") > 100_000,
        "butcesiz surum dokulmeliydi:\n{iki}"
    );
}

#[test]
fn collatz_opt_butce_asilirsa_derlenmez() {
    // Bir yuva daha dar bir taban, ayni kaynagi reddeder.
    let ayarlar = UretimAyarlari {
        taban_pencere: KABUK_TABAN_PENCERESI + 1,
        ..butceli_altprogram_ayarlari()
    };
    let hata = crate::dil::derle_dosyalari_ayarli(&[PathBuf::from("ornekler/collatz_opt.flow")], ayarlar)
        .expect_err("bir yuva dar butce reddedilmeli")
        .mesaj;
    assert!(hata.contains("exceeds window budget"), "{hata}");
    assert!(hata.contains("leaves only 3"), "{hata}");
}

// --- Otomatik çerçeve tahliyesi ------------------------------------------------

/// Kabuğu koşturur; altprogramın kod alanına girdiği anda telemetri
/// sayaçlarını sıfırlar, böylece ölçüm yalnızca altprogramı kapsar.
///
/// Kabuğun kendi çağrı zinciri 17 yuvadır ve açılışta dökülür; sayaç
/// sıfırlanmasaydı ölçüm onu da sayardı.
fn altprogrami_olcerek_kos(komutlar: &str, disk: DiskAygiti) -> (String, u64, u64) {
    let ikili = kabuk();
    let mut cpu = Cpu::yeni();
    let io = TamponIo::girdiyle(komutlar.as_bytes());
    let cikti = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.disk_tak(Some(disk));
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");

    let alt_taban = crate::KOD_BITI | DISK_KOD_TABANI;
    let mut girdi = false;
    for _ in 0..40_000_000u64 {
        if cpu.calisiyor {
            cpu.adimi_calistir().expect("tuzaksiz yurumeli");
        } else {
            break;
        }
        if !girdi && cpu.sk >= alt_taban {
            cpu.bellek_yaz(crate::cevre::MMIO_SAYAC_DOKULME, 0).unwrap();
            cpu.bellek_yaz(crate::cevre::MMIO_SAYAC_DOLMA, 0).unwrap();
            girdi = true;
        }
    }
    assert!(girdi, "altprogram hic calismadi");
    let metin = String::from_utf8(cikti.lock().unwrap().clone()).expect("ASCII");
    (metin, cpu.sayac_dokulme(), cpu.sayac_dolma())
}

#[test]
fn stdlib_kabuk_altinda_cerceveyle_hic_dokulmez() {
    // Sartname 5.B: zengin bir stdlib programi dar taban pencerede sifir
    // donanimsal dokulmeyle kosmali.
    let demo = flow_ikili(
        &["kutuphane/stdlib.flow", "ornekler/demo_stdlib.flow"],
        butceli_altprogram_ayarlari(),
    );
    let disk = diski_kur(&[("DEMO".to_string(), demo)]);
    let (metin, dokulme, dolma) = altprogrami_olcerek_kos("kos DEMO\ncikis\n", disk);

    assert!(
        metin.contains("CEKY\n7F00ABCD\n0\n123456\n-9876\n"),
        "cikti bozuldu: {metin}"
    );
    assert_eq!(dokulme, 0, "SAYAC_DOKULME sifir olmali");
    assert_eq!(dolma, 0, "SAYAC_DOLMA sifir olmali");
}

#[test]
fn stdlib_cercevesiz_ayni_kabuk_altinda_dokulur() {
    // Karsilastirma: taban bildirilmeden derlenen ayni program pencereyi tasar.
    let demo = flow_ikili(
        &["kutuphane/stdlib.flow", "ornekler/demo_stdlib.flow"],
        UretimAyarlari {
            kod_tabani: DISK_KOD_TABANI,
            altprogram: true,
            ..Default::default()
        },
    );
    let disk = diski_kur(&[("DEMO".to_string(), demo)]);
    let (metin, dokulme, _) = altprogrami_olcerek_kos("kos DEMO\ncikis\n", disk);
    assert!(metin.contains("123456\n-9876\n"), "{metin}");
    assert!(dokulme > 0, "cercevesiz surum dokulmeliydi");
}
