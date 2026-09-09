//! `kutuphane/gorev.flow` ve `ornekler/coklu_gorev.flow` için uçtan uca testler.
//!
//! Ön alımın kanıtı gözlemlenebilir olmalı: bir görevin "çalıştığını" görmek
//! yetmez, **kendi isteği dışında** bırakıp bırakmadığı görülmelidir. Testler
//! bu yüzden üç şeyi ölçer — bağlam geçişi sayısı, iki görevin günlükteki
//! iç içe geçişi ve donanım pencere tahliyesinin gerçekten olup olmadığı.

#![cfg(test)]

use std::path::PathBuf;

use crate::cevre::{
    TamponIo, MMIO_ZAMANLAYICI_KONTROL, ZAMANLAYICI_ETKIN, ZAMANLAYICI_IRQ, ZAMANLAYICI_TAHLIYE,
};
use crate::cpu::{CalismaDurumu, Cpu, VEKTOR_DONUS_BOSALMA, VEKTOR_IRQ0};
use crate::ikili::Ikili;

/// Çekirdek küresellerinin tabanı (`gorev.flow` ile aynı).
const CEKIRDEK: u32 = 0x200;
/// `cek[2]` — aktif görev numarası.
const AKTIF_PID: u32 = CEKIRDEK + 2;
/// `cek[3]` — bağlam geçişi sayacı.
const GECIS_SAYACI: u32 = CEKIRDEK + 3;

/// `.flow` kaynağını derler; `include` yolları çalışma dizinine göre çözülür.
fn derle(yol: &str) -> Ikili {
    let yollar = [PathBuf::from(yol)];
    let (montaj, _) = crate::dil::derle_dosyalari_ayarli(&yollar, Default::default())
        .unwrap_or_else(|h| panic!("{yol} derlenmeli: {h}"));
    crate::derleyici::derle(&montaj).unwrap_or_else(|h| panic!("{yol} montaji derlenmeli: {h}"))
}

/// Kaynağı geçici bir dosyaya yazıp derler.
fn gecici_derle(etiket: &str, kaynak: &str) -> Ikili {
    let yol = std::env::temp_dir().join(format!(
        "ceky_gorev_{}_{etiket}.flow",
        std::process::id()
    ));
    std::fs::write(&yol, kaynak).expect("gecici kaynak yazilmali");
    let yollar = [yol.clone()];
    let sonuc = crate::dil::derle_dosyalari_ayarli(&yollar, Default::default());
    let _ = std::fs::remove_file(&yol);
    let (montaj, _) = sonuc.unwrap_or_else(|h| panic!("{etiket} derlenmeli: {h}"));
    crate::derleyici::derle(&montaj).expect("montaj derlenmeli")
}

/// İkiliyi koşturur; (konsol çıktısı, işlemci) döner.
fn kos(ikili: &Ikili, azami: u64) -> (String, Cpu) {
    let mut cpu = Cpu::yeni();
    let io = TamponIo::yeni();
    let cikti = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.ikiliyi_yukle(ikili).expect("ikili yuklenmeli");
    let durum = cpu.calistir(azami).unwrap_or_else(|t| panic!("tuzak: {t}"));
    assert!(
        matches!(durum, CalismaDurumu::Durdu(_)),
        "program durmadi: {durum:?}"
    );
    let metin = String::from_utf8_lossy(&cikti.lock().unwrap()).to_string();
    (metin, cpu)
}

/// Çıktıdaki `etiket:<sayi>` satırından sayıyı okur.
fn alan(metin: &str, etiket: &str) -> i64 {
    let kalan = metin
        .split_once(etiket)
        .unwrap_or_else(|| panic!("'{etiket}' bulunamadi:\n{metin}"))
        .1;
    let hane: String = kalan.chars().take_while(|c| c.is_ascii_digit()).collect();
    hane.parse()
        .unwrap_or_else(|_| panic!("'{etiket}' sayisi cozulemedi:\n{metin}"))
}

// --- Vektörlerin kurulumu ----------------------------------------------------

#[test]
fn cizelgeleyici_vektorleri_ikiliye_gomulur() {
    let ikili = derle("ornekler/coklu_gorev.flow");
    let vektor = |no: u32| {
        let i = (no - ikili.veri_tabani) as usize;
        ikili.veri[i]
    };
    assert!(
        ikili.veri_tabani <= VEKTOR_DONUS_BOSALMA,
        "veri goruntusu vektor tablosunu kapsamali (taban 0x{:X})",
        ikili.veri_tabani
    );
    assert_ne!(vektor(VEKTOR_IRQ0), 0, "IRQ0 vektoru kurulmali");
    assert_ne!(
        vektor(VEKTOR_DONUS_BOSALMA),
        0,
        "gorev bitisi vektoru kurulmali"
    );
    assert_ne!(
        vektor(VEKTOR_IRQ0),
        vektor(VEKTOR_DONUS_BOSALMA),
        "iki yordam ayri adreslerde"
    );
}

// --- Uçtan uca ön alım -------------------------------------------------------

#[test]
fn coklu_gorev_ornegi_gorevleri_ic_ice_kosturur() {
    let (metin, cpu) = kos(&derle("ornekler/coklu_gorev.flow"), 3_000_000);
    let gunluk: String = metin.lines().next().expect("gunluk satiri").to_string();

    assert!(gunluk.contains('A'), "gorev A calismali:\n{metin}");
    assert!(gunluk.contains('B'), "gorev B calismali:\n{metin}");
    // Kilitsiz gunlukte yaris bir yuvayi bos birakabilir; A ve B'nin toplami
    // bu yuzden 120'ye esit degil, ona **yakin** olmali.
    assert!(
        gunluk.len() >= 110,
        "gunluk 120 yuvaya yakin dolmali, bulunan {}:\n{metin}",
        gunluk.len()
    );

    // Asil kanit: iki gorev de gonullu birakmiyor, o halde her A->B degisimi
    // bir on alimdir.
    let gecis = alan(&metin, "gec:");
    assert!(
        gecis >= 20,
        "gunlukte en az 20 gorev degisimi beklenir, bulunan {gecis}:\n{metin}"
    );
    let baglam = alan(&metin, "bag:");
    assert!(
        baglam > gecis,
        "her gorev degisimi bir baglam gecisidir, tersi degil ({baglam} vs {gecis})"
    );

    // Iki gorev de kendi en dis cercevesinden donerek bitti (vektor 5).
    for pid in [1u32, 2] {
        let durum = cpu
            .ram_oku(taban_pid(&cpu, pid) + 112)
            .expect("gorev blogu okunmali");
        assert_eq!(durum, 2, "PID {pid} bitmis isaretlenmeli");
    }
    assert_eq!(
        cpu.ram_oku(AKTIF_PID).unwrap(),
        0,
        "sonunda PID 0 kosuyor olmali"
    );
}

/// Görev tablosundaki `pid` bloğunun adresi (`cek[0] + pid * 120`).
fn taban_pid(cpu: &Cpu, pid: u32) -> u32 {
    cpu.ram_oku(CEKIRDEK).expect("tablo adresi") + pid * 120
}

/// Ön alım kapalıyken aynı örnek **ilerleyemez**: görevler hiç koşmaz.
///
/// Testin amacı kontrol grubudur — yukarıdaki iç içe geçmenin zamanlayıcıdan
/// geldiğini, kodun kendi yapısından gelmediğini gösterir.
#[test]
fn on_alim_kapaliyken_gorevler_hic_kosmaz() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

flow gorev_a() =>
    0x2000 ~> cell p
    (p[0] + 1) ~> p[0]
[: end :]

entry main =>
    alloc tablo[240] in @data
    0x2000 ~> cell p
    0 ~> p[0]
    gorev_baslat(tablo, 2)
    gorev_kur(1, akis_adresi(gorev_a), 0x2400, 0x2800)
    0 ~> cell i
    loop i < 20000 =>
        i + 1 ~> i
    [: end :]
    print_pack("say:" as pack)
    print_int(p[0])
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (metin, _) = kos(&gecici_derle("onalimsiz", kaynak), 3_000_000);
    assert_eq!(alan(&metin, "say:"), 0, "zamanlayici yokken gorev kosmaz");
}

/// Bir görevin en dış çerçevesinden dönmesi vektör 5'i kaldırır ve çekirdek
/// onu bitmiş sayar; ana görev bunu yoklayarak öğrenir.
#[test]
fn gorev_en_dis_cerceveden_donunce_biter() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

flow kisa_gorev() =>
    0x2000 ~> cell p
    7 ~> p[0]
[: end :]

entry main =>
    alloc tablo[240] in @data
    0x2000 ~> cell p
    0 ~> p[0]
    gorev_baslat(tablo, 2)
    gorev_kur(1, akis_adresi(kisa_gorev), 0x2400, 0x2800)
    gorev_on_alim_ac(2000)
    0 ~> cell i
    loop (gorev_durumu(1) == 1) & (i < 20000) =>
        i + 1 ~> i
    [: end :]
    gorev_on_alim_kapat()
    print_pack("dur:" as pack)
    gorev_durumu(1) ~> (cell d)
    print_int(d)
    print_nl()
    print_pack("izi:" as pack)
    print_int(p[0])
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (metin, _) = kos(&gecici_derle("bitis", kaynak), 3_000_000);
    assert_eq!(alan(&metin, "izi:"), 7, "gorev govdesi calismali");
    assert_eq!(alan(&metin, "dur:"), 2, "gorev bitmis isaretlenmeli");
}

/// PID 0'dan gelen dönüş boşalması görev bitişi değil, çekirdek hatasıdır.
///
/// Görev, kendini PID 0 ilan edip en dış çerçevesinden döner. Çekirdek onu
/// "görev bitti" diye işaretleseydi hata susardı ve makine bozuk bir bağlama
/// dönerdi; bunun yerine vektör kurulmadan önceki davranış korunur: durur.
#[test]
fn pid_sifirdan_donus_bosalmasi_cekirdegi_durdurur() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

flow sahtekar() =>
    -- Aktif PID'i 0 yaparak cekirdek gorevi gibi gorunur, sonra doner.
    0x200 ~> cell cek
    0 ~> cek[2]
[: end :]

entry main =>
    alloc tablo[240] in @data
    gorev_baslat(tablo, 2)
    gorev_kur(1, akis_adresi(sahtekar), 0x2400, 0x2800)
    gorev_on_alim_ac(1000)
    0 ~> cell i
    loop i < 200000 =>
        i + 1 ~> i
    [: end :]
    gorev_on_alim_kapat()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let mut cpu = Cpu::yeni();
    cpu.io_ayarla(Box::new(TamponIo::yeni()));
    cpu.ikiliyi_yukle(&gecici_derle("panik", kaynak))
        .expect("ikili yuklenmeli");
    let durum = cpu.calistir(9_000_000).expect("tuzaksiz durmali");
    assert!(matches!(durum, CalismaDurumu::Durdu(_)), "{durum:?}");
    assert_eq!(
        cpu.cikis_kodu(),
        Some(5),
        "cekirdek panigi 5 cikis koduyla durmali"
    );
}

/// Ön alım açıldığında donanımın tahliye biti gerçekten kurulur ve
/// çizelgeleyici boş pencerede uyanır.
#[test]
fn on_alim_tahliye_bitini_kurar_ve_cizelgeleyici_sig_kosar() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

flow derin(cell a, cell b, cell c, cell d) -> (cell n) =>
    -- Pencereyi dolduran bir cagri zinciri: kesme buranin ortasina dusecek.
    0 ~> cell i
    loop i < 3000 =>
        i + 1 ~> i
    [: end :]
    yield (a + b + c + d)
[: end :]

entry main =>
    alloc tablo[120] in @data
    gorev_baslat(tablo, 1)
    @io[0xFE0A] <~ 0
    gorev_on_alim_ac(1000)
    0 ~> cell t
    0 ~> cell k
    loop k < 12 =>
        derin(1, 2, 3, k) ~> (cell r)
        t + r ~> t
        k + 1 ~> k
    [: end :]
    gorev_on_alim_kapat()
    print_pack("bag:" as pack)
    gorev_gecis_sayisi() ~> (cell b)
    print_int(b)
    print_nl()
    print_pack("dok:" as pack)
    print_int(@io[0xFE0A])
    print_nl()
    print_pack("top:" as pack)
    print_int(t)
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (metin, cpu) = kos(&gecici_derle("tahliye", kaynak), 3_000_000);
    assert_eq!(
        cpu.zamanlayici_kontrolu() & ZAMANLAYICI_TAHLIYE,
        ZAMANLAYICI_TAHLIYE,
        "tahliye biti kurulu kalmali"
    );
    assert!(alan(&metin, "bag:") > 20, "on alim gerceklesmeli:\n{metin}");
    // 12 * (1+2+3) + (0+1+...+11) = 72 + 66
    assert_eq!(
        alan(&metin, "top:"),
        138,
        "on alim hesabi bozmamali:\n{metin}"
    );
    assert_eq!(
        alan(&metin, "dok:"),
        0,
        "cizelgeleyici bos pencerede uyandigi icin dokulme olmamali:\n{metin}"
    );
}

/// Bağlam geçişinin komut cinsinden bedeli.
///
/// `gorev_on_alim_ac`'ın taban periyodu (1000) bu ölçüme dayanır: zaman dilimi
/// geçişin kendisinden kısa olursa IRQ0 çizelgeleyicinin içinde yeniden kalkar
/// ve hiçbir görev ilerleyemez.
#[test]
fn gorev_baglam_gecisi_olcusu() {
    let govde = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

flow bekle() =>
    0 ~> cell i
    loop i < 40000 =>
        i + 1 ~> i
    [: end :]
[: end :]

entry main =>
    alloc tablo[120] in @data
    gorev_baslat(tablo, 1)
    @io[0xFE09] <~ 0
    ACMA
    bekle()
    gorev_on_alim_kapat()
    print_pack("kom:" as pack)
    print_int(@io[0xFE09])
    print_nl()
    print_pack("bag:" as pack)
    gorev_gecis_sayisi() ~> (cell b)
    print_int(b)
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (acik, _) = kos(
        &gecici_derle("olcum_acik", &govde.replace("ACMA", "gorev_on_alim_ac(4000)")),
        9_000_000,
    );
    let (kapali, _) = kos(
        &gecici_derle("olcum_kapali", &govde.replace("ACMA", "@io[0xFE50] <~ 0")),
        9_000_000,
    );
    assert_eq!(alan(&kapali, "bag:"), 0, "kontrol kosusunda gecis olmamali");
    let gecis = alan(&acik, "bag:");
    assert!(gecis > 100, "olcum icin yeterli gecis olmali: {gecis}");
    let bedel = (alan(&acik, "kom:") - alan(&kapali, "kom:")) / gecis;
    assert!(
        (150..=350).contains(&bedel),
        "baglam gecisi bedeli 150..350 komut araliginda beklenir, olculen {bedel}"
    );
}

/// Ön alım kapatma gerçekten kritik bölge kurar: kapalıyken zamanlayıcı
/// saymaz ve açıldığında gecikmiş bir IRQ0 patlamaz.
#[test]
fn on_alim_kapatmak_bekleyen_kesmeyi_dusurur() {
    let mut cpu = Cpu::yeni();
    cpu.bellek_yaz(crate::cevre::MMIO_ZAMANLAYICI_PERIYOT, 1)
        .unwrap();
    cpu.bellek_yaz(
        MMIO_ZAMANLAYICI_KONTROL,
        ZAMANLAYICI_ETKIN | ZAMANLAYICI_IRQ,
    )
    .unwrap();
    cpu.yukle(crate::KOD_BITI, &[crate::montaj::b(crate::komut::OP_ATLA, 0, 0)])
        .unwrap();
    cpu.calistir(5).unwrap();
    assert_ne!(cpu.bekleyen_kesmeler, 0, "zamanlayici hatti kalkmali");
    cpu.bellek_yaz(MMIO_ZAMANLAYICI_KONTROL, ZAMANLAYICI_TAHLIYE)
        .unwrap();
    assert_eq!(
        cpu.bekleyen_kesmeler, 0,
        "durdurmak biriken IRQ0'i de dusurmeli"
    );
}

/// Çizelgeleyici bir bağlam geçişinde `AKTIF_PID`'i gerçekten döndürür.
#[test]
fn aktif_pid_gorevler_arasinda_doner() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

flow uzun() =>
    0 ~> cell i
    loop i < 30000 =>
        i + 1 ~> i
    [: end :]
[: end :]

entry main =>
    alloc tablo[240] in @data
    0x2000 ~> cell p
    0 ~> p[0]
    0 ~> p[1]
    gorev_baslat(tablo, 2)
    gorev_kur(1, akis_adresi(uzun), 0x2400, 0x2800)
    gorev_on_alim_ac(1000)
    0 ~> cell i
    loop i < 30000 =>
        -- Her yinelemede o an kosan gorevi say.
        0x200 ~> cell cek
        guard cek[2] != 0 else =>
            (p[0] + 1) ~> p[0]
        [: end :]
        i + 1 ~> i
    [: end :]
    gorev_on_alim_kapat()
    print_pack("sif:" as pack)
    print_int(p[0])
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (metin, cpu) = kos(&gecici_derle("pid", kaynak), 9_000_000);
    // Ana gorev yalnizca kendi zaman diliminde kosar; okudugu her PID 0
    // olmali. Sifirdan farkli bir okuma, cizelgeleyicinin PID'i degistirip
    // yanlis goreve dondugu anlamina gelirdi.
    assert_eq!(
        alan(&metin, "sif:"),
        30000,
        "kosan gorev daima kendini PID 0 gormeli:\n{metin}"
    );
    assert!(
        cpu.ram_oku(GECIS_SAYACI).unwrap() > 10,
        "olcum boyunca bagalam gecisi olmali"
    );
}
