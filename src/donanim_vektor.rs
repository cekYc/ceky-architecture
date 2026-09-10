//! RTL doğrulaması için altın model vektör üreteci.
//!
//! `donanim/` altındaki Verilog modüllerinin testbench'leri, beklenen değerleri
//! kendi hesaplamaz — bu üreteç **öykünücünün kendisini** koşturup sonuçları
//! dosyaya yazar. Böylece RTL, 453 testle kilitli davranışa karşı sınanır.
//!
//! ```bash
//! cargo test --lib donanim_vektor -- --ignored --nocapture
//! ```

#![cfg(test)]

use std::fmt::Write as _;
use std::fs;

use crate::cpu::Cpu;
use crate::komut::{
    OP_ASAG, OP_BOL, OP_CIK, OP_CRP, OP_DEGIL, OP_DUR, OP_KAL, OP_KARS, OP_OZV, OP_SAG, OP_SOL,
    OP_TOP, OP_VE, OP_VEY,
};
use crate::montaj;
use crate::{CpuTrap, KELIME_MASKESI};

/// Sınanacak işlenen havuzu: sınır değerler ve birkaç sıradan sayı.
const ISLENENLER: &[u32] = &[
    0,
    1,
    2,
    3,
    7,
    31,
    32,
    255,
    1000,
    0x0000_FFFF,
    0x3FFF_FFFF,       // 2^30 - 1  (en büyük pozitif)
    0x4000_0000,       // -2^30     (en küçük negatif)
    0x4000_0001,
    0x7FFF_FFFF,       // -1
    0x7FFF_FFFE,       // -2
    0x5555_5555,
    0x2AAA_AAAA,
];

const ALU_OPKODLARI: &[u32] = &[
    OP_TOP, OP_CIK, OP_CRP, OP_BOL, OP_KAL, OP_VE, OP_VEY, OP_OZV, OP_DEGIL, OP_SOL, OP_SAG,
    OP_ASAG, OP_KARS,
];

/// Tek bir ALU komutunu öykünücüde koşturur.
///
/// Pencereye `b` sonra `a` itilir (böylece Y0 = a, Y1 = b), komut
/// `op Y0, Y1 -> Y0` biçiminde kurulur ve sonuç Y0'dan okunur.
fn altin_model(opkod: u32, a: u32, b: u32) -> Result<u32, CpuTrap> {
    let kod = [montaj::r(opkod, 0, 1, false, 0), montaj::r(OP_DUR, 0, 0, false, 0)];
    let mut cpu = Cpu::yeni();
    cpu.yukle(crate::KOD_BITI, &kod).expect("kod yuklenir");
    cpu.push(b).expect("b itilir");
    cpu.push(a).expect("a itilir");
    cpu.adimi_calistir()?;
    cpu.y_oku(0)
}

#[test]
#[ignore = "RTL vektorleri uretir: cargo test --lib donanim_vektor -- --ignored"]
fn alu_vektorlerini_uret() {
    let mut cikti = String::new();
    let mut adet = 0usize;
    for &op in ALU_OPKODLARI {
        for &a in ISLENENLER {
            for &b in ISLENENLER {
                // Satır: opkod a b tuzak sonuc   (hepsi onaltılık)
                match altin_model(op, a, b) {
                    Ok(s) => {
                        writeln!(cikti, "{op:02x} {a:08x} {b:08x} 0 {:08x}", s & KELIME_MASKESI)
                            .unwrap()
                    }
                    Err(CpuTrap::DivideByZero { .. }) => {
                        writeln!(cikti, "{op:02x} {a:08x} {b:08x} 1 00000000").unwrap()
                    }
                    Err(t) => panic!("beklenmeyen tuzak: {t}"),
                }
                adet += 1;
            }
        }
    }
    fs::create_dir_all("donanim/tb").expect("dizin");
    fs::write("donanim/tb/alu_vektor.txt", &cikti).expect("vektor dosyasi");
    println!("donanim/tb/alu_vektor.txt: {adet} vektor yazildi");
}

// --- Program görüntüleri ------------------------------------------------------

/// `.flow` kaynağını derleyip `$readmemh` biçiminde kod/veri dosyası yazar.
///
/// Kod bölgesi `kod_ram`'in 0. indeksinden başlar (kod tabanı `0x4000_0000`).
/// Veri görüntüsü `@adres` yönergesiyle kendi yerine konur.
fn program_uret(ad: &str, yollar: &[&str]) -> (usize, usize) {
    let yollar: Vec<std::path::PathBuf> = yollar.iter().map(std::path::PathBuf::from).collect();
    let (montaj, _) =
        crate::dil::derle_dosyalari_ayarli(&yollar, crate::dil::UretimAyarlari::default())
            .unwrap_or_else(|h| panic!("{ad} derlenmeli: {h}"));
    let ikili = crate::derleyici::derle(&montaj).expect("montaj derlenmeli");

    let mut kod = String::new();
    for k in &ikili.kod {
        writeln!(kod, "{:08x}", k & KELIME_MASKESI).unwrap();
    }
    fs::write(format!("donanim/tb/{ad}_kod.hex"), &kod).expect("kod dosyasi");

    let mut veri = String::new();
    if !ikili.veri.is_empty() {
        writeln!(veri, "@{:08x}", ikili.veri_tabani).unwrap();
        for k in &ikili.veri {
            writeln!(veri, "{:08x}", k & KELIME_MASKESI).unwrap();
        }
    }
    fs::write(format!("donanim/tb/{ad}_veri.hex"), &veri).expect("veri dosyasi");

    println!(
        "{ad}: kod {} sozcuk @ 0x{:08X}, veri {} sozcuk @ 0x{:08X}, giris 0x{:08X}",
        ikili.kod.len(),
        ikili.kod_tabani,
        ikili.veri.len(),
        ikili.veri_tabani,
        ikili.giris
    );
    (ikili.kod.len(), ikili.veri.len())
}

/// Öykünücüde koşturup beklenen çıktıyı ve sayaçları yazar.
fn altin_kosu(ad: &str, yollar: &[&str], azami: u64) {
    let yollar_p: Vec<std::path::PathBuf> = yollar.iter().map(std::path::PathBuf::from).collect();
    let (montaj, _) =
        crate::dil::derle_dosyalari_ayarli(&yollar_p, crate::dil::UretimAyarlari::default())
            .expect("derlenmeli");
    let ikili = crate::derleyici::derle(&montaj).expect("montaj");
    let mut cpu = Cpu::yeni();
    let io = crate::cevre::TamponIo::yeni();
    let tutamac = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.ikiliyi_yukle(&ikili).expect("yuklenir");
    let durum = cpu.calistir(azami).expect("tuzaksiz");
    let metin = String::from_utf8_lossy(&tutamac.lock().unwrap().clone()).into_owned();

    let mut ozet = String::new();
    writeln!(ozet, "durum   : {durum:?}").unwrap();
    writeln!(ozet, "komut   : {}", cpu.bellek_oku(0xFE03).unwrap()).unwrap();
    writeln!(ozet, "dokulme : {}", cpu.bellek_oku(0xFE0A).unwrap()).unwrap();
    writeln!(ozet, "dolma   : {}", cpu.bellek_oku(0xFE0B).unwrap()).unwrap();
    writeln!(ozet, "uart    : {} bayt", metin.len()).unwrap();
    writeln!(ozet, "---").unwrap();
    ozet.push_str(&metin);
    fs::write(format!("donanim/tb/{ad}_beklenen.txt"), &ozet).expect("beklenen");
    print!("{ozet}");
}

/// Onyukleme testinin SD kart goruntusunu ve beklenen ciktisini uretir.
///
/// `program_uret`ten farki, cikan seyin bir program goruntusu degil bir
/// **disk imaji** olmasi: maske ROM'u kod ve veri bolgelerini oradan
/// dolduracak. Dosya bayt basina bir satirdir cunku `sd_kart_modeli.v`
/// SPI hattina bayt suruyor; RTL'de sozcuk cozme isi `disk_denetleyici.v`'ye
/// ait ve tam olarak sinanmak istenen sey o.
fn onyukleme_goruntusu_uret() {
    use crate::cekyfs_imaji::{imaj_uret, Dugum};
    use crate::cevre::onyukleyici::rom;

    let yollar = [std::path::PathBuf::from("donanim/tb/onyukleme.flow")];
    let (montaj, _) =
        crate::dil::derle_dosyalari_ayarli(&yollar, crate::dil::UretimAyarlari::default())
            .unwrap_or_else(|h| panic!("onyukleme.flow derlenmeli: {h}"));
    let ikili = crate::derleyici::derle(&montaj).expect("montaj derlenmeli");

    // Kok dizinde tek kayit: acilis programi. `Dugum::onyukleme` kaydi
    // ROM'un aradigi otomatik acilis bayragiyla isaretler; bayraksiz bir
    // kayitta ROM ONYUKLENEMEZ dalina gider.
    let kok = Dugum::dizin().ekle("SINAMA", Dugum::onyukleme(ikili.clone()));
    let sektor_sayisi = 64;
    let imaj = imaj_uret(&kok, sektor_sayisi, 0).expect("imaj uretilmeli");
    let baytlar = imaj.bayta_cevir();

    let mut hex = String::new();
    for b in &baytlar {
        writeln!(hex, "{b:02x}").unwrap();
    }
    fs::write("donanim/tb/onyukleme_img.hex", &hex).expect("imaj hex");

    // Maske ROM'u da RTL'e verilmeli: `bellek.v` icindeki `rom` dizisi
    // sentezde gomulur, simulasyonda testbench yukler.
    let mut rom_hex = String::new();
    for k in rom() {
        writeln!(rom_hex, "{:08x}", k & KELIME_MASKESI).unwrap();
    }
    fs::write("donanim/tb/rom.hex", &rom_hex).expect("rom hex");

    // Beklenen cikti: ayni imaji oykunucude ROM'dan acarak alinir.
    let disk = crate::DiskAygiti::imajdan(&baytlar).expect("imaj okunmali");
    let mut cpu = Cpu::yeni();
    let io = crate::cevre::TamponIo::yeni();
    let tutamac = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.disk_tak(Some(disk));
    cpu.onyukle();
    let durum = cpu.calistir(5_000_000).expect("tuzaksiz");
    let metin = String::from_utf8_lossy(&tutamac.lock().unwrap().clone()).into_owned();

    let mut ozet = String::new();
    writeln!(ozet, "durum   : {durum:?}").unwrap();
    writeln!(ozet, "komut   : {}", cpu.bellek_oku(0xFE03).unwrap()).unwrap();
    writeln!(ozet, "imaj    : {} bayt ({sektor_sayisi} sektor)", baytlar.len()).unwrap();
    writeln!(ozet, "kod     : {} sozcuk", ikili.kod.len()).unwrap();
    writeln!(ozet, "veri    : {} sozcuk", ikili.veri.len()).unwrap();
    writeln!(ozet, "---").unwrap();
    ozet.push_str(&metin);
    fs::write("donanim/tb/onyukleme_beklenen.txt", &ozet).expect("beklenen");
    print!("{ozet}");
}

#[test]
#[ignore = "RTL program goruntuleri uretir"]
fn program_goruntulerini_uret() {
    fs::create_dir_all("donanim/tb").expect("dizin");
    let programlar: &[(&str, &[&str])] = &[
        ("tam_akis", &["ornekler/tam_akis.flow"]),
        ("divmod", &["ornekler/divmod.flow"]),
        ("dokulme", &["donanim/tb/dokulme.flow"]),
        ("demo", &["kutuphane/stdlib.flow", "ornekler/demo_stdlib.flow"]),
        // On alimli cizelgeleme: RTL'in kesme birimini sinar. Program
        // zamanlayici kesmesi, tam tahliye, BAGLAM_KAYDET/YUKLE, KDON ve
        // vektor 5 (gorev bitisi) yollarinin hepsinden gecer.
        ("coklu_gorev", &["ornekler/coklu_gorev.flow"]),
        // Kesme cerceve penceresi (0xFE0E/0xFE0F) ve tahliye biti kapali
        // gonderim: cizelgeleyicinin ugramadigi iki yol.
        ("kesme", &["donanim/tb/kesme.flow"]),
        // Gonullu askiya alma: uyku, uyandirma taramasi ve bekleyen gorevin
        // atlanmasi. RTL'de WNIC yok, DISK_DURUM 0 doner -- oykunucudeki bos
        // aygit davranisiyla ayni.
        ("uyuyan_gorev", &["ornekler/uyuyan_gorev.flow"]),
        // Olay uykusunun gercek girdiyle uyanmasi. Altin kosu yalnizca
        // goruntuleri uretmek icin; oykunucude girdi surulmedigi icin program
        // tavan suresini bekler ve `beklenen.txt` karsilastirmasi yapilmaz --
        // dogrulama `tb/girdi_uyku_tb.v` icindedir.
        ("girdi_uyku", &["donanim/tb/girdi_uyku.flow"]),
        // Ariza vektorleri: konuk dort yuva doluyken sifira boluyor. RTL'in
        // tuzagi ayni komut sinirinda gonderdigini, pencereyi tahliye ettigini
        // ve cekirdegin olumden sonra kosmaya devam ettigini sinar.
        ("tuzak_gorev", &["donanim/tb/tuzak_gorev.flow"]),
    ];
    for (ad, yollar) in programlar {
        program_uret(ad, yollar);
        altin_kosu(ad, yollar, 50_000_000);
        println!("===");
    }
    onyukleme_goruntusu_uret();
    println!("===");
}
