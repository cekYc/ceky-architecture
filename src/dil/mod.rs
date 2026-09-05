//! 31-bit sözcük tabanlı yüksek seviyeli dilin ön ucu.
//!
//! Elle yazılmış (hand-rolled) bir sözcükleyici ve özyinelemeli inişli
//! ayrıştırıcıdan oluşur; harici ayrıştırıcı kütüphanesi kullanmaz.
//!
//! * [`lexer`] — jeton kümesi, konum bilgisi ve `Lexer::tokenize`.
//! * [`ast`] — soyut sözdizim ağacının veri modelleri.
//! * [`parser`] — dilbilgisini uygulayan `Parser` ve mimari kısıt denetimleri.
//! * [`anlamsal`] — sembol tablosu, tip denetimi ve donanım kısıtları.
//! * [`kod_uretec`] — AST'den `.ceky` montaj metni üreten arka yüz.
//! * [`eniyileme`] — komut düzeyinde peephole sadeleştirme geçişi.
//!
//! Bu modülün genel arayüzü (tip ve metot adları) şartnamede İngilizce
//! verildiği için öyle korunmuştur; belgeler ve hata iletileri Türkçedir.
//! Tek istisna, şartnamenin birebir dayattığı yığın penceresi hata iletisidir.

pub mod anlamsal;
pub mod ast;
pub mod eniyileme;
pub mod kod_uretec;
pub mod lexer;
pub mod parser;

use std::fmt;

use lexer::Span;

/// Sözcükleme ve ayrıştırma aşamalarının ortak hata türü.
///
/// Görüntülendiğinde `dosya.flow:12:5: Beklenmeyen sembol` biçimini alır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// Hatanın bulunduğu dosyanın adı.
    pub dosya: String,
    /// 1 tabanlı satır numarası.
    pub satir: usize,
    /// 1 tabanlı sütun numarası.
    pub sutun: usize,
    /// Açıklayıcı ileti.
    pub mesaj: String,
}

impl ParseError {
    /// Bir jeton konumundan hata üretir.
    pub fn new(dosya: &str, span: Span, mesaj: impl Into<String>) -> Self {
        Self {
            dosya: dosya.to_string(),
            satir: span.satir,
            sutun: span.sutun,
            mesaj: mesaj.into(),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Satir 0, konumu olmayan (anlamsal) hatalari isaretler.
        if self.satir == 0 {
            write!(f, "{}: {}", self.dosya, self.mesaj)
        } else {
            write!(
                f,
                "{}:{}:{}: {}",
                self.dosya, self.satir, self.sutun, self.mesaj
            )
        }
    }
}

impl std::error::Error for ParseError {}

/// Kaynağı sözcükleyip ayrıştırır ve programın söz dizim ağacını döndürür.
pub fn parse(kaynak: &str, dosya: &str) -> Result<ast::Program, ParseError> {
    let jetonlar = lexer::Lexer::new(kaynak, dosya).tokenize()?;
    parser::Parser::new(jetonlar, dosya).parse_program()
}

/// `.flow` kaynağını uçtan uca `.ceky` montaj metnine derler (eniyileme açık).
///
/// Sözcükleme → ayrıştırma → anlamsal çözümleme → kod üretimi → eniyileme.
pub fn derle_metne(kaynak: &str, dosya: &str) -> Result<String, ParseError> {
    Ok(derle_metne_secenekli(kaynak, dosya, true)?.0)
}

/// Montaj metnini ve eniyileme istatistiğini üretir.
pub fn derle_metne_secenekli(
    kaynak: &str,
    dosya: &str,
    eniyile: bool,
) -> Result<(String, kod_uretec::Istatistik), ParseError> {
    let program = parse(kaynak, dosya)?;
    let bilgi = anlamsal::cozumle(&program, dosya)?;
    kod_uretec::uret_secenekli(&program, &bilgi, dosya, eniyile)
}
