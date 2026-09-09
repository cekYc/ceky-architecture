//! Yalnızca `std::net` kullanan HTTP/1.0 ağ taşıyıcısı.
//!
//! [`crate::cevre::wnic::AgTasiyici`] arayüzünün gerçek soket açan
//! uygulamasıdır. Hiçbir harici bağımlılık kullanmaz: `--no-default-features`
//! ile derlenen çekirdek bu dosyayı da içerir.
//!
//! # Neden senkron ve HTTP/1.0?
//!
//! * **Asenkron yok.** Öykünücü döngüsü tek iş parçacıklı ve deterministiktir;
//!   arka planda dönen bir çalışma zamanı bu iki özelliği de bozardı. Bunun
//!   yerine kısa zaman aşımlı, bloklayan bir soket kullanılır — WNIC aktarımı
//!   zaten `WNIC_KOMUT` yazmasının içinde atomik biter.
//! * **HTTP/1.0 + `Connection: close`.** HTTP/1.1'in `chunked` gövde
//!   kodlaması ve kalıcı bağlantıları, gövdenin nerede bittiğini anlamak için
//!   ayrı bir durum makinesi ister. 1.0'da sunucu gövdeyi verip bağlantıyı
//!   kapatır: "dosyanın sonu" ile "gövdenin sonu" aynı şeydir.
//!
//! # Bilinen sınırlar
//!
//! * **TLS yok.** `https://` desteklenmez; `gemini://` yalnızca **düz TCP**
//!   üzerinden konuşur (standart Gemini TLS zorunlu kılar), yani yerel bir
//!   sahte kapsülle çalışır. Çekirdeğe TLS eklemek yüzlerce satırlık bir
//!   bağımlılık demekti.
//! * **DNS çözümlemesi zaman aşımsızdır.** `std` bunun için bir arayüz
//!   vermiyor; bağlantı ve okuma zaman aşımları uygulanır, ad çözümlemesi
//!   işletim sisteminin çözücüsüne bırakılır. IP adresi verildiğinde bu adım
//!   hiç çalışmaz.
//! * **Gövde [`StandartAgTasiyici::azami_govde`] baytında kesilir.** Sonsuz
//!   bir akışın belleği doldurmasını engeller; WNIC'in kendi kapasite denetimi
//!   bunun üstüne biner.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::cevre::wnic::AgTasiyici;

/// Bağlantı kurulamadı ya da zaman aşımına uğradı.
pub const KOD_ZAMAN_ASIMI: u32 = 504;
/// Yanıt başlığı ayrıştırılamadı.
pub const KOD_BOZUK_YANIT: u32 = 502;
/// Şema tanınmadı ya da URL bozuk.
pub const KOD_GECERSIZ_URL: u32 = 400;

/// Desteklenen şemalar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sema {
    /// `http://` — varsayılan port 80.
    Http,
    /// `gemini://` — varsayılan port 1965, **TLS'siz** düz TCP.
    Gemini,
}

impl Sema {
    fn varsayilan_port(self) -> u16 {
        match self {
            Sema::Http => 80,
            Sema::Gemini => 1965,
        }
    }
}

/// Çözümlenmiş URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adres {
    pub sema: Sema,
    pub konak: String,
    pub port: u16,
    pub yol: String,
}

/// URL dizgisini şema, konak, port ve yola ayırır.
///
/// Şema büyük/küçük harf duyarsızdır: terminal glifleri büyük harfe
/// düşürdüğü için kullanıcı `HTTP://...` yazar.
pub fn adres_coz(url: &str) -> Option<Adres> {
    let kucuk = url.to_ascii_lowercase();
    let (sema, kalan) = if let Some(k) = kucuk.strip_prefix("http://") {
        (Sema::Http, &url[url.len() - k.len()..])
    } else if let Some(k) = kucuk.strip_prefix("gemini://") {
        (Sema::Gemini, &url[url.len() - k.len()..])
    } else {
        return None;
    };

    // Yol ilk '/' karakterinden başlar; yoksa "/".
    let (yetki, yol) = match kalan.find('/') {
        Some(i) => (&kalan[..i], &kalan[i..]),
        None => (kalan, "/"),
    };
    if yetki.is_empty() {
        return None;
    }

    // IPv6 köşeli parantez biçimi desteklenmiyor: ':' varsa port kabul edilir.
    let (konak, port) = match yetki.rsplit_once(':') {
        Some((k, p)) => (k, p.parse::<u16>().ok()?),
        None => (yetki, sema.varsayilan_port()),
    };
    if konak.is_empty() {
        return None;
    }

    Some(Adres {
        sema,
        konak: konak.to_string(),
        port,
        yol: yol.to_string(),
    })
}

/// Ham baytları 7-bit glif akışına indirger.
///
/// `\r` düşürülür (CEKY metni yalnızca `\n` bilir), ASCII olmayan baytlar da:
/// paket 7 bitlik glif taşır, çok baytlı UTF-8 dizileri bu düzende anlamsız
/// olurdu.
pub fn metni_normalize(ham: &[u8]) -> String {
    ham.iter()
        .filter(|&&b| b != b'\r' && b.is_ascii())
        .map(|&b| b as char)
        .collect()
}

/// Gerçek soket açan taşıyıcı.
pub struct StandartAgTasiyici {
    /// Bağlantı, okuma ve yazma için zaman aşımı.
    pub zaman_asimi: Duration,
    /// Okunacak azami gövde uzunluğu (bayt).
    pub azami_govde: usize,
}

impl Default for StandartAgTasiyici {
    fn default() -> Self {
        Self::yeni()
    }
}

impl StandartAgTasiyici {
    /// Varsayılan ayarlar: 1500 ms zaman aşımı, 64 KiB gövde sınırı.
    pub fn yeni() -> Self {
        Self {
            zaman_asimi: Duration::from_millis(1500),
            azami_govde: 64 * 1024,
        }
    }

    /// Zaman aşımını değiştirir (testler kısa tutar).
    pub fn zaman_asimiyla(zaman_asimi: Duration) -> Self {
        Self {
            zaman_asimi,
            ..Self::yeni()
        }
    }

    /// Soketi açar ve üç zaman aşımını da kurar.
    fn baglan(&self, adres: &Adres) -> Option<TcpStream> {
        let hedef = format!("{}:{}", adres.konak, adres.port)
            .to_socket_addrs()
            .ok()?
            .next()?;
        let soket = TcpStream::connect_timeout(&hedef, self.zaman_asimi).ok()?;
        soket.set_read_timeout(Some(self.zaman_asimi)).ok()?;
        soket.set_write_timeout(Some(self.zaman_asimi)).ok()?;
        Some(soket)
    }

    /// İsteği yazar ve yanıtın tamamını okur.
    ///
    /// Zaman aşımı yarıda kesse bile o ana kadar okunan baytlar döner:
    /// `Connection: close` protokolünde kısmi yanıt da anlamlı bir gövdedir.
    fn konus(&self, mut soket: TcpStream, istek: &[u8]) -> Option<Vec<u8>> {
        soket.write_all(istek).ok()?;
        soket.flush().ok()?;
        let mut ham = Vec::new();
        let sonuc = soket
            .take(self.azami_govde as u64 + 1024)
            .read_to_end(&mut ham);
        match sonuc {
            Ok(_) => Some(ham),
            // Zaman aşımı: elde ne varsa onunla devam et.
            Err(_) if !ham.is_empty() => Some(ham),
            Err(_) => None,
        }
    }

    fn http_getir(&self, adres: &Adres) -> Result<(u32, String), u32> {
        let soket = self.baglan(adres).ok_or(KOD_ZAMAN_ASIMI)?;
        let istek = format!(
            "GET {} HTTP/1.0\r\nHost: {}\r\nConnection: close\r\n\r\n",
            adres.yol, adres.konak
        );
        let ham = self.konus(soket, istek.as_bytes()).ok_or(KOD_ZAMAN_ASIMI)?;

        // Başlık ile gövde ilk boş satırla ayrılır.
        let ayrac = ham
            .windows(4)
            .position(|p| p == b"\r\n\r\n")
            .ok_or(KOD_BOZUK_YANIT)?;
        let baslik = metni_normalize(&ham[..ayrac]);
        let kod = baslik
            .lines()
            .next()
            .and_then(|satir| satir.split_whitespace().nth(1))
            .and_then(|k| k.parse::<u32>().ok())
            .ok_or(KOD_BOZUK_YANIT)?;

        let govde = &ham[ayrac + 4..];
        let govde = &govde[..govde.len().min(self.azami_govde)];
        Ok((kod, metni_normalize(govde)))
    }

    /// Düz TCP üzerinden Gemini.
    ///
    /// Standart Gemini TLS zorunlu kılar; bu uygulama yerel bir sahte kapsülle
    /// konuşur. Gemini'nin iki haneli durum kodu, terminalin üç haneli alanına
    /// **on ile çarpılarak** ölçeklenir: `20` → `200`, `51` → `510`.
    fn gemini_getir(&self, adres: &Adres, url: &str) -> Result<(u32, String), u32> {
        let soket = self.baglan(adres).ok_or(KOD_ZAMAN_ASIMI)?;
        let istek = format!("{url}\r\n");
        let ham = self.konus(soket, istek.as_bytes()).ok_or(KOD_ZAMAN_ASIMI)?;

        // Yanıt: "<iki haneli kod> <meta>\r\n<govde>"
        let ayrac = ham
            .windows(2)
            .position(|p| p == b"\r\n")
            .ok_or(KOD_BOZUK_YANIT)?;
        let baslik = metni_normalize(&ham[..ayrac]);
        let kod: u32 = baslik
            .split_whitespace()
            .next()
            .and_then(|k| k.parse().ok())
            .ok_or(KOD_BOZUK_YANIT)?;

        let govde = &ham[ayrac + 2..];
        let govde = &govde[..govde.len().min(self.azami_govde)];
        Ok((kod * 10, metni_normalize(govde)))
    }
}

impl AgTasiyici for StandartAgTasiyici {
    fn getir(&mut self, url: &str) -> Result<(u32, String), u32> {
        let adres = adres_coz(url).ok_or(KOD_GECERSIZ_URL)?;
        match adres.sema {
            Sema::Http => self.http_getir(&adres),
            Sema::Gemini => self.gemini_getir(&adres, url),
        }
    }
}

#[cfg(test)]
#[path = "ag_tasiyici_testleri.rs"]
mod testler;
