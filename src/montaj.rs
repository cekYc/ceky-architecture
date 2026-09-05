//! Makine kodu üreten kodlayıcılar.
//!
//! Her fonksiyon bir komut biçimini karşılar ve 31-bit maskelenmiş tek bir
//! kelime döndürür. Alan taşmaları programlama hatasıdır: bir işlemci tuzağı
//! değil, `panic!` üretirler.

use crate::komut::{OPCODE_KAYDIRMA, OPCODE_MASKESI};
use crate::KELIME_MASKESI;

fn opkod_alani(opkod: u32) -> u32 {
    assert!(
        opkod <= OPCODE_MASKESI,
        "opcode 6 bite sigmali: 0x{opkod:X}"
    );
    opkod << OPCODE_KAYDIRMA
}

fn yazmac_alani(y: usize, ad: &str) -> u32 {
    assert!(y < 8, "{ad} alani Y0..Y7 araliginda olmali: {y}");
    y as u32
}

fn isaretli_alan(deger: i32, bit: u32, ad: &str) -> u32 {
    let alt = -(1i32 << (bit - 1));
    let ust = (1i32 << (bit - 1)) - 1;
    assert!(
        (alt..=ust).contains(&deger),
        "{ad} {bit}-bit isaretli araliga ({alt}..={ust}) sigmali: {deger}"
    );
    (deger as u32) & ((1u32 << bit) - 1)
}

/// R biçimi: pencereli ALU ve yığın komutları.
///
/// `p` doğru ise sonuç yığına itilir, aksi hâlde `dst` yazmacına yazılır.
pub fn r(opkod: u32, src_a: usize, src_b: usize, p: bool, dst: usize) -> u32 {
    let kelime = opkod_alani(opkod)
        | (yazmac_alani(src_a, "SRC_A") << 22)
        | (yazmac_alani(src_b, "SRC_B") << 19)
        | ((p as u32) << 18)
        | (yazmac_alani(dst, "DST") << 15);
    kelime & KELIME_MASKESI
}

/// I biçimi: 22-bit işaretli sabit yükleme.
pub fn i(opkod: u32, dst: usize, sabit: i32) -> u32 {
    let kelime = opkod_alani(opkod)
        | (yazmac_alani(dst, "DST") << 22)
        | isaretli_alan(sabit, 22, "sabit");
    kelime & KELIME_MASKESI
}

/// M biçimi: bellek erişimi. `ofset` 18-bit işaretlidir.
pub fn m(opkod: u32, base_y: usize, data_y: usize, p: bool, ofset: i32) -> u32 {
    let kelime = opkod_alani(opkod)
        | (yazmac_alani(base_y, "BASE_Y") << 22)
        | (yazmac_alani(data_y, "DATA_Y") << 19)
        | ((p as u32) << 18)
        | isaretli_alan(ofset, 18, "ofset");
    kelime & KELIME_MASKESI
}

/// B biçimi: dallanma. `hedef` kod bölgesi içindeki 22-bit mutlak ofsettir
/// (bit 30 yürütme sırasında otomatik eklenir).
pub fn b(opkod: u32, cond_y: usize, hedef: u32) -> u32 {
    assert!(
        hedef <= 0x3F_FFFF,
        "dallanma hedefi 22 bite sigmali: 0x{hedef:X}"
    );
    let kelime = opkod_alani(opkod) | (yazmac_alani(cond_y, "COND_Y") << 22) | hedef;
    kelime & KELIME_MASKESI
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::komut::*;

    #[test]
    fn alanlar_cakismaz() {
        // Her alan yalnızca kendi bit aralığını doldurmalı.
        assert_eq!(r(0x3F, 0, 0, false, 0), 0x3F << 25);
        assert_eq!(r(0, 7, 0, false, 0), 7 << 22);
        assert_eq!(r(0, 0, 7, false, 0), 7 << 19);
        assert_eq!(r(0, 0, 0, true, 0), 1 << 18);
        assert_eq!(r(0, 0, 0, false, 7), 7 << 15);
    }

    #[test]
    #[should_panic(expected = "SRC_A")]
    fn gecersiz_yazmac_panikler() {
        r(OP_TOP, 8, 0, false, 0);
    }

    #[test]
    #[should_panic(expected = "sabit")]
    fn tasan_sabit_panikler() {
        i(OP_YUKLE, 0, 1 << 21);
    }

    #[test]
    #[should_panic(expected = "ofset")]
    fn tasan_ofset_panikler() {
        m(OP_AL, 0, 0, false, 1 << 17);
    }

    #[test]
    #[should_panic(expected = "dallanma hedefi")]
    fn tasan_hedef_panikler() {
        b(OP_ATLA, 0, 0x40_0000);
    }
}
