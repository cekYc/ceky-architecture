//! Metin kaynağını ([`.ceky`](crate::derleyici) / `.asm`) çalıştırılabilir
//! ikiliye çeviren iki geçişli derleyici.
//!
//! ## Sözdizimi
//!
//! Her satır isteğe bağlı etiketler, ardından bir komut veya yönerge içerir.
//! `;` veya `#` sonrası satır sonuna kadar yorumdur. Mnemonikler, yazmaç adları
//! (`Y0`..`Y7`), `PUSH` ve yönergeler büyük/küçük harfe duyarsızdır; etiketler
//! duyarlıdır.
//!
//! ```text
//! dongu:  TOP Y1, Y0 -> Y1     ; sonucu Y1'e yaz
//!         TOP Y1, Y0 -> PUSH   ; sonucu yigina it
//!         DEGIL Y1 -> Y0
//!         KOP Y0
//!         DEG Y0, Y2
//!         AL  [Y1 +4] -> Y0    ; ofset istege baglidir: [Y1] de gecerlidir
//!         YAZ Y0 -> [Y1 -2]
//!         SIFSA Y0, dongu
//!         ATLA dongu
//!         YUKLE -7
//!         TOPLA_S Y0, +1
//!         DUR
//! ```
//!
//! Sayılar ondalık, `0x` onaltılık veya `0b` ikilik yazılabilir; okunurluk için
//! `_` ayırıcı kullanılabilir. Metin sabitleri çift tırnak içinde yazılır ve
//! `\n`, `\t`, `\r`, `\0`, `\\`, `\"`, `\xNN` kaçış dizilerini destekler.
//!
//! ## Yönergeler
//!
//! | Yönerge | Anlamı |
//! | --- | --- |
//! | `.kod` | Sonraki satırlar kod bölgesine (varsayılan) |
//! | `.veri` | Sonraki satırlar veri bölgesine |
//! | `.adres <n>` | Bulunulan bölümün konum sayacını `n` yapar |
//! | `.kelime <d>[, <d>...]` | Sabit kelimeler yerleştirir |
//! | `.ayir <n>` | `n` kelimelik yer atlar (dosyaya yazılmaz) |
//! | `.metin "..."` | Metni sözcük başına bir bayt olarak yazar, sonuna `0x00` ekler |
//! | `.vektor <no>, <hedef>` | Vektör tablosunun `no` hücresine yordam adresi yazar |
//! | `.giris <etiket>` | Giriş noktasını belirler (varsayılan: sıfırlama vektörü) |
//!
//! Sökme çıktısı ([`sokum`](crate::komut::sokum)) bu sözdiziminin bir alt
//! kümesidir; bir ikili sökülüp yeniden derlendiğinde aynı kelimeleri verir.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use crate::cpu::{VEKTOR_SIFIRLAMA, VEKTOR_TAVANI};
use crate::ikili::{kod_adresi, Ikili};
use crate::komut::*;
use crate::montaj;
use crate::{kelime, ADRES_OFSET_MASKESI, KELIME_MASKESI, KOD_BITI};

/// Derleme sırasında bulunan hata. `satir` 1 tabanlıdır; 0 dosya geneli demektir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerlemeHatasi {
    pub satir: usize,
    pub mesaj: String,
}

impl DerlemeHatasi {
    fn yeni(satir: usize, mesaj: impl Into<String>) -> Self {
        Self {
            satir,
            mesaj: mesaj.into(),
        }
    }
}

impl fmt::Display for DerlemeHatasi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.satir == 0 {
            write!(f, "derleme hatasi: {}", self.mesaj)
        } else {
            write!(f, "satir {}: {}", self.satir, self.mesaj)
        }
    }
}

impl std::error::Error for DerlemeHatasi {}

/// Kaynak metnini derleyip yüklenmeye hazır görüntü üretir.
pub fn derle(kaynak: &str) -> Result<Ikili, DerlemeHatasi> {
    let mut derleyici = Derleyici::yeni();
    let yerlesimler = derleyici.birinci_gecis(kaynak)?;
    derleyici.ikinci_gecis(&yerlesimler)?;
    derleyici.uret()
}

// --- Sözcükleme --------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum Belirtec {
    Ad(String),
    Sayi(i64),
    /// `->`
    Yon,
    /// `, : [ ] + -`
    Im(char),
    /// Çift tırnaklı metin sabitinin baytları.
    Metin(Vec<u8>),
}

fn goster(b: &Belirtec) -> String {
    match b {
        Belirtec::Ad(a) => a.clone(),
        Belirtec::Sayi(n) => n.to_string(),
        Belirtec::Yon => "->".to_string(),
        Belirtec::Im(c) => c.to_string(),
        Belirtec::Metin(baytlar) => format!("{} baytlik metin sabiti", baytlar.len()),
    }
}

fn belirtecle(satir: &str, no: usize) -> Result<Vec<Belirtec>, DerlemeHatasi> {
    let harfler: Vec<char> = satir.chars().collect();
    let mut cikti = Vec::new();
    let mut i = 0;
    while i < harfler.len() {
        let c = harfler[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == ';' || c == '#' {
            break;
        } else if c == '-' && harfler.get(i + 1) == Some(&'>') {
            cikti.push(Belirtec::Yon);
            i += 2;
        } else if c.is_ascii_digit() {
            let (deger, uzunluk) = sayi_oku(&harfler[i..], no)?;
            cikti.push(Belirtec::Sayi(deger));
            i += uzunluk;
        } else if c.is_alphabetic() || c == '_' || c == '.' {
            let mut j = i;
            while j < harfler.len()
                && (harfler[j].is_alphanumeric() || harfler[j] == '_' || harfler[j] == '.')
            {
                j += 1;
            }
            cikti.push(Belirtec::Ad(harfler[i..j].iter().collect()));
            i = j;
        } else if c == '"' {
            let (baytlar, uzunluk) = metin_sabiti_oku(&harfler[i..], no)?;
            cikti.push(Belirtec::Metin(baytlar));
            i += uzunluk;
        } else if matches!(c, ',' | ':' | '[' | ']' | '+' | '-') {
            cikti.push(Belirtec::Im(c));
            i += 1;
        } else {
            return Err(DerlemeHatasi::yeni(
                no,
                format!("beklenmeyen karakter: '{c}'"),
            ));
        }
    }
    Ok(cikti)
}

fn sayi_oku(harfler: &[char], no: usize) -> Result<(i64, usize), DerlemeHatasi> {
    let (taban, bas) = match harfler.get(1) {
        Some('x') | Some('X') if harfler[0] == '0' => (16, 2),
        Some('b') | Some('B') if harfler[0] == '0' => (2, 2),
        _ => (10, 0),
    };
    let mut metin = String::new();
    let mut j = bas;
    while j < harfler.len() && (harfler[j].is_ascii_alphanumeric() || harfler[j] == '_') {
        if harfler[j] != '_' {
            metin.push(harfler[j]);
        }
        j += 1;
    }
    if metin.is_empty() {
        let ham: String = harfler[..j.max(1)].iter().collect();
        return Err(DerlemeHatasi::yeni(no, format!("gecersiz sayi: '{ham}'")));
    }
    match i64::from_str_radix(&metin, taban) {
        Ok(deger) => Ok((deger, j)),
        Err(_) => {
            let ham: String = harfler[..j].iter().collect();
            Err(DerlemeHatasi::yeni(
                no,
                format!("gecersiz {taban} tabanli sayi: '{ham}'"),
            ))
        }
    }
}

/// Çift tırnaklı metin sabitini baytlara çevirir.
///
/// Sıradan karakterler UTF-8 olarak kodlanır; `\xNN` tek bir ham bayt üretir.
/// Bayt bayt kodlama, alt 8 biti konsola basan `KONSOL_YAZ` yazmacıyla
/// doğrudan uyumludur: ASCII metinde bir karakter bir sözcüktür.
fn metin_sabiti_oku(harfler: &[char], no: usize) -> Result<(Vec<u8>, usize), DerlemeHatasi> {
    let mut baytlar = Vec::new();
    let mut i = 1; // acilis tirnagi atlanir
    while i < harfler.len() {
        match harfler[i] {
            '"' => return Ok((baytlar, i + 1)),
            '\\' => {
                let Some(&kacis) = harfler.get(i + 1) else {
                    return Err(DerlemeHatasi::yeni(no, "kacis dizisi yarim kaldi"));
                };
                if kacis == 'x' {
                    let basamaklar = harfler
                        .get(i + 2)
                        .and_then(|c| c.to_digit(16))
                        .zip(harfler.get(i + 3).and_then(|c| c.to_digit(16)));
                    let Some((yuksek, dusuk)) = basamaklar else {
                        return Err(DerlemeHatasi::yeni(
                            no,
                            "x kacisi iki onaltilik basamak ister",
                        ));
                    };
                    baytlar.push((yuksek * 16 + dusuk) as u8);
                    i += 4;
                    continue;
                }
                let bayt = match kacis {
                    'n' => b'\n',
                    't' => b'\t',
                    'r' => b'\r',
                    '0' => 0,
                    '\\' => b'\\',
                    '"' => b'"',
                    baska => {
                        return Err(DerlemeHatasi::yeni(
                            no,
                            format!("bilinmeyen kacis dizisi: '{baska}'"),
                        ))
                    }
                };
                baytlar.push(bayt);
                i += 2;
            }
            baska => {
                let mut tampon = [0u8; 4];
                baytlar.extend_from_slice(baska.encode_utf8(&mut tampon).as_bytes());
                i += 1;
            }
        }
    }
    Err(DerlemeHatasi::yeni(no, "metin sabiti kapatilmamis"))
}

// --- Operand imleci ----------------------------------------------------------

struct Imlec<'a> {
    belirtecler: &'a [Belirtec],
    i: usize,
    satir: usize,
}

impl<'a> Imlec<'a> {
    fn yeni(belirtecler: &'a [Belirtec], satir: usize) -> Self {
        Self {
            belirtecler,
            i: 0,
            satir,
        }
    }

    fn hata(&self, mesaj: impl Into<String>) -> DerlemeHatasi {
        DerlemeHatasi::yeni(self.satir, mesaj)
    }

    fn bitti(&self) -> bool {
        self.i >= self.belirtecler.len()
    }

    fn bak(&self) -> Option<&'a Belirtec> {
        self.belirtecler.get(self.i)
    }

    fn al(&mut self) -> Result<&'a Belirtec, DerlemeHatasi> {
        match self.belirtecler.get(self.i) {
            Some(b) => {
                self.i += 1;
                Ok(b)
            }
            None => Err(DerlemeHatasi::yeni(self.satir, "operand eksik")),
        }
    }

    fn im(&mut self, beklenen: char) -> Result<(), DerlemeHatasi> {
        let b = self.al()?;
        match b {
            Belirtec::Im(c) if *c == beklenen => Ok(()),
            baska => Err(self.hata(format!(
                "'{beklenen}' bekleniyordu, '{}' bulundu",
                goster(baska)
            ))),
        }
    }

    fn yon(&mut self) -> Result<(), DerlemeHatasi> {
        let b = self.al()?;
        match b {
            Belirtec::Yon => Ok(()),
            baska => Err(self.hata(format!("'->' bekleniyordu, '{}' bulundu", goster(baska)))),
        }
    }

    fn yazmac(&mut self) -> Result<usize, DerlemeHatasi> {
        let b = self.al()?;
        let cozum = match b {
            Belirtec::Ad(ad) => yazmac_coz(ad),
            _ => None,
        };
        cozum.ok_or_else(|| {
            self.hata(format!(
                "Y0..Y7 bekleniyordu, '{}' bulundu",
                goster(self.belirtecler.get(self.i - 1).expect("az once alindi"))
            ))
        })
    }

    /// `-> Yn` veya `-> PUSH` hedefini çözer; `(dst, push_bayragi)` döner.
    fn hedef(&mut self) -> Result<(usize, bool), DerlemeHatasi> {
        let b = self.al()?;
        match b {
            Belirtec::Ad(ad) if ad.eq_ignore_ascii_case("PUSH") => Ok((0, true)),
            Belirtec::Ad(ad) => match yazmac_coz(ad) {
                Some(y) => Ok((y, false)),
                None => Err(self.hata(format!(
                    "hedef Y0..Y7 veya PUSH olmali, '{ad}' bulundu"
                ))),
            },
            baska => Err(self.hata(format!(
                "hedef Y0..Y7 veya PUSH olmali, '{}' bulundu",
                goster(baska)
            ))),
        }
    }

    /// İsteğe bağlı işaretli sayı veya etiket.
    fn deger(&mut self, etiketler: &HashMap<String, u32>) -> Result<i64, DerlemeHatasi> {
        let isaret = match self.bak() {
            Some(Belirtec::Im('+')) => {
                self.i += 1;
                1
            }
            Some(Belirtec::Im('-')) => {
                self.i += 1;
                -1
            }
            _ => 1,
        };
        let b = self.al()?;
        match b {
            Belirtec::Sayi(n) => Ok(isaret * n),
            Belirtec::Ad(ad) => match etiketler.get(ad) {
                Some(&adres) => Ok(isaret * adres as i64),
                None => Err(self.hata(format!("tanimsiz etiket: '{ad}'"))),
            },
            baska => Err(self.hata(format!(
                "sayi veya etiket bekleniyordu, '{}' bulundu",
                goster(baska)
            ))),
        }
    }

    /// `[Yn]`, `[Yn +ofset]` veya `[Yn -ofset]`.
    fn bellek_operandi(
        &mut self,
        etiketler: &HashMap<String, u32>,
    ) -> Result<(usize, i64), DerlemeHatasi> {
        self.im('[')?;
        let taban = self.yazmac()?;
        let ofset = if self.bak() == Some(&Belirtec::Im(']')) {
            0
        } else {
            self.deger(etiketler)?
        };
        self.im(']')?;
        Ok((taban, ofset))
    }

    fn son(&self) -> Result<(), DerlemeHatasi> {
        match self.bak() {
            None => Ok(()),
            Some(b) => Err(self.hata(format!("fazladan operand: '{}'", goster(b)))),
        }
    }
}

fn yazmac_coz(ad: &str) -> Option<usize> {
    let harfler: Vec<char> = ad.chars().collect();
    match harfler.as_slice() {
        [y, n] if (*y == 'Y' || *y == 'y') && ('0'..='7').contains(n) => {
            Some(*n as usize - '0' as usize)
        }
        _ => None,
    }
}

// --- Derleyici ---------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bolum {
    Kod = 0,
    Veri = 1,
}

/// Birinci geçişte yeri belirlenen, ikinci geçişte kodlanacak satır.
struct Yerlesim {
    satir: usize,
    bolum: Bolum,
    ofset: u32,
    belirtecler: Vec<Belirtec>,
}

struct Derleyici {
    etiketler: HashMap<String, u32>,
    kod: BTreeMap<u32, u32>,
    veri: BTreeMap<u32, u32>,
    giris: Option<u32>,
    /// `.vektor 0` ile yazılan sıfırlama adresi.
    sifirlama: Option<u32>,
}

impl Derleyici {
    fn yeni() -> Self {
        Self {
            etiketler: HashMap::new(),
            kod: BTreeMap::new(),
            veri: BTreeMap::new(),
            giris: None,
            sifirlama: None,
        }
    }

    /// Birinci geçiş: etiket adreslerini toplar, her satırın yerini belirler.
    fn birinci_gecis(&mut self, kaynak: &str) -> Result<Vec<Yerlesim>, DerlemeHatasi> {
        let mut yerlesimler = Vec::new();
        let mut bolum = Bolum::Kod;
        let mut sayaclar = [0u32; 2];

        for (indeks, ham) in kaynak.lines().enumerate() {
            let satir = indeks + 1;
            let mut belirtecler = belirtecle(ham, satir)?;

            while belirtecler.len() >= 2 && belirtecler[1] == Belirtec::Im(':') {
                let Belirtec::Ad(ad) = belirtecler[0].clone() else {
                    break;
                };
                self.etiket_tanimla(&ad, bolum, sayaclar[bolum as usize], satir)?;
                belirtecler.drain(0..2);
            }
            if belirtecler.is_empty() {
                continue;
            }

            let ilk = match &belirtecler[0] {
                Belirtec::Ad(ad) => ad.clone(),
                baska => {
                    return Err(DerlemeHatasi::yeni(
                        satir,
                        format!(
                            "satir basinda komut, yonerge veya etiket bekleniyordu, '{}' bulundu",
                            goster(baska)
                        ),
                    ))
                }
            };

            if let Some(yonerge) = ilk.strip_prefix('.') {
                let kalan = &belirtecler[1..];
                match yonerge.to_lowercase().as_str() {
                    "kod" => {
                        bos_olmali(kalan, satir, ".kod")?;
                        bolum = Bolum::Kod;
                    }
                    "veri" => {
                        bos_olmali(kalan, satir, ".veri")?;
                        bolum = Bolum::Veri;
                    }
                    "adres" => {
                        let n = tek_sayi(kalan, satir, ".adres")?;
                        sayaclar[bolum as usize] = konum_dogrula(n, satir)?;
                    }
                    "ayir" => {
                        let n = tek_sayi(kalan, satir, ".ayir")?;
                        if n < 0 {
                            return Err(DerlemeHatasi::yeni(satir, ".ayir negatif olamaz"));
                        }
                        let yeni = sayaclar[bolum as usize] as i64 + n;
                        sayaclar[bolum as usize] = konum_dogrula(yeni, satir)?;
                    }
                    "kelime" => {
                        let adet = operand_adedi(kalan, satir)?;
                        let ofset = sayaclar[bolum as usize];
                        yerlesimler.push(Yerlesim {
                            satir,
                            bolum,
                            ofset,
                            belirtecler,
                        });
                        sayaclar[bolum as usize] = konum_dogrula(ofset as i64 + adet as i64, satir)?;
                    }
                    "metin" => {
                        let uzunluk = metin_uzunlugu(kalan, satir)?;
                        let ofset = sayaclar[bolum as usize];
                        yerlesimler.push(Yerlesim {
                            satir,
                            bolum,
                            ofset,
                            belirtecler,
                        });
                        sayaclar[bolum as usize] =
                            konum_dogrula(ofset as i64 + uzunluk as i64, satir)?;
                    }
                    "vektor" => {
                        if kalan.is_empty() {
                            return Err(DerlemeHatasi::yeni(
                                satir,
                                ".vektor bir numara ve bir hedef ister",
                            ));
                        }
                        // Hedef adres vektor numarasindan gelir; bulunulan
                        // bolumun konum sayaci degismez. `ofset` kullanilmaz.
                        yerlesimler.push(Yerlesim {
                            satir,
                            bolum,
                            ofset: 0,
                            belirtecler,
                        });
                    }
                    "giris" => {
                        if kalan.is_empty() {
                            return Err(DerlemeHatasi::yeni(satir, ".giris bir adres ister"));
                        }
                        yerlesimler.push(Yerlesim {
                            satir,
                            bolum,
                            ofset: sayaclar[bolum as usize],
                            belirtecler,
                        });
                    }
                    _ => {
                        return Err(DerlemeHatasi::yeni(
                            satir,
                            format!("bilinmeyen yonerge: '{ilk}'"),
                        ))
                    }
                }
                continue;
            }

            if kimlik_ara(&ilk).is_none() {
                return Err(DerlemeHatasi::yeni(
                    satir,
                    format!("bilinmeyen komut: '{ilk}'"),
                ));
            }
            if bolum == Bolum::Veri {
                return Err(DerlemeHatasi::yeni(
                    satir,
                    "komutlar yalnizca .kod bolumunde yer alabilir",
                ));
            }
            let ofset = sayaclar[Bolum::Kod as usize];
            yerlesimler.push(Yerlesim {
                satir,
                bolum,
                ofset,
                belirtecler,
            });
            sayaclar[Bolum::Kod as usize] = konum_dogrula(ofset as i64 + 1, satir)?;
        }
        Ok(yerlesimler)
    }

    /// İkinci geçiş: etiketler bilindiği için kelimeler üretilir.
    fn ikinci_gecis(&mut self, yerlesimler: &[Yerlesim]) -> Result<(), DerlemeHatasi> {
        for y in yerlesimler {
            let Belirtec::Ad(ilk) = &y.belirtecler[0] else {
                unreachable!("birinci gecis satir basini dogruladi");
            };
            let mut imlec = Imlec::yeni(&y.belirtecler[1..], y.satir);

            if let Some(yonerge) = ilk.strip_prefix('.') {
                match yonerge.to_lowercase().as_str() {
                    "kelime" => {
                        let mut ofset = y.ofset;
                        loop {
                            let deger = imlec.deger(&self.etiketler)?;
                            let k = veri_kelimesi(deger, y.satir)?;
                            self.yerlestir(y.bolum, ofset, k, y.satir)?;
                            ofset += 1;
                            if imlec.bitti() {
                                break;
                            }
                            imlec.im(',')?;
                        }
                    }
                    "metin" => {
                        let [Belirtec::Metin(baytlar)] = &y.belirtecler[1..] else {
                            unreachable!("birinci gecis metin sabitini dogruladi");
                        };
                        // Sonlandirici 0x00 metnin ardina eklenir.
                        let sonlu = baytlar.iter().chain(std::iter::once(&0u8));
                        for (ofset, &bayt) in (y.ofset..).zip(sonlu) {
                            self.yerlestir(y.bolum, ofset, bayt as u32, y.satir)?;
                        }
                    }
                    "vektor" => {
                        let no = imlec.deger(&self.etiketler)?;
                        if !(0..=VEKTOR_TAVANI as i64).contains(&no) {
                            return Err(DerlemeHatasi::yeni(
                                y.satir,
                                format!(
                                    "vektor numarasi 0..{} araliginda olmali: {no}",
                                    VEKTOR_TAVANI
                                ),
                            ));
                        }
                        imlec.im(',')?;
                        let hedef = imlec.deger(&self.etiketler)?;
                        imlec.son()?;
                        let adres = kod_adresi(kod_ofseti(hedef, y.satir, "vektor hedefi")?);
                        self.yerlestir(Bolum::Veri, no as u32, adres, y.satir)?;
                        if no as u32 == VEKTOR_SIFIRLAMA {
                            self.sifirlama = Some(adres);
                        }
                    }
                    "giris" => {
                        let deger = imlec.deger(&self.etiketler)?;
                        imlec.son()?;
                        let ofset = kod_ofseti(deger, y.satir, "giris adresi")?;
                        self.giris = Some(kod_adresi(ofset));
                    }
                    _ => unreachable!("birinci gecis yonergeyi dogruladi"),
                }
                continue;
            }

            let kimlik = kimlik_ara(ilk).expect("birinci gecis komutu dogruladi");
            let kelime = komut_uret(kimlik, &mut imlec, &self.etiketler)?;
            imlec.son()?;
            self.yerlestir(y.bolum, y.ofset, kelime, y.satir)?;
        }
        Ok(())
    }

    fn etiket_tanimla(
        &mut self,
        ad: &str,
        bolum: Bolum,
        ofset: u32,
        satir: usize,
    ) -> Result<(), DerlemeHatasi> {
        if ad.starts_with('.') {
            return Err(DerlemeHatasi::yeni(
                satir,
                format!("etiket adi nokta ile baslayamaz: '{ad}'"),
            ));
        }
        if yazmac_coz(ad).is_some() || ad.eq_ignore_ascii_case("PUSH") || kimlik_ara(ad).is_some() {
            return Err(DerlemeHatasi::yeni(
                satir,
                format!("'{ad}' ayrilmis bir ad; etiket olarak kullanilamaz"),
            ));
        }
        let adres = match bolum {
            Bolum::Kod => kod_adresi(ofset),
            Bolum::Veri => ofset,
        };
        if self.etiketler.insert(ad.to_string(), adres).is_some() {
            return Err(DerlemeHatasi::yeni(
                satir,
                format!("etiket ikinci kez tanimlandi: '{ad}'"),
            ));
        }
        Ok(())
    }

    fn yerlestir(
        &mut self,
        bolum: Bolum,
        ofset: u32,
        deger: u32,
        satir: usize,
    ) -> Result<(), DerlemeHatasi> {
        let harita = match bolum {
            Bolum::Kod => &mut self.kod,
            Bolum::Veri => &mut self.veri,
        };
        if harita.insert(ofset, deger).is_some() {
            return Err(DerlemeHatasi::yeni(
                satir,
                format!("0x{ofset:X} konumuna ikinci kez yaziliyor (.adres cakismasi)"),
            ));
        }
        Ok(())
    }

    fn uret(self) -> Result<Ikili, DerlemeHatasi> {
        let (kod_ofset, kod) = goruntu(&self.kod);
        let (veri_ofset, veri) = goruntu(&self.veri);
        if kod.is_empty() {
            return Err(DerlemeHatasi::yeni(
                0,
                "kod bolumu bos: calistirilacak komut yok",
            ));
        }
        let kod_tabani = kod_adresi(kod_ofset);
        // Oncelik: acik `.giris`, sonra `.vektor 0`, sonra kodun basi.
        Ok(Ikili {
            giris: self.giris.or(self.sifirlama).unwrap_or(kod_tabani),
            kod_tabani,
            kod,
            veri_tabani: veri_ofset,
            veri,
        })
    }
}

/// Seyrek haritayı, ilk adresten son adrese uzanan bitişik görüntüye çevirir.
fn goruntu(harita: &BTreeMap<u32, u32>) -> (u32, Vec<u32>) {
    let (Some((&ilk, _)), Some((&son, _))) = (harita.iter().next(), harita.iter().next_back())
    else {
        return (0, Vec::new());
    };
    let mut cikti = vec![0u32; (son - ilk + 1) as usize];
    for (&adres, &deger) in harita {
        cikti[(adres - ilk) as usize] = deger;
    }
    (ilk, cikti)
}

fn komut_uret(
    kimlik: KomutKimligi,
    imlec: &mut Imlec,
    etiketler: &HashMap<String, u32>,
) -> Result<u32, DerlemeHatasi> {
    let satir = imlec.satir;
    let opkod = kimlik.opkod;
    match opkod {
        OP_BOS | OP_DUR | OP_AT | OP_DON | OP_SISTEM | OP_KDON => {
            Ok(montaj::r(opkod, 0, 0, false, 0))
        }
        // Alt islem kodu SRC_A alanina yazilir.
        OP_SISKON => Ok(montaj::r(
            OP_SISKON,
            kimlik.alt.expect("SISKON ailesi alt islem tasir") as usize,
            0,
            false,
            0,
        )),
        OP_KOP => {
            let a = imlec.yazmac()?;
            Ok(montaj::r(opkod, a, 0, false, 0))
        }
        OP_DEG => {
            let a = imlec.yazmac()?;
            imlec.im(',')?;
            let b = imlec.yazmac()?;
            Ok(montaj::r(opkod, a, b, false, 0))
        }
        OP_DEGIL => {
            let a = imlec.yazmac()?;
            imlec.yon()?;
            let (d, p) = imlec.hedef()?;
            Ok(montaj::r(opkod, a, 0, p, d))
        }
        OP_TOP..=OP_KARS => {
            let a = imlec.yazmac()?;
            imlec.im(',')?;
            let b = imlec.yazmac()?;
            imlec.yon()?;
            let (d, p) = imlec.hedef()?;
            Ok(montaj::r(opkod, a, b, p, d))
        }
        OP_AL => {
            let (taban, ofset) = imlec.bellek_operandi(etiketler)?;
            imlec.yon()?;
            let (d, p) = imlec.hedef()?;
            let o = isaretli_alan(ofset, 18, "ofset", satir)?;
            Ok(montaj::m(opkod, taban, if p { 0 } else { d }, p, o))
        }
        OP_YAZ => {
            let veri = imlec.yazmac()?;
            imlec.yon()?;
            let (taban, ofset) = imlec.bellek_operandi(etiketler)?;
            let o = isaretli_alan(ofset, 18, "ofset", satir)?;
            Ok(montaj::m(opkod, taban, veri, false, o))
        }
        OP_ATLA | OP_CAGIR => {
            let deger = imlec.deger(etiketler)?;
            let hedef = kod_ofseti(deger, satir, "dallanma hedefi")?;
            Ok(montaj::b(opkod, 0, hedef))
        }
        OP_SIFSA | OP_DEGSA | OP_POZSA | OP_NEGSA => {
            let kosul = imlec.yazmac()?;
            imlec.im(',')?;
            let deger = imlec.deger(etiketler)?;
            let hedef = kod_ofseti(deger, satir, "dallanma hedefi")?;
            Ok(montaj::b(opkod, kosul, hedef))
        }
        OP_YUKLE => {
            let deger = imlec.deger(etiketler)?;
            Ok(montaj::i(opkod, 0, isaretli_alan(deger, 22, "sabit", satir)?))
        }
        OP_TOPLA_S => {
            let hedef = imlec.yazmac()?;
            imlec.im(',')?;
            let deger = imlec.deger(etiketler)?;
            Ok(montaj::i(
                opkod,
                hedef,
                isaretli_alan(deger, 22, "sabit", satir)?,
            ))
        }
        _ => Err(DerlemeHatasi::yeni(
            satir,
            format!("bu opcode icin sozdizimi tanimli degil: 0x{opkod:02X}"),
        )),
    }
}

/// Tam adres veya çıplak ofset kabul eder, kod bölgesi ofseti döndürür.
fn kod_ofseti(deger: i64, satir: usize, ad: &str) -> Result<u32, DerlemeHatasi> {
    if !(0..=KELIME_MASKESI as i64).contains(&deger) {
        return Err(DerlemeHatasi::yeni(
            satir,
            format!("{ad} gecerli bir adres degil: {deger}"),
        ));
    }
    let adres = deger as u32;
    let ofset = if adres & KOD_BITI != 0 {
        adres & ADRES_OFSET_MASKESI
    } else {
        adres
    };
    if ofset > 0x3F_FFFF {
        return Err(DerlemeHatasi::yeni(
            satir,
            format!("{ad} 22 bitlik alana sigmiyor: 0x{ofset:X}"),
        ));
    }
    Ok(ofset)
}

fn isaretli_alan(deger: i64, bit: u32, ad: &str, satir: usize) -> Result<i32, DerlemeHatasi> {
    let alt = -(1i64 << (bit - 1));
    let ust = (1i64 << (bit - 1)) - 1;
    if (alt..=ust).contains(&deger) {
        Ok(deger as i32)
    } else {
        Err(DerlemeHatasi::yeni(
            satir,
            format!("{ad} {bit}-bit isaretli araliga ({alt}..={ust}) sigmali: {deger}"),
        ))
    }
}

fn veri_kelimesi(deger: i64, satir: usize) -> Result<u32, DerlemeHatasi> {
    let alt = -(1i64 << 30);
    let ust = KELIME_MASKESI as i64;
    if (alt..=ust).contains(&deger) {
        Ok(kelime(deger))
    } else {
        Err(DerlemeHatasi::yeni(
            satir,
            format!("kelime degeri 31 bite sigmali ({alt}..={ust}): {deger}"),
        ))
    }
}

fn konum_dogrula(deger: i64, satir: usize) -> Result<u32, DerlemeHatasi> {
    if (0..=ADRES_OFSET_MASKESI as i64).contains(&deger) {
        Ok(deger as u32)
    } else {
        Err(DerlemeHatasi::yeni(
            satir,
            format!("konum sayaci bolge disina tasti: {deger}"),
        ))
    }
}

fn bos_olmali(kalan: &[Belirtec], satir: usize, yonerge: &str) -> Result<(), DerlemeHatasi> {
    if kalan.is_empty() {
        Ok(())
    } else {
        Err(DerlemeHatasi::yeni(
            satir,
            format!("{yonerge} operand almaz"),
        ))
    }
}

fn tek_sayi(kalan: &[Belirtec], satir: usize, yonerge: &str) -> Result<i64, DerlemeHatasi> {
    match kalan {
        [Belirtec::Sayi(n)] => Ok(*n),
        [Belirtec::Im('+'), Belirtec::Sayi(n)] => Ok(*n),
        [Belirtec::Im('-'), Belirtec::Sayi(n)] => Ok(-*n),
        _ => Err(DerlemeHatasi::yeni(
            satir,
            format!("{yonerge} tek bir sayi ister"),
        )),
    }
}

/// `.metin`'in kaplayacağı sözcük sayısı: baytlar artı sonlandırıcı.
fn metin_uzunlugu(kalan: &[Belirtec], satir: usize) -> Result<usize, DerlemeHatasi> {
    match kalan {
        [Belirtec::Metin(baytlar)] => Ok(baytlar.len() + 1),
        _ => Err(DerlemeHatasi::yeni(
            satir,
            ".metin tek bir metin sabiti ister",
        )),
    }
}

fn operand_adedi(kalan: &[Belirtec], satir: usize) -> Result<usize, DerlemeHatasi> {
    if kalan.is_empty() {
        return Err(DerlemeHatasi::yeni(satir, ".kelime en az bir deger ister"));
    }
    Ok(1 + kalan
        .iter()
        .filter(|b| **b == Belirtec::Im(','))
        .count())
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::{CalismaDurumu, Cpu, TamponIo};

    fn kod(kaynak: &str) -> Vec<u32> {
        derle(kaynak).expect("kaynak derlenmeli").kod
    }

    fn hata(kaynak: &str) -> DerlemeHatasi {
        derle(kaynak).expect_err("derleme basarisiz olmali")
    }

    fn kos(kaynak: &str) -> Cpu {
        let ikili = derle(kaynak).expect("kaynak derlenmeli");
        let mut cpu = Cpu::yeni();
        cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
        let durum = cpu.calistir(100_000).expect("program tuzaksiz bitmeli");
        assert!(
            matches!(durum, CalismaDurumu::Durdu(_)),
            "program DUR ile bitmeli, bulunan: {durum:?}"
        );
        cpu
    }

    // --- Sözcükleme ve biçimler ---------------------------------------------

    #[test]
    fn her_bicim_kodlanir() {
        let kaynak = "
            BOS
            DUR
            AT
            DON
            KOP Y3
            DEG Y1, Y5
            DEGIL Y2 -> Y4
            TOP Y1, Y0 -> Y1
            CIK Y1, Y0 -> PUSH
            AL [Y2 +6] -> Y1
            AL [Y2] -> PUSH
            YAZ Y1 -> [Y2 -6]
            ATLA 0x10
            SIFSA Y4, 0x10
            CAGIR 0x10
            YUKLE -7
            TOPLA_S Y6, +9
        ";
        assert_eq!(
            kod(kaynak),
            vec![
                montaj::r(OP_BOS, 0, 0, false, 0),
                montaj::r(OP_DUR, 0, 0, false, 0),
                montaj::r(OP_AT, 0, 0, false, 0),
                montaj::r(OP_DON, 0, 0, false, 0),
                montaj::r(OP_KOP, 3, 0, false, 0),
                montaj::r(OP_DEG, 1, 5, false, 0),
                montaj::r(OP_DEGIL, 2, 0, false, 4),
                montaj::r(OP_TOP, 1, 0, false, 1),
                montaj::r(OP_CIK, 1, 0, true, 0),
                montaj::m(OP_AL, 2, 1, false, 6),
                montaj::m(OP_AL, 2, 0, true, 0),
                montaj::m(OP_YAZ, 2, 1, false, -6),
                montaj::b(OP_ATLA, 0, 0x10),
                montaj::b(OP_SIFSA, 4, 0x10),
                montaj::b(OP_CAGIR, 0, 0x10),
                montaj::i(OP_YUKLE, 0, -7),
                montaj::i(OP_TOPLA_S, 6, 9),
            ]
        );
    }

    #[test]
    fn buyuk_kucuk_harf_ve_yorumlar() {
        let a = kod("; yorum\n  yukle 5 # kuyruk yorumu\n  dur\n");
        let b = kod("YUKLE 5\nDUR\n");
        assert_eq!(a, b);
    }

    #[test]
    fn sayi_tabanlari() {
        let k = kod("YUKLE 0x1F\nYUKLE 0b101\nYUKLE 1_000\nDUR");
        assert_eq!(k[0], montaj::i(OP_YUKLE, 0, 31));
        assert_eq!(k[1], montaj::i(OP_YUKLE, 0, 5));
        assert_eq!(k[2], montaj::i(OP_YUKLE, 0, 1000));
    }

    // --- Etiketler -----------------------------------------------------------

    #[test]
    fn ileri_ve_geri_etiketler() {
        let k = kod("
            basla:  ATLA ileri
                    BOS
            ileri:  ATLA basla
                    DUR
        ");
        assert_eq!(k[0], montaj::b(OP_ATLA, 0, 2));
        assert_eq!(k[2], montaj::b(OP_ATLA, 0, 0));
    }

    #[test]
    fn giris_yonergesi_etiketi_cozer() {
        let ikili = derle(".giris asil\n BOS\nasil: DUR\n").unwrap();
        assert_eq!(ikili.giris, KOD_BITI + 1);
        assert_eq!(ikili.kod_tabani, KOD_BITI);
    }

    #[test]
    fn giris_varsayilani_kodun_basidir() {
        let ikili = derle("DUR").unwrap();
        assert_eq!(ikili.giris, ikili.kod_tabani);
    }

    #[test]
    fn ayni_satirda_birden_cok_etiket() {
        // İki etiket de aynı komutu göstermeli.
        let k = kod("bir: iki: DUR\n ATLA bir\n ATLA iki");
        assert_eq!(k[1], montaj::b(OP_ATLA, 0, 0));
        assert_eq!(k[1], k[2]);
    }

    // --- Veri bölümü ---------------------------------------------------------

    #[test]
    fn veri_bolumu_ve_kelime() {
        let ikili = derle("
            .veri
            .adres 0x40
            sayilar: .kelime 1, -2, 0x7FFFFFFF
            .kod
            YUKLE sayilar
            DUR
        ")
        .unwrap();
        assert_eq!(ikili.veri_tabani, 0x40);
        assert_eq!(ikili.veri, vec![1, kelime(-2), KELIME_MASKESI]);
        assert_eq!(ikili.kod[0], montaj::i(OP_YUKLE, 0, 0x40));
    }

    #[test]
    fn ayir_dosyaya_yazilmaz() {
        let ikili = derle("
            .veri
            bas: .kelime 7
            .ayir 100
            son: .kelime 9
            .kod
            DUR
        ")
        .unwrap();
        assert_eq!(ikili.veri.len(), 102, "bosluk goruntu icinde sifirla dolar");
        assert_eq!(ikili.veri[0], 7);
        assert_eq!(ikili.veri[101], 9);
    }

    #[test]
    fn veri_bolumunde_komut_reddedilir() {
        assert!(hata(".veri\nDUR").mesaj.contains(".kod bolumunde"));
    }

    // --- Hatalar -------------------------------------------------------------

    #[test]
    fn hata_satir_numarasi_tasir() {
        let h = hata("DUR\nBOS\nTOPX Y0\n");
        assert_eq!(h.satir, 3);
        assert!(h.mesaj.contains("bilinmeyen komut"));
        assert_eq!(h.to_string(), "satir 3: bilinmeyen komut: 'TOPX'");
    }

    #[test]
    fn tanimsiz_etiket_yakalanir() {
        assert!(hata("ATLA yok\nDUR").mesaj.contains("tanimsiz etiket"));
    }

    #[test]
    fn tekrar_eden_etiket_yakalanir() {
        assert!(hata("a: BOS\na: DUR").mesaj.contains("ikinci kez"));
    }

    #[test]
    fn ayrilmis_ad_etiket_olamaz() {
        assert!(hata("Y0: DUR").mesaj.contains("ayrilmis"));
        assert!(hata("TOP: DUR").mesaj.contains("ayrilmis"));
    }

    #[test]
    fn eksik_ve_fazla_operand() {
        assert!(hata("TOP Y1, Y0\nDUR").mesaj.contains("operand eksik"));
        assert!(hata("DUR Y0").mesaj.contains("fazladan operand"));
        assert!(hata("TOP Y1 Y0 -> Y1\nDUR").mesaj.contains("','"));
    }

    #[test]
    fn aralik_disi_sabit() {
        assert!(hata("YUKLE 2097152\nDUR").mesaj.contains("22-bit"));
        assert!(hata("AL [Y0 +131072] -> Y0\nDUR").mesaj.contains("18-bit"));
    }

    #[test]
    fn gecersiz_yazmac() {
        assert!(hata("KOP Y8\nDUR").mesaj.contains("Y0..Y7"));
        assert!(hata("TOP Y1, Y0 -> Z0\nDUR").mesaj.contains("PUSH"));
    }

    #[test]
    fn bos_kaynak_reddedilir() {
        let h = hata("; yalnizca yorum\n");
        assert_eq!(h.satir, 0);
        assert!(h.mesaj.contains("kod bolumu bos"));
    }

    #[test]
    fn adres_cakismasi_yakalanir() {
        assert!(hata(".adres 0\nDUR\n.adres 0\nBOS")
            .mesaj
            .contains("ikinci kez"));
    }

    // --- .metin ---------------------------------------------------------------

    #[test]
    fn metin_bayt_basina_bir_sozcuk_yazar() {
        let ikili = derle(
            r#"
            .veri
            .adres 0x40
            mesaj:  .metin "Hi\n"
            .kod
            YUKLE mesaj
            DUR
        "#,
        )
        .unwrap();
        assert_eq!(ikili.veri_tabani, 0x40);
        assert_eq!(
            ikili.veri,
            vec![b'H' as u32, b'i' as u32, b'\n' as u32, 0],
            "sona 0x00 sonlandirici eklenmeli"
        );
        assert_eq!(
            ikili.kod[0],
            montaj::i(OP_YUKLE, 0, 0x40),
            "etiket ilk karakterin adresini vermeli"
        );
    }

    #[test]
    fn metin_kacis_dizileri() {
        let ikili = derle(
            r#"
            .veri
            .metin "a\t\\\"\x7F\0b"
            .kod
            DUR
        "#,
        )
        .unwrap();
        assert_eq!(
            ikili.veri,
            vec![b'a' as u32, 0x09, 0x5C, 0x22, 0x7F, 0x00, b'b' as u32, 0x00]
        );
    }

    #[test]
    fn metin_utf8_bayt_olarak_kodlanir() {
        // ASCII disi karakterler UTF-8 baytlarina acilir; boylece her sozcugun
        // alt 8 biti dogrudan konsola basilabilir.
        let ikili = derle(".veri\n.metin \"\u{e7}\"\n.kod\nDUR").unwrap();
        assert_eq!(ikili.veri, vec![0xC3, 0xA7, 0]);
    }

    #[test]
    fn metin_sonrasi_konum_dogru_ilerler() {
        let ikili = derle(
            r#"
            .veri
            .adres 0x10
            bir:    .metin "ab"
            iki:    .kelime 99
            .kod
            YUKLE iki
            DUR
        "#,
        )
        .unwrap();
        // "ab" + sonlandirici = 3 sozcuk, yani iki = 0x13
        assert_eq!(ikili.kod[0], montaj::i(OP_YUKLE, 0, 0x13));
        assert_eq!(ikili.veri, vec![b'a' as u32, b'b' as u32, 0, 99]);
    }

    #[test]
    fn metin_hatalari() {
        assert!(hata(".veri\n.metin \"kapanmadi\n.kod\nDUR")
            .mesaj
            .contains("kapatilmamis"));
        assert!(hata(".veri\n.metin \"a\\q\"\n.kod\nDUR")
            .mesaj
            .contains("kacis"));
        assert!(hata(".veri\n.metin 5\n.kod\nDUR")
            .mesaj
            .contains("metin sabiti ister"));
        assert!(hata(".veri\n.metin \"a\\xZZ\"\n.kod\nDUR")
            .mesaj
            .contains("onaltilik"));
    }

    // --- Kesme komutları ve .vektor -------------------------------------------

    #[test]
    fn kesme_komutlari_kodlanir() {
        let k = kod("KES_AC\nKES_KAP\nSISTEM\nKDON\nDUR");
        assert_eq!(k[0], montaj::r(OP_SISKON, ALT_KES_AC as usize, 0, false, 0));
        assert_eq!(k[1], montaj::r(OP_SISKON, ALT_KES_KAP as usize, 0, false, 0));
        assert_eq!(k[2], montaj::r(OP_SISTEM, 0, 0, false, 0));
        assert_eq!(k[3], montaj::r(OP_KDON, 0, 0, false, 0));
    }

    #[test]
    fn kesme_komutlari_sokulup_yeniden_derlenir() {
        let program = vec![
            montaj::r(OP_SISKON, ALT_KES_AC as usize, 0, false, 0),
            montaj::r(OP_SISKON, ALT_KES_KAP as usize, 0, false, 0),
            montaj::r(OP_SISTEM, 0, 0, false, 0),
            montaj::r(OP_KDON, 0, 0, false, 0),
        ];
        let kaynak: String = program.iter().map(|&k| format!("{}\n", sokum(k))).collect();
        assert_eq!(kaynak, "KES_AC\nKES_KAP\nSISTEM\nKDON\n");
        assert_eq!(kod(&kaynak), program);
    }

    #[test]
    fn vektor_yonergesi_tabloya_yazar() {
        let ikili = derle(
            "
            .kod
            .vektor 0, basla
            .vektor 17, isr
            basla:  ATLA basla
            isr:    KDON
        ",
        )
        .unwrap();
        assert_eq!(ikili.veri_tabani, 0);
        assert_eq!(ikili.veri[0], KOD_BITI, "0 numarali vektor basla'yi gosterir");
        assert_eq!(ikili.veri[17], KOD_BITI + 1, "17 numarali vektor isr'i gosterir");
        assert_eq!(ikili.veri.len(), 18, "goruntu son yazilan vektore kadar uzanir");
        // Vektörler kod bölümünün konum sayacını kaydırmamalı.
        assert_eq!(ikili.kod.len(), 2);
    }

    #[test]
    fn sifirlama_vektoru_giris_noktasini_belirler() {
        let ikili = derle(".kod\n.vektor 0, asil\nBOS\nasil: DUR").unwrap();
        assert_eq!(ikili.giris, KOD_BITI + 1);
    }

    #[test]
    fn acik_giris_sifirlama_vektorunu_ezer() {
        let ikili = derle(".kod\n.vektor 0, bir\n.giris iki\nbir: BOS\niki: DUR").unwrap();
        assert_eq!(ikili.giris, KOD_BITI + 1, "acik .giris onceliklidir");
        assert_eq!(ikili.veri[0], KOD_BITI, "vektor yine de yazilir");
    }

    #[test]
    fn vektor_hatalari() {
        assert!(hata(".kod\n.vektor 256, a\na: DUR")
            .mesaj
            .contains("vektor numarasi"));
        assert!(hata(".kod\n.vektor 1\nDUR").mesaj.contains("operand eksik"));
        assert!(hata(".kod\n.vektor 1 a\na: DUR").mesaj.contains("','"));
        assert!(hata(".kod\n.vektor\nDUR").mesaj.contains("numara ve bir hedef"));
        assert!(hata(".kod\n.vektor 0, a\n.vektor 0, a\na: DUR")
            .mesaj
            .contains("ikinci kez"));
    }

    // --- Sökme ile gidiş-dönüş ----------------------------------------------

    #[test]
    fn sokum_yeniden_derlenebilir() {
        for program in [
            crate::ornek_program::toplam_1_10().to_vec(),
            crate::ornek_program::dokulmeli_toplam(12),
        ] {
            let kaynak: String = program
                .iter()
                .map(|&k| format!("{}\n", sokum(k)))
                .collect();
            assert_eq!(kod(&kaynak), program, "sokum ciktisi yeniden derlenmeli");
        }
    }

    #[test]
    fn bellek_komutlari_gidis_donus() {
        let program = vec![
            montaj::m(OP_AL, 2, 1, false, 6),
            montaj::m(OP_AL, 2, 0, true, -6),
            montaj::m(OP_YAZ, 3, 5, false, 0),
            montaj::r(OP_DEGIL, 2, 0, true, 0),
            montaj::b(OP_CAGIR, 0, 0x1234),
            montaj::r(OP_DON, 0, 0, false, 0),
        ];
        let kaynak: String = program
            .iter()
            .map(|&k| format!("{}\n", sokum(k)))
            .collect();
        assert_eq!(kod(&kaynak), program);
    }

    // --- Uçtan uca ------------------------------------------------------------

    #[test]
    fn ornek_toplam_calisir() {
        let cpu = kos(include_str!("../ornekler/toplam.ceky"));
        assert_eq!(cpu.y_oku(0).unwrap(), 55);
        assert_eq!(cpu.derinlik(), 1);
    }

    #[test]
    fn ornek_bellek_calisir() {
        let cpu = kos(include_str!("../ornekler/bellek.ceky"));
        assert_eq!(cpu.y_oku(0).unwrap(), 75);
        assert_eq!(cpu.ram_oku(0x205).unwrap(), 75, "sonuc bellege yazilmali");
    }

    #[test]
    fn ornek_merhaba_konsola_basar() {
        let ikili = derle(include_str!("../ornekler/merhaba.ceky")).expect("ornek derlenmeli");
        let mut cpu = Cpu::yeni();
        let io = TamponIo::yeni();
        let cikti = io.cikti_tutamaci();
        cpu.io_ayarla(Box::new(io));
        cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
        let durum = cpu.calistir(100_000).expect("program tuzaksiz bitmeli");
        assert!(matches!(durum, CalismaDurumu::Durdu(_)));
        assert_eq!(&*cikti.lock().unwrap(), b"CEKY 31-BIT CALISIYOR!\n");
    }

    #[test]
    fn ornek_kesme_yankisi_calisir() {
        let ikili = derle(include_str!("../ornekler/kesme_yanki.ceky")).expect("ornek derlenmeli");
        // Sifirlama ve IRQ1 vektorleri tabloya yazilmis olmali.
        assert_eq!(ikili.veri[0], ikili.giris);
        assert_eq!(ikili.veri[17], KOD_BITI + 2, "UART yordami kodun 2. sozcugu");

        let mut cpu = Cpu::yeni();
        let io = TamponIo::girdiyle(b"ab\n");
        let cikti = io.cikti_tutamaci();
        cpu.io_ayarla(Box::new(io));
        cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");

        let durum = cpu.calistir(100_000).expect("program tuzaksiz bitmeli");
        assert!(matches!(durum, CalismaDurumu::Durdu(_)));
        assert_eq!(&*cikti.lock().unwrap(), b"ab\n", "girdi kesmelerle yankilandi");
        assert_eq!(cpu.cikis_kodu(), Some(0));
        assert_eq!(cpu.ram_oku(0x200).unwrap(), 3, "SAYAC uc bayt saydi");
    }

    #[test]
    fn ornek_mini_os_gorevleri_harmanlar() {
        let ikili = derle(include_str!("../ornekler/mini_os.ceky")).expect("ornek derlenmeli");
        let mut cpu = Cpu::yeni();
        let io = TamponIo::yeni();
        let cikti = io.cikti_tutamaci();
        cpu.io_ayarla(Box::new(io));
        cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");

        let durum = cpu.calistir(200_000).expect("program tuzaksiz bitmeli");
        assert!(matches!(durum, CalismaDurumu::Durdu(_)));
        assert_eq!(cpu.cikis_kodu(), Some(0));

        let ham = cikti.lock().unwrap().clone();
        let metin: Vec<u8> = ham.iter().copied().filter(|&b| b != b'\n').collect();
        assert!(metin.contains(&b'A'), "gorev 0 hic calismamis");
        assert!(metin.contains(&b'B'), "gorev 1 hic calismamis");
        assert!(
            metin.iter().all(|b| *b == b'A' || *b == b'B'),
            "beklenmeyen karakter: {ham:?}"
        );

        // Gorev degisimleri ciktida harf degisimi olarak gorunur.
        let gecis = metin.windows(2).filter(|c| c[0] != c[1]).count();
        assert!(
            gecis >= 8,
            "gorevler yeterince donusumlu calismamis ({gecis} gecis): {}",
            String::from_utf8_lossy(&metin)
        );

        // Her gorev kendi TCB'sinde kendi SK'siyle uyanmis olmali.
        let tcb0_sk = cpu.ram_oku(0x200).unwrap();
        let tcb1_sk = cpu.ram_oku(0x280).unwrap();
        assert_ne!(tcb0_sk, tcb1_sk, "iki gorev ayri kod adreslerinde duruyor");
        assert_eq!(cpu.ram_oku(0x101).unwrap(), 12, "12 anahtarlama yapildi");
    }

    #[test]
    fn ornek_ikili_gidis_donus() {
        let ikili = derle(include_str!("../ornekler/toplam.ceky")).unwrap();
        let bayt = ikili.bayta_cevir();
        let geri = Ikili::bayttan_coz(&bayt).unwrap();
        assert_eq!(geri, ikili);

        let mut cpu = Cpu::yeni();
        cpu.ikiliyi_yukle(&geri).unwrap();
        cpu.calistir(10_000).unwrap();
        assert_eq!(cpu.y_oku(0).unwrap(), 55);
    }
}
