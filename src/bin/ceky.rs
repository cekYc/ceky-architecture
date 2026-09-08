//! `ceky` — kaynak dosyayı çalıştırılabilir ikiliye çeviren ve çalıştıran araç.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use yigin31::cevre::onyukleyici::ROM_TABANI;
use yigin31::cevre::{DiskAygiti, BAYRAK_OTOMATIK_BOOT, DIZIN_AD_UZUNLUGU};
use yigin31::derleyici::derle;
use yigin31::dil;
use yigin31::disk_imaji::{imaj_olustur_bayrakli, DiskImaji};
use yigin31::ikili::Ikili;
use yigin31::komut::sokum;
use yigin31::tui::{self, VARSAYILAN_HIZ_MS};
use yigin31::{CalismaDurumu, Cpu, TerminalIo};

const VARSAYILAN_ADIM: u64 = 1_000_000;

const YARDIM: &str = "\
ceky - 31-bit pencereli yigin islemcisi montaj araci

Kullanim:
  ceky derle        <kaynak.ceky|.asm> [-o <cikti.bin>]
  ceky derle-flow   <kaynak.flow>... [-o <cikti>] [--asm] [--no-opt]
                    [--istatistik] [--kod-adres <adres>] [--altprogram]
                    [--taban-pencere <n>]
  ceky kos          <dosya> [--adim <n>] [--disk <imaj.img>] [--grafik]
  ceky sok          <dosya>
  ceky izle         <dosya> [--disk <imaj.img>] [--hiz <ms>]
  ceky disk-olustur --cikis <imaj.img> [--veriyi-atla] <program>...

Komutlar:
  derle          Kaynak metni calistirilabilir CEKY ikilisine cevirir.
                 -o verilmezse cikti, kaynagin yaninda .bin uzantisiyla olusur.
  derle-flow     .flow kaynagini sozcukler, ayristirir, anlamsal denetimden
                 gecirir ve .ceky montaji uretir. Birden cok kaynak verilebilir;
                 hepsi tek program gibi birlestirilir. Kaynak icindeki
                 include <yol> bildirimleri de cozulur (yol once dosyanin
                 dizinine, sonra calisma dizinine gore aranir; ayni dosya bir
                 kez dahil edilir). --asm verilirse montaj metni yazilir
                 (-o yoksa ekrana); yoksa montaj dogrudan ikiliye cevrilir.
                 Eniyileme varsayilan olarak aciktir; --no-opt kapatir,
                 --istatistik kazanci stderr'e ozetler. --kod-adres kod
                 bolumunu verilen ofsete yerlestirir; kabugun diskten
                 yukleyecegi programlar kabugun uzerine binmemek icin
                 boyle derlenir. --altprogram (es adi: --subprogram) entry'yi
                 DUR yerine DON ile bitirir, boylece program kabuga geri
                 doner.
                 --taban-pencere <n>   Cagiran cercevenin isgal ettigi taban
                 yuva sayisi [varsayilan: 0, aralik: 0..7]. Es adi:
                 --base-window. Uretilen kod 8-n yuvayi asarsa derleme
                 sessizce dokulmek yerine hata verir.
  kos            Programi yukleyip calistirir ve bitis durumunu yazar.
                 --disk verilirse sanal blok depolama aygiti baglanir.
                 --grafik verilirse VPU'nun taradigi kare 320x240 bir
                 pencerede gosterilir; bayrak yoksa emulator penceresiz
                 calisir ve VPU yazmaclari mantiksal olarak islemeye devam
                 eder. Pencere yalnizca `grafik` ozelligiyle derlenmisse
                 acilir.
  sok            Programin komutlarini okunabilir montaj metnine cevirir.
  izle           Canli TUI hata ayiklayici: adim adim yurutur, yigin
                 penceresini, MMIO durumunu ve konsol ciktisini gosterir.
                 --hiz, devam (c) kipinde adimlar arasi gecikmedir (ms);
                 0 verilirse azami hizda calisir. Varsayilan 50 ms.
  disk-olustur   Verilen programlari sektor 0'daki kok dizine kaydederek tek
                 bir imaj dosyasi uretir. Imaj yalnizca kod tasir;
                 --veriyi-atla verilirse veri bolumu olan programlar
                 reddedilmek yerine yalnizca koduyla yazilir (kabugun altinda
                 calisan .flow programlari veri bolumunu kabuktan devralir).
                 --boot <prog> verilen programi kayit 0'a koyar ve
                 OTOMATIK_BOOT bayragini isler; imaj boylece onyuklenebilir
                 olur. --ekle <prog>, konumsal argumanla ayni anlamdadir.
  baslat         Ozerk acilis: yalnizca imaji disk denetleyicisine baglar ve
                 islemciyi maske ROM'undan (0x4000FFC0) serbest birakir.
                 Ana bilgisayar bellege hicbir program yuklemez; ROM kok
                 dizini okuyup isletim sistemini kendisi DMA ile getirir.

kos ve sok, hem derlenmis .bin dosyalarini hem de kaynak metni kabul eder;
dosya CEKY imzasiyla basliyorsa ikili, aksi halde kaynak olarak islenir.

kos ve baslat calisirken programin konsol cikisi stdout'a, emulatorun durum
satirlari stderr'e gider; boylece program ciktisi boru hattinda temiz kalir. Program
CIKIS yazmacina (0xFE04) yazarak kendi cikis kodunu belirleyebilir.
";

fn main() -> ExitCode {
    let argumanlar: Vec<String> = std::env::args().skip(1).collect();
    match yurut(&argumanlar) {
        Ok(kod) => kod,
        Err(mesaj) => {
            eprintln!("ceky: {mesaj}");
            ExitCode::FAILURE
        }
    }
}

fn yurut(argumanlar: &[String]) -> Result<ExitCode, String> {
    let Some(komut) = argumanlar.first() else {
        print!("{YARDIM}");
        return Ok(ExitCode::SUCCESS);
    };
    match komut.as_str() {
        "derle" => derle_komutu(&argumanlar[1..]),
        "derle-flow" => derle_flow_komutu(&argumanlar[1..]),
        "kos" => kos_komutu(&argumanlar[1..]),
        "sok" => sok_komutu(&argumanlar[1..]),
        "izle" => izle_komutu(&argumanlar[1..]),
        "disk-olustur" => disk_olustur_komutu(&argumanlar[1..]),
        "baslat" => baslat_komutu(&argumanlar[1..]),
        "yardim" | "-h" | "--help" => {
            print!("{YARDIM}");
            Ok(ExitCode::SUCCESS)
        }
        baska => Err(format!(
            "bilinmeyen komut: '{baska}' ('ceky yardim' deneyin)"
        )),
    }
}

fn derle_komutu(argumanlar: &[String]) -> Result<ExitCode, String> {
    let mut kaynak_yolu: Option<PathBuf> = None;
    let mut cikti_yolu: Option<PathBuf> = None;
    let mut i = 0;
    while i < argumanlar.len() {
        match argumanlar[i].as_str() {
            "-o" => {
                let deger = argumanlar
                    .get(i + 1)
                    .ok_or("-o secenegi bir dosya adi ister")?;
                cikti_yolu = Some(PathBuf::from(deger));
                i += 2;
            }
            baska if kaynak_yolu.is_none() => {
                kaynak_yolu = Some(PathBuf::from(baska));
                i += 1;
            }
            baska => return Err(format!("beklenmeyen arguman: '{baska}'")),
        }
    }
    let kaynak_yolu = kaynak_yolu.ok_or("derle bir kaynak dosyasi ister")?;
    let cikti_yolu = cikti_yolu.unwrap_or_else(|| kaynak_yolu.with_extension("bin"));

    let metin = metin_oku(&kaynak_yolu)?;
    let ikili = derle(&metin).map_err(|h| format!("{}: {h}", kaynak_yolu.display()))?;
    let baytlar = ikili.bayta_cevir();
    std::fs::write(&cikti_yolu, &baytlar)
        .map_err(|e| format!("{} yazilamadi: {e}", cikti_yolu.display()))?;

    println!(
        "derlendi: {} -> {}",
        kaynak_yolu.display(),
        cikti_yolu.display()
    );
    println!(
        "  kod  : {} kelime @ 0x{:08X}",
        ikili.kod.len(),
        ikili.kod_tabani
    );
    if ikili.veri.is_empty() {
        println!("  veri : yok");
    } else {
        println!(
            "  veri : {} kelime @ 0x{:08X}",
            ikili.veri.len(),
            ikili.veri_tabani
        );
    }
    println!("  giris: 0x{:08X}", ikili.giris);
    println!("  boyut: {} bayt", baytlar.len());
    Ok(ExitCode::SUCCESS)
}

/// `0x` onekli onaltilik ya da onluk sayiyi cozer.
fn sayi_coz(metin: &str) -> Result<u32, String> {
    let sonuc = match metin.strip_prefix("0x").or_else(|| metin.strip_prefix("0X")) {
        Some(onaltilik) => u32::from_str_radix(onaltilik, 16),
        None => metin.parse(),
    };
    sonuc.map_err(|_| format!("gecersiz sayi: '{metin}'"))
}

fn derle_flow_komutu(argumanlar: &[String]) -> Result<ExitCode, String> {
    let mut kaynaklar: Vec<PathBuf> = Vec::new();
    let mut cikti_yolu: Option<PathBuf> = None;
    let mut yalnizca_asm = false;
    let mut eniyile = true;
    let mut istatistik_yaz = false;
    let mut kod_tabani = 0u32;
    let mut altprogram = false;
    let mut taban_pencere = 0usize;
    let mut i = 0;
    while i < argumanlar.len() {
        match argumanlar[i].as_str() {
            "-o" => {
                let deger = argumanlar
                    .get(i + 1)
                    .ok_or("-o secenegi bir dosya adi ister")?;
                cikti_yolu = Some(PathBuf::from(deger));
                i += 2;
            }
            "--asm" => {
                yalnizca_asm = true;
                i += 1;
            }
            "--no-opt" => {
                eniyile = false;
                i += 1;
            }
            "--istatistik" => {
                istatistik_yaz = true;
                i += 1;
            }
            "--kod-adres" => {
                let deger = argumanlar
                    .get(i + 1)
                    .ok_or("--kod-adres bir adres ister")?;
                kod_tabani = sayi_coz(deger)?;
                i += 2;
            }
            "--altprogram" | "--subprogram" => {
                altprogram = true;
                i += 1;
            }
            "--taban-pencere" | "--base-window" => {
                let deger = argumanlar
                    .get(i + 1)
                    .ok_or("--taban-pencere bir yuva sayisi ister")?;
                taban_pencere = sayi_coz(deger)? as usize;
                i += 2;
            }
            baska if baska.starts_with('-') => {
                return Err(format!("beklenmeyen arguman: '{baska}'"))
            }
            baska => {
                kaynaklar.push(PathBuf::from(baska));
                i += 1;
            }
        }
    }
    if kaynaklar.is_empty() {
        return Err("derle-flow en az bir .flow dosyasi ister".to_string());
    }

    // Sozcukleme -> ayristirma (include cozumu) -> anlamsal cozumleme ->
    // kod uretimi -> eniyileme.
    let ayarlar = dil::UretimAyarlari {
        eniyile,
        kod_tabani,
        altprogram,
        taban_pencere,
    };
    ayarlar.dogrula()?;
    let (montaj, istatistik) =
        dil::derle_dosyalari_ayarli(&kaynaklar, ayarlar).map_err(|h| h.to_string())?;
    if istatistik_yaz {
        eprintln!(
            "Eniyileme: {} komut -> {} komut (%{:.1} kazanc)",
            istatistik.once,
            istatistik.sonra,
            istatistik.kazanc_yuzdesi()
        );
        for (ad, tahliye) in &istatistik.tahliyeler {
            eprintln!(
                "Pencere: '{ad}' butce {} yuva | {tahliye} degisken bellege tahliye edildi",
                8usize.saturating_sub(taban_pencere)
            );
        }
        let derinlik = istatistik.derinlik;
        let toplam = derinlik.zirve + taban_pencere;
        eprintln!(
            "Pencere: cagri zinciri {} yuva + taban {} = {} / 8{}{}",
            derinlik.zirve,
            taban_pencere,
            toplam,
            if toplam > 8 { "  (dokulme olur)" } else { "" },
            if derinlik.ozyineli {
                "  (ozyineleme: alt sinir)"
            } else {
                ""
            }
        );
        if taban_pencere > 0 && !derinlik.ozyineli && derinlik.zirve + taban_pencere <= 8 {
            eprintln!("Pencere: sifir dokulme garantisi");
        }
    }

    if yalnizca_asm {
        match &cikti_yolu {
            Some(yol) => {
                std::fs::write(yol, &montaj)
                    .map_err(|e| format!("{} yazilamadi: {e}", yol.display()))?;
                println!("montaj yazildi: {}", yol.display());
            }
            None => print!("{montaj}"),
        }
        return Ok(ExitCode::SUCCESS);
    }

    // Bayrak yoksa uretilen montaj dogrudan ikiliye cevrilir.
    let ikili = derle(&montaj).map_err(|h| {
        format!("uretilen montaj derlenemedi ({h}); --asm ile ciktiyi inceleyin")
    })?;
    let ana_kaynak = kaynaklar.last().expect("en az bir kaynak var");
    let cikti_yolu = cikti_yolu.unwrap_or_else(|| ana_kaynak.with_extension("bin"));
    let baytlar = ikili.bayta_cevir();
    std::fs::write(&cikti_yolu, &baytlar)
        .map_err(|e| format!("{} yazilamadi: {e}", cikti_yolu.display()))?;

    println!(
        "derlendi: {} -> {}",
        ana_kaynak.display(),
        cikti_yolu.display()
    );
    println!(
        "  kod  : {} kelime @ 0x{:08X}",
        ikili.kod.len(),
        ikili.kod_tabani
    );
    if ikili.veri.is_empty() {
        println!("  veri : yok");
    } else {
        println!(
            "  veri : {} kelime @ 0x{:08X}",
            ikili.veri.len(),
            ikili.veri_tabani
        );
    }
    println!("  giris: 0x{:08X}", ikili.giris);
    println!("  boyut: {} bayt", baytlar.len());
    Ok(ExitCode::SUCCESS)
}

fn kos_komutu(argumanlar: &[String]) -> Result<ExitCode, String> {
    let mut yol: Option<PathBuf> = None;
    let mut disk_yolu: Option<PathBuf> = None;
    let mut azami_adim = VARSAYILAN_ADIM;
    let mut grafik = false;
    let mut i = 0;
    while i < argumanlar.len() {
        match argumanlar[i].as_str() {
            "--adim" => {
                let deger = argumanlar
                    .get(i + 1)
                    .ok_or("--adim secenegi bir sayi ister")?;
                azami_adim = deger
                    .parse()
                    .map_err(|_| format!("--adim icin gecersiz sayi: '{deger}'"))?;
                i += 2;
            }
            "--grafik" => {
                grafik = true;
                i += 1;
            }
            "--disk" => {
                let deger = argumanlar
                    .get(i + 1)
                    .ok_or("--disk secenegi bir imaj dosyasi ister")?;
                disk_yolu = Some(PathBuf::from(deger));
                i += 2;
            }
            baska if yol.is_none() => {
                yol = Some(PathBuf::from(baska));
                i += 1;
            }
            baska => return Err(format!("beklenmeyen arguman: '{baska}'")),
        }
    }
    let yol = yol.ok_or("kos bir dosya ister")?;
    let ikili = ikili_yukle(&yol)?;

    let mut cpu = Cpu::yeni();
    cpu.io_ayarla(Box::new(TerminalIo::yeni()));
    if let Some(disk_yolu) = &disk_yolu {
        let disk = DiskAygiti::dosyadan(disk_yolu)
            .map_err(|h| format!("{}: {h}", disk_yolu.display()))?;
        eprintln!(
            "disk bagli: {} ({} sektor)",
            disk_yolu.display(),
            disk.sektor_sayisi()
        );
        cpu.disk_tak(Some(disk));
    }
    cpu.ikiliyi_yukle(&ikili)
        .map_err(|t| format!("program yuklenemedi: {t}"))?;

    match calistir_secenekli(&mut cpu, azami_adim, grafik) {
        Ok(CalismaDurumu::Durdu(adim)) => match cpu.cikis_kodu() {
            Some(kod) => eprintln!("Bitis: CIKIS kodu {kod} ({adim} komut yurutuldu)"),
            None => eprintln!("Bitis: DUR ({adim} komut yurutuldu)"),
        },
        Ok(CalismaDurumu::SinirAsildi(adim)) => {
            eprintln!("Bitis: {adim} adim siniri asildi - program durmadi");
        }
        Err(tuzak) => {
            eprintln!("Bitis: TUZAK - {tuzak}");
            durumu_yaz(&cpu);
            return Err("program tuzakla sonlandi".to_string());
        }
    }
    durumu_yaz(&cpu);
    // Cikis kodunun isletim sistemine ulasan kismi alt 8 bittir.
    Ok(match cpu.cikis_kodu() {
        Some(kod) => ExitCode::from((kod & 0xFF) as u8),
        None => ExitCode::SUCCESS,
    })
}

/// Programı, `--grafik` verildiyse pencereyle birlikte çalıştırır.
///
/// `grafik` özelliği olmadan derlenmiş bir ikilide bayrak uyarıyla yok sayılır:
/// VPU yazmaçları yine çalışır, yalnızca pencere açılmaz.
fn calistir_secenekli(
    cpu: &mut Cpu,
    azami_adim: u64,
    grafik: bool,
) -> Result<CalismaDurumu, yigin31::cpu::CpuTrap> {
    if !grafik {
        return cpu.calistir(azami_adim);
    }
    #[cfg(feature = "grafik")]
    {
        yigin31::grafik::pencerede_kos(cpu, azami_adim)
    }
    #[cfg(not(feature = "grafik"))]
    {
        eprintln!(
            "ceky: --grafik icin 'grafik' ozelligi gerekli \
             (cargo run --features grafik); penceresiz devam ediliyor"
        );
        cpu.calistir(azami_adim)
    }
}

fn sok_komutu(argumanlar: &[String]) -> Result<ExitCode, String> {
    let [yol] = argumanlar else {
        return Err("sok tek bir dosya ister".to_string());
    };
    let ikili = ikili_yukle(Path::new(yol))?;

    println!("; giris 0x{:08X}", ikili.giris);
    println!(".kod");
    println!(".adres 0x{:X}", ikili.kod_tabani & 0x3FFF_FFFF);
    for (i, &kelime) in ikili.kod.iter().enumerate() {
        println!(
            "        {:24} ; 0x{:08X}  0x{:08X}",
            sokum(kelime),
            ikili.kod_tabani + i as u32,
            kelime
        );
    }
    if !ikili.veri.is_empty() {
        println!(".veri");
        println!(".adres 0x{:X}", ikili.veri_tabani);
        for parca in ikili.veri.chunks(8) {
            let liste: Vec<String> = parca.iter().map(|k| k.to_string()).collect();
            println!("        .kelime {}", liste.join(", "));
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn izle_komutu(argumanlar: &[String]) -> Result<ExitCode, String> {
    let mut yol: Option<PathBuf> = None;
    let mut disk_yolu: Option<PathBuf> = None;
    let mut hiz_ms = VARSAYILAN_HIZ_MS;
    let mut i = 0;
    while i < argumanlar.len() {
        match argumanlar[i].as_str() {
            "--disk" => {
                let deger = argumanlar
                    .get(i + 1)
                    .ok_or("--disk secenegi bir imaj dosyasi ister")?;
                disk_yolu = Some(PathBuf::from(deger));
                i += 2;
            }
            "--hiz" => {
                let deger = argumanlar.get(i + 1).ok_or("--hiz secenegi bir sayi ister")?;
                hiz_ms = deger
                    .parse()
                    .map_err(|_| format!("--hiz icin gecersiz sayi: '{deger}'"))?;
                i += 2;
            }
            baska if yol.is_none() => {
                yol = Some(PathBuf::from(baska));
                i += 1;
            }
            baska => return Err(format!("beklenmeyen arguman: '{baska}'")),
        }
    }
    let yol = yol.ok_or("izle bir dosya ister")?;
    let ikili = ikili_yukle(&yol)?;
    let disk = match &disk_yolu {
        Some(disk_yolu) => Some(
            DiskAygiti::dosyadan(disk_yolu)
                .map_err(|h| format!("{}: {h}", disk_yolu.display()))?,
        ),
        None => None,
    };

    tui::calistir(ikili, disk, Duration::from_millis(hiz_ms))?;
    Ok(ExitCode::SUCCESS)
}

fn disk_olustur_komutu(argumanlar: &[String]) -> Result<ExitCode, String> {
    let mut cikti_yolu: Option<PathBuf> = None;
    let mut onyukleme: Option<PathBuf> = None;
    let mut girdiler: Vec<PathBuf> = Vec::new();
    let mut veriyi_atla = false;
    let mut i = 0;
    while i < argumanlar.len() {
        match argumanlar[i].as_str() {
            "--cikis" => {
                let deger = argumanlar
                    .get(i + 1)
                    .ok_or("--cikis secenegi bir dosya adi ister")?;
                cikti_yolu = Some(PathBuf::from(deger));
                i += 2;
            }
            "--boot" => {
                let deger = argumanlar
                    .get(i + 1)
                    .ok_or("--boot secenegi bir program ister")?;
                if onyukleme.is_some() {
                    return Err("--boot yalnizca bir kez verilebilir".to_string());
                }
                onyukleme = Some(PathBuf::from(deger));
                i += 2;
            }
            "--ekle" => {
                let deger = argumanlar
                    .get(i + 1)
                    .ok_or("--ekle secenegi bir program ister")?;
                girdiler.push(PathBuf::from(deger));
                i += 2;
            }
            "--veriyi-atla" => {
                veriyi_atla = true;
                i += 1;
            }
            baska => {
                girdiler.push(PathBuf::from(baska));
                i += 1;
            }
        }
    }
    let cikti_yolu = cikti_yolu.ok_or("disk-olustur --cikis <imaj.img> ister")?;
    if onyukleme.is_none() && girdiler.is_empty() {
        return Err("disk-olustur en az bir program ister".to_string());
    }

    // Onyukleme programi daima kayit 0'dir: maske ROM'u kok dizinin ilk
    // kaydina bakar.
    let mut programlar = Vec::with_capacity(girdiler.len() + 1);
    let mut bayraklar = Vec::with_capacity(girdiler.len() + 1);
    if let Some(yol) = &onyukleme {
        programlar.push((program_adi(yol)?, ikili_yukle(yol)?));
        bayraklar.push(BAYRAK_OTOMATIK_BOOT);
    }
    for girdi in &girdiler {
        let ikili = ikili_yukle(girdi)?;
        programlar.push((program_adi(girdi)?, ikili));
        bayraklar.push(0);
    }

    if veriyi_atla {
        // Onyukleme kaydinin verisi her halukarda tasinir, uyari ona islemez.
        for ((ad, ikili), bayrak) in programlar.iter().zip(&bayraklar) {
            if !ikili.veri.is_empty() && bayrak & BAYRAK_OTOMATIK_BOOT == 0 {
                eprintln!(
                    "uyari: '{ad}' {} sozcukluk veri bolumu imaja alinmadi",
                    ikili.veri.len()
                );
            }
        }
    }
    let imaj: DiskImaji = imaj_olustur_bayrakli(&programlar, veriyi_atla, &bayraklar)
        .map_err(|h| h.to_string())?;
    let baytlar = imaj.bayta_cevir();
    std::fs::write(&cikti_yolu, &baytlar)
        .map_err(|e| format!("{} yazilamadi: {e}", cikti_yolu.display()))?;

    println!(
        "imaj olusturuldu: {} ({} sektor, {} bayt)",
        cikti_yolu.display(),
        imaj.sektor_sayisi(),
        baytlar.len()
    );
    println!("  ad               sektor  adet  giris  yukleme   bayrak");
    for girdi in &imaj.girdiler {
        let bayrak = if girdi.bayraklar & BAYRAK_OTOMATIK_BOOT != 0 {
            "BOOT"
        } else {
            "-"
        };
        println!(
            "  {:<16} {:>6}  {:>4}  {:>5}  0x{:<6X}  {bayrak}",
            girdi.ad, girdi.baslangic, girdi.sektor_sayisi, girdi.giris_ofseti, girdi.yukleme_ofseti
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// `baslat`: makineyi yalnızca disk takıp maske ROM'undan serbest bırakır.
///
/// `kos`'tan farkı, ana bilgisayarın belleğe hiçbir şey yüklememesidir; kod
/// bölgesini dolduran tek şey ROM'un DMA döngüsüdür.
fn baslat_komutu(argumanlar: &[String]) -> Result<ExitCode, String> {
    let mut imaj_yolu: Option<PathBuf> = None;
    let mut azami_adim = VARSAYILAN_ADIM;
    let mut grafik = false;
    let mut i = 0;
    while i < argumanlar.len() {
        match argumanlar[i].as_str() {
            "--adim" => {
                let deger = argumanlar
                    .get(i + 1)
                    .ok_or("--adim secenegi bir sayi ister")?;
                azami_adim = deger
                    .parse()
                    .map_err(|_| format!("--adim icin gecersiz sayi: '{deger}'"))?;
                i += 2;
            }
            "--grafik" => {
                grafik = true;
                i += 1;
            }
            baska if imaj_yolu.is_none() => {
                imaj_yolu = Some(PathBuf::from(baska));
                i += 1;
            }
            baska => return Err(format!("beklenmeyen arguman: '{baska}'")),
        }
    }
    let imaj_yolu = imaj_yolu.ok_or("baslat bir disk imaji ister")?;

    let disk = DiskAygiti::dosyadan(&imaj_yolu)
        .map_err(|h| format!("{}: {h}", imaj_yolu.display()))?;
    eprintln!(
        "disk bagli: {} ({} sektor)",
        imaj_yolu.display(),
        disk.sektor_sayisi()
    );

    let mut cpu = Cpu::yeni();
    cpu.io_ayarla(Box::new(TerminalIo::yeni()));
    cpu.disk_tak(Some(disk));
    cpu.onyukle();
    eprintln!("RESET: SK = 0x{:08X} (maske ROM)", ROM_TABANI);

    match calistir_secenekli(&mut cpu, azami_adim, grafik) {
        Ok(CalismaDurumu::Durdu(adim)) => match cpu.cikis_kodu() {
            Some(kod) => eprintln!("Bitis: CIKIS kodu {kod} ({adim} komut yurutuldu)"),
            None => eprintln!("Bitis: DUR ({adim} komut yurutuldu)"),
        },
        Ok(CalismaDurumu::SinirAsildi(adim)) => {
            eprintln!("Bitis: {adim} adim siniri asildi - program durmadi");
        }
        Err(tuzak) => {
            eprintln!("Bitis: TUZAK - {tuzak}");
            durumu_yaz(&cpu);
            return Err("onyukleme tuzakla sonlandi".to_string());
        }
    }
    durumu_yaz(&cpu);
    Ok(match cpu.cikis_kodu() {
        Some(kod) => ExitCode::from((kod & 0xFF) as u8),
        None => ExitCode::SUCCESS,
    })
}

/// Dosya adından dizin girdisi adı üretir (büyük harf, 16 ASCII karakter).
fn program_adi(yol: &Path) -> Result<String, String> {
    let govde = yol
        .file_stem()
        .and_then(|a| a.to_str())
        .ok_or_else(|| format!("{}: dosya adi cozulemedi", yol.display()))?;
    let ad: String = govde
        .chars()
        .filter(|c| c.is_ascii())
        .map(|c| c.to_ascii_uppercase())
        .take(DIZIN_AD_UZUNLUGU)
        .collect();
    if ad.is_empty() {
        return Err(format!("{}: ASCII bir program adi uretilemedi", yol.display()));
    }
    Ok(ad)
}

/// Dosyayı ikili olarak okur; CEKY imzası yoksa kaynak metin sayıp derler.
fn ikili_yukle(yol: &Path) -> Result<Ikili, String> {
    let baytlar =
        std::fs::read(yol).map_err(|e| format!("{} okunamadi: {e}", yol.display()))?;
    if Ikili::imzali_mi(&baytlar) {
        return Ikili::bayttan_coz(&baytlar).map_err(|h| format!("{}: {h}", yol.display()));
    }
    let metin = String::from_utf8(baytlar)
        .map_err(|_| format!("{}: ne CEKY ikilisi ne de UTF-8 metin", yol.display()))?;
    derle(&metin).map_err(|h| format!("{}: {h}", yol.display()))
}

fn metin_oku(yol: &Path) -> Result<String, String> {
    std::fs::read_to_string(yol).map_err(|e| format!("{} okunamadi: {e}", yol.display()))
}

fn durumu_yaz(cpu: &Cpu) {
    eprintln!("SK = 0x{:08X}, dongu = {}", cpu.sk, cpu.dongu());
    eprintln!(
        "pencere: {}  (tos_ptr={}, dokulme={})",
        cpu.pencere_dokumu(),
        cpu.tos_ptr,
        cpu.dokulme_sayisi()
    );
}
