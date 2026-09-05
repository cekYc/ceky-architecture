//! Doğrulama programları (makine kodu üreten yardımcılar).

use crate::komut::*;
use crate::montaj;

/// Döngü gövdesinin kod bölgesi içindeki adresi.
pub const DONGU: u32 = 2;
/// Döngüden çıkış etiketinin adresi.
pub const CIKIS: u32 = 9;

/// 1'den 10'a kadar olan sayıları toplayan program.
///
/// Yığın düzeni: döngü boyunca `Y0` sayaç, `Y1` birikmiş toplamdır. Sayaç 11
/// olduğunda döngüden çıkılır; geçici karşılaştırma değeri ve sayaç atılınca
/// `Y0` yalnızca toplamı (55) taşır.
///
/// ```text
///  0  YUKLE 0          ; toplam = 0
///  1  YUKLE 1          ; sayac  = 1        (Y0 = sayac, Y1 = toplam)
///  2  TOP Y1, Y0 -> Y1 ; toplam += sayac   <-- DONGU
///  3  TOPLA_S Y0, +1   ; sayac++
///  4  KOP Y0           ; gecici = sayac    (push)
///  5  TOPLA_S Y0, -11  ; gecici = sayac - 11
///  6  SIFSA Y0, CIKIS  ; sayac == 11 ise cik
///  7  AT               ; geciciyi at
///  8  ATLA DONGU
///  9  AT               ; geciciyi at       <-- CIKIS
/// 10  AT               ; sayaci at         (Y0 = toplam)
/// 11  DUR
/// ```
pub fn toplam_1_10() -> [u32; 12] {
    [
        montaj::i(OP_YUKLE, 0, 0),
        montaj::i(OP_YUKLE, 0, 1),
        montaj::r(OP_TOP, 1, 0, false, 1),
        montaj::i(OP_TOPLA_S, 0, 1),
        // KOP daima yığına iter; R biçimindeki P alanı bu komut için rezervedir.
        montaj::r(OP_KOP, 0, 0, false, 0),
        montaj::i(OP_TOPLA_S, 0, -11),
        montaj::b(OP_SIFSA, 0, CIKIS),
        montaj::r(OP_AT, 0, 0, false, 0),
        montaj::b(OP_ATLA, 0, DONGU),
        montaj::r(OP_AT, 0, 0, false, 0),
        montaj::r(OP_AT, 0, 0, false, 0),
        montaj::r(OP_DUR, 0, 0, false, 0),
    ]
}

/// `adet` sabiti yığına itip hepsini toplayan program.
///
/// `adet > 8` iken 8 elemanlı pencere taşar ve fazlası RAM'deki dökülme
/// alanına aktarılır; toplama sırasında her `AT` bir elemanı geri çeker.
/// Sonuç `1 + 2 + ... + adet` olarak `Y0`'da kalır.
pub fn dokulmeli_toplam(adet: i32) -> Vec<u32> {
    assert!(adet >= 1, "en az bir eleman gerekir");
    let mut program = Vec::with_capacity(3 * adet as usize);
    for i in 1..=adet {
        program.push(montaj::i(OP_YUKLE, 0, i));
    }
    for _ in 0..adet - 1 {
        program.push(montaj::r(OP_TOP, 1, 0, false, 1));
        program.push(montaj::r(OP_AT, 0, 0, false, 0));
    }
    program.push(montaj::r(OP_DUR, 0, 0, false, 0));
    program
}
