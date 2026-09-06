//! `minifb` tabanlı pencere sürücüsü (`grafik` özelliği).
//!
//! Çekirdek hiçbir pencereleme bağımlılığı taşımaz: VPU'nun bütün mantığı
//! [`crate::cevre::vpu`] içindedir ve `--no-default-features` ile derlenen saf
//! çekirdek onu tam olarak çalıştırır. Bu modül yalnızca VPU'nun taradığı
//! kareyi ana makine penceresine basar.
//!
//! Kare sınırları öykünücünün komut sayacından gelir; pencere yalnızca
//! `VPU_FPS_LIMIT` ile istenen tempoyu uygular.

use minifb::{Key, MouseButton, MouseMode, Window, WindowOptions};

use crate::cevre::vpu::{renk_cevir_31den_rgb888, EKRAN_GENISLIK, EKRAN_YUKSEKLIK, KARE_SOZCUK};
use crate::cevre::{FARE_SAG, FARE_SOL};
use crate::cpu::{CalismaDurumu, Cpu, CpuTrap};

/// Pencere başlığı.
pub const BASLIK: &str = "CEKY-31 VPU Display";

/// Öykünücüyü bir pencere açarak çalıştırır.
///
/// İşlemci kare kare ilerletilir: her V-Blank'te tarama alanı ana makine
/// biçimine çevrilip pencereye basılır. Program durduğunda pencere açık kalır
/// ve kullanıcı `Esc` ile ya da pencereyi kapatarak çıkar; böylece son kare
/// ekranda incelenebilir.
pub fn pencerede_kos(cpu: &mut Cpu, azami_adim: u64) -> Result<CalismaDurumu, CpuTrap> {
    let mut pencere = match Window::new(
        BASLIK,
        EKRAN_GENISLIK as usize,
        EKRAN_YUKSEKLIK as usize,
        WindowOptions {
            scale: minifb::Scale::X2,
            ..WindowOptions::default()
        },
    ) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("ceky: pencere acilamadi ({e}); penceresiz devam ediliyor");
            return cpu.calistir(azami_adim);
        }
    };
    hizi_uygula(&mut pencere, cpu);

    let mut tampon = vec![0u32; KARE_SOZCUK];
    let mut adim = 0u64;
    // `None` iken program hâlâ koşuyor demektir.
    let mut durum: Option<CalismaDurumu> = None;

    while pencere.is_open() && !pencere.is_key_down(Key::Escape) {
        // Program hâlâ koşuyorsa bir kare kadar ilerlet.
        if durum.is_none() {
            while adim < azami_adim {
                if !cpu.calisiyor {
                    durum = Some(CalismaDurumu::Durdu(cpu.dongu()));
                    break;
                }
                cpu.adimi_calistir()?;
                adim += 1;
                if cpu.vpu().kare_hazir {
                    cpu.vpu_mut().kare_hazir = false;
                    break;
                }
            }
            if durum.is_none() && adim >= azami_adim {
                durum = Some(CalismaDurumu::SinirAsildi(adim));
            }
            hizi_uygula(&mut pencere, cpu);
        }

        fareyi_aktar(&pencere, cpu);
        kareyi_cevir(cpu, &mut tampon);
        if let Err(e) = pencere.update_with_buffer(
            &tampon,
            EKRAN_GENISLIK as usize,
            EKRAN_YUKSEKLIK as usize,
        ) {
            eprintln!("ceky: pencere guncellenemedi: {e}");
            break;
        }
    }

    Ok(durum.unwrap_or(CalismaDurumu::SinirAsildi(adim)))
}

/// VPU'nun taradığı kareyi ana makine biçimine çevirir.
///
/// VPU kapalıysa ya da tarama alanı bellek dışına taşıyorsa kare siyah kalır.
fn kareyi_cevir(cpu: &Cpu, hedef: &mut [u32]) {
    match cpu.tarama_karesi() {
        Some(kare) if cpu.vpu().aktif => {
            for (cikti, &hucre) in hedef.iter_mut().zip(kare) {
                *cikti = renk_cevir_31den_rgb888(hucre);
            }
        }
        _ => hedef.fill(0),
    }
}

/// Pencerenin fare durumunu işlemcinin yazmaçlarına aktarır.
///
/// Konum `Discard` kipiyle okunur: imleç pencerenin dışına çıktığında son
/// geçerli konum korunur, böylece sürükleme kenarda kopmaz.
fn fareyi_aktar(pencere: &Window, cpu: &mut Cpu) {
    let (x, y) = match pencere.get_mouse_pos(MouseMode::Discard) {
        Some((x, y)) => (x as i64, y as i64),
        None => {
            let onceki = cpu.fare();
            (onceki.x as i64, onceki.y as i64)
        }
    };
    let mut dugmeler = 0;
    if pencere.get_mouse_down(MouseButton::Left) {
        dugmeler |= FARE_SOL;
    }
    if pencere.get_mouse_down(MouseButton::Right) {
        dugmeler |= FARE_SAG;
    }
    cpu.fare_ayarla(x, y, dugmeler);
}

/// `VPU_FPS_LIMIT` değerini pencereye uygular.
fn hizi_uygula(pencere: &mut Window, cpu: &Cpu) {
    let fps = cpu.vpu().fps_limit;
    if fps == 0 {
        pencere.set_target_fps(0);
    } else {
        pencere.set_target_fps(fps as usize);
    }
}
