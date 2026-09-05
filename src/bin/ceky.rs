//! `ceky` — kaynak dosyayı çalıştırılabilir ikiliye çeviren ve çalıştıran araç.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use yigin31::derleyici::derle;
use yigin31::ikili::Ikili;
use yigin31::komut::sokum;
use yigin31::{CalismaDurumu, Cpu, TerminalIo};

const VARSAYILAN_ADIM: u64 = 1_000_000;

const YARDIM: &str = "\
ceky - 31-bit pencereli yigin islemcisi montaj araci

Kullanim:
  ceky derle <kaynak.ceky|.asm> [-o <cikti.bin>]
  ceky kos   <dosya> [--adim <n>]
  ceky sok   <dosya>

Komutlar:
  derle   Kaynak metni calistirilabilir CEKY ikilisine cevirir.
          -o verilmezse cikti, kaynagin yaninda .bin uzantisiyla olusur.
  kos     Programi yukleyip calistirir ve bitis durumunu yazar.
  sok     Programin komutlarini okunabilir montaj metnine cevirir.

kos ve sok, hem derlenmis .bin dosyalarini hem de kaynak metni kabul eder;
dosya CEKY imzasiyla basliyorsa ikili, aksi halde kaynak olarak islenir.

kos calisirken programin konsol cikisi stdout'a, emulatorun durum satirlari
stderr'e gider; boylece program ciktisi boru hattinda temiz kalir. Program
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
        "kos" => kos_komutu(&argumanlar[1..]),
        "sok" => sok_komutu(&argumanlar[1..]),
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

fn kos_komutu(argumanlar: &[String]) -> Result<ExitCode, String> {
    let mut yol: Option<PathBuf> = None;
    let mut azami_adim = VARSAYILAN_ADIM;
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
    cpu.ikiliyi_yukle(&ikili)
        .map_err(|t| format!("program yuklenemedi: {t}"))?;

    match cpu.calistir(azami_adim) {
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
