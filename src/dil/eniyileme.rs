//! Komut düzeyinde peephole eniyileme geçişi.
//!
//! [`eniyile`] kuralları değişiklik kalmayana kadar (en çok [`AZAMI_GECIS`]
//! tur) tekrar tekrar işletir. Kurallar iki öbekte toplanır:
//!
//! ## Yığın ve ALU sadeleştirmeleri
//!
//! | Kalıp | Sonuç |
//! | --- | --- |
//! | `YUKLE v` + `AT`, `KOP Yk` + `AT` | silinir |
//! | `TOPLA_S Ya, 0` | silinir |
//! | `TOPLA_S Ya, c1` + `TOPLA_S Ya, c2` | `TOPLA_S Ya, c1+c2` (22-bit sınırıyla) |
//! | `DEGIL Ya -> Ya` + `DEGIL Ya -> Ya` | silinir |
//! | `YUKLE x` + `YUKLE y` + `ALU Y1, Y0 -> Y1` + `AT` | `YUKLE f(x,y)` |
//! | `YUKLE v` + `YUKLE adr` + `YAZ Y1 -> [Y0 +0]` + `AT` + `AT` | `YUKLE v` + `YAZ Y0 -> [Y0 +adr-v]` + `AT` |
//!
//! ## Kontrol akışı sadeleştirmeleri
//!
//! * `ATLA`/`DON`/`DUR` sonrası, bir sonraki etikete kadar olan kod budanır.
//! * Hemen altındaki etikete atlayan `ATLA` silinir.
//! * Hedefinde yalnızca `DON` (veya `DUR`) bulunan `ATLA` o komutla değişir.
//!
//! Yorumlar kalıp eşlemede saydamdır: bir yorum iki komutun arasına girse de
//! kural uygulanır. Etiketler saydam **değildir**; başka bir yoldan gelinen
//! nokta olduğu için kalıbı böler.

use super::kod_uretec::{sabit_islem, Hedef, KomutTaslagi, YUKLE_SINIRI};

/// Sabit noktaya ulaşana kadar denenecek en çok geçiş sayısı.
pub const AZAMI_GECIS: usize = 10;

/// 22-bit işaretli `TOPLA_S` alanının sınırları.
const TOPLA_S_ALT: i64 = -(1 << 21);
const TOPLA_S_UST: i64 = (1 << 21) - 1;
/// 18-bit işaretli `YAZ`/`AL` ofset alanının sınırları.
const OFSET_ALT: i64 = -(1 << 17);
const OFSET_UST: i64 = (1 << 17) - 1;

/// Komut listesini sabit noktaya kadar sadeleştirir.
pub fn eniyile(mut komutlar: Vec<KomutTaslagi>) -> Vec<KomutTaslagi> {
    for _ in 0..AZAMI_GECIS {
        let mut degisti = false;
        degisti |= yigin_sadelestir(&mut komutlar);
        degisti |= sabit_katla(&mut komutlar);
        degisti |= adres_kaydirmasi_katla(&mut komutlar);
        degisti |= olu_kod_buda(&mut komutlar);
        degisti |= gereksiz_atlama_sil(&mut komutlar);
        degisti |= kuyruk_atlamasi_cevir(&mut komutlar);
        if !degisti {
            break;
        }
    }
    komutlar
}

/// Yorumları atlayarak anlamlı düğümlerin indekslerini verir.
fn anlamli(komutlar: &[KomutTaslagi]) -> Vec<usize> {
    (0..komutlar.len())
        .filter(|&i| !matches!(komutlar[i], KomutTaslagi::Yorum(_)))
        .collect()
}

/// İşaretlenen indeksleri atarak listeyi yeniden kurar.
fn silinenleri_uygula(komutlar: &mut Vec<KomutTaslagi>, silinecek: &[bool]) -> bool {
    if !silinecek.iter().any(|&s| s) {
        return false;
    }
    let mut i = 0;
    komutlar.retain(|_| {
        let tut = !silinecek[i];
        i += 1;
        tut
    });
    true
}

/// Yığını nötrleyen ve etkisiz ALU komutlarını siler.
fn yigin_sadelestir(komutlar: &mut Vec<KomutTaslagi>) -> bool {
    let idx = anlamli(komutlar);
    let mut silinecek = vec![false; komutlar.len()];
    let mut i = 0;
    while i < idx.len() {
        let bu = idx[i];
        // Tek komutluk kural: etkisiz sabit toplama.
        if matches!(komutlar[bu], KomutTaslagi::ToplaS { sabit: 0, .. }) {
            silinecek[bu] = true;
            i += 1;
            continue;
        }
        let Some(&sonraki) = idx.get(i + 1) else {
            break;
        };
        let ilk_itiyor = matches!(
            komutlar[bu],
            KomutTaslagi::Yukle(_) | KomutTaslagi::YukleEtiket(_) | KomutTaslagi::Kop(_)
        );
        // Ittikten hemen sonra atmak etkisizdir.
        if ilk_itiyor && matches!(komutlar[sonraki], KomutTaslagi::At) {
            silinecek[bu] = true;
            silinecek[sonraki] = true;
            i += 2;
            continue;
        }
        // Yerinde uygulanan iki tumleme birbirini goturur.
        if let (
            KomutTaslagi::Degil {
                a: a1,
                hedef: Hedef::Yazmac(h1),
            },
            KomutTaslagi::Degil {
                a: a2,
                hedef: Hedef::Yazmac(h2),
            },
        ) = (&komutlar[bu], &komutlar[sonraki])
        {
            if a1 == h1 && a2 == h2 && a1 == a2 {
                silinecek[bu] = true;
                silinecek[sonraki] = true;
                i += 2;
                continue;
            }
        }
        i += 1;
    }
    silinenleri_uygula(komutlar, &silinecek)
}

/// Ardışık sabit toplamaları ve iki sabit üzerindeki ALU işlemlerini katlar.
fn sabit_katla(komutlar: &mut Vec<KomutTaslagi>) -> bool {
    let idx = anlamli(komutlar);
    let mut silinecek = vec![false; komutlar.len()];
    let mut degisti = false;
    let mut i = 0;
    while i < idx.len() {
        // TOPLA_S Ya, c1 + TOPLA_S Ya, c2 -> TOPLA_S Ya, c1+c2
        if let (Some(&bu), Some(&sonraki)) = (idx.get(i), idx.get(i + 1)) {
            if let (
                KomutTaslagi::ToplaS {
                    hedef: h1,
                    sabit: c1,
                },
                KomutTaslagi::ToplaS {
                    hedef: h2,
                    sabit: c2,
                },
            ) = (&komutlar[bu], &komutlar[sonraki])
            {
                let toplam = c1 + c2;
                if h1 == h2 && (TOPLA_S_ALT..=TOPLA_S_UST).contains(&toplam) {
                    let hedef = *h1;
                    komutlar[bu] = KomutTaslagi::ToplaS {
                        hedef,
                        sabit: toplam,
                    };
                    silinecek[sonraki] = true;
                    degisti = true;
                    i += 2;
                    continue;
                }
            }
        }
        // YUKLE x + YUKLE y + ALU Y1, Y0 -> Y1 + AT  ->  YUKLE f(x, y)
        if let (Some(&a), Some(&b), Some(&c), Some(&d)) =
            (idx.get(i), idx.get(i + 1), idx.get(i + 2), idx.get(i + 3))
        {
            if let (
                KomutTaslagi::Yukle(x),
                KomutTaslagi::Yukle(y),
                KomutTaslagi::Alu {
                    mnemonik,
                    a: 1,
                    b: 0,
                    hedef: Hedef::Yazmac(1),
                },
                KomutTaslagi::At,
            ) = (
                &komutlar[a],
                &komutlar[b],
                &komutlar[c],
                &komutlar[d],
            ) {
                if let Some(sonuc) = sabit_islem(mnemonik, *x, *y) {
                    // Katlanan deger dogrudan YUKLE alanina sigmalidir.
                    if sonuc <= YUKLE_SINIRI {
                        komutlar[a] = KomutTaslagi::Yukle(sonuc);
                        silinecek[b] = true;
                        silinecek[c] = true;
                        silinecek[d] = true;
                        degisti = true;
                        i += 4;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    silinenleri_uygula(komutlar, &silinecek) || degisti
}

/// Sabit adresli belleğe yazmayı `YAZ`'ın ofset alanına katlar.
///
/// `YUKLE v` + `YUKLE adr` + `YAZ Y1 -> [Y0 +0]` + `AT` + `AT` dizisi,
/// `v` tabanına göre `adr - v` kaydırmasıyla tek yazmaç üzerinden yapılır:
/// `YUKLE v` + `YAZ Y0 -> [Y0 +(adr-v)]` + `AT`. İki komut kazandırır.
fn adres_kaydirmasi_katla(komutlar: &mut Vec<KomutTaslagi>) -> bool {
    let idx = anlamli(komutlar);
    let mut silinecek = vec![false; komutlar.len()];
    let mut degisti = false;
    let mut i = 0;
    while i + 4 < idx.len() {
        let (a, b, c, d, e) = (idx[i], idx[i + 1], idx[i + 2], idx[i + 3], idx[i + 4]);
        if let (
            KomutTaslagi::Yukle(deger),
            KomutTaslagi::Yukle(adres),
            KomutTaslagi::Yaz {
                veri: 1,
                taban: 0,
                ofset: 0,
            },
            KomutTaslagi::At,
            KomutTaslagi::At,
        ) = (
            &komutlar[a],
            &komutlar[b],
            &komutlar[c],
            &komutlar[d],
            &komutlar[e],
        ) {
            let kaydirma = *adres as i64 - *deger as i64;
            if (OFSET_ALT..=OFSET_UST).contains(&kaydirma) {
                komutlar[b] = KomutTaslagi::Yaz {
                    veri: 0,
                    taban: 0,
                    ofset: kaydirma,
                };
                silinecek[c] = true;
                silinecek[e] = true;
                degisti = true;
                i += 5;
                continue;
            }
        }
        i += 1;
    }
    silinenleri_uygula(komutlar, &silinecek) || degisti
}

/// Sonlandırıcıdan sonra gelen ve etikete bağlı olmayan kodu budar.
fn olu_kod_buda(komutlar: &mut Vec<KomutTaslagi>) -> bool {
    let idx = anlamli(komutlar);
    let mut silinecek = vec![false; komutlar.len()];
    let mut olu = false;
    for &i in &idx {
        match &komutlar[i] {
            KomutTaslagi::Etiket(_) => olu = false,
            komut if olu => {
                let _ = komut;
                silinecek[i] = true;
            }
            komut => olu = komut.sonlandirici_mi(),
        }
    }
    silinenleri_uygula(komutlar, &silinecek)
}

/// Hemen altındaki etikete atlayan `ATLA`'yı siler.
fn gereksiz_atlama_sil(komutlar: &mut Vec<KomutTaslagi>) -> bool {
    let idx = anlamli(komutlar);
    let mut silinecek = vec![false; komutlar.len()];
    for pencere in idx.windows(2) {
        let (bu, sonraki) = (pencere[0], pencere[1]);
        if let (KomutTaslagi::Atla(hedef), KomutTaslagi::Etiket(ad)) =
            (&komutlar[bu], &komutlar[sonraki])
        {
            if hedef == ad {
                silinecek[bu] = true;
            }
        }
    }
    silinenleri_uygula(komutlar, &silinecek)
}

/// Hedefinde yalnızca dönüş bulunan `ATLA`'yı o dönüşle değiştirir.
fn kuyruk_atlamasi_cevir(komutlar: &mut [KomutTaslagi]) -> bool {
    let idx = anlamli(komutlar);
    let mut degisti = false;
    for i in 0..komutlar.len() {
        let KomutTaslagi::Atla(hedef) = &komutlar[i] else {
            continue;
        };
        let Some(sonuc) = etiketteki_donus(komutlar, &idx, hedef) else {
            continue;
        };
        komutlar[i] = sonuc;
        degisti = true;
    }
    degisti
}

/// Etiketin (art arda gelen etiketleri atlayarak) ilk komutu `DON`/`DUR` ise onu verir.
fn etiketteki_donus(
    komutlar: &[KomutTaslagi],
    idx: &[usize],
    etiket: &str,
) -> Option<KomutTaslagi> {
    let konum = idx
        .iter()
        .position(|&i| matches!(&komutlar[i], KomutTaslagi::Etiket(ad) if ad == etiket))?;
    for &i in &idx[konum + 1..] {
        match &komutlar[i] {
            KomutTaslagi::Etiket(_) => continue,
            KomutTaslagi::Don => return Some(KomutTaslagi::Don),
            KomutTaslagi::Dur => return Some(KomutTaslagi::Dur),
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod testler {
    use super::*;
    use KomutTaslagi::*;

    fn alu(mnemonik: &'static str) -> KomutTaslagi {
        Alu {
            mnemonik,
            a: 1,
            b: 0,
            hedef: Hedef::Yazmac(1),
        }
    }

    fn degil(y: usize) -> KomutTaslagi {
        Degil {
            a: y,
            hedef: Hedef::Yazmac(y),
        }
    }

    // --- Yığın sadeleştirmeleri -------------------------------------------------

    #[test]
    fn etkisiz_yukleme_ve_bosaltma_silinir() {
        assert_eq!(eniyile(vec![Yukle(5), At]), vec![]);
        assert_eq!(eniyile(vec![Kop(0), At]), vec![]);
        assert_eq!(eniyile(vec![YukleEtiket("m".into()), At]), vec![]);
        // Aradaki yorum kurali bozmaz.
        assert_eq!(
            eniyile(vec![Yukle(5), Yorum("aciklama".into()), At]),
            vec![Yorum("aciklama".into())]
        );
        // Araya etiket girerse kural uygulanmaz: baska bir yoldan gelinebilir.
        let etiketli = vec![Yukle(5), Etiket("L".into()), At];
        assert_eq!(eniyile(etiketli.clone()), etiketli);
    }

    #[test]
    fn etkisiz_sabit_toplama_silinir() {
        assert_eq!(
            eniyile(vec![ToplaS { hedef: 0, sabit: 0 }, Don]),
            vec![Don]
        );
    }

    #[test]
    fn ardisik_sabit_toplamalar_katlanir() {
        assert_eq!(
            eniyile(vec![
                ToplaS { hedef: 2, sabit: 5 },
                ToplaS { hedef: 2, sabit: -2 },
                Don,
            ]),
            vec![ToplaS { hedef: 2, sabit: 3 }, Don]
        );
        // Farkli hedefler katlanmaz.
        let farkli = vec![
            ToplaS { hedef: 0, sabit: 1 },
            ToplaS { hedef: 1, sabit: 1 },
            Don,
        ];
        assert_eq!(eniyile(farkli.clone()), farkli);
        // 22-bit sinirini asan toplam katlanmaz.
        let tasan = vec![
            ToplaS {
                hedef: 0,
                sabit: 2_097_151,
            },
            ToplaS { hedef: 0, sabit: 1 },
            Don,
        ];
        assert_eq!(eniyile(tasan.clone()), tasan);
    }

    #[test]
    fn cift_tersleme_silinir() {
        assert_eq!(eniyile(vec![degil(0), degil(0), Don]), vec![Don]);
        // Farkli yazmaclar veya yerinde olmayan hedef sadelestirilmez.
        let farkli = vec![degil(0), degil(1), Don];
        assert_eq!(eniyile(farkli.clone()), farkli);
        let yerinde_degil = vec![
            Degil {
                a: 0,
                hedef: Hedef::Yazmac(1),
            },
            Degil {
                a: 0,
                hedef: Hedef::Yazmac(1),
            },
            Don,
        ];
        assert_eq!(eniyile(yerinde_degil.clone()), yerinde_degil);
    }

    #[test]
    fn iki_sabit_uzerinde_alu_katlanir() {
        assert_eq!(
            eniyile(vec![Yukle(79), Yukle(127), alu("VE"), At, Don]),
            vec![Yukle(79), Don]
        );
        assert_eq!(
            eniyile(vec![Yukle(7), Yukle(3), alu("TOP"), At, Don]),
            vec![Yukle(10), Don]
        );
        // Sifira bolme katlanmaz: calisma zamani tuzagi korunur.
        let bolme = vec![Yukle(1), Yukle(0), alu("BOL"), At, Don];
        assert_eq!(eniyile(bolme.clone()), bolme);
        // Sonuc YUKLE alanina sigmiyorsa katlanmaz.
        let buyuk = vec![Yukle(0x1F_FFFF), Yukle(2), alu("CRP"), At, Don];
        assert_eq!(eniyile(buyuk.clone()), buyuk);
    }

    #[test]
    fn sabit_adresli_yazma_ofsete_katlanir() {
        let sonuc = eniyile(vec![
            Yukle(79),
            Yukle(65024),
            Yaz {
                veri: 1,
                taban: 0,
                ofset: 0,
            },
            At,
            At,
            Don,
        ]);
        assert_eq!(
            sonuc,
            vec![
                Yukle(79),
                Yaz {
                    veri: 0,
                    taban: 0,
                    ofset: 65024 - 79,
                },
                At,
                Don,
            ]
        );
        // 18-bit ofsete sigmayan kaydirma katlanmaz.
        let uzak = vec![
            Yukle(0),
            Yukle(200_000),
            Yaz {
                veri: 1,
                taban: 0,
                ofset: 0,
            },
            At,
            At,
            Don,
        ];
        assert_eq!(eniyile(uzak.clone()), uzak);
    }

    // --- Kontrol akışı ----------------------------------------------------------

    #[test]
    fn olu_kod_budanir() {
        assert_eq!(
            eniyile(vec![
                Don,
                Yukle(1),
                Yukle(2),
                Etiket("L".into()),
                Yukle(3),
                Dur,
            ]),
            vec![Don, Etiket("L".into()), Yukle(3), Dur]
        );
        // ATLA da sonlandiricidir; olu kod budandiktan sonra "hemen altindaki
        // etikete atlama" kurali ATLA'yi da goturur.
        assert_eq!(
            eniyile(vec![Atla("L".into()), Kop(0), Etiket("L".into()), Don]),
            vec![Etiket("L".into()), Don]
        );
    }

    #[test]
    fn hemen_altindaki_etikete_atlama_silinir() {
        assert_eq!(
            eniyile(vec![Atla("L".into()), Etiket("L".into()), Kop(0), Dur]),
            vec![Etiket("L".into()), Kop(0), Dur]
        );
        // Baska bir etikete atlama korunur. (Hedefte sonlandirici olmamali,
        // aksi halde kuyruk atlamasi kurali devreye girer.)
        let baska = vec![
            Atla("L2".into()),
            Etiket("L1".into()),
            Kop(0),
            Etiket("L2".into()),
            Kop(1),
            Dur,
        ];
        assert_eq!(eniyile(baska.clone()), baska);
    }

    #[test]
    fn kuyruk_atlamasi_donuse_cevrilir() {
        assert_eq!(
            eniyile(vec![
                Atla("L".into()),
                Etiket("M".into()),
                Kop(0),
                Etiket("L".into()),
                Don,
            ]),
            // ATLA -> DON olur, ardindan olu kod budanir.
            vec![Don, Etiket("M".into()), Kop(0), Etiket("L".into()), Don]
        );
        // Hedefte donus yoksa degismez.
        let baska = vec![Atla("L".into()), Etiket("L".into()), Kop(0), Don];
        // Once "hemen altindaki etikete atlama" kurali calisir.
        assert_eq!(
            eniyile(baska),
            vec![Etiket("L".into()), Kop(0), Don]
        );
    }

    #[test]
    fn sabit_noktaya_kadar_tekrarlanir() {
        // Katlama sonrasi olusan yeni kalip da yakalanmali.
        assert_eq!(
            eniyile(vec![
                ToplaS { hedef: 0, sabit: 3 },
                ToplaS { hedef: 0, sabit: -1 },
                ToplaS { hedef: 0, sabit: -2 },
                Don,
            ]),
            vec![Don],
            "toplam sifira inince komut tamamen silinmeli"
        );
    }

    #[test]
    fn bos_liste_ve_degismeyen_kod() {
        assert_eq!(eniyile(vec![]), vec![]);
        let sabit = vec![Etiket("a".into()), Kop(1), Alu {
            mnemonik: "TOP",
            a: 1,
            b: 0,
            hedef: Hedef::Yazmac(1),
        }, At, Don];
        assert_eq!(eniyile(sabit.clone()), sabit);
    }
}
