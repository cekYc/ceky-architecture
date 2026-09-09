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

use std::collections::HashMap;

use super::anlamsal::{
    kesme_adi, Bilgi, GOMULU_AKIS_ADRESI, GOMULU_KESME_AC, GOMULU_KESME_KAPAT,
    GOMULU_KOD_CAGIR,
};
use crate::cevre::MMIO_KOD_YAZMA_IZNI;
use super::ast::*;
use super::eniyileme;
use super::ParseError;
use crate::{isaretli, kelime, KELIME_MASKESI, PENCERE_BOYU};

/// Dinamik tahsis arenasının başlangıç adresi (veri bölgesi).
pub const ARENA_BASLANGICI: u32 = 0x4000;
/// Üretilen veri bölümünün yerleştiği adres.
pub const VERI_TABANI: u32 = 0x0300;

/// Küresel çerçeve işaretçisinin (`__cerceve_ptr`) adresi.
///
/// `VERI_TABANI`'nın altındaki sistem alanındadır; kullanıcı verisiyle
/// çakışmaz.
pub const CERCEVE_PTR: u32 = 0x0204;

/// Etkinleştirme çerçevelerinin başladığı adres.
///
/// Arena `0x4000`'de başlar, çerçeve yığını onun altındaki `0x3000..0x4000`
/// aralığında büyür.
pub const CERCEVE_TABANI: u32 = 0x3000;

/// İfade değerlendirmesi için pencerede daima ayrılan yuva sayısı.
///
/// İki terimli ALU işlemleri iki işleneni aynı anda pencerede ister.
const IFADE_PAYI: usize = 2;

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
    /// `KES_AC` — küresel kesme bayrağını açar.
    KesmeAc,
    /// `KES_KAP` — küresel kesme bayrağını kapatır.
    KesmeKapat,
    /// `KDON` — kesme yordamından dönüş.
    KesmeDon,
    Dur,
    /// `.vektor <no>, <etiket>` — vektör hücresine yordamın adresini yazar.
    Vektor {
        no: u32,
        etiket: String,
    },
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
            KomutTaslagi::KesmeAc => "    KES_AC".to_string(),
            KomutTaslagi::KesmeKapat => "    KES_KAP".to_string(),
            KomutTaslagi::KesmeDon => "    KDON".to_string(),
            KomutTaslagi::Dur => "    DUR".to_string(),
            KomutTaslagi::Vektor { no, etiket } => format!("    .vektor {no}, {etiket}"),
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
            KomutTaslagi::Atla(_)
                | KomutTaslagi::Don
                | KomutTaslagi::KesmeDon
                | KomutTaslagi::Dur
        )
    }
}

/// Eniyilemenin kazanımı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Istatistik {
    /// Eniyilemeden önceki komut sayısı.
    pub once: usize,
    /// Eniyilemeden sonraki komut sayısı.
    pub sonra: usize,
    /// Çağrı zinciri boyunca hesaplanan kümülatif pencere derinliği.
    pub derinlik: DerinlikOzeti,
    /// Çerçeveye tahliye edilen akışlar: `(ad, taşınan değişken sayısı)`.
    pub tahliyeler: Vec<(String, usize)>,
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

/// Bir akışın pencere kullanımı: kendi zirvesi ve çağrı yerleri.
///
/// Pencere küresel bir kaynak olduğu için bir akışın gerçek derinliği kendi
/// zirvesi değil, çağrı zincirinin toplamıdır: `F` bir `G` çağırdığında `F`'in
/// çağrı anındaki çerçevesi `G`'ninkinin altında durmaya devam eder.
#[derive(Debug, Clone, Default)]
struct CerceveOlcumu {
    /// Akışın kendi çerçevesinin (parametre + yerel + geçici) en derin anı.
    zirve: usize,
    /// `(çağrılan akış, argümanlar itilmeden önceki derinlik)`.
    cagrilar: Vec<(String, usize)>,
}

/// Çağrı grafiği üzerinden hesaplanan kümülatif derinlik.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DerinlikOzeti {
    /// Görülen en derin kümülatif pencere kullanımı (yuva).
    pub zirve: usize,
    /// Çağrı grafiğinde döngü (özyineleme) var mı.
    ///
    /// Varsa `zirve` yalnızca bir alt sınırdır: özyineleme derinliği çalışma
    /// zamanında belirlenir ve dökülme statik olarak dışlanamaz.
    pub ozyineli: bool,
    /// Döngüye giren ilk akışın adı.
    pub ozyineli_akis: Option<&'static str>,
}

/// Kod üretiminin biçimini belirleyen ayarlar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UretimAyarlari {
    /// Peephole eniyileme geçişi uygulansın mı.
    pub eniyile: bool,
    /// Kod bölümünün yerleşim adresi (`.kod` içindeki `.adres`).
    ///
    /// Üretilen kod konum bağımlıdır: `ATLA`/`CAGIR` hedefi mutlak kod
    /// ofsetidir, bu yüzden bir program ancak derlendiği tabana yüklenebilir.
    pub kod_tabani: u32,
    /// `entry` bir altprogram mı, yani `DUR` yerine `DON` ile mi bitmeli.
    ///
    /// Kabuk (`ornekler/sh.flow`) diskten yüklediği programı `CAGIR` ile
    /// çağırır; `DUR` tüm makineyi durdurduğu için denetim kabuğa dönmez.
    /// Altprogram kipinde `entry` yerellerini `AT` ile temizler ve `DON` eder.
    pub altprogram: bool,
    /// Pencerenin tabanında çağıranın işgal ettiği yuva sayısı (0..=7).
    ///
    /// Donanım penceresi 8 yuvadır ve küresel bir kaynaktır: bir altprogram
    /// çağrıldığında çağıranın yerelleri pencerenin altında durmaya devam
    /// eder. Bu alan derleyiciye kalan bütçeyi bildirir; üretilen kod
    /// `8 - taban_pencere` yuvayı aşarsa derleme, sessizce dökülmek yerine
    /// hata verir (bkz. [`UretimAyarlari::kullanilabilir`]).
    pub taban_pencere: usize,
}

impl UretimAyarlari {
    /// Hedef programın dökülmeden kullanabileceği yuva sayısı.
    pub fn kullanilabilir(&self) -> usize {
        PENCERE_BOYU.saturating_sub(self.taban_pencere)
    }

    /// `taban_pencere` geçerli aralıkta mı.
    pub fn dogrula(&self) -> Result<(), String> {
        if self.taban_pencere >= PENCERE_BOYU {
            return Err(format!(
                "Taban pencere degeri 0 ile {} arasinda olmalidir (verilen: {})",
                PENCERE_BOYU - 1,
                self.taban_pencere
            ));
        }
        Ok(())
    }
}

impl Default for UretimAyarlari {
    fn default() -> Self {
        Self {
            eniyile: true,
            kod_tabani: 0,
            altprogram: false,
            taban_pencere: 0,
        }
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
    uret_ayarli(
        program,
        bilgi,
        dosya,
        UretimAyarlari {
            eniyile,
            ..Default::default()
        },
    )
}

/// Montaj metnini verilen ayarlarla üretir.
pub fn uret_ayarli(
    program: &Program,
    bilgi: &Bilgi,
    dosya: &str,
    ayarlar: UretimAyarlari,
) -> Result<(String, Istatistik), ParseError> {
    let mut uretec = Uretec::yeni(bilgi, dosya);
    uretec.ayarlar = ayarlar;
    uretec.programi_uret(program)?;
    let derinlik = uretec.butceyi_denetle()?;
    let once = uretec.kod.iter().filter(|k| k.komut_mu()).count();
    if ayarlar.eniyile {
        uretec.kod = eniyileme::eniyile(std::mem::take(&mut uretec.kod));
    }
    let sonra = uretec.kod.iter().filter(|k| k.komut_mu()).count();
    let tahliyeler = std::mem::take(&mut uretec.tahliye_raporu);
    Ok((
        uretec.metne_cevir(),
        Istatistik {
            once,
            sonra,
            derinlik,
            tahliyeler,
        },
    ))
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
    /// Adres sözcüğü üretilmiş akışlar; `akis_adresi` her adı bir kez yazar.
    adres_sozcukleri: std::collections::HashSet<String>,
    /// `kod_cagir` kullanıldı mı; trambolin yalnızca gerekirse üretilir.
    trambolin_gerekli: bool,
    ayarlar: UretimAyarlari,
    /// Üretilmekte olan akışın gördüğü en derin pencere kullanımı.
    zirve: usize,
    /// Üretilmekte olan akışın çağrı yerleri.
    cagrilar: Vec<(String, usize)>,
    /// Üretilmekte olan akış bir `@data` çerçevesi kullanıyorsa boyutu.
    ///
    /// `Some(boyut)` iken akışın **bütün** değişkenleri (parametreler dâhil)
    /// çerçevededir ve pencere yalnızca ifade geçicilerine kalır.
    cerceve_boyu: Option<usize>,
    /// Çerçevedeki değişkenlerin kapsam yığını: `(ad, ofset)`.
    cerceve_degiskenleri: Vec<(String, usize)>,
    /// Bir sonraki çerçeve yuvası (1'den başlar; 0 eski işaretçiye ayrılmıştır).
    sonraki_cerceve_yuvasi: usize,
    /// Çerçeveye tahliye edilen akışlar: `(ad, taşınan değişken sayısı)`.
    tahliye_raporu: Vec<(String, usize)>,
    /// Akış adı → çerçeve ölçümü.
    olcumler: HashMap<String, CerceveOlcumu>,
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
            adres_sozcukleri: std::collections::HashSet::new(),
            trambolin_gerekli: false,
            ayarlar: UretimAyarlari::default(),
            zirve: 0,
            cagrilar: Vec::new(),
            cerceve_boyu: None,
            cerceve_degiskenleri: Vec::new(),
            sonraki_cerceve_yuvasi: 1,
            tahliye_raporu: Vec::new(),
            olcumler: HashMap::new(),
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
        self.zirve_guncelle(self.cerceve.len());
    }

    /// Bu akışın gördüğü en derin pencere kullanımını kaydeder.
    fn zirve_guncelle(&mut self, derinlik: usize) {
        if derinlik > self.zirve {
            self.zirve = derinlik;
        }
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

    /// Ofsetin donanım penceresine sığdığını doğrular.
    ///
    /// `Yk` alanı 3 bittir: derinlik bütçesi ne olursa olsun 8'den ötesi
    /// adreslenemez. Bütçe aşımı ayrı bir sorundur ve üretim bittiğinde
    /// [`Uretec::butceyi_denetle`] tarafından bildirilir; böylece dar bir
    /// `--taban-pencere` "adreslenemiyor" değil "bütçeyi aşıyor" der.
    fn yazmac(&self, ofset: usize) -> Result<usize, ParseError> {
        if ofset >= PENCERE_BOYU {
            return Err(self.hata(format!(
                "Value lives {ofset} slots deep; the hardware window addresses only {PENCERE_BOYU}"
            )));
        }
        Ok(ofset)
    }

    /// Değişkenin değerini yığına iter (derinlik +1).
    fn degiskeni_yukle(&mut self, ad: &str) -> Result<(), ParseError> {
        if let Some(ofset) = self.cerceve_ofseti(ad) {
            self.cerceveden_yukle(ofset);
            return Ok(());
        }
        let yazmac = self.degisken_yazmaci(ad)?;
        self.komut(KomutTaslagi::Kop(yazmac));
        self.it(Yuva::Gecici);
        Ok(())
    }

    /// `Y0`'daki değeri değişkene yazar ve yığından düşürür (derinlik -1).
    fn degiskene_yaz(&mut self, ad: &str) -> Result<(), ParseError> {
        if let Some(ofset) = self.cerceve_ofseti(ad) {
            self.cerceveye_yaz(ofset);
            return Ok(());
        }
        let yazmac = self.degisken_yazmaci(ad)?;
        self.komut(KomutTaslagi::Deg(0, yazmac));
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        Ok(())
    }

    fn degisken_yazmaci(&self, ad: &str) -> Result<usize, ParseError> {
        let Some(ofset) = self.ofset(ad) else {
            return Err(self.hata(format!("Undeclared identifier: '{ad}'")));
        };
        self.yazmac(ofset)
    }


    // --- Etkinleştirme çerçevesi (`@data` tahliyesi) ---------------------------

    /// Akışın yerleşim planını kurar; çerçeve gerekiyorsa boyutunu döndürür.
    ///
    /// Pencereye sığma ölçütü `parametre + yerel + IFADE_PAYI <= bütçe`'dir.
    /// Sığmıyorsa akış bir çerçeve açar ve **bütün** değişkenleri oraya taşınır
    /// (parametreler dâhil). Karma yerleşim denendi ve yetmedi: pencerede kalan
    /// her değişken çağrılan akışın çerçevesinin altında canlı kalır, dolayısıyla
    /// çağrı zincirleri yine birikir (bkz. README, karar 86).
    fn yerlesimi_planla(&mut self, ad: &str, parametre: usize) -> Option<usize> {
        let olcu = self.bilgi.olculer.get(ad).copied().unwrap_or_default();
        let degisken = parametre + olcu.yerel;
        if degisken == 0 {
            return None;
        }
        let butce = self.ayarlar.kullanilabilir();
        // İki bağımsız gerekçe:
        //   1) Akışın kendi değişkenleri, üstlerine binen en geniş çağrının
        //      argümanlarıyla birlikte pencereye sığmıyor. Argümanlar
        //      değişkenlerin üstüne itilir, dolayısıyla altı argümanlı bir
        //      çağrı ifade payından daha fazla yer ister.
        //   2) Akış başka bir akış çağırıyor. Pencerede kalan her değişken
        //      çağrılanın çerçevesinin altında canlı kalır; zincir birikir ve
        //      tek başına sığan akışlar bile bütçeyi aşar.
        let tepe_ihtiyac = IFADE_PAYI.max(olcu.azami_arguman);
        let sigmiyor = degisken + tepe_ihtiyac > butce;
        let zincir_riski = olcu.cagri_var && self.ayarlar.taban_pencere > 0;
        if !sigmiyor && !zincir_riski {
            return None;
        }
        self.tahliye_raporu.push((ad.to_string(), degisken));
        // 0. yuva eski çerçeve işaretçisine ayrılmıştır.
        Some(1 + degisken)
    }

    /// Değişkenin çerçevedeki ofseti; pencere değişkeniyse `None`.
    fn cerceve_ofseti(&self, ad: &str) -> Option<usize> {
        self.cerceve_degiskenleri
            .iter()
            .rev()
            .find(|(v, _)| v == ad)
            .map(|(_, ofset)| *ofset)
    }

    /// Yeni bir çerçeve değişkeni tanımlar ve ofsetini döndürür.
    fn cerceve_degiskeni_ekle(&mut self, ad: &str) -> usize {
        let ofset = self.sonraki_cerceve_yuvasi;
        self.sonraki_cerceve_yuvasi += 1;
        self.cerceve_degiskenleri.push((ad.to_string(), ofset));
        ofset
    }

    /// Çerçeve işaretçisini `Y0`'a çeker (derinlik +1).
    ///
    /// `__cerceve_ptr` tahsis tepesini tutar; bu akışın tabanı `tepe - boyut`
    /// olduğu için değişkenler negatif ofsetle adreslenir.
    fn cerceve_isaretcisini_yukle(&mut self) {
        self.komut(KomutTaslagi::YukleEtiket("__cerceve_ptr".to_string()));
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::Al {
            taban: 0,
            ofset: 0,
            hedef: Hedef::Yazmac(0),
        });
    }

    /// Çerçevedeki değişkenin işaretçiye göre ofseti (daima negatif).
    fn bagil_ofset(&self, ofset: usize) -> i64 {
        let boyut = self.cerceve_boyu.expect("cerceve acilmis olmali");
        ofset as i64 - boyut as i64
    }

    /// Çerçeve değişkenini yığına iter (derinlik +1).
    fn cerceveden_yukle(&mut self, ofset: usize) {
        let bagil = self.bagil_ofset(ofset);
        self.cerceve_isaretcisini_yukle();
        self.komut(KomutTaslagi::Al {
            taban: 0,
            ofset: bagil,
            hedef: Hedef::Yazmac(0),
        });
    }

    /// `Y0`'daki değeri çerçeve yuvasına yazar ve yığından düşürür (derinlik -1).
    fn cerceveye_yaz(&mut self, ofset: usize) {
        let bagil = self.bagil_ofset(ofset);
        self.cerceve_isaretcisini_yukle();
        self.komut(KomutTaslagi::Yaz {
            veri: 1,
            taban: 0,
            ofset: bagil,
        });
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        self.komut(KomutTaslagi::At);
        self.at_yuva();
    }

    /// Çerçeveyi ayırır: eski işaretçiyi tabana yedekler, tahsis tepesini iter.
    fn prolog_uret(&mut self) {
        let Some(boyut) = self.cerceve_boyu else {
            return;
        };
        self.yorum(format!("prolog: {boyut} sozcukluk cerceve ayir"));
        // Y1 = &__cerceve_ptr, Y0 = isaretcinin degeri (bu cercevenin tabani).
        self.komut(KomutTaslagi::YukleEtiket("__cerceve_ptr".to_string()));
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::Al {
            taban: 0,
            ofset: 0,
            hedef: Hedef::Push,
        });
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::Yaz {
            veri: 0,
            taban: 0,
            ofset: 0,
        });
        self.komut(KomutTaslagi::ToplaS {
            hedef: 0,
            sabit: boyut as i64,
        });
        self.komut(KomutTaslagi::Yaz {
            veri: 0,
            taban: 1,
            ofset: 0,
        });
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        self.komut(KomutTaslagi::At);
        self.at_yuva();
    }

    /// Çerçeveyi bırakır: tabandaki eski işaretçiyi geri yazar (`O(1)`).
    fn epilog_uret(&mut self) {
        let Some(boyut) = self.cerceve_boyu else {
            return;
        };
        self.yorum("epilog: cerceveyi birak".to_string());
        // Y1 = &__cerceve_ptr, Y0 = tahsis tepesi.
        self.komut(KomutTaslagi::YukleEtiket("__cerceve_ptr".to_string()));
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::Al {
            taban: 0,
            ofset: 0,
            hedef: Hedef::Push,
        });
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::Al {
            taban: 0,
            ofset: -(boyut as i64),
            hedef: Hedef::Yazmac(0),
        });
        self.komut(KomutTaslagi::Yaz {
            veri: 0,
            taban: 1,
            ofset: 0,
        });
        self.komut(KomutTaslagi::At);
        self.at_yuva();
        self.komut(KomutTaslagi::At);
        self.at_yuva();
    }

    /// Parametreleri pencereden çerçeveye taşır (en üstteki son parametredir).
    fn parametreleri_tahliye_et(&mut self, params: &[Param]) {
        if self.cerceve_boyu.is_none() {
            return;
        }
        for param in params.iter().rev() {
            let ofset = self
                .cerceve_ofseti(&param.name)
                .expect("parametre yuvasi ayrilmis olmali");
            self.yorum(format!("parametre '{}' -> cerceve[{ofset}]", param.name));
            self.cerceve.pop();
            self.it(Yuva::Gecici);
            self.cerceveye_yaz(ofset);
        }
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
        for decl in &program.declarations {
            if let Decl::Kesme(kesme) = decl {
                self.kesme_uret(kesme)?;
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
        // Cerceve isaretcisi VERI_TABANI'nin altindaki sistem alanindadir ve
        // kullanilmasa bile daima uretilir: diskten yuklenen bir program yalniz
        // kodunu tasir, isaretciyi kendisini calistiran imajdan devralir.
        cikti.push_str(&format!("    .adres 0x{CERCEVE_PTR:X}\n"));
        cikti.push_str("__cerceve_ptr:\n");
        cikti.push_str(&format!("    .kelime 0x{CERCEVE_TABANI:X}\n"));
        cikti.push_str(&format!("    .adres 0x{VERI_TABANI:X}\n"));
        cikti.push_str("__arena_ptr:\n");
        cikti.push_str(&format!("    .kelime 0x{ARENA_BASLANGICI:X}\n"));
        for satir in &self.veri {
            cikti.push_str(satir);
            cikti.push('\n');
        }
        cikti.push_str("\n.kod\n");
        if self.ayarlar.kod_tabani != 0 {
            cikti.push_str(&format!("    .adres 0x{:X}\n", self.ayarlar.kod_tabani));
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
        self.akisi_hazirla(&giris.name, 0);
        self.etiket(&format!("giris_{}", giris.name));
        self.prolog_uret();
        let devam = self.govde_uret(&giris.body)?;
        if devam {
            self.giris_sonlandir();
        }
        self.olcumu_kaydet(&giris.name);
        Ok(())
    }

    /// `entry` gövdesinin düşüp geldiği yerde programı bitirir.
    ///
    /// Bağımsız kipte `DUR` makineyi durdurur ve pencerede ne kaldığı önemsizdir.
    /// Altprogram kipinde ise çağıran (kabuk) çalışmaya devam edecektir: `entry`
    /// yerelleri `AT` ile atılıp pencere girildiği derinliğe döndürülür, ancak
    /// ondan sonra `DON` edilir.
    fn giris_sonlandir(&mut self) {
        if !self.ayarlar.altprogram {
            self.komut(KomutTaslagi::Dur);
            return;
        }
        let temizlenecek = self.derinlik();
        if temizlenecek > 0 {
            self.yorum(format!("altprogram: {temizlenecek} yuva temizlenir"));
        }
        for _ in 0..temizlenecek {
            self.komut(KomutTaslagi::At);
        }
        self.cerceve.clear();
        self.epilog_uret();
        self.komut(KomutTaslagi::Don);
    }

    /// Kesme yordamını üretir: vektör hücresi, gövde ve `KDON`.
    ///
    /// Pencereyi temizlemek gerekmez — `KDON` pencereyi, dökülme yığınını ve
    /// dönüş yığınını kesme çerçevesinden bütünüyle geri yükler, yordamın
    /// bıraktığı yuvalar zaten atılır.
    fn kesme_uret(&mut self, kesme: &KesmeDef) -> Result<(), ParseError> {
        let ad = kesme_adi(kesme.vektor);
        self.baglam = format!("kesme {}", kesme.vektor);
        self.akis_icinde = false;
        self.cerceve.clear();
        self.zirve = 0;
        self.cagrilar.clear();
        self.cerceve_degiskenleri.clear();
        self.sonraki_cerceve_yuvasi = 1;
        // Kesmenin cagirani yoktur: pencerenin tabaninda kimsenin yuvasi
        // durmaz, dolayisiyla butce daima tam penceredir. `flow` icin gecerli
        // olan "cagri varsa cerceveye tahliye et" kurali da burada gecersiz --
        // ve zaten uygulanamaz, cunku KDON'dan once epilog calismaz.
        let olcu = self.bilgi.olculer.get(&ad).copied().unwrap_or_default();
        let ihtiyac = olcu.yerel + IFADE_PAYI.max(olcu.azami_arguman);
        if ihtiyac > PENCERE_BOYU {
            return Err(self.hata(format!(
                "Interrupt handler needs {ihtiyac} window slots but cannot open a data frame; move the work into a flow"
            )));
        }
        self.cerceve_boyu = None;

        self.veri.push(format!("    .vektor {}, {ad}", kesme.vektor));
        self.etiket(&ad);
        let devam = self.govde_uret(&kesme.body)?;
        if devam {
            self.komut(KomutTaslagi::KesmeDon);
        }
        self.olcumu_kaydet(&ad);
        Ok(())
    }

    fn akis_uret(&mut self, akis: &FlowDef) -> Result<(), ParseError> {
        self.baglam = format!("akis '{}'", akis.name);
        self.akis_icinde = true;
        self.akisi_hazirla(&akis.name, akis.params.len());
        // Cagiran argumanlari soldan saga ittigi icin ilk parametre en alttadir.
        for param in &akis.params {
            self.it(Yuva::Degisken(param.name.clone()));
        }
        self.etiket(&format!("akis_{}", akis.name));
        if self.cerceve_boyu.is_some() {
            for param in &akis.params {
                self.cerceve_degiskeni_ekle(&param.name);
            }
        }
        self.prolog_uret();
        self.parametreleri_tahliye_et(&akis.params);
        let devam = self.govde_uret(&akis.body)?;
        if devam {
            // Donus bildirmeyen akis: tum cerceveyi temizleyip don.
            self.cerceve_bosalt(0);
            self.epilog_uret();
            self.komut(KomutTaslagi::Don);
        }
        self.olcumu_kaydet(&akis.name);
        Ok(())
    }


    /// Çağrı grafiği üzerinden her akışın kümülatif derinliğini hesaplar.
    ///
    /// `F` bir `G` çağırdığında `F`'in çağrı anındaki çerçevesi pencerede
    /// kalmaya devam eder; dolayısıyla o noktadaki gerçek derinlik
    /// `çağrı_öncesi_derinlik + toplam(G)`'dir. Sonuç, akışın kendi zirvesiyle
    /// bütün çağrı yerlerinin bu değerinin en büyüğüdür.
    ///
    /// Grafikte döngü varsa (özyineleme) derinlik çalışma zamanında belirlenir;
    /// geri kenar sıfır katkıyla kesilir ve sonuç bir alt sınır olarak
    /// işaretlenir.
    fn derinlikleri_coz(&self) -> (HashMap<String, usize>, Option<String>) {
        let mut sonuc: HashMap<String, usize> = HashMap::new();
        let mut ozyineli: Option<String> = None;
        let adlar: Vec<String> = self.olcumler.keys().cloned().collect();
        for ad in adlar {
            let mut yolda = Vec::new();
            Self::toplami_hesapla(
                &ad,
                &self.olcumler,
                &mut sonuc,
                &mut yolda,
                &mut ozyineli,
            );
        }
        (sonuc, ozyineli)
    }

    fn toplami_hesapla(
        ad: &str,
        olcumler: &HashMap<String, CerceveOlcumu>,
        onbellek: &mut HashMap<String, usize>,
        yolda: &mut Vec<String>,
        ozyineli: &mut Option<String>,
    ) -> usize {
        if let Some(&hazir) = onbellek.get(ad) {
            return hazir;
        }
        if yolda.iter().any(|a| a == ad) {
            // Geri kenar: derinlik calisma zamaninda belirlenir.
            if ozyineli.is_none() {
                *ozyineli = Some(ad.to_string());
            }
            return 0;
        }
        let Some(olcum) = olcumler.get(ad) else {
            return 0;
        };
        yolda.push(ad.to_string());
        let mut toplam = olcum.zirve;
        for (cagrilan, derinlik) in &olcum.cagrilar {
            let alt = Self::toplami_hesapla(cagrilan, olcumler, onbellek, yolda, ozyineli);
            toplam = toplam.max(derinlik + alt);
        }
        yolda.pop();
        // Ozyineleme iceren dallar onbellege girmez: farkli yollardan farkli
        // sonuc verebilirler.
        if ozyineli.is_none() {
            onbellek.insert(ad.to_string(), toplam);
        }
        toplam
    }

    /// Kümülatif derinlikleri bütçeye karşı denetler ve özeti döndürür.
    ///
    /// `taban_pencere == 0`, "tüm pencere benim" demektir: pencereyi taşıran
    /// kod geçerlidir, donanım dökülerek sürdürür. Sıfırdan büyük bir taban
    /// bildirmek ise sıfır-dökülme sözü ister; orada aşım hatadır.
    fn butceyi_denetle(&self) -> Result<DerinlikOzeti, ParseError> {
        let (toplamlar, ozyineli) = self.derinlikleri_coz();
        let zirve = toplamlar.values().copied().max().unwrap_or(0);
        let ozet = DerinlikOzeti {
            zirve,
            ozyineli: ozyineli.is_some(),
            ozyineli_akis: None,
        };
        if self.ayarlar.taban_pencere == 0 {
            return Ok(ozet);
        }
        if let Some(ad) = &ozyineli {
            return Err(self.hata(format!(
                "Function '{ad}' is recursive; window budget cannot be guaranteed under a base window of {}",
                self.ayarlar.taban_pencere
            )));
        }
        let butce = self.ayarlar.kullanilabilir();
        // En derin akisi bulup adiyla bildir; siralama deterministik olsun.
        let mut asanlar: Vec<(&String, &usize)> =
            toplamlar.iter().filter(|(_, &d)| d > butce).collect();
        asanlar.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        if let Some((ad, &derinlik)) = asanlar.first() {
            return Err(self.hata(format!(
                "Function '{ad}' exceeds window budget: requires {derinlik} slots, but base window leaves only {butce} ({PENCERE_BOYU} - {})",
                self.ayarlar.taban_pencere
            )));
        }
        Ok(ozet)
    }

    /// Akış üretimine başlamadan önceki ortak hazırlık: çerçeve modeli, zirve,
    /// çağrı listesi ve yerleşim planı.
    fn akisi_hazirla(&mut self, ad: &str, parametre: usize) {
        self.cerceve.clear();
        self.zirve = 0;
        self.cagrilar.clear();
        self.cerceve_degiskenleri.clear();
        self.sonraki_cerceve_yuvasi = 1;
        self.cerceve_boyu = self.yerlesimi_planla(ad, parametre);
    }

    /// Üretimi biten akışın çerçeve ölçümünü saklar.
    fn olcumu_kaydet(&mut self, ad: &str) {
        let olcum = CerceveOlcumu {
            zirve: self.zirve,
            cagrilar: std::mem::take(&mut self.cagrilar),
        };
        self.olcumler.insert(ad.to_string(), olcum);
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
        // Cerceve degiskenlerinin kapsami da blokla sinirlidir. Yuva sayaci
        // geri alinmaz: her bildirim yerine kalici bir yuva ayrilir, boylece
        // ayni adi kullanan farkli bloklar birbirinin degerini ezmez.
        let cerceve_kapsami = self.cerceve_degiskenleri.len();
        let devam = self.govde_uret(govde)?;
        self.cerceve_degiskenleri.truncate(cerceve_kapsami);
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
                if self.cerceve_boyu.is_some() {
                    // Tahliye: deger cerceveye yazilir, pencere yuvasi serbest
                    // kalir. Donanimsal yigin derinligi artmaz.
                    let ofset = self.cerceve_degiskeni_ekle(name);
                    self.cerceveye_yaz(ofset);
                    return Ok(());
                }
                // Ustteki gecici artik degiskenin yuvasidir.
                self.cerceve.pop();
                self.it(Yuva::Degisken(name.clone()));
                Ok(())
            }
            FlowTarget::Assign(ad) => {
                self.yorum(format!("... ~> {ad}  (atama)"));
                self.ifade(expr)?;
                self.degiskene_yaz(ad)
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
                if self.cerceve_boyu.is_some() {
                    // Sonuclar en ustten geriye dogru cerceveye tahliye edilir.
                    for (_, ad) in hedefler.iter().rev() {
                        let ofset = self.cerceve_degiskeni_ekle(ad);
                        self.cerceveye_yaz(ofset);
                    }
                    return Ok(());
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
        if self.cerceve_boyu.is_some() {
            let ofset = self.cerceve_degiskeni_ekle(ad);
            self.cerceveye_yaz(ofset);
            return Ok(());
        }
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
        // Altprogram olarak derlenen `entry` cagirana `DON` ile doner ve
        // pencereyi girildigi derinlikte birakmak zorundadir; geride birakilan
        // her deger cagiranin yerellerini kaydirirdi.
        if !self.akis_icinde && self.ayarlar.altprogram && !ifadeler.is_empty() {
            return Err(self.hata(format!(
                "Subprogram entry cannot yield {} value(s); the caller expects a balanced window",
                ifadeler.len()
            )));
        }
        let temizlenecek = self.derinlik();
        self.yorum(format!("yield ({} deger)", ifadeler.len()));
        for ifade in ifadeler {
            self.ifade(ifade)?;
        }
        let m = ifadeler.len();
        let butce = self.ayarlar.kullanilabilir();
        if m + temizlenecek > butce {
            return Err(self.hata(format!(
                "Return needs {m} result(s) over {temizlenecek} frame slot(s); the hardware window holds only {butce}"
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
        if self.akis_icinde || self.ayarlar.altprogram {
            self.epilog_uret();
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
            Expr::Identifier(ad) => self.degiskeni_yukle(ad),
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
        self.degiskeni_yukle(target)?;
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
        if callee == GOMULU_AKIS_ADRESI {
            let Some(Expr::Identifier(ad)) = args.first() else {
                return Err(self.hata("akis_adresi takes a single flow name"));
            };
            self.akis_adresi_uret(ad);
            return Ok(1);
        }
        if callee == GOMULU_KESME_AC {
            self.komut(KomutTaslagi::KesmeAc);
            return Ok(0);
        }
        if callee == GOMULU_KESME_KAPAT {
            self.komut(KomutTaslagi::KesmeKapat);
            return Ok(0);
        }
        // Cagrilan akisin cercevesi bu derinligin uzerine biner.
        self.cagrilar.push((callee.to_string(), self.derinlik()));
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

    /// `akis_adresi(ad)`: akışın kod adresini yığına iter.
    ///
    /// `YUKLE` sabiti 22 bittir; kod adresi (`0x4000_0000 | ofset`) oraya
    /// sığmaz. Adres bu yüzden trambolinde olduğu gibi bir veri sözcüğüne
    /// konur ve oradan okunur.
    fn akis_adresi_uret(&mut self, ad: &str) {
        let etiket = format!("__adr_akis_{ad}");
        if self.adres_sozcukleri.insert(ad.to_string()) {
            self.veri.push(format!("{etiket}:"));
            self.veri.push(format!("    .kelime akis_{ad}"));
        }
        self.yorum(format!("akis_adresi({ad})"));
        self.komut(KomutTaslagi::YukleEtiket(etiket));
        self.it(Yuva::Gecici);
        self.komut(KomutTaslagi::Al {
            taban: 0,
            ofset: 0,
            hedef: Hedef::Yazmac(0),
        });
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
        // Asagidaki dizi gecicileri cerceve modeline girmeden iter; en derin
        // ani (tramb adresi + hedef ofseti + yamali kelime) zirveye yansitilir.
        self.zirve_guncelle(self.derinlik() + 2);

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
    fn cok_yerel_cerceveye_tahliye_edilir() {
        // Eskiden dokuz yerel "Value lives 8 slots deep" hatasi verirdi.
        // Artik pencereye sigmayan degiskenler @data cercevesine tasiniyor.
        let mut govde = String::new();
        for i in 0..9 {
            govde.push_str(&format!("    {i} ~> cell v{i}\n"));
        }
        govde.push_str("    @io[0xFE00] <~ (v0 + v8) as glyph\n");
        let kaynak = format!("entry main =>\n{govde}[: end :]");

        let (asm, istatistik) = tabanli_uret(&kaynak, 0).expect("tahliye ile derlenmeli");
        assert!(asm.contains("__cerceve_ptr"), "cerceve acilmali:\n{asm}");
        assert!(
            istatistik.derinlik.zirve <= PENCERE_BOYU,
            "tahliye sonrasi pencere derinligi dusmeli: {istatistik:?}"
        );

        // v0 + v8 = 8; ASCII 8 backspace, dogrudan bayt olarak gorunur.
        let (cikti, _) = kos(&kaynak);
        assert_eq!(cikti, vec![8]);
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

    // --- Altprogram kipi -------------------------------------------------------

    /// Kaynağı altprogram kipinde montaja çevirir.
    fn altprogram_montaji(kaynak: &str, eniyile: bool) -> String {
        let program = crate::dil::parse(kaynak, "alt.flow").expect("ayristirma");
        let bilgi = crate::dil::anlamsal::cozumle(&program, "alt.flow").expect("cozumleme");
        let ayarlar = UretimAyarlari {
            eniyile,
            altprogram: true,
            ..Default::default()
        };
        uret_ayarli(&program, &bilgi, "alt.flow", ayarlar)
            .expect("uretim basarili")
            .0
    }

    /// `giris_main` etiketinden sonraki ilk `DUR`/`DON`.
    fn girisin_sonlandiricisi(asm: &str) -> String {
        asm.lines()
            .skip_while(|s| !s.starts_with("giris_"))
            .map(str::trim)
            .find(|s| *s == "DUR" || *s == "DON")
            .unwrap_or_else(|| panic!("giris sonlandiricisi yok:\n{asm}"))
            .to_string()
    }

    #[test]
    fn altprogram_kipinde_entry_don_ile_biter() {
        let kaynak = tek_deger("    @io[0xFE00] <~ 65");
        assert_eq!(girisin_sonlandiricisi(&montaj(&kaynak)), "DUR");
        assert_eq!(girisin_sonlandiricisi(&altprogram_montaji(&kaynak, true)), "DON");
    }

    #[test]
    fn altprogram_entry_yerellerini_temizler() {
        // Uc yerel canli kalir; DON'dan once ucu de atilmalidir.
        let kaynak = "entry main =>\n    1 ~> cell a\n    2 ~> cell b\n                          3 ~> cell c\n    @io[0xFE00] <~ (a + b + c) as glyph\n[: end :]";
        let asm = altprogram_montaji(kaynak, false);
        let kuyruk: Vec<&str> = asm
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with(';'))
            .collect();
        let son = &kuyruk[kuyruk.len() - 4..];
        assert_eq!(son, ["AT", "AT", "AT", "DON"], "{asm}");
    }

    #[test]
    fn altprogram_donusu_eniyilemede_silinmez() {
        // Eniyileyicinin olu kod temizligi kuyruktaki DON'u kurban etmemeli.
        let kaynak = "entry main =>\n    0 ~> cell i\n                          loop i < 3 =>\n        @io[0xFE00] <~ 65\n                              i + 1 ~> i\n    [: end :]\n[: end :]";
        let asm = altprogram_montaji(kaynak, true);
        assert_eq!(girisin_sonlandiricisi(&asm), "DON", "{asm}");
    }

    #[test]
    fn altprogram_kipinde_yield_don_eder() {
        let kaynak = "entry main =>\n    @io[0xFE00] <~ 65\n    yield ()\n[: end :]";
        assert_eq!(girisin_sonlandiricisi(&montaj(kaynak)), "DUR");
        assert_eq!(girisin_sonlandiricisi(&altprogram_montaji(kaynak, true)), "DON");
    }

    #[test]
    fn altprogram_entry_deger_donduremez() {
        // Geride birakilan deger cagiranin pencere yuvalarini kaydirirdi.
        let program = crate::dil::parse("entry main =>\n    yield (7)\n[: end :]", "a.flow")
            .expect("ayristirma");
        let bilgi = crate::dil::anlamsal::cozumle(&program, "a.flow").expect("cozumleme");
        let ayarlar = UretimAyarlari {
            altprogram: true,
            ..Default::default()
        };
        let h = uret_ayarli(&program, &bilgi, "a.flow", ayarlar)
            .expect_err("deger donduren altprogram reddedilmeli")
            .mesaj;
        assert!(h.contains("Subprogram entry cannot yield"), "{h}");

        // Bagimsiz kipte ayni kaynak gecerlidir (karar 48).
        assert!(crate::dil::derle_metne("entry main =>\n    yield (7)\n[: end :]", "a.flow").is_ok());
    }

    // --- Taban pencere bütçesi -------------------------------------------------

    /// Kaynağı verilen taban pencereyle üretir.
    fn tabanli_uret(kaynak: &str, taban: usize) -> Result<(String, Istatistik), ParseError> {
        let program = crate::dil::parse(kaynak, "b.flow").expect("ayristirma");
        let bilgi = crate::dil::anlamsal::cozumle(&program, "b.flow").expect("cozumleme");
        uret_ayarli(
            &program,
            &bilgi,
            "b.flow",
            UretimAyarlari {
                taban_pencere: taban,
                ..Default::default()
            },
        )
    }

    /// Dört yerel tutan, başka hiçbir şey yapmayan giriş.
    fn dort_yerel() -> String {
        "entry main =>\n    1 ~> cell a\n    2 ~> cell b\n    \
         3 ~> cell c\n    4 ~> cell d\n[: end :]"
            .to_string()
    }

    #[test]
    fn taban_pencere_araligi_denetlenir() {
        for taban in 0..PENCERE_BOYU {
            let ayarlar = UretimAyarlari {
                taban_pencere: taban,
                ..Default::default()
            };
            assert!(ayarlar.dogrula().is_ok(), "taban {taban} gecerli olmali");
            assert_eq!(ayarlar.kullanilabilir(), PENCERE_BOYU - taban);
        }
        let ayarlar = UretimAyarlari {
            taban_pencere: PENCERE_BOYU,
            ..Default::default()
        };
        assert_eq!(
            ayarlar.dogrula().unwrap_err(),
            "Taban pencere degeri 0 ile 7 arasinda olmalidir (verilen: 8)"
        );
    }

    #[test]
    fn yerlesim_butceye_gore_secilir() {
        // Genis butcede dort yerel pencerede kalir.
        let (genis, ist_genis) = tabanli_uret(&dort_yerel(), 0).expect("uretim");
        assert!(
            !genis.split(".kod").nth(1).unwrap().contains("__cerceve_ptr"),
            "genis butcede cerceve acilmamali:\n{genis}"
        );
        assert_eq!(ist_genis.derinlik.zirve, 4);

        // Dar butcede (kullanilabilir 3) ayni dort yerel cerceveye tasinir.
        let (dar, ist_dar) = tabanli_uret(&dort_yerel(), 5).expect("tahliye ile derlenmeli");
        assert!(
            dar.split(".kod").nth(1).unwrap().contains("__cerceve_ptr"),
            "dar butcede cerceve acilmali:\n{dar}"
        );
        assert!(
            ist_dar.derinlik.zirve <= 3,
            "tahliye sonrasi zirve butceye sigmali: {ist_dar:?}"
        );
    }

    #[test]
    fn taban_sifirken_de_sigmayan_akis_tahliye_edilir() {
        // Taban bildirilmese bile sekiz yuvayi asan bir akis artik hata yerine
        // cerceve acar; dokulme donanima birakilmaz.
        let kaynak = "entry main =>\n    1 ~> cell a\n    2 ~> cell b\n    3 ~> cell c\n    \
                      4 ~> cell d\n    5 ~> cell e\n    6 ~> cell f\n    7 ~> cell g\n    \
                      8 ~> cell h\n    @io[0xFE00] <~ (a + h) as glyph\n[: end :]";
        let (asm, istatistik) = tabanli_uret(kaynak, 0).expect("tahliye ile derlenmeli");
        assert!(asm.split(".kod").nth(1).unwrap().contains("__cerceve_ptr"), "{asm}");
        assert!(istatistik.derinlik.zirve <= PENCERE_BOYU, "{istatistik:?}");
        let (cikti, _) = kos(kaynak);
        assert_eq!(cikti, vec![9]);
    }

    #[test]
    fn cerceve_isaretcisi_cagri_sonrasi_geri_sarilir() {
        // Sartname 5.A.1: prolog/epilog cifti isaretciyi ilk konumuna dondurur.
        let kaynak = "flow derin(cell x) -> (cell y) =>\n    \
                      x + 1 ~> cell a\n    a + 1 ~> cell b\n    a + b ~> cell c\n    \
                      yield (c)\n[: end :]\n\
                      entry main =>\n    \
                      @io[0xFE00] <~ derin(10) as glyph\n[: end :]";
        let asm = crate::dil::derle_metne_secenekli(kaynak, "c.flow", false)
            .map(|(a, _)| a)
            .expect("uretim");
        // Tahliye olmasi icin butceyi daralt.
        let asm = {
            let program = crate::dil::parse(kaynak, "c.flow").expect("ayristirma");
            let bilgi = crate::dil::anlamsal::cozumle(&program, "c.flow").expect("cozumleme");
            let _ = asm;
            uret_ayarli(
                &program,
                &bilgi,
                "c.flow",
                UretimAyarlari {
                    taban_pencere: 4,
                    ..Default::default()
                },
            )
            .expect("tahliye ile derlenmeli")
            .0
        };
        assert!(asm.contains("prolog:"), "{asm}");
        assert!(asm.contains("epilog:"), "{asm}");

        let ikili = crate::derleyici::derle(&asm).expect("montaj derlenmeli");
        let mut cpu = Cpu::yeni();
        let io = TamponIo::yeni();
        let cikti = io.cikti_tutamaci();
        cpu.io_ayarla(Box::new(io));
        cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
        cpu.calistir(100_000).expect("tuzaksiz bitmeli");

        // 10 + 1 = 11 (a), 12 (b), a + b = 23.
        assert_eq!(cikti.lock().unwrap().clone(), vec![23]);
        assert_eq!(
            cpu.bellek_oku(CERCEVE_PTR).unwrap(),
            CERCEVE_TABANI,
            "cerceve isaretcisi geri sarilmadi"
        );
    }

    #[test]
    fn tahliyeli_ozyineleme_her_cagrinin_cercevesini_korur() {
        // Sartname 5.A.3: her etkinlestirme kendi cercevesini alir.
        let kaynak = "flow topla(cell n) -> (cell s) =>\n    \
                      n ~> cell a\n    a * 2 ~> cell b\n    a + b ~> cell c\n    \
                      guard n > 0 else =>\n        yield (0)\n    [: end :]\n    \
                      topla(n - 1) ~> (cell alt)\n    \
                      yield (c + alt)\n[: end :]\n\
                      entry main =>\n    \
                      topla(4) ~> (cell t)\n    \
                      @io[0xFE00] <~ (t - 15) as glyph\n[: end :]";
        // Ozyineleme taban bildirilmeden derlenir; yerel sayisi cerceve acmaya
        // yeter (4 yerel + 1 parametre + 2 > 8 degil, bu yuzden taban veriyoruz
        // yerine yerel sayisini artiran bir gövde secildi).
        let program = crate::dil::parse(kaynak, "r.flow").expect("ayristirma");
        let bilgi = crate::dil::anlamsal::cozumle(&program, "r.flow").expect("cozumleme");
        let (asm, _) = uret_ayarli(&program, &bilgi, "r.flow", UretimAyarlari::default())
            .expect("uretim");
        let ikili = crate::derleyici::derle(&asm).expect("montaj derlenmeli");
        let mut cpu = Cpu::yeni();
        let io = TamponIo::yeni();
        let cikti = io.cikti_tutamaci();
        cpu.io_ayarla(Box::new(io));
        cpu.ikiliyi_yukle(&ikili).expect("ikili yuklenmeli");
        cpu.calistir(200_000).expect("tuzaksiz bitmeli");
        // c(n) = 3n; toplam = 3*(4+3+2+1) = 30; 30 - 15 = 15.
        assert_eq!(cikti.lock().unwrap().clone(), vec![15]);
        assert_eq!(cpu.bellek_oku(CERCEVE_PTR).unwrap(), CERCEVE_TABANI);
    }

    #[test]
    fn cagri_zinciri_tahliye_ile_duzlesir() {
        // Cagiran akisin yerelleri pencerede kalsaydi zincir birikirdi; taban
        // bildirildiginde cagri yapan akislarin degiskenleri cerceveye tasinir
        // ve zincir sabit kalir.
        let kaynak = "flow ic(cell x) -> (cell y) =>\n    yield (x + 1)\n[: end :]\n\
                      entry main =>\n    1 ~> cell a\n    2 ~> cell b\n    \
                      @io[0xFE00] <~ (ic(a) + ic(b)) as glyph\n[: end :]";

        let (_, genis) = tabanli_uret(kaynak, 0).expect("uretim");
        let (_, dar) = tabanli_uret(kaynak, 4).expect("tahliye ile derlenmeli");
        assert!(
            dar.derinlik.zirve < genis.derinlik.zirve,
            "tahliye zinciri kisaltmali: {} -> {}",
            genis.derinlik.zirve,
            dar.derinlik.zirve
        );
        assert!(dar.derinlik.zirve <= 4, "{dar:?}");

        // Cagri argumanlari pencereye sigmiyorsa tahliye de kurtaramaz.
        let iki_arg = "flow ikili(cell x, cell y) -> (cell z) =>\n    yield (x + y)\n[: end :]\n\
                       entry main =>\n    @io[0xFE00] <~ ikili(1, 2) as glyph\n[: end :]";
        assert!(
            tabanli_uret(iki_arg, 6).is_err(),
            "iki yuvalik butcede iki argumanli cagri yapilamaz"
        );
    }

    #[test]
    fn ozyineleme_taban_pencere_altinda_reddedilir() {
        let kaynak = "flow fib(cell n) -> (cell r) =>\n    \
                      guard n >= 2 else =>\n        yield (n)\n    [: end :]\n    \
                      yield (fib(n - 1) + fib(n - 2))\n[: end :]\n\
                      entry main =>\n    @io[0xFE00] <~ fib(5) as glyph\n[: end :]";
        // Taban 0'da ozyineleme serbesttir, yalnizca alt sinir olarak isaretlenir.
        let (_, istatistik) = tabanli_uret(kaynak, 0).expect("taban 0'da gecerli");
        assert!(istatistik.derinlik.ozyineli);
        // Taban bildirilince sifir-dokulme sozu verilemez.
        let hata = tabanli_uret(kaynak, 2)
            .expect_err("ozyineleme reddedilmeli")
            .mesaj;
        assert!(hata.contains("Function 'fib' is recursive"), "{hata}");
    }

    #[test]
    fn butceli_altprogram_yalnizca_kendi_yuvalarini_temizler() {
        // Sartname 5.A.3: cikistaki AT temizligi cagiranin taban yuvalarina
        // dokunmamalidir. Atilan yuva sayisi altprogramin KENDI yerelleri
        // kadardir -- ne 8, ne de butce kadar.
        //
        // Iki yerel secildi: taban 4 iken butce de 4'tur ve ifade gecicileriyle
        // birlikte tam dolar; ucuncu bir yerel butceyi asardi.
        let kaynak = "entry main =>\n    1 ~> cell a\n    2 ~> cell b\n    \
                      @io[0xFE00] <~ (a + b) as glyph\n[: end :]";
        let program = crate::dil::parse(kaynak, "b.flow").expect("ayristirma");
        let bilgi = crate::dil::anlamsal::cozumle(&program, "b.flow").expect("cozumleme");
        let (asm, istatistik) = uret_ayarli(
            &program,
            &bilgi,
            "b.flow",
            UretimAyarlari {
                eniyile: false,
                altprogram: true,
                taban_pencere: 4,
                ..Default::default()
            },
        )
        .expect("dort yuvaya sigmali");
        assert_eq!(istatistik.derinlik.zirve, 4);

        let kuyruk: Vec<&str> = asm
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with(';'))
            .collect();
        let son = &kuyruk[kuyruk.len() - 3..];
        assert_eq!(son, ["AT", "AT", "DON"], "{asm}");
        }

    #[test]
    fn kod_tabani_adres_yonergesi_uretir() {
        let program = crate::dil::parse(&tek_deger("    @io[0xFE00] <~ 65"), "t.flow").unwrap();
        let bilgi = crate::dil::anlamsal::cozumle(&program, "t.flow").unwrap();

        let (varsayilan, _) = uret_secenekli(&program, &bilgi, "t.flow", true).unwrap();
        assert!(!varsayilan.contains(".adres 0x2000"), "{varsayilan}");

        let ayarlar = UretimAyarlari {
            kod_tabani: 0x2000,
            ..Default::default()
        };
        let (tabanli, _) = uret_ayarli(&program, &bilgi, "t.flow", ayarlar).unwrap();
        assert!(tabanli.contains("\n.kod\n    .adres 0x2000\n"), "{tabanli}");
    }
}

