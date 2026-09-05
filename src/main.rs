//! Emülatörün doğrulama sürücüsü.
//!
//! İki gösterim çalıştırır:
//!
//! 1. 1..10 toplamını hesaplayan döngüsel program; `Y0 == 55` doğrulanır.
//! 2. 8 elemanlı pencereyi taşıran ve dökülme/geri doldurma yolunu kullanan
//!    program; `Y0 == 78` doğrulanır.
//!
//! Doğrulamalardan biri başarısız olursa çıkış kodu 1'dir.

use std::process::ExitCode;

use yigin31::cpu::VARSAYILAN_DOKULME_TABANI;
use yigin31::komut::sokum;
use yigin31::{ornek_program, CalismaDurumu, Cpu, CpuTrap, KOD_BITI};

const ADIM_SINIRI: u64 = 10_000;

fn main() -> ExitCode {
    let mut hepsi_gecti = true;

    match toplam_gosterimi() {
        Ok(gecti) => hepsi_gecti &= gecti,
        Err(t) => {
            eprintln!("TUZAK (toplam gosterimi): {t}");
            hepsi_gecti = false;
        }
    }

    match dokulme_gosterimi() {
        Ok(gecti) => hepsi_gecti &= gecti,
        Err(t) => {
            eprintln!("TUZAK (dokulme gosterimi): {t}");
            hepsi_gecti = false;
        }
    }

    println!();
    if hepsi_gecti {
        println!("SONUC: TUM DOGRULAMALAR BASARILI");
        ExitCode::SUCCESS
    } else {
        println!("SONUC: DOGRULAMA BASARISIZ");
        ExitCode::FAILURE
    }
}

/// 1. gösterim: 1'den 10'a toplam.
fn toplam_gosterimi() -> Result<bool, CpuTrap> {
    baslik("1) 1..10 TOPLAMI");
    let program = ornek_program::toplam_1_10();
    listele(&program);

    let mut cpu = Cpu::yeni();
    cpu.yukle(KOD_BITI, &program)?;
    let durum = cpu.calistir(ADIM_SINIRI)?;

    println!();
    durumu_yaz(&cpu, durum);
    let y0 = cpu.y_oku(0)?;
    Ok(dogrula("Y0 == 55", y0 as i64, 55) & dogrula("derinlik == 1", cpu.derinlik() as i64, 1))
}

/// 2. gösterim: pencereyi taşıran yığın; dökülme ve geri doldurma yolu.
fn dokulme_gosterimi() -> Result<bool, CpuTrap> {
    baslik("2) PENCERE DOKULMESI (12 eleman)");
    let adet = 12usize;
    let program = ornek_program::dokulmeli_toplam(adet as i32);

    let mut cpu = Cpu::yeni();
    cpu.yukle(KOD_BITI, &program)?;

    // İlk `adet` komut yalnızca itmedir; pencerenin taştığı an burada görülür.
    for _ in 0..adet {
        cpu.adimi_calistir()?;
    }
    println!(
        "{adet} itmeden sonra: pencere {} / dokulme {} / toplam derinlik {}",
        cpu.derinlik(),
        cpu.dokulme_sayisi(),
        cpu.toplam_derinlik()
    );
    pencereyi_yaz(&cpu);
    dokulme_alanini_yaz(&cpu)?;

    let dokulen = cpu.dokulme_sayisi();
    let durum = cpu.calistir(ADIM_SINIRI)?;

    println!();
    durumu_yaz(&cpu, durum);
    let y0 = cpu.y_oku(0)?;
    let beklenen = (adet * (adet + 1) / 2) as i64;
    Ok(dogrula("dokulen eleman sayisi == 4", dokulen as i64, 4)
        & dogrula("Y0 == 78", y0 as i64, beklenen)
        & dogrula("dokulme alani bosaldi", cpu.dokulme_sayisi() as i64, 0)
        & dogrula("toplam derinlik == 1", cpu.toplam_derinlik() as i64, 1))
}

fn baslik(metin: &str) {
    println!();
    println!("=== {metin} ===");
}

fn listele(program: &[u32]) {
    println!("  adres       kelime      sokum");
    for (i, &kelime) in program.iter().enumerate() {
        println!(
            "  0x{:08X}  0x{:08X}  {}",
            KOD_BITI + i as u32,
            kelime,
            sokum(kelime)
        );
    }
}

fn durumu_yaz(cpu: &Cpu, durum: CalismaDurumu) {
    match durum {
        CalismaDurumu::Durdu(adim) => println!("Bitis: DUR ({adim} komut yurutuldu)"),
        CalismaDurumu::SinirAsildi(adim) => {
            println!("Bitis: adim siniri asildi ({adim} komut) - program durmadi")
        }
    }
    println!("SK = 0x{:08X}, calisiyor = {}", cpu.sk, cpu.calisiyor);
    pencereyi_yaz(cpu);
}

fn pencereyi_yaz(cpu: &Cpu) {
    println!("  pencere: {}  tos_ptr={}", cpu.pencere_dokumu(), cpu.tos_ptr);
}

fn dokulme_alanini_yaz(cpu: &Cpu) -> Result<(), CpuTrap> {
    if cpu.dokulme_sayisi() == 0 {
        println!("  dokulme alani: (bos)");
        return Ok(());
    }
    let mut parcalar = Vec::new();
    for i in 0..cpu.dokulme_sayisi() {
        let adres = VARSAYILAN_DOKULME_TABANI + i as u32;
        parcalar.push(format!("[0x{adres:04X}]={}", cpu.ram_oku(adres)?));
    }
    println!("  dokulme alani: {}", parcalar.join(" "));
    Ok(())
}

fn dogrula(ad: &str, gercek: i64, beklenen: i64) -> bool {
    let gecti = gercek == beklenen;
    println!(
        "  [{}] {ad}  (gercek: {gercek}, beklenen: {beklenen})",
        if gecti { "GECTI" } else { "KALDI" }
    );
    gecti
}
