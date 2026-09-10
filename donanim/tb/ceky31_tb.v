// ceky31_tb.v -- ust modulun seri hattini cozup metni dogrular.
//
// Cekirdek testbench'i UART'i atlayip MMIO yazmasini dinliyordu; burada
// gercek 8N1 cerceve bit bit cozuluyor. Yani "Tang Nano'nun pininden cikan
// bayt dizisi" sinaniyor, ic sinyaller degil.

`timescale 1ns / 1ps
`default_nettype none

module ceky31_tb;

    localparam SAAT_HZ = 27_000_000;
    localparam BAUD    = 115_200;
    localparam BOLEN   = SAAT_HZ / BAUD;

    reg clk = 0, rst_n = 0;
    wire tx;
    wire [1:0] led;

    ceky31 #(
        .SAAT_HZ(SAAT_HZ), .BAUD(BAUD),
        .GIRIS(31'h4000_0000),
        .VERI_BITI(17), .KOD_BITI_SAY(15), .BEKLEME(0)
    ) u (.clk(clk), .rst_n(rst_n), .uart_tx_pin(tx), .led(led),
         .klavye_bas(1'b0), .klavye_glif(7'd0),
         .fare_x_i(16'd0), .fare_y_i(16'd0), .fare_dugme_i(2'd0),
         // Bu test gomulu goruntuyle acilir; SD yuvasi bos, MISO bosta 1.
         .sd_cs_n(), .sd_sck(), .sd_mosi(), .sd_miso(1'b1));

    always #5 clk = ~clk;    // 100 MHz simulasyon saati (bolen yine BOLEN)

    // --- Seri alici -----------------------------------------------------------
    integer alinan = 0;
    reg [7:0] tampon [0:1023];
    integer b;
    reg [7:0] bayt;

    initial begin
        @(posedge rst_n);
        forever begin
            @(negedge tx);                       // start biti
            repeat (BOLEN + BOLEN/2) @(posedge clk);
            for (b = 0; b < 8; b = b + 1) begin
                bayt[b] = tx;
                repeat (BOLEN) @(posedge clk);
            end
            tampon[alinan] = bayt;
            alinan = alinan + 1;
            $write("%c", bayt);
        end
    end

    integer i, hata = 0;
    reg [8*40-1:0] beklenen;

    initial begin
        repeat (5) @(negedge clk);
        rst_n = 1;

        // Program (tb/demo_kod.hex) durana kadar bekle.
        wait (led[0] == 1'b0);
        // Son bayt hattan tamamen ciksin.
        repeat (BOLEN * 12) @(posedge clk);

        $display("");
        $display("ceky31_tb: seri hattan %0d bayt alindi, tuzak=%0d", alinan, led[1]);

        // demo_stdlib.flow ciktisi: 29 bayt
        if (alinan != 29) begin
            $display("HATA: 29 bayt bekleniyordu");
            hata = hata + 1;
        end
        if (tampon[0] !== "C" || tampon[1] !== "E" || tampon[2] !== "K"
            || tampon[3] !== "Y" || tampon[4] !== 8'h0A) begin
            $display("HATA: ilk satir 'CEKY\\n' olmali");
            hata = hata + 1;
        end
        if (led[1] !== 1'b0) begin
            $display("HATA: tuzak kuruldu");
            hata = hata + 1;
        end

        if (hata == 0) $display("ceky31_tb: TAMAM -- pinden cikan metin dogru");
        else           $display("ceky31_tb: %0d HATA", hata);
        $finish;
    end

    initial begin
        #500000000;
        $display("ceky31_tb: ZAMAN ASIMI (%0d bayt)", alinan);
        $finish;
    end

endmodule

`default_nettype wire
