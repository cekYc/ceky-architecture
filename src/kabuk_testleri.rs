//! `ornekler/sh.flow` kabuğunun uçtan uca testleri.
//!
//! Her test gerçek boruyu kurar: `.flow` kaynağı derlenir, `.ceky` montajı
//! ikiliye çevrilir, diskten bir imaj üretilir, emülatör diski takar ve komut
//! satırı UART kuyruğundan beslenir. Kaynaklar dosya sisteminden okunur;
//! `cargo test` paket kökünde koştuğu için göreceli yollar çözülür.

#![cfg(test)]

use std::path::PathBuf;

use crate::cevre::TamponIo;
use crate::disk_imaji::imaj_olustur_secenekli;
use crate::ikili::Ikili;
use crate::{CalismaDurumu, Cpu, DiskAygiti};

/// Diskten yüklenen programların kod tabanı; kabuğun kodunun üstünde durur.
const DISK_KOD_TABANI: u32 = 0x2000;

/// `.flow` kaynaklarını derleyip ikiliye çevirir.
fn flow_ikili(yollar: &[&str], kod_tabani: u32) -> Ikili {
    let yollar: Vec<PathBuf> = yollar.iter().map(PathBuf::from).collect();
    let (montaj, _) = crate::dil::derle_dosyalari_tabanli(&yollar, true, kod_tabani)
        .unwrap_or_else(|h| panic!("derleme basarili olmali: {h}"));
    crate::derleyici::derle(&montaj)
        .unwrap_or_else(|h| panic!("uretilen montaj derlenmeli: {h}\n{montaj}"))
}

/// `.ceky` kaynağını ikiliye çevirir.
fn ceky_ikili(yol: &str) -> Ikili {
    let kaynak = std::fs::read_to_string(yol).unwrap_or_else(|e| panic!("{yol} okunmali: {e}"));
    crate::derleyici::derle(&kaynak).unwrap_or_else(|h| panic!("{yol} derlenmeli: {h}"))
}

/// Kabuğun ikilisi.
fn kabuk() -> Ikili {
    flow_ikili(&["ornekler/sh.flow"], 0)
}

/// Testlerin kullandığı disk: DEMO kendi `CIKIS`'ini yazıp makineyi durdurur,
/// SELAM ise `DON` ile kabuğa geri döner.
fn disk() -> DiskAygiti {
    diski_kur(&[
        (
            "DEMO".to_string(),
            flow_ikili(&["ornekler/demo_stdlib.flow"], DISK_KOD_TABANI),
        ),
        ("SELAM".to_string(), ceky_ikili("ornekler/selam.ceky")),
    ])
}

fn diski_kur(programlar: &[(String, Ikili)]) -> DiskAygiti {
    let imaj = imaj_olustur_secenekli(programlar, true).expect("imaj uretilmeli");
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
    assert!(metin.contains("[PROGRAMLAR]\n  1. DEMO     (7 sektor)\n"), "{metin}");
    assert!(metin.contains("  2. SELAM    (1 sektor)\n"), "{metin}");
    // 3) Diskten yuklenen programin ciktisi konsolda gorunur.
    assert!(metin.contains("CEKY\n7F00ABCD\n0\n123456\n-9876\n"), "{metin}");
    // 4) Kabuk 0 koduyla sonlanir. DEMO kendi CIKIS'ini yazdigi icin makineyi
    //    o durdurur; sondaki "cikis" satiri okunmadan kalir.
    assert_eq!(kod, Some(0));
}

#[test]
fn donen_program_sonrasi_kabuk_devam_eder() {
    // SELAM, DUR/CIKIS yerine DON ile bittigi icin denetim kabuga geri gelir.
    let (metin, kod) = kabugu_kos("kos SELAM\nls\ncikis\n");
    assert!(
        metin.contains("[SELAM: diskten yuklendim, kabuga donuyorum]\n"),
        "{metin}"
    );
    // Programdan sonra istem yeniden basilmis ve ls islenmis olmali.
    let sonrasi = metin.split("kabuga donuyorum]\n").nth(1).unwrap_or("");
    assert!(sonrasi.contains("[PROGRAMLAR]"), "kabuk devam etmedi: {metin}");
    assert_eq!(kod, Some(0), "kabuk kendi 'cikis' komutuyla kapanmali");
}

// --- ls / liste ---------------------------------------------------------------

#[test]
fn ls_bos_diskte_yalnizca_basligi_basar() {
    let disk = diski_kur(&[("SELAM".to_string(), ceky_ikili("ornekler/selam.ceky"))]);
    let (metin, _) = kabugu_diskle_kos("ls\ncikis\n", disk);
    assert!(metin.contains("[PROGRAMLAR]\n  1. SELAM    (1 sektor)\n"), "{metin}");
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
        flow_ikili(&["ornekler/demo_stdlib.flow"], 0),
    )]);
    let (metin, kod) = kabugu_diskle_kos("kos SIFIR\ncikis\n", disk);
    assert!(metin.contains("[YUKLEME OFSETI KABUGA CAKISIR]\n"), "{metin}");
    // Kabuk hayatta kaldi ve kendi cikisiyla kapandi.
    assert_eq!(kod, Some(0));
}

#[test]
fn kos_fazla_bosluga_dayanir() {
    let (metin, _) = kabugu_kos("   kos    SELAM   \ncikis\n");
    assert!(metin.contains("[SELAM: diskten yuklendim"), "{metin}");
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
        flow_ikili(&[gecici.to_str().expect("utf-8 yol")], 0)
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

#[test]
fn kod_cagir_diskten_yuklenen_programa_dalip_geri_doner() {
    // SELAM tek sektordur ve 0x2000 tabani icin derlenmistir.
    let disk = diski_kur(&[("SELAM".to_string(), ceky_ikili("ornekler/selam.ceky"))]);
    let kaynak = "include \"kutuphane/stdlib.flow\"\n                  entry main =>\n                      print_pack(\"ONCE\" as pack)\n                      print_nl()\n                      @io[0xFE15] <~ 1\n                      @io[0xFE10] <~ 1\n                      @io[0xFE11] <~ 0x40002000\n                      @io[0xFE12] <~ 1\n                      @io[0xFE15] <~ 0\n                      kod_cagir(0x2000)\n                      print_pack(\"SONR\" as pack)\n                      print_nl()\n                      @io[0xFE04] <~ 0\n[: end :]\n";
    let (metin, kod) = diskli_kos(kaynak, disk);
    assert_eq!(
        metin,
        "ONCE\n[SELAM: diskten yuklendim, kabuga donuyorum]\nSONR\n"
    );
    assert_eq!(kod, Some(0), "kod_cagir sonrasi akis devam etmeli");
}

#[test]
fn kod_cagir_ust_uste_cagrilabilir() {
    // Trambolin her cagrida yeniden yamalanir; ikinci cagri da calismali.
    let disk = diski_kur(&[("SELAM".to_string(), ceky_ikili("ornekler/selam.ceky"))]);
    let kaynak = "entry main =>\n                      @io[0xFE15] <~ 1\n                      @io[0xFE10] <~ 1\n                      @io[0xFE11] <~ 0x40002000\n                      @io[0xFE12] <~ 1\n                      @io[0xFE15] <~ 0\n                      kod_cagir(0x2000)\n                      kod_cagir(0x2000)\n                      @io[0xFE04] <~ 0\n[: end :]\n";
    let (metin, kod) = diskli_kos(kaynak, disk);
    assert_eq!(metin.matches("[SELAM:").count(), 2, "{metin}");
    assert_eq!(kod, Some(0));
}
