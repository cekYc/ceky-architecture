//! AST'den `.ceky` montaj metni üreten arka yüz.
//!
//! Üreteç önce komutları ara temsil olarak ([`KomutTaslagi`]) biriktirir,
//! ardından [`super::eniyileme`] geçişinden geçirip metne dönüştürür.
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
//! ## Koşul füzyonu
//!
//! `guard` ve `loop` koşulları ara `0/1` değerine dönüştürülmez. `KARS`
//! komutunun ürettiği `-1/0/1` doğrudan `SIFSA`/`DEGSA`/`POZSA`/`NEGSA` ile
//! sınanır; bkz. [`Uretec::kosul_uret`]. Koşul bir karşılaştırma değilse
//! (`guard bayrak else`) değer hesaplanır ve `SIFSA` ile sınanır.
//!
//! ## Donanım sınırı
//!
//! `Yk` alanı 3 bittir ve pencere 8 elemanlıdır: yalnızca en üstteki 8 yuva
//! adreslenebilir. Daha derin bir erişim gerekirse üreteç açık bir hata verir.

use super::anlamsal::{Bilgi, GOMULU_KOD_CAGIR};
use crate::cevre::MMIO_KOD_YAZMA_IZNI;
use super::ast::*;
use super::eniyileme;
use super::ParseError;
use crate::{isaretli, kelime, KELIME_MASKESI, PENCERE_BOYU};

/// Dinamik tahsis arenasının başlangıç adresi (veri bölgesi).
pub const ARENA_BASLANGICI: u32 = 0x4000;
/// Üretilen veri bölümünün yerleştiği adres.
pub const VERI_TABANI: u32 = 0x0300;

/// `kod_cagir` trambolininin kod etiketi.
const TRAMBOLIN: &str = "__kod_cagir_trambolin";
/// Trambolinin tam adresini tutan veri sözcüğünün etiketi.
const TRAMBOLIN_ADRES: &str = "__kod_cagir_trambolin_adr";
/// Kod adresinden 22-bit ofseti süzen kaydırma miktarı (31 - 22 = 9).
const KOD_OFSET_KAYDIRMA: u32 = 9;
/// Konsol çıkışı (UART TX) yazmacı.
const MMIO_TX: u32 = 0xFE00;
/// Çıkış yazmacı.
const MMIO_CIKIS: u32 = 0xFE04;
/// `YUKLE` alanına doğrudan sığan en büyük sabit (22-bit işaretli).
pub const YUKLE_SINIRI: u32 = 0x1F_FFFF;

/// Bir komutun sonuç hedefi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hedef {
    Yazmac(usize),
    Push,
}

impl Hedef {
    fn metin(&self) -> String {
        match self {
            Hedef::Yazmac(k) => format!("Y{k}"),
            Hedef::Push => "PUSH".to_string(),
        }
    }
}

/// Kod üretecinin ara temsili; eniyileme bu liste üzerinde çalışır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KomutTaslagi {
    Etiket(String),
    Yorum(String),
    /// `YUKLE <sabit>`; değer daima `YUKLE` alanına sığar.
    Yukle(u32),
    /// `YUKLE <etiket>`
    YukleEtiket(String),
    Kop(usize),
    At,
    Deg(usize, usize),
    /// İki işlenenli ALU komutu.
    Alu {
        mnemonik: &'static str,
        a: usize,
        b: usize,
        hedef: Hedef,
    },
    Degil {
        a: usize,
        hedef: Hedef,
    },
    Al {
        taban: usize,
        ofset: i64,
        hedef: Hedef,
    },
    Yaz {
        veri: usize,
        taban: usize,
        ofset: i64,
    },
    ToplaS {
        hedef: usize,
        sabit: i64,
    },
    /// Koşullu dallanma (`SIFSA`, `DEGSA`, `POZSA`, `NEGSA`).
    Dal {
        mnemonik: &'static str,
        kosul: usize,
        etiket: String,
    },
    Atla(String),
    Cagir(String),
    Don,
    Dur,
}

impl KomutTaslagi {
    /// Montaj metnindeki karşılığı.
    pub fn metin(&self) -> String {
        match self {
            KomutTaslagi::Etiket(ad) => format!("{ad}:"),
            KomutTaslagi::Yorum(m) => format!("    ; {m}"),
            KomutTaslagi::Yukle(n) => format!("    YUKLE {n}"),
            KomutTaslagi::YukleEtiket(e) => format!("    YUKLE {e}"),
            KomutTaslagi::Kop(y) => format!("    KOP Y{y}"),
            KomutTaslagi::At => "    AT".to_string(),
            KomutTaslagi::Deg(a, b) => format!("    DEG Y{a}, Y{b}"),
            KomutTaslagi::Alu {
                mnemonik,
                a,
                b,
                hedef,
            } => format!("    {mnemonik} Y{a}, Y{b} -> {}", hedef.metin()),
            KomutTaslagi::Degil { a, hedef } => {
                format!("    DEGIL Y{a} -> {}", hedef.metin())
            }
            KomutTaslagi::Al {
                taban,
                ofset,
                hedef,
            } => format!("    AL [Y{taban} {ofset:+}] -> {}", hedef.metin()),
            KomutTaslagi::Yaz { veri, taban, ofset } => {
                format!("    YAZ Y{veri} -> [Y{taban} {ofset:+}]")
            }
            KomutTaslagi::ToplaS { hedef, sabit } => {
                format!("    TOPLA_S Y{hedef}, {sabit:+}")
            }
            KomutTaslagi::Dal {
                mnemonik,
                kosul,
                etiket,
            } => format!("    {mnemonik} Y{kosul}, {etiket}"),
            KomutTaslagi::Atla(e) => format!("    ATLA {e}"),
            KomutTaslagi::Cagir(e) => format!("    CAGIR {e}"),
            KomutTaslagi::Don => "    DON".to_string(),
            KomutTaslagi::Dur => "    DUR".to_string(),
        }
    }

    /// Yorum ve etiketler komut sayılmaz.
    pub fn komut_mu(&self) -> bool {
        !matches!(self, KomutTaslagi::Yorum(_) | KomutTaslagi::Etiket(_))
    }

    /// Ardından gelen kod bir etiket olmadıkça erişilemez mi?
    pub fn sonlandirici_mi(&self) -> bool {
        matches!(
            self,
            KomutTaslagi::Atla(_) | KomutTaslagi::Don | KomutTaslagi::Dur
        )
    }
}

/// Eniyilemenin kazanımı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Istatistik {
    /// Eniyilemeden önceki komut sayısı.
    pub once: usize,
    /// Eniyilemeden sonraki komut sayısı.
    pub sonra: usize,
}

impl Istatistik {
    /// Yüzde olarak kazanç; başlangıç sıfırsa 0.
    pub fn kazanc_yuzdesi(&self) -> f64 {
        if self.once == 0 {
            return 0.0;
        }
        (self.once - self.sonra) as f64 * 100.0 / self.once as f64
    }
}

/// Programın tamamı için `.ceky` montaj metni üretir (eniyileme açık).
pub fn uret(program: &Program, bilgi: &Bilgi, dosya: &str) -> Result<String, ParseError> {
    Ok(uret_secenekli(program, bilgi, dosya, true)?.0)
}

/// Montaj metnini ve eniyileme istatistiğini üretir.
pub fn uret_secenekli(
    program: &Program,
    bilgi: &Bilgi,
    dosya: &str,
    eniyile: bool,
) -> Result<(String, Istatistik), ParseError> {
    uret_tabanli(program, bilgi, dosya, eniyile, 0)
}

/// Kod bölümünü `kod_tabani` ofsetine yerleştirerek üretir.
///
/// Üretilen kod konum bağımlıdır (`ATLA`/`CAGIR` hedefleri mutlak kod
/// ofsetidir), bu yüzden bir programı kabuğun altına yükleyip çalıştırmak için
/// taban derleme anında verilmelidir. `0` varsayılan yerleşimdir.
pub fn uret_tabanli(
    program: &Program,
    bilgi: &Bilgi,
    dosya: &str,
    eniyile: bool,
    kod_tabani: u32,
) -> Result<(String, Istatistik), ParseError> {
    let mut uretec = Uretec::yeni(bilgi, dosya);
    uretec.kod_tabani = kod_tabani;
    uretec.programi_uret(program)?;
    let once = uretec.kod.iter().filter(|k| k.komut_mu()).count();
    if eniyile {
        uretec.kod = eniyileme::eniyile(std::mem::take(&mut uretec.kod));
    }
    let sonra = uretec.kod.iter().filter(|k| k.komut_mu()).count();
    Ok((uretec.metne_cevir(), Istatistik { once, sonra }))
}

struct Uretec<'a> {
    bilgi: &'a Bilgi,
    dosya: &'a str,
    kod: Vec<KomutTaslagi>,
    veri: Vec<String>,
    cerceve: Vec<Yuva>,
    etiket_sayaci: usize,
    metin_sayaci: usize,
    baglam: String,
    /// Bir `flow` gövdesindeyiz (aksi hâlde `entry`).
    akis_icinde: bool,
    /// `kod_cagir` kullanıldı mı; trambolin yalnızca gerekirse üretilir.
    trambolin_gerekli: bool,
    /// Kod bölümünün yerleşim adresi (`.kod` içindeki `.adres`).
    kod_tabani: u32,
}

/// Çerçevedeki bir yuva.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Yuva {
    Degisken(String),
    Gecici,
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
            trambolin_gerekli: false,
            kod_tabani: 0,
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

    fn komut(&mut self, taslak: KomutTaslagi) {
        self.kod.push(taslak);
    }

    fn etiket(&mut self, ad: &str) {
        self.kod.push(KomutTaslagi::Etiket(ad.to_string()));
    }

    fn yorum(&mut self, metin: impl Into<String>) {
        self.kod.push(KomutTaslagi::Yorum(metin.into()));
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

    /// Ofsetin pencereye sığdığını doğrular.
    fn yazmac(&self, ofset: usize) -> Result<usize, ParseError> {
        if ofset >= PENCERE_BOYU {
            return Err(self.hata(format!(
                "Value lives {ofset} slots deep; the hardware window addresses only {PENCERE_BOYU}"
            )));
        }
        Ok(ofset)
    }

    fn degisken_yazmaci(&self, ad: &str) -> Result<usize, ParseError> {
        let Some(ofset) = self.ofset(ad) else {
            return Err(self.hata(format!("Undeclared identifier: '{ad}'")));
        };
        self.yazmac(ofset)
    }

    // --- Program --------------------------------------------------------------

    fn programi_uret(&mut self, program: &Program) -> Result<(), ParseError> {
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
        self.trambolini_uret();
        Ok(())
    }

    /// `kod_cagir` için kendini yamalayan trambolini kodun sonuna koyar.
    ///
    /// `CAGIR` hedefi 22-bit gömülü alandır, bu yüzden çalışma zamanındaki
    /// adres komutun kendisine yazılır. Trambolin yalnızca bir kez üretilir;
    /// çağrı yeri her seferinde hedef alanını yeniden yazar.
    fn trambolini_uret(&mut self) {
        if !self.trambolin_gerekli {
            return;
        }
        self.veri.push(format!("{TRAMBOLIN_ADRES}:"));
        self.veri.push(format!("    .kelime {TRAMBOLIN}"));
        self.komut(KomutTaslagi::Yorum(
            "kod_cagir trambolini: hedef alani calisma aninda yamalanir".to_string(),
        ));
        self.komut(KomutTaslagi::Etiket(TRAMBOLIN.to_string()));
        self.komut(KomutTaslagi::Cagir("0".to_string()));
        self.komut(KomutTaslagi::Don);
    }

    fn metne_cevir(&self) -> String {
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
        if self.kod_tabani != 0 {
            cikti.push_str(&format!("    .adres 0x{:X}\n", self.kod_tabani));
        }
        cikti.push_str(&format!("    .giris giris_{}\n", self.bilgi.giris));
        for taslak in &self.kod {
            cikti.push_str(&taslak.metin());
            cikti.push('\n');
        }
        cikti
    }

    fn giris_uret(&mut self, giris: &EntryDef) -> Result<(), ParseError> {
        self.baglam = format!("giris '{}'", giris.name);
        self.akis_icinde = false;
        self.cerceve.clear();
        self.etiket(&format!("giris_{}", giris.name));
        let devam = self.govde_uret(&giris.body)?;
        if devam {
            // Govde dusup gelirse programi durdur.
            self.komut(KomutTaslagi::Dur);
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
        self.etiket(&format!("akis_{}", akis.name));
        let devam = self.govde_uret(&akis.body)?;
        if devam {
            // Donus bildirmeyen akis: tum cerceveyi temizleyip don.
            self.cerceve_bosalt(0);
            self.komut(KomutTaslagi::Don);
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
    ///
    /// Gövde `yield`/`panic` ile sonlanırsa o yol geri dönmez; blok sonrasına
    /// yalnızca diğer yoldan gelinir. Bu yüzden model, kod üretmeden bloğa
    /// **giriş anındaki hâline** geri alınır — `yield` çerçeveyi boşalttığı
    /// için sadece derinliği kırpmak yetmez.
    fn blok_uret(&mut self, govde: &[Stmt]) -> Result<bool, ParseError> {
        let girisdeki = self.cerceve.clone();
        let devam = self.govde_uret(govde)?;
        if devam {
            self.cerceve_bosalt(girisdeki.len());
        } else {
            self.cerceve = girisdeki;
        }
        Ok(devam)
    }

    /// Çerçeveyi verilen derinliğe kadar `AT` ile boşaltır.
    fn cerceve_bosalt(&mut self, taban: usize) {
        while self.derinlik() > taban {
            self.komut(KomutTaslagi::At);
            self.at_yuva();
        }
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
                self.komut(KomutTaslagi::Yaz {
                    veri: 1,
                    taban: 0,
                    ofset: 0,
                });
                self.komut(KomutTaslagi::At);
                self.at_yuva();
                self.komut(KomutTaslagi::At);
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
                    self.komut(KomutTaslagi::At);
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
                self.komut(KomutTaslagi::Deg(0, yazmac));
                self.komut(KomutTaslagi::At);
                self.at_yuva();
                Ok(())
            }
            FlowTarget::IndexAssign { target, index } => {
                self.yorum(format!("... ~> {target}[...]"));
                self.ifade(expr)?;
                self.adres_hesapla(target, index)?;
                self.komut(KomutTaslagi::Yaz {
                    veri: 1,
                    taban: 0,
                    ofset: 0,
                });
                self.komut(KomutTaslagi::At);
                self.at_yuva();
                self.komut(KomutTaslagi::At);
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
        self.komut(KomutTaslagi::Al {
            taban: 0,
            ofset: 0,
            hedef: Hedef::Push,
        });
        self.it(Yuva::Gecici);
        self.ifade(boyut)?;
        self.komut(KomutTaslagi::Alu {
            mnemonik: "TOP",
            a: 1,
            b: 0,
            hedef: Hedef::Yazmac(0),
        });
        let ptr = self.yazmac(2)?;
        self.komut(KomutTaslagi::Yaz {
            veri: 0,
            taban: ptr,
            ofset: 0,
        });
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        // Y0 = arena tabani, Y1 = isaretci adresi; tabani asagi indir.
        self.komut(KomutTaslagi::Deg(0, 1));
        self.komut(KomutTaslagi::At);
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
        self.kosul_uret(kosul, &son)?;
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        self.blok_uret(govde)?;
        self.komut(KomutTaslagi::Atla(bas));
        self.etiket(&son);
        // Cikis yolundaki `AT` ayni geciciyi atar; model zaten dusurulmustu.
        self.komut(KomutTaslagi::At);
        Ok(())
    }

    fn koruma_uret(&mut self, kosul: &Expr, else_govdesi: &[Stmt]) -> Result<(), ParseError> {
        let aksi = self.yeni_etiket("koruma_aksi");
        let son = self.yeni_etiket("koruma_son");
        self.yorum("guard ... else");
        self.kosul_uret(kosul, &aksi)?;
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        self.komut(KomutTaslagi::Atla(son.clone()));
        self.etiket(&aksi);
        // Aksi yol ayni geciciyi atar; model bu noktada zaten dusurulmustur.
        self.komut(KomutTaslagi::At);
        self.blok_uret(else_govdesi)?;
        self.etiket(&son);
        Ok(())
    }

    /// Koşulu hesaplar ve **yanlış** olduğunda `yanlis_etiketi`'ne dallanır.
    ///
    /// Sınanan değer yığında kalır; hem devam hem dallanma yolunda `AT` ile
    /// atılmalıdır. Karşılaştırmalarda `KARS` sonucu ara `0/1` değerine
    /// çevrilmeden doğrudan sınanır (dallanma füzyonu).
    fn kosul_uret(&mut self, kosul: &Expr, yanlis_etiketi: &str) -> Result<(), ParseError> {
        if let Expr::Binary { op, left, right } = kosul {
            if let Some(dallar) = yanlis_dallari(op) {
                self.ifade(left)?;
                self.ifade(right)?;
                self.komut(KomutTaslagi::Alu {
                    mnemonik: "KARS",
                    a: 1,
                    b: 0,
                    hedef: Hedef::Yazmac(1),
                });
                self.komut(KomutTaslagi::At);
                self.at_yuva();
                for dal in dallar {
                    self.komut(KomutTaslagi::Dal {
                        mnemonik: dal,
                        kosul: 0,
                        etiket: yanlis_etiketi.to_string(),
                    });
                }
                return Ok(());
            }
        }
        // Karsilastirma disi kosul: deger sifirsa yanlistir.
        self.ifade(kosul)?;
        self.komut(KomutTaslagi::Dal {
            mnemonik: "SIFSA",
            kosul: 0,
            etiket: yanlis_etiketi.to_string(),
        });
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
        // Sonuclari cercevenin altina indir: yuksekten alcaga takas, sonra at.
        // Ters sirada gidildigi icin hedef yuvalar daima artik veri tutar.
        for i in (0..m).rev() {
            self.komut(KomutTaslagi::Deg(i, i + temizlenecek));
        }
        for _ in 0..temizlenecek {
            self.komut(KomutTaslagi::At);
        }
        self.cerceve.drain(0..temizlenecek);
        if self.akis_icinde {
            self.komut(KomutTaslagi::Don);
        } else {
            // `entry` icinde yield programi sonlandirir.
            self.komut(KomutTaslagi::Dur);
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
        self.komut(KomutTaslagi::YukleEtiket(etiket));
        self.it(Yuva::Gecici);

        self.etiket(&bas);
        self.komut(KomutTaslagi::Al {
            taban: 0,
            ofset: 0,
            hedef: Hedef::Push,
        });
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::Dal {
            mnemonik: "SIFSA",
            kosul: 0,
            etiket: son.clone(),
        });
        self.sabit_yukle(MMIO_TX);
        self.komut(KomutTaslagi::Yaz {
            veri: 1,
            taban: 0,
            ofset: 0,
        });
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        self.komut(KomutTaslagi::ToplaS { hedef: 0, sabit: 1 });
        self.komut(KomutTaslagi::Atla(bas));

        self.etiket(&son);
        // Buraya sonlandiriciyla birlikte gelinir; model bir yuva geride.
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        self.komut(KomutTaslagi::At);
        self.at_yuva();

        // Cikis kodu 1 ile sonlan.
        self.sabit_yukle(1);
        self.sabit_yukle(MMIO_CIKIS);
        self.komut(KomutTaslagi::Yaz {
            veri: 1,
            taban: 0,
            ofset: 0,
        });
        self.komut(KomutTaslagi::Dur);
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
                self.komut(KomutTaslagi::Kop(yazmac));
                self.it(Yuva::Gecici);
                Ok(())
            }
            Expr::Binary { op, left, right } => self.ikili_uret(op, left, right),
            Expr::Unary { op, expr } => {
                self.ifade(expr)?;
                match op {
                    UnaryOp::Not => self.komut(KomutTaslagi::Degil {
                        a: 0,
                        hedef: Hedef::Yazmac(0),
                    }),
                    UnaryOp::Neg => {
                        self.sabit_yukle(0);
                        self.komut(KomutTaslagi::Alu {
                            mnemonik: "CIK",
                            a: 0,
                            b: 1,
                            hedef: Hedef::Yazmac(1),
                        });
                        self.komut(KomutTaslagi::At);
                        self.at_yuva();
                    }
                }
                Ok(())
            }
            Expr::Cast { expr, target_type } => {
                self.ifade(expr)?;
                if let Some(maske) = daraltma_maskesi(target_type) {
                    self.sabit_yukle(maske);
                    self.komut(KomutTaslagi::Alu {
                        mnemonik: "VE",
                        a: 1,
                        b: 0,
                        hedef: Hedef::Yazmac(1),
                    });
                    self.komut(KomutTaslagi::At);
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
                self.komut(KomutTaslagi::Al {
                    taban: 0,
                    ofset: 0,
                    hedef: Hedef::Yazmac(0),
                });
                Ok(())
            }
            Expr::RealmAccess { realm, offset } => {
                self.ifade(offset)?;
                if *realm == Realm::Code {
                    self.kod_biti_yukle();
                    self.komut(KomutTaslagi::Alu {
                        mnemonik: "VEY",
                        a: 1,
                        b: 0,
                        hedef: Hedef::Yazmac(1),
                    });
                    self.komut(KomutTaslagi::At);
                    self.at_yuva();
                }
                self.komut(KomutTaslagi::Al {
                    taban: 0,
                    ofset: 0,
                    hedef: Hedef::Yazmac(0),
                });
                Ok(())
            }
        }
    }

    /// `target[index]` etkin adresini `Y0`'a koyar (derinlik +1).
    fn adres_hesapla(&mut self, target: &str, index: &Expr) -> Result<(), ParseError> {
        let yazmac = self.degisken_yazmaci(target)?;
        self.komut(KomutTaslagi::Kop(yazmac));
        self.it(Yuva::Gecici);
        self.ifade(index)?;
        self.komut(KomutTaslagi::Alu {
            mnemonik: "TOP",
            a: 1,
            b: 0,
            hedef: Hedef::Yazmac(1),
        });
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        Ok(())
    }

    fn cagri_uret(&mut self, callee: &str, args: &[Expr]) -> Result<usize, ParseError> {
        let Some(imza) = self.bilgi.akislar.get(callee).cloned() else {
            return Err(self.hata(format!("Undeclared flow: '{callee}'")));
        };
        if callee == GOMULU_KOD_CAGIR {
            self.kod_cagir_uret(&args[0])?;
            return Ok(0);
        }
        for arg in args {
            self.ifade(arg)?;
        }
        self.komut(KomutTaslagi::Cagir(format!("akis_{callee}")));
        for _ in args {
            self.at_yuva();
        }
        for _ in &imza.returns {
            self.it(Yuva::Gecici);
        }
        Ok(imza.returns.len())
    }

    /// `kod_cagir(adres)`: kod bölgesindeki bir adrese dolaylı çağrı.
    ///
    /// Trambolindeki `CAGIR 0` komutunun 22-bit hedef alanı hedefin kod
    /// ofsetiyle doldurulur. Ofset, adresin 9 sola sonra 9 sağa kaydırılmasıyla
    /// elde edilir: sözcük 31 bit olduğu için bu, kod bitini de üstteki tüm
    /// bitleri de düşürür ve tam olarak `adres & 0x3FFFFF` verir.
    ///
    /// Yamama süresince `KOD_YAZMA_IZNI` açılır ve hemen kapatılır; çağrı
    /// yığın etkisi olarak yalnızca argümanı tüketir.
    fn kod_cagir_uret(&mut self, adres: &Expr) -> Result<(), ParseError> {
        self.trambolin_gerekli = true;
        self.yorum("kod_cagir(adres)".to_string());
        self.ifade(adres)?; // [hedef]

        // KOD_YAZMA_IZNI = 1
        self.komut(KomutTaslagi::Yukle(1));
        self.komut(KomutTaslagi::Yukle(MMIO_KOD_YAZMA_IZNI));
        self.komut(KomutTaslagi::Yaz {
            veri: 1,
            taban: 0,
            ofset: 0,
        });
        self.komut(KomutTaslagi::At);
        self.komut(KomutTaslagi::At); // [hedef]

        // Trambolinin adresi ve hedefin kod ofseti.
        self.komut(KomutTaslagi::YukleEtiket(TRAMBOLIN_ADRES.to_string()));
        self.komut(KomutTaslagi::Al {
            taban: 0,
            ofset: 0,
            hedef: Hedef::Yazmac(0),
        }); // [tramb, hedef]
        self.komut(KomutTaslagi::Yukle(KOD_OFSET_KAYDIRMA));
        self.komut(KomutTaslagi::Alu {
            mnemonik: "SOL",
            a: 2,
            b: 0,
            hedef: Hedef::Yazmac(2),
        });
        self.komut(KomutTaslagi::Alu {
            mnemonik: "SAG",
            a: 2,
            b: 0,
            hedef: Hedef::Yazmac(2),
        });
        self.komut(KomutTaslagi::At); // [tramb, ofset]

        // Yamali komut = mevcut "CAGIR 0" kelimesi VEYA hedef ofseti.
        self.komut(KomutTaslagi::Kop(0));
        self.komut(KomutTaslagi::Al {
            taban: 0,
            ofset: 0,
            hedef: Hedef::Yazmac(0),
        });
        self.komut(KomutTaslagi::Alu {
            mnemonik: "VEY",
            a: 0,
            b: 2,
            hedef: Hedef::Yazmac(0),
        });
        self.komut(KomutTaslagi::Yaz {
            veri: 0,
            taban: 1,
            ofset: 0,
        });
        self.komut(KomutTaslagi::At);
        self.komut(KomutTaslagi::At); // [ofset]

        // KOD_YAZMA_IZNI = 0
        self.komut(KomutTaslagi::Yukle(0));
        self.komut(KomutTaslagi::Yukle(MMIO_KOD_YAZMA_IZNI));
        self.komut(KomutTaslagi::Yaz {
            veri: 1,
            taban: 0,
            ofset: 0,
        });
        self.komut(KomutTaslagi::At);
        self.komut(KomutTaslagi::At);
        self.komut(KomutTaslagi::At); // []

        self.komut(KomutTaslagi::Cagir(TRAMBOLIN.to_string()));
        self.at_yuva(); // argumanin yuvasi
        Ok(())
    }

    fn ikili_uret(&mut self, op: &BinaryOp, sol: &Expr, sag: &Expr) -> Result<(), ParseError> {
        self.ifade(sol)?;
        self.ifade(sag)?;
        if let Some(mnemonik) = aritmetik_mnemonik(op) {
            self.komut(KomutTaslagi::Alu {
                mnemonik,
                a: 1,
                b: 0,
                hedef: Hedef::Yazmac(1),
            });
            self.komut(KomutTaslagi::At);
            self.at_yuva();
            return Ok(());
        }
        // Deger konumundaki karsilastirma 0/1'e cevrilmelidir.
        self.komut(KomutTaslagi::Alu {
            mnemonik: "KARS",
            a: 1,
            b: 0,
            hedef: Hedef::Yazmac(1),
        });
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        let dogru = self.yeni_etiket("kars_dogru");
        let son = self.yeni_etiket("kars_son");
        for dal in dogru_dallari(op) {
            self.komut(KomutTaslagi::Dal {
                mnemonik: dal,
                kosul: 0,
                etiket: dogru.clone(),
            });
        }
        self.komut(KomutTaslagi::At);
        self.komut(KomutTaslagi::Yukle(0));
        self.komut(KomutTaslagi::Atla(son.clone()));
        self.etiket(&dogru);
        self.komut(KomutTaslagi::At);
        self.komut(KomutTaslagi::Yukle(1));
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
        if deger <= YUKLE_SINIRI {
            self.komut(KomutTaslagi::Yukle(deger));
            self.it(Yuva::Gecici);
            return;
        }
        let ust = deger >> 16;
        let alt = deger & 0xFFFF;
        self.komut(KomutTaslagi::Yukle(ust));
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::Yukle(16));
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::Alu {
            mnemonik: "SOL",
            a: 1,
            b: 0,
            hedef: Hedef::Yazmac(1),
        });
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        self.komut(KomutTaslagi::Yukle(alt));
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::Alu {
            mnemonik: "VEY",
            a: 1,
            b: 0,
            hedef: Hedef::Yazmac(1),
        });
        self.komut(KomutTaslagi::At);
        self.at_yuva();
    }

    /// `1 << 30` (kod bölgesi biti) değerini iter.
    fn kod_biti_yukle(&mut self) {
        self.komut(KomutTaslagi::Yukle(1));
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::Yukle(30));
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::Alu {
            mnemonik: "SOL",
            a: 1,
            b: 0,
            hedef: Hedef::Yazmac(1),
        });
        self.komut(KomutTaslagi::At);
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

/// İki sabit üzerinde ALU işlemini derleme zamanında hesaplar.
///
/// Sıfıra bölme katlanmaz: çalışma zamanı tuzağı korunur.
pub fn sabit_islem(mnemonik: &str, sol: u32, sag: u32) -> Option<u32> {
    let (a, b) = (isaretli(sol) as i64, isaretli(sag) as i64);
    let sonuc = match mnemonik {
        "TOP" => a + b,
        "CIK" => a - b,
        "CRP" => a * b,
        "BOL" => {
            if b == 0 {
                return None;
            }
            a / b
        }
        "KAL" => {
            if b == 0 {
                return None;
            }
            a % b
        }
        "VE" => (sol & sag) as i64,
        "VEY" => (sol | sag) as i64,
        "OZV" => (sol ^ sag) as i64,
        "SOL" => ((sol << sag.min(31)) & KELIME_MASKESI) as i64,
        "SAG" => (sol >> sag.min(31)) as i64,
        "ASAG" => (isaretli(sol) >> sag.min(31)) as i64,
        "KARS" => match a.cmp(&b) {
            std::cmp::Ordering::Less => -1,
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Greater => 1,
        },
        _ => return None,
    };
    Some(kelime(sonuc))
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

/// Karşılaştırma **yanlışken** atlanacak dallanmalar; füzyonun çekirdeği.
///
/// `KARS a, b` sonucu `a < b` için -1, `a == b` için 0, `a > b` için 1'dir.
fn yanlis_dallari(op: &BinaryOp) -> Option<Vec<&'static str>> {
    Some(match op {
        // a == b yanlis: sonuc sifir degil.
        BinaryOp::Eq => vec!["DEGSA"],
        // a != b yanlis: sonuc sifir.
        BinaryOp::Neq => vec!["SIFSA"],
        // a < b yanlis: sonuc pozitif veya sifir.
        BinaryOp::Lt => vec!["POZSA", "SIFSA"],
        // a > b yanlis: sonuc negatif veya sifir.
        BinaryOp::Gt => vec!["NEGSA", "SIFSA"],
        // a <= b yanlis: sonuc pozitif.
        BinaryOp::Lte => vec!["POZSA"],
        // a >= b yanlis: sonuc negatif.
        BinaryOp::Gte => vec!["NEGSA"],
        _ => return None,
    })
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
///
/// Glif `i`, sözcüğün `7*i` bitinden başlar: `(p >> (7*i)) & 0x7F`. İlk
/// karakter en düşük bitlerdedir; standart kütüphanenin `print_pack`
/// yordamı bu düzeni varsayar.
///
/// (Disk kök dizinindeki ad alanı — [`crate::cevre::ad_paketle`] — kendi
/// biçimi için ters düzeni kullanır; iki alan birbirinden bağımsızdır.)
pub fn paketle(metin: &str) -> Option<u32> {
    if metin.len() > 4 || !metin.is_ascii() {
        return None;
    }
    let mut sozcuk = 0u32;
    for (i, bayt) in metin.bytes().enumerate() {
        sozcuk |= ((bayt & 0x7F) as u32) << (7 * i);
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

    /// `.flow` kaynağını montaj metnine derler (eniyileme açık).
    fn montaj(kaynak: &str) -> String {
        crate::dil::derle_metne(kaynak, "test.flow").expect("uretim basarili")
    }

    /// Eniyileme kapalıyken ham montaj metni.
    fn montaj_ham(kaynak: &str) -> String {
        crate::dil::derle_metne_secenekli(kaynak, "test.flow", false)
            .expect("uretim basarili")
            .0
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

    // --- Eniyileme -------------------------------------------------------------

    /// Kaynağı verilen eniyileme ayarıyla derleyip çalıştırır.
    fn kos_secenekli(kaynak: &str, eniyile: bool) -> (Vec<u8>, Option<u32>, usize) {
        let (asm, _) = crate::dil::derle_metne_secenekli(kaynak, "test.flow", eniyile)
            .expect("uretim basarili");
        let ikili = crate::derleyici::derle(&asm)
            .unwrap_or_else(|h| panic!("montaj derlenmeli: {h}\n{asm}"));
        let sozcuk = ikili.kod.len();
        let mut cpu = Cpu::yeni();
        let io = TamponIo::yeni();
        let cikti = io.cikti_tutamaci();
        cpu.io_ayarla(Box::new(io));
        cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
        cpu.calistir(200_000)
            .unwrap_or_else(|t| panic!("tuzak: {t}\n{asm}"));
        let baytlar = cikti.lock().unwrap().clone();
        (baytlar, cpu.cikis_kodu(), sozcuk)
    }

    #[test]
    fn eniyileme_komut_sayisini_dusurur() {
        let kaynak = include_str!("../../ornekler/tam_akis.flow");
        let (_, _, ham) = kos_secenekli(kaynak, false);
        let (_, _, eniyi) = kos_secenekli(kaynak, true);
        assert!(
            eniyi <= 45,
            "eniyilenmis kod {eniyi} sozcuk; hedef en fazla 45"
        );
        assert!(eniyi < ham, "eniyileme kazanc saglamali: {ham} -> {eniyi}");
    }

    #[test]
    fn eniyileme_anlami_korur() {
        // Her iki ayarda da ayni cikti ve ayni cikis kodu.
        for kaynak in [
            include_str!("../../ornekler/tam_akis.flow"),
            include_str!("../../ornekler/divmod.flow"),
        ] {
            let (ham_cikti, ham_kod, _) = kos_secenekli(kaynak, false);
            let (opt_cikti, opt_kod, _) = kos_secenekli(kaynak, true);
            assert_eq!(ham_cikti, opt_cikti, "konsol ciktisi degismemeli");
            assert_eq!(ham_kod, opt_kod, "cikis kodu degismemeli");
        }
    }

    #[test]
    fn istatistik_kazanci_bildirir() {
        let (_, istatistik) = crate::dil::derle_metne_secenekli(
            include_str!("../../ornekler/tam_akis.flow"),
            "test.flow",
            true,
        )
        .unwrap();
        assert!(istatistik.sonra < istatistik.once);
        assert!(istatistik.kazanc_yuzdesi() > 20.0);
        // Eniyileme kapaliyken kazanc sifirdir.
        let (_, kapali) = crate::dil::derle_metne_secenekli(
            include_str!("../../ornekler/tam_akis.flow"),
            "test.flow",
            false,
        )
        .unwrap();
        assert_eq!(kapali.once, kapali.sonra);
        assert_eq!(kapali.kazanc_yuzdesi(), 0.0);
    }

    #[test]
    fn kosul_fuzyonu_ara_deger_uretmez() {
        // Karsilastirma kosulu dogrudan dallanmaya baglanir: 0/1 uretilmez.
        let asm = montaj_ham("entry m =>\n  guard 1 < 2 else =>\n    panic(\"x\")\n  [: end :]\n[: end :]");
        assert!(asm.contains("KARS"), "{asm}");
        assert!(
            asm.contains("POZSA Y0, L1_koruma_aksi") && asm.contains("SIFSA Y0, L1_koruma_aksi"),
            "a < b yanlisken POZSA+SIFSA ile aksi dala gidilmeli:\n{asm}"
        );
        assert!(
            !asm.contains("kars_dogru"),
            "kosul konumunda 0/1 materyalizasyonu olmamali:\n{asm}"
        );
    }

    #[test]
    fn fuzyon_dallanma_tablosu() {
        // Sartnamedeki tabloyu birebir dogrula: kosul -> yanlis dallari.
        let durumlar = [
            ("==", vec!["DEGSA"]),
            ("!=", vec!["SIFSA"]),
            ("<", vec!["POZSA", "SIFSA"]),
            (">", vec!["NEGSA", "SIFSA"]),
            ("<=", vec!["POZSA"]),
            (">=", vec!["NEGSA"]),
        ];
        for (islec, dallar) in durumlar {
            let asm = montaj_ham(&format!(
                "entry m =>\n  guard 1 {islec} 2 else =>\n    panic(\"x\")\n  [: end :]\n[: end :]"
            ));
            for dal in &dallar {
                assert!(
                    asm.contains(&format!("{dal} Y0, L1_koruma_aksi")),
                    "'{islec}' icin {dal} bekleniyordu:\n{asm}"
                );
            }
            // Tabloda olmayan dallanma uretilmemeli.
            for baska in ["SIFSA", "DEGSA", "POZSA", "NEGSA"] {
                if !dallar.contains(&baska) {
                    assert!(
                        !asm.contains(&format!("{baska} Y0, L1_koruma_aksi")),
                        "'{islec}' icin {baska} uretilmemeliydi:\n{asm}"
                    );
                }
            }
        }
    }

    #[test]
    fn deger_konumundaki_karsilastirma_hala_materyallesir() {
        // Kosul disinda kullanildiginda 0/1 uretimi korunur.
        let asm = montaj_ham(&tek_deger("    @io[0xFE00] <~ (3 < 4) as glyph"));
        assert!(asm.contains("kars_dogru"), "{asm}");
        let (cikti, _) = kos(&tek_deger("    @io[0xFE00] <~ (3 < 4) as glyph"));
        assert_eq!(cikti, vec![1]);
    }

    #[test]
    fn dongu_kosulu_da_fuzyonlanir() {
        let asm = montaj_ham(
            "entry m =>\n  0 ~> cell i\n  loop i < 3 =>\n    i + 1 ~> i\n  [: end :]\n[: end :]",
        );
        assert!(!asm.contains("kars_dogru"), "{asm}");
        // Dongu hala dogru sayida donuyor.
        let (cikti, _) = kos(&tek_deger(
            "    0 ~> cell i\n    loop i < 3 =>\n        @io[0xFE00] <~ 65\n        i + 1 ~> i\n    [: end :]",
        ));
        assert_eq!(String::from_utf8_lossy(&cikti), "AAA");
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
        // Glif i, 7*i bitinden baslar: ilk karakter en dusuk bitlerde.
        let beklenen = (b'A' as u32)
            | (b'B' as u32) << 7
            | (b'C' as u32) << 14
            | (b'D' as u32) << 21;
        assert_eq!(paketle("ABCD"), Some(beklenen));
        assert_eq!(paketle("A"), Some(b'A' as u32));
        // Sartnamedeki cozme kurali geri veriyor mu?
        for (i, beklenen_glif) in "ABCD".bytes().enumerate() {
            assert_eq!((beklenen >> (7 * i)) & 0x7F, beklenen_glif as u32);
        }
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
        // Ham uretimde adres dogrudan yuklenir.
        let ham = montaj_ham(&tek_deger("    @io[0xFE00] <~ 65"));
        assert!(ham.contains(&format!("YUKLE {MMIO_KONSOL_YAZ}")), "{ham}");
        // Eniyileme sonrasi adres, YAZ'in ofset alanina katlanir.
        let asm = montaj(&tek_deger("    @io[0xFE00] <~ 65"));
        let kaydirma = MMIO_KONSOL_YAZ - 65;
        assert!(
            asm.contains(&format!("YAZ Y0 -> [Y0 +{kaydirma}]")),
            "{asm}"
        );
    }

    // --- kod_cagir ve kod tabani -----------------------------------------------

    #[test]
    fn trambolin_yalnizca_kullanilinca_uretilir() {
        let asm = montaj(&tek_deger("    @io[0xFE00] <~ 65"));
        assert!(!asm.contains(TRAMBOLIN), "kullanilmayan trambolin uretildi:\n{asm}");

        let asm = montaj(&tek_deger("    kod_cagir(0x2000)"));
        assert!(asm.contains(&format!("{TRAMBOLIN}:")), "{asm}");
        assert!(asm.contains(&format!("{TRAMBOLIN_ADRES}:")), "{asm}");
        // Hedef alani sifirdir; calisma aninda yamalanir.
        assert!(asm.contains("    CAGIR 0\n"), "{asm}");
    }

    #[test]
    fn kod_cagir_izni_acip_kapatir() {
        let asm = montaj_ham(&tek_deger("    kod_cagir(0x2000)"));
        let acilis = asm.find(&format!("YUKLE {MMIO_KOD_YAZMA_IZNI}"));
        assert!(acilis.is_some(), "KOD_YAZMA_IZNI yazilmiyor:\n{asm}");
        // Iki kez yazilir: bir acmak, bir kapatmak icin.
        let adet = asm.matches(&format!("YUKLE {MMIO_KOD_YAZMA_IZNI}")).count();
        assert_eq!(adet, 2, "{asm}");
    }

    #[test]
    fn kod_cagir_kaynakta_yeniden_tanimlanamaz() {
        let h = uretim_hatasi(
            "flow kod_cagir(cell a) =>\n    @io[0xFE00] <~ 65\n[: end :]\n             entry main =>\n    @io[0xFE04] <~ 0\n[: end :]",
        );
        assert!(h.contains("Duplicate flow definition"), "{h}");
    }

    #[test]
    fn kod_tabani_adres_yonergesi_uretir() {
        let program = crate::dil::parse(&tek_deger("    @io[0xFE00] <~ 65"), "t.flow").unwrap();
        let bilgi = crate::dil::anlamsal::cozumle(&program, "t.flow").unwrap();

        let (varsayilan, _) = uret_secenekli(&program, &bilgi, "t.flow", true).unwrap();
        assert!(!varsayilan.contains(".adres 0x2000"), "{varsayilan}");

        let (tabanli, _) = uret_tabanli(&program, &bilgi, "t.flow", true, 0x2000).unwrap();
        assert!(tabanli.contains("\n.kod\n    .adres 0x2000\n"), "{tabanli}");
    }
}

