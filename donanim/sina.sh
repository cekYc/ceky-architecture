#!/bin/sh
# sina.sh -- RTL cekirdegini altin modele karsi sinar.
#
# Her program icin:
#   1. tb/<ad>_kod.hex + tb/<ad>_veri.hex yuklenir (oykunucunun derledigi ikili)
#   2. RTL kosturulur, sonuc tb/<ad>_rtl.txt'e altin modelin biciminde yazilir
#   3. tb/<ad>_beklenen.txt ile birebir karsilastirilir
#
# Iki testbench bu kalibin disindadir ve altin model karsilastirmasi yapmaz:
#   girdi_tb      -- 0xFE40..0xFE44 semantigi (cekirdeksiz, bellek.v surulur)
#   kod_alani_tb  -- kod bolgesi siniri KOD_BITI_SAY ile olcekleniyor mu
#   tuzak_tb      -- ariza vektorleri: konuk budandi mi ve dogru yoldan mi
#   sd_spi_tb     -- SPI ilklendirme ve blok okuma (davranissal kart modeli)
#   disk_tb       -- sektor esleme, sozcuk cozme, DMA yolu ve MESGUL sozlesmesi
#   onyukleme_tb  -- makine SD karttan aciliyor; metin karsilastirilir, sayaclar
#                    degil (ROM'un yoklama donguleri RTL'de gercekten donuyor)
#   girdi_uyku_tb -- olay uykusunun pinden gelen girdiyle uyanmasi. Oykunucude
#                    girdi surulmedigi icin ayni ikili orada tavan sureyle
#                    (8 706 346 komut) uyanir; RTL'de 18 343 komutta biter.
#                    Olculen sey bu fark: testbench komut sayisini denetler.
#
# Goruntuler ve beklenen ciktilar oykunucudan uretilir:
#   cargo test --lib program_goruntulerini_uret -- --ignored --nocapture
#
# Kullanim:  ./sina.sh [bekleme_cevrimi]
#            bekleme > 0 iken duraklatma agi (harici PSRAM) sinanir.

set -e
BEK=${1:-0}
KAYNAK="pencere.v alu.v bolucu.v cekirdek.v bellek.v"
HATA=0

echo "=== RTL <-> altin model (bellek beklemesi: $BEK cevrim) ==="

# --- Birim testleri ---------------------------------------------------------
iverilog -g2012 -o /tmp/ceky_pencere.out pencere.v tb/pencere_tb.v
vvp /tmp/ceky_pencere.out | grep -v '\$finish' || true

iverilog -g2012 -o /tmp/ceky_alu.out alu.v bolucu.v tb/alu_tb.v
vvp /tmp/ceky_alu.out | grep -v '\$finish' || true

# --- Program kosulari -------------------------------------------------------
for AD in tam_akis divmod dokulme demo coklu_gorev kesme uyuyan_gorev tuzak_gorev; do
    iverilog -g2012 -o /tmp/ceky_$AD.out \
        -DKOD_DOSYA=\"tb/${AD}_kod.hex\" \
        -DVERI_DOSYA=\"tb/${AD}_veri.hex\" \
        -DRTL_CIKTI=\"tb/${AD}_rtl.txt\" \
        -DGIRIS=31\'h40000000 \
        -DBEKLEME=$BEK \
        -DAZAMI_CEVRIM=20000000 \
        $KAYNAK tb/cekirdek_tb.v
    printf '%-10s ' "$AD"
    vvp /tmp/ceky_$AD.out 2>/dev/null | grep '^RTL:' || true
    # Verilog Windows uzerinde CRLF yazar; karsilastirma satir sonundan bagimsiz.
    # -a: coklu_gorev ciktisi bir NUL glif tasir (kilitsiz gunlukteki yaris
    # deligi) ve diff onu ikili dosya sanip metin karsilastirmasini atlar.
    if diff -a -q --strip-trailing-cr "tb/${AD}_beklenen.txt" "tb/${AD}_rtl.txt" > /dev/null 2>&1; then
        echo "           -> altin modelle BIREBIR ayni"
    else
        echo "           -> FARK VAR:"
        diff -a --strip-trailing-cr "tb/${AD}_beklenen.txt" "tb/${AD}_rtl.txt" | head -10
        HATA=1
    fi
done

# --- Kod alani siniri: parametreye bagli mi --------------------------------
iverilog -g2012 -DBEKLEME=$BEK -o /tmp/ceky_kod_alani.out bellek.v tb/kod_alani_tb.v
printf '%-10s ' "kod alani"
vvp /tmp/ceky_kod_alani.out 2>/dev/null | grep -E 'TAMAM|HATA' || HATA=1
vvp /tmp/ceky_kod_alani.out 2>/dev/null | grep -q 'TAMAM' || HATA=1

# --- Girdi yazmaclari: yikici okuma semantigi -------------------------------
iverilog -g2012 -DBEKLEME=$BEK -o /tmp/ceky_girdi.out bellek.v tb/girdi_tb.v
printf '%-10s ' "girdi"
vvp /tmp/ceky_girdi.out 2>/dev/null | grep -E 'TAMAM|HATA' || HATA=1
vvp /tmp/ceky_girdi.out 2>/dev/null | grep -q 'TAMAM' || HATA=1

# --- Olay uykusu: gorev gercek girdiyle uyaniyor mu -------------------------
# Altin model karsilastirmasi yok: oykunucude girdi surulmedigi icin program
# orada tavan suresini bekler. Dogrulama davranissaldir -- program tavan
# suresinin yuzde birinden az komutla bitiyorsa uyanma olaydan gelmistir.
iverilog -g2012 -DBEKLEME=$BEK -DAZAMI_CEVRIM=20000000     -o /tmp/ceky_girdi_uyku.out $KAYNAK tb/girdi_uyku_tb.v
printf '%-10s ' "olay uykusu"
vvp /tmp/ceky_girdi_uyku.out 2>/dev/null | grep -E 'TAMAM|HATA' || HATA=1
vvp /tmp/ceky_girdi_uyku.out 2>/dev/null | grep -q 'TAMAM' || HATA=1

# --- Kesme birimi: pin seviyesinde on alim dogrulamasi ----------------------
# Cikti esitligi "dogru sonuc" der; bu testbench "dogru yoldan" der: vektor
# 16 dolayli okunuyor mu, cizelgeleyici derinlik 0'da mi uyaniyor, baglam
# gercekten serilestiriliyor mu.
iverilog -g2012 -o /tmp/ceky_coklu.out $KAYNAK tb/coklu_gorev_tb.v
printf '%-10s ' "on alim"
vvp /tmp/ceky_coklu.out 2>/dev/null | grep -E 'TAMAM|HATA' || HATA=1
vvp /tmp/ceky_coklu.out 2>/dev/null | grep -q 'TAMAM' || HATA=1

# --- Ariza vektorleri: konuk budandi mi, dogru yoldan mi -------------------
iverilog -g2012 -o /tmp/ceky_tuzak.out $KAYNAK tb/tuzak_tb.v
printf '%-10s ' "tuzak"
vvp /tmp/ceky_tuzak.out 2>/dev/null | grep -E 'TAMAM|HATA' || HATA=1
vvp /tmp/ceky_tuzak.out 2>/dev/null | grep -q 'TAMAM' || HATA=1

# --- SPI efendisi: ilklendirme, blok okuma, geri baski ----------------------
# Desen imaji (bayt i = i+1) testbench icinde hesaplanabildigi icin altin
# dosya gerekmez.
iverilog -g2012 -o /tmp/ceky_sdspi.out sd_spi.v tb/sd_kart_modeli.v tb/sd_spi_tb.v
printf '%-10s ' "spi"
vvp /tmp/ceky_sdspi.out 2>/dev/null | grep -E 'TAMAM|HATA' || HATA=1
vvp /tmp/ceky_sdspi.out 2>/dev/null | grep -q 'TAMAM' || HATA=1

# --- Disk denetleyicisi: sektor esleme, sozcuk cozme, DMA, MESGUL -----------
iverilog -g2012 -DBEKLEME=$BEK -o /tmp/ceky_disk.out     bellek.v disk_denetleyici.v sd_spi.v tb/sd_kart_modeli.v tb/disk_tb.v
printf '%-10s ' "disk"
vvp /tmp/ceky_disk.out 2>/dev/null | grep -E 'TAMAM|HATA' || HATA=1
vvp /tmp/ceky_disk.out 2>/dev/null | grep -q 'TAMAM' || HATA=1

# --- Onyukleme: makine SD karttan aciliyor ----------------------------------
# Altin model karsilastirmasi metin uzerindendir, sayaclar uzerinden degil:
# ROM'un yoklama donguleri RTL'de gercekten donuyor, oykunucude ilk turda
# cikiyor. Ayni ikili, ayni cikti; komut sayisi kacinilmaz olarak farkli.
iverilog -g2012 -DBEKLEME=$BEK -o /tmp/ceky_onyukleme.out     pencere.v alu.v bolucu.v cekirdek.v bellek.v uart_tx.v     disk_denetleyici.v sd_spi.v ceky31.v tb/sd_kart_modeli.v tb/onyukleme_tb.v
printf '%-10s ' "onyukleme"
vvp /tmp/ceky_onyukleme.out 2>/dev/null | grep -E 'TAMAM|HATA' || HATA=1
vvp /tmp/ceky_onyukleme.out 2>/dev/null | grep -q 'TAMAM' || HATA=1

# --- Ust modul: gercek UART pininden cikan bayt dizisi ----------------------
iverilog -g2012 -o /tmp/ceky_top.out     -DKOD_DOSYA=\"tb/demo_kod.hex\"     -DVERI_DOSYA=\"tb/demo_veri.hex\"     pencere.v alu.v bolucu.v cekirdek.v bellek.v uart_tx.v disk_denetleyici.v sd_spi.v ceky31.v tb/ceky31_tb.v
printf '%-10s ' "ceky31"
vvp /tmp/ceky_top.out 2>/dev/null | grep -E 'TAMAM|HATA' || HATA=1

if [ $HATA -eq 0 ]; then
    echo "=== TAMAM: butun programlar altin modelle ayni ==="
else
    echo "=== HATA: farklar var ==="
    exit 1
fi
