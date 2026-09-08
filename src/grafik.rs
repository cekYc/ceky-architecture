//! `minifb` tabanlı pencere sürücüsü (`grafik` özelliği).
//!
//! Çekirdek hiçbir pencereleme bağımlılığı taşımaz: VPU'nun bütün mantığı
//! [`crate::cevre::vpu`] içindedir ve `--no-default-features` ile derlenen saf
//! çekirdek onu tam olarak çalıştırır. Bu modül yalnızca VPU'nun taradığı
//! kareyi ana makine penceresine basar.
//!
//! Kare sınırları öykünücünün komut sayacından gelir; pencere yalnızca
//! `VPU_FPS_LIMIT` ile istenen tempoyu uygular.

use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};

use crate::cevre::vpu::{renk_cevir_31den_rgb888, EKRAN_GENISLIK, EKRAN_YUKSEKLIK, KARE_SOZCUK};
use crate::cevre::{FARE_SAG, FARE_SOL, TUS_ASAGI, TUS_KOS, TUS_SAG, TUS_SOL, TUS_YUKARI};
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
        klavyeyi_aktar(&pencere, cpu);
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

/// Basılan tuşları klavyenin donanım kuyruğuna iter.
///
/// `KeyRepeat::Yes` ile okunur: basılı tutulan tuş yinelenir, metin girişinde
/// beklenen davranış budur. Eşlenmeyen tuşlar sessizce yok sayılır.
fn klavyeyi_aktar(pencere: &Window, cpu: &mut Cpu) {
    let buyuk = pencere.is_key_down(Key::LeftShift) || pencere.is_key_down(Key::RightShift);
    for tus in pencere.get_keys_pressed(KeyRepeat::Yes) {
        if let Some(glif) = glife_cevir(tus, buyuk) {
            cpu.klavye_tus_bas(glif);
        }
    }
}

/// `minifb` tuşunu 7-bit ASCII glife çevirir.
fn glife_cevir(tus: Key, buyuk: bool) -> Option<u32> {
    let harf = |taban: u8| {
        Some(if buyuk {
            taban as u32
        } else {
            (taban + 32) as u32
        })
    };
    match tus {
        Key::A => harf(b'A'),
        Key::B => harf(b'B'),
        Key::C => harf(b'C'),
        Key::D => harf(b'D'),
        Key::E => harf(b'E'),
        Key::F => harf(b'F'),
        Key::G => harf(b'G'),
        Key::H => harf(b'H'),
        Key::I => harf(b'I'),
        Key::J => harf(b'J'),
        Key::K => harf(b'K'),
        Key::L => harf(b'L'),
        Key::M => harf(b'M'),
        Key::N => harf(b'N'),
        Key::O => harf(b'O'),
        Key::P => harf(b'P'),
        Key::Q => harf(b'Q'),
        Key::R => harf(b'R'),
        Key::S => harf(b'S'),
        Key::T => harf(b'T'),
        Key::U => harf(b'U'),
        Key::V => harf(b'V'),
        Key::W => harf(b'W'),
        Key::X => harf(b'X'),
        Key::Y => harf(b'Y'),
        Key::Z => harf(b'Z'),
        Key::Key0 => Some(b'0' as u32),
        Key::Key1 => Some(b'1' as u32),
        Key::Key2 => Some(b'2' as u32),
        Key::Key3 => Some(b'3' as u32),
        Key::Key4 => Some(b'4' as u32),
        Key::Key5 => Some(b'5' as u32),
        Key::Key6 => Some(b'6' as u32),
        Key::Key7 => Some(b'7' as u32),
        Key::Key8 if buyuk => Some(b'*' as u32),
        Key::Key8 => Some(b'8' as u32),
        Key::Key9 => Some(b'9' as u32),
        Key::Space => Some(32),
        Key::Backspace => Some(8),
        Key::Enter => Some(10),
        Key::Minus => Some(b'-' as u32),
        Key::Period => Some(b'.' as u32),
        Key::Slash => Some(b'/' as u32),
        Key::Equal => Some(b'=' as u32),
        Key::Comma => Some(b',' as u32),
        Key::Semicolon => Some(b';' as u32),
        Key::Apostrophe => Some(39),
        // Kuyruk 7 bit tasir; ASCII olmayan tuslar kullanilmayan denetim
        // kodlarina esleniyor. `~` ve `>` kaydirmali tuslardan gelmedigi icin
        // dogrudan atanmis tuslardir: mikro-Flow'un `~>` isleci onlarsiz
        // yazilamazdi.
        Key::Backquote => Some(b'~' as u32),
        Key::RightBracket => Some(b'>' as u32),
        Key::LeftBracket => Some(b'<' as u32),
        Key::F5 => Some(TUS_KOS),
        Key::Left => Some(TUS_SOL),
        Key::Right => Some(TUS_SAG),
        Key::Up => Some(TUS_YUKARI),
        Key::Down => Some(TUS_ASAGI),
        _ => None,
    }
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
