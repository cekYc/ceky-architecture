// onyukleme_tb.v -- makine SD karttan aciliyor: maske ROM + SPI + DMA.
//
// Bu, zincirin tamamini birlestiren tek testtir. Ana bilgisayarin bellege
// hicbir mudahalesi yoktur: `kod_ram` ve `veri_ram` sifirla baslar, yalnizca
// `rom` dizisi doludur ve `GIRIS` maske ROM'un tabanini gosterir. Kod ve veri
// bolgelerini dolduran her sozcuk SD karttan gercek SPI cevrimleriyle gelir.
//
// Zincir: maske ROM -> 0xFE10..0xFE12 -> disk_denetleyici -> sd_spi -> CMD17
//         -> 512 bayt -> sozcuk cozme -> DMA -> bellek.v -> cekirdek
//
// Dogrulanan sey ciktinin kendisidir: program diskten dogru gelmediyse ya
// tuzak uretir ya da baska bir sey basar. Beklenen metin oykunucunun ayni
// imajla urettigi metindir (`tb/onyukleme_beklenen.txt`).
//
// Ayrica ROM'un yeni `DISK_DURUM` yoklamasi burada gercekten is yapar:
// oykunucude dongu ilk turda cikardi, burada bir sektor ~8500 cevrim surer.
//
//   iverilog -g2012 -DBEKLEME=0 -o x pencere.v alu.v bolucu.v cekirdek.v \
//       bellek.v uart_tx.v disk_denetleyici.v sd_spi.v ceky31.v \
//       tb/sd_kart_modeli.v tb/onyukleme_tb.v && vvp x

`timescale 1ns / 1ps
`default_nettype none

module onyukleme_tb;

    localparam SAAT_HZ = 27_000_000;
    localparam BAUD    = 115_200;
    localparam BOLEN   = SAAT_HZ / BAUD;

    reg clk = 0, rst_n = 0;
    wire tx;
    wire [1:0] led;
    wire sd_cs_n, sd_sck, sd_mosi, sd_miso;

    ceky31 #(
        .SAAT_HZ(SAAT_HZ), .BAUD(BAUD),
        .GIRIS(31'h4000_FF80),            // maske ROM tabani
        .VERI_BITI(17), .KOD_BITI_SAY(14), .BEKLEME(`BEKLEME),
        .DISK_SEKTOR_SAYISI(64)
    ) u (
        .clk(clk), .rst_n(rst_n), .uart_tx_pin(tx), .led(led),
        .klavye_bas(1'b0), .klavye_glif(7'd0),
        .fare_x_i(16'd0), .fare_y_i(16'd0), .fare_dugme_i(2'd0),
        .sd_cs_n(sd_cs_n), .sd_sck(sd_sck), .sd_mosi(sd_mosi), .sd_miso(sd_miso)
    );

    sd_kart_modeli #(
        .imaj_hex("tb/onyukleme_img.hex"), .bayt_sayisi(16384)
    ) u_kart (
        .cs_n(sd_cs_n), .sck(sd_sck), .mosi(sd_mosi), .miso(sd_miso)
    );

    always #5 clk = ~clk;

    // Maske ROM sentezde gomulur; simulasyonda buradan yuklenir.
    initial $readmemh("tb/rom.hex", u.u_bellek.rom);

    integer cevrim = 0;
    always @(posedge clk) if (rst_n) cevrim <= cevrim + 1;

    // --- Seri alici (ceky31_tb ile ayni cozucu) ------------------------------
    integer alinan = 0;
    reg [7:0] tampon [0:255];
    integer b;
    reg [7:0] bayt;

    initial begin
        @(posedge rst_n);
        forever begin
            @(negedge tx);
            repeat (BOLEN + BOLEN/2) @(posedge clk);
            for (b = 0; b < 8; b = b + 1) begin
                bayt[b] = tx;
                repeat (BOLEN) @(posedge clk);
            end
            tampon[alinan] = bayt;
            alinan = alinan + 1;
        end
    end

    integer hatalar = 0;
    integer i;

    task denetle(input dogru, input [255:0] ad);
        begin
            if (!dogru) begin
                $display("  HATA: %0s", ad);
                hatalar = hatalar + 1;
            end
        end
    endtask

    // Beklenen metin: "SD:4950\nx:42\n"
    localparam BEKLENEN_UZUNLUK = 13;
    reg [7:0] beklenen [0:BEKLENEN_UZUNLUK-1];
    initial begin
        beklenen[0]  = "S"; beklenen[1]  = "D"; beklenen[2]  = ":";
        beklenen[3]  = "4"; beklenen[4]  = "9"; beklenen[5]  = "5";
        beklenen[6]  = "0"; beklenen[7]  = 8'h0A;
        beklenen[8]  = "x"; beklenen[9]  = ":"; beklenen[10] = "4";
        beklenen[11] = "2"; beklenen[12] = 8'h0A;
    end

    initial begin
        #4_000_000_000;
        $display("onyukleme_tb: ZAMAN ASIMI -- cevrim %0d, alinan %0d, kart_hazir %0d, sk %08h",
                 cevrim, alinan, u.sd_kart_hazir, u.sk);
        $finish;
    end

    initial begin
        repeat (5) @(negedge clk);
        rst_n = 1;

        // Program durana kadar bekle; sonra son bayt hattan tamamen ciksin.
        wait (led[0] == 1'b0 || cevrim > 3_000_000);
        repeat (BOLEN * 12) @(posedge clk);

        denetle(led[0] == 1'b0, "makine durmali");
        denetle(led[1] == 1'b0, "tuzak uretilmemeli");
        denetle(u.sd_kart_hazir === 1'b1, "kart ilklendirilmeli");
        denetle(u.reg_durum !== 31'd2, "disk hata bildirmemeli");
        // ROM devretti mi: SK artik ROM araliginda olmamali.
        denetle(u.sk < 31'h4000_FF80, "ROM denetimi devretmeli");

        denetle(alinan == BEKLENEN_UZUNLUK, "13 bayt basilmali");
        for (i = 0; i < BEKLENEN_UZUNLUK && i < alinan; i = i + 1)
            if (tampon[i] !== beklenen[i]) begin
                $display("  HATA: bayt %0d -- beklenen %02h, bulunan %02h",
                         i, beklenen[i], tampon[i]);
                hatalar = hatalar + 1;
            end

        $write("onyukleme_tb: cevrim %0d, komut %0d, uart %0d -- \"",
               cevrim, u.dongu, alinan);
        for (i = 0; i < alinan; i = i + 1)
            if (tampon[i] == 8'd10) $write("\\n"); else $write("%c", tampon[i]);
        $display("\"");

        if (hatalar == 0)
            $display("onyukleme_tb: TAMAM -- SD karttan onyukleme (bekleme %0d)", `BEKLEME);
        else
            $display("onyukleme_tb: HATA (%0d denetim basarisiz)", hatalar);
        $finish;
    end

endmodule

`default_nettype wire
