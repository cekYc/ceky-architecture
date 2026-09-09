//! Sözcükleyici: kaynağı konum bilgisi taşıyan jetonlara ayırır.
//!
//! Yorumlar `--` ile başlar ve satır sonuna kadar sürer. Sayı sabitleri
//! ondalık, `0x` onaltılık veya `0b` ikilik yazılır, okunurluk için `_`
//! ayırıcı kabul edilir ve 31-bit sınırında (`0x7FFF_FFFF`) tutulur.
//! Karakter ve metin sabitleri 7-bit ASCII'dir.

use super::ParseError;

/// 31-bit sözcük sınırı; sayı sabitleri bunu aşamaz.
pub const KELIME_SINIRI: u64 = 0x7FFF_FFFF;

/// Kaynaktaki konum (1 tabanlı satır ve sütun).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub satir: usize,
    pub sutun: usize,
}

/// Jeton türleri.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // --- Anahtar kelimeler: akış ve fonksiyon
    Flow,
    Entry,
    Kesme,
    Yield,
    End,
    // --- Kontrol yapıları
    Loop,
    Guard,
    Else,
    // --- Kaynak baglama
    Include,
    // --- Bellek ve diyarlar
    Alloc,
    In,
    RealmData,
    RealmCode,
    RealmIo,
    // --- Tip adları
    TypeCell,
    TypeImm,
    TypeHalf,
    TypeGlyph,
    TypePack,
    TypeFixed,
    // --- Dönüşüm ve yardımcılar
    As,
    Panic,

    // --- Blok ayraçları
    /// `=>`
    FatArrow,
    /// `[:`
    ScopeOpen,
    /// `:]`
    ScopeClose,
    // --- Veri akış okları
    /// `~>`
    FlowArrow,
    /// `<~`
    IoArrow,
    /// `->`
    ReturnArrow,
    // --- Parantezler
    LParen,
    RParen,
    LBracket,
    RBracket,
    // --- Ayırıcılar
    Comma,
    Colon,
    Dot,
    // --- Aritmetik ve bitsel
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Amp,
    Pipe,
    Caret,
    Tilde,
    Shl,
    Shr,
    // --- Karşılaştırma
    EqEq,
    NotEq,
    Lt,
    Lte,
    Gt,
    Gte,

    // --- Sabitler
    LitInt(u32),
    LitGlyph(u8),
    LitPack(String),
    Ident(String),

    /// Kaynağın sonu.
    Eof,
}

impl TokenKind {
    /// Hata iletilerinde kullanılan okunabilir ad.
    pub fn adi(&self) -> String {
        let sabit = match self {
            TokenKind::Flow => "'flow'",
            TokenKind::Entry => "'entry'",
            TokenKind::Kesme => "'kesme'",
            TokenKind::Yield => "'yield'",
            TokenKind::End => "'end'",
            TokenKind::Loop => "'loop'",
            TokenKind::Guard => "'guard'",
            TokenKind::Else => "'else'",
            TokenKind::Include => "'include'",
            TokenKind::Alloc => "'alloc'",
            TokenKind::In => "'in'",
            TokenKind::RealmData => "'@data'",
            TokenKind::RealmCode => "'@code'",
            TokenKind::RealmIo => "'@io'",
            TokenKind::TypeCell => "'cell'",
            TokenKind::TypeImm => "'imm'",
            TokenKind::TypeHalf => "'half'",
            TokenKind::TypeGlyph => "'glyph'",
            TokenKind::TypePack => "'pack'",
            TokenKind::TypeFixed => "'fixed'",
            TokenKind::As => "'as'",
            TokenKind::Panic => "'panic'",
            TokenKind::FatArrow => "'=>'",
            TokenKind::ScopeOpen => "'[:'",
            TokenKind::ScopeClose => "':]'",
            TokenKind::FlowArrow => "'~>'",
            TokenKind::IoArrow => "'<~'",
            TokenKind::ReturnArrow => "'->'",
            TokenKind::LParen => "'('",
            TokenKind::RParen => "')'",
            TokenKind::LBracket => "'['",
            TokenKind::RBracket => "']'",
            TokenKind::Comma => "','",
            TokenKind::Colon => "':'",
            TokenKind::Dot => "'.'",
            TokenKind::Plus => "'+'",
            TokenKind::Minus => "'-'",
            TokenKind::Star => "'*'",
            TokenKind::Slash => "'/'",
            TokenKind::Percent => "'%'",
            TokenKind::Amp => "'&'",
            TokenKind::Pipe => "'|'",
            TokenKind::Caret => "'^'",
            TokenKind::Tilde => "'~'",
            TokenKind::Shl => "'<<'",
            TokenKind::Shr => "'>>'",
            TokenKind::EqEq => "'=='",
            TokenKind::NotEq => "'!='",
            TokenKind::Lt => "'<'",
            TokenKind::Lte => "'<='",
            TokenKind::Gt => "'>'",
            TokenKind::Gte => "'>='",
            TokenKind::Eof => "dosya sonu",
            TokenKind::LitInt(deger) => return format!("tamsayi sabiti {deger}"),
            TokenKind::LitGlyph(deger) => return format!("karakter sabiti {deger}"),
            TokenKind::LitPack(metin) => return format!("metin sabiti \"{metin}\""),
            TokenKind::Ident(ad) => return format!("tanimlayici '{ad}'"),
        };
        sabit.to_string()
    }
}

/// Konumuyla birlikte tek bir jeton.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Kaynağı jetonlara ayıran sözcükleyici.
pub struct Lexer<'a> {
    harfler: Vec<char>,
    i: usize,
    satir: usize,
    sutun: usize,
    dosya: &'a str,
}

impl<'a> Lexer<'a> {
    /// Verilen kaynak için sözcükleyici üretir; `dosya` hata iletilerinde kullanılır.
    pub fn new(kaynak: &str, dosya: &'a str) -> Self {
        Self {
            harfler: kaynak.chars().collect(),
            i: 0,
            satir: 1,
            sutun: 1,
            dosya,
        }
    }

    /// Kaynağın tamamını jetonlara ayırır; dizi daima [`TokenKind::Eof`] ile biter.
    pub fn tokenize(&mut self) -> Result<Vec<Token>, ParseError> {
        let mut cikti = Vec::new();
        loop {
            self.bosluk_ve_yorum_atla();
            let span = self.span();
            if self.bitti() {
                cikti.push(Token {
                    kind: TokenKind::Eof,
                    span,
                });
                return Ok(cikti);
            }
            let kind = self.tek_jeton()?;
            cikti.push(Token { kind, span });
        }
    }

    // --- Yardımcılar ---------------------------------------------------------

    fn bitti(&self) -> bool {
        self.i >= self.harfler.len()
    }

    fn span(&self) -> Span {
        Span {
            satir: self.satir,
            sutun: self.sutun,
        }
    }

    fn bak(&self, ileri: usize) -> Option<char> {
        self.harfler.get(self.i + ileri).copied()
    }

    fn ilerle(&mut self) -> Option<char> {
        let harf = self.harfler.get(self.i).copied()?;
        self.i += 1;
        if harf == '\n' {
            self.satir += 1;
            self.sutun = 1;
        } else {
            self.sutun += 1;
        }
        Some(harf)
    }

    /// Sonraki karakter beklenense tüketir.
    fn yutarsa(&mut self, beklenen: char) -> bool {
        if self.bak(0) == Some(beklenen) {
            self.ilerle();
            true
        } else {
            false
        }
    }

    fn hata(&self, span: Span, mesaj: impl Into<String>) -> ParseError {
        ParseError::new(self.dosya, span, mesaj)
    }

    fn bosluk_ve_yorum_atla(&mut self) {
        loop {
            match self.bak(0) {
                Some(harf) if harf.is_whitespace() => {
                    self.ilerle();
                }
                // Yorum: '--' satir sonuna kadar.
                Some('-') if self.bak(1) == Some('-') => {
                    while let Some(harf) = self.bak(0) {
                        if harf == '\n' {
                            break;
                        }
                        self.ilerle();
                    }
                }
                _ => return,
            }
        }
    }

    // --- Jeton okuma ---------------------------------------------------------

    fn tek_jeton(&mut self) -> Result<TokenKind, ParseError> {
        let span = self.span();
        let harf = self.bak(0).expect("bitmedigi dogrulandi");

        if harf.is_ascii_digit() {
            return self.sayi_oku(span);
        }
        if harf.is_alphabetic() || harf == '_' {
            return Ok(self.ad_veya_anahtar_oku());
        }
        if harf == '@' {
            return self.diyar_oku(span);
        }
        if harf == '\'' {
            return self.karakter_oku(span);
        }
        if harf == '"' {
            return self.metin_oku(span);
        }

        self.ilerle();
        let kind = match harf {
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            ']' => TokenKind::RBracket,
            ',' => TokenKind::Comma,
            '.' => TokenKind::Dot,
            '+' => TokenKind::Plus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '%' => TokenKind::Percent,
            '&' => TokenKind::Amp,
            '|' => TokenKind::Pipe,
            '^' => TokenKind::Caret,
            // '[' tek basina koseli parantez, '[:' kapsam acar.
            '[' => {
                if self.yutarsa(':') {
                    TokenKind::ScopeOpen
                } else {
                    TokenKind::LBracket
                }
            }
            // ':' ayirici, ':]' kapsam kapatir.
            ':' => {
                if self.yutarsa(']') {
                    TokenKind::ScopeClose
                } else {
                    TokenKind::Colon
                }
            }
            // '~' bit tumleyeni, '~>' akis oku.
            '~' => {
                if self.yutarsa('>') {
                    TokenKind::FlowArrow
                } else {
                    TokenKind::Tilde
                }
            }
            // '-' cikarma, '->' donus tipi oku. ('--' yorum olarak zaten atlandi.)
            '-' => {
                if self.yutarsa('>') {
                    TokenKind::ReturnArrow
                } else {
                    TokenKind::Minus
                }
            }
            '=' => {
                if self.yutarsa('>') {
                    TokenKind::FatArrow
                } else if self.yutarsa('=') {
                    TokenKind::EqEq
                } else {
                    return Err(self.hata(span, "Beklenmeyen sembol: '=' ('==' veya '=>' mi?)"));
                }
            }
            '!' => {
                if self.yutarsa('=') {
                    TokenKind::NotEq
                } else {
                    return Err(self.hata(span, "Beklenmeyen sembol: '!' ('!=' mi?)"));
                }
            }
            '<' => {
                if self.yutarsa('=') {
                    TokenKind::Lte
                } else if self.yutarsa('<') {
                    TokenKind::Shl
                } else if self.yutarsa('~') {
                    TokenKind::IoArrow
                } else {
                    TokenKind::Lt
                }
            }
            '>' => {
                if self.yutarsa('=') {
                    TokenKind::Gte
                } else if self.yutarsa('>') {
                    TokenKind::Shr
                } else {
                    TokenKind::Gt
                }
            }
            baska => {
                return Err(self.hata(span, format!("Beklenmeyen sembol: '{baska}'")));
            }
        };
        Ok(kind)
    }

    fn sayi_oku(&mut self, span: Span) -> Result<TokenKind, ParseError> {
        let (taban, onek) = match (self.bak(0), self.bak(1)) {
            (Some('0'), Some('x')) | (Some('0'), Some('X')) => (16, 2),
            (Some('0'), Some('b')) | (Some('0'), Some('B')) => (2, 2),
            _ => (10, 0),
        };
        for _ in 0..onek {
            self.ilerle();
        }
        let mut basamaklar = String::new();
        while let Some(harf) = self.bak(0) {
            if harf == '_' {
                self.ilerle();
            } else if harf.is_ascii_alphanumeric() {
                basamaklar.push(harf);
                self.ilerle();
            } else {
                break;
            }
        }
        if basamaklar.is_empty() {
            return Err(self.hata(span, "Gecersiz sayi sabiti: basamak yok"));
        }
        let deger = u64::from_str_radix(&basamaklar, taban).map_err(|_| {
            self.hata(
                span,
                format!("Gecersiz {taban} tabanli sayi sabiti: '{basamaklar}'"),
            )
        })?;
        if deger > KELIME_SINIRI {
            return Err(self.hata(
                span,
                format!("Sayi sabiti 31-bit sinirini asiyor (en fazla 0x{KELIME_SINIRI:X}): {deger}"),
            ));
        }
        Ok(TokenKind::LitInt(deger as u32))
    }

    fn ad_veya_anahtar_oku(&mut self) -> TokenKind {
        let mut metin = String::new();
        while let Some(harf) = self.bak(0) {
            if harf.is_alphanumeric() || harf == '_' {
                metin.push(harf);
                self.ilerle();
            } else {
                break;
            }
        }
        match metin.as_str() {
            "flow" => TokenKind::Flow,
            "entry" => TokenKind::Entry,
            "kesme" => TokenKind::Kesme,
            "yield" => TokenKind::Yield,
            "end" => TokenKind::End,
            "loop" => TokenKind::Loop,
            "guard" => TokenKind::Guard,
            "else" => TokenKind::Else,
            "include" => TokenKind::Include,
            "alloc" => TokenKind::Alloc,
            "in" => TokenKind::In,
            "cell" => TokenKind::TypeCell,
            "imm" => TokenKind::TypeImm,
            "half" => TokenKind::TypeHalf,
            "glyph" => TokenKind::TypeGlyph,
            "pack" => TokenKind::TypePack,
            "fixed" => TokenKind::TypeFixed,
            "as" => TokenKind::As,
            "panic" => TokenKind::Panic,
            _ => TokenKind::Ident(metin),
        }
    }

    fn diyar_oku(&mut self, span: Span) -> Result<TokenKind, ParseError> {
        self.ilerle(); // '@'
        let mut metin = String::new();
        while let Some(harf) = self.bak(0) {
            if harf.is_alphanumeric() || harf == '_' {
                metin.push(harf);
                self.ilerle();
            } else {
                break;
            }
        }
        match metin.as_str() {
            "data" => Ok(TokenKind::RealmData),
            "code" => Ok(TokenKind::RealmCode),
            "io" => Ok(TokenKind::RealmIo),
            _ => Err(self.hata(
                span,
                format!("Bilinmeyen diyar: '@{metin}' (@data, @code veya @io)"),
            )),
        }
    }

    fn karakter_oku(&mut self, span: Span) -> Result<TokenKind, ParseError> {
        self.ilerle(); // acilis tirnagi
        let deger = match self.bak(0) {
            None => return Err(self.hata(span, "Kapatilmamis karakter sabiti")),
            Some('\'') => return Err(self.hata(span, "Bos karakter sabiti")),
            Some('\\') => self.kacis_oku(span)?,
            Some(harf) => {
                self.ilerle();
                self.ascii_dogrula(span, harf)?
            }
        };
        if !self.yutarsa('\'') {
            return Err(self.hata(span, "Karakter sabiti tek tirnakla kapatilmali"));
        }
        Ok(TokenKind::LitGlyph(deger))
    }

    fn metin_oku(&mut self, span: Span) -> Result<TokenKind, ParseError> {
        self.ilerle(); // acilis tirnagi
        let mut metin = String::new();
        loop {
            match self.bak(0) {
                None | Some('\n') => return Err(self.hata(span, "Kapatilmamis metin sabiti")),
                Some('"') => {
                    self.ilerle();
                    return Ok(TokenKind::LitPack(metin));
                }
                Some('\\') => {
                    let bayt = self.kacis_oku(span)?;
                    metin.push(bayt as char);
                }
                Some(harf) => {
                    self.ilerle();
                    metin.push(self.ascii_dogrula(span, harf)? as char);
                }
            }
        }
    }

    /// Kaçış dizisini okur ve 7-bit değerini döndürür.
    fn kacis_oku(&mut self, span: Span) -> Result<u8, ParseError> {
        self.ilerle(); // '\'
        let Some(kacis) = self.ilerle() else {
            return Err(self.hata(span, "Yarim kalan kacis dizisi"));
        };
        let deger = match kacis {
            'n' => b'\n',
            't' => b'\t',
            'r' => b'\r',
            '0' => 0,
            '\\' => b'\\',
            '\'' => b'\'',
            '"' => b'"',
            'x' => {
                let yuksek = self.onaltilik_basamak(span)?;
                let dusuk = self.onaltilik_basamak(span)?;
                let deger = yuksek * 16 + dusuk;
                if deger > 0x7F {
                    return Err(self.hata(
                        span,
                        format!("Kacis 7-bit ASCII araligini asiyor: 0x{deger:02X}"),
                    ));
                }
                deger as u8
            }
            baska => {
                return Err(self.hata(span, format!("Bilinmeyen kacis dizisi: '\\{baska}'")));
            }
        };
        Ok(deger)
    }

    fn onaltilik_basamak(&mut self, span: Span) -> Result<u32, ParseError> {
        match self.bak(0).and_then(|h| h.to_digit(16)) {
            Some(basamak) => {
                self.ilerle();
                Ok(basamak)
            }
            None => Err(self.hata(span, "'\\x' kacisi iki onaltilik basamak ister")),
        }
    }

    fn ascii_dogrula(&self, span: Span, harf: char) -> Result<u8, ParseError> {
        let kod = harf as u32;
        if kod > 0x7F {
            return Err(self.hata(
                span,
                format!("Yalnizca 7-bit ASCII kabul edilir: '{harf}' (U+{kod:04X})"),
            ));
        }
        Ok(kod as u8)
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    fn jetonla(kaynak: &str) -> Vec<TokenKind> {
        Lexer::new(kaynak, "test.flow")
            .tokenize()
            .expect("sozcukleme basarili")
            .into_iter()
            .map(|j| j.kind)
            .collect()
    }

    fn hata(kaynak: &str) -> ParseError {
        Lexer::new(kaynak, "test.flow")
            .tokenize()
            .expect_err("sozcukleme basarisiz olmali")
    }

    #[test]
    fn anahtar_kelimeler_ve_tipler() {
        assert_eq!(
            jetonla("flow entry yield end loop guard else alloc in as panic"),
            vec![
                TokenKind::Flow,
                TokenKind::Entry,
                TokenKind::Yield,
                TokenKind::End,
                TokenKind::Loop,
                TokenKind::Guard,
                TokenKind::Else,
                TokenKind::Alloc,
                TokenKind::In,
                TokenKind::As,
                TokenKind::Panic,
                TokenKind::Eof,
            ]
        );
        assert_eq!(
            jetonla("cell imm half glyph pack fixed"),
            vec![
                TokenKind::TypeCell,
                TokenKind::TypeImm,
                TokenKind::TypeHalf,
                TokenKind::TypeGlyph,
                TokenKind::TypePack,
                TokenKind::TypeFixed,
                TokenKind::Eof,
            ]
        );
        assert_eq!(
            jetonla("@data @code @io"),
            vec![
                TokenKind::RealmData,
                TokenKind::RealmCode,
                TokenKind::RealmIo,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn ayrac_ve_oklar() {
        assert_eq!(
            jetonla("=> [: :] ~> <~ -> ( ) [ ] , : ."),
            vec![
                TokenKind::FatArrow,
                TokenKind::ScopeOpen,
                TokenKind::ScopeClose,
                TokenKind::FlowArrow,
                TokenKind::IoArrow,
                TokenKind::ReturnArrow,
                TokenKind::LParen,
                TokenKind::RParen,
                TokenKind::LBracket,
                TokenKind::RBracket,
                TokenKind::Comma,
                TokenKind::Colon,
                TokenKind::Dot,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn islecler() {
        assert_eq!(
            jetonla("+ - * / % & | ^ ~ << >>"),
            vec![
                TokenKind::Plus,
                TokenKind::Minus,
                TokenKind::Star,
                TokenKind::Slash,
                TokenKind::Percent,
                TokenKind::Amp,
                TokenKind::Pipe,
                TokenKind::Caret,
                TokenKind::Tilde,
                TokenKind::Shl,
                TokenKind::Shr,
                TokenKind::Eof,
            ]
        );
        assert_eq!(
            jetonla("== != < <= > >="),
            vec![
                TokenKind::EqEq,
                TokenKind::NotEq,
                TokenKind::Lt,
                TokenKind::Lte,
                TokenKind::Gt,
                TokenKind::Gte,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn cok_karakterli_jetonlar_dogru_ayrilir() {
        // '[' ile '[:', ':' ile ':]', '<' ile '<<'/'<='/'<~' karismamali.
        assert_eq!(
            jetonla("buf[0] [: :]"),
            vec![
                TokenKind::Ident("buf".into()),
                TokenKind::LBracket,
                TokenKind::LitInt(0),
                TokenKind::RBracket,
                TokenKind::ScopeOpen,
                TokenKind::ScopeClose,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn yorum_satiri_atlanir() {
        let jetonlar = jetonla("flow -- bu bir yorumdur => [: :]\nentry");
        assert_eq!(
            jetonlar,
            vec![TokenKind::Flow, TokenKind::Entry, TokenKind::Eof]
        );
        // '-' ve '->' yorumla karistirilmamali.
        assert_eq!(
            jetonla("a - b -> c"),
            vec![
                TokenKind::Ident("a".into()),
                TokenKind::Minus,
                TokenKind::Ident("b".into()),
                TokenKind::ReturnArrow,
                TokenKind::Ident("c".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn sayi_tabanlari_ve_ayirici() {
        assert_eq!(
            jetonla("42 0x2A 0b101010 0x7FFF_FFFF 0"),
            vec![
                TokenKind::LitInt(42),
                TokenKind::LitInt(42),
                TokenKind::LitInt(42),
                TokenKind::LitInt(0x7FFF_FFFF),
                TokenKind::LitInt(0),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn sayi_31_bit_sinirini_asamaz() {
        let h = hata("0x8000_0000");
        assert!(h.mesaj.contains("31-bit sinirini asiyor"), "{}", h.mesaj);
        assert_eq!(h.satir, 1);
        assert_eq!(h.sutun, 1);
    }

    #[test]
    fn karakter_sabitleri() {
        assert_eq!(
            jetonla(r"'A' '0' '\n' '\0' '\x41'"),
            vec![
                TokenKind::LitGlyph(b'A'),
                TokenKind::LitGlyph(b'0'),
                TokenKind::LitGlyph(b'\n'),
                TokenKind::LitGlyph(0),
                TokenKind::LitGlyph(0x41),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn karakter_hatalari() {
        assert!(hata("'AB'").mesaj.contains("tek tirnakla kapatilmali"));
        assert!(hata("''").mesaj.contains("Bos karakter"));
        assert!(hata(r"'\q'").mesaj.contains("Bilinmeyen kacis"));
        // 7-bit disi karakter reddedilir.
        assert!(hata("'\u{e7}'").mesaj.contains("7-bit ASCII"));
        assert!(hata(r"'\xFF'").mesaj.contains("7-bit ASCII"));
    }

    #[test]
    fn metin_sabitleri() {
        assert_eq!(
            jetonla("\"zero division\""),
            vec![TokenKind::LitPack("zero division".into()), TokenKind::Eof]
        );
        // Kaynakta kacis dizisi olarak yazilanlar, cozulmus haliyle saklanir.
        assert_eq!(
            jetonla(r#""a\tb\n""#),
            vec![TokenKind::LitPack("a\tb\n".into()), TokenKind::Eof]
        );
        assert!(hata("\"kapanmadi").mesaj.contains("Kapatilmamis metin"));
    }

    #[test]
    fn konum_bilgisi_iliştirilir() {
        let jetonlar = Lexer::new("flow ana\n  cell x\n", "dosya.flow")
            .tokenize()
            .unwrap();
        assert_eq!(jetonlar[0].span, Span { satir: 1, sutun: 1 }); // flow
        assert_eq!(jetonlar[1].span, Span { satir: 1, sutun: 6 }); // ana
        assert_eq!(jetonlar[2].span, Span { satir: 2, sutun: 3 }); // cell
        assert_eq!(jetonlar[3].span, Span { satir: 2, sutun: 8 }); // x
    }

    #[test]
    fn hata_bicimi_dosya_satir_sutun() {
        let h = Lexer::new("flow ana\n    #\n", "dosya.flow")
            .tokenize()
            .expect_err("gecersiz sembol");
        assert_eq!(h.to_string(), "dosya.flow:2:5: Beklenmeyen sembol: '#'");
    }

    #[test]
    fn yalniz_esittir_ve_unlem_reddedilir() {
        assert!(hata("a = b").mesaj.contains("'=='"));
        assert!(hata("a ! b").mesaj.contains("'!='"));
        assert!(hata("@yok[0]").mesaj.contains("Bilinmeyen diyar"));
    }
}
