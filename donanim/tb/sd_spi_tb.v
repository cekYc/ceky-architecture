// sd_spi_tb.v -- SPI efendisinin birim testi (denetleyici ve cekirdek yok).
//
// `sd_kart_modeli.v` karsisina konur ve uc sey sinanir:
//
//   1. Ilklendirme zinciri gercekten kosuyor mu (kart_hazir kalkiyor mu)
//   2. CMD17 ile okunan 512 bayt, imajdaki baytlarin ta kendisi mi
//   3. `duraklat` yuksekken hicbir bayt kaybolmuyor mu -- geri baski,
//      DMA yavas kaldiginda veriyi dusurmemeli
//
// Imaj `tb/sd_desen.hex`: bayt i = (i + 1) & 0xFF. Sabit bir desen oldugu icin
// beklenen deger testbench icinde hesaplanabilir; ayri bir altin dosya
// gerekmez.
//
//   iverilog -g2012 -o x sd_spi.v tb/sd_kart_modeli.v tb/sd_spi_tb.v && vvp x

`timescale 1ns / 1ps
`default_nettype none

module sd_spi_tb;

    reg clk = 0, rst = 1;

    reg         oku_istek = 0;
    reg  [31:0] blok_adresi = 0;
    reg         duraklat = 0;

    wire        mesgul, kart_hazir, hata;
    wire        bayt_gecerli;
    wire [7:0]  bayt;
    wire        sd_cs_n, sd_sck, sd_mosi, sd_miso;

    sd_spi #(.BOLEN_YAVAS(34), .BOLEN_HIZLI(1)) u_spi (
        .clk(clk), .rst(rst),
        .oku_istek(oku_istek), .blok_adresi(blok_adresi), .duraklat(duraklat),
        .mesgul(mesgul), .kart_hazir(kart_hazir), .hata(hata),
        .bayt_gecerli(bayt_gecerli), .bayt(bayt),
        .sd_cs_n(sd_cs_n), .sd_sck(sd_sck), .sd_mosi(sd_mosi), .sd_miso(sd_miso)
    );

    sd_kart_modeli #(
        .imaj_hex("tb/sd_desen.hex"), .bayt_sayisi(1024)
    ) u_kart (
        .cs_n(sd_cs_n), .sck(sd_sck), .mosi(sd_mosi), .miso(sd_miso)
    );

    always #5 clk = ~clk;

    integer cevrim = 0;
    integer hatalar = 0;
    integer alinan = 0;
    reg [7:0] tampon [0:511];

    always @(posedge clk) if (!rst) begin
        cevrim <= cevrim + 1;
        if (bayt_gecerli) begin
            tampon[alinan] = bayt;
            alinan = alinan + 1;
        end
    end

    task denetle(input dogru, input [255:0] ad);
        begin
            if (!dogru) begin
                $display("  HATA: %0s", ad);
                hatalar = hatalar + 1;
            end
        end
    endtask

    integer i;
    integer beklenen;

    // Guvenlik agi: simulasyon takilirsa nerede takildigini soyleyip biter.
    initial begin
        #20_000_000;
        $display("sd_spi_tb: ZAMAN ASIMI -- cevrim %0d, kart_hazir %0d, hata %0d, alinan %0d, durum %0d, adim %0d",
                 cevrim, kart_hazir, hata, alinan, u_spi.durum, u_spi.adim);
        $finish;
    end

    initial begin
        repeat (3) @(negedge clk);
        rst = 0;

        // --- 1. Ilklendirme --------------------------------------------------
        wait (kart_hazir || hata || cevrim > 300000);
        denetle(kart_hazir, "kart ilklendirilmeli");
        denetle(!hata,      "ilklendirmede hata olmamali");

        // --- 2. Blok 1'i oku -------------------------------------------------
        // Blok 1 = bayt 512..1023; desen sayesinde her bayt onceden bilinir.
        wait (!mesgul);
        @(negedge clk);
        blok_adresi = 32'd1;
        oku_istek   = 1'b1;
        @(negedge clk);
        oku_istek   = 1'b0;

        // Aktarimin ortasinda geri baski uygula: 64. bayttan sonra hat
        // dondurulur. Kayip olursa asagidaki sayim ve icerik denetimi tutmaz.
        wait (alinan >= 64 || cevrim > 400000);
        @(negedge clk);
        duraklat = 1'b1;
        repeat (500) @(posedge clk);
        @(negedge clk);
        duraklat = 1'b0;

        wait (alinan >= 512 || cevrim > 600000);
        denetle(alinan == 512, "512 bayt gelmeli");
        denetle(!hata,         "okumada hata olmamali");

        beklenen = 0;
        for (i = 0; i < 512; i = i + 1)
            if (tampon[i] !== ((512 + i + 1) & 8'hFF)) beklenen = beklenen + 1;
        denetle(beklenen == 0, "blok icerigi imajla ayni olmali");
        if (beklenen != 0)
            $display("  ilk bayt %0d, beklenen %0d, uyusmayan %0d",
                     tampon[0], 8'h01, beklenen);

        // --- 3. Islem bitince modul yeniden hazir olmali ---------------------
        wait (!mesgul || cevrim > 700000);
        denetle(!mesgul,    "okuma bitince mesgul dusmeli");
        denetle(sd_cs_n,    "islem sonunda CS yukselmeli");

        $display("sd_spi_tb: cevrim %0d, alinan %0d bayt", cevrim, alinan);
        if (hatalar == 0) $display("sd_spi_tb: TAMAM -- SPI ilklendirme ve blok okuma");
        else              $display("sd_spi_tb: HATA (%0d denetim basarisiz)", hatalar);
        $finish;
    end

endmodule

`default_nettype wire
