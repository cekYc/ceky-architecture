//! Anlamsal çözümleme: sembol tablosu, tip denetimi ve donanım kısıtları.
//!
//! Ayrıştırma sonrası, kod üretiminden önce çalışır. Ürettiği [`Bilgi`] yapısı
//! kod üretecinin ihtiyaç duyduğu akış imzalarını ve giriş noktasını taşır.
//!
//! ## Tip kuralları
//!
//! Tamsayı benzeri tipler genişliklerine göre sıralanır:
//! `glyph` (7) < `half` (15) < `imm` (22) < `cell` (31). Dar bir tip geniş bir
//! yere yazılabilir (genişletme); ters yön `as` dönüşümü ister. `pack` ve
//! `fixed` bu sıralamanın dışındadır: yalnızca kendi türleriyle eşleşirler.
//!
//! Tamsayı sabitleri sığdıkları en dar tipi alır; böylece `65 ~> glyph c`
//! dönüşüm istemeden çalışır, `x ~> glyph c` (x `cell`) ise hata verir.
//!
//! ## Konum bilgisi hakkında
//!
//! Şartnamenin sabitlediği AST düğümleri konum (`Span`) alanı taşımaz. Bu
//! yüzden anlamsal hatalar satır/sütun yerine kapsayan bildirimin adıyla
//! raporlanır; biçim `dosya.flow: akis 'divmod': Undeclared identifier: 'x'`
//! olur. Kesin konum istenirse AST düğümlerine `Span` eklenmesi gerekir.

use std::collections::{HashMap, HashSet};

use super::ast::*;
use super::ParseError;
use crate::PENCERE_BOYU;

/// Şartnamenin birebir dayattığı çoklu bağlama sınırı iletisi.
pub const COKLU_BAGLAMA_ILETISI: &str =
    "Hardware stack window limits return bindings to 8 cells";

/// Bir akışın çağrı imzası.
#[derive(Debug, Clone, PartialEq)]
pub struct AkisImzasi {
    pub params: Vec<Type>,
    pub returns: Vec<Type>,
}

/// Derleyicinin kendi ürettiği, kaynakta tanımlanmayan akışlar.
///
/// `.flow` dilinde çalışma zamanında hesaplanan bir adrese dallanma yoktur:
/// `CAGIR`/`ATLA` hedefi komuta gömülü sabittir ve komut kümesinde yazmaç
/// dolaylı dal yoktur. Diskten yüklenen bir programı çağırabilmek için gereken
/// tek ilkel budur; kod üreteci bunu kendini yamalayan bir trambolinle
/// gerçekler (bkz. [`crate::dil::kod_uretec`]).
pub const GOMULU_KOD_CAGIR: &str = "kod_cagir";

/// Bir akışın kod adresini değer olarak veren gömülü akış.
///
/// Tek argümanı bir **akış adıdır**, ifade değildir: `akis_adresi(sayac)`.
/// Dilin başka hiçbir yerinde kod adresi bir değer değildir — `CAGIR`/`ATLA`
/// hedefi komuta gömülüdür. Görev girişi, geri çağırma ve atlama tablosu bunu
/// gerektirir; `kod_cagir` de zaten böyle bir adresi çalışma zamanında bekler.
pub const GOMULU_AKIS_ADRESI: &str = "akis_adresi";

/// Küresel kesme bayrağını (IE) açan gömülü akış.
///
/// `KES_AC`/`KES_KAP` komut kümesinde vardır ama `@io` haritasında karşılığı
/// yoktur: IE bir yazmaç değil, işlemcinin iç durumudur. Kesmeyi yazılımdan
/// açabilmenin başka yolu olmadığı için ikisi gömülü akış olarak sunuldu.
pub const GOMULU_KESME_AC: &str = "kesme_ac";
/// Küresel kesme bayrağını kapatan gömülü akış (kritik bölge).
pub const GOMULU_KESME_KAPAT: &str = "kesme_kapat";

/// Bir kesme yordamının ölçüm ve etiket adı.
pub fn kesme_adi(vektor: u32) -> String {
    format!("kesme_{vektor}")
}

/// Gömülü akışların adı ve imzası.
pub fn gomulu_akislar() -> Vec<(&'static str, AkisImzasi)> {
    let bos = || AkisImzasi {
        params: Vec::new(),
        returns: Vec::new(),
    };
    vec![
        (
            GOMULU_KOD_CAGIR,
            AkisImzasi {
                params: vec![Type::Cell],
                returns: Vec::new(),
            },
        ),
        (GOMULU_KESME_AC, bos()),
        (GOMULU_KESME_KAPAT, bos()),
        (
            GOMULU_AKIS_ADRESI,
            AkisImzasi {
                params: vec![Type::Cell],
                returns: vec![Type::Cell],
            },
        ),
    ]
}

/// Bir değişkenin nerede yaşadığı.
///
/// Donanım penceresi 8 yuvadır; `--taban-pencere` ile daralttığında bir akışın
/// bütün değişkenleri oraya sığmayabilir. Sığmadığında değişkenler donanımsal
/// dökülmeye terk edilmek yerine `@data` diyarındaki etkinleştirme
/// çerçevesine taşınır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Yerlesim {
    /// Donanım penceresinde, `cerceve` modelindeki bir `Yk` yuvasında.
    Pencere,
    /// `@data` çerçevesinde, taban + `ofset` adresinde (`ofset >= 1`).
    Cerceve(usize),
}

/// Bir akışın yerleşim planı için gereken ölçüler.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AkisOlcusu {
    /// Gövdedeki değişken bildirimi sayısı; iç bloklar dâhildir.
    ///
    /// Her bildirim yerine bir çerçeve yuvası ayrılır. Aynı bildirim döngü
    /// içinde tekrar çalışsa da tek yuva kullanır: her yineleme değeri tazeler.
    pub yerel: usize,
    /// Gövde başka bir akış çağırıyor mu.
    ///
    /// Çağrı varsa, pencerede kalan her değişken çağrılanın çerçevesinin
    /// altında canlı kalır ve zincir birikir; bu yüzden çağrı yapan akışların
    /// değişkenleri çerçeveye taşınır.
    pub cagri_var: bool,
    /// Gövdedeki en büyük çağrı argüman sayısı.
    ///
    /// Argümanlar değişkenlerin **üstüne** itilir; altı argümanlı bir çağrı
    /// altı yuva ister. Yerleşim planı bunu ifade payıyla birlikte hesaba
    /// katmazsa değişkenler sekizinci yuvanın ötesine düşer ve adreslenemez.
    pub azami_arguman: usize,
}

/// Gövdenin yerleşim ölçüsünü çıkarır.
pub fn akis_olcusu(govde: &[Stmt]) -> AkisOlcusu {
    let mut olcu = AkisOlcusu::default();
    olc_govde(govde, &mut olcu);
    olcu
}

fn olc_govde(govde: &[Stmt], olcu: &mut AkisOlcusu) {
    for deyim in govde {
        match deyim {
            Stmt::FlowAssign { expr, target } => {
                olc_ifade(expr, olcu);
                match target {
                    FlowTarget::Declare { .. } => olcu.yerel += 1,
                    FlowTarget::MultiDeclare(hedefler) => olcu.yerel += hedefler.len(),
                    FlowTarget::Assign(_) => {}
                    FlowTarget::IndexAssign { index, .. } => olc_ifade(index, olcu),
                }
            }
            Stmt::Alloc { size, .. } => {
                olcu.yerel += 1;
                olc_ifade(size, olcu);
            }
            Stmt::Loop { condition, body } => {
                olc_ifade(condition, olcu);
                olc_govde(body, olcu);
            }
            Stmt::Guard {
                condition,
                else_body,
            } => {
                olc_ifade(condition, olcu);
                olc_govde(else_body, olcu);
            }
            Stmt::IoOut { reg, value } => {
                olc_ifade(reg, olcu);
                olc_ifade(value, olcu);
            }
            Stmt::Yield(ifadeler) => {
                for ifade in ifadeler {
                    olc_ifade(ifade, olcu);
                }
            }
            Stmt::Expression(ifade) => olc_ifade(ifade, olcu),
            Stmt::Panic(_) => {}
        }
    }
}

fn olc_ifade(ifade: &Expr, olcu: &mut AkisOlcusu) {
    match ifade {
        Expr::Call { args, .. } => {
            olcu.cagri_var = true;
            olcu.azami_arguman = olcu.azami_arguman.max(args.len());
            for arg in args {
                olc_ifade(arg, olcu);
            }
        }
        Expr::Binary { left, right, .. } => {
            olc_ifade(left, olcu);
            olc_ifade(right, olcu);
        }
        Expr::Unary { expr, .. } | Expr::Cast { expr, .. } => olc_ifade(expr, olcu),
        Expr::Index { index, .. } => olc_ifade(index, olcu),
        Expr::RealmAccess { offset, .. } => olc_ifade(offset, olcu),
        Expr::LiteralInt(_)
        | Expr::LiteralGlyph(_)
        | Expr::LiteralPack(_)
        | Expr::Identifier(_) => {}
    }
}

/// Çözümleme sonucu; kod üreteci bunu girdi olarak alır.
#[derive(Debug, Clone, PartialEq)]
pub struct Bilgi {
    /// Akış adı → imzası.
    pub akislar: HashMap<String, AkisImzasi>,
    /// Akış/giriş adı → yerleşim planı için ölçüsü.
    pub olculer: HashMap<String, AkisOlcusu>,
    /// Programın tek giriş noktasının adı.
    pub giris: String,
}

/// Tamsayı benzeri tiplerin bit genişliği; `pack`/`fixed` için `None`.
pub fn genislik(tip: &Type) -> Option<u32> {
    Some(match tip {
        Type::Glyph => 7,
        Type::Half => 15,
        Type::Imm => 22,
        Type::Cell => 31,
        Type::Pack | Type::Fixed => return None,
    })
}

/// `kaynak` tipindeki bir değer `hedef` tipine dönüşüm olmadan yazılabilir mi?
pub fn atanabilir(kaynak: &Type, hedef: &Type) -> bool {
    if kaynak == hedef {
        return true;
    }
    match (genislik(kaynak), genislik(hedef)) {
        (Some(dar), Some(genis)) => dar <= genis,
        _ => false,
    }
}

/// İki işlenenin ortak tipi; uyumsuzlarsa `None`.
fn ortak_tip(sol: &Type, sag: &Type) -> Option<Type> {
    if sol == sag {
        return Some(sol.clone());
    }
    match (genislik(sol), genislik(sag)) {
        (Some(a), Some(b)) => Some(if a >= b { sol.clone() } else { sag.clone() }),
        _ => None,
    }
}

/// Tamsayı sabitinin sığdığı en dar tip.
fn sabit_tipi(deger: u32) -> Type {
    if deger <= 0x7F {
        Type::Glyph
    } else if deger <= 0x7FFF {
        Type::Half
    } else if deger <= 0x3F_FFFF {
        Type::Imm
    } else {
        Type::Cell
    }
}

fn tip_adi(tip: &Type) -> &'static str {
    match tip {
        Type::Cell => "cell",
        Type::Imm => "imm",
        Type::Half => "half",
        Type::Glyph => "glyph",
        Type::Pack => "pack",
        Type::Fixed => "fixed",
    }
}

/// Programı çözümler ve kod üretimi için gereken bilgiyi döndürür.
pub fn cozumle(program: &Program, dosya: &str) -> Result<Bilgi, ParseError> {
    Cozumleyici::yeni(dosya).calistir(program)
}

struct Cozumleyici<'a> {
    dosya: &'a str,
    akislar: HashMap<String, AkisImzasi>,
    /// İç içe kapsamlar; her biri ad → tip.
    kapsamlar: Vec<HashMap<String, Type>>,
    /// Hata iletilerinde kullanılan kapsayan bildirim.
    baglam: String,
    /// İçinde bulunulan akışın dönüş tipleri (`entry` için `None`).
    donusler: Option<Vec<Type>>,
    /// Denetlenen gövde bir kesme yordamına mı ait.
    kesme_icinde: bool,
}

impl<'a> Cozumleyici<'a> {
    fn yeni(dosya: &'a str) -> Self {
        Self {
            dosya,
            akislar: HashMap::new(),
            kapsamlar: Vec::new(),
            baglam: String::new(),
            donusler: None,
            kesme_icinde: false,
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

    fn calistir(mut self, program: &Program) -> Result<Bilgi, ParseError> {
        // 1) Imzalari topla: akislar birbirini ileriye dogru cagirabilsin.
        // Gomulu akislar once girer; ayni adi kaynakta tanimlamak asagidaki
        // yinelenen tanim denetimine takilir.
        for (ad, imza) in gomulu_akislar() {
            self.akislar.insert(ad.to_string(), imza);
        }
        let mut girisler = Vec::new();
        let mut vektorler = HashSet::new();
        for decl in &program.declarations {
            match decl {
                Decl::Flow(akis) => {
                    let imza = AkisImzasi {
                        params: akis.params.iter().map(|p| p.var_type.clone()).collect(),
                        returns: akis.returns.iter().map(|p| p.var_type.clone()).collect(),
                    };
                    if self.akislar.insert(akis.name.clone(), imza).is_some() {
                        self.baglam = format!("akis '{}'", akis.name);
                        return Err(self.hata("Duplicate flow definition"));
                    }
                }
                Decl::Entry(giris) => girisler.push(giris.name.clone()),
                Decl::Kesme(kesme) => {
                    if !vektorler.insert(kesme.vektor) {
                        self.baglam = kesme_adi(kesme.vektor);
                        return Err(self.hata("Duplicate interrupt vector"));
                    }
                }
            }
        }

        self.baglam = "program".to_string();
        let giris = match girisler.as_slice() {
            [ad] => ad.clone(),
            [] => return Err(self.hata("Program must declare exactly one entry")),
            _ => {
                return Err(self.hata(format!(
                    "Program must declare exactly one entry, found {}",
                    girisler.len()
                )))
            }
        };

        // 2) Govdeleri denetle.
        for decl in &program.declarations {
            match decl {
                Decl::Flow(akis) => self.akis_denetle(akis)?,
                Decl::Entry(g) => self.giris_denetle(g)?,
                Decl::Kesme(k) => self.kesme_denetle(k)?,
            }
        }

        let mut olculer = HashMap::new();
        for decl in &program.declarations {
            match decl {
                Decl::Flow(akis) => {
                    olculer.insert(akis.name.clone(), akis_olcusu(&akis.body));
                }
                Decl::Entry(g) => {
                    olculer.insert(g.name.clone(), akis_olcusu(&g.body));
                }
                Decl::Kesme(k) => {
                    olculer.insert(kesme_adi(k.vektor), akis_olcusu(&k.body));
                }
            }
        }

        Ok(Bilgi {
            akislar: self.akislar,
            olculer,
            giris,
        })
    }

    fn akis_denetle(&mut self, akis: &FlowDef) -> Result<(), ParseError> {
        self.baglam = format!("akis '{}'", akis.name);
        self.donusler = Some(akis.returns.iter().map(|p| p.var_type.clone()).collect());
        let mut kapsam = HashMap::new();
        for param in &akis.params {
            if kapsam
                .insert(param.name.clone(), param.var_type.clone())
                .is_some()
            {
                return Err(self.hata(format!("Duplicate parameter: '{}'", param.name)));
            }
        }
        self.kapsamlar = vec![kapsam];
        self.govde_denetle(&akis.body)?;

        // Donus bildiren bir akis, gövdesinin sonunda `yield` ile ayrilmali.
        if !akis.returns.is_empty() && !matches!(akis.body.last(), Some(Stmt::Yield(_))) {
            return Err(self.hata(
                "Flow with declared returns must end with a yield statement",
            ));
        }
        self.kapsamlar.clear();
        self.donusler = None;
        Ok(())
    }

    fn kesme_denetle(&mut self, kesme: &KesmeDef) -> Result<(), ParseError> {
        self.baglam = kesme_adi(kesme.vektor);
        self.donusler = None;
        self.kesme_icinde = true;
        self.kapsamlar = vec![HashMap::new()];
        let sonuc = self.govde_denetle(&kesme.body);
        self.kapsamlar.clear();
        self.kesme_icinde = false;
        sonuc
    }

    fn giris_denetle(&mut self, giris: &EntryDef) -> Result<(), ParseError> {
        self.baglam = format!("giris '{}'", giris.name);
        self.donusler = None;
        self.kapsamlar = vec![HashMap::new()];
        self.govde_denetle(&giris.body)?;
        self.kapsamlar.clear();
        Ok(())
    }

    fn govde_denetle(&mut self, govde: &[Stmt]) -> Result<(), ParseError> {
        for deyim in govde {
            self.deyim_denetle(deyim)?;
        }
        Ok(())
    }

    /// Yeni bir kapsamda gövde denetler; kapsam çıkışta atılır.
    fn kapsamli_govde(&mut self, govde: &[Stmt]) -> Result<(), ParseError> {
        self.kapsamlar.push(HashMap::new());
        let sonuc = self.govde_denetle(govde);
        self.kapsamlar.pop();
        sonuc
    }

    fn tanimla(&mut self, ad: &str, tip: Type) {
        self.kapsamlar
            .last_mut()
            .expect("en az bir kapsam acik")
            .insert(ad.to_string(), tip);
    }

    fn ara(&self, ad: &str) -> Option<&Type> {
        self.kapsamlar.iter().rev().find_map(|k| k.get(ad))
    }

    fn deyim_denetle(&mut self, deyim: &Stmt) -> Result<(), ParseError> {
        match deyim {
            Stmt::FlowAssign { expr, target } => self.akis_atamasi_denetle(expr, target),
            Stmt::IoOut { reg, value } => {
                // Diyar guvenligi: `<~` yalnizca `@io` hedefine yazar. Dilbilgisi
                // bunu zaten zorlar; burada okunan adres ifadesi de denetlenir.
                self.kod_diyarina_yazma_yok(reg)?;
                self.ifade_tipi(reg)?;
                self.ifade_tipi(value)?;
                Ok(())
            }
            Stmt::Alloc { name, size, realm } => {
                if *realm != Realm::Data {
                    return Err(self.hata("Only @data may be allocated into"));
                }
                self.ifade_tipi(size)?;
                self.tanimla(name, Type::Cell);
                Ok(())
            }
            Stmt::Loop { condition, body } => {
                self.ifade_tipi(condition)?;
                self.kapsamli_govde(body)
            }
            Stmt::Guard {
                condition,
                else_body,
            } => {
                self.ifade_tipi(condition)?;
                self.kapsamli_govde(else_body)
            }
            Stmt::Yield(ifadeler) => self.yield_denetle(ifadeler),
            Stmt::Expression(expr) => {
                self.ifade_tipi_esnek(expr)?;
                Ok(())
            }
            Stmt::Panic(_) => Ok(()),
        }
    }

    fn yield_denetle(&mut self, ifadeler: &[Expr]) -> Result<(), ParseError> {
        let mut tipler = Vec::with_capacity(ifadeler.len());
        for ifade in ifadeler {
            tipler.push(self.ifade_tipi(ifade)?);
        }
        if self.kesme_icinde {
            // `yield` DON uretir; kesme yordamindan cikis KDON'dur ve donus
            // yiginda bir adres yoktur.
            return Err(self.hata("Interrupt handler cannot yield"));
        }
        let Some(beklenen) = self.donusler.clone() else {
            // `entry` icinde `yield` programi sonlandirir; imza denetimi yok.
            return Ok(());
        };
        if beklenen.len() != tipler.len() {
            return Err(self.hata(format!(
                "Yield arity mismatch: flow returns {} value(s), yield gives {}",
                beklenen.len(),
                tipler.len()
            )));
        }
        for (i, (bulunan, hedef)) in tipler.iter().zip(&beklenen).enumerate() {
            if !atanabilir(bulunan, hedef) {
                return Err(self.hata(format!(
                    "Type mismatch in yield position {i}: '{}' is not assignable to '{}'",
                    tip_adi(bulunan),
                    tip_adi(hedef)
                )));
            }
        }
        Ok(())
    }

    fn akis_atamasi_denetle(&mut self, expr: &Expr, target: &FlowTarget) -> Result<(), ParseError> {
        match target {
            FlowTarget::Declare { var_type, name } => {
                let kaynak = self.ifade_tipi(expr)?;
                self.atama_uygun(&kaynak, var_type, name)?;
                self.tanimla(name, var_type.clone());
                Ok(())
            }
            FlowTarget::Assign(name) => {
                let kaynak = self.ifade_tipi(expr)?;
                let Some(hedef) = self.ara(name).cloned() else {
                    return Err(self.hata(format!("Undeclared identifier: '{name}'")));
                };
                self.atama_uygun(&kaynak, &hedef, name)
            }
            FlowTarget::IndexAssign { target, index } => {
                self.ifade_tipi(expr)?;
                self.ifade_tipi(index)?;
                if self.ara(target).is_none() {
                    return Err(self.hata(format!("Undeclared identifier: '{target}'")));
                }
                Ok(())
            }
            FlowTarget::MultiDeclare(hedefler) => {
                if hedefler.len() > PENCERE_BOYU {
                    return Err(self.hata(COKLU_BAGLAMA_ILETISI));
                }
                let donusler = self.cagri_donusleri(expr)?;
                if donusler.len() != hedefler.len() {
                    return Err(self.hata(format!(
                        "Return arity mismatch: call yields {} value(s), {} binding(s) given",
                        donusler.len(),
                        hedefler.len()
                    )));
                }
                for (donus, (tip, ad)) in donusler.iter().zip(hedefler) {
                    self.atama_uygun(donus, tip, ad)?;
                }
                for (tip, ad) in hedefler {
                    self.tanimla(ad, tip.clone());
                }
                Ok(())
            }
        }
    }

    fn atama_uygun(&self, kaynak: &Type, hedef: &Type, ad: &str) -> Result<(), ParseError> {
        if atanabilir(kaynak, hedef) {
            Ok(())
        } else {
            Err(self.hata(format!(
                "Type mismatch: '{}' is not assignable to '{}' ('{ad}'); an explicit 'as {}' is required",
                tip_adi(kaynak),
                tip_adi(hedef),
                tip_adi(hedef)
            )))
        }
    }

    /// Çoklu bağlamanın sağ tarafı bir akış çağrısı olmalıdır.
    fn cagri_donusleri(&mut self, expr: &Expr) -> Result<Vec<Type>, ParseError> {
        let Expr::Call { callee, args } = expr else {
            return Err(self.hata(
                "Multi-value binding requires a flow call on the right-hand side",
            ));
        };
        self.cagri_denetle(callee, args)
    }

    /// Çağrının argümanlarını denetler ve dönüş tiplerini verir.
    fn cagri_denetle(&mut self, callee: &str, args: &[Expr]) -> Result<Vec<Type>, ParseError> {
        let Some(imza) = self.akislar.get(callee).cloned() else {
            return Err(self.hata(format!("Undeclared flow: '{callee}'")));
        };
        if imza.params.len() != args.len() {
            return Err(self.hata(format!(
                "Call arity mismatch: '{callee}' takes {} argument(s), {} given",
                imza.params.len(),
                args.len()
            )));
        }
        for (i, (arg, beklenen)) in args.iter().zip(&imza.params).enumerate() {
            let bulunan = self.ifade_tipi(arg)?;
            if !atanabilir(&bulunan, beklenen) {
                return Err(self.hata(format!(
                    "Type mismatch in argument {i} of '{callee}': '{}' is not assignable to '{}'",
                    tip_adi(&bulunan),
                    tip_adi(beklenen)
                )));
            }
        }
        Ok(imza.returns)
    }

    /// Kod diyarına yazma girişimini engeller.
    fn kod_diyarina_yazma_yok(&self, expr: &Expr) -> Result<(), ParseError> {
        if let Expr::RealmAccess {
            realm: Realm::Code, ..
        } = expr
        {
            return Err(self.hata("Cannot write into the @code realm"));
        }
        Ok(())
    }

    /// Deyim konumundaki ifade sıfır veya daha çok değer üretebilir.
    fn ifade_tipi_esnek(&mut self, expr: &Expr) -> Result<Vec<Type>, ParseError> {
        if let Expr::Call { callee, args } = expr {
            return self.cagri_denetle(callee, args);
        }
        Ok(vec![self.ifade_tipi(expr)?])
    }

    /// İfade konumunda tam bir değer üretilmelidir.
    fn ifade_tipi(&mut self, expr: &Expr) -> Result<Type, ParseError> {
        match expr {
            Expr::LiteralInt(deger) => Ok(sabit_tipi(*deger)),
            Expr::LiteralGlyph(_) => Ok(Type::Glyph),
            Expr::LiteralPack(_) => Ok(Type::Pack),
            Expr::Identifier(ad) => match self.ara(ad) {
                Some(tip) => Ok(tip.clone()),
                None => Err(self.hata(format!("Undeclared identifier: '{ad}'"))),
            },
            Expr::Binary { op, left, right } => {
                let sol = self.ifade_tipi(left)?;
                let sag = self.ifade_tipi(right)?;
                let Some(ortak) = ortak_tip(&sol, &sag) else {
                    return Err(self.hata(format!(
                        "Type mismatch: '{}' and '{}' cannot be combined without an explicit 'as'",
                        tip_adi(&sol),
                        tip_adi(&sag)
                    )));
                };
                Ok(if karsilastirma_mi(op) {
                    // Karsilastirma 0/1 uretir.
                    Type::Cell
                } else {
                    ortak
                })
            }
            Expr::Unary { expr, .. } => self.ifade_tipi(expr),
            Expr::Cast { expr, target_type } => {
                self.ifade_tipi(expr)?;
                Ok(target_type.clone())
            }
            Expr::Call { callee, args } if callee == GOMULU_AKIS_ADRESI => {
                // Arguman bir degisken degil, bir akis adidir; kapsamda
                // aranmaz, imza tablosunda aranir.
                let [Expr::Identifier(ad)] = args.as_slice() else {
                    return Err(self.hata("akis_adresi takes a single flow name"));
                };
                if !self.akislar.contains_key(ad) {
                    return Err(self.hata(format!("Undeclared flow: '{ad}'")));
                }
                Ok(Type::Cell)
            }
            Expr::Call { callee, args } => {
                let donusler = self.cagri_denetle(callee, args)?;
                match donusler.len() {
                    1 => Ok(donusler[0].clone()),
                    n => Err(self.hata(format!(
                        "Flow '{callee}' yields {n} value(s); exactly one is required here"
                    ))),
                }
            }
            Expr::Index { target, index } => {
                self.ifade_tipi(index)?;
                if self.ara(target).is_none() {
                    return Err(self.hata(format!("Undeclared identifier: '{target}'")));
                }
                // Bellek hucreleri sozcuktur.
                Ok(Type::Cell)
            }
            Expr::RealmAccess { offset, .. } => {
                self.ifade_tipi(offset)?;
                Ok(Type::Cell)
            }
        }
    }
}

fn karsilastirma_mi(op: &BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Eq
            | BinaryOp::Neq
            | BinaryOp::Lt
            | BinaryOp::Lte
            | BinaryOp::Gt
            | BinaryOp::Gte
    )
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::dil::parse;

    fn coz(kaynak: &str) -> Result<Bilgi, ParseError> {
        let program = parse(kaynak, "test.flow").expect("ayristirma basarili");
        cozumle(&program, "test.flow")
    }

    fn hata(kaynak: &str) -> String {
        coz(kaynak).expect_err("anlamsal hata bekleniyordu").mesaj
    }

    #[test]
    fn gecerli_program_cozumlenir() {
        let bilgi = coz(include_str!("../../ornekler/tam_akis.flow")).unwrap();
        assert_eq!(bilgi.giris, "main");
        let imza = &bilgi.akislar["topla_ve_fark"];
        assert_eq!(imza.params, vec![Type::Cell, Type::Cell]);
        assert_eq!(imza.returns, vec![Type::Cell, Type::Cell]);
    }

    #[test]
    fn tanimsiz_degisken_yakalanir() {
        assert!(hata("entry m =>\n  x ~> cell y\n[: end :]").contains("Undeclared identifier: 'x'"));
        assert!(hata("entry m =>\n  1 ~> x\n[: end :]").contains("Undeclared identifier: 'x'"));
        assert!(hata("entry m =>\n  yok(1)\n[: end :]").contains("Undeclared flow: 'yok'"));
    }

    #[test]
    fn coklu_baglama_sekizi_asamaz() {
        // 9 donuslu bir akis + 9 baglama.
        let donus: Vec<String> = (0..9).map(|i| format!("cell r{i}")).collect();
        let deger: Vec<String> = (0..9).map(|i| i.to_string()).collect();
        let hedef: Vec<String> = (0..9).map(|i| format!("cell b{i}")).collect();
        let kaynak = format!(
            "flow f() -> ({}) =>\n  yield ({})\n[: end :]\nentry m =>\n  f() ~> ({})\n[: end :]",
            donus.join(", "),
            deger.join(", "),
            hedef.join(", ")
        );
        // Ayristirici zaten 9 elemanli `yield`i reddeder; burada baglama sinirini
        // dogrudan 8 donuslu bir akisla sinariz.
        assert!(parse(&kaynak, "t.flow").is_err());

        let donus8: Vec<String> = (0..8).map(|i| format!("cell r{i}")).collect();
        let deger8: Vec<String> = (0..8).map(|i| i.to_string()).collect();
        let hedef9: Vec<String> = (0..9).map(|i| format!("cell b{i}")).collect();
        let kaynak = format!(
            "flow f() -> ({}) =>\n  yield ({})\n[: end :]\nentry m =>\n  f() ~> ({})\n[: end :]",
            donus8.join(", "),
            deger8.join(", "),
            hedef9.join(", ")
        );
        assert_eq!(
            coz(&kaynak).expect_err("sinir asilmali").mesaj,
            format!("giris 'm': {COKLU_BAGLAMA_ILETISI}")
        );
    }

    #[test]
    fn daraltma_donusum_ister() {
        // cell -> glyph dogrudan yazilamaz.
        let h = hata("entry m =>\n  0x1FF ~> cell x\n  x ~> glyph c\n[: end :]");
        assert!(h.contains("Type mismatch"), "{h}");
        assert!(h.contains("as glyph"), "{h}");
        // `as` ile calisir.
        assert!(coz("entry m =>\n  0x1FF ~> cell x\n  x as glyph ~> glyph c\n[: end :]").is_ok());
        // Genisletme serbesttir.
        assert!(coz("entry m =>\n  'A' ~> cell x\n[: end :]").is_ok());
    }

    #[test]
    fn pack_ve_fixed_karistirilmaz() {
        let h = hata("entry m =>\n  \"AB\" ~> pack p\n  p + 1 ~> cell x\n[: end :]");
        assert!(h.contains("cannot be combined"), "{h}");
    }

    #[test]
    fn cagri_imzasi_denetlenir() {
        let temel = "flow f(cell a) -> (cell r) =>\n  yield (a)\n[: end :]\n";
        assert!(hata(&format!("{temel}entry m =>\n  f(1, 2) ~> cell x\n[: end :]"))
            .contains("Call arity mismatch"));
        assert!(hata(&format!(
            "{temel}entry m =>\n  f(1) ~> (cell a, cell b)\n[: end :]"
        ))
        .contains("Return arity mismatch"));
    }

    #[test]
    fn yield_imzayla_uyusmali() {
        assert!(hata("flow f() -> (cell a, cell b) =>\n  yield (1)\n[: end :]\nentry m =>\n[: end :]")
            .contains("Yield arity mismatch"));
        assert!(hata("flow f() -> (cell a) =>\n  1 ~> cell x\n[: end :]\nentry m =>\n[: end :]")
            .contains("must end with a yield"));
    }

    #[test]
    fn diyar_guvenligi() {
        // `alloc` yalnizca @data'ya; ayristirici da ayni kurali uygular.
        assert!(parse("entry m =>\n  alloc b[4] in @code\n[: end :]", "t.flow").is_err());
        // @code okunabilir.
        assert!(coz("entry m =>\n  @code[0] ~> cell x\n[: end :]").is_ok());
    }

    #[test]
    fn giris_sayisi_tam_bir_olmali() {
        assert!(hata("flow f() =>\n[: end :]").contains("exactly one entry"));
        assert!(
            hata("entry a =>\n[: end :]\nentry b =>\n[: end :]").contains("exactly one entry")
        );
    }

    #[test]
    fn ayni_isimli_akis_reddedilir() {
        assert!(
            hata("flow f() =>\n[: end :]\nflow f() =>\n[: end :]\nentry m =>\n[: end :]")
                .contains("Duplicate flow")
        );
    }

    #[test]
    fn kapsam_blok_cikisinda_kapanir() {
        // Dongu icinde tanimlanan degisken disarida gorunmez.
        let h = hata(
            "entry m =>\n  0 ~> cell i\n  loop i < 3 =>\n    1 ~> cell ic\n  [: end :]\n  ic ~> cell d\n[: end :]",
        );
        assert!(h.contains("Undeclared identifier: 'ic'"), "{h}");
    }
}
