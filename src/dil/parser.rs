//! Özyinelemeli inişli (recursive descent) ayrıştırıcı.
//!
//! Şartnamedeki EBNF'i birebir izler. İfade öncelikleri gevşekten sıkıya
//! şöyledir:
//!
//! ```text
//! Cast (as) < | < ^ < & < ==/!= < </<=/>/>= < <</>> < +/- < */ //% < tekli < birincil
//! ```
//!
//! EBNF'te `^` (bit düzeyi özel VEYA) için bir öncelik düzeyi yoktu; jeton
//! kümesinde ve [`BinaryOp`] içinde tanımlı olduğu için alışılmış C sırasına
//! uyularak `|` ile `&` arasına yerleştirilmiştir.
//!
//! Ayrıştırma sırasında iki mimari kısıt denetlenir: `yield` listesi en fazla
//! 8 eleman taşıyabilir (donanımsal pencere `Y0..Y7`) ve `alloc` yalnızca
//! `@data` diyarına yapılabilir.

use super::ast::*;
use super::lexer::{Span, Token, TokenKind};
pub use super::ParseError;
use crate::cpu::VEKTOR_TAVANI;
use crate::PENCERE_BOYU;

/// Şartnamenin birebir dayattığı yığın penceresi hata iletisi.
const YIELD_SINIRI_ILETISI: &str = "Hardware stack window limits maximum yield to 8 cells";

/// Jeton dizisini soyut sözdizim ağacına çeviren ayrıştırıcı.
pub struct Parser {
    jetonlar: Vec<Token>,
    i: usize,
    dosya: String,
    /// Kaynakta geçen `include "..."` yolları, göründükleri sırayla.
    icerilenler: Vec<String>,
}

impl Parser {
    /// Sözcükleyicinin ürettiği jetonlarla ayrıştırıcı kurar.
    pub fn new(jetonlar: Vec<Token>, dosya: &str) -> Self {
        Self {
            jetonlar,
            i: 0,
            dosya: dosya.to_string(),
            icerilenler: Vec::new(),
        }
    }

    /// Ayrıştırma sırasında toplanan `include` yolları.
    ///
    /// Ayrıştırıcı dosya sistemine dokunmaz; yolları çözmek çağıranın işidir
    /// (bkz. [`crate::dil::dosyadan_program`]).
    pub fn icerilenler(&self) -> &[String] {
        &self.icerilenler
    }

    /// `Program ::= (Include | Decl)*`
    ///
    /// `include "yol"` bildirimleri ayrı toplanır; AST'ye girmez.
    pub fn parse_program(&mut self) -> Result<Program, ParseError> {
        let mut declarations = Vec::new();
        while !self.check(&TokenKind::Eof) {
            if self.accept(&TokenKind::Include) {
                let yol = self.expect_string()?;
                if yol.is_empty() {
                    return Err(self.error("include bos bir yol alamaz"));
                }
                self.icerilenler.push(yol);
                continue;
            }
            declarations.push(self.parse_decl()?);
        }
        Ok(Program { declarations })
    }

    // --- Jeton akışı yardımcıları --------------------------------------------

    fn peek(&self) -> &Token {
        self.jetonlar
            .get(self.i)
            .or_else(|| self.jetonlar.last())
            .expect("jeton dizisi Eof ile biter")
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    fn span(&self) -> Span {
        self.peek().span
    }

    fn advance(&mut self) -> Token {
        let jeton = self.peek().clone();
        if self.i < self.jetonlar.len() {
            self.i += 1;
        }
        jeton
    }

    fn check(&self, beklenen: &TokenKind) -> bool {
        self.peek_kind() == beklenen
    }

    /// Jeton beklenense tüketir.
    fn accept(&mut self, beklenen: &TokenKind) -> bool {
        if self.check(beklenen) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn error(&self, mesaj: impl Into<String>) -> ParseError {
        ParseError::new(&self.dosya, self.span(), mesaj)
    }

    fn error_at(&self, span: Span, mesaj: impl Into<String>) -> ParseError {
        ParseError::new(&self.dosya, span, mesaj)
    }

    fn expect(&mut self, beklenen: TokenKind) -> Result<Token, ParseError> {
        if self.check(&beklenen) {
            Ok(self.advance())
        } else {
            Err(self.error(format!(
                "{} bekleniyordu, {} bulundu",
                beklenen.adi(),
                self.peek_kind().adi()
            )))
        }
    }

    fn expect_ident(&mut self) -> Result<String, ParseError> {
        match self.peek_kind().clone() {
            TokenKind::Ident(ad) => {
                self.advance();
                Ok(ad)
            }
            baska => Err(self.error(format!(
                "Tanimlayici bekleniyordu, {} bulundu",
                baska.adi()
            ))),
        }
    }

    fn expect_string(&mut self) -> Result<String, ParseError> {
        match self.peek_kind().clone() {
            TokenKind::LitPack(metin) => {
                self.advance();
                Ok(metin)
            }
            baska => Err(self.error(format!(
                "Metin sabiti bekleniyordu, {} bulundu",
                baska.adi()
            ))),
        }
    }

    /// Jeton bir tip adıysa tüketip karşılığını döndürür.
    fn accept_type(&mut self) -> Option<Type> {
        let tip = match self.peek_kind() {
            TokenKind::TypeCell => Type::Cell,
            TokenKind::TypeImm => Type::Imm,
            TokenKind::TypeHalf => Type::Half,
            TokenKind::TypeGlyph => Type::Glyph,
            TokenKind::TypePack => Type::Pack,
            TokenKind::TypeFixed => Type::Fixed,
            _ => return None,
        };
        self.advance();
        Some(tip)
    }

    fn expect_type(&mut self) -> Result<Type, ParseError> {
        match self.accept_type() {
            Some(tip) => Ok(tip),
            None => Err(self.error(format!(
                "Tip adi bekleniyordu, {} bulundu",
                self.peek_kind().adi()
            ))),
        }
    }

    fn expect_realm(&mut self) -> Result<Realm, ParseError> {
        let diyar = match self.peek_kind() {
            TokenKind::RealmData => Realm::Data,
            TokenKind::RealmCode => Realm::Code,
            TokenKind::RealmIo => Realm::Io,
            baska => {
                return Err(self.error(format!("Diyar bekleniyordu, {} bulundu", baska.adi())));
            }
        };
        self.advance();
        Ok(diyar)
    }

    /// `"[:" "end" ":]"`
    fn expect_block_end(&mut self) -> Result<(), ParseError> {
        self.expect(TokenKind::ScopeOpen)?;
        self.expect(TokenKind::End)?;
        self.expect(TokenKind::ScopeClose)?;
        Ok(())
    }

    // --- Bildirimler ---------------------------------------------------------

    fn parse_decl(&mut self) -> Result<Decl, ParseError> {
        match self.peek_kind() {
            TokenKind::Flow => self.parse_flow().map(Decl::Flow),
            TokenKind::Entry => self.parse_entry().map(Decl::Entry),
            TokenKind::Kesme => self.parse_kesme().map(Decl::Kesme),
            baska => Err(self.error(format!(
                "'flow', 'entry', 'kesme' veya 'include' bekleniyordu, {} bulundu",
                baska.adi()
            ))),
        }
    }

    /// `FlowDecl ::= "flow" IDENT "(" ParamList? ")" ("->" "(" ReturnList ")")? "=>" StmtList "[:" "end" ":]"`
    fn parse_flow(&mut self) -> Result<FlowDef, ParseError> {
        self.expect(TokenKind::Flow)?;
        let name = self.expect_ident()?;
        self.expect(TokenKind::LParen)?;
        let params = if self.check(&TokenKind::RParen) {
            Vec::new()
        } else {
            self.parse_param_list()?
        };
        self.expect(TokenKind::RParen)?;

        let returns = if self.accept(&TokenKind::ReturnArrow) {
            self.expect(TokenKind::LParen)?;
            let liste = self.parse_param_list()?;
            self.expect(TokenKind::RParen)?;
            liste
        } else {
            Vec::new()
        };

        self.expect(TokenKind::FatArrow)?;
        let body = self.parse_stmt_list()?;
        self.expect_block_end()?;
        Ok(FlowDef {
            name,
            params,
            returns,
            body,
        })
    }

    /// `EntryDecl ::= "entry" IDENT "=>" StmtList "[:" "end" ":]"`
    fn parse_entry(&mut self) -> Result<EntryDef, ParseError> {
        self.expect(TokenKind::Entry)?;
        let name = self.expect_ident()?;
        self.expect(TokenKind::FatArrow)?;
        let body = self.parse_stmt_list()?;
        self.expect_block_end()?;
        Ok(EntryDef { name, body })
    }

    /// `KesmeDecl ::= "kesme" INT "=>" StmtList "[:" "end" ":]"`
    fn parse_kesme(&mut self) -> Result<KesmeDef, ParseError> {
        self.expect(TokenKind::Kesme)?;
        let span = self.span();
        let TokenKind::LitInt(no) = self.advance().kind else {
            return Err(self.error_at(span, "kesme numarasi bir tamsayi sabiti olmali"));
        };
        if no > VEKTOR_TAVANI {
            return Err(self.error_at(
                span,
                format!("kesme numarasi 0..{VEKTOR_TAVANI} araliginda olmali: {no}"),
            ));
        }
        self.expect(TokenKind::FatArrow)?;
        let body = self.parse_stmt_list()?;
        self.expect_block_end()?;
        Ok(KesmeDef { vektor: no, body })
    }

    /// `ParamList ::= Param ("," Param)*` — `Param ::= Type IDENT`
    fn parse_param_list(&mut self) -> Result<Vec<Param>, ParseError> {
        let mut liste = Vec::new();
        loop {
            let var_type = self.expect_type()?;
            let name = self.expect_ident()?;
            liste.push(Param { name, var_type });
            if !self.accept(&TokenKind::Comma) {
                return Ok(liste);
            }
        }
    }

    // --- Deyimler ------------------------------------------------------------

    /// Blok gövdesi; `[:` görülünce veya dosya bitince durur.
    fn parse_stmt_list(&mut self) -> Result<Vec<Stmt>, ParseError> {
        let mut liste = Vec::new();
        while !self.check(&TokenKind::ScopeOpen) && !self.check(&TokenKind::Eof) {
            liste.push(self.parse_stmt()?);
        }
        Ok(liste)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ParseError> {
        match self.peek_kind() {
            TokenKind::Alloc => self.parse_alloc(),
            TokenKind::Loop => self.parse_loop(),
            TokenKind::Guard => self.parse_guard(),
            TokenKind::Yield => self.parse_yield(),
            TokenKind::Panic => self.parse_panic(),
            _ => self.parse_flow_or_expr_stmt(),
        }
    }

    /// `FlowAssignStmt`, `IoOutStmt` ve `ExprStmt` aynı önekle başlar; hangisi
    /// olduğunu ifadeden sonraki ok belirler.
    fn parse_flow_or_expr_stmt(&mut self) -> Result<Stmt, ParseError> {
        let baslangic = self.span();
        let expr = self.parse_expr()?;

        if self.accept(&TokenKind::FlowArrow) {
            let target = self.parse_flow_target()?;
            return Ok(Stmt::FlowAssign { expr, target });
        }
        if self.accept(&TokenKind::IoArrow) {
            let Expr::RealmAccess {
                realm: Realm::Io,
                offset,
            } = expr
            else {
                return Err(self.error_at(
                    baslangic,
                    "'<~' yalnizca '@io[...]' hedefine yazabilir",
                ));
            };
            let value = self.parse_expr()?;
            return Ok(Stmt::IoOut {
                reg: *offset,
                value,
            });
        }
        Ok(Stmt::Expression(expr))
    }

    /// `FlowTarget ::= Type IDENT | IDENT "[" Expr "]" | IDENT | "(" MultiTargetList ")"`
    fn parse_flow_target(&mut self) -> Result<FlowTarget, ParseError> {
        if let Some(var_type) = self.accept_type() {
            let name = self.expect_ident()?;
            return Ok(FlowTarget::Declare { var_type, name });
        }
        if self.accept(&TokenKind::LParen) {
            let mut liste = Vec::new();
            loop {
                let tip = self.expect_type()?;
                let ad = self.expect_ident()?;
                liste.push((tip, ad));
                if !self.accept(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(TokenKind::RParen)?;
            return Ok(FlowTarget::MultiDeclare(liste));
        }
        let name = self.expect_ident()?;
        if self.accept(&TokenKind::LBracket) {
            let index = self.parse_expr()?;
            self.expect(TokenKind::RBracket)?;
            return Ok(FlowTarget::IndexAssign {
                target: name,
                index: Box::new(index),
            });
        }
        Ok(FlowTarget::Assign(name))
    }

    /// `AllocStmt ::= "alloc" IDENT "[" Expr "]" "in" "@data"`
    fn parse_alloc(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::Alloc)?;
        let name = self.expect_ident()?;
        self.expect(TokenKind::LBracket)?;
        let size = self.parse_expr()?;
        self.expect(TokenKind::RBracket)?;
        self.expect(TokenKind::In)?;
        let diyar_span = self.span();
        let realm = self.expect_realm()?;
        if realm != Realm::Data {
            return Err(self.error_at(
                diyar_span,
                "'alloc' yalnizca '@data' diyarina yapilabilir",
            ));
        }
        Ok(Stmt::Alloc { name, size, realm })
    }

    /// `LoopStmt ::= "loop" Expr "=>" StmtList "[:" "end" ":]"`
    fn parse_loop(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::Loop)?;
        let condition = self.parse_expr()?;
        self.expect(TokenKind::FatArrow)?;
        let body = self.parse_stmt_list()?;
        self.expect_block_end()?;
        Ok(Stmt::Loop { condition, body })
    }

    /// `GuardStmt ::= "guard" Expr "else" "=>" StmtList "[:" "end" ":]"`
    fn parse_guard(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::Guard)?;
        let condition = self.parse_expr()?;
        self.expect(TokenKind::Else)?;
        self.expect(TokenKind::FatArrow)?;
        let else_body = self.parse_stmt_list()?;
        self.expect_block_end()?;
        Ok(Stmt::Guard {
            condition,
            else_body,
        })
    }

    /// `YieldStmt ::= "yield" "(" ExprList ")"`
    ///
    /// Donanımsal pencere `Y0..Y7` olduğu için liste 8 elemanı aşamaz.
    fn parse_yield(&mut self) -> Result<Stmt, ParseError> {
        let yield_span = self.span();
        self.expect(TokenKind::Yield)?;
        self.expect(TokenKind::LParen)?;
        let mut liste = Vec::new();
        if !self.check(&TokenKind::RParen) {
            loop {
                liste.push(self.parse_expr()?);
                if !self.accept(&TokenKind::Comma) {
                    break;
                }
            }
        }
        self.expect(TokenKind::RParen)?;
        if liste.len() > PENCERE_BOYU {
            return Err(self.error_at(yield_span, YIELD_SINIRI_ILETISI));
        }
        Ok(Stmt::Yield(liste))
    }

    /// `PanicStmt ::= "panic" "(" STRING ")"`
    fn parse_panic(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::Panic)?;
        self.expect(TokenKind::LParen)?;
        let mesaj = self.expect_string()?;
        self.expect(TokenKind::RParen)?;
        Ok(Stmt::Panic(mesaj))
    }

    // --- İfadeler ------------------------------------------------------------

    /// `Expr ::= CastExpr`
    pub fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.parse_cast()
    }

    /// `CastExpr ::= LogicalOr ("as" Type)*`
    fn parse_cast(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_bit_or()?;
        while self.accept(&TokenKind::As) {
            let target_type = self.expect_type()?;
            expr = Expr::Cast {
                expr: Box::new(expr),
                target_type,
            };
        }
        Ok(expr)
    }

    /// `LogicalOr ::= BitXor ("|" BitXor)*`
    fn parse_bit_or(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_bit_xor()?;
        while self.accept(&TokenKind::Pipe) {
            let right = self.parse_bit_xor()?;
            left = ikili(BinaryOp::BitOr, left, right);
        }
        Ok(left)
    }

    /// `BitXor ::= LogicalAnd ("^" LogicalAnd)*` — EBNF'e eklenen düzey.
    fn parse_bit_xor(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_bit_and()?;
        while self.accept(&TokenKind::Caret) {
            let right = self.parse_bit_and()?;
            left = ikili(BinaryOp::BitXor, left, right);
        }
        Ok(left)
    }

    /// `LogicalAnd ::= Equality ("&" Equality)*`
    fn parse_bit_and(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_equality()?;
        while self.accept(&TokenKind::Amp) {
            let right = self.parse_equality()?;
            left = ikili(BinaryOp::BitAnd, left, right);
        }
        Ok(left)
    }

    /// `Equality ::= Relational (("==" | "!=") Relational)*`
    fn parse_equality(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_relational()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::EqEq => BinaryOp::Eq,
                TokenKind::NotEq => BinaryOp::Neq,
                _ => return Ok(left),
            };
            self.advance();
            let right = self.parse_relational()?;
            left = ikili(op, left, right);
        }
    }

    /// `Relational ::= Shift (("<" | "<=" | ">" | ">=") Shift)*`
    fn parse_relational(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_shift()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Lt => BinaryOp::Lt,
                TokenKind::Lte => BinaryOp::Lte,
                TokenKind::Gt => BinaryOp::Gt,
                TokenKind::Gte => BinaryOp::Gte,
                _ => return Ok(left),
            };
            self.advance();
            let right = self.parse_shift()?;
            left = ikili(op, left, right);
        }
    }

    /// `Shift ::= Additive (("<<" | ">>") Additive)*`
    fn parse_shift(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_additive()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Shl => BinaryOp::Shl,
                TokenKind::Shr => BinaryOp::Shr,
                _ => return Ok(left),
            };
            self.advance();
            let right = self.parse_additive()?;
            left = ikili(op, left, right);
        }
    }

    /// `Additive ::= Multiplicative (("+" | "-") Multiplicative)*`
    fn parse_additive(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => return Ok(left),
            };
            self.advance();
            let right = self.parse_multiplicative()?;
            left = ikili(op, left, right);
        }
    }

    /// `Multiplicative ::= Unary (("*" | "/" | "%") Unary)*`
    fn parse_multiplicative(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                TokenKind::Percent => BinaryOp::Mod,
                _ => return Ok(left),
            };
            self.advance();
            let right = self.parse_unary()?;
            left = ikili(op, left, right);
        }
    }

    /// `Unary ::= ("-" | "~") Unary | Primary`
    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        let op = match self.peek_kind() {
            TokenKind::Minus => UnaryOp::Neg,
            TokenKind::Tilde => UnaryOp::Not,
            _ => return self.parse_primary(),
        };
        self.advance();
        let expr = self.parse_unary()?;
        Ok(Expr::Unary {
            op,
            expr: Box::new(expr),
        })
    }

    /// `Primary ::= INT | GLYPH | STRING | IDENT | CallExpr | IndexExpr | RealmExpr | "(" Expr ")"`
    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        let jeton = self.advance();
        match jeton.kind {
            TokenKind::LitInt(deger) => Ok(Expr::LiteralInt(deger)),
            TokenKind::LitGlyph(deger) => Ok(Expr::LiteralGlyph(deger)),
            TokenKind::LitPack(metin) => Ok(Expr::LiteralPack(metin)),
            TokenKind::Ident(ad) => self.parse_ident_tail(ad),
            TokenKind::RealmData => self.parse_realm_access(Realm::Data),
            TokenKind::RealmCode => self.parse_realm_access(Realm::Code),
            TokenKind::RealmIo => self.parse_realm_access(Realm::Io),
            TokenKind::LParen => {
                let expr = self.parse_expr()?;
                self.expect(TokenKind::RParen)?;
                Ok(expr)
            }
            baska => Err(self.error_at(
                jeton.span,
                format!("Beklenmeyen sembol: {}", baska.adi()),
            )),
        }
    }

    /// Tanımlayıcıdan sonra çağrı, indeksleme veya sade değişken.
    fn parse_ident_tail(&mut self, ad: String) -> Result<Expr, ParseError> {
        if self.accept(&TokenKind::LParen) {
            let mut args = Vec::new();
            if !self.check(&TokenKind::RParen) {
                loop {
                    args.push(self.parse_expr()?);
                    if !self.accept(&TokenKind::Comma) {
                        break;
                    }
                }
            }
            self.expect(TokenKind::RParen)?;
            return Ok(Expr::Call { callee: ad, args });
        }
        if self.accept(&TokenKind::LBracket) {
            let index = self.parse_expr()?;
            self.expect(TokenKind::RBracket)?;
            return Ok(Expr::Index {
                target: ad,
                index: Box::new(index),
            });
        }
        Ok(Expr::Identifier(ad))
    }

    /// `RealmExpr ::= ("@data" | "@code" | "@io") "[" Expr "]"`
    fn parse_realm_access(&mut self, realm: Realm) -> Result<Expr, ParseError> {
        self.expect(TokenKind::LBracket)?;
        let offset = self.parse_expr()?;
        self.expect(TokenKind::RBracket)?;
        Ok(Expr::RealmAccess {
            realm,
            offset: Box::new(offset),
        })
    }
}

fn ikili(op: BinaryOp, left: Expr, right: Expr) -> Expr {
    Expr::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::dil::lexer::Lexer;

    fn ayristir(kaynak: &str) -> Program {
        crate::dil::parse(kaynak, "test.flow").expect("ayristirma basarili")
    }

    fn hata(kaynak: &str) -> ParseError {
        crate::dil::parse(kaynak, "test.flow").expect_err("ayristirma basarisiz olmali")
    }

    /// Tek bir ifadeyi `entry` gövdesine sarıp geri çıkarır.
    fn ifade(kaynak: &str) -> Expr {
        let program = ayristir(&format!("entry t =>\n    {kaynak}\n[: end :]"));
        let Decl::Entry(giris) = &program.declarations[0] else {
            panic!("entry bekleniyordu");
        };
        match &giris.body[0] {
            Stmt::Expression(expr) => expr.clone(),
            baska => panic!("ifade deyimi bekleniyordu, bulunan: {baska:?}"),
        }
    }

    /// Tek bir deyimi `entry` gövdesinden çıkarır.
    fn deyim(kaynak: &str) -> Stmt {
        let program = ayristir(&format!("entry t =>\n    {kaynak}\n[: end :]"));
        let Decl::Entry(giris) = &program.declarations[0] else {
            panic!("entry bekleniyordu");
        };
        giris.body[0].clone()
    }

    fn ident(ad: &str) -> Expr {
        Expr::Identifier(ad.to_string())
    }

    fn ikili_ifade(op: BinaryOp, sol: Expr, sag: Expr) -> Expr {
        Expr::Binary {
            op,
            left: Box::new(sol),
            right: Box::new(sag),
        }
    }

    fn param(ad: &str, var_type: Type) -> Param {
        Param {
            name: ad.to_string(),
            var_type,
        }
    }

    // --- Şartnamedeki doğrulama programı --------------------------------------

    #[test]
    fn ornek_program_tam_agaci_kurar() {
        let program = ayristir(include_str!("../../ornekler/divmod.flow"));

        let beklenen = Program {
            declarations: vec![
                Decl::Flow(FlowDef {
                    name: "divmod".to_string(),
                    params: vec![param("num", Type::Cell), param("den", Type::Cell)],
                    returns: vec![param("q", Type::Cell), param("r", Type::Cell)],
                    body: vec![
                        Stmt::Guard {
                            condition: ikili_ifade(
                                BinaryOp::Neq,
                                ident("den"),
                                Expr::LiteralInt(0),
                            ),
                            else_body: vec![Stmt::Panic("zero division".to_string())],
                        },
                        Stmt::Yield(vec![
                            ikili_ifade(BinaryOp::Div, ident("num"), ident("den")),
                            ikili_ifade(BinaryOp::Mod, ident("num"), ident("den")),
                        ]),
                    ],
                }),
                Decl::Entry(EntryDef {
                    name: "main".to_string(),
                    body: vec![
                        Stmt::Alloc {
                            name: "buffer".to_string(),
                            size: Expr::LiteralInt(16),
                            realm: Realm::Data,
                        },
                        Stmt::FlowAssign {
                            expr: Expr::Call {
                                callee: "divmod".to_string(),
                                args: vec![Expr::LiteralInt(42), Expr::LiteralInt(5)],
                            },
                            target: FlowTarget::MultiDeclare(vec![
                                (Type::Cell, "quotient".to_string()),
                                (Type::Cell, "remainder".to_string()),
                            ]),
                        },
                        Stmt::IoOut {
                            reg: Expr::LiteralInt(0xFE00),
                            value: Expr::Cast {
                                expr: Box::new(ikili_ifade(
                                    BinaryOp::Add,
                                    Expr::LiteralGlyph(b'0'),
                                    ident("remainder"),
                                )),
                                target_type: Type::Glyph,
                            },
                        },
                        Stmt::Yield(vec![ident("quotient")]),
                    ],
                }),
            ],
        };

        assert_eq!(program, beklenen);
    }

    #[test]
    fn parser_dogrudan_da_kullanilabilir() {
        let kaynak = include_str!("../../ornekler/divmod.flow");
        let jetonlar = Lexer::new(kaynak, "divmod.flow").tokenize().unwrap();
        let dogrudan = Parser::new(jetonlar, "divmod.flow")
            .parse_program()
            .unwrap();
        assert_eq!(dogrudan, ayristir(kaynak));
    }

    // --- İfade öncelikleri -----------------------------------------------------

    #[test]
    fn carpma_toplamadan_once_baglanir() {
        assert_eq!(
            ifade("1 + 2 * 3"),
            ikili_ifade(
                BinaryOp::Add,
                Expr::LiteralInt(1),
                ikili_ifade(BinaryOp::Mul, Expr::LiteralInt(2), Expr::LiteralInt(3)),
            )
        );
        // Ayni duzeydeki isleçler soldan baglanir.
        assert_eq!(
            ifade("1 - 2 - 3"),
            ikili_ifade(
                BinaryOp::Sub,
                ikili_ifade(BinaryOp::Sub, Expr::LiteralInt(1), Expr::LiteralInt(2)),
                Expr::LiteralInt(3),
            )
        );
    }

    #[test]
    fn bitsel_oncelik_zinciri() {
        // '|' en gevsek, sonra '^', sonra '&'.
        assert_eq!(
            ifade("1 | 2 ^ 3 & 4"),
            ikili_ifade(
                BinaryOp::BitOr,
                Expr::LiteralInt(1),
                ikili_ifade(
                    BinaryOp::BitXor,
                    Expr::LiteralInt(2),
                    ikili_ifade(BinaryOp::BitAnd, Expr::LiteralInt(3), Expr::LiteralInt(4)),
                ),
            )
        );
    }

    #[test]
    fn karsilastirma_kaydirmadan_gevsek() {
        // '<<' '+' den gevsek, '<' den sikidir: a < (b << (c + d))
        assert_eq!(
            ifade("a < b << c + d"),
            ikili_ifade(
                BinaryOp::Lt,
                ident("a"),
                ikili_ifade(
                    BinaryOp::Shl,
                    ident("b"),
                    ikili_ifade(BinaryOp::Add, ident("c"), ident("d")),
                ),
            )
        );
        // Esitlik iliskiselden gevsektir: (a < b) == c
        assert_eq!(
            ifade("a < b == c"),
            ikili_ifade(
                BinaryOp::Eq,
                ikili_ifade(BinaryOp::Lt, ident("a"), ident("b")),
                ident("c"),
            )
        );
    }

    #[test]
    fn tekli_islecler() {
        assert_eq!(
            ifade("-x"),
            Expr::Unary {
                op: UnaryOp::Neg,
                expr: Box::new(ident("x")),
            }
        );
        assert_eq!(
            ifade("~ -x"),
            Expr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(ident("x")),
                }),
            }
        );
        // Tekli islec carpmadan sikidir: (-a) * b
        assert_eq!(
            ifade("-a * b"),
            ikili_ifade(
                BinaryOp::Mul,
                Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(ident("a")),
                },
                ident("b"),
            )
        );
    }

    #[test]
    fn cast_en_gevsek_ve_zincirlenebilir() {
        assert_eq!(
            ifade("a + b as cell as glyph"),
            Expr::Cast {
                expr: Box::new(Expr::Cast {
                    expr: Box::new(ikili_ifade(BinaryOp::Add, ident("a"), ident("b"))),
                    target_type: Type::Cell,
                }),
                target_type: Type::Glyph,
            }
        );
    }

    #[test]
    fn parantez_onceligi_bozar() {
        assert_eq!(
            ifade("(1 + 2) * 3"),
            ikili_ifade(
                BinaryOp::Mul,
                ikili_ifade(BinaryOp::Add, Expr::LiteralInt(1), Expr::LiteralInt(2)),
                Expr::LiteralInt(3),
            )
        );
    }

    #[test]
    fn cagri_indeksleme_ve_diyar_erisimi() {
        assert_eq!(
            ifade("topla(1, 2)"),
            Expr::Call {
                callee: "topla".to_string(),
                args: vec![Expr::LiteralInt(1), Expr::LiteralInt(2)],
            }
        );
        assert_eq!(
            ifade("bos()"),
            Expr::Call {
                callee: "bos".to_string(),
                args: vec![],
            }
        );
        assert_eq!(
            ifade("buf[i + 1]"),
            Expr::Index {
                target: "buf".to_string(),
                index: Box::new(ikili_ifade(BinaryOp::Add, ident("i"), Expr::LiteralInt(1))),
            }
        );
        assert_eq!(
            ifade("@code[0x40]"),
            Expr::RealmAccess {
                realm: Realm::Code,
                offset: Box::new(Expr::LiteralInt(0x40)),
            }
        );
    }

    // --- Deyimler --------------------------------------------------------------

    #[test]
    fn dort_akis_hedefi() {
        assert_eq!(
            deyim("0 ~> cell x"),
            Stmt::FlowAssign {
                expr: Expr::LiteralInt(0),
                target: FlowTarget::Declare {
                    var_type: Type::Cell,
                    name: "x".to_string(),
                },
            }
        );
        assert_eq!(
            deyim("x + 1 ~> x"),
            Stmt::FlowAssign {
                expr: ikili_ifade(BinaryOp::Add, ident("x"), Expr::LiteralInt(1)),
                target: FlowTarget::Assign("x".to_string()),
            }
        );
        assert_eq!(
            deyim("val ~> buf[i]"),
            Stmt::FlowAssign {
                expr: ident("val"),
                target: FlowTarget::IndexAssign {
                    target: "buf".to_string(),
                    index: Box::new(ident("i")),
                },
            }
        );
        assert_eq!(
            deyim("f() ~> (cell a, glyph b)"),
            Stmt::FlowAssign {
                expr: Expr::Call {
                    callee: "f".to_string(),
                    args: vec![],
                },
                target: FlowTarget::MultiDeclare(vec![
                    (Type::Cell, "a".to_string()),
                    (Type::Glyph, "b".to_string()),
                ]),
            }
        );
    }

    #[test]
    fn dongu_deyimi() {
        assert_eq!(
            deyim("loop i < 10 =>\n        i + 1 ~> i\n    [: end :]"),
            Stmt::Loop {
                condition: ikili_ifade(BinaryOp::Lt, ident("i"), Expr::LiteralInt(10)),
                body: vec![Stmt::FlowAssign {
                    expr: ikili_ifade(BinaryOp::Add, ident("i"), Expr::LiteralInt(1)),
                    target: FlowTarget::Assign("i".to_string()),
                }],
            }
        );
    }

    #[test]
    fn io_cikis_deyimi() {
        assert_eq!(
            deyim("@io[0xFE00] <~ 'A'"),
            Stmt::IoOut {
                reg: Expr::LiteralInt(0xFE00),
                value: Expr::LiteralGlyph(b'A'),
            }
        );
    }

    #[test]
    fn bos_parametre_ve_donus_listesi() {
        let program = ayristir("flow bos() =>\n[: end :]");
        let Decl::Flow(akis) = &program.declarations[0] else {
            panic!("flow bekleniyordu");
        };
        assert!(akis.params.is_empty());
        assert!(akis.returns.is_empty());
        assert!(akis.body.is_empty());
    }

    // --- Mimari kısıt denetimleri ----------------------------------------------

    #[test]
    fn yield_sekiz_elemani_asamaz() {
        // 8 eleman sinirdadir ve kabul edilir.
        let sekiz = deyim("yield (1, 2, 3, 4, 5, 6, 7, 8)");
        assert!(matches!(sekiz, Stmt::Yield(ref liste) if liste.len() == 8));

        let h = hata("entry t =>\n    yield (1, 2, 3, 4, 5, 6, 7, 8, 9)\n[: end :]");
        assert_eq!(h.mesaj, "Hardware stack window limits maximum yield to 8 cells");
        assert_eq!(h.satir, 2, "hata 'yield' anahtar kelimesini gostermeli");
        assert_eq!(h.sutun, 5);
    }

    #[test]
    fn alloc_yalnizca_data_diyarina() {
        assert_eq!(
            deyim("alloc buf[10] in @data"),
            Stmt::Alloc {
                name: "buf".to_string(),
                size: Expr::LiteralInt(10),
                realm: Realm::Data,
            }
        );
        for diyar in ["@code", "@io"] {
            let h = hata(&format!("entry t =>\n    alloc buf[10] in {diyar}\n[: end :]"));
            assert!(
                h.mesaj.contains("yalnizca '@data' diyarina"),
                "bulunan: {}",
                h.mesaj
            );
        }
    }

    #[test]
    fn io_oku_yalnizca_io_diyarina_yazar() {
        let h = hata("entry t =>\n    @data[0] <~ 5\n[: end :]");
        assert!(h.mesaj.contains("'@io[...]'"), "bulunan: {}", h.mesaj);
    }

    // --- Hata raporlama ---------------------------------------------------------

    #[test]
    fn hata_bicimi_dosya_satir_sutun() {
        let h = crate::dil::parse("flow ana(cell x) =>\n    yield 1\n[: end :]", "dosya.flow")
            .expect_err("parantez eksik");
        assert_eq!(h.dosya, "dosya.flow");
        assert_eq!(h.satir, 2);
        assert_eq!(h.sutun, 11);
        assert_eq!(
            h.to_string(),
            "dosya.flow:2:11: '(' bekleniyordu, tamsayi sabiti 1 bulundu"
        );
    }

    #[test]
    fn eksik_blok_sonu_bildirilir() {
        let h = hata("entry t =>\n    yield ()\n");
        assert!(h.mesaj.contains("'[:' bekleniyordu"), "bulunan: {}", h.mesaj);
    }

    #[test]
    fn bilinmeyen_bildirim_reddedilir() {
        let h = hata("cell x\n");
        assert!(
            h.mesaj.contains("'flow', 'entry', 'kesme' veya 'include' bekleniyordu"),
            "bulunan: {}",
            h.mesaj
        );
    }
}
