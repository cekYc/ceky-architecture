//! AST'den `.ceky` montaj metni üreten arka yüz.
//!
//! ## Yığın disiplini
//!
//! Yazmaç tahsisi yoktur; her şey aktif pencere üzerinden yürür. Üreteç
//! soyut bir çerçeve tutar: [`Yuva`] listesi, en alttan en üste. Bir
//! değişkenin pencere ofseti `derinlik - 1 - indeks` ile bulunur.
//!
//! * Her ifade sonucunu `Y0` üzerinde bırakır ve derinliği bir artırır.
//! * `val ~> cell x`: değer hesaplanır, üstteki yuva `x` adını alır.
//! * `deger ~> x`: değer hesaplanır, `DEG Y0, Yk` ile eski yuvaya takas
//!   edilir, geçici `AT` ile atılır.
//! * Blok çıkışında (döngü/koruma gövdesi) o blokta açılan yerel değişkenler
//!   `AT` ile temizlenir; `yield` öncesinde tüm çerçeve temizlenir.
//!
//! ## Çağrı düzeni
//!
//! Argümanlar soldan sağa yığına itilir; `CAGIR` sonrası çağrılan akış
//! `yield` ile `m` değeri tepede bırakır ve kendi parametre/yerellerini
//! aradan çeker. Böylece çağıran, `k` argümanın yerinde `m` sonuç bulur.
//!
//! ## Donanım sınırı
//!
//! `Yk` alanı 3 bittir ve pencere 8 elemanlıdır: yalnızca en üstteki 8 yuva
//! adreslenebilir. Daha derin bir erişim gerekirse üreteç açık bir hata verir.

use super::anlamsal::Bilgi;
use super::ast::*;
use super::ParseError;
use crate::{KELIME_MASKESI, PENCERE_BOYU};

/// Dinamik tahsis arenasının başlangıç adresi (veri bölgesi).
pub const ARENA_BASLANGICI: u32 = 0x4000;
/// Üretilen veri bölümünün yerleştiği adres.
pub const VERI_TABANI: u32 = 0x0300;
/// Konsol çıkışı (UART TX) yazmacı.
const MMIO_TX: u32 = 0xFE00;
/// Çıkış yazmacı.
const MMIO_CIKIS: u32 = 0xFE04;

/// Çerçevedeki bir yuva.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Yuva {
    Degisken(String),
    Gecici,
}

/// Programın tamamı için `.ceky` montaj metni üretir.
pub fn uret(program: &Program, bilgi: &Bilgi, dosya: &str) -> Result<String, ParseError> {
    Uretec::yeni(bilgi, dosya).calistir(program)
}

struct Uretec<'a> {
    bilgi: &'a Bilgi,
    dosya: &'a str,
    kod: Vec<String>,
    veri: Vec<String>,
    cerceve: Vec<Yuva>,
    etiket_sayaci: usize,
    metin_sayaci: usize,
    baglam: String,
    /// Bir `flow` gövdesindeyiz (aksi hâlde `entry`).
    akis_icinde: bool,
}

impl<'a> Uretec<'a> {
    fn yeni(bilgi: &'a Bilgi, dosya: &'a str) -> Self {
        Self {
            bilgi,
            dosya,
            kod: Vec::new(),
            veri: Vec::new(),
            cerceve: Vec::new(),
            etiket_sayaci: 0,
            metin_sayaci: 0,
            baglam: String::new(),
            akis_icinde: false,
        }
    }

    fn hata(&self, mesaj: impl Into<String>) -> ParseError {
        ParseError {
            dosya: self.dosya.to_string(),
            satir: 0,
            sutun: 0,
            mesaj: format!("{}: {}", self.baglam, mesaj.into()),
        }
    }

    // --- Çıktı yardımcıları ---------------------------------------------------

    fn yaz(&mut self, satir: impl Into<String>) {
        self.kod.push(format!("    {}", satir.into()));
    }

    fn etiket(&mut self, ad: &str) {
        self.kod.push(format!("{ad}:"));
    }

    fn yorum(&mut self, metin: impl Into<String>) {
        self.kod.push(format!("    ; {}", metin.into()));
    }

    fn yeni_etiket(&mut self, onek: &str) -> String {
        self.etiket_sayaci += 1;
        format!("L{}_{onek}", self.etiket_sayaci)
    }

    // --- Çerçeve yardımcıları -------------------------------------------------

    fn it(&mut self, yuva: Yuva) {
        self.cerceve.push(yuva);
    }

    fn at_yuva(&mut self) {
        self.cerceve.pop();
    }

    fn derinlik(&self) -> usize {
        self.cerceve.len()
    }

    /// Değişkenin pencere ofseti; en üstteki tanım kazanır.
    fn ofset(&self, ad: &str) -> Option<usize> {
        self.cerceve
            .iter()
            .rposition(|y| matches!(y, Yuva::Degisken(v) if v == ad))
            .map(|indeks| self.derinlik() - 1 - indeks)
    }

    /// Ofseti `Yk` metnine çevirir; pencereye sığmıyorsa hata verir.
    fn yazmac(&self, ofset: usize) -> Result<String, ParseError> {
        if ofset >= PENCERE_BOYU {
            return Err(self.hata(format!(
                "Value lives {ofset} slots deep; the hardware window addresses only {PENCERE_BOYU}"
            )));
        }
        Ok(format!("Y{ofset}"))
    }

    fn degisken_yazmaci(&self, ad: &str) -> Result<String, ParseError> {
        let Some(ofset) = self.ofset(ad) else {
            return Err(self.hata(format!("Undeclared identifier: '{ad}'")));
        };
        self.yazmac(ofset)
    }

    // --- Program --------------------------------------------------------------

    fn calistir(mut self, program: &Program) -> Result<String, ParseError> {
        for decl in &program.declarations {
            if let Decl::Entry(giris) = decl {
                self.giris_uret(giris)?;
            }
        }
        for decl in &program.declarations {
            if let Decl::Flow(akis) = decl {
                self.akis_uret(akis)?;
            }
        }

        let mut cikti = String::new();
        cikti.push_str("; Bu dosya .flow kaynagindan uretildi.\n\n");
        cikti.push_str(".veri\n");
        cikti.push_str(&format!("    .adres 0x{VERI_TABANI:X}\n"));
        cikti.push_str("__arena_ptr:\n");
        cikti.push_str(&format!("    .kelime 0x{ARENA_BASLANGICI:X}\n"));
        for satir in &self.veri {
            cikti.push_str(satir);
            cikti.push('\n');
        }
        cikti.push_str("\n.kod\n");
        cikti.push_str(&format!("    .giris giris_{}\n", self.bilgi.giris));
        for satir in &self.kod {
            cikti.push_str(satir);
            cikti.push('\n');
        }
        Ok(cikti)
    }

    fn giris_uret(&mut self, giris: &EntryDef) -> Result<(), ParseError> {
        self.baglam = format!("giris '{}'", giris.name);
        self.akis_icinde = false;
        self.cerceve.clear();
        self.kod.push(String::new());
        self.etiket(&format!("giris_{}", giris.name));
        let devam = self.govde_uret(&giris.body)?;
        if devam {
            // Govde dusup gelirse programi durdur.
            self.yaz("DUR");
        }
        Ok(())
    }

    fn akis_uret(&mut self, akis: &FlowDef) -> Result<(), ParseError> {
        self.baglam = format!("akis '{}'", akis.name);
        self.akis_icinde = true;
        self.cerceve.clear();
        // Cagiran argumanlari soldan saga ittigi icin ilk parametre en alttadir.
        for param in &akis.params {
            self.it(Yuva::Degisken(param.name.clone()));
        }
        self.kod.push(String::new());
        self.etiket(&format!("akis_{}", akis.name));
        let devam = self.govde_uret(&akis.body)?;
        if devam {
            // Donus bildirmeyen akis: tum cerceveyi temizleyip don.
            self.cerceve_bosalt(0)?;
            self.yaz("DON");
        }
        Ok(())
    }

    /// Gövdeyi üretir; `false` dönerse akış bu noktada sonlanmıştır.
    fn govde_uret(&mut self, govde: &[Stmt]) -> Result<bool, ParseError> {
        for deyim in govde {
            if !self.deyim_uret(deyim)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Blok gövdesi: içinde açılan yerel değişkenler çıkışta temizlenir.
    fn blok_uret(&mut self, govde: &[Stmt]) -> Result<bool, ParseError> {
        let taban = self.derinlik();
        let devam = self.govde_uret(govde)?;
        if devam {
            self.cerceve_bosalt(taban)?;
        } else {
            // Akis sonlandi; kod uretmeden modeli geri al.
            self.cerceve.truncate(taban);
        }
        Ok(devam)
    }

    /// Çerçeveyi verilen derinliğe kadar `AT` ile boşaltır.
    fn cerceve_bosalt(&mut self, taban: usize) -> Result<(), ParseError> {
        while self.derinlik() > taban {
            self.yaz("AT");
            self.at_yuva();
        }
        Ok(())
    }

    // --- Deyimler --------------------------------------------------------------

    fn deyim_uret(&mut self, deyim: &Stmt) -> Result<bool, ParseError> {
        match deyim {
            Stmt::FlowAssign { expr, target } => {
                self.akis_atamasi(expr, target)?;
                Ok(true)
            }
            Stmt::IoOut { reg, value } => {
                self.yorum("@io[...] <~ ...");
                self.ifade(value)?;
                self.ifade(reg)?;
                self.yaz("YAZ Y1 -> [Y0 +0]");
                self.yaz("AT");
                self.at_yuva();
                self.yaz("AT");
                self.at_yuva();
                Ok(true)
            }
            Stmt::Alloc { name, size, .. } => {
                self.alloc_uret(name, size)?;
                Ok(true)
            }
            Stmt::Loop { condition, body } => {
                self.dongu_uret(condition, body)?;
                Ok(true)
            }
            Stmt::Guard {
                condition,
                else_body,
            } => {
                self.koruma_uret(condition, else_body)?;
                Ok(true)
            }
            Stmt::Yield(ifadeler) => {
                self.yield_uret(ifadeler)?;
                Ok(false)
            }
            Stmt::Expression(expr) => {
                let adet = self.ifade_esnek(expr)?;
                for _ in 0..adet {
                    self.yaz("AT");
                    self.at_yuva();
                }
                Ok(true)
            }
            Stmt::Panic(mesaj) => {
                self.panic_uret(mesaj)?;
                Ok(false)
            }
        }
    }

    fn akis_atamasi(&mut self, expr: &Expr, target: &FlowTarget) -> Result<(), ParseError> {
        match target {
            FlowTarget::Declare { name, .. } => {
                self.yorum(format!("... ~> {name}  (bildirim)"));
                self.ifade(expr)?;
                // Ustteki gecici artik degiskenin yuvasidir.
                self.cerceve.pop();
                self.it(Yuva::Degisken(name.clone()));
                Ok(())
            }
            FlowTarget::Assign(ad) => {
                self.yorum(format!("... ~> {ad}  (atama)"));
                self.ifade(expr)?;
                let yazmac = self.degisken_yazmaci(ad)?;
                self.yaz(format!("DEG Y0, {yazmac}"));
                self.yaz("AT");
                self.at_yuva();
                Ok(())
            }
            FlowTarget::IndexAssign { target, index } => {
                self.yorum(format!("... ~> {target}[...]"));
                self.ifade(expr)?;
                self.adres_hesapla(target, index)?;
                self.yaz("YAZ Y1 -> [Y0 +0]");
                self.yaz("AT");
                self.at_yuva();
                self.yaz("AT");
                self.at_yuva();
                Ok(())
            }
            FlowTarget::MultiDeclare(hedefler) => {
                let adlar: Vec<&str> = hedefler.iter().map(|(_, ad)| ad.as_str()).collect();
                self.yorum(format!("... ~> ({})", adlar.join(", ")));
                let adet = self.ifade_esnek(expr)?;
                if adet != hedefler.len() {
                    return Err(self.hata(format!(
                        "Return arity mismatch: {adet} value(s) produced, {} binding(s)",
                        hedefler.len()
                    )));
                }
                // Sonuclar en alttan en uste r0..r(m-1) sirasindadir.
                let taban = self.derinlik() - adet;
                for (i, (_, ad)) in hedefler.iter().enumerate() {
                    self.cerceve[taban + i] = Yuva::Degisken(ad.clone());
                }
                Ok(())
            }
        }
    }

    fn alloc_uret(&mut self, ad: &str, boyut: &Expr) -> Result<(), ParseError> {
        self.yorum(format!("alloc {ad}[...] in @data"));
        self.sabit_yukle(VERI_TABANI);
        self.yaz("AL [Y0 +0] -> PUSH");
        self.it(Yuva::Gecici);
        self.ifade(boyut)?;
        self.yaz("TOP Y1, Y0 -> Y0");
        let ptr = self.yazmac(2)?;
        self.yaz(format!("YAZ Y0 -> [{ptr} +0]"));
        self.yaz("AT");
        self.at_yuva();
        // Y0 = arena tabani, Y1 = isaretci adresi; tabani asagi indir.
        self.yaz("DEG Y0, Y1");
        self.yaz("AT");
        self.at_yuva();
        // Kalan yuva degiskenin kendisidir.
        self.cerceve.pop();
        self.it(Yuva::Degisken(ad.to_string()));
        Ok(())
    }

    fn dongu_uret(&mut self, kosul: &Expr, govde: &[Stmt]) -> Result<(), ParseError> {
        let bas = self.yeni_etiket("dongu_bas");
        let son = self.yeni_etiket("dongu_son");
        self.etiket(&bas);
        self.ifade(kosul)?;
        self.yaz(format!("SIFSA Y0, {son}"));
        self.yaz("AT");
        self.at_yuva();
        self.blok_uret(govde)?;
        self.yaz(format!("ATLA {bas}"));
        self.etiket(&son);
        // Cikis yolundaki `AT` ayni geciciyi atar; model zaten dusurulmustu.
        self.yaz("AT");
        Ok(())
    }

    fn koruma_uret(&mut self, kosul: &Expr, else_govdesi: &[Stmt]) -> Result<(), ParseError> {
        let aksi = self.yeni_etiket("koruma_aksi");
        let son = self.yeni_etiket("koruma_son");
        self.yorum("guard ... else");
        self.ifade(kosul)?;
        self.yaz(format!("SIFSA Y0, {aksi}"));
        self.yaz("AT");
        self.at_yuva();
        self.yaz(format!("ATLA {son}"));
        self.etiket(&aksi);
        // Aksi yol ayni geciciyi atar; model bu noktada zaten dusurulmustur.
        self.yaz("AT");
        self.blok_uret(else_govdesi)?;
        self.etiket(&son);
        Ok(())
    }

    fn yield_uret(&mut self, ifadeler: &[Expr]) -> Result<(), ParseError> {
        let temizlenecek = self.derinlik();
        self.yorum(format!("yield ({} deger)", ifadeler.len()));
        for ifade in ifadeler {
            self.ifade(ifade)?;
        }
        let m = ifadeler.len();
        if m + temizlenecek > PENCERE_BOYU {
            return Err(self.hata(format!(
                "Return needs {m} result(s) over {temizlenecek} frame slot(s); the hardware window holds only {PENCERE_BOYU}"
            )));
        }
        // Sonuclarin altindaki her yuvayi tepeye tasiyip at.
        for _ in 0..temizlenecek {
            for j in (1..=m).rev() {
                self.yaz(format!("DEG Y{j}, Y{}", j - 1));
            }
            self.yaz("AT");
        }
        self.cerceve.drain(0..temizlenecek);
        if self.akis_icinde {
            self.yaz("DON");
        } else {
            // `entry` icinde yield programi sonlandirir.
            self.yaz("DUR");
        }
        Ok(())
    }

    fn panic_uret(&mut self, mesaj: &str) -> Result<(), ParseError> {
        let etiket = format!("metin_{}", self.metin_sayaci);
        self.metin_sayaci += 1;
        self.veri.push(format!("{etiket}:"));
        self.veri
            .push(format!("    .metin \"{}\"", metin_kacisla(mesaj)));

        let bas = self.yeni_etiket("panik_bas");
        let son = self.yeni_etiket("panik_son");
        self.yorum(format!("panic(\"{mesaj}\")"));
        // Metin isaretcisi: etiket adresi 22-bit YUKLE alanina sigar.
        self.yaz(format!("YUKLE {etiket}"));
        self.it(Yuva::Gecici);

        self.etiket(&bas);
        self.yaz("AL [Y0 +0] -> PUSH");
        self.it(Yuva::Gecici);
        self.yaz(format!("SIFSA Y0, {son}"));
        self.sabit_yukle(MMIO_TX);
        self.yaz("YAZ Y1 -> [Y0 +0]");
        self.yaz("AT");
        self.at_yuva();
        self.yaz("AT");
        self.at_yuva();
        self.yaz("TOPLA_S Y0, 1");
        self.yaz(format!("ATLA {bas}"));

        self.etiket(&son);
        // Buraya sonlandiriciyla birlikte gelinir; model bir yuva geride.
        self.it(Yuva::Gecici);
        self.yaz("AT");
        self.at_yuva();
        self.yaz("AT");
        self.at_yuva();

        // Cikis kodu 1 ile sonlan.
        self.sabit_yukle(1);
        self.sabit_yukle(MMIO_CIKIS);
        self.yaz("YAZ Y1 -> [Y0 +0]");
        self.yaz("DUR");
        self.at_yuva();
        self.at_yuva();
        Ok(())
    }

    // --- İfadeler --------------------------------------------------------------

    /// Deyim konumundaki ifade; ürettiği değer sayısını döndürür.
    fn ifade_esnek(&mut self, expr: &Expr) -> Result<usize, ParseError> {
        if let Expr::Call { callee, args } = expr {
            return self.cagri_uret(callee, args);
        }
        self.ifade(expr)?;
        Ok(1)
    }

    /// İfadeyi hesaplar; sonuç `Y0`'da kalır, derinlik bir artar.
    fn ifade(&mut self, expr: &Expr) -> Result<(), ParseError> {
        match expr {
            Expr::LiteralInt(deger) => {
                self.sabit_yukle(*deger);
                Ok(())
            }
            Expr::LiteralGlyph(deger) => {
                self.sabit_yukle(*deger as u32);
                Ok(())
            }
            Expr::LiteralPack(metin) => {
                let paket = paketle(metin).ok_or_else(|| {
                    self.hata(format!(
                        "Pack literal must be at most 4 ASCII characters: \"{metin}\""
                    ))
                })?;
                self.sabit_yukle(paket);
                Ok(())
            }
            Expr::Identifier(ad) => {
                let yazmac = self.degisken_yazmaci(ad)?;
                self.yaz(format!("KOP {yazmac}"));
                self.it(Yuva::Gecici);
                Ok(())
            }
            Expr::Binary { op, left, right } => self.ikili_uret(op, left, right),
            Expr::Unary { op, expr } => {
                self.ifade(expr)?;
                match op {
                    UnaryOp::Not => self.yaz("DEGIL Y0 -> Y0"),
                    UnaryOp::Neg => {
                        self.sabit_yukle(0);
                        self.yaz("CIK Y0, Y1 -> Y1");
                        self.yaz("AT");
                        self.at_yuva();
                    }
                }
                Ok(())
            }
            Expr::Cast { expr, target_type } => {
                self.ifade(expr)?;
                if let Some(maske) = daraltma_maskesi(target_type) {
                    self.sabit_yukle(maske);
                    self.yaz("VE Y1, Y0 -> Y1");
                    self.yaz("AT");
                    self.at_yuva();
                }
                Ok(())
            }
            Expr::Call { callee, args } => {
                let adet = self.cagri_uret(callee, args)?;
                if adet != 1 {
                    return Err(self.hata(format!(
                        "Flow '{callee}' yields {adet} value(s); exactly one is required here"
                    )));
                }
                Ok(())
            }
            Expr::Index { target, index } => {
                self.adres_hesapla(target, index)?;
                self.yaz("AL [Y0 +0] -> Y0");
                Ok(())
            }
            Expr::RealmAccess { realm, offset } => {
                self.ifade(offset)?;
                if *realm == Realm::Code {
                    self.kod_biti_yukle();
                    self.yaz("VEY Y1, Y0 -> Y1");
                    self.yaz("AT");
                    self.at_yuva();
                }
                self.yaz("AL [Y0 +0] -> Y0");
                Ok(())
            }
        }
    }

    /// `target[index]` etkin adresini `Y0`'a koyar (derinlik +1).
    fn adres_hesapla(&mut self, target: &str, index: &Expr) -> Result<(), ParseError> {
        let yazmac = self.degisken_yazmaci(target)?;
        self.yaz(format!("KOP {yazmac}"));
        self.it(Yuva::Gecici);
        self.ifade(index)?;
        self.yaz("TOP Y1, Y0 -> Y1");
        self.yaz("AT");
        self.at_yuva();
        Ok(())
    }

    fn cagri_uret(&mut self, callee: &str, args: &[Expr]) -> Result<usize, ParseError> {
        let Some(imza) = self.bilgi.akislar.get(callee).cloned() else {
            return Err(self.hata(format!("Undeclared flow: '{callee}'")));
        };
        for arg in args {
            self.ifade(arg)?;
        }
        self.yaz(format!("CAGIR akis_{callee}"));
        for _ in args {
            self.at_yuva();
        }
        for _ in &imza.returns {
            self.it(Yuva::Gecici);
        }
        Ok(imza.returns.len())
    }

    fn ikili_uret(&mut self, op: &BinaryOp, sol: &Expr, sag: &Expr) -> Result<(), ParseError> {
        self.ifade(sol)?;
        self.ifade(sag)?;
        if let Some(mnemonik) = aritmetik_mnemonik(op) {
            self.yaz(format!("{mnemonik} Y1, Y0 -> Y1"));
            self.yaz("AT");
            self.at_yuva();
            return Ok(());
        }
        // Karsilastirma: KARS -1/0/1 uretir, dallanmayla 0/1'e cevrilir.
        self.yaz("KARS Y1, Y0 -> Y1");
        self.yaz("AT");
        self.at_yuva();
        let dogru = self.yeni_etiket("kars_dogru");
        let son = self.yeni_etiket("kars_son");
        for dal in dogru_dallari(op) {
            self.yaz(format!("{dal} Y0, {dogru}"));
        }
        self.yaz("AT");
        self.yaz("YUKLE 0");
        self.yaz(format!("ATLA {son}"));
        self.etiket(&dogru);
        self.yaz("AT");
        self.yaz("YUKLE 1");
        self.etiket(&son);
        Ok(())
    }

    // --- Sabitler ---------------------------------------------------------------

    /// 31-bit sabiti `Y0`'a iter (derinlik +1).
    ///
    /// `YUKLE` alanı 22-bit işaretlidir; büyük sabitler iki parça hâlinde
    /// kurulur.
    fn sabit_yukle(&mut self, deger: u32) {
        let deger = deger & KELIME_MASKESI;
        if deger <= 0x1F_FFFF {
            self.yaz(format!("YUKLE {deger}"));
            self.it(Yuva::Gecici);
            return;
        }
        let ust = deger >> 16;
        let alt = deger & 0xFFFF;
        self.yaz(format!("YUKLE {ust}"));
        self.it(Yuva::Gecici);
        self.yaz("YUKLE 16");
        self.it(Yuva::Gecici);
        self.yaz("SOL Y1, Y0 -> Y1");
        self.yaz("AT");
        self.at_yuva();
        self.yaz(format!("YUKLE {alt}"));
        self.it(Yuva::Gecici);
        self.yaz("VEY Y1, Y0 -> Y1");
        self.yaz("AT");
        self.at_yuva();
    }

    /// `1 << 30` (kod bölgesi biti) değerini iter.
    fn kod_biti_yukle(&mut self) {
        self.yaz("YUKLE 1");
        self.it(Yuva::Gecici);
        self.yaz("YUKLE 30");
        self.it(Yuva::Gecici);
        self.yaz("SOL Y1, Y0 -> Y1");
        self.yaz("AT");
        self.at_yuva();
    }
}

fn aritmetik_mnemonik(op: &BinaryOp) -> Option<&'static str> {
    Some(match op {
        BinaryOp::Add => "TOP",
        BinaryOp::Sub => "CIK",
        BinaryOp::Mul => "CRP",
        BinaryOp::Div => "BOL",
        BinaryOp::Mod => "KAL",
        BinaryOp::BitAnd => "VE",
        BinaryOp::BitOr => "VEY",
        BinaryOp::BitXor => "OZV",
        BinaryOp::Shl => "SOL",
        // Sozcukler isaretli oldugu icin sag kaydirma aritmetiktir.
        BinaryOp::Shr => "ASAG",
        _ => return None,
    })
}

/// Karşılaştırma doğruyken atlanacak dallanma komutları (`KARS` sonucuna göre).
fn dogru_dallari(op: &BinaryOp) -> Vec<&'static str> {
    match op {
        BinaryOp::Eq => vec!["SIFSA"],
        BinaryOp::Neq => vec!["DEGSA"],
        BinaryOp::Lt => vec!["NEGSA"],
        BinaryOp::Gt => vec!["POZSA"],
        BinaryOp::Lte => vec!["NEGSA", "SIFSA"],
        BinaryOp::Gte => vec!["POZSA", "SIFSA"],
        _ => Vec::new(),
    }
}

/// `as` dönüşümünün uygulayacağı daraltma maskesi; genişletme için `None`.
fn daraltma_maskesi(tip: &Type) -> Option<u32> {
    match tip {
        Type::Glyph => Some(0x7F),
        Type::Half => Some(0x7FFF),
        Type::Imm => Some(0x3F_FFFF),
        // cell, pack ve fixed 31 bitin tamamini kullanir.
        Type::Cell | Type::Pack | Type::Fixed => None,
    }
}

/// Metni tek sözcüğe paketler: en fazla 4 adet 7-bit ASCII karakter.
fn paketle(metin: &str) -> Option<u32> {
    if metin.len() > 4 || !metin.is_ascii() {
        return None;
    }
    let mut sozcuk = 0u32;
    let mut baytlar = [0u8; 4];
    for (hedef, kaynak) in baytlar.iter_mut().zip(metin.bytes()) {
        *hedef = kaynak & 0x7F;
    }
    for bayt in baytlar {
        sozcuk = (sozcuk << 7) | bayt as u32;
    }
    Some(sozcuk)
}

/// Metni `.metin` sabitine gömülebilecek biçimde kaçışlar.
fn metin_kacisla(metin: &str) -> String {
    let mut cikti = String::new();
    for harf in metin.chars() {
        match harf {
            '"' => cikti.push_str("\\\""),
            '\\' => cikti.push_str("\\\\"),
            '\n' => cikti.push_str("\\n"),
            '\t' => cikti.push_str("\\t"),
            '\r' => cikti.push_str("\\r"),
            baska if baska.is_ascii() && !baska.is_control() => cikti.push(baska),
            baska => cikti.push_str(&format!("\\x{:02X}", baska as u32 & 0x7F)),
        }
    }
    cikti
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::cevre::MMIO_KONSOL_YAZ;
    use crate::{CalismaDurumu, Cpu, TamponIo};

    /// `.flow` kaynağını montaj metnine derler.
    fn montaj(kaynak: &str) -> String {
        crate::dil::derle_metne(kaynak, "test.flow").expect("uretim basarili")
    }

    fn uretim_hatasi(kaynak: &str) -> String {
        crate::dil::derle_metne(kaynak, "test.flow")
            .expect_err("uretim basarisiz olmali")
            .mesaj
    }

    /// Kaynağı derleyip çalıştırır; (konsol çıktısı, çıkış kodu) döner.
    fn kos(kaynak: &str) -> (Vec<u8>, Option<u32>) {
        let asm = montaj(kaynak);
        let ikili = crate::derleyici::derle(&asm)
            .unwrap_or_else(|h| panic!("uretilen montaj derlenmeli: {h}\n--- montaj ---\n{asm}"));
        let mut cpu = Cpu::yeni();
        let io = TamponIo::yeni();
        let cikti = io.cikti_tutamaci();
        cpu.io_ayarla(Box::new(io));
        cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
        let durum = cpu
            .calistir(200_000)
            .unwrap_or_else(|t| panic!("tuzak: {t}\n--- montaj ---\n{asm}"));
        assert!(
            matches!(durum, CalismaDurumu::Durdu(_)),
            "program durmadi: {durum:?}\n--- montaj ---\n{asm}"
        );
        let baytlar = cikti.lock().unwrap().clone();
        (baytlar, cpu.cikis_kodu())
    }

    /// Tek bir değeri konsola basan iskelet program.
    fn tek_deger(govde: &str) -> String {
        format!("entry main =>\n{govde}\n    @io[0xFE04] <~ 0\n[: end :]")
    }

    // --- Şartnamedeki uçtan uca doğrulama --------------------------------------

    #[test]
    fn tam_akis_uctan_uca_calisir() {
        let (cikti, kod) = kos(include_str!("../../ornekler/tam_akis.flow"));
        assert_eq!(
            String::from_utf8_lossy(&cikti),
            "OK\n",
            "konsola OK basilmali"
        );
        assert_eq!(kod, Some(0), "cikis kodu 0 olmali");
    }

    #[test]
    fn uretilen_montaj_sokulup_yeniden_derlenebilir() {
        let asm = montaj(include_str!("../../ornekler/tam_akis.flow"));
        let ikili = crate::derleyici::derle(&asm).unwrap();
        // Sokum ciktisi ayni ikiliyi geri vermeli: uretilen kod gecerli montajdir.
        let geri: String = ikili
            .kod
            .iter()
            .map(|&k| format!("{}\n", crate::komut::sokum(k)))
            .collect();
        let yeniden = crate::derleyici::derle(&format!(".kod\n{geri}")).unwrap();
        assert_eq!(yeniden.kod, ikili.kod);
    }

    #[test]
    fn divmod_ornegi_de_derlenip_calisir() {
        // Cagri, koruma, panic, alloc ve MultiDeclare ayni programda.
        let (cikti, _) = kos(include_str!("../../ornekler/divmod.flow"));
        // 42 / 5 = 8 kalan 2 -> '0' + 2 = '2'
        assert_eq!(String::from_utf8_lossy(&cikti), "2");
    }

    // --- Kod üretimi ayrıntıları ------------------------------------------------

    #[test]
    fn arena_isaretcisi_uretilir() {
        let asm = montaj("entry main =>\n  alloc b[4] in @data\n[: end :]");
        assert!(asm.contains("__arena_ptr:"), "{asm}");
        assert!(asm.contains(".kelime 0x4000"), "{asm}");
        assert!(asm.contains(".giris giris_main"), "{asm}");
    }

    #[test]
    fn alloc_arenayi_ilerletir() {
        let (cikti, _) = kos(&tek_deger(
            "    alloc a[3] in @data\n    alloc b[5] in @data\n    @io[0xFE00] <~ (b - a) as glyph",
        ));
        // Ikinci tahsis, ilkinin boyutu kadar ileride baslamali.
        assert_eq!(cikti, vec![3]);
    }

    #[test]
    fn dizi_yazma_ve_okuma() {
        let (cikti, _) = kos(&tek_deger(
            "    alloc b[4] in @data\n    65 ~> b[2]\n    @io[0xFE00] <~ b[2] as glyph",
        ));
        assert_eq!(String::from_utf8_lossy(&cikti), "A");
    }

    #[test]
    fn dongu_ve_atama() {
        // 'A'..'E' bas.
        let (cikti, _) = kos(&tek_deger(
            "    65 ~> cell c\n    loop c < 70 =>\n        @io[0xFE00] <~ c as glyph\n        c + 1 ~> c\n    [: end :]",
        ));
        assert_eq!(String::from_utf8_lossy(&cikti), "ABCDE");
    }

    #[test]
    fn karsilastirma_islecleri() {
        // Her islec icin dogru/yanlis dallarini sina.
        let durumlar = [
            ("3 == 3", 1),
            ("3 == 4", 0),
            ("3 != 4", 1),
            ("3 < 4", 1),
            ("4 < 3", 0),
            ("3 <= 3", 1),
            ("4 <= 3", 0),
            ("4 > 3", 1),
            ("3 >= 4", 0),
            ("4 >= 4", 1),
        ];
        for (ifade, beklenen) in durumlar {
            let (cikti, _) = kos(&tek_deger(&format!(
                "    @io[0xFE00] <~ ({ifade}) as glyph"
            )));
            assert_eq!(cikti, vec![beklenen], "ifade: {ifade}");
        }
    }

    #[test]
    fn aritmetik_ve_bitsel_islecler() {
        let durumlar = [
            ("7 + 3", 10),
            ("7 - 3", 4),
            ("7 * 3", 21),
            ("7 / 3", 2),
            ("7 % 3", 1),
            ("12 & 10", 8),
            ("12 | 10", 14),
            ("12 ^ 10", 6),
            ("3 << 2", 12),
            ("12 >> 2", 3),
            ("-3 + 5", 2),
            ("~0 & 15", 15),
        ];
        for (ifade, beklenen) in durumlar {
            let (cikti, _) = kos(&tek_deger(&format!(
                "    @io[0xFE00] <~ ({ifade}) as glyph"
            )));
            assert_eq!(cikti, vec![beklenen], "ifade: {ifade}");
        }
    }

    #[test]
    fn buyuk_sabit_iki_parcada_kurulur() {
        // 0x7FFFFFFF, 22-bit YUKLE alanina sigmaz; ust/alt parcalarla kurulur.
        let asm = montaj(&tek_deger("    0x7FFFFFFF ~> cell x\n    @io[0xFE00] <~ x as glyph"));
        assert!(asm.contains("SOL Y1, Y0 -> Y1"), "{asm}");
        let (cikti, _) = kos(&tek_deger(
            "    0x7FFFFFFF ~> cell x\n    @io[0xFE00] <~ x as glyph",
        ));
        assert_eq!(cikti, vec![0x7F], "alt 7 bit maskelenmis olmali");
    }

    #[test]
    fn cagri_ve_coklu_donus() {
        let kaynak = "flow ikile(cell x) -> (cell a, cell b) =>\n    yield (x, x + x)\n[: end :]\n\
                      entry main =>\n    ikile(20) ~> (cell p, cell q)\n    \
                      @io[0xFE00] <~ p as glyph\n    @io[0xFE00] <~ q as glyph\n    \
                      @io[0xFE04] <~ 0\n[: end :]";
        let (cikti, kod) = kos(kaynak);
        assert_eq!(cikti, vec![20, 40]);
        assert_eq!(kod, Some(0));
    }

    #[test]
    fn tek_donuslu_cagri_ifade_icinde() {
        let kaynak = "flow kare(cell x) -> (cell r) =>\n    yield (x * x)\n[: end :]\n\
                      entry main =>\n    @io[0xFE00] <~ (kare(6) + 1) as glyph\n    \
                      @io[0xFE04] <~ 0\n[: end :]";
        let (cikti, _) = kos(kaynak);
        assert_eq!(cikti, vec![37]);
    }

    #[test]
    fn ic_ice_cagri_yigini_dengeler() {
        let kaynak = "flow art(cell x) -> (cell r) =>\n    yield (x + 1)\n[: end :]\n\
                      entry main =>\n    @io[0xFE00] <~ art(art(art(60))) as glyph\n    \
                      @io[0xFE04] <~ 0\n[: end :]";
        let (cikti, _) = kos(kaynak);
        assert_eq!(cikti, vec![63]);
    }

    #[test]
    fn panic_mesaji_basar_ve_bir_ile_cikar() {
        let kaynak = "entry main =>\n    guard 0 != 0 else =>\n        panic(\"AY\")\n    [: end :]\n    @io[0xFE04] <~ 0\n[: end :]";
        let (cikti, kod) = kos(kaynak);
        assert_eq!(String::from_utf8_lossy(&cikti), "AY");
        assert_eq!(kod, Some(1), "panic cikis kodu 1 uretmeli");
    }

    #[test]
    fn koruma_saglaninca_devam_eder() {
        let kaynak = "entry main =>\n    guard 1 == 1 else =>\n        panic(\"X\")\n    [: end :]\n    @io[0xFE00] <~ 66 as glyph\n    @io[0xFE04] <~ 0\n[: end :]";
        let (cikti, kod) = kos(kaynak);
        assert_eq!(String::from_utf8_lossy(&cikti), "B");
        assert_eq!(kod, Some(0));
    }

    #[test]
    fn diyar_okumalari() {
        // @data ve @code okunabilir; @io yazmaci okunur.
        let (cikti, _) = kos(&tek_deger(
            "    alloc b[2] in @data\n    70 ~> b[0]\n    @io[0xFE00] <~ @data[b] as glyph",
        ));
        assert_eq!(String::from_utf8_lossy(&cikti), "F");

        let asm = montaj(&tek_deger("    @code[0] ~> cell x"));
        assert!(asm.contains("YUKLE 30"), "kod biti uretilmeli:\n{asm}");
    }

    #[test]
    fn pack_sabiti_sozcuge_paketlenir() {
        // Dort adet 7-bit ASCII, en soldaki en anlamli bitlerde.
        let beklenen =
            ((((b'A' as u32) << 7 | b'B' as u32) << 7) | b'C' as u32) << 7 | b'D' as u32;
        assert_eq!(paketle("ABCD"), Some(beklenen));
        assert_eq!(paketle("A"), Some((b'A' as u32) << 21));
        assert!(paketle("ABCDE").is_none(), "dort karakterden uzun");
        let h = uretim_hatasi(&tek_deger("    \"ABCDE\" ~> pack p"));
        assert!(h.contains("at most 4 ASCII characters"), "{h}");
    }

    #[test]
    fn pencere_derinligi_asilinca_hata_verilir() {
        // Dokuz yerel degisken: dokuzuncusu artik adreslenemez.
        let mut govde = String::new();
        for i in 0..9 {
            govde.push_str(&format!("    {i} ~> cell v{i}\n"));
        }
        govde.push_str("    @io[0xFE00] <~ v0 as glyph\n");
        let h = uretim_hatasi(&format!("entry main =>\n{govde}[: end :]"));
        assert!(h.contains("hardware window addresses only"), "{h}");
    }

    #[test]
    fn yield_cerceveyi_temizler() {
        // Dört parametre + iki sonuç sekiz yuvaya sigar.
        let kaynak = "flow d(cell a, cell b, cell c, cell d) -> (cell x, cell y) =>\n    \
                      yield (a + d, b + c)\n[: end :]\n\
                      entry main =>\n    d(1, 2, 3, 4) ~> (cell p, cell q)\n    \
                      @io[0xFE00] <~ p as glyph\n    @io[0xFE00] <~ q as glyph\n    \
                      @io[0xFE04] <~ 0\n[: end :]";
        let (cikti, _) = kos(kaynak);
        assert_eq!(cikti, vec![5, 5]);
    }

    #[test]
    fn mmio_yazmac_sabiti_dogru() {
        // Uretilen kod gercekten UART_TX adresini kullaniyor.
        let asm = montaj(&tek_deger("    @io[0xFE00] <~ 65"));
        assert!(asm.contains(&format!("YUKLE {MMIO_KONSOL_YAZ}")), "{asm}");
    }
}
