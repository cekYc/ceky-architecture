//! Sanal grafik donanımı (VPU): 31-bit piksel, çift tampon ve hücre doldurucu.
//!
//! # 31-bit piksel sözcüğü (10-10-10-Z)
//!
//! Ekrandaki her piksel `@data` diyarında bağımsız bir sözcüktür. Bayt dizilimi
//! ya da 24/32-bit hizalama yoktur; renk bileşenleri işlemcinin doğal genişliğine
//! yerleşir:
//!
//! ```text
//!  30   29         20 19         10 9           0
//! +---+--------------+--------------+--------------+
//! | Z |   Mavi (B)   |   Yesil (G)  |  Kirmizi (R) |
//! +---+--------------+--------------+--------------+
//! ```
//!
//! Her bileşen 10 bittir (0..1023). Bit 30 katman maskesidir: kurulu bir piksel
//! arayüz/imleç katmanına aittir. Ana makineye basılırken bileşenler iki bit
//! sağa kaydırılıp `0x00RRGGBB` biçimine indirgenir.
//!
//! # Bellek düzeni
//!
//! Çözünürlük sabit `320 x 240 = 76 800` sözcüktür. İki tampon `@data` içinde
//! ardışıktır:
//!
//! | Tampon | Aralık |
//! | --- | --- |
//! | Ön (VPU tarar) | `0x0001_0000`..`0x0002_2BFF` |
//! | Arka (program çizer) | `0x0002_2C00`..`0x0003_57FF` |
//!
//! Takas `O(1)`'dir: yalnızca [`Vpu::fb_taban`] değişir, sözcük kopyalanmaz.
//!
//! # Zamanlama
//!
//! V-Blank duvar saatiyle değil, yürütülen komut sayısıyla ölçülür
//! ([`VSYNC_PERIYODU`]). Öykünücünün geri kalanı zaten böyle çalışır
//! (`ZAMANLAYICI`), ve bu sayede kare sınırları testlerde yinelenebilir olur.
//! Gerçek 60 Hz temposu, pencereyi süren `grafik` özelliğinin işidir.

use crate::KELIME_MASKESI;

// --- Ekran ------------------------------------------------------------------

/// Yatay piksel sayısı.
pub const EKRAN_GENISLIK: u32 = 320;
/// Dikey piksel sayısı.
pub const EKRAN_YUKSEKLIK: u32 = 240;
/// Bir karenin sözcük sayısı.
pub const KARE_SOZCUK: usize = (EKRAN_GENISLIK * EKRAN_YUKSEKLIK) as usize;

/// Ön tamponun taban adresi (açılışta VPU buradan tarar).
pub const ON_TAMPON: u32 = 0x0001_0000;
/// Arka tamponun taban adresi.
pub const ARKA_TAMPON: u32 = ON_TAMPON + KARE_SOZCUK as u32;

/// İki V-Blank arasındaki komut sayısı.
///
/// Duvar saati yerine komut sayacı kullanılır: öykünücü deterministik kalır ve
/// kare sınırları testlerde yinelenebilir olur.
pub const VSYNC_PERIYODU: u64 = 20_000;

/// Varsayılan hedef tazeleme hızı.
pub const VARSAYILAN_FPS: u32 = 60;

// --- Kontrol bitleri --------------------------------------------------------

/// `VPU_KONTROL` bit 0: VPU etkin.
pub const KONTROL_AKTIF: u32 = 1 << 0;
/// `VPU_KONTROL` bit 1: V-Blank kesmesi (IRQ2) izni.
pub const KONTROL_VSYNC_IRQ: u32 = 1 << 1;
/// `VPU_KONTROL` bit 2: tampon takasını sıradaki V-Blank'e zamanlar (strobe).
pub const KONTROL_TAKAS: u32 = 1 << 2;

/// `VPU_DURUM` bit 0: dikey karartma sürüyor.
pub const DURUM_VBLANK: u32 = 1 << 0;
/// `VPU_DURUM` bit 1: donanımsal dolgu meşgul.
///
/// Dolgu Rust tarafında tek dilim yazımıyla bittiği için bu bit hiçbir zaman
/// gözlenmez; yoklama döngüsü yazan yazılım yine de doğru çalışır.
pub const DURUM_BLIT_MESGUL: u32 = 1 << 1;

/// 10-bit bileşen maskesi.
pub const BILESEN_MASKESI: u32 = 0x3FF;
/// Katman/öncelik biti.
pub const KATMAN_BITI: u32 = 1 << 30;

/// 10-bit bileşenlerden 31-bit piksel sözcüğü kurar.
#[inline]
pub fn renk_kur(r: u32, g: u32, b: u32, z: bool) -> u32 {
    let z = if z { KATMAN_BITI } else { 0 };
    z | ((b & BILESEN_MASKESI) << 20) | ((g & BILESEN_MASKESI) << 10) | (r & BILESEN_MASKESI)
}

/// 31-bit piksel sözcüğünü ana makinenin `0x00RRGGBB` biçimine çevirir.
///
/// Her bileşen 10 bitten 8 bite iki kaydırmayla iner; katman biti ana makine
/// biçiminde karşılığı olmadığı için düşer.
#[inline(always)]
pub fn renk_cevir_31den_rgb888(hucre: u32) -> u32 {
    let r8 = ((hucre & BILESEN_MASKESI) >> 2) & 0xFF;
    let g8 = (((hucre >> 10) & BILESEN_MASKESI) >> 2) & 0xFF;
    let b8 = (((hucre >> 20) & BILESEN_MASKESI) >> 2) & 0xFF;
    (r8 << 16) | (g8 << 8) | b8
}

// --- Aygıt ------------------------------------------------------------------

/// Sanal grafik donanımının durumu.
///
/// Pencere açma işi burada değildir: çekirdek hiçbir pencereleme bağımlılığı
/// taşımaz. `grafik` özelliği açıkken `crate::grafik` bu durumu okuyup ekrana
/// basar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vpu {
    /// Tarama etkin mi (`KONTROL_AKTIF`).
    pub aktif: bool,
    /// V-Blank'te IRQ2 fırlatılsın mı (`KONTROL_VSYNC_IRQ`).
    pub vsync_irq_aktif: bool,
    /// VPU'nun ekrana taradığı tamponun taban adresi.
    pub fb_taban: u32,
    /// Sıradaki V-Blank'te takas istendi mi (strobe).
    pub takas_bekliyor: bool,
    /// Açılıştan (ya da son sıfırlamadan) beri taranan kare sayısı.
    pub kare_sayaci: u32,
    /// Dolgu rengi (31-bit piksel sözcüğü).
    pub blit_renk: u32,
    /// Dolgunun başlayacağı `@data` adresi.
    pub blit_hedef: u32,
    /// Hedef tazeleme hızı; 0 sınırsız demektir.
    pub fps_limit: u32,
    /// V-Blank sürüyor mu (`VPU_DURUM` bit 0).
    pub vblank: bool,
    /// Bir sonraki V-Blank'e kalan komut sayısı.
    pub geri_sayim: u64,
    /// Son karede yeni bir tarama tamamlandı mı; pencere sürücüsü tüketir.
    pub kare_hazir: bool,
}

impl Default for Vpu {
    fn default() -> Self {
        Self::yeni()
    }
}

impl Vpu {
    /// Kapalı bir VPU; ön tampondan tarar.
    pub fn yeni() -> Self {
        Self {
            aktif: false,
            vsync_irq_aktif: false,
            fb_taban: ON_TAMPON,
            takas_bekliyor: false,
            kare_sayaci: 0,
            blit_renk: 0,
            blit_hedef: ARKA_TAMPON,
            fps_limit: VARSAYILAN_FPS,
            vblank: false,
            geri_sayim: VSYNC_PERIYODU,
            kare_hazir: false,
        }
    }

    /// Programın çizmesi gereken tampon: VPU'nun taramadığı olan.
    pub fn arka_tampon(&self) -> u32 {
        if self.fb_taban == ON_TAMPON {
            ARKA_TAMPON
        } else {
            ON_TAMPON
        }
    }

    /// `VPU_KONTROL` okuması.
    pub fn kontrol(&self) -> u32 {
        let mut k = 0;
        if self.aktif {
            k |= KONTROL_AKTIF;
        }
        if self.vsync_irq_aktif {
            k |= KONTROL_VSYNC_IRQ;
        }
        if self.takas_bekliyor {
            k |= KONTROL_TAKAS;
        }
        k
    }

    /// `VPU_KONTROL` yazması.
    ///
    /// Bit 2 bir strobe'dur: kurulduğunda takas isteği bırakır, istek bir
    /// sonraki V-Blank'te tüketilir. Sıfır yazmak bekleyen isteği iptal eder.
    pub fn kontrol_yaz(&mut self, deger: u32) {
        self.aktif = deger & KONTROL_AKTIF != 0;
        self.vsync_irq_aktif = deger & KONTROL_VSYNC_IRQ != 0;
        self.takas_bekliyor = deger & KONTROL_TAKAS != 0;
    }

    /// `VPU_DURUM` okuması.
    pub fn durum(&self) -> u32 {
        if self.vblank {
            DURUM_VBLANK
        } else {
            0
        }
    }

    /// Bir komutluk zaman ilerletir; V-Blank sınırına gelindiyse `true` döner.
    ///
    /// Dönen değer, çağıranın IRQ2'yi toplaması gerektiğini bildirir. VPU kapalı
    /// olsa bile geri sayım işler; yalnızca kare üretilmez.
    pub fn ilerlet(&mut self) -> bool {
        self.vblank = false;
        self.geri_sayim = self.geri_sayim.saturating_sub(1);
        if self.geri_sayim > 0 {
            return false;
        }
        self.geri_sayim = VSYNC_PERIYODU;
        if !self.aktif {
            return false;
        }
        self.vblank = true;
        self.kare_sayaci = self.kare_sayaci.wrapping_add(1) & KELIME_MASKESI;
        self.kare_hazir = true;
        if self.takas_bekliyor {
            self.fb_taban = self.arka_tampon();
            self.takas_bekliyor = false;
        }
        self.vsync_irq_aktif
    }

    /// Çerçeve tamponunun `@data` içindeki geçerli bir dilimi mi.
    ///
    /// Tarama alanı bellek dışına taşıyorsa kare basılmaz; öykünücü tuzak
    /// üretmez, çünkü tarama işlemcinin değil VPU'nun işidir.
    pub fn tarama_araligi(&self, veri_boyu: usize) -> Option<(usize, usize)> {
        let bas = (self.fb_taban & KELIME_MASKESI) as usize;
        let son = bas.checked_add(KARE_SOZCUK)?;
        if son <= veri_boyu {
            Some((bas, son))
        } else {
            None
        }
    }
}

#[cfg(test)]
#[path = "vpu_testleri.rs"]
mod testler;
