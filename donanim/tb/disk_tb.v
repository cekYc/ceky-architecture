// disk_tb.v -- disk denetleyicisi, DMA yolu ve MESGUL sozlesmesinin birim testi.
//
// Cekirdek yok: `bellek.v`'nin cekirdek portu testbench tarafindan surulur, SPI
// hattinin ucunda `sd_kart_modeli.v` durur. Boylece sinanan sey islemcinin o
// anda ne yaptigi degil, denetleyicinin sozlesmesidir:
//
//   * Komut verilince DISK_DURUM gercekten MESGUL (1) okunur -- oykunucudeki
//     atomik aktarimin silikondaki karsiligi budur
//   * 64 sozcuk dogru RAM adreslerine, dogru sirada ve **kucuk uclu** cozulmus
//     olarak duser
//   * En ust bit kirpilir: imajdaki 32-bit degerin bit 31'i 31-bit kelimeye
//     girmez (sozcuk 31 bunu ozellikle tetikler)
//   * LBA'nin tek/cift yarimi dogru secilir -- 1 SD blogu 2 CekyFS sektorudur
//   * Kapasite disi sektor ve korumali DMA hedefi DISK_HATA verir
//
// Imaj `tb/sd_desen.hex`: bayt i = (i + 1) & 0xFF, 1024 bayt = 4 sektor.
// Beklenen sozcukler bu desenden hesaplanir; ayri bir altin dosya gerekmez.
//
//   iverilog -g2012 -DBEKLEME=0 -o x bellek.v disk_denetleyici.v sd_spi.v \
//       tb/sd_kart_modeli.v tb/disk_tb.v && vvp x

`timescale 1ns / 1ps
`default_nettype none

module disk_tb;

    reg clk = 0, rst = 1;

    reg         istek = 0, yaz = 0, getir = 0;
    reg  [30:0] adres = 0, yaz_veri = 0;
    wire [30:0] oku_veri;
    wire        hazir;
    wire [2:0]  hata;

    wire        uart_yaz;
    wire [7:0]  uart_veri;
    wire        cikis_istek;
    wire [30:0] cikis_kodu;
    wire        sayac_komut_sifirla;
    wire        irq0_istek, tam_tahliye_izni, baglam_kaydet, baglam_yukle;
    wire [30:0] baglam_tcb;

    wire        disk_yaz;
    wire [30:0] disk_adres, disk_veri;
    wire [30:0] reg_sektor, reg_hedef, reg_durum, reg_kapasite;
    wire        dma_istek, dma_yaz_mi, dma_hazir, dma_hata;
    wire [30:0] dma_adres, dma_veri;

    wire        sd_oku_istek, sd_duraklat;
    wire [31:0] sd_blok;
    wire        sd_mesgul, sd_kart_hazir, sd_hata, sd_bayt_gecerli;
    wire [7:0]  sd_bayt;
    wire        sd_cs_n, sd_sck, sd_mosi, sd_miso;

    integer hatalar = 0;

    bellek #(.VERI_BITI(16), .KOD_BITI_SAY(12), .BEKLEME(`BEKLEME)) u_bel (
        .clk(clk), .rst(rst),
        .istek(istek), .yaz(yaz), .getir(getir),
        .adres(adres), .yaz_veri(yaz_veri),
        .oku_veri(oku_veri), .hazir(hazir), .hata(hata),
        .uart_yaz(uart_yaz), .uart_veri(uart_veri),
        .cikis_istek(cikis_istek), .cikis_kodu(cikis_kodu),
        .sayac_komut(31'd0), .sayac_dokulme(31'd0), .sayac_dolma(31'd0),
        .sayac_komut_sifirla(sayac_komut_sifirla),
        .komut_bitti(1'b0), .irq0_onay(1'b0),
        .irq0_istek(irq0_istek), .tam_tahliye_izni(tam_tahliye_izni),
        .baglam_kaydet(baglam_kaydet), .baglam_yukle(baglam_yukle),
        .baglam_tcb(baglam_tcb),
        .kesme_sk(31'd0), .kesme_bayrak(31'd0), .tuzak_sk(31'd0),
        .klavye_bas(1'b0), .klavye_glif(7'd0),
        .fare_x_i(16'd0), .fare_y_i(16'd0), .fare_dugme_i(2'd0),
        .disk_yaz(disk_yaz), .disk_adres(disk_adres), .disk_veri(disk_veri),
        .disk_sektor(reg_sektor), .disk_hedef(reg_hedef),
        .disk_durum(reg_durum), .disk_kapasite(reg_kapasite),
        .dma_istek(dma_istek), .dma_yaz_mi(dma_yaz_mi),
        .dma_adres(dma_adres), .dma_veri(dma_veri),
        .dma_hazir(dma_hazir), .dma_hata(dma_hata)
    );

    // Desen imaji 1024 bayt = 4 CekyFS sektoru.
    disk_denetleyici #(.KAPASITE(4)) u_disk (
        .clk(clk), .rst(rst),
        .mmio_yaz(disk_yaz), .mmio_adres(disk_adres), .mmio_veri(disk_veri),
        .reg_sektor(reg_sektor), .reg_hedef(reg_hedef),
        .reg_durum(reg_durum), .reg_kapasite(reg_kapasite),
        .dma_istek(dma_istek), .dma_yaz_mi(dma_yaz_mi),
        .dma_adres(dma_adres), .dma_veri(dma_veri),
        .dma_hazir(dma_hazir), .dma_hata(dma_hata),
        .sd_oku_istek(sd_oku_istek), .sd_blok(sd_blok),
        .sd_duraklat(sd_duraklat),
        .sd_mesgul(sd_mesgul), .sd_kart_hazir(sd_kart_hazir), .sd_hata(sd_hata),
        .sd_bayt_gecerli(sd_bayt_gecerli), .sd_bayt(sd_bayt)
    );

    sd_spi #(.BOLEN_YAVAS(34), .BOLEN_HIZLI(1)) u_spi (
        .clk(clk), .rst(rst),
        .oku_istek(sd_oku_istek), .blok_adresi(sd_blok), .duraklat(sd_duraklat),
        .mesgul(sd_mesgul), .kart_hazir(sd_kart_hazir), .hata(sd_hata),
        .bayt_gecerli(sd_bayt_gecerli), .bayt(sd_bayt),
        .sd_cs_n(sd_cs_n), .sd_sck(sd_sck), .sd_mosi(sd_mosi), .sd_miso(sd_miso)
    );

    sd_kart_modeli #(
        .imaj_hex("tb/sd_desen.hex"), .bayt_sayisi(1024)
    ) u_kart (
        .cs_n(sd_cs_n), .sck(sd_sck), .mosi(sd_mosi), .miso(sd_miso)
    );

    always #5 clk = ~clk;

    integer cevrim = 0;
    always @(posedge clk) if (!rst) cevrim <= cevrim + 1;

    reg [30:0] son_deger;

    task oku(input [30:0] a);
        begin
            @(negedge clk);
            adres = a; istek = 1'b1; yaz = 1'b0;
            @(posedge clk);
            while (!hazir) @(posedge clk);
            son_deger = oku_veri;
            @(negedge clk);
            istek = 1'b0;
            @(posedge clk);
        end
    endtask

    task mmio_yaz_et(input [30:0] a, input [30:0] d);
        begin
            @(negedge clk);
            adres = a; yaz_veri = d; istek = 1'b1; yaz = 1'b1;
            @(posedge clk);
            while (!hazir) @(posedge clk);
            @(negedge clk);
            istek = 1'b0; yaz = 1'b0;
            @(posedge clk);
        end
    endtask

    task denetle(input [30:0] bulunan, input [30:0] beklenen, input [255:0] ad);
        begin
            if (bulunan !== beklenen) begin
                $display("  HATA: %0s -- beklenen %0h, bulunan %0h",
                         ad, beklenen, bulunan);
                hatalar = hatalar + 1;
            end
        end
    endtask

    // Desendeki i. bayt.
    function [7:0] desen(input integer i);
        desen = (i + 1) & 8'hFF;
    endfunction

    // `sektor`un `j`. sozcugu: dort bayt kucuk uclu, ust bit kirpik.
    function [30:0] beklenen_sozcuk(input integer sektor, input integer j);
        reg [31:0] ham;
        begin
            ham = {desen(sektor*256 + j*4 + 3), desen(sektor*256 + j*4 + 2),
                   desen(sektor*256 + j*4 + 1), desen(sektor*256 + j*4 + 0)};
            beklenen_sozcuk = ham[30:0];
        end
    endfunction

    integer j;
    integer mesgul_gorulen;
    integer uyusmayan;

    initial begin
        #200_000_000;
        $display("disk_tb: ZAMAN ASIMI -- cevrim %0d, durum %0h, kapasite %0h",
                 cevrim, reg_durum, reg_kapasite);
        $finish;
    end

    initial begin
        repeat (3) @(negedge clk);
        rst = 0;

        // --- 1. Kart hazir olana kadar kapasite 0 okunmali -------------------
        oku(31'h0000_FE14);
        denetle(son_deger, 31'd0, "ilklendirme bitmeden kapasite 0");

        wait (sd_kart_hazir || cevrim > 300000);
        denetle({30'd0, sd_kart_hazir}, 31'd1, "kart ilklendirilmeli");
        oku(31'h0000_FE14);
        denetle(son_deger, 31'd4, "kart hazirken kapasite bildirilir");
        oku(31'h0000_FE13);
        denetle(son_deger, 31'd0, "baslangicta disk bosta");

        // --- 2. Sektor 1 (blok 0'in ikinci yarisi) -> 0x2000 -----------------
        mmio_yaz_et(31'h0000_FE10, 31'd1);
        mmio_yaz_et(31'h0000_FE11, 31'h0000_2000);
        mmio_yaz_et(31'h0000_FE12, 31'd1);

        // Oykunucudeki atomik aktarimin aksine MESGUL gercekten gozlenir.
        mesgul_gorulen = 0;
        oku(31'h0000_FE13);
        if (son_deger == 31'd1) mesgul_gorulen = 1;
        denetle(mesgul_gorulen[30:0], 31'd1, "komut sonrasi MESGUL okunmali");

        // Yoklama dongusu: yazilimin yapmasi gereken tam olarak budur.
        while (reg_durum == 31'd1 && cevrim < 400000) oku(31'h0000_FE13);
        denetle(reg_durum, 31'd0, "aktarim BOSTA ile bitmeli");
        denetle({29'd0, sd_blok[1:0]}, 31'd0, "LBA 1 -> SD blok 0");

        uyusmayan = 0;
        for (j = 0; j < 64; j = j + 1) begin
            oku(31'h0000_2000 + j);
            if (son_deger !== beklenen_sozcuk(1, j)) begin
                if (uyusmayan == 0)
                    $display("  ilk uyusmazlik: sozcuk %0d, beklenen %08h, bulunan %08h",
                             j, beklenen_sozcuk(1, j), son_deger);
                uyusmayan = uyusmayan + 1;
            end
        end
        denetle(uyusmayan[30:0], 31'd0, "sektor 1 icerigi");

        // Sozcuk 31'in ham degerinde bit 31 kuruludur; kirpilmis gelmeli.
        oku(31'h0000_2000 + 31);
        denetle(son_deger[30:24], 7'h00, "ust bit kirpilmali");

        // --- 3. Ayni blogun ilk yarisi: sektor 0 -----------------------------
        mmio_yaz_et(31'h0000_FE10, 31'd0);
        mmio_yaz_et(31'h0000_FE11, 31'h0000_3000);
        mmio_yaz_et(31'h0000_FE12, 31'd1);
        while (reg_durum == 31'd1 && cevrim < 800000) oku(31'h0000_FE13);
        denetle(reg_durum, 31'd0, "ikinci aktarim bitmeli");

        uyusmayan = 0;
        for (j = 0; j < 64; j = j + 1) begin
            oku(31'h0000_3000 + j);
            if (son_deger !== beklenen_sozcuk(0, j)) uyusmayan = uyusmayan + 1;
        end
        denetle(uyusmayan[30:0], 31'd0, "sektor 0 icerigi (blogun ilk yarisi)");

        // Sektor 1 hala yerinde: ikinci okuma birinciyi ezmemeli.
        oku(31'h0000_2000);
        denetle(son_deger, beklenen_sozcuk(1, 0), "onceki sektor bozulmamali");

        // --- 4. Sektor 3 (blok 1'in ikinci yarisi) ---------------------------
        mmio_yaz_et(31'h0000_FE10, 31'd3);
        mmio_yaz_et(31'h0000_FE11, 31'h0000_4000);
        mmio_yaz_et(31'h0000_FE12, 31'd1);
        while (reg_durum == 31'd1 && cevrim < 1200000) oku(31'h0000_FE13);
        denetle({29'd0, sd_blok[1:0]}, 31'd1, "LBA 3 -> SD blok 1");
        oku(31'h0000_4000);
        denetle(son_deger, beklenen_sozcuk(3, 0), "sektor 3 ilk sozcugu");

        // --- 5. Hata yollari -------------------------------------------------
        mmio_yaz_et(31'h0000_FE10, 31'd4);          // kapasite disi
        mmio_yaz_et(31'h0000_FE12, 31'd1);
        oku(31'h0000_FE13);
        denetle(son_deger, 31'd2, "kapasite disi sektor DISK_HATA");

        mmio_yaz_et(31'h0000_FE10, 31'd0);
        mmio_yaz_et(31'h0000_FE12, 31'd2);          // yazma uygulanmadi
        oku(31'h0000_FE13);
        denetle(son_deger, 31'd2, "yazma komutu DISK_HATA");

        // Maske ROM hedefi: DMA korumaya takilmali.
        mmio_yaz_et(31'h0000_FE15, 31'd1);          // W^X kapisi acik olsa bile
        mmio_yaz_et(31'h0000_FE10, 31'd0);
        mmio_yaz_et(31'h0000_FE11, 31'h4000_FF80);
        mmio_yaz_et(31'h0000_FE12, 31'd1);
        while (reg_durum == 31'd1 && cevrim < 1600000) oku(31'h0000_FE13);
        denetle(reg_durum, 31'd2, "maske ROM'a DMA DISK_HATA");
        oku(31'h4000_FF80);
        denetle(son_deger, 31'd0, "ROM icerigi degismemeli");
        mmio_yaz_et(31'h0000_FE15, 31'd0);

        // Hatadan sonra yeni bir komut yine kabul edilmeli.
        mmio_yaz_et(31'h0000_FE10, 31'd2);
        mmio_yaz_et(31'h0000_FE11, 31'h0000_5000);
        mmio_yaz_et(31'h0000_FE12, 31'd1);
        while (reg_durum == 31'd1 && cevrim < 2000000) oku(31'h0000_FE13);
        denetle(reg_durum, 31'd0, "hatadan sonra kurtarilmali");
        oku(31'h0000_5000);
        denetle(son_deger, beklenen_sozcuk(2, 0), "sektor 2 ilk sozcugu");

        $display("disk_tb: cevrim %0d", cevrim);
        if (hatalar == 0)
            $display("disk_tb: TAMAM -- disk denetleyicisi ve DMA (bekleme %0d)", `BEKLEME);
        else
            $display("disk_tb: HATA (%0d denetim basarisiz)", hatalar);
        $finish;
    end

endmodule

`default_nettype wire
