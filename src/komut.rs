//! Komut biçimleri, opcode sabitleri, bit parselleme ve sökme (disassembly).
//!
//! Komutlar sabit 31-bit genişliktedir ve `[30:25]` alanı daima opcode'dur.
//!
//! ```text
//! R (pencereli ALU & yığın) : [30:25] op | [24:22] SRC_A  | [21:19] SRC_B  | [18] P | [17:15] DST | [14:0] rezerve
//! I (sabit yükleme)         : [30:25] op | [24:22] DST    | [21:0]  sabit (22-bit, işaretli)
//! M (bellek)                : [30:25] op | [24:22] BASE_Y | [21:19] DATA_Y | [18] P | [17:0] ofset (18-bit, işaretli)
//! B (dallanma)              : [30:25] op | [24:22] COND_Y | [21:0]  hedef (22-bit, kod bölgesi içi mutlak)
//! ```

use crate::{isaret_genislet_18, isaret_genislet_22, KELIME_MASKESI};

// --- Sistem / yığın (0x00..0x07) --------------------------------------------

/// `BOS` — hiçbir şey yapmaz (NOP).
pub const OP_BOS: u32 = 0x00;
/// `DUR` — yürütmeyi durdurur (HALT).
pub const OP_DUR: u32 = 0x01;
/// `AT` — TOS'u atar, gerekirse dökülme alanından geri doldurur (DROP).
pub const OP_AT: u32 = 0x02;
/// `KOP` — `SRC_A`'yı yığına iter (DUP; `SRC_A = 0` iken Y0'ı kopyalar).
pub const OP_KOP: u32 = 0x03;
/// `DEG` — `SRC_A` ile `SRC_B`'yi yer değiştirir (SWAP).
pub const OP_DEG: u32 = 0x04;
/// Sistem kontrol ailesi; alt işlem `SRC_A` alanındadır.
pub const OP_SISKON: u32 = 0x07;

/// [`OP_SISKON`] alt işlemi: kesmeleri etkinleştirir (`KES_AC`).
pub const ALT_KES_AC: u32 = 1;
/// [`OP_SISKON`] alt işlemi: kesmeleri kapatır (`KES_KAP`).
pub const ALT_KES_KAP: u32 = 2;

// --- ALU (0x08..0x14) --------------------------------------------------------

/// `TOP` — toplama.
pub const OP_TOP: u32 = 0x08;
/// `CIK` — çıkarma.
pub const OP_CIK: u32 = 0x09;
/// `CRP` — çarpma.
pub const OP_CRP: u32 = 0x0A;
/// `BOL` — işaretli bölme.
pub const OP_BOL: u32 = 0x0B;
/// `KAL` — işaretli kalan.
pub const OP_KAL: u32 = 0x0C;
/// `VE` — bit düzeyi VE.
pub const OP_VE: u32 = 0x0D;
/// `VEY` — bit düzeyi VEYA.
pub const OP_VEY: u32 = 0x0E;
/// `OZV` — bit düzeyi özel VEYA (XOR).
pub const OP_OZV: u32 = 0x0F;
/// `DEGIL` — `SRC_A`'nın bit düzeyi tümleyeni (tek işlenenli).
pub const OP_DEGIL: u32 = 0x10;
/// `SOL` — sola kaydırma.
pub const OP_SOL: u32 = 0x11;
/// `SAG` — mantıksal sağa kaydırma.
pub const OP_SAG: u32 = 0x12;
/// `ASAG` — aritmetik (işaret koruyan) sağa kaydırma.
pub const OP_ASAG: u32 = 0x13;
/// `KARS` — işaretli karşılaştırma: küçükse -1, eşitse 0, büyükse 1.
pub const OP_KARS: u32 = 0x14;

// --- Bellek (0x20..0x21) -----------------------------------------------------

/// `AL` — bellekten oku (LOAD).
pub const OP_AL: u32 = 0x20;
/// `YAZ` — belleğe yaz (STORE).
pub const OP_YAZ: u32 = 0x21;

// --- Dallanma (0x28..0x2E) ---------------------------------------------------

/// `ATLA` — koşulsuz atlama.
pub const OP_ATLA: u32 = 0x28;
/// `SIFSA` — `COND_Y == 0` ise atla.
pub const OP_SIFSA: u32 = 0x29;
/// `DEGSA` — `COND_Y != 0` ise atla.
pub const OP_DEGSA: u32 = 0x2A;
/// `POZSA` — `COND_Y > 0` ise atla.
pub const OP_POZSA: u32 = 0x2B;
/// `NEGSA` — `COND_Y < 0` ise atla.
pub const OP_NEGSA: u32 = 0x2C;
/// `CAGIR` — `SK+1`'i dönüş yığınına iter ve atlar (CALL).
pub const OP_CAGIR: u32 = 0x2D;
/// `DON` — dönüş yığınından adresi çeker (RET).
pub const OP_DON: u32 = 0x2E;

// --- Sabitler (0x30..0x31) ---------------------------------------------------

/// `YUKLE` — 22-bit işaretli sabiti yığına iter (PUSHI).
pub const OP_YUKLE: u32 = 0x30;
/// `TOPLA_S` — `DST`'ye 22-bit işaretli sabit ekler (ADDI).
pub const OP_TOPLA_S: u32 = 0x31;

// --- Kesme (0x32..0x33) ------------------------------------------------------

/// `SISTEM` — yazılımsal kesme; `SISTEM` vektörüne dallanır.
pub const OP_SISTEM: u32 = 0x32;
/// `KDON` — kesme yordamından dönüş (IRET).
pub const OP_KDON: u32 = 0x33;

/// Opcode alanının bit konumu.
pub const OPCODE_KAYDIRMA: u32 = 25;
/// Opcode alanının maskesi (6 bit).
pub const OPCODE_MASKESI: u32 = 0x3F;

/// Çözülmüş komut. Alanlar biçimden bağımsız olarak ham bit konumlarına göre
/// adlandırılmıştır; hangi alanın anlamlı olduğunu opcode belirler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Komut {
    /// 31-bit maskelenmiş ham komut kelimesi.
    pub ham: u32,
    /// `[30:25]` opcode.
    pub opkod: u32,
    /// `[24:22]` — R: SRC_A, I: DST, M: BASE_Y, B: COND_Y.
    pub alan_a: usize,
    /// `[21:19]` — R: SRC_B, M: DATA_Y.
    pub alan_b: usize,
    /// `[18]` — R ve M biçimlerinde push bayrağı.
    pub p: bool,
    /// `[17:15]` — R biçiminde DST.
    pub dst: usize,
    /// `[21:0]` — I biçiminde sabit, B biçiminde hedef (ham, işaretsiz).
    pub imm22: u32,
    /// `[17:0]` — M biçiminde ofset (ham, işaretsiz).
    pub off18: u32,
}

impl Komut {
    /// Ham kelimeyi alanlarına ayırır. Tüm biçimlerin alanları aynı anda
    /// çıkarılır; anlamlarını opcode belirler.
    #[inline]
    pub const fn coz(ham: u32) -> Self {
        let ham = ham & KELIME_MASKESI;
        Self {
            ham,
            opkod: (ham >> OPCODE_KAYDIRMA) & OPCODE_MASKESI,
            alan_a: ((ham >> 22) & 0x7) as usize,
            alan_b: ((ham >> 19) & 0x7) as usize,
            p: (ham >> 18) & 0x1 != 0,
            dst: ((ham >> 15) & 0x7) as usize,
            imm22: ham & 0x3F_FFFF,
            off18: ham & 0x3_FFFF,
        }
    }

    /// I/B biçimindeki 22-bit alanın işaret genişletilmiş değeri.
    #[inline]
    pub const fn sabit(&self) -> i32 {
        isaret_genislet_22(self.imm22)
    }

    /// M biçimindeki 18-bit ofsetin işaret genişletilmiş değeri.
    #[inline]
    pub const fn ofset(&self) -> i32 {
        isaret_genislet_18(self.off18)
    }
}

/// Opcode'un ASCII mnemoniği; tanımsız opcode'lar için `None`.
pub fn mnemonik(opkod: u32) -> Option<&'static str> {
    Some(match opkod {
        OP_BOS => "BOS",
        OP_DUR => "DUR",
        OP_AT => "AT",
        OP_KOP => "KOP",
        OP_DEG => "DEG",
        OP_TOP => "TOP",
        OP_CIK => "CIK",
        OP_CRP => "CRP",
        OP_BOL => "BOL",
        OP_KAL => "KAL",
        OP_VE => "VE",
        OP_VEY => "VEY",
        OP_OZV => "OZV",
        OP_DEGIL => "DEGIL",
        OP_SOL => "SOL",
        OP_SAG => "SAG",
        OP_ASAG => "ASAG",
        OP_KARS => "KARS",
        OP_AL => "AL",
        OP_YAZ => "YAZ",
        OP_ATLA => "ATLA",
        OP_SIFSA => "SIFSA",
        OP_DEGSA => "DEGSA",
        OP_POZSA => "POZSA",
        OP_NEGSA => "NEGSA",
        OP_CAGIR => "CAGIR",
        OP_DON => "DON",
        OP_YUKLE => "YUKLE",
        OP_TOPLA_S => "TOPLA_S",
        OP_SISTEM => "SISTEM",
        OP_KDON => "KDON",
        // OP_SISKON tek bir ada karsilik gelmez; bkz. mnemonik_alt.
        _ => return None,
    })
}

/// [`OP_SISKON`] ailesinin alt işlem kodları ve adları.
const SISKON_ADLARI: [(u32, &str); 2] = [(ALT_KES_AC, "KES_AC"), (ALT_KES_KAP, "KES_KAP")];

/// Alt işlem kodunu da hesaba katan mnemonik araması.
pub fn mnemonik_alt(opkod: u32, alt: u32) -> Option<&'static str> {
    if opkod == OP_SISKON {
        return SISKON_ADLARI
            .iter()
            .find(|(kod, _)| *kod == alt)
            .map(|(_, ad)| *ad);
    }
    mnemonik(opkod)
}

/// Bir mnemoniğin kodlama karşılığı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KomutKimligi {
    /// `[30:25]` alanına yazılacak opcode.
    pub opkod: u32,
    /// [`OP_SISKON`] ailesinde `SRC_A` alanına yazılacak alt işlem kodu.
    pub alt: Option<u32>,
}

/// Mnemonikten (büyük/küçük harf duyarsız) kodlama karşılığını bulur.
pub fn kimlik_ara(ad: &str) -> Option<KomutKimligi> {
    let buyuk = ad.to_uppercase();
    if let Some((alt, _)) = SISKON_ADLARI.iter().find(|(_, mnemonik)| *mnemonik == buyuk) {
        return Some(KomutKimligi {
            opkod: OP_SISKON,
            alt: Some(*alt),
        });
    }
    (0..=OPCODE_MASKESI)
        .find(|&opkod| mnemonik(opkod) == Some(buyuk.as_str()))
        .map(|opkod| KomutKimligi { opkod, alt: None })
}

/// Komutu okunabilir metne çevirir (sökme / disassembly).
pub fn sokum(ham: u32) -> String {
    let k = Komut::coz(ham);
    let ad = match mnemonik_alt(k.opkod, k.alan_a as u32) {
        Some(ad) => ad,
        None => return format!("<gecersiz 0x{:02X}>", k.opkod),
    };
    let r_hedefi = if k.p {
        "PUSH".to_string()
    } else {
        format!("Y{}", k.dst)
    };
    let m_hedefi = if k.p {
        "PUSH".to_string()
    } else {
        format!("Y{}", k.alan_b)
    };
    match k.opkod {
        OP_BOS | OP_DUR | OP_AT | OP_DON | OP_SISKON | OP_SISTEM | OP_KDON => ad.to_string(),
        OP_KOP => format!("{ad} Y{}", k.alan_a),
        OP_DEG => format!("{ad} Y{}, Y{}", k.alan_a, k.alan_b),
        OP_DEGIL => format!("{ad} Y{} -> {r_hedefi}", k.alan_a),
        OP_TOP | OP_CIK | OP_CRP | OP_BOL | OP_KAL | OP_VE | OP_VEY | OP_OZV | OP_SOL | OP_SAG
        | OP_ASAG | OP_KARS => format!("{ad} Y{}, Y{} -> {r_hedefi}", k.alan_a, k.alan_b),
        OP_AL => format!("{ad} [Y{} {:+}] -> {m_hedefi}", k.alan_a, k.ofset()),
        OP_YAZ => format!("{ad} Y{} -> [Y{} {:+}]", k.alan_b, k.alan_a, k.ofset()),
        OP_ATLA | OP_CAGIR => format!("{ad} 0x{:06X}", k.imm22),
        OP_SIFSA | OP_DEGSA | OP_POZSA | OP_NEGSA => {
            format!("{ad} Y{}, 0x{:06X}", k.alan_a, k.imm22)
        }
        OP_YUKLE => format!("{ad} {}", k.sabit()),
        OP_TOPLA_S => format!("{ad} Y{}, {:+}", k.alan_a, k.sabit()),
        _ => ad.to_string(),
    }
}

/// Sökülmüş tek bir komut satırı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SokumSatiri {
    /// Komutun bulunduğu tam adres.
    pub adres: u32,
    /// Ham komut kelimesi; adres okunamıyorsa `None`.
    pub kelime: Option<u32>,
    /// Okunabilir montaj metni.
    pub metin: String,
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::montaj;

    #[test]
    fn r_bicimi_alanlari() {
        let ham = montaj::r(OP_TOP, 5, 3, true, 6);
        let k = Komut::coz(ham);
        assert_eq!(k.opkod, OP_TOP);
        assert_eq!(k.alan_a, 5);
        assert_eq!(k.alan_b, 3);
        assert!(k.p);
        assert_eq!(k.dst, 6);
        assert_eq!(ham & 0x7FFF, 0, "[14:0] rezerve alani sifir olmali");
    }

    #[test]
    fn i_bicimi_negatif_sabit() {
        let k = Komut::coz(montaj::i(OP_TOPLA_S, 2, -11));
        assert_eq!(k.opkod, OP_TOPLA_S);
        assert_eq!(k.alan_a, 2);
        assert_eq!(k.sabit(), -11);
    }

    #[test]
    fn m_bicimi_negatif_ofset() {
        let k = Komut::coz(montaj::m(OP_AL, 1, 4, false, -3));
        assert_eq!(k.opkod, OP_AL);
        assert_eq!(k.alan_a, 1);
        assert_eq!(k.alan_b, 4);
        assert!(!k.p);
        assert_eq!(k.ofset(), -3);
    }

    #[test]
    fn b_bicimi_hedef() {
        let k = Komut::coz(montaj::b(OP_SIFSA, 7, 0x12_3456));
        assert_eq!(k.opkod, OP_SIFSA);
        assert_eq!(k.alan_a, 7);
        assert_eq!(k.imm22, 0x12_3456);
    }

    #[test]
    fn komut_31_bite_sigar() {
        // Tüm alanlar dolu iken bile bit 31 set olmamalıdır.
        let ham = montaj::i(OP_TOPLA_S, 7, -1);
        assert_eq!(ham & !KELIME_MASKESI, 0);
    }

    #[test]
    fn sokum_okunabilir() {
        assert_eq!(sokum(montaj::i(OP_YUKLE, 0, -7)), "YUKLE -7");
        assert_eq!(sokum(montaj::r(OP_TOP, 1, 0, false, 1)), "TOP Y1, Y0 -> Y1");
        assert_eq!(sokum(montaj::b(OP_ATLA, 0, 2)), "ATLA 0x000002");
        assert_eq!(sokum(0x3F << 25), "<gecersiz 0x3F>");
    }
}
