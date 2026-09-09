//! `ceky izle` — terminal tabanlı canlı hata ayıklayıcı.
//!
//! Emülatörü adım adım yürütür ve durumunu dört panelde gösterir: sökülmüş
//! kod, yığın penceresi, işlemci/MMIO durumu ve programın konsol çıktısı.
//! Program çıktısı gerçek terminale değil bir [`TamponIo`] tamponuna gider,
//! böylece arayüz bozulmaz.
//!
//! Bu modül yalnızca `tui` özelliği açıkken derlenir; emülatör çekirdeği
//! harici bağımlılık kullanmaya devam eder.
//!
//! ## Kontroller
//!
//! | Tuş | İşlev |
//! | --- | --- |
//! | `Boşluk` / `s` | Tek komut adımı |
//! | `c` | Kesme noktasına kadar sürekli yürüt |
//! | `p` | Duraklat |
//! | `b` | Seçili adreste kesme noktasını aç/kapat |
//! | `r` | İşlemciyi sıfırla ve programı yeniden yükle |
//! | `↑` `↓` `PgUp` `PgDn` | Kod panelinde gezin |
//! | `g` / `Home` | İmleci `SK`'ye kilitle |
//! | `q` / `Esc` | Çık |

use std::collections::BTreeSet;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::{DefaultTerminal, Frame};

use crate::cevre::{DiskAygiti, IRQ_UART_RX, IRQ_ZAMANLAYICI, DISK_BOSTA, DISK_HATA, DISK_MESGUL};
use crate::ikili::Ikili;
use crate::{isaretli, Cpu, TamponIo, PENCERE_BOYU};

/// Otomatik yürütmede adımlar arası varsayılan gecikme (ms).
pub const VARSAYILAN_HIZ_MS: u64 = 50;

/// `--hiz 0` verildiğinde bir çizim aralığında yürütülecek azami adım.
const AZAMI_TOPLU_ADIM: usize = 20_000;

/// Terminali ham kipe alan ve düşürüldüğünde geri veren RAII kapsülü.
///
/// [`ratatui::try_init`] ayrıca bir panik kancası kurar; kapsül ise erken
/// `return`/`?` yollarında da terminalin onarılmasını garanti eder. İkisi
/// birlikte, hata ayıklayıcı nasıl sonlanırsa sonlansın terminalin kilitli
/// kalmamasını sağlar.
struct TerminalKapsulu {
    terminal: Option<DefaultTerminal>,
}

impl TerminalKapsulu {
    fn ac() -> io::Result<Self> {
        Ok(Self {
            terminal: Some(ratatui::try_init()?),
        })
    }

    fn terminal(&mut self) -> &mut DefaultTerminal {
        self.terminal.as_mut().expect("terminal acik")
    }
}

impl Drop for TerminalKapsulu {
    fn drop(&mut self) {
        // Terminali once birak, sonra ham kipten cik.
        self.terminal.take();
        let _ = ratatui::try_restore();
    }
}

/// Hata ayıklayıcı durum motoru.
pub struct HataAyiklayici {
    cpu: Cpu,
    ikili: Ikili,
    cikti: Arc<Mutex<Vec<u8>>>,
    kesme_noktalari: BTreeSet<u32>,
    /// Kod panelinde seçili adres.
    imlec: u32,
    /// İmleç `SK`'yi izliyor mu?
    imlec_takip: bool,
    /// Otomatik yürütme açık mı?
    otomatik: bool,
    hiz: Duration,
    durum: String,
    cikmali: bool,
}

impl HataAyiklayici {
    /// Programı yükleyip hata ayıklayıcıyı hazırlar.
    pub fn yeni(ikili: Ikili, disk: Option<DiskAygiti>, hiz: Duration) -> Result<Self, String> {
        let mut ayiklayici = Self {
            cpu: Cpu::yeni(),
            ikili,
            cikti: Arc::new(Mutex::new(Vec::new())),
            kesme_noktalari: BTreeSet::new(),
            imlec: 0,
            imlec_takip: true,
            otomatik: false,
            hiz,
            durum: String::new(),
            cikmali: false,
        };
        ayiklayici.cpu.disk_tak(disk);
        ayiklayici.programi_yukle()?;
        ayiklayici.durum = "Hazir. [BOSLUK] adim, [C] devam, [Q] cikis.".to_string();
        Ok(ayiklayici)
    }

    /// İşlemciyi sıfırlar ve programı yeniden yükler; disk bağlı kalır.
    fn programi_yukle(&mut self) -> Result<(), String> {
        let disk = self.cpu.disk_tak(None);
        let mut cpu = Cpu::yeni();
        let io = TamponIo::yeni();
        self.cikti = io.cikti_tutamaci();
        cpu.io_ayarla(Box::new(io));
        cpu.disk_tak(disk);
        cpu.ikiliyi_yukle(&self.ikili)
            .map_err(|t| format!("program yuklenemedi: {t}"))?;
        self.imlec = cpu.sk;
        self.imlec_takip = true;
        self.otomatik = false;
        self.cpu = cpu;
        Ok(())
    }

    /// Tek komut adımı yürütür.
    fn adim(&mut self) {
        if !self.cpu.calisiyor {
            self.otomatik = false;
            self.durum = self.bitis_mesaji();
            return;
        }
        match self.cpu.adimi_calistir() {
            Ok(()) => {
                if !self.cpu.calisiyor {
                    self.otomatik = false;
                    self.durum = self.bitis_mesaji();
                }
            }
            Err(tuzak) => {
                self.otomatik = false;
                self.durum = format!("TUZAK: {tuzak}  (Komut Sayisi: {})", self.cpu.dongu());
            }
        }
        if self.imlec_takip {
            self.imlec = self.cpu.sk;
        }
    }

    /// Otomatik yürütmede bir adım; kesme noktasına çarpınca durur.
    fn devam_adimi(&mut self) {
        self.adim();
        if self.otomatik && self.kesme_noktalari.contains(&self.cpu.sk) {
            self.otomatik = false;
            self.durum = format!("Kesme noktasinda durdu: 0x{:08X}", self.cpu.sk);
        }
    }

    /// Otomatik yürütmede bir çizim aralığı boyunca ilerler.
    ///
    /// `--hiz 0` iken tek tek adımlamak çok yavaş kalırdı; bu durumda bir
    /// aralıkta toplu ilerlenir. Kesme noktası, tuzak veya `DUR` otomatik
    /// yürütmeyi kapattığı an döngü kırılır.
    fn toplu_ilerle(&mut self) {
        let azami = if self.hiz.is_zero() {
            AZAMI_TOPLU_ADIM
        } else {
            1
        };
        for _ in 0..azami {
            if !self.otomatik {
                break;
            }
            self.devam_adimi();
        }
    }

    fn bitis_mesaji(&self) -> String {
        match self.cpu.cikis_kodu() {
            Some(kod) => format!("DURDU (CIKIS {kod}) - Komut Sayisi: {}", self.cpu.dongu()),
            None => format!("DURDU (DUR) - Komut Sayisi: {}", self.cpu.dongu()),
        }
    }

    fn imleci_kaydir(&mut self, delta: i64) {
        self.imlec_takip = false;
        self.imlec = crate::kelime(self.imlec as i64 + delta);
    }

    fn tusa_bas(&mut self, tus: KeyEvent) {
        match tus.code {
            KeyCode::Char('q') | KeyCode::Esc => self.cikmali = true,
            KeyCode::Char(' ') | KeyCode::Char('s') => {
                self.otomatik = false;
                self.adim();
            }
            KeyCode::Char('c') => {
                if self.cpu.calisiyor {
                    self.otomatik = true;
                    self.durum = "Devam ediyor... [P] duraklat".to_string();
                } else {
                    self.durum = self.bitis_mesaji();
                }
            }
            KeyCode::Char('p') => {
                self.otomatik = false;
                self.durum = "Duraklatildi.".to_string();
            }
            KeyCode::Char('b') => {
                if self.kesme_noktalari.remove(&self.imlec) {
                    self.durum = format!("Kesme noktasi kaldirildi: 0x{:08X}", self.imlec);
                } else {
                    self.kesme_noktalari.insert(self.imlec);
                    self.durum = format!("Kesme noktasi kondu: 0x{:08X}", self.imlec);
                }
            }
            KeyCode::Char('r') => match self.programi_yukle() {
                Ok(()) => self.durum = "Sifirlandi.".to_string(),
                Err(mesaj) => self.durum = mesaj,
            },
            KeyCode::Up => self.imleci_kaydir(-1),
            KeyCode::Down => self.imleci_kaydir(1),
            KeyCode::PageUp => self.imleci_kaydir(-8),
            KeyCode::PageDown => self.imleci_kaydir(8),
            KeyCode::Home | KeyCode::Char('g') => {
                self.imlec_takip = true;
                self.imlec = self.cpu.sk;
                self.durum = "Imlec SK'ye kilitlendi.".to_string();
            }
            _ => {}
        }
    }
}

/// Hata ayıklayıcıyı çalıştırır; dönüşte terminal her hâlükârda onarılmıştır.
pub fn calistir(ikili: Ikili, disk: Option<DiskAygiti>, hiz: Duration) -> Result<(), String> {
    let mut ayiklayici = HataAyiklayici::yeni(ikili, disk, hiz)?;
    let mut kapsul = TerminalKapsulu::ac().map_err(|e| format!("terminal acilamadi: {e}"))?;
    let sonuc = dongu(kapsul.terminal(), &mut ayiklayici);
    drop(kapsul);
    sonuc.map_err(|e| format!("terminal hatasi: {e}"))
}

fn dongu(terminal: &mut DefaultTerminal, ayiklayici: &mut HataAyiklayici) -> io::Result<()> {
    while !ayiklayici.cikmali {
        terminal.draw(|kare| ciz(kare, ayiklayici))?;

        // Otomatik yürütmede bekleme adım gecikmesidir; duraklatılmışken uzun
        // bir yoklama süresi CPU'yu boşuna meşgul etmez.
        let bekleme = if ayiklayici.otomatik {
            ayiklayici.hiz
        } else {
            Duration::from_millis(200)
        };
        if event::poll(bekleme)? {
            if let Event::Key(tus) = event::read()? {
                if tus.kind == KeyEventKind::Press {
                    ayiklayici.tusa_bas(tus);
                }
            }
        } else if ayiklayici.otomatik {
            ayiklayici.toplu_ilerle();
        }
    }
    Ok(())
}

// --- Çizim -------------------------------------------------------------------

fn ciz(kare: &mut Frame, ayiklayici: &HataAyiklayici) {
    let [ana, alt_cubuk] =
        Layout::vertical([Constraint::Min(8), Constraint::Length(3)]).areas(kare.area());
    let [ust, alt] =
        Layout::vertical([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(ana);
    let [kod_alani, yigin_alani] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(ust);
    let [durum_alani, konsol_alani] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(alt);

    kod_paneli(kare, ayiklayici, kod_alani);
    yigin_paneli(kare, ayiklayici, yigin_alani);
    islemci_paneli(kare, ayiklayici, durum_alani);
    konsol_paneli(kare, ayiklayici, konsol_alani);
    alt_cubuk_ciz(kare, ayiklayici, alt_cubuk);
}

fn kod_paneli(kare: &mut Frame, ayiklayici: &HataAyiklayici, alan: Rect) {
    let satir_sayisi = alan.height.saturating_sub(2) as usize;
    if satir_sayisi == 0 {
        return;
    }
    // Imleci panelin ortasinda tut.
    let once = (satir_sayisi / 2) as i64;
    let baslangic = crate::kelime(ayiklayici.imlec as i64 - once);

    let satirlar: Vec<Line> = ayiklayici
        .cpu
        .sokum_dilimi(baslangic, satir_sayisi)
        .into_iter()
        .map(|satir| {
            let aktif = satir.adres == ayiklayici.cpu.sk;
            let secili = satir.adres == ayiklayici.imlec;
            let kesme = ayiklayici.kesme_noktalari.contains(&satir.adres);
            let nokta = if kesme { "*" } else { " " };
            let isaret = if aktif { "->" } else { "  " };
            let ham = match satir.kelime {
                Some(kelime) => format!("{kelime:08X}"),
                None => "--------".to_string(),
            };
            let metin = format!(
                "{nokta}{isaret} 0x{:08X}  {ham}  {}",
                satir.adres, satir.metin
            );
            let mut stil = Style::default();
            if aktif {
                stil = stil.bg(Color::Blue).fg(Color::White).bold();
            } else if secili {
                stil = stil.fg(Color::Yellow);
            } else if kesme {
                stil = stil.fg(Color::Red);
            }
            Line::styled(metin, stil)
        })
        .collect();

    let baslik = if ayiklayici.imlec_takip {
        " 1. Kod ve Sokum (SK'ye kilitli) "
    } else {
        " 1. Kod ve Sokum (serbest gezinme) "
    };
    kare.render_widget(
        Paragraph::new(satirlar).block(Block::bordered().title(baslik)),
        alan,
    );
}

fn yigin_paneli(kare: &mut Frame, ayiklayici: &HataAyiklayici, alan: Rect) {
    let cpu = &ayiklayici.cpu;
    let gorunum = cpu.y_pencere_gorunumu();
    let derinlik = cpu.derinlik();
    let mut satirlar = Vec::new();

    satirlar.push(Line::from(Span::styled(
        "Aktif Pencere:",
        Style::default().add_modifier(Modifier::BOLD),
    )));
    for (k, &deger) in gorunum.iter().enumerate().take(PENCERE_BOYU) {
        let etiket = if k == 0 {
            "Y0 (TOS)".to_string()
        } else {
            format!("Y{k}      ")
        };
        let gecerli = k < derinlik;
        let metin = format!(
            "  {etiket} : 0x{deger:08X} ({}){}",
            isaretli(deger),
            if gecerli { "" } else { "  (yigin disi)" }
        );
        let stil = if gecerli {
            Style::default()
        } else {
            Style::default().fg(Color::DarkGray)
        };
        satirlar.push(Line::styled(metin, stil));
    }

    satirlar.push(Line::from(format!(
        "tos_ptr    : {}  (fiziksel slot)",
        cpu.tos_ptr
    )));
    satirlar.push(Line::from(format!(
        "Derinlik   : {derinlik} / {PENCERE_BOYU}   Toplam: {}",
        cpu.toplam_derinlik()
    )));

    let dokulme = cpu.dokulme_gorunumu();
    satirlar.push(Line::from(format!(
        "Dokulme    : {} eleman {}",
        dokulme.len(),
        son_dort(&dokulme)
    )));
    satirlar.push(Line::from(format!(
        "Donus Yig. : {} eleman {}",
        cpu.donus_yigini.len(),
        son_dort(&cpu.donus_yigini)
    )));
    satirlar.push(Line::from(format!(
        "Kesme Yig. : {} cerceve",
        cpu.kesme_yigini.len()
    )));

    kare.render_widget(
        Paragraph::new(satirlar).block(Block::bordered().title(" 2. Yigin Penceresi ")),
        alan,
    );
}

/// Bir yığının son (en yeni) dört elemanını gösterir.
fn son_dort(yigin: &[u32]) -> String {
    if yigin.is_empty() {
        return "[ ]".to_string();
    }
    let bas = yigin.len().saturating_sub(4);
    let parcalar: Vec<String> = yigin[bas..]
        .iter()
        .map(|d| format!("0x{d:08X}"))
        .collect();
    let onek = if bas > 0 { "... " } else { "" };
    format!("[ {onek}{} ]", parcalar.join(" "))
}

fn islemci_paneli(kare: &mut Frame, ayiklayici: &HataAyiklayici, alan: Rect) {
    let cpu = &ayiklayici.cpu;
    let bekleyen = cpu.bekleyen_kesmeler;
    let mut hatlar = Vec::new();
    if bekleyen & IRQ_ZAMANLAYICI != 0 {
        hatlar.push("IRQ0 Zamanlayici");
    }
    if bekleyen & IRQ_UART_RX != 0 {
        hatlar.push("IRQ1 UART");
    }
    let disk_durum = match cpu.disk_durum() {
        DISK_BOSTA => "Bosta",
        DISK_MESGUL => "Mesgul",
        DISK_HATA => "HATA",
        _ => "?",
    };
    let disk_bilgi = match cpu.disk() {
        Some(disk) => format!(
            "Sektor {}, Hedef 0x{:08X}, {disk_durum} ({} sektor)",
            cpu.disk_sektor(),
            cpu.disk_ram_hedef(),
            disk.sektor_sayisi()
        ),
        None => format!("bagli degil ({disk_durum})"),
    };

    let satirlar = vec![
        Line::from(format!(
            "SK: 0x{:08X}   Adim: {}   {}",
            cpu.sk,
            cpu.dongu(),
            if cpu.calisiyor { "CALISIYOR" } else { "DURDU" }
        )),
        Line::from(format!(
            "IE: {:<6}       Maske: 0x{:08X}",
            if cpu.kesme_etkin { "ACIK" } else { "KAPALI" },
            cpu.kesme_maskesi
        )),
        Line::from(format!(
            "Bekleyen IRQ: [ {} ]",
            if hatlar.is_empty() {
                "-".to_string()
            } else {
                hatlar.join(", ")
            }
        )),
        Line::from(format!(
            "Zamanlayici: periyot {} / kalan {} / kontrol {:03b}",
            cpu.zamanlayici_periyodu(),
            cpu.zamanlayici_sayaci(),
            cpu.zamanlayici_kontrolu()
        )),
        Line::styled(
            format!(
                "Kod Yazma Izni: {}",
                if cpu.kod_yazma_izni() { "ACIK" } else { "KAPALI" }
            ),
            if cpu.kod_yazma_izni() {
                Style::default().fg(Color::Red).bold()
            } else {
                Style::default()
            },
        ),
        Line::from(format!("Disk: {disk_bilgi}")),
        Line::from(format!(
            "Cikis Kodu: {}   Kesme Noktasi: {}",
            match cpu.cikis_kodu() {
                Some(kod) => kod.to_string(),
                None => "-".to_string(),
            },
            ayiklayici.kesme_noktalari.len()
        )),
    ];

    kare.render_widget(
        Paragraph::new(satirlar).block(Block::bordered().title(" 3. Islemci Durumu ve MMIO ")),
        alan,
    );
}

fn konsol_paneli(kare: &mut Frame, ayiklayici: &HataAyiklayici, alan: Rect) {
    let satir_sayisi = alan.height.saturating_sub(2) as usize;
    let ham = ayiklayici
        .cikti
        .lock()
        .map(|t| t.clone())
        .unwrap_or_default();

    let mut satirlar: Vec<String> = Vec::new();
    let mut gecerli = String::new();
    for &bayt in &ham {
        match bayt {
            b'\n' => satirlar.push(std::mem::take(&mut gecerli)),
            b'\r' => {}
            b'\t' => gecerli.push_str("    "),
            0x20..=0x7E => gecerli.push(bayt as char),
            _ => gecerli.push('.'),
        }
    }
    satirlar.push(gecerli);

    let bas = satirlar.len().saturating_sub(satir_sayisi.max(1));
    let gosterilen: Vec<Line> = satirlar[bas..]
        .iter()
        .map(|s| Line::from(format!("> {s}")))
        .collect();

    kare.render_widget(
        Paragraph::new(gosterilen).block(
            Block::bordered().title(format!(" 4. Sanal Konsol ({} bayt) ", ham.len())),
        ),
        alan,
    );
}

fn alt_cubuk_ciz(kare: &mut Frame, ayiklayici: &HataAyiklayici, alan: Rect) {
    // Kutu ici yalnizca bir satir yuksekliginde; durum mesaji basliga alinir.
    let tuslar =
        "[BOSLUK] Adim  [C] Devam  [P] Duraklat  [B] Kesme  [R] Sifirla  [^/v] Gezin  [G] SK  [Q] Cikis";
    let baslik_stili = if ayiklayici.otomatik {
        Style::default().fg(Color::Green)
    } else {
        Style::default().fg(Color::Cyan)
    };
    let blok = Block::bordered().title(Line::styled(
        format!(" {} ", ayiklayici.durum),
        baslik_stili,
    ));
    kare.render_widget(
        Paragraph::new(Line::styled(tuslar, Style::default().fg(Color::Gray))).block(blok),
        alan,
    );
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::derleyici::derle;
    use crate::CalismaDurumu;

    fn ayiklayici(kaynak: &str) -> HataAyiklayici {
        let ikili = derle(kaynak).expect("kaynak derlenir");
        HataAyiklayici::yeni(ikili, None, Duration::ZERO).expect("ayiklayici kurulur")
    }

    #[test]
    fn adim_adim_ilerler() {
        let mut a = ayiklayici("YUKLE 5\nYUKLE 7\nTOP Y1, Y0 -> Y1\nDUR");
        assert_eq!(a.cpu.dongu(), 0);
        a.adim();
        a.adim();
        assert_eq!(a.cpu.dongu(), 2);
        assert_eq!(a.cpu.y_pencere_gorunumu()[0], 7);
        assert_eq!(a.imlec, a.cpu.sk, "imlec SK'yi izler");
    }

    #[test]
    fn dur_komutu_cokme_yerine_bildirir() {
        let mut a = ayiklayici("YUKLE 1\nDUR");
        for _ in 0..10 {
            a.adim();
        }
        assert!(!a.cpu.calisiyor);
        assert!(a.durum.starts_with("DURDU (DUR)"), "bulunan: {}", a.durum);
        assert!(a.durum.contains("Komut Sayisi: 2"));
    }

    #[test]
    fn cikis_yazmaci_durumda_gorunur() {
        let mut a = ayiklayici(
            ".kod\nYUKLE 0xFE04\nYUKLE 7\nYAZ Y0 -> [Y1 +0]\nDUR",
        );
        for _ in 0..5 {
            a.adim();
        }
        assert_eq!(a.cpu.cikis_kodu(), Some(7));
        assert!(a.durum.contains("CIKIS 7"), "bulunan: {}", a.durum);
    }

    #[test]
    fn tuzak_otomatigi_durdurur_ve_bildirir() {
        let mut a = ayiklayici("YUKLE 1\nYUKLE 0\nBOL Y1, Y0 -> Y1\nDUR");
        a.otomatik = true;
        // Gercek olay dongusu gibi: otomatik yurutme durunca cikilir.
        for _ in 0..10 {
            a.devam_adimi();
            if !a.otomatik {
                break;
            }
        }
        assert!(!a.otomatik, "tuzak otomatik yurutmeyi durdurmali");
        assert!(a.durum.starts_with("TUZAK:"), "bulunan: {}", a.durum);
        assert!(a.durum.contains("sifira bolme"), "bulunan: {}", a.durum);
        assert_eq!(a.cpu.dongu(), 3, "tuzak ucuncu komutta olustu");
    }

    #[test]
    fn kesme_noktasi_devami_durdurur() {
        let mut a = ayiklayici("YUKLE 1\nYUKLE 2\nYUKLE 3\nDUR");
        let hedef = a.cpu.sk + 2;
        a.kesme_noktalari.insert(hedef);
        a.otomatik = true;
        for _ in 0..10 {
            a.devam_adimi();
            if !a.otomatik {
                break;
            }
        }
        assert_eq!(a.cpu.sk, hedef);
        assert!(a.durum.contains("Kesme noktasinda"), "bulunan: {}", a.durum);
    }

    #[test]
    fn kesme_noktasi_tusla_acilip_kapanir() {
        let mut a = ayiklayici("BOS\nDUR");
        let tus = KeyEvent::from(KeyCode::Char('b'));
        a.tusa_bas(tus);
        assert!(a.kesme_noktalari.contains(&a.imlec));
        a.tusa_bas(tus);
        assert!(a.kesme_noktalari.is_empty());
    }

    #[test]
    fn imlec_gezinme_ve_kilitleme() {
        let mut a = ayiklayici("BOS\nBOS\nDUR");
        let baslangic = a.imlec;
        a.tusa_bas(KeyEvent::from(KeyCode::Down));
        assert_eq!(a.imlec, baslangic + 1);
        assert!(!a.imlec_takip);
        a.adim();
        assert_eq!(a.imlec, baslangic + 1, "serbest imlec SK ile oynamaz");
        a.tusa_bas(KeyEvent::from(KeyCode::Home));
        assert!(a.imlec_takip);
        assert_eq!(a.imlec, a.cpu.sk);
    }

    #[test]
    fn sifirlama_durumu_basa_alir() {
        let mut a = ayiklayici("YUKLE 5\nYUKLE 6\nDUR");
        let giris = a.cpu.sk;
        a.adim();
        a.adim();
        assert_eq!(a.cpu.derinlik(), 2);
        a.tusa_bas(KeyEvent::from(KeyCode::Char('r')));
        assert_eq!(a.cpu.sk, giris);
        assert_eq!(a.cpu.dongu(), 0);
        assert_eq!(a.cpu.derinlik(), 0);
        assert_eq!(a.durum, "Sifirlandi.");
    }

    #[test]
    fn konsol_ciktisi_tamponda_toplanir() {
        // 'A' ve satir sonu bas.
        let mut a = ayiklayici(
            ".kod\nYUKLE 0xFE00\nYUKLE 65\nYAZ Y0 -> [Y1 +0]\nYUKLE 10\nYAZ Y0 -> [Y2 +0]\nDUR",
        );
        while a.cpu.calisiyor {
            a.adim();
        }
        assert_eq!(&*a.cikti.lock().unwrap(), b"A\n");
    }

    #[test]
    fn sokum_dilimi_bellek_sinirinda_cokmez() {
        let a = ayiklayici("DUR");
        // Kod bolgesinin sonundan tasan dilim okunamaz olarak isaretlenir.
        let satirlar = a.cpu.sokum_dilimi(crate::KOD_BITI | 0xFFFF, 4);
        assert_eq!(satirlar.len(), 4);
        assert!(satirlar[0].kelime.is_some());
        assert!(satirlar[1].kelime.is_none());
        assert_eq!(satirlar[1].metin, "<okunamaz>");
    }

    #[test]
    fn son_dort_eleman_gosterimi() {
        assert_eq!(son_dort(&[]), "[ ]");
        assert_eq!(son_dort(&[1]), "[ 0x00000001 ]");
        let uzun: Vec<u32> = (1..=6).collect();
        assert_eq!(
            son_dort(&uzun),
            "[ ... 0x00000003 0x00000004 0x00000005 0x00000006 ]"
        );
    }

    // --- Çizim (TestBackend ile) ---------------------------------------------

    /// Arayüzü sanal bir terminale çizip ekranı satır satır metne çevirir.
    fn ekran(ayiklayici: &HataAyiklayici, en: u16, boy: u16) -> Vec<String> {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(en, boy))
            .expect("test terminali");
        terminal
            .draw(|kare| ciz(kare, ayiklayici))
            .expect("cizim basarili");
        let tampon = terminal.backend().buffer().clone();
        (0..boy)
            .map(|y| {
                (0..en)
                    .map(|x| {
                        tampon
                            .cell((x, y))
                            .map_or(" ", |h| h.symbol())
                            .to_string()
                    })
                    .collect::<String>()
            })
            .collect()
    }

    #[test]
    fn dort_panel_ve_alt_cubuk_cizilir() {
        let a = ayiklayici("YUKLE 55\nDUR");
        let satirlar = ekran(&a, 110, 30);
        let tam = satirlar.join("\n");
        assert!(tam.contains("1. Kod ve Sokum"), "kod paneli yok:\n{tam}");
        assert!(tam.contains("2. Yigin Penceresi"), "yigin paneli yok:\n{tam}");
        assert!(tam.contains("3. Islemci Durumu ve MMIO"), "durum paneli yok:\n{tam}");
        assert!(tam.contains("4. Sanal Konsol"), "konsol paneli yok:\n{tam}");
        assert!(tam.contains("[BOSLUK] Adim"), "alt cubuk yok:\n{tam}");
        assert!(tam.contains("[Q] Cikis"), "cikis tusu yok:\n{tam}");
    }

    /// Verilen parçayı içeren ilk ekran satırını döndürür.
    fn satir_bul<'a>(satirlar: &'a [String], parca: &str) -> &'a str {
        satirlar
            .iter()
            .find(|s| s.contains(parca))
            .map(String::as_str)
            .unwrap_or("")
    }

    #[test]
    fn aktif_komut_ve_kesme_noktasi_isaretlenir() {
        let mut a = ayiklayici("YUKLE 55\nYUKLE 7\nDUR");
        let kesme = a.cpu.sk + 1;
        a.kesme_noktalari.insert(kesme);
        let satirlar = ekran(&a, 110, 30);

        let aktif = satir_bul(&satirlar, &format!("0x{:08X}", a.cpu.sk));
        assert!(aktif.contains("->"), "aktif komut isaretlenmemis: {aktif:?}");
        assert!(aktif.contains("YUKLE 55"), "sokum metni yok: {aktif:?}");

        let isaretli_satir = satir_bul(&satirlar, &format!("0x{kesme:08X}"));
        assert!(
            isaretli_satir.contains('*'),
            "kesme noktasi isaretlenmemis: {isaretli_satir:?}"
        );
        assert!(
            !isaretli_satir.contains("->"),
            "kesme noktasi aktif komut degil: {isaretli_satir:?}"
        );
    }

    #[test]
    fn yigin_ve_islemci_degerleri_gorunur() {
        let mut a = ayiklayici("YUKLE 55\nDUR");
        a.adim();
        let tam = ekran(&a, 110, 30).join("\n");
        assert!(tam.contains("Y0 (TOS) : 0x00000037 (55)"), "TOS yok:\n{tam}");
        assert!(tam.contains("(yigin disi)"), "gecersiz yuvalar isaretlenmemis");
        assert!(tam.contains("tos_ptr"), "tos_ptr yok:\n{tam}");
        assert!(tam.contains("Dokulme    : 0 eleman"), "dokulme yok:\n{tam}");
        assert!(tam.contains("Donus Yig. : 0 eleman"), "donus yigini yok:\n{tam}");
        assert!(tam.contains("IE: KAPALI"), "IE yok:\n{tam}");
        assert!(tam.contains("Kod Yazma Izni: KAPALI"), "izin satiri yok:\n{tam}");
        assert!(tam.contains("Disk: bagli degil"), "disk satiri yok:\n{tam}");
        assert!(tam.contains("Adim: 1"), "komut sayaci yok:\n{tam}");
    }

    #[test]
    fn konsol_paneli_program_ciktisini_gosterir() {
        let mut a = ayiklayici(
            ".kod\nYUKLE 0xFE00\nYUKLE 72\nYAZ Y0 -> [Y1 +0]\nYUKLE 73\nYAZ Y0 -> [Y2 +0]\nDUR",
        );
        while a.cpu.calisiyor {
            a.adim();
        }
        let tam = ekran(&a, 110, 30).join("\n");
        assert!(tam.contains("> HI"), "konsol ciktisi yok:\n{tam}");
        assert!(tam.contains("Sanal Konsol (2 bayt)"), "bayt sayaci yok:\n{tam}");
        assert!(tam.contains("DURDU (DUR)"), "bitis mesaji yok:\n{tam}");
    }

    #[test]
    fn kucuk_terminalde_cizim_cokmez() {
        let a = ayiklayici("DUR");
        // Panellerin ic yuksekligi sifira dustugunde de cizim tamamlanmali.
        for (en, boy) in [(20u16, 12u16), (40, 10), (200, 60)] {
            let satirlar = ekran(&a, en, boy);
            assert_eq!(satirlar.len(), boy as usize);
        }
    }

    #[test]
    fn azami_hizda_toplu_ilerleme_programi_bitirir() {
        // hiz = 0: tek bir cizim araliginda program sonuna kadar kosar.
        let mut a = ayiklayici(include_str!("../ornekler/toplam.ceky"));
        a.otomatik = true;
        a.toplu_ilerle();
        assert!(!a.cpu.calisiyor, "program bitmeliydi");
        assert!(!a.otomatik, "bitince otomatik yurutme kapanir");
        assert_eq!(a.cpu.y_pencere_gorunumu()[0], 55);
        assert!(a.durum.starts_with("DURDU (DUR)"), "bulunan: {}", a.durum);
    }

    #[test]
    fn gecikmeli_kipte_aralik_basina_tek_adim() {
        let mut a = ayiklayici("BOS
BOS
BOS
DUR");
        a.hiz = Duration::from_millis(50);
        a.otomatik = true;
        a.toplu_ilerle();
        assert_eq!(a.cpu.dongu(), 1, "gecikmeli kipte aralik basina bir adim");
        a.toplu_ilerle();
        assert_eq!(a.cpu.dongu(), 2);
    }

    #[test]
    fn toplu_ilerleme_kesme_noktasinda_durur() {
        let mut a = ayiklayici(include_str!("../ornekler/toplam.ceky"));
        let hedef = a.cpu.sk + 3;
        a.kesme_noktalari.insert(hedef);
        a.otomatik = true;
        a.toplu_ilerle();
        assert_eq!(a.cpu.sk, hedef, "kesme noktasinda durmali");
        assert!(a.cpu.calisiyor, "program bitmedi, sadece durdu");
        assert!(a.durum.contains("Kesme noktasinda"), "bulunan: {}", a.durum);
    }

    #[test]
    fn calisma_durumu_disaridan_okunabilir() {
        // CalismaDurumu tipinin arayuzden erisilebilir oldugunu dogrular.
        let mut a = ayiklayici("DUR");
        let durum = a.cpu.calistir(10).unwrap();
        assert!(matches!(durum, CalismaDurumu::Durdu(_)));
    }
}
