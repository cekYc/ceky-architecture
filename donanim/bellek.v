// bellek.v -- birlesik bellek, adres kod cozucu ve MMIO penceresi.
//
// Adres haritasi (DONANIM_PLANI.md §5):
//   0x0000_0000..0x0003_FFFF  veri bolgesi (RAM)
//   0x0000_F000..0x0000_FDFF  dokulme alani (sirasi RAM)
//   0x0000_FE00..0x0000_FFFF  MMIO -- RAM'den ONCE suzulur
//   0x4000_0000..0x4000_FF7F  kod bolgesi (W^X kapisi)
//   0x4000_FF80..0x4000_FFFF  maske ROM (salt okunur, DMA da yazamaz)
//
// `BEKLEME` parametresi harici PSRAM gecikmesini benzetir: 0 iken tek
// cevrim, >0 iken duraklatma agi gercekten calisir.

`default_nettype none

module bellek #(
    parameter VERI_BITI = 16,        // 2^16 sozcuk veri (simulasyon icin yeter)
    parameter KOD_BITI_SAY = 16,     // 2^16 sozcuk kod
    parameter BEKLEME = 0
) (
    input  wire        clk,
    input  wire        rst,

    input  wire        istek,
    input  wire        yaz,
    input  wire        getir,        // komut getirme
    input  wire [30:0] adres,
    input  wire [30:0] yaz_veri,
    output reg  [30:0] oku_veri,
    output reg         hazir,
    output reg  [2:0]  hata,         // 0 yok, 1 OutOfRange, 2 WriteToCode, 3 MmioWindow

    // --- MMIO disari ---------------------------------------------------------
    output reg         uart_yaz,
    output reg  [7:0]  uart_veri,
    output reg         cikis_istek,
    output reg  [30:0] cikis_kodu,
    input  wire [30:0] sayac_komut,
    input  wire [30:0] sayac_dokulme,
    input  wire [30:0] sayac_dolma,
    output reg         sayac_komut_sifirla
);

    localparam MMIO_TABAN = 31'h0000_FE00;
    localparam MMIO_TAVAN = 31'h0000_FFFF;
    localparam KOD_BIT    = 31'h4000_0000;
    localparam ROM_TABAN  = 31'h4000_FF80;
    localparam ROM_BOYU   = 128;

    reg [30:0] veri_ram [0:(1<<VERI_BITI)-1];
    reg [30:0] kod_ram  [0:(1<<KOD_BITI_SAY)-1];
    reg [30:0] rom      [0:ROM_BOYU-1];

    reg kod_yazma_izni;

    wire        kod_mu   = adres[30];
    wire [30:0] ofset    = {1'b0, adres[29:0]};
    wire        mmio_mu  = !kod_mu && (adres >= MMIO_TABAN) && (adres <= MMIO_TAVAN);
    wire        rom_mu   = kod_mu && (adres >= ROM_TABAN) &&
                           (adres < ROM_TABAN + ROM_BOYU);
    wire        veri_sinir_disi = !kod_mu && (ofset >= (1<<VERI_BITI));
    wire        kod_sinir_disi  = kod_mu  && (ofset >= (1<<KOD_BITI_SAY));

    integer bekle;
    integer i;

    always @(posedge clk) begin
        if (rst) begin
            hazir <= 1'b0; hata <= 3'd0; bekle <= 0;
            uart_yaz <= 1'b0; cikis_istek <= 1'b0;
            sayac_komut_sifirla <= 1'b0;
            kod_yazma_izni <= 1'b0;
        end else begin
            hazir               <= 1'b0;
            uart_yaz            <= 1'b0;
            sayac_komut_sifirla <= 1'b0;
            hata                <= 3'd0;
            // cikis_istek darbe degil, mandal: bir kez kuruldu mu yuksek kalir.

            if (istek && !hazir) begin
                if (bekle < BEKLEME) begin
                    bekle <= bekle + 1;
                end else begin
                    bekle <= 0;
                    hazir <= 1'b1;

                    if (mmio_mu) begin
                        if (getir) begin
                            hata <= 3'd3;               // MMIO'dan komut getirilemez
                        end else if (yaz) begin
                            case (adres)
                                31'h0000_FE00: begin uart_yaz <= 1'b1; uart_veri <= yaz_veri[7:0]; end
                                31'h0000_FE04: begin cikis_istek <= 1'b1; cikis_kodu <= yaz_veri; end
                                31'h0000_FE09: sayac_komut_sifirla <= 1'b1;
                                31'h0000_FE15: kod_yazma_izni <= (yaz_veri != 31'd0);
                                default: ;                // tanimsiz yazmalar etkisiz
                            endcase
                        end else begin
                            case (adres)
                                31'h0000_FE02: oku_veri <= 31'd1;           // TX hazir
                                31'h0000_FE03: oku_veri <= sayac_komut;     // ZAMANLAYICI
                                31'h0000_FE09: oku_veri <= sayac_komut;
                                31'h0000_FE0A: oku_veri <= sayac_dokulme;
                                31'h0000_FE0B: oku_veri <= sayac_dolma;
                                31'h0000_FE15: oku_veri <= {30'd0, kod_yazma_izni};
                                default: oku_veri <= 31'd0;
                            endcase
                        end
                    end else if (rom_mu) begin
                        if (yaz) hata <= 3'd2;           // maske ROM hicbir kosulda yazilamaz
                        else     oku_veri <= rom[adres - ROM_TABAN];
                    end else if (veri_sinir_disi || kod_sinir_disi) begin
                        hata <= 3'd1;
                    end else if (kod_mu) begin
                        if (yaz && !kod_yazma_izni) hata <= 3'd2;
                        else if (yaz)               kod_ram[ofset[KOD_BITI_SAY-1:0]] <= yaz_veri;
                        else                        oku_veri <= kod_ram[ofset[KOD_BITI_SAY-1:0]];
                    end else begin
                        if (yaz) veri_ram[ofset[VERI_BITI-1:0]] <= yaz_veri;
                        else     oku_veri <= veri_ram[ofset[VERI_BITI-1:0]];
                    end
                end
            end
        end
    end

    // Program goruntusu sentez aninda gomulur; Gowin bunu BRAM ilk degeri
    // olarak isler. Simulasyonda testbench de ayni yolu kullanabilir.
    initial begin
        for (i = 0; i < (1<<VERI_BITI); i = i + 1) veri_ram[i] = 31'd0;
        for (i = 0; i < (1<<KOD_BITI_SAY); i = i + 1) kod_ram[i] = 31'd0;
        for (i = 0; i < ROM_BOYU; i = i + 1) rom[i] = 31'd0;
`ifdef KOD_DOSYA
        $readmemh(`KOD_DOSYA, kod_ram);
`endif
`ifdef VERI_DOSYA
        $readmemh(`VERI_DOSYA, veri_ram);
`endif
    end

endmodule

`default_nettype wire
