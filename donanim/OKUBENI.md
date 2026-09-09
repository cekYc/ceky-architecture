# CEKY-31 RTL

Öykünücünün donanım karşılığı: Verilog-2001 modülleri, Icarus Verilog ile
simüle edilir, Tang Nano (Gowin EDA) hedeflenir.

Tasarım sözleşmesi ve plandaki çelişkilerin çözümü:
[../DONANIM_PLANI.md](../DONANIM_PLANI.md).

## Durum

| Modül | Durum | Doğrulama |
| --- | --- | --- |
| `pencere.v` | ✅ | Dökülme/dolma dahil birim testi |
| `alu.v` + `bolucu.v` | ✅ | **3 757 altın model vektörü**, 0 hata |
| `cekirdek.v` | ✅ | Dört gerçek `.flow` programı, bit-tam |
| `bellek.v` | ✅ | Adres kod çözücü, W^X, MMIO |
| `uart_tx.v` | ✅ | 8N1, seri hat testbench'te çözülüyor |
| `ceky31.v` | ✅ | Uçtan uca: pinden çıkan bayt dizisi |
| Kesme birimi | ⛔ | `SISTEM`/`KDON`/IRQ tuzak üretir |
| Disk / VPU / ağ | ⛔ | RTL'e taşınmadı |
| Boru hattı | ⛔ | Çok çevrimli FSM (gerekçe: `cekirdek.v` başlığı) |

## Kurulum

```bash
pacman -S mingw-w64-x86_64-iverilog        # msys2
```

## Koşturma

Program görüntüleri ve beklenen çıktılar **öykünücüden** üretilir — testbench
beklenen değerleri kendi hesaplamaz:

```bash
cd ..
cargo test --lib donanim_vektor -- --ignored --nocapture       # ALU vektorleri
cargo test --lib program_goruntulerini_uret -- --ignored --nocapture
cd donanim
./sina.sh          # tum sinamalar
./sina.sh 3        # 3 cevrim bellek gecikmesiyle (duraklatma agi)
./kos.sh dokulme   # tek program
```

Beklenen çıktı:

```
=== RTL <-> altin model (bellek beklemesi: 0 cevrim) ===
pencere_tb: TAMAM
alu_tb: 3757 vektor, 0 hata -- TAMAM
tam_akis   RTL: komut 34, dokulme 0, dolma 0, uart 3, cevrim 203, tuzak 0
           -> altin modelle BIREBIR ayni
divmod     RTL: komut 48, dokulme 0, dolma 0, uart 1, cevrim 363, tuzak 0
           -> altin modelle BIREBIR ayni
dokulme    RTL: komut 3247, dokulme 814, dolma 814, uart 3, cevrim 22347, tuzak 0
           -> altin modelle BIREBIR ayni
demo       RTL: komut 1224, dokulme 0, dolma 0, uart 29, cevrim 8577, tuzak 0
           -> altin modelle BIREBIR ayni
ceky31     ceky31_tb: TAMAM -- pinden cikan metin dogru
=== TAMAM: butun programlar altin modelle ayni ===
```

## Doğrulama neye dayanıyor?

Testbench'ler "makul bir CPU" sınamıyor; **öykünücünün 453 testle kilitli
davranışını** sınıyor:

- `alu_vektor.txt`: 13 işleç × 17 işlenen² = 3 757 satır, hepsi öykünücü
  koşturularak üretildi. Sınır değerler dâhil: `2^30-1`, `-2^30`, `-1`,
  kaydırma doyurması, `-2^30 / -1` taşması.
- `<program>_kod.hex` / `_veri.hex`: `ceky derle-flow` çıktısının ta kendisi.
- `<program>_beklenen.txt`: aynı ikilinin öykünücüdeki koşusu — komut sayısı,
  dökülme, dolma ve UART metni.

En sıkı sınama `dokulme` programı: özyinelemeli `fib(10)` pencereyi sürekli
taşırıyor ve RTL **814 dökülme / 814 dolma** üretiyor — öykünücüyle rakam
rakam aynı. Bu, dairesel pencerenin, dökülme durum makinesinin ve dolma
sırasının bit düzeyinde doğru olduğunu gösterir.

Bellek gecikmesi (`./sina.sh 3`) çevrim sayısını değiştiriyor (22 347 →
36 987) ama sonuçları değiştirmiyor: duraklatma ağı çalışıyor.

## Tang Nano'ya sentez

`ceky31.v` üst modüldür. Program görüntüsü `+define+KOD_DOSYA=...` ile
belleğe gömülür; Gowin EDA bunu BRAM ilk değeri olarak işler.

```
ceky31 #(
    .SAAT_HZ(27_000_000),      // Tang Nano 9K kristali
    .BAUD(115_200),
    .GIRIS(31'h4000_0000),
    .VERI_BITI(17),            // 128 K sozcuk veri
    .KOD_BITI_SAY(14)          // 16 K sozcuk kod
)
```

Pin atamaları için bir `.cst` dosyası gerekir (`clk`, `rst_n`,
`uart_tx_pin`, `led[1:0]`); kart revizyonuna göre değiştiği için depoda
tutulmuyor.

**Sentez bu ortamda denenmedi** — Gowin EDA kurulu değil. Kaynak kullanımı,
yerleşim ve zamanlama kapanışı (`SAAT_HZ` gerçekten tutuyor mu) araç raporundan
okunmalıdır. `bolucu.v` 31 çevrimlik olduğu için kritik yol büyük olasılıkla
çarpmadadır; Gowin bunu DSP kaskadına eşler.

## Sonraki adımlar

1. **Kesme birimi.** `SISTEM`/`KDON`, IRQ hatları, vektör tablosundan dolaylı
   sıçrama ve `BAGLAM_KAYDET`/`YUKLE` bağlam serileştirmesi. `mini_os.ceky` bu
   birim gelince koşar. Öykünücü bu arada ön alımlı çizelgelemeye geçtiği için
   listeye üç parça daha eklendi: zamanlayıcı bloğu (`0xFE50..0xFE52`), kesme
   çerçevesi penceresi (`0xFE0E`/`0xFE0F`) ve IRQ0 gönderiminde tam pencere
   tahliyesi. Üçü de kesme biriminin üstüne oturur.
2. **Boru hattı.** Çok çevrimli FSM'nin üstüne 3 aşama. Aynı `sina.sh` altında
   yapılabilir: bit-tam eşitlik zaten kilitli, boru hattı onu bozmamalı.
3. **Disk + maske ROM.** Diskten önyükleme (`ceky baslat`) RTL'e taşınırsa
   `SIFIRLAMA_SK` gerçekten ROM'u gösterebilir.
4. **VPU.** Çerçeve tamponu ve HDMI/LCD sürücüsü; `masa.flow` o zaman gerçek
   ekranda koşar.
