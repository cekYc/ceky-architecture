//! Ağ taşıyıcısının testleri.
//!
//! Hiçbiri dış internete çıkmaz: her test `127.0.0.1:0` üzerinde geçici bir
//! `TcpListener` kaldırır, işletim sisteminin verdiği boş porta bağlanır ve
//! dinleyici tek isteği yanıtlayıp kapanır. Çevrimdışı bir CI'da da koşar.

#![cfg(test)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use super::*;
use crate::cevre::wnic::{KONTROL_MOCK_MODU, WNIC_KOMUT_GET};
use crate::cevre::{
    MMIO_WNIC_DURUM, MMIO_WNIC_KOMUT, MMIO_WNIC_KONTROL, MMIO_WNIC_RAM_HEDEF, MMIO_WNIC_URL_PTR,
    MMIO_WNIC_UZUNLUK,
};
use crate::cpu::Cpu;
use crate::cevre::wnic::{Wnic, DURUM_HATA, DURUM_TAMAM};

/// Testlerin zaman aşımı: yerel bağlantı milisaniyeler sürer.
fn tasiyici() -> StandartAgTasiyici {
    StandartAgTasiyici::zaman_asimiyla(Duration::from_millis(500))
}

/// Tek bir isteği karşılayıp verilen ham yanıtı yazan geçici sunucu.
///
/// İstek satırını da geri döndürür ki gönderilen başlıklar sınanabilsin.
fn tek_seferlik_sunucu(yanit: &'static str) -> (u16, std::sync::mpsc::Receiver<String>) {
    let dinleyici = TcpListener::bind("127.0.0.1:0").expect("yerel port acilmali");
    let port = dinleyici.local_addr().unwrap().port();
    let (gonder, al) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if let Ok((mut akis, _)) = dinleyici.accept() {
            akis.set_read_timeout(Some(Duration::from_millis(500))).ok();
            let mut tampon = [0u8; 1024];
            let n = akis.read(&mut tampon).unwrap_or(0);
            let _ = gonder.send(String::from_utf8_lossy(&tampon[..n]).into_owned());
            let _ = akis.write_all(yanit.as_bytes());
        }
    });
    (port, al)
}

// --- URL ayrıştırma ----------------------------------------------------------

#[test]
fn url_semasi_konagi_portu_ve_yolu_ayrilir() {
    let a = adres_coz("http://127.0.0.1:8080/SELAM").unwrap();
    assert_eq!(a.sema, Sema::Http);
    assert_eq!(a.konak, "127.0.0.1");
    assert_eq!(a.port, 8080);
    assert_eq!(a.yol, "/SELAM");

    // Port yoksa şemanın varsayılanı.
    assert_eq!(adres_coz("http://ceky.org/x").unwrap().port, 80);
    assert_eq!(adres_coz("gemini://ceky.org/x").unwrap().port, 1965);
    // Yol yoksa "/".
    assert_eq!(adres_coz("http://ceky.org").unwrap().yol, "/");
}

#[test]
fn sema_buyuk_harfle_de_taninir() {
    // Terminal glifleri büyük harfe düşürdüğü için kullanıcı HTTP:// yazar.
    let a = adres_coz("HTTP://127.0.0.1:9/YOL").unwrap();
    assert_eq!(a.sema, Sema::Http);
    // Konak ve yol olduğu gibi korunur: yalnızca şema harf duyarsızdır.
    assert_eq!(a.yol, "/YOL");
}

#[test]
fn gecersiz_url_reddedilir() {
    assert!(adres_coz("ceky.org").is_none(), "sema yok");
    assert!(adres_coz("https://ceky.org").is_none(), "TLS desteklenmiyor");
    assert!(adres_coz("http://").is_none(), "konak yok");
    assert!(adres_coz("http://:80/").is_none(), "konak bos");
    assert!(adres_coz("http://a:port/").is_none(), "port sayi degil");
}

#[test]
fn metin_cr_ve_ascii_disi_baytlardan_arindirilir() {
    assert_eq!(metni_normalize(b"a\r\nb\r\n"), "a\nb\n");
    // 7 bitlik glif akisina cok baytli UTF-8 giremez.
    assert_eq!(metni_normalize("aüb".as_bytes()), "ab");
}

// --- HTTP taşıması -----------------------------------------------------------

#[test]
fn yerel_http_sunucusundan_govde_cekilir() {
    let (port, istekler) = tek_seferlik_sunucu("HTTP/1.0 200 OK\r\n\r\nMERHABA CEKY");
    let sonuc = tasiyici().getir(&format!("http://127.0.0.1:{port}/NOTLAR"));
    assert_eq!(sonuc, Ok((200, "MERHABA CEKY".to_string())));

    // Gonderilen istek HTTP/1.0 ve Connection: close olmali.
    let istek = istekler.recv_timeout(Duration::from_secs(2)).expect("istek");
    assert!(istek.starts_with("GET /NOTLAR HTTP/1.0\r\n"), "istek: {istek:?}");
    assert!(istek.contains("Host: 127.0.0.1\r\n"), "istek: {istek:?}");
    assert!(istek.contains("Connection: close\r\n"), "istek: {istek:?}");
}

#[test]
fn sunucunun_durum_kodu_aynen_korunur() {
    let (port, _) = tek_seferlik_sunucu("HTTP/1.0 404 Not Found\r\n\r\nyok");
    assert_eq!(
        tasiyici().getir(&format!("http://127.0.0.1:{port}/")),
        Ok((404, "yok".to_string()))
    );

    let (port, _) = tek_seferlik_sunucu("HTTP/1.0 500 Server Error\r\n\r\n");
    assert_eq!(
        tasiyici().getir(&format!("http://127.0.0.1:{port}/")),
        Ok((500, String::new()))
    );
}

#[test]
fn basliklar_govdeden_ayrilir_ve_cr_atilir() {
    let (port, _) = tek_seferlik_sunucu(
        "HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\n\r\nbir\r\niki\r\n",
    );
    assert_eq!(
        tasiyici().getir(&format!("http://127.0.0.1:{port}/")),
        Ok((200, "bir\niki\n".to_string())),
        "basliklar govdeye sizmamali, CR dusmeli"
    );
}

#[test]
fn bozuk_yanit_502_verir() {
    // Bos satir yok: baslik ile govde ayrilamaz.
    let (port, _) = tek_seferlik_sunucu("bu bir HTTP yaniti degil");
    assert_eq!(
        tasiyici().getir(&format!("http://127.0.0.1:{port}/")),
        Err(KOD_BOZUK_YANIT)
    );

    // Durum satirinda kod yok.
    let (port, _) = tek_seferlik_sunucu("HTTP/1.0\r\n\r\ngovde");
    assert_eq!(
        tasiyici().getir(&format!("http://127.0.0.1:{port}/")),
        Err(KOD_BOZUK_YANIT)
    );
}

#[test]
fn kapali_port_504_verir() {
    // Dinleyiciyi hemen kapat: port artik bos.
    let dinleyici = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = dinleyici.local_addr().unwrap().port();
    drop(dinleyici);
    assert_eq!(
        tasiyici().getir(&format!("http://127.0.0.1:{port}/")),
        Err(KOD_ZAMAN_ASIMI)
    );
}

#[test]
fn desteklenmeyen_sema_400_verir() {
    assert_eq!(tasiyici().getir("https://ceky.org/"), Err(KOD_GECERSIZ_URL));
    assert_eq!(tasiyici().getir("ceky.org"), Err(KOD_GECERSIZ_URL));
}

#[test]
fn govde_azami_uzunlukta_kesilir() {
    let (port, _) = tek_seferlik_sunucu(
        "HTTP/1.0 200 OK\r\n\r\nABCDEFGHIJKLMNOPQRSTUVWXYZ",
    );
    let mut t = tasiyici();
    t.azami_govde = 5;
    assert_eq!(
        t.getir(&format!("http://127.0.0.1:{port}/")),
        Ok((200, "ABCDE".to_string())),
        "sonsuz akis bellegi doldurmamali"
    );
}

// --- Düz TCP Gemini ----------------------------------------------------------

#[test]
fn duz_tcp_gemini_kapsulunden_veri_cekilir() {
    // Standart Gemini TLS ister; bu yerel sahte kapsul duz TCP konusur.
    let (port, istekler) =
        tek_seferlik_sunucu("20 text/gemini\r\n# Baslik\n=> /x Link\n");
    let url = format!("gemini://127.0.0.1:{port}/kapsul");
    let sonuc = tasiyici().getir(&url);
    // Iki haneli Gemini kodu uc haneli alana on ile carpilarak olceklenir.
    assert_eq!(sonuc, Ok((200, "# Baslik\n=> /x Link\n".to_string())));

    // Gemini istegi ciplak URL + CRLF'tir.
    let istek = istekler.recv_timeout(Duration::from_secs(2)).expect("istek");
    assert_eq!(istek, format!("{url}\r\n"));
}

#[test]
fn gemini_hata_kodu_da_olceklenir() {
    let (port, _) = tek_seferlik_sunucu("51 Not Found\r\n");
    assert_eq!(
        tasiyici().getir(&format!("gemini://127.0.0.1:{port}/yok")),
        Ok((510, String::new()))
    );
}

// --- WNIC ile uçtan uca ------------------------------------------------------

#[test]
fn wnic_gercek_soketten_veri_ceker() {
    // Şartnamenin doğrulama senaryosu: taşıyıcı takılı bir makinede
    // WNIC_KOMUT_GET yerel sunucudan gövdeyi çekip DMA ile RAM'e döker.
    let (port, _) = tek_seferlik_sunucu("HTTP/1.0 200 OK\r\n\r\nMERHABA CEKY");
    let url = format!("HTTP://127.0.0.1:{port}/");

    let mut cpu = Cpu::yeni();
    cpu.ag_tasiyici_tak(Some(Box::new(tasiyici())));
    for (i, &sozcuk) in Wnic::govde_paketle(&url).iter().enumerate() {
        cpu.ram_yaz(0x0800 + i as u32, sozcuk).unwrap();
    }
    cpu.bellek_yaz(MMIO_WNIC_URL_PTR, 0x0800).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_RAM_HEDEF, 0x0900).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_UZUNLUK, 64).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET).unwrap();

    assert_eq!(
        cpu.bellek_oku(MMIO_WNIC_DURUM).unwrap() & DURUM_TAMAM,
        DURUM_TAMAM
    );
    assert_eq!(cpu.wnic().durum_kodu(), 200);
    // "MERHABA CEKY" = 12 glif -> 3 sozcuk.
    assert_eq!(cpu.bellek_oku(MMIO_WNIC_UZUNLUK).unwrap(), 3);
    let sozcuk = cpu.ram_oku(0x0900).unwrap();
    assert_eq!(sozcuk & 0x7F, b'M' as u32);
    assert_eq!((sozcuk >> 7) & 0x7F, b'E' as u32);
    assert_eq!((sozcuk >> 14) & 0x7F, b'R' as u32);
}

#[test]
fn mock_modu_tasiyiciyi_devre_disi_birakir() {
    // Mock biti kuruluysa gercek soket hic acilmaz: testler determinist kalir.
    let mut cpu = Cpu::yeni();
    cpu.ag_tasiyici_tak(Some(Box::new(tasiyici())));
    cpu.wnic_mock_ekle("http://127.0.0.1:1/", "MOCK");
    cpu.bellek_yaz(MMIO_WNIC_KONTROL, KONTROL_MOCK_MODU).unwrap();
    for (i, &s) in Wnic::govde_paketle("http://127.0.0.1:1/").iter().enumerate() {
        cpu.ram_yaz(0x0800 + i as u32, s).unwrap();
    }
    cpu.bellek_yaz(MMIO_WNIC_URL_PTR, 0x0800).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_RAM_HEDEF, 0x0900).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_UZUNLUK, 64).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET).unwrap();

    assert_eq!(cpu.wnic().durum_kodu(), 200);
    assert_eq!(cpu.ram_oku(0x0900).unwrap() & 0x7F, b'M' as u32);
}

#[test]
fn tasiyici_hatasi_wnic_durumuna_yansir() {
    let dinleyici = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = dinleyici.local_addr().unwrap().port();
    drop(dinleyici);

    let mut cpu = Cpu::yeni();
    cpu.ag_tasiyici_tak(Some(Box::new(tasiyici())));
    let url = format!("http://127.0.0.1:{port}/");
    for (i, &s) in Wnic::govde_paketle(&url).iter().enumerate() {
        cpu.ram_yaz(0x0800 + i as u32, s).unwrap();
    }
    cpu.bellek_yaz(MMIO_WNIC_URL_PTR, 0x0800).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_RAM_HEDEF, 0x0900).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_UZUNLUK, 64).unwrap();
    cpu.bellek_yaz(MMIO_WNIC_KOMUT, WNIC_KOMUT_GET).unwrap();

    assert_eq!(
        cpu.bellek_oku(MMIO_WNIC_DURUM).unwrap() & DURUM_HATA,
        DURUM_HATA
    );
    assert_eq!(cpu.wnic().durum_kodu(), KOD_ZAMAN_ASIMI);
}
