//! Standart kütüphanenin ve `include` düzeneğinin testleri.
//!
//! Testler `kutuphane/stdlib.flow` dosyasını gerçek dosya sisteminden okur;
//! `cargo test` paket kökünde çalıştığı için göreceli yollar çözülür.

#![cfg(test)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::cevre::TamponIo;
use crate::{CalismaDurumu, Cpu};

/// Testler paralel koştuğu için her çağrıya benzersiz bir geçici yol verir.
fn gecici_yol(onek: &str) -> PathBuf {
    static SAYAC: AtomicUsize = AtomicUsize::new(0);
    let no = SAYAC.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("ceky_{onek}_{}_{no}.flow", std::process::id()))
}

/// Standart kütüphaneyi verilen `entry` gövdesiyle birleştirip çalıştırır.
///
/// Girdi baytları konsol kuyruğuna konur; dönen değer (çıktı, çıkış kodu).
fn kutuphaneli_kos(govde: &str, girdi: &[u8]) -> (Vec<u8>, Option<u32>) {
    let program = format!("entry main =>\n{govde}\n    @io[0xFE04] <~ 0\n[: end :]\n");
    let gecici = gecici_yol("stdlib");
    std::fs::write(&gecici, &program).expect("gecici kaynak yazilir");

    let yollar = vec![PathBuf::from("kutuphane/stdlib.flow"), gecici.clone()];
    let sonuc = crate::dil::derle_dosyalari(&yollar, true);
    let _ = std::fs::remove_file(&gecici);
    let (asm, _) = sonuc.unwrap_or_else(|h| panic!("derleme basarili olmali: {h}"));

    let ikili = crate::derleyici::derle(&asm)
        .unwrap_or_else(|h| panic!("uretilen montaj derlenmeli: {h}\n{asm}"));
    let mut cpu = Cpu::yeni();
    let io = TamponIo::girdiyle(girdi);
    let cikti = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
    let durum = cpu
        .calistir(500_000)
        .unwrap_or_else(|t| panic!("tuzak: {t}\n{asm}"));
    assert!(
        matches!(durum, CalismaDurumu::Durdu(_)),
        "program durmadi: {durum:?}"
    );
    let baytlar = cikti.lock().unwrap().clone();
    (baytlar, cpu.cikis_kodu())
}

/// Kütüphaneli çalıştırmanın konsol çıktısını metin olarak verir.
fn cikti(govde: &str) -> String {
    let (baytlar, kod) = kutuphaneli_kos(govde, b"");
    assert_eq!(kod, Some(0), "program 0 ile cikmali");
    String::from_utf8(baytlar).expect("ASCII cikti")
}

// --- Şartnamedeki gösterim programı ------------------------------------------

#[test]
fn demo_stdlib_beklenen_ciktiyi_verir() {
    let (asm, _) =
        crate::dil::derle_dosyalari(&[PathBuf::from("ornekler/demo_stdlib.flow")], true)
            .expect("demo derlenmeli");
    let ikili = crate::derleyici::derle(&asm).expect("montaj derlenmeli");
    let mut cpu = Cpu::yeni();
    let io = TamponIo::yeni();
    let tampon = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
    cpu.calistir(500_000).expect("tuzaksiz bitmeli");

    let metin = String::from_utf8(tampon.lock().unwrap().clone()).expect("ASCII");
    assert_eq!(metin, "CEKY\n7F00ABCD\n0\n123456\n-9876\n");
    assert_eq!(cpu.cikis_kodu(), Some(0));
}

// --- A. Karakter ve dizgi çıktısı --------------------------------------------

#[test]
fn put_glyph_ve_print_nl() {
    assert_eq!(cikti("    put_glyph(65)\n    put_glyph(66)\n    print_nl()"), "AB\n");
}

#[test]
fn print_pack_dort_glifi_cozer() {
    assert_eq!(cikti("    print_pack(\"CEKY\" as pack)"), "CEKY");
    // Dörtten kısa metin null glifte durur.
    assert_eq!(cikti("    print_pack(\"Hi\" as pack)"), "Hi");
    assert_eq!(cikti("    print_pack(\"\" as pack)"), "");
}

#[test]
fn print_pack_glif_sirasi_sartnameye_uyar() {
    // Glif i, 7*i bitinden baslar: ilk karakter en dusuk bitlerde.
    let p = (b'A' as u32) | (b'B' as u32) << 7 | (b'C' as u32) << 14 | (b'D' as u32) << 21;
    assert_eq!(cikti(&format!("    print_pack({p} as pack)")), "ABCD");
}

#[test]
fn pack_null_var_bos_glifi_bulur() {
    // "ABCD" dolu, "AB" ise null tasir.
    assert_eq!(
        cikti("    print_int(pack_null_var(\"ABCD\" as pack))"),
        "0"
    );
    assert_eq!(cikti("    print_int(pack_null_var(\"AB\" as pack))"), "1");
}

#[test]
fn print_str_paketli_dizgiyi_basar() {
    // "MERHABA" -> ["MERH", "ABA\0"]; ikinci sozcukte null var, orada durur.
    let w0 = (b'M' as u32) | (b'E' as u32) << 7 | (b'R' as u32) << 14 | (b'H' as u32) << 21;
    let w1 = (b'A' as u32) | (b'B' as u32) << 7 | (b'A' as u32) << 14;
    let govde = format!(
        "    alloc s[4] in @data\n    {w0} ~> s[0]\n    {w1} ~> s[1]\n    print_str(s, 4)"
    );
    assert_eq!(cikti(&govde), "MERHABA");
}

#[test]
fn print_str_max_words_sinirina_uyar() {
    // Tamamen dolu iki sozcuk; max_words 1 verilirse yalnizca ilki basilir.
    let w = (b'A' as u32) | (b'B' as u32) << 7 | (b'C' as u32) << 14 | (b'D' as u32) << 21;
    let govde =
        format!("    alloc s[4] in @data\n    {w} ~> s[0]\n    {w} ~> s[1]\n    print_str(s, 1)");
    assert_eq!(cikti(&govde), "ABCD");
}

// --- B. Sayısal biçimlendirme -------------------------------------------------

#[test]
fn print_hex_sekiz_hane_basar() {
    assert_eq!(cikti("    print_hex(0x7F00ABCD)"), "7F00ABCD");
    assert_eq!(cikti("    print_hex(0)"), "00000000");
    assert_eq!(cikti("    print_hex(0x7FFFFFFF)"), "7FFFFFFF");
    assert_eq!(cikti("    print_hex(255)"), "000000FF");
}

#[test]
fn hex_hane_rakam_ve_harf_uretir() {
    assert_eq!(cikti("    put_glyph(hex_hane(0))"), "0");
    assert_eq!(cikti("    put_glyph(hex_hane(9))"), "9");
    assert_eq!(cikti("    put_glyph(hex_hane(10))"), "A");
    assert_eq!(cikti("    put_glyph(hex_hane(15))"), "F");
}

#[test]
fn print_int_pozitif_negatif_ve_sifir() {
    assert_eq!(cikti("    print_int(0)"), "0");
    assert_eq!(cikti("    print_int(7)"), "7");
    assert_eq!(cikti("    print_int(123456)"), "123456");
    assert_eq!(cikti("    print_int(-9876)"), "-9876");
    assert_eq!(cikti("    print_int(-1)"), "-1");
}

#[test]
fn print_int_31_bit_sinirlarinda() {
    // En buyuk pozitif sozcuk: 2^30 - 1.
    assert_eq!(cikti("    print_int(0x3FFFFFFF)"), "1073741823");
    assert_eq!(cikti("    print_int(-1048576)"), "-1048576");
}

#[test]
fn print_int_arka_arkaya_cagrilabilir() {
    assert_eq!(
        cikti("    print_int(12)\n    print_int(345)\n    print_int(-6)"),
        "12345-6"
    );
}

#[test]
fn print_int_dongude_tahsis_yapmaz() {
    // `alloc` serbest birakmayan bir bump ayiricidir; print_int hicbir tahsis
    // yapmadigi icin cok sayida cagri veri alanini tuketmemeli.
    let govde = "    0 ~> cell i
                     loop i < 3000 =>
                         print_int(7)
                         i + 1 ~> i
                     [: end :]";
    let (baytlar, kod) = kutuphaneli_kos(govde, b"");
    assert_eq!(kod, Some(0), "3000 cagri tuzaksiz bitmeli");
    assert_eq!(baytlar.len(), 3000);
    assert!(baytlar.iter().all(|&b| b == b'7'));
}

// --- C. Konsol girdisi --------------------------------------------------------

#[test]
fn get_glyph_bekleyip_okur() {
    let (baytlar, kod) = kutuphaneli_kos("    put_glyph(get_glyph())", b"Z");
    assert_eq!(String::from_utf8_lossy(&baytlar), "Z");
    assert_eq!(kod, Some(0));
}

#[test]
fn read_line_yankilar_ve_tampona_yazar() {
    let govde = "    alloc b[8] in @data\n    \
                 read_line(b, 8) ~> (cell n)\n    \
                 print_nl()\n    \
                 print_int(n)\n    \
                 print_nl()\n    \
                 put_glyph(b[0] as glyph)\n    \
                 put_glyph(b[2] as glyph)";
    let (baytlar, kod) = kutuphaneli_kos(govde, b"merhaba\n");
    // Once yanki, sonra okunan adet, sonra tampondan iki glif.
    assert_eq!(String::from_utf8_lossy(&baytlar), "merhaba\n7\nmr");
    assert_eq!(kod, Some(0));
}

#[test]
fn read_line_max_len_sinirinda_durur() {
    let govde = "    alloc b[8] in @data\n    \
                 read_line(b, 3) ~> (cell n)\n    \
                 print_nl()\n    \
                 print_int(n)";
    let (baytlar, _) = kutuphaneli_kos(govde, b"abcdef\n");
    assert_eq!(String::from_utf8_lossy(&baytlar), "abc\n3");
}

// --- include düzeneği ---------------------------------------------------------

#[test]
fn include_kutuphaneyi_getirir() {
    let program = crate::dil::dosyadan_program(Path::new("ornekler/demo_stdlib.flow"))
        .expect("include cozulmeli");
    let adlar: Vec<String> = program
        .declarations
        .iter()
        .map(|d| match d {
            crate::dil::ast::Decl::Flow(a) => a.name.clone(),
            crate::dil::ast::Decl::Entry(g) => format!("entry {}", g.name),
            crate::dil::ast::Decl::Kesme(k) => format!("kesme {}", k.vektor),
        })
        .collect();
    assert!(adlar.contains(&"print_int".to_string()), "{adlar:?}");
    assert!(adlar.contains(&"entry main".to_string()), "{adlar:?}");
    // Dahil edilenler once gelir.
    assert!(
        adlar.iter().position(|a| a == "put_glyph")
            < adlar.iter().position(|a| a == "entry main"),
        "{adlar:?}"
    );
}

#[test]
fn ayni_dosya_bir_kez_dahil_edilir() {
    // Iki kez include eden bir kaynak, yinelenen flow tanimi uretmemeli.
    let gecici = gecici_yol("iki_include");
    std::fs::write(
        &gecici,
        "include \"kutuphane/stdlib.flow\"\ninclude \"kutuphane/stdlib.flow\"\n\
         entry main =>\n    put_glyph(65)\n    @io[0xFE04] <~ 0\n[: end :]\n",
    )
    .unwrap();
    let sonuc = crate::dil::derle_dosyalari(std::slice::from_ref(&gecici), true);
    let _ = std::fs::remove_file(&gecici);
    assert!(sonuc.is_ok(), "include-once calismali: {:?}", sonuc.err());
}

#[test]
fn coklu_kaynak_tek_program_gibi_derlenir() {
    // CLI'nin `ceky derle-flow kutuphane/stdlib.flow prog.flow` yolu.
    let gecici = gecici_yol("coklu");
    std::fs::write(
        &gecici,
        "entry main =>\n    print_int(42)\n    @io[0xFE04] <~ 0\n[: end :]\n",
    )
    .unwrap();
    let yollar = vec![PathBuf::from("kutuphane/stdlib.flow"), gecici.clone()];
    let sonuc = crate::dil::derle_dosyalari(&yollar, true);
    let _ = std::fs::remove_file(&gecici);
    assert!(sonuc.is_ok(), "{:?}", sonuc.err());
}

#[test]
fn eksik_include_bildirilir() {
    let gecici = gecici_yol("eksik");
    std::fs::write(&gecici, "include \"yok/olmayan.flow\"\nentry m =>\n[: end :]\n").unwrap();
    let sonuc = crate::dil::dosyadan_program(&gecici);
    let _ = std::fs::remove_file(&gecici);
    let hata = sonuc.expect_err("eksik include hata vermeli");
    assert!(hata.mesaj.contains("include cozulemedi"), "{}", hata.mesaj);
}

#[test]
fn metinden_derleme_include_kabul_etmez() {
    let hata = crate::dil::derle_metne("include \"a.flow\"\nentry m =>\n[: end :]", "t.flow")
        .expect_err("metinden derleme include cozemez");
    assert!(
        hata.mesaj.contains("yalnizca dosyadan derlerken"),
        "{}",
        hata.mesaj
    );
}

#[test]
fn include_bos_yol_reddedilir() {
    let hata = crate::dil::parse("include \"\"\nentry m =>\n[: end :]", "t.flow")
        .expect_err("bos yol reddedilmeli");
    assert!(hata.mesaj.contains("bos bir yol"), "{}", hata.mesaj);
}

// --- Kütüphanenin mimari kısıtlara uyumu --------------------------------------

#[test]
fn kutuphane_pencere_sinirini_asmaz() {
    // Kod uretimi 8 yuvayi asan bir erisim bulursa hata verir; kutuphanenin
    // tamami sorunsuz uretilebilmeli.
    let sonuc = crate::dil::derle_dosyalari(&[PathBuf::from("ornekler/demo_stdlib.flow")], true);
    assert!(sonuc.is_ok(), "{:?}", sonuc.err());
}

#[test]
fn kutuphane_eniyilemesiz_de_ayni_calisir() {
    for eniyile in [false, true] {
        let (asm, _) =
            crate::dil::derle_dosyalari(&[PathBuf::from("ornekler/demo_stdlib.flow")], eniyile)
                .expect("derlenmeli");
        let ikili = crate::derleyici::derle(&asm).expect("montaj derlenmeli");
        let mut cpu = Cpu::yeni();
        let io = TamponIo::yeni();
        let tampon = io.cikti_tutamaci();
        cpu.io_ayarla(Box::new(io));
        cpu.ikiliyi_yukle(&ikili).unwrap();
        cpu.calistir(500_000).expect("tuzaksiz bitmeli");
        assert_eq!(
            String::from_utf8(tampon.lock().unwrap().clone()).unwrap(),
            "CEKY\n7F00ABCD\n0\n123456\n-9876\n",
            "eniyile={eniyile}"
        );
    }
}
