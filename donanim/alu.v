// alu.v -- CEKY-31 aritmetik mantik birimi (saf kombinasyonel).
//
// Bolme/kalan burada DEGILDIR: 31-bit isaretli bolme tek cevrimde kapanmaz ve
// ayri bir cok cevrimli birime (bolucu.v) verilir. Cekirdek `bolme` cikisini
// gorunce o birimi surer.
//
// Isaret genisletme bit 30'dan yapilir (sozcuk 31 bittir, 32 degil):
//   isaretli(k) = {k[30], k[30:0]}
// Kaydirma miktari DOYURULUR: 31 ve ustu tum miktarlar tam kaydirmadir,
// mod-32 sarmali yoktur (src/cpu.rs kaydirma_miktari).

`default_nettype none

module alu (
    input  wire [5:0]  opkod,
    input  wire [30:0] a,
    input  wire [30:0] b,
    output reg  [30:0] sonuc,
    output wire        bolme,      // BOL/KAL: cok cevrimli birime yonlendir
    output wire        gecersiz    // ALU araligi disinda bir opcode
);

    localparam [5:0] OP_TOP   = 6'h08;
    localparam [5:0] OP_CIK   = 6'h09;
    localparam [5:0] OP_CRP   = 6'h0A;
    localparam [5:0] OP_BOL   = 6'h0B;
    localparam [5:0] OP_KAL   = 6'h0C;
    localparam [5:0] OP_VE    = 6'h0D;
    localparam [5:0] OP_VEY   = 6'h0E;
    localparam [5:0] OP_OZV   = 6'h0F;
    localparam [5:0] OP_DEGIL = 6'h10;
    localparam [5:0] OP_SOL   = 6'h11;
    localparam [5:0] OP_SAG   = 6'h12;
    localparam [5:0] OP_ASAG  = 6'h13;
    localparam [5:0] OP_KARS  = 6'h14;

    // 31 -> 32 bit isaretli genisletme (bit 30 cogaltilir).
    wire signed [31:0] a_s = {a[30], a};
    wire signed [31:0] b_s = {b[30], b};

    // Doyurulmus kaydirma miktari.
    wire [4:0] miktar = (b > 31'd31) ? 5'd31 : b[4:0];

    wire signed [31:0] carpim = a_s * b_s;

    assign bolme    = (opkod == OP_BOL) || (opkod == OP_KAL);
    assign gecersiz = (opkod < OP_TOP) || (opkod > OP_KARS);

    always @* begin
        case (opkod)
            OP_TOP:   sonuc = (a_s + b_s) & 32'h7FFF_FFFF;
            OP_CIK:   sonuc = (a_s - b_s) & 32'h7FFF_FFFF;
            OP_CRP:   sonuc = carpim[30:0];
            OP_VE:    sonuc = a & b;
            OP_VEY:   sonuc = a | b;
            OP_OZV:   sonuc = a ^ b;
            OP_DEGIL: sonuc = ~a;                       // tek islenenli
            OP_SOL:   sonuc = (a << miktar);            // 31 bite kirpilir
            OP_SAG:   sonuc = (a >> miktar);            // mantiksal
            OP_ASAG:  sonuc = (a_s >>> miktar);         // aritmetik
            OP_KARS:  sonuc = (a_s <  b_s) ? 31'h7FFF_FFFF :   // -1
                              (a_s == b_s) ? 31'd0 : 31'd1;
            default:  sonuc = 31'd0;                    // BOL/KAL burada uretilmez
        endcase
    end

endmodule

`default_nettype wire
