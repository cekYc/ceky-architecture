// bolucu.v -- 31-bit isaretli bolme ve kalan (cok cevrimli).
//
// Plan carpmayi zamanlama riski sayiyordu; asil risk bolmedir: 31-bit isaretli
// bolme tek cevrimde kapanmaz. Burada isaretsiz kurtarmali (restoring) bolme
// 31 cevrimde yapilir, isaretler basta ayrilip sonda geri konur.
//
// Rust semantigi (i64 uzerinde `/` ve `%`) sifira dogru kesme kullanir:
//   -7 / 2 = -3,  -7 % 2 = -1
// Kalanin isareti BOLUNENIN isaretidir. Sonuc 31 bite indirgenir; -2^30 / -1
// tasar ve sarmalayarak cozulur (oykunucuyle ayni).

`default_nettype none

module bolucu (
    input  wire        clk,
    input  wire        rst,
    input  wire        basla,
    input  wire        kalan_mi,     // 0 = BOL, 1 = KAL
    input  wire [30:0] bolunen,
    input  wire [30:0] bolen,
    output reg  [30:0] sonuc,
    output reg         bitti,
    output reg         mesgul,
    output reg         tuzak_sifir   // bolen sifir
);

    reg [30:0] q;        // bolum
    reg [31:0] kalan;    // kismi kalan
    reg [30:0] m;        // isaretsiz bolen
    reg [5:0]  sayac;
    reg        neg_bolum, neg_kalan, kalan_secili;

    // Mutlak deger (31-bit isaretli).
    wire [30:0] abs_bolunen = bolunen[30] ? (~bolunen + 31'd1) : bolunen;
    wire [30:0] abs_bolen   = bolen[30]   ? (~bolen   + 31'd1) : bolen;

    wire [31:0] kaydirilmis = {kalan[30:0], q[30]};
    wire [31:0] fark        = kaydirilmis - {1'b0, m};

    always @(posedge clk) begin
        if (rst) begin
            mesgul <= 1'b0; bitti <= 1'b0; tuzak_sifir <= 1'b0;
            sonuc  <= 31'd0; sayac <= 6'd0;
        end else begin
            bitti       <= 1'b0;
            tuzak_sifir <= 1'b0;

            if (!mesgul && basla) begin
                if (bolen == 31'd0) begin
                    tuzak_sifir <= 1'b1;
                    bitti       <= 1'b1;
                end else begin
                    q            <= abs_bolunen;
                    kalan        <= 32'd0;
                    m            <= abs_bolen;
                    // Bolum isareti: islenenlerin isaretleri farkliysa negatif.
                    neg_bolum    <= bolunen[30] ^ bolen[30];
                    // Kalanin isareti bolunenin isaretidir.
                    neg_kalan    <= bolunen[30];
                    kalan_secili <= kalan_mi;
                    sayac        <= 6'd31;
                    mesgul       <= 1'b1;
                end
            end else if (mesgul) begin
                if (sayac != 6'd0) begin
                    if (fark[31] == 1'b0) begin
                        kalan <= fark;
                        q     <= {q[29:0], 1'b1};
                    end else begin
                        kalan <= kaydirilmis;
                        q     <= {q[29:0], 1'b0};
                    end
                    sayac <= sayac - 6'd1;
                end else begin
                    mesgul <= 1'b0;
                    bitti  <= 1'b1;
                    if (kalan_secili)
                        sonuc <= neg_kalan ? ((~kalan[30:0] + 31'd1) & 31'h7FFF_FFFF)
                                           : kalan[30:0];
                    else
                        sonuc <= neg_bolum ? ((~q + 31'd1) & 31'h7FFF_FFFF) : q;
                end
            end
        end
    end

endmodule

`default_nettype wire
