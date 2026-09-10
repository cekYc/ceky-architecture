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
    pub const BLOKLU_GIRDI: u32 = 7;
    pub const BLOKLU_IPC_AL: u32 = 8;
    pub const BLOKLU_IPC_VER: u32 = 9;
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

// --- Tuzak yalıtıcısı: arızalı görev budanır, sistem yaşar --------------------

/// Arızalı bir konuk görev üretir ve masaüstü tarafını taklit eden bir PID 0
/// koşturur. `hata` gövdesi konuğun içine olduğu gibi konur.
fn tuzak_kaynagi(hata: &str) -> String {
    format!(
        r#"
include "kutuphane/stdlib.flow"
include "kutuphane/bellek.flow"
include "kutuphane/tuzak.flow"

flow konuk() =>
    0 ~> cell s
    0 ~> cell i
    loop i < 3 =>
        i + 1 ~> i
    [: end :]
    {hata}
    -- Buraya varilirsa ariza olmamis demektir.
    @io[0xFE00] <~ 'Y'
[: end :]

entry main =>
    alloc t[256] in @data
    alloc kutu[128] in @data
    gorev_baslat(t, 2)
    ipc_kur(kutu)
    gorev_dogur(1, 0x40000000 | akis_adresi(konuk))
    gorev_on_alim_ac(2000)
    @io[0xFE0A] <~ 0
    0 ~> cell n
    loop gorev_durumu(1) != 6 =>
        n + 1 ~> n
        guard n < 50000 else =>
            6 ~> n
        [: end :]
    [: end :]
    @io[0xFE0A] ~> cell d
    gorev_on_alim_kapat()
    print_pack("dur:" as pack)
    print_int(gorev_durumu(1))
    print_nl()
    print_pack("kod:" as pack)
    print_int(gorev_bekleme_kodu(1))
    print_nl()
    print_pack("zrf:" as pack)
    print_int(ipc_sayisi(0))
    print_nl()
    print_pack("dok:" as pack)
    print_int(d)
    print_nl()
    print_pack("tur:" as pack)
    print_int(n)
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#
    )
}

/// Konuğun sıfıra bölmesi tüm makineyi değil yalnızca kendisini öldürür.
#[test]
fn sifira_bolen_konuk_budanir_sistem_yasar() {
    let kaynak = tuzak_kaynagi("(7 / s) ~> s\n    print_int(s)");
    let (metin, _) = kos(&gecici_derle("tuzak_bolme", &kaynak), 3_000_000);
    assert!(
        !metin.contains('Y'),
        "konuk arizadan sonra devam etmemeli:\n{metin}"
    );
    assert_eq!(alan(&metin, "dur:"), G_ZOMBI as i64, "konuk zombi:\n{metin}");
    assert_eq!(alan(&metin, "kod:"), 0x101, "sifira bolme kodu:\n{metin}");
    assert_eq!(alan(&metin, "zrf:"), 1, "olum ilmuhaberi gelmeli:\n{metin}");
    assert!(
        alan(&metin, "tur:") > 0,
        "PID 0 konugun olumunden sonra kosmaya devam etmeli:\n{metin}"
    );
}

/// Kod bölgesine izinsiz yazma bellek ihlali kodunu üretir.
#[test]
fn bellek_ihlali_konugu_budar() {
    // Kod bolgesine veri yazmasi: bit 30 kurulu bir isaretciye yazmak
    // KOD_YAZMA_IZNI kapaliyken donanimsal koruma ihlalidir.
    let kaynak = tuzak_kaynagi("0x40000000 ~> cell p
    1 ~> p[0]");
    let (metin, _) = kos(&gecici_derle("tuzak_bellek", &kaynak), 3_000_000);
    assert_eq!(alan(&metin, "dur:"), G_ZOMBI as i64, "konuk zombi:\n{metin}");
    assert_eq!(alan(&metin, "kod:"), 0x103, "bellek ihlali kodu:\n{metin}");
}

/// Tuzak yordamı dökülmez: arıza herhangi bir derinlikte patlayabildiği için
/// donanım pencereyi tahliye eder ve yordam boş pencerede uyanır.
///
/// Ölçüm PID 0'ın kendi bekleme döngüsünü de sayar; karşılaştırma bu yüzden
/// mutlak sıfıra değil, aynı programın arızasız sürümüne karşı yapılır.
#[test]
fn tuzak_yordami_dokulmez() {
    let arizali = tuzak_kaynagi("(7 / s) ~> s\n    print_int(s)");
    let saglikli = tuzak_kaynagi("(7 + s) ~> s\n    print_int(s)");
    let (m1, _) = kos(&gecici_derle("tuzak_dok_ariza", &arizali), 3_000_000);
    let (m2, _) = kos(&gecici_derle("tuzak_dok_saglik", &saglikli), 3_000_000);
    assert_eq!(
        alan(&m1, "tur:"),
        alan(&m2, "tur:"),
        "iki kosu ayni sayida tur atmali, yoksa dokulme karsilastirilamaz"
    );
    let fark = alan(&m1, "dok:") - alan(&m2, "dok:");
    assert!(
        fark <= 2,
        "tuzak yolu arizasiz yola gore {fark} sozcuk fazla dokuldu\n{m1}\n---\n{m2}"
    );
}

/// Ölüm ilmuhaberi hata kodunu ve patlama adresini taşır.
#[test]
fn olum_ilmuhaberi_kod_ve_adres_tasir() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/bellek.flow"
include "kutuphane/tuzak.flow"

flow konuk() =>
    0 ~> cell s
    (7 / s) ~> s
    print_int(s)
[: end :]

entry main =>
    alloc t[256] in @data
    alloc kutu[128] in @data
    alloc zarf[8] in @data
    gorev_baslat(t, 2)
    ipc_kur(kutu)
    gorev_dogur(1, 0x40000000 | akis_adresi(konuk))
    gorev_on_alim_ac(2000)
    0 ~> cell n
    loop gorev_durumu(1) != 6 =>
        n + 1 ~> n
        guard n < 50000 else =>
            6 ~> n
        [: end :]
    [: end :]
    gorev_on_alim_kapat()
    ipc_al(zarf) ~> (cell v)
    print_pack("var:" as pack)
    print_int(v)
    print_nl()
    print_pack("kyn:" as pack)
    print_int(zarf[0])
    print_nl()
    print_pack("tip:" as pack)
    print_int(zarf[2])
    print_nl()
    print_pack("boy:" as pack)
    print_int(zarf[3])
    print_nl()
    print_pack("hta:" as pack)
    print_int(zarf[4])
    print_nl()
    -- Patlama adresi kod bolgesinde olmali: bit 30 kurulu.
    print_pack("kod:" as pack)
    print_int((zarf[5] >> 30) & 1)
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (metin, _) = kos(&gecici_derle("tuzak_zarf", kaynak), 3_000_000);
    assert_eq!(alan(&metin, "var:"), 1, "zarf alinmali:\n{metin}");
    assert_eq!(alan(&metin, "kyn:"), 1, "kaynak olen gorev:\n{metin}");
    assert_eq!(alan(&metin, "tip:"), 3, "IPC_VERI:\n{metin}");
    assert_eq!(alan(&metin, "boy:"), 2, "iki sozcukluk yuk:\n{metin}");
    assert_eq!(alan(&metin, "hta:"), 0x101, "hata kodu:\n{metin}");
    assert_eq!(
        alan(&metin, "kod:"),
        1,
        "patlama adresi kod bolgesinde olmali:\n{metin}"
    );
}

/// Ölen görev arenasını, posta kutusunu ve -- yeniden doğduğunda -- çerçeve
/// göstericisini temiz devreder.
#[test]
fn olen_gorev_kaynaklarini_birakir() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/bellek.flow"
include "kutuphane/tuzak.flow"

flow konuk() =>
    arena_ayir(64) ~> (cell a)
    0 ~> cell s
    (7 / s) ~> s
    print_int(a + s)
[: end :]

entry main =>
    alloc t[256] in @data
    alloc kutu[128] in @data
    alloc zarf[8] in @data
    gorev_baslat(t, 2)
    ipc_kur(kutu)
    gorev_dogur(1, 0x40000000 | akis_adresi(konuk))
    -- Konuga birkac zarf birakalim: olunce kuyrugu bosalmali.
    1 ~> zarf[2]
    1 ~> zarf[3]
    65 ~> zarf[4]
    ipc_gonder(1, zarf) ~> (cell g1)
    ipc_gonder(1, zarf) ~> (cell g2)
    gorev_on_alim_ac(2000)
    0 ~> cell n
    loop gorev_durumu(1) != 6 =>
        n + 1 ~> n
        guard n < 50000 else =>
            6 ~> n
        [: end :]
    [: end :]
    gorev_on_alim_kapat()
    gorev_blogu(1) ~> (cell b)
    print_pack("are:" as pack)
    print_int(b[114] - b[126])
    print_nl()
    print_pack("pst:" as pack)
    print_int(b[125])
    print_nl()
    -- Yeniden dogurma cerceve gostericisini tabana geri kurar.
    gorev_dogur(1, 0x40000000 | akis_adresi(konuk))
    gorev_blogu(1) ~> b
    print_pack("crc:" as pack)
    print_int(b[113] - arena_konuk_cerceve(1))
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (metin, _) = kos(&gecici_derle("tuzak_kaynak", kaynak), 3_000_000);
    assert_eq!(
        alan(&metin, "are:"),
        0,
        "arena tabana cekilmeli:\n{metin}"
    );
    assert_eq!(alan(&metin, "pst:"), 0, "posta kutusu bosalmali:\n{metin}");
    assert_eq!(
        alan(&metin, "crc:"),
        0,
        "yeniden dogan gorev cerceveyi tabandan alir:\n{metin}"
    );
}

/// PID 0'ın arızası kurtarılamaz: makine bilinçli olarak durur.
#[test]
fn pid_sifir_arizasi_cekirdek_panigidir() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/bellek.flow"
include "kutuphane/tuzak.flow"

entry main =>
    alloc t[256] in @data
    gorev_baslat(t, 1)
    0 ~> cell s
    (7 / s) ~> s
    print_int(s)
[: end :]
"#;
    let ikili = gecici_derle("tuzak_panik", kaynak);
    let mut cpu = Cpu::yeni();
    let io = TamponIo::yeni();
    let cikti = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
    let durum = cpu.calistir(1_000_000).expect("panik tuzak yaymamali");
    let metin = String::from_utf8_lossy(&cikti.lock().unwrap()).to_string();
    assert!(
        matches!(durum, CalismaDurumu::Durdu(_)),
        "makine durmali: {durum:?}"
    );
    assert_eq!(
        cpu.cikis_kodu(),
        Some(0x101),
        "cikis kodu hata kodu olmali:
{metin}"
    );
    assert!(
        metin.contains("PNC:257"),
        "panik hata kodunu basmali:\n{metin}"
    );
}

// --- Arena dilimleri ve sınır nöbetçileri --------------------------------------

/// Standart harita: her görev kendi diliminde, dilimler örtüşmüyor.
#[test]
fn arena_dilimleri_ortusmuyor() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/bellek.flow"

flow bas(pack ad, cell v) =>
    print_pack(ad)
    print_int(v)
    print_nl()
[: end :]

entry main =>
    alloc tablo[384] in @data
    gorev_baslat(tablo, 3)
    arena_sinirlarini_kur(0)
    arena_sinirlarini_kur(1)
    arena_sinirlarini_kur(2)
    bas("t_0:" as pack, arena_tabani(0))
    bas("v_0:" as pack, arena_tavani(0))
    bas("t_1:" as pack, arena_tabani(1))
    bas("v_1:" as pack, arena_tavani(1))
    bas("t_2:" as pack, arena_tabani(2))
    bas("v_2:" as pack, arena_tavani(2))
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (m, _) = kos(&gecici_derle("dilim", kaynak), 3_000_000);
    let t0 = alan(&m, "t_0:");
    let v0 = alan(&m, "v_0:");
    let t1 = alan(&m, "t_1:");
    let v1 = alan(&m, "v_1:");
    let t2 = alan(&m, "t_2:");
    let v2 = alan(&m, "v_2:");

    assert_eq!(t0, 0x4000, "PID 0 derleyicinin arena baslangicinda:\n{m}");
    assert_eq!(v0, 0x7000, "PID 0 konuk bolgesine tasmiyor:\n{m}");
    // Konuk dilimleri: taban + 0x400 arena, taban + 0x1000 tavan.
    assert_eq!(t1, 0x7400, "PID 1 arenasi:\n{m}");
    assert_eq!(v1, 0x8000, "PID 1 tavani:\n{m}");
    assert_eq!(t2, 0x8400, "PID 2 arenasi:\n{m}");
    assert_eq!(v2, 0x9000, "PID 2 tavani:\n{m}");
    // Ortusme yok: her dilimin tavani bir sonrakinin tabaninin altinda.
    assert!(v0 <= t1 - 0x400, "PID 0 ile PID 1 ortusmemeli");
    assert!(v1 <= t2 - 0x400, "PID 1 ile PID 2 ortusmemeli");
}

/// Nöbetçi gerçekten durduruyor mu: tavanı aşan tahsis 0 döner ve imleç
/// **kıpırdamaz**.
///
/// İkinci koşul birincisi kadar önemli: reddedilen bir tahsis imleci
/// ilerletseydi, sonraki geçerli tahsis komşunun alanına düşerdi.
#[test]
fn arena_tavani_asan_tahsis_reddedilir() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/bellek.flow"

flow bas(pack ad, cell v) =>
    print_pack(ad)
    print_int(v)
    print_nl()
[: end :]

entry main =>
    alloc tablo[256] in @data
    gorev_baslat(tablo, 2)
    arena_sinirlarini_kur(0)
    -- Kalan alanin tamamindan bir fazlasini iste.
    arena_kalan() ~> (cell n)
    arena_ayir(n + 1) ~> (cell p)
    bas("red:" as pack, p)
    bas("kal:" as pack, arena_kalan())
    -- Sinira tam oturan tahsis kabul edilmeli.
    arena_ayir(n) ~> (cell q)
    bas("kab:" as pack, q)
    bas("son:" as pack, arena_kalan())
    -- Artik hicbir sey sigmaz.
    arena_ayir(1) ~> (cell r)
    bas("dol:" as pack, r)
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (m, _) = kos(&gecici_derle("tavan", kaynak), 3_000_000);
    let kalan = alan(&m, "kal:");
    assert_eq!(alan(&m, "red:"), 0, "tavani asan tahsis reddedilmeli:\n{m}");
    assert!(kalan > 0, "reddedilen tahsis imleci ilerletmemeli:\n{m}");
    assert_ne!(alan(&m, "kab:"), 0, "sinira oturan tahsis kabul edilmeli:\n{m}");
    assert_eq!(alan(&m, "son:"), 0, "arena tam dolmali:\n{m}");
    assert_eq!(alan(&m, "dol:"), 0, "dolu arenada tahsis reddedilmeli:\n{m}");
}

/// İşaret/geri çifti geçici tahsisleri toplu bırakıyor mu?
///
/// `arena_sifirla` tabana kadar iner ve çağrılmadan önce yapılmış tahsisleri
/// de geçersizleştirir. Test bunu da gösteriyor: sıfırlamadan sonra kalan
/// alan, ölçüme başlanan andakinden `tablo`nun boyu kadar **fazladır** —
/// yani masaüstü gibi uzun ömürlü yapılarını arenada tutan bir görev
/// `arena_sifirla` çağırmamalı.
#[test]
fn arena_isaret_geri_cifti_gecici_tahsisi_birakir() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/bellek.flow"

entry main =>
    alloc tablo[256] in @data
    gorev_baslat(tablo, 2)
    arena_sinirlarini_kur(0)
    arena_kalan() ~> (cell bas)
    arena_isaret() ~> (cell m)
    arena_ayir(100) ~> (cell a)
    arena_ayir(200) ~> (cell b)
    print_pack("ara:" as pack)
    print_int(bas - arena_kalan())
    print_nl()
    print_pack("frk:" as pack)
    print_int(b - a)
    print_nl()
    arena_geri(m)
    print_pack("ger:" as pack)
    print_int(bas - arena_kalan())
    print_nl()
    arena_sifirla()
    print_pack("faz:" as pack)
    print_int(arena_kalan() - bas)
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (m, _) = kos(&gecici_derle("sifirla", kaynak), 3_000_000);
    assert_eq!(alan(&m, "ara:"), 300, "iki tahsis 300 sozcuk tutmali:\n{m}");
    assert_eq!(alan(&m, "frk:"), 100, "ikinci tahsis ilkinin ardinda:\n{m}");
    assert_eq!(alan(&m, "ger:"), 0, "isarete donus 300 sozcugu geri vermeli:\n{m}");
    assert_eq!(
        alan(&m, "faz:"),
        256,
        "sifirlama tabana iner ve tabloyu da serbest birakir:\n{m}"
    );
}

/// Görev zombiye düştüğünde arenası tabanına geri çekiliyor mu?
#[test]
fn zombi_gorevin_arenasi_geri_alinir() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/bellek.flow"

flow konuk() =>
    arena_ayir(500) ~> (cell p)
[: end :]

entry main =>
    alloc tablo[256] in @data
    gorev_baslat(tablo, 2)
    arena_sinirlarini_kur(0)
    gorev_dogur(1, akis_adresi(konuk))
    gorev_on_alim_ac(2000)
    0 ~> cell i
    loop (gorev_durumu(1) != 6) & (i < 40000) =>
        i + 1 ~> i
    [: end :]
    gorev_on_alim_kapat()
    print_pack("dur:" as pack)
    print_int(gorev_durumu(1))
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (m, cpu) = kos(&gecici_derle("zombi", kaynak), 9_000_000);
    assert_eq!(alan(&m, "dur:") as u32, G_ZOMBI, "gorev bitmeli:\n{m}");
    let b = taban_pid(&cpu, 1);
    let arena = cpu.ram_oku(b + 114).unwrap();
    let taban = cpu.ram_oku(b + 126).unwrap();
    assert_eq!(taban, 0x7400, "PID 1'in arena tabani");
    assert_eq!(arena, taban, "zombi gorevin imleci tabana cekilmeli");
}

/// Yeni doğan görev dilimini sıfırlanmış devralıyor mu?
#[test]
fn dogan_gorev_dilimini_temiz_devralir() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/bellek.flow"

flow konuk() =>
    0 ~> cell n
[: end :]

entry main =>
    alloc tablo[256] in @data
    gorev_baslat(tablo, 2)
    -- Konugun dilimine cop birak.
    0x7400 ~> cell p
    12345 ~> p[0]
    54321 ~> p[500]
    gorev_dogur(1, akis_adresi(konuk))
    print_pack("i_0:" as pack)
    print_int(p[0])
    print_nl()
    print_pack("i_1:" as pack)
    print_int(p[500])
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (m, _) = kos(&gecici_derle("temiz", kaynak), 3_000_000);
    assert_eq!(alan(&m, "i_0:"), 0, "dilim temizlenmeli:\n{m}");
    assert_eq!(alan(&m, "i_1:"), 0, "dilim sonuna kadar temizlenmeli:\n{m}");
}

/// Nöbetçi kurulmamışken tahsis sınırsızdır.
///
/// `bellek.flow` içeren bir program çekirdek olmadan (kabuk altında) da
/// koşabilmeli.
#[test]
fn nobetci_yokken_tahsis_sinirsiz() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/bellek.flow"

entry main =>
    arena_ayir(1000) ~> (cell p)
    print_pack("ayr:" as pack)
    print_int((p >> 12) & 0xF)
    print_nl()
    print_pack("kal:" as pack)
    print_int(arena_kalan() + 1)
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (m, _) = kos(&gecici_derle("nobetsiz", kaynak), 1_000_000);
    assert_eq!(alan(&m, "ayr:"), 4, "tahsis 0x4xxx bolgesinden gelmeli:\n{m}");
    assert_eq!(alan(&m, "kal:"), 0, "sinir yokken kalan -1:\n{m}");
}

// --- IPC: zarf tabanlı posta kutusu -------------------------------------------

/// Zarf gidiş dönüşü: alan alan aynı mı, kaynak/hedef doldu mu?
#[test]
fn ipc_zarfi_alanlariyla_birlikte_tasir() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/ipc.flow"

entry main =>
    alloc tablo[256] in @data
    alloc pk[128] in @data
    alloc z[8] in @data
    gorev_baslat(tablo, 2)
    ipc_kur(pk)

    3 ~> z[2]
    2 ~> z[3]
    1234 ~> z[4]
    5678 ~> z[5]
    ipc_gonder(0, z) ~> (cell k)
    print_pack("gon:" as pack)
    print_int(k)
    print_nl()
    print_pack("say:" as pack)
    print_int(ipc_sayisi(0))
    print_nl()

    -- Tamponu boz: alim gercekten kuyruktan okumali.
    0 ~> z[4]
    0 ~> z[5]
    ipc_al(z) ~> (cell v)
    print_pack("alm:" as pack)
    print_int(v)
    print_nl()
    print_pack("kay:" as pack)
    print_int(z[0])
    print_nl()
    print_pack("hed:" as pack)
    print_int(z[1])
    print_nl()
    print_pack("tip:" as pack)
    print_int(z[2])
    print_nl()
    print_pack("boy:" as pack)
    print_int(z[3])
    print_nl()
    print_pack("y_0:" as pack)
    print_int(z[4])
    print_nl()
    print_pack("y_1:" as pack)
    print_int(z[5])
    print_nl()
    print_pack("bos:" as pack)
    print_int(ipc_sayisi(0))
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (m, _) = kos(&gecici_derle("ipczarf", kaynak), 3_000_000);
    assert_eq!(alan(&m, "gon:"), 1, "zarf birakilmali:\n{m}");
    assert_eq!(alan(&m, "say:"), 1, "kuyrukta bir zarf:\n{m}");
    assert_eq!(alan(&m, "alm:"), 1, "zarf alinmali:\n{m}");
    assert_eq!(alan(&m, "kay:"), 0, "KAYNAK_PID doldurulmali:\n{m}");
    assert_eq!(alan(&m, "hed:"), 0, "HEDEF_PID doldurulmali:\n{m}");
    assert_eq!(alan(&m, "tip:"), 3, "MESAJ_TIPI korunmali:\n{m}");
    assert_eq!(alan(&m, "boy:"), 2, "YUK_BOYU korunmali:\n{m}");
    assert_eq!(alan(&m, "y_0:"), 1234, "yuk korunmali:\n{m}");
    assert_eq!(alan(&m, "y_1:"), 5678, "yuk korunmali:\n{m}");
    assert_eq!(alan(&m, "bos:"), 0, "kuyruk bosalmali:\n{m}");
}

/// Kuyruk dolduğunda bloklamayan gönderim 0 döner; halka sekizde durur.
#[test]
fn ipc_kuyrugu_dolunca_gonderim_reddedilir() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/ipc.flow"

entry main =>
    alloc tablo[256] in @data
    alloc pk[128] in @data
    alloc z[8] in @data
    gorev_baslat(tablo, 2)
    ipc_kur(pk)
    0 ~> cell basarili
    0 ~> cell i
    loop i < 12 =>
        ipc_gonder(0, z) ~> (cell k)
        guard k != 1 else =>
            basarili + 1 ~> basarili
        [: end :]
        i + 1 ~> i
    [: end :]
    print_pack("kab:" as pack)
    print_int(basarili)
    print_nl()
    print_pack("say:" as pack)
    print_int(ipc_sayisi(0))
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (m, _) = kos(&gecici_derle("ipcdolu", kaynak), 3_000_000);
    assert_eq!(alan(&m, "kab:"), 8, "sekiz zarf kabul edilmeli:\n{m}");
    assert_eq!(alan(&m, "say:"), 8, "kuyruk sekizde durmali:\n{m}");
}

/// Posta kutusu kurulmamışken gönderim 2 döner ve bellek bozulmaz.
///
/// `ipc.flow` içeren bir konuk çekirdek olmadan da (kabuk altında) koşabilmeli.
/// Koruma olmasaydı taban 0 üzerinden yazma doğrudan vektör tablosunu ezerdi.
#[test]
fn ipc_posta_kutusu_yokken_zarfi_dusurur() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/ipc.flow"

entry main =>
    alloc z[8] in @data
    7 ~> z[4]
    ipc_gonder(0, z) ~> (cell k)
    print_pack("gon:" as pack)
    print_int(k)
    print_nl()
    print_pack("vek:" as pack)
    print_int((@data[16] >> 30) & 1)
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (m, cpu) = kos(&gecici_derle("ipcyok", kaynak), 1_000_000);
    assert_eq!(alan(&m, "gon:"), 2, "posta kutusu yok kodu:\n{m}");
    assert_eq!(
        alan(&m, "vek:"),
        1,
        "vektor tablosu bozulmamali, hala kod adresi olmali: {m}"
    );
    // Cekirdek kuresellerinin tabani da el degmemis olmali.
    assert_eq!(cpu.ram_oku(CEKIRDEK).unwrap(), 0);
}

/// Alıcı `BLOKLU_IPC_AL`'da beklerken gönderici onu doğrudan uyandırıyor mu?
#[test]
fn ipc_bekleyen_alici_gonderici_tarafindan_uyandirilir() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/ipc.flow"

flow gonderen() =>
    alloc z[8] in @data
    -- Once biraz oyalanm ki PID 0 gercekten bloklansin.
    0 ~> cell i
    loop i < 20000 =>
        i + 1 ~> i
    [: end :]
    42 ~> z[4]
    ipc_gonder(0, z) ~> (cell k)
[: end :]

entry main =>
    alloc tablo[256] in @data
    alloc pk[128] in @data
    alloc z[8] in @data
    gorev_baslat(tablo, 2)
    ipc_kur(pk)
    gorev_kur(1, akis_adresi(gonderen), 0x2400, 0x2800)
    gorev_oncelik_kur(0, 2)
    gorev_on_alim_ac(2000)
    ipc_al_bekle(z, 4000000) ~> (cell v)
    gorev_on_alim_kapat()
    print_pack("alm:" as pack)
    print_int(v)
    print_nl()
    print_pack("yuk:" as pack)
    print_int(z[4])
    print_nl()
    print_pack("kay:" as pack)
    print_int(z[0])
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (m, cpu) = kos(&gecici_derle("ipcbekle", kaynak), 9_000_000);
    assert_eq!(alan(&m, "alm:"), 1, "zarf alinmali:\n{m}");
    assert_eq!(alan(&m, "yuk:"), 42, "yuk dogru gelmeli:\n{m}");
    assert_eq!(alan(&m, "kay:"), 1, "gonderen PID 1 olmali:\n{m}");
    assert_eq!(cpu.ram_oku(BEKLEYEN_SAYISI).unwrap(), 0, "bekleyen sayaci kapanmali");
}

/// Geri baskı: dolu kuyruğa bloklanarak yazan görev, alıcı boşaltınca uyanıyor.
#[test]
fn ipc_geri_baski_alici_bosaltinca_cozulur() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/ipc.flow"

-- On zarf gonderir: kuyruk sekiz aldigi icin ikisinde bloklanir.
flow tasiran() =>
    alloc z[8] in @data
    0 ~> cell i
    loop i < 10 =>
        i ~> z[4]
        ipc_gonder_bekle(0, z)
        i + 1 ~> i
    [: end :]
[: end :]

entry main =>
    alloc tablo[256] in @data
    alloc pk[128] in @data
    alloc z[8] in @data
    gorev_baslat(tablo, 2)
    ipc_kur(pk)
    gorev_kur(1, akis_adresi(tasiran), 0x2400, 0x2800)
    gorev_oncelik_kur(0, 3)
    gorev_on_alim_ac(2000)

    -- Gorev bloklanana kadar bekle, sonra tek tek bosalt.
    0 ~> cell alinan
    0 ~> cell i
    loop (alinan < 10) & (i < 200000) =>
        ipc_al(z) ~> (cell v)
        guard v == 0 else =>
            alinan + 1 ~> alinan
        [: end :]
        i + 1 ~> i
    [: end :]
    gorev_on_alim_kapat()
    print_pack("alm:" as pack)
    print_int(alinan)
    print_nl()
    print_pack("son:" as pack)
    print_int(z[4])
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (m, cpu) = kos(&gecici_derle("ipcbaski", kaynak), 9_000_000);
    assert_eq!(
        alan(&m, "alm:"),
        10,
        "on zarfin hepsi gelmeli, hicbiri dusmemeli:\n{m}"
    );
    assert_eq!(alan(&m, "son:"), 9, "son zarfin yuku:\n{m}");
    assert_eq!(cpu.ram_oku(BEKLEYEN_SAYISI).unwrap(), 0, "bekleyen sayaci kapanmali");
}

// --- Koşullu olay uykusu ------------------------------------------------------

/// Girdi bekleyen PID 0, CPU'yu konuk göreve bırakıyor mu?
///
/// Karşılaştırma tek koşuda yapılıyor: aynı program önce olay uykusu olmadan,
/// sonra uykuyla ölçülüyor. Tek bir orana bakmak yanıltıcı olurdu — sayı,
/// gözetmenin döngü gövdesinin ne kadar pahalı olduğuna bağlı.
#[test]
fn girdi_uykusu_cpuyu_konuga_birakir() {
    let govde = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

flow isci() =>
    0 ~> cell n
    loop n < 2000000 =>
        n + 1 ~> n
    [: end :]
[: end :]

-- Gozetmenin "kare cizimi": her turda bir miktar is yapar.
flow kare_ciz() =>
    0 ~> cell n
    loop n < 3000 =>
        n + 1 ~> n
    [: end :]
[: end :]

entry main =>
    alloc tablo[256] in @data
    gorev_baslat(tablo, 2)
    gorev_kur(1, akis_adresi(isci), 0x2400, 0x2800)
    gorev_on_alim_ac(2000)
    @io[0xFE03] ~> cell t0
    loop (@io[0xFE03] - t0) < 400000 =>
        kare_ciz()
        UYKU
    [: end :]
    gorev_on_alim_kapat()
    print_pack("kon:" as pack)
    gorev_komut_sayisi(1) ~> (cell a)
    print_int(a)
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let (uykusuz, _) = kos(
        &gecici_derle("uykusuz", &govde.replace("UYKU", "0 ~> cell bos")),
        9_000_000,
    );
    let (uykulu, _) = kos(
        &gecici_derle("uykulu", &govde.replace("UYKU", "gorev_girdi_bekle(40000)")),
        9_000_000,
    );
    let a = alan(&uykusuz, "kon:");
    let b = alan(&uykulu, "kon:");
    assert!(
        b > a * 2,
        "olay uykusu konugun payini belirgin artirmali ({a} -> {b})"
    );
}

/// Uyandıran olayın türü `BEKLEME_KODU`'na yazılıyor mu?
///
/// Klavye kuyruğuna bir tuş bırakılıyor; görev bit 0 ile uyanmalı. Tuşun
/// kendisi kuyrukta kalmalı — çizelgeleyici `GIRDI_DURUM`'u (0xFE44) okur,
/// klavye kuyruğunu (0xFE43) değil.
#[test]
fn girdi_uykusu_tus_gelince_uyanir_ve_tusu_yemez() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

flow isci() =>
    0 ~> cell n
    loop n < 2000000 =>
        n + 1 ~> n
    [: end :]
[: end :]

entry main =>
    alloc tablo[256] in @data
    gorev_baslat(tablo, 2)
    gorev_kur(1, akis_adresi(isci), 0x2400, 0x2800)
    gorev_on_alim_ac(2000)
    gorev_girdi_bekle(4000000)
    -- Buraya ancak tus gelince donulur; tavan sure cok uzun.
    gorev_on_alim_kapat()
    print_pack("kod:" as pack)
    gorev_girdi_kodu(0) ~> (cell k)
    print_int(k)
    print_nl()
    print_pack("tus:" as pack)
    print_int(@io[0xFE43])
    print_nl()
    @io[0xFE04] <~ 0
[: end :]
"#;
    let ikili = gecici_derle("girditus", kaynak);
    let mut cpu = Cpu::yeni();
    let io = TamponIo::yeni();
    let cikti = io.cikti_tutamaci();
    cpu.io_ayarla(Box::new(io));
    cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
    // Once bir sure kostur: PID 0 uykuya girsin, konuk ilerlesin.
    for _ in 0..200_000 {
        if !cpu.calisiyor {
            break;
        }
        cpu.adimi_calistir().expect("tuzaksiz");
    }
    assert_eq!(
        cpu.ram_oku(taban_pid(&cpu, 0) + D_DURUM).unwrap(),
        durum::BLOKLU_GIRDI,
        "PID 0 girdi bekliyor olmali"
    );
    cpu.klavye_tus_bas(65);
    let son = cpu.calistir(2_000_000).expect("tuzaksiz");
    assert!(matches!(son, CalismaDurumu::Durdu(_)), "{son:?}");
    let metin = String::from_utf8_lossy(&cikti.lock().unwrap()).to_string();
    assert_eq!(alan(&metin, "kod:") & 1, 1, "klavye biti kurulu olmali:\n{metin}");
    assert_eq!(alan(&metin, "tus:"), 65, "tus kuyrukta kalmali:\n{metin}");
}

/// Koşabilir başka görev yokken olay uykusu etkisizdir.
///
/// Etkili olsaydı çizelgeleyicinin `KDON` ile döneceği yer kalmazdı.
#[test]
fn kosabilir_gorev_yokken_girdi_uykusu_etkisiz() {
    let kaynak = r#"
include "kutuphane/stdlib.flow"
include "kutuphane/gorev.flow"

entry main =>
    alloc tablo[128] in @data
    gorev_baslat(tablo, 1)
    gorev_on_alim_ac(2000)
    gorev_girdi_bekle(100000)
    0 ~> cell i
    loop i < 20000 =>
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
    let (metin, _) = kos(&gecici_derle("girdibos", kaynak), 9_000_000);
    assert_eq!(
        alan(&metin, "dur:") as u32,
        G_KOSUYOR,
        "PID 0 uykuya girmemeli:\n{metin}"
    );
    assert_eq!(alan(&metin, "bek:"), 0, "bekleyen sayaci artmamali:\n{metin}");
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
