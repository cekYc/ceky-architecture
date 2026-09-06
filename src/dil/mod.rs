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

pub use kod_uretec::UretimAyarlari;

pub mod anlamsal;
pub mod ast;
pub mod eniyileme;
pub mod kod_uretec;
#[cfg(test)]
mod stdlib_testleri;
pub mod lexer;
pub mod parser;

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};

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
///
/// `include` bildirimleri yok sayılır; çözümlenmeleri için
/// [`dosyadan_program`] kullanılmalıdır.
pub fn parse(kaynak: &str, dosya: &str) -> Result<ast::Program, ParseError> {
    Ok(parse_icerikle(kaynak, dosya)?.0)
}

/// Ayrıştırır ve kaynaktaki `include` yollarını da döndürür.
pub fn parse_icerikle(
    kaynak: &str,
    dosya: &str,
) -> Result<(ast::Program, Vec<String>), ParseError> {
    let jetonlar = lexer::Lexer::new(kaynak, dosya).tokenize()?;
    let mut ayristirici = parser::Parser::new(jetonlar, dosya);
    let program = ayristirici.parse_program()?;
    Ok((program, ayristirici.icerilenler().to_vec()))
}

/// Dosyayı ve `include` ettiklerini tek bir programda birleştirir.
///
/// Aynı dosya birden çok kez dahil edilirse yalnızca ilki alınır
/// (include-once); bu hem yinelenen `flow` tanımlarını hem de döngüsel
/// bağlamayı engeller. Dahil edilen bildirimler, dahil eden dosyanınkilerden
/// önce gelir.
pub fn dosyadan_program(yol: &Path) -> Result<ast::Program, ParseError> {
    let mut program = ast::Program {
        declarations: Vec::new(),
    };
    let mut gorulen = HashSet::new();
    dosyayi_ekle(yol, &mut program, &mut gorulen)?;
    Ok(program)
}

/// Birden çok kaynak dosyayı (ve `include`larını) tek programda birleştirir.
pub fn dosyalardan_program(yollar: &[PathBuf]) -> Result<ast::Program, ParseError> {
    let mut program = ast::Program {
        declarations: Vec::new(),
    };
    let mut gorulen = HashSet::new();
    for yol in yollar {
        dosyayi_ekle(yol, &mut program, &mut gorulen)?;
    }
    Ok(program)
}

fn dosyayi_ekle(
    yol: &Path,
    hedef: &mut ast::Program,
    gorulen: &mut HashSet<PathBuf>,
) -> Result<(), ParseError> {
    let anahtar = yol.canonicalize().unwrap_or_else(|_| yol.to_path_buf());
    if !gorulen.insert(anahtar) {
        return Ok(());
    }
    let dosya_adi = yol.display().to_string();
    let kaynak = std::fs::read_to_string(yol)
        .map_err(|e| dosya_hatasi(&dosya_adi, format!("okunamadi: {e}")))?;
    let (program, icerilenler) = parse_icerikle(&kaynak, &kisa_ad(yol))?;
    for istenen in icerilenler {
        let cozulen = icerik_yolu_coz(yol, &istenen).ok_or_else(|| {
            dosya_hatasi(
                &dosya_adi,
                format!("include cozulemedi: \"{istenen}\" bulunamadi"),
            )
        })?;
        dosyayi_ekle(&cozulen, hedef, gorulen)?;
    }
    hedef.declarations.extend(program.declarations);
    Ok(())
}

/// `include` yolunu önce dahil eden dosyanın dizinine, sonra çalışma
/// dizinine göre arar.
fn icerik_yolu_coz(iceren: &Path, istenen: &str) -> Option<PathBuf> {
    if let Some(dizin) = iceren.parent() {
        let aday = dizin.join(istenen);
        if aday.is_file() {
            return Some(aday);
        }
    }
    let aday = PathBuf::from(istenen);
    if aday.is_file() {
        return Some(aday);
    }
    None
}

fn kisa_ad(yol: &Path) -> String {
    yol.file_name()
        .and_then(|a| a.to_str())
        .unwrap_or("kaynak.flow")
        .to_string()
}

fn dosya_hatasi(dosya: &str, mesaj: impl Into<String>) -> ParseError {
    ParseError {
        dosya: dosya.to_string(),
        satir: 0,
        sutun: 0,
        mesaj: mesaj.into(),
    }
}

/// `.flow` kaynağını uçtan uca `.ceky` montaj metnine derler (eniyileme açık).
///
/// Sözcükleme → ayrıştırma → anlamsal çözümleme → kod üretimi → eniyileme.
pub fn derle_metne(kaynak: &str, dosya: &str) -> Result<String, ParseError> {
    Ok(derle_metne_secenekli(kaynak, dosya, true)?.0)
}

/// Montaj metnini ve eniyileme istatistiğini üretir.
///
/// Metinden derleme dosya sistemine bakmaz; kaynak `include` içeriyorsa hata
/// verilir (bkz. [`derle_dosyalari`]).
pub fn derle_metne_secenekli(
    kaynak: &str,
    dosya: &str,
    eniyile: bool,
) -> Result<(String, kod_uretec::Istatistik), ParseError> {
    let (program, icerilenler) = parse_icerikle(kaynak, dosya)?;
    if let Some(ilk) = icerilenler.first() {
        return Err(dosya_hatasi(
            dosya,
            format!("include \"{ilk}\" yalnizca dosyadan derlerken cozulebilir"),
        ));
    }
    let bilgi = anlamsal::cozumle(&program, dosya)?;
    kod_uretec::uret_secenekli(&program, &bilgi, dosya, eniyile)
}

/// Bir veya daha çok `.flow` dosyasını (ve `include`larını) derler.
pub fn derle_dosyalari(
    yollar: &[PathBuf],
    eniyile: bool,
) -> Result<(String, kod_uretec::Istatistik), ParseError> {
    derle_dosyalari_ayarli(
        yollar,
        UretimAyarlari {
            eniyile,
            ..Default::default()
        },
    )
}

/// Dosyaları verilen üretim ayarlarıyla derler.
///
/// Kabuğun diskten yükleyip çalıştıracağı programlar hem kabuğun kodunun
/// üzerine binmemek için sıfırdan farklı bir `kod_tabani` ile, hem de denetimi
/// kabuğa geri verebilmek için `altprogram` açıkken derlenir.
pub fn derle_dosyalari_ayarli(
    yollar: &[PathBuf],
    ayarlar: UretimAyarlari,
) -> Result<(String, kod_uretec::Istatistik), ParseError> {
    let program = dosyalardan_program(yollar)?;
    let ad = yollar.last().map(|y| kisa_ad(y)).unwrap_or_default();
    let bilgi = anlamsal::cozumle(&program, &ad)?;
    kod_uretec::uret_ayarli(&program, &bilgi, &ad, ayarlar)
}
