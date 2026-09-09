//! Sanal ağ kartı (WNIC — Word-Net Interface Controller).
//!
//! CEKY-31 çekirdeği TCP el sıkışması, paket kaybı, pencere boyutu ya da TLS
//! ile ilgilenmez: taşıma ve uygulama katmanının tamamı donanım tarafındadır.
//! Çekirdeğin gördüğü tek şey **sözcük** düzeyinde bir arayüzdür — URL
//! `@data`'da 4 glif/sözcük paketli durur, gelen gövde yine 4 glif/sözcük
//! paketli olarak `@data`'ya DMA ile dökülür. Böylece 8 bitlik oktet akışı
//! mimariye hiç girmez.
//!
//! # Bu yapıda canlı ağ yok
//!
//! Şartname HTTP/Gemini'den veri çekmeyi tarif ediyor. Bu derlemede WNIC
//! **kendi başına hiçbir dış bağlantı açmaz**: taşıma katmanı
//! [`AgTasiyici`] ile ana bilgisayardan takılır, takılı taşıyıcı yoksa istek
//! `503` ile döner. Gerekçe iki katlı:
//!
//! * Çekirdek bağımlılıksızdır (`cargo build --no-default-features --lib`);
//!   gerçek bir HTTP istemcisi DNS, TLS ve zaman aşımı taşıyan büyük bir
//!   bağımlılık ağacı demektir.
//! * Şartnamenin kendisi bütün testleri mock üzerinden tanımlıyor; öykünücü
//!   testleri koşarken kendiliğinden dışarı bağlantı açmamalı.
//!
//! `MOCK_MODU` biti kurulduğunda istekler dahili tabloya
//! ([`Wnic::mock_ekle`]) düşer. Ana bilgisayar isterse [`AgTasiyici`]
//! uygulayıp gerçek bir istemci takabilir; donanım tarafında değişecek bir şey
//! yoktur.

use std::collections::HashMap;

/// `WNIC_KOMUT`: URL'deki kaynağı çek ve DMA aktarımını başlat.
pub const WNIC_KOMUT_GET: u32 = 1;
/// `WNIC_KOMUT`: süren işlemi sonlandır.
pub const WNIC_KOMUT_IPTAL: u32 = 2;
/// `WNIC_KOMUT`: hata ve hazır bayraklarını sıfırla.
pub const WNIC_KOMUT_TEMIZLE: u32 = 3;

/// `WNIC_DURUM` bit 0: aktarım sürüyor.
///
/// Aktarım `WNIC_KOMUT` yazmasının içinde tamamlandığı için program bu biti
/// hiçbir zaman gözlemleyemez; yoklama döngüleri yine de doğru çalışır
/// (disk denetleyicisiyle aynı model).
pub const DURUM_MESGUL: u32 = 1 << 0;
/// `WNIC_DURUM` bit 1: veri RAM'e döküldü.
pub const DURUM_TAMAM: u32 = 1 << 1;
/// `WNIC_DURUM` bit 2: bağlantı hatası, zaman aşımı ya da geçersiz URL.
pub const DURUM_HATA: u32 = 1 << 2;
/// Protokol durum kodunun `WNIC_DURUM` içindeki kaydırma miktarı.
pub const DURUM_KOD_KAYDIRMA: u32 = 3;
/// Protokol durum kodunun bit genişliği (bit 3..15).
pub const DURUM_KOD_MASKESI: u32 = 0x1FFF;

/// `WNIC_KONTROL` bit 0: iş bitince ya da hatada IRQ4 üret.
pub const KONTROL_IRQ4_IZIN: u32 = 1 << 0;
/// `WNIC_KONTROL` bit 1: dahili mock yanıtlarını devreye al.
pub const KONTROL_MOCK_MODU: u32 = 1 << 1;

/// Ana bilgisayarın taktığı ağ taşıyıcısı.
///
/// Donanım yalnızca "şu URL'yi getir" der; taşıma protokolü, yönlendirme ve
/// şifreleme bu arayüzün arkasındadır.
pub trait AgTasiyici: Send {
    /// Kaynağı getirir. `Ok((kod, gövde))` ya da `Err(kod)`.
    fn getir(&mut self, url: &str) -> Result<(u32, String), u32>;
}

/// Sanal ağ kartının durumu.
pub struct Wnic {
    /// URL tamponunun `@data` adresi.
    pub url_ptr: u32,
    /// Yanıt gövdesinin yazılacağı `@data` adresi.
    pub ram_hedef: u32,
    /// İstemci tamponunun kabul ettiği azami sözcük sayısı.
    pub azami_kapasite: u32,
    /// Son aktarımda RAM'e yazılan sözcük sayısı.
    pub aktarilan_uzunluk: u32,
    /// Bayraklar ve protokol durum kodu.
    pub durum: u32,
    /// IRQ izni ve mock modu.
    pub kontrol: u32,
    /// Mock modundaki yanıt tablosu.
    pub mock_yanitlar: HashMap<String, String>,
    /// Ana bilgisayarın taktığı gerçek taşıyıcı; yoksa istekler `503` döner.
    pub tasiyici: Option<Box<dyn AgTasiyici>>,
}

impl Default for Wnic {
    fn default() -> Self {
        Self::yeni()
    }
}

impl std::fmt::Debug for Wnic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wnic")
            .field("url_ptr", &self.url_ptr)
            .field("ram_hedef", &self.ram_hedef)
            .field("azami_kapasite", &self.azami_kapasite)
            .field("aktarilan_uzunluk", &self.aktarilan_uzunluk)
            .field("durum", &self.durum)
            .field("kontrol", &self.kontrol)
            .field("mock_sayisi", &self.mock_yanitlar.len())
            .field("tasiyici", &self.tasiyici.is_some())
            .finish()
    }
}

/// Bir isteğin donanım tarafındaki sonucu.
pub enum Sonuc {
    /// Gövde paketlenip RAM'e yazılmaya hazır.
    Govde { kod: u32, sozcukler: Vec<u32> },
    /// Aktarım yapılmadı; yalnızca hata bayrağı ve durum kodu kurulur.
    Hata { kod: u32 },
}

impl Wnic {
    pub fn yeni() -> Self {
        Self {
            url_ptr: 0,
            ram_hedef: 0,
            azami_kapasite: 0,
            aktarilan_uzunluk: 0,
            durum: 0,
            kontrol: 0,
            mock_yanitlar: HashMap::new(),
            tasiyici: None,
        }
    }

    /// Mock tablosuna bir yanıt ekler.
    pub fn mock_ekle(&mut self, url: &str, govde: &str) {
        self.mock_yanitlar
            .insert(url.to_string(), govde.to_string());
    }

    /// Durum kodunu bayraklarla birlikte yazar.
    fn durumu_kur(&mut self, bayraklar: u32, kod: u32) {
        self.durum = bayraklar | ((kod & DURUM_KOD_MASKESI) << DURUM_KOD_KAYDIRMA);
    }

    /// `WNIC_DURUM` içindeki protokol durum kodu.
    pub fn durum_kodu(&self) -> u32 {
        (self.durum >> DURUM_KOD_KAYDIRMA) & DURUM_KOD_MASKESI
    }

    /// Paketli glif tamponundan URL dizgisini çözer.
    ///
    /// Sıfır glif dizgiyi sonlandırır. `oku`, tek bir `@data` sözcüğünü
    /// döndürür; okunamayan bir adres dizgiyi orada bitirir — donanım
    /// çekirdeğin bellek sınırlarını aşamaz.
    pub fn url_coz(oku: impl Fn(u32) -> Option<u32>, ptr: u32, azami_glif: usize) -> String {
        let mut url = String::new();
        let mut i = 0usize;
        while url.len() < azami_glif {
            let Some(sozcuk) = oku(ptr + (i / 4) as u32) else {
                break;
            };
            let glif = ((sozcuk >> ((i % 4) * 7)) & 0x7F) as u8;
            if glif == 0 {
                break;
            }
            url.push(glif as char);
            i += 1;
        }
        url
    }

    /// Metni 4 glif/sözcük olarak paketler; son sözcüğün boş yuvaları sıfırdır.
    ///
    /// ASCII olmayan baytlar düşürülür: kuyruk 7 bitlik glif taşır ve UTF-8'in
    /// çok baytlı dizileri paketleme düzeninde anlamsız olurdu.
    pub fn govde_paketle(govde: &str) -> Vec<u32> {
        let glifler: Vec<u32> = govde
            .bytes()
            .filter(u8::is_ascii)
            .map(|b| (b & 0x7F) as u32)
            .collect();
        glifler
            .chunks(4)
            .map(|parca| {
                parca
                    .iter()
                    .enumerate()
                    .fold(0u32, |acc, (k, &g)| acc | (g << (k * 7)))
            })
            .collect()
    }

    /// İsteği çözümler; RAM'e yazma işi çağırana (işlemciye) aittir.
    pub fn getir(&mut self, url: &str) -> Sonuc {
        if url.is_empty() {
            return Sonuc::Hata { kod: 400 };
        }
        if self.kontrol & KONTROL_MOCK_MODU != 0 {
            return match self.mock_yanitlar.get(url) {
                Some(govde) => Sonuc::Govde {
                    kod: 200,
                    sozcukler: Self::govde_paketle(govde),
                },
                None => Sonuc::Hata { kod: 404 },
            };
        }
        match self.tasiyici.as_mut() {
            Some(tasiyici) => match tasiyici.getir(url) {
                Ok((kod, govde)) => Sonuc::Govde {
                    kod,
                    sozcukler: Self::govde_paketle(&govde),
                },
                Err(kod) => Sonuc::Hata { kod },
            },
            // Taşıyıcı takılı değil: donanımın kendi TCP/IP yığını yok.
            None => Sonuc::Hata { kod: 503 },
        }
    }

    /// Bayrakları ve aktarım sayacını sıfırlar (`DURUM_TEMIZLE`).
    pub fn temizle(&mut self) {
        self.durum = 0;
        self.aktarilan_uzunluk = 0;
    }

    /// Başarılı aktarımı işaretler.
    pub fn tamamlandi(&mut self, kod: u32, uzunluk: u32) {
        self.aktarilan_uzunluk = uzunluk;
        self.durumu_kur(DURUM_TAMAM, kod);
    }

    /// Hatalı aktarımı işaretler.
    pub fn hata(&mut self, kod: u32) {
        self.aktarilan_uzunluk = 0;
        self.durumu_kur(DURUM_HATA, kod);
    }

    /// İş bitiminde IRQ4 üretilmeli mi?
    pub fn kesme_ister(&self) -> bool {
        self.kontrol & KONTROL_IRQ4_IZIN != 0
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn url_paketli_gliflerden_cozulur() {
        // "ceky.org" -> iki sozcuk, ucuncude sonlandirici sifir.
        let sozcukler = Wnic::govde_paketle("ceky.org");
        assert_eq!(sozcukler.len(), 2);
        let oku = |a: u32| sozcukler.get(a as usize).copied().or(Some(0));
        assert_eq!(Wnic::url_coz(oku, 0, 64), "ceky.org");
    }

    #[test]
    fn url_sinir_disinda_biter() {
        // Okunamayan adres dizgiyi bitirir; donanim bellek disina tasmaz.
        let oku = |a: u32| if a == 0 { Some(0x41) } else { None };
        assert_eq!(Wnic::url_coz(oku, 0, 64), "A");
    }

    #[test]
    fn govde_dort_glifte_paketlenir() {
        // "CEKY-31 OS" = 10 glif -> 3 sozcuk, sonuncusu sifirla dolgulu.
        let s = Wnic::govde_paketle("CEKY-31 OS");
        assert_eq!(s.len(), 3);
        assert_eq!(s[0] & 0x7F, b'C' as u32);
        assert_eq!((s[0] >> 21) & 0x7F, b'Y' as u32);
        assert_eq!(s[2] & 0x7F, b'O' as u32);
        assert_eq!((s[2] >> 7) & 0x7F, b'S' as u32);
        assert_eq!((s[2] >> 14) & 0x7F, 0, "kalan yuvalar sifir");
        assert_eq!((s[2] >> 21) & 0x7F, 0);
    }

    #[test]
    fn ascii_olmayan_baytlar_dusurulur() {
        // 7 bitlik glif kuyruguna cok baytli UTF-8 dizisi giremez.
        assert_eq!(Wnic::govde_paketle("aüb"), Wnic::govde_paketle("ab"));
    }

    #[test]
    fn mock_modu_tabloya_duser() {
        let mut w = Wnic::yeni();
        w.kontrol = KONTROL_MOCK_MODU;
        w.mock_ekle("test", "AB");
        assert!(matches!(w.getir("test"), Sonuc::Govde { kod: 200, .. }));
        assert!(matches!(w.getir("yok"), Sonuc::Hata { kod: 404 }));
        assert!(matches!(w.getir(""), Sonuc::Hata { kod: 400 }));
    }

    #[test]
    fn tasiyicisiz_istek_503_doner() {
        // Donanimin kendi TCP/IP yiginini yok; mock kapaliyken istek reddedilir.
        let mut w = Wnic::yeni();
        w.mock_ekle("test", "AB");
        assert!(matches!(w.getir("test"), Sonuc::Hata { kod: 503 }));
    }

    #[test]
    fn durum_kodu_bit3ten_baslar() {
        let mut w = Wnic::yeni();
        w.tamamlandi(200, 5);
        assert_eq!(w.durum & DURUM_TAMAM, DURUM_TAMAM);
        assert_eq!(w.durum_kodu(), 200);
        assert_eq!(w.aktarilan_uzunluk, 5);
        w.hata(404);
        assert_eq!(w.durum & DURUM_HATA, DURUM_HATA);
        assert_eq!(w.durum_kodu(), 404);
        assert_eq!(w.aktarilan_uzunluk, 0, "hatada uzunluk sifirlanir");
        w.temizle();
        assert_eq!(w.durum, 0);
    }
}

#[cfg(test)]
#[path = "wnic_testleri.rs"]
mod entegrasyon;
