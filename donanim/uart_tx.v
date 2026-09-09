// uart_tx.v -- 8N1 seri verici.
//
// KONSOL_YAZ (0xFE00) yazmasi bir bayti buraya birakir. Kuyruk yoktur:
// mesgulken gelen yazma dusurulur -- bunun yerine yazilim KONSOL_DURUM
// (0xFE02) bit 0'i yoklamalidir. Oykunucu her zaman "hazir" dondugu icin
// stdlib yoklamiyor; bu yuzden `hazir` cikisi bellek modulune baglanip
// gercek durumu bildirir ve cekirdek duraklatilir (bkz. ceky31.v).

`default_nettype none

module uart_tx #(
    parameter BOLEN = 234        // 27 MHz / 115200 ~= 234
) (
    input  wire       clk,
    input  wire       rst,
    input  wire       yaz,
    input  wire [7:0] veri,
    output reg        tx,
    output wire       hazir
);

    reg [9:0]  cerceve;      // {stop, veri[7:0], start}
    reg [3:0]  kalan;
    reg [15:0] sayac;

    assign hazir = (kalan == 4'd0);

    always @(posedge clk) begin
        if (rst) begin
            tx      <= 1'b1;
            kalan   <= 4'd0;
            sayac   <= 16'd0;
            cerceve <= 10'h3FF;
        end else if (kalan == 4'd0) begin
            tx <= 1'b1;
            if (yaz) begin
                cerceve <= {1'b1, veri, 1'b0};
                kalan   <= 4'd10;
                sayac   <= BOLEN - 1;
                tx      <= 1'b0;          // start biti
            end
        end else if (sayac == 16'd0) begin
            sayac   <= BOLEN - 1;
            cerceve <= {1'b1, cerceve[9:1]};
            tx      <= cerceve[1];
            kalan   <= kalan - 4'd1;
        end else begin
            sayac <= sayac - 16'd1;
        end
    end

endmodule

`default_nettype wire
