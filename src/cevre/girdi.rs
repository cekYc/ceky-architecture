//! İşaretleme ve klavye aygıtları.
//!
//! İkisi de programa **salt okunurdur**: durum dışarıdan gelir. Pencereli
//! kipte `crate::grafik` her karede sürer, testler
//! [`crate::cpu::Cpu::fare_ayarla`] ve [`crate::cpu::Cpu::klavye_tus_bas`] ile
//! doğrudan besler. Böylece girdi bağımlı davranış pencere açmadan sınanabilir.

use std::collections::VecDeque;

// --- ASCII olmayan tuşların glif kodları -------------------------------------
//
// Kuyruk 7 bitlik glif taşır; F5'in ve ok tuşlarının ASCII karşılığı yoktur.
// Yazdırılabilir aralığın (32..126) altında, sistemde başka anlamı olmayan
// denetim kodlarına eşlendiler. Program bunları sıradan glif gibi okur.

/// F5 — düzenleyicideki kodu derleyip çalıştırır.
pub const TUS_KOS: u32 = 5;
/// Sol ok.
pub const TUS_SOL: u32 = 17;
/// Sağ ok.
pub const TUS_SAG: u32 = 18;
/// Yukarı ok.
pub const TUS_YUKARI: u32 = 19;
/// Aşağı ok.
pub const TUS_ASAGI: u32 = 20;

/// `FARE_DURUM` bit 0: sol düğme basılı.
pub const FARE_SOL: u32 = 1 << 0;
/// `FARE_DURUM` bit 1: sağ düğme basılı.
pub const FARE_SAG: u32 = 1 << 1;

/// `GIRDI_DURUM` bit 0: klavye tamponunda okunmamış tuş var.
pub const GIRDI_KLAVYE_HAZIR: u32 = 1 << 0;
/// `GIRDI_DURUM` bit 1: son okumadan beri fare durumu değişti.
pub const GIRDI_FARE_DEGISTI: u32 = 1 << 1;

/// Klavye FIFO kuyruğunun kapasitesi (sözcük).
pub const KLAVYE_KUYRUK_BOYU: usize = 16;

/// İşaretleme aygıtının durumu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Fare {
    /// Yatay konum.
    pub x: u32,
    /// Dikey konum.
    pub y: u32,
    /// Basılı düğmelerin maskesi.
    pub dugmeler: u32,
}

/// Klavyenin donanımsal glif kuyruğu.
///
/// Tuşlar 7-bit ASCII glif olarak sıraya girer; `KLAVYE_KOD` okuması en eskiyi
/// çeker ve kuyruktan düşürür. Kuyruk dolduğunda yeni tuşlar sessizce düşer —
/// bekleyen girdinin bozulması, kaybolmasından beterdir.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Klavye {
    kuyruk: VecDeque<u32>,
    /// Kuyruk dolu olduğu için düşürülen tuş sayısı (tanılama).
    pub dusen: u64,
}

impl Klavye {
    /// Boş bir kuyruk.
    pub fn yeni() -> Self {
        Self::default()
    }

    /// Tuşu kuyruğa ekler.
    ///
    /// Glif 7 bite maskelenir. Sıfır kabul edilmez: `KLAVYE_KOD` boş kuyruk
    /// için de sıfır döndüğü üzere, kuyrukta duran bir sıfır "veri var ama
    /// değeri yok" gibi okunurdu.
    pub fn tus_bas(&mut self, glif: u32) {
        let glif = glif & 0x7F;
        if glif == 0 {
            return;
        }
        if self.kuyruk.len() >= KLAVYE_KUYRUK_BOYU {
            self.dusen = self.dusen.wrapping_add(1);
            return;
        }
        self.kuyruk.push_back(glif);
    }

    /// En eski tuşu çeker; kuyruk boşsa `0`.
    pub fn tus_cek(&mut self) -> u32 {
        self.kuyruk.pop_front().unwrap_or(0)
    }

    /// Kuyrukta bekleyen tuş var mı.
    pub fn hazir(&self) -> bool {
        !self.kuyruk.is_empty()
    }

    /// Bekleyen tuş sayısı.
    pub fn bekleyen(&self) -> usize {
        self.kuyruk.len()
    }

    /// Kuyruğu boşaltır.
    pub fn temizle(&mut self) {
        self.kuyruk.clear();
        self.dusen = 0;
    }
}

#[cfg(test)]
#[path = "girdi_testleri.rs"]
mod testler;
