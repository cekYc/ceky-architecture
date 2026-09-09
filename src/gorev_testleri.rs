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
/// `cek[12]` — bekleyen (BLOKLU veya UYKU) görev sayısı.
const BEKLEYEN_SAYISI: u32 = CEKIRDEK + 12;

/// Görev bloğundaki `DURUM` alanının ofseti.
const D_DURUM: u32 = 112;
/// Görev bloğundaki `ONCELIK_TABAN` alanının ofseti.
const D_ONCELIK_TABAN: u32 = 120;
/// Görev bloğundaki `AC_KALMA_DILIMI` alanının ofseti.
const D_ACLIK: u32 = 122;

// Görev durumları (`kutuphane/gorev.flow` ile aynı). Tablo eksiksiz tutuluyor:
// testler hepsini kullanmasa da durum kodlarının tek bir yerde okunabilmesi,
// bir sayının ne anlama geldiğini aramaktan iyi.
#[allow(dead_code)]
mod durum {
    pub const BOS: u32 = 0;
    pub const HAZIR: u32 = 1;
    pub const KOSUYOR: u32 = 2;
    pub const BLOKLU_DISK: u32 = 3;
    pub const BLOKLU_AG: u32 = 4;
    pub const UYKU: u32 = 5;
    pub const ZOMBI: u32 = 6;
}
use durum::{BLOKLU_AG as G_BLOKLU_AG, KOSUYOR as G_KOSUYOR, ZOMBI as G_ZOMBI};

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
            .ram_oku(taban_pid(&cpu, pid) + D_DURUM)
            .expect("gorev blogu okunmali");
        assert_eq!(durum, G_ZOMBI, "PID {pid} zombi isaretlenmeli");
    }
    assert_eq!(
        cpu.ram_oku(AKTIF_PID).unwrap(),
        0,
        "sonunda PID 0 kosuyor olmali"
    );
}

/// Görev tablosundaki `pid` bloğunun adresi (`cek[0] + pid * 128`).
fn taban_pid(cpu: &Cpu, pid: u32) -> u32 {
    cpu.ram_oku(CEKIRDEK).expect("tablo adresi") + pid * 128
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
    alloc tablo[256] in @data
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
    alloc tablo[256] in @data
    0x2000 ~> cell p
    0 ~> p[0]
    gorev_baslat(tablo, 2)
    gorev_kur(1, akis_adresi(kisa_gorev), 0x2400, 0x2800)
    gorev_on_alim_ac(2000)
    0 ~> cell i
    loop (gorev_durumu(1) != 6) & (i < 20000) =>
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
    assert_eq!(
        alan(&metin, "dur:") as u32,
        G_ZOMBI,
        "gorev zombi isaretlenmeli"
    );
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
    alloc tablo[256] in @data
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
    alloc tablo[128] in @data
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

// --- Öncelik ve açlık önleme --------------------------------------------------

/// Aynı işi yapan iki görev; yüksek öncelikli olan belirgin biçimde daha çok
/// CPU alır, düşük öncelikli olan **aç kalmaz**.
///
/// İki iddia birlikte sınanıyor. Yalnızca oran sınansaydı, yaşlandırmayı
/// tamamen kaldırmak testi geçerdi; yalnızca alt sınır sınansaydı, önceliği
/// yok saymak geçerdi.
#[test]
fn oncelik_sirayi_belirler_ama_aclik_uretmez() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

-- Iki gorev de ayni govdeyi kosar; tek fark oncelik sinifi. Dongu olcum
-- penceresinde bitmeyecek kadar uzun: biri bitseydi digeri kalan sureyi tek
-- basina alir ve oran anlamsizlasirdi.
flow isci() =>
    0 ~> cell n
    loop n < 2000000 =>
        n + 1 ~> n
    [: end :]
[: end :]

entry main =>
    alloc tablo[384] in @data
    gorev_baslat(tablo, 3)
    -- Olcumu yapan gorev ortada duruyor (varsayilan sinif): hizli isci onu
    -- gecmeli, yavas isci gecmemeli.
    gorev_oncelik_kur(0, 2)
    gorev_kur(1, akis_adresi(isci), 0x2400, 0x2800)
    gorev_kur(2, akis_adresi(isci), 0x2C00, 0x2E00)
    gorev_oncelik_kur(1, 1)
    gorev_oncelik_kur(2, 3)
    gorev_on_alim_ac(2000)
    0 ~> cell i
    loop i < 20000 =>
        i + 1 ~> i
    [: end :]
    gorev_on_alim_kapat()
    print_pack("hiz:" as pack)
    gorev_komut_sayisi(1) ~> (cell a)
    print_int(a)
    print_nl()
    print_pack("yav:" as pack)
    gorev_komut_sayisi(2) ~> (cell b)
    print_int(b)
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (metin, cpu) = kos(&gecici_derle("oncelik", kaynak), 9_000_000);
    let hizli = alan(&metin, "hiz:");
    let yavas = alan(&metin, "yav:");

    // Olculen dagilim (sinif 1 / 2 / 3): 1 020 970 / 407 378 / 202 650.
    assert!(hizli > 100_000, "yuksek oncelikli gorev kosmali: {hizli}");
    assert!(
        hizli > yavas * 3,
        "oncelik siraya yansimali ({hizli} vs {yavas}):\n{metin}"
    );
    // Aclik onleme: yaslandirma olmasaydi seviye 3 hic secilmezdi.
    assert!(
        yavas > 20_000,
        "dusuk oncelikli gorev de ilerlemeli, ac kalmamali ({yavas}):\n{metin}"
    );

    // Taban oncelik kalicidir; anlik oncelik kostuktan sonra tabana doner.
    let b2 = taban_pid(&cpu, 2);
    assert_eq!(cpu.ram_oku(b2 + D_ONCELIK_TABAN).unwrap(), 3);
    assert!(cpu.ram_oku(b2 + D_ACLIK).unwrap() < 4, "sayac esigin altinda");
}

/// Arka plan görevi yaşlanarak sınıf atlıyor mu?
///
/// Ölçüm zamanlamadan bağımsızdır: gözetmen, koşu boyunca gördüğü **en düşük**
/// `ONCELIK_ETKIN` değerini saklar. Anlık bir okuma yanıltıcı olurdu — görev
/// tırmanıp seçildiği anda önceliği tabanına geri düşer.
///
/// Ölçülen en düşük değer 1'dir, 0 değil: sınıf 0'a terfi ile seçilme **aynı
/// tarama geçişinde** olur (terfi karşılaştırmadan önce yapılır), dolayısıyla
/// sınıf 0 dışarıdan hiç gözlemlenemez. Görevin gerçekten koştuğunu
/// `oncelik_sirayi_belirler_ama_aclik_uretmez` gösteriyor.
#[test]
fn arka_plan_gorevi_kritik_sinifa_kadar_yaslanir() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

flow arka_plan() =>
    0 ~> cell n
    loop n < 2000000 =>
        n + 1 ~> n
    [: end :]
[: end :]

entry main =>
    alloc tablo[256] in @data
    0x2000 ~> cell p
    3 ~> p[0]
    gorev_baslat(tablo, 2)
    gorev_oncelik_kur(0, 0)
    gorev_kur(1, akis_adresi(arka_plan), 0x2400, 0x2800)
    gorev_oncelik_kur(1, 3)
    gorev_on_alim_ac(2000)

    -- Duvar saati komut sayacina gore olc: gozetmen dilimini ne zaman
    -- aldigindan bagimsiz, sabit bir pencere.
    @io[0xFE03] ~> cell t0
    loop (@io[0xFE03] - t0) < 300000 =>
        gorev_onceligi(1) ~> (cell s)
        guard s >= p[0] else =>
            s ~> p[0]
        [: end :]
    [: end :]
    gorev_on_alim_kapat()

    print_pack("min:" as pack)
    print_int(p[0])
    print_nl()
    print_pack("tab:" as pack)
    0x200 ~> cell cek
    (cek[0] + 128) ~> cell b
    print_int(b[120])
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (metin, _) = kos(&gecici_derle("yaslandirma", kaynak), 9_000_000);
    assert_eq!(
        alan(&metin, "min:"),
        1,
        "sinif 3 gorev en az iki kademe tirmanmali:\n{metin}"
    );
    assert_eq!(
        alan(&metin, "tab:"),
        3,
        "yaslandirma taban onceligi degistirmemeli:\n{metin}"
    );
}

// --- Askıya alma: uyku, bloklama, uyandırma -----------------------------------

/// Uyuyan görev zaman dilimi harcamıyor.
///
/// İki görev aynı duvar saati boyunca canlıdır ve round-robin ikisini de sıraya
/// alır. Uyku olmasaydı çizelgeleyici ikisine de eşit dilim verirdi ve uykucu
/// dilimini boş bir yoklama döngüsünde harcardı.
#[test]
fn uyuyan_gorev_zaman_dilimi_harcamaz() {
    let (metin, cpu) = kos(&derle("ornekler/uyuyan_gorev.flow"), 5_000_000);
    let yogun = alan(&metin, "yog:");
    let uykucu = alan(&metin, "uyk:");
    assert!(yogun > 50_000, "yogun gorev gercekten calismali: {yogun}");
    assert!(
        uykucu * 5 < yogun,
        "uykucu, yogunun bestebirinden az komut yurutmeli ({uykucu} vs {yogun})"
    );
    assert!(
        alan(&metin, "bag:") > 50,
        "olcum boyunca bol baglam gecisi olmali:\n{metin}"
    );
    // Ikisi de bitti; bekleyen sayaci sifira dondu.
    assert_eq!(cpu.ram_oku(BEKLEYEN_SAYISI).unwrap(), 0);
    for pid in [1u32, 2] {
        assert_eq!(
            cpu.ram_oku(taban_pid(&cpu, pid) + D_DURUM).unwrap(),
            G_ZOMBI
        );
    }
}

/// Ağ bekleyen görev çizelgelenmez; aygıt bitince uyanır ve durum kodunu bulur.
///
/// WNIC durumu başlangıçta boştur, dolayısıyla görev gerçekten askıda kalır.
/// PID 0 isteği gönderdiğinde `WNIC_DURUM`'un TAMAM biti kalkar ve
/// çizelgeleyicinin taraması görevi uyandırıp durum sözcüğünü `BEKLEME_KODU`'na
/// kopyalar.
#[test]
fn ag_bekleyen_gorev_aygit_bitince_uyanir() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

flow bekleyen() =>
    0x2000 ~> cell p
    1 ~> p[0]
    gorev_ag_bekle(0x2200)
    -- Buraya ancak uyandirilinca gelinir.
    2 ~> p[0]
    gorev_bekleme_kodu(1) ~> (cell k)
    k ~> p[1]
[: end :]

entry main =>
    alloc tablo[256] in @data
    0x2000 ~> cell p
    0 ~> p[0]
    0 ~> p[1]
    gorev_baslat(tablo, 2)
    gorev_kur(1, akis_adresi(bekleyen), 0x2400, 0x2800)
    gorev_on_alim_ac(2000)

    -- Gorev bloklanana kadar bekle.
    0 ~> cell i
    loop (gorev_durumu(1) != 4) & (i < 40000) =>
        i + 1 ~> i
    [: end :]
    print_pack("blk:" as pack)
    print_int(gorev_durumu(1))
    print_nl()

    -- Bloklu gorev hicbir sey yapamamali: isaret hala 1.
    0 ~> i
    loop i < 40000 =>
        i + 1 ~> i
    [: end :]
    print_pack("don:" as pack)
    print_int(p[0])
    print_nl()

    -- Simdi istegi gonder: WNIC_DURUM TAMAM olur ve gorev uyanir.
    @io[0xFE25] <~ 2
    ("http" as pack) as cell ~> p[16]
    ("://a" as pack) as cell ~> p[17]
    (".b/c" as pack) as cell ~> p[18]
    0 ~> p[19]
    @io[0xFE22] <~ 0x2010
    @io[0xFE23] <~ 0x2100
    @io[0xFE24] <~ 32
    @io[0xFE20] <~ 1

    0 ~> i
    loop (gorev_durumu(1) != 6) & (i < 200000) =>
        i + 1 ~> i
    [: end :]
    gorev_on_alim_kapat()
    print_pack("son:" as pack)
    print_int(p[0])
    print_nl()
    print_pack("kod:" as pack)
    print_int(p[1] >> 3)
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let ikili = gecici_derle("agbekle", kaynak);
    let mut cpu = Cpu::yeni();
    let io = TamponIo::yeni();
    let cikti = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.wnic_mock_ekle("http://a.b/c", "SELAM");
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
    let durum = cpu.calistir(9_000_000).expect("tuzaksiz");
    assert!(matches!(durum, CalismaDurumu::Durdu(_)), "{durum:?}");
    let metin = String::from_utf8_lossy(&cikti.lock().unwrap()).to_string();

    assert_eq!(
        alan(&metin, "blk:") as u32,
        G_BLOKLU_AG,
        "gorev ag bekler durumda olmali:\n{metin}"
    );
    assert_eq!(
        alan(&metin, "don:"),
        1,
        "bloklu gorev hic calismamali:\n{metin}"
    );
    assert_eq!(
        alan(&metin, "son:"),
        2,
        "aygit bitince gorev uyanmali:\n{metin}"
    );
    assert_eq!(
        alan(&metin, "kod:"),
        200,
        "BEKLEME_KODU aygitin durum sozcugunu tasimali:\n{metin}"
    );
}

/// `gorev_blokla` PID 0 için etkisizdir: boş görev askıya alınamaz.
///
/// Alınabilseydi çalıştırılabilir hiçbir görevin kalmadığı bir durum
/// oluşabilirdi ve çizelgeleyicinin dönecek yeri olmazdı.
#[test]
fn bos_gorev_bloklanamaz() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

entry main =>
    alloc tablo[128] in @data
    gorev_baslat(tablo, 1)
    gorev_on_alim_ac(2000)
    gorev_uyut(100000)
    0 ~> cell i
    loop i < 30000 =>
        i + 1 ~> i
    [: end :]
    gorev_on_alim_kapat()
    print_pack("dur:" as pack)
    print_int(gorev_durumu(0))
    print_nl()
    print_pack("bek:" as pack)
    0x200 ~> cell cek
    print_int(cek[12])
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (metin, _) = kos(&gecici_derle("bosgorev", kaynak), 9_000_000);
    assert_eq!(
        alan(&metin, "dur:") as u32,
        G_KOSUYOR,
        "PID 0 uyutulamaz, kosuyor kalmali:\n{metin}"
    );
    assert_eq!(
        alan(&metin, "bek:"),
        0,
        "bekleyen sayaci artmamali:\n{metin}"
    );
}

/// Bağlam geçişinin komut cinsinden bedeli (bekleyen görev yokken).
///
/// `gorev_on_alim_ac`'ın taban periyodu (2000) bu ölçüme dayanır: zaman dilimi
/// geçişin kendisinden kısa olursa IRQ0 çizelgeleyicinin içinde yeniden kalkar
/// ve hiçbir görev ilerleyemez.
///
/// Bedel iki adımda 208'den 463'e çıktı: önce yedi durumlu model (koşan görevin
/// durumunun çevrilmesi, sarma denetimi, sıranın blok adresinden geri
/// hesaplanması) 370'e, sonra öncelik taraması ve yaşlandırma 463'e taşıdı.
/// Bekleyen görev varken uyandırma taraması `O(görev)` kadar daha ekler.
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
    alloc tablo[128] in @data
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
        (250..=550).contains(&bedel),
        "baglam gecisi bedeli 250..550 komut araliginda beklenir, olculen {bedel}"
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
    alloc tablo[256] in @data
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
