// pencere.v -- CEKY-31 doner yigin penceresi (8 yuva) + dokulme/dolma motoru.
//
// Yazilimda gorunen Y0..Y7, 8 fiziksel yuvanin uzerinde dairesel bir
// pencerelemedir:  Yk = yuva[(taban + k) % 8].
//
// DIKKAT -- dokulme bir tuzak degil, olagan hizmettir:
//   * Dolu pencereye PUSH yapilirsa en eski eleman (Y7) RAM'e tasinir
//     (0xF000 + n) ve program kesintisiz surer.
//   * POP sonrasi RAM'de dokulmus eleman varsa biri geri cekilir.
// Tuzak yalnizca RAM'deki dokulme alani dolarsa uretilir (0x0E00 sozcuk).
//
// Ikisi de birer bellek islemi oldugu icin modulun bir bellek portu ve
// `mesgul` hatti vardir; cekirdek bu sirada duraklar.
//
// Taban gostergesi CAGIR/DON ile DEGIL, PUSH/POP ile bir adim kayar: bu
// mimaride donus adresi ayri bir yigina gider, pencereye dokunulmaz.
//
// TAM TAHLIYE VE DOKULME TABANI (on alimli cizelgeleme)
//
// IRQ0'a dallanirken donanim pencereyi bosaltir ki cizelgeleyici derinlik
// 0'da uyansin. Oykunucu bunu kesilen gorevin dokulmus sozcuklerini bir
// cerceveye **kopyalayarak** yapar; RTL kopyalamaz, tasinir:
//
//   tahliye:  dokulme_taban <= dokulme_taban + dokulme_sayisi
//             dokulme_sayisi <= 0,  derinlik <= 0,  tos <= 0
//
// Kesme yordaminin dokulmeleri boylece kesilen gorevin sozcuklerinin
// **ustune** yazilir yerine **ardina** yazilir; hicbir sey kopyalanmaz ve
// `KDON` yalnizca iki sayaci geri koyar. Gorunur fark tek noktadadir: kesme
// yordami calisirken dokulme alaninin kapasitesi, kesilen gorevin isgal
// ettigi kadar azdir. Fiziksel gercege oykunucudan daha yakin.

`default_nettype none

module pencere #(
    parameter [30:0] DOKULME_TABANI    = 31'h0000_F000,
    parameter [14:0] DOKULME_KAPASITESI = 15'h0E00
) (
    input  wire        clk,
    input  wire        rst,

    // --- Asenkron okuma portlari (LUTRAM) --------------------------------
    input  wire [2:0]  oku_a,
    input  wire [2:0]  oku_b,
    output wire [30:0] veri_a,
    output wire [30:0] veri_b,
    output wire        gecerli_a,      // oku_a < derinlik
    output wire        gecerli_b,

    // --- Komut arayuzu ----------------------------------------------------
    input  wire        istek,          // bir cevrim yuksek
    input  wire [1:0]  islem,
    input  wire [2:0]  islem_y,        // ISLEM_YAZ icin Yk
    input  wire [30:0] islem_veri,
    output reg         bitti,          // istek tamamlandi (bir cevrim)
    output wire        mesgul,

    // --- Baglam arayuzu (kesme birimi) ------------------------------------
    // Ikisi de bir cevrimlik darbedir ve yalnizca modul bostayken verilir;
    // cekirdek bunu kesme gonderimi / KDON durumlarinda garanti eder.
    input  wire        tahliye_en,     // pencereyi bosalt, dokulme tabanini kaydir
    input  wire        yukle_en,       // pencereyi cerceveden kur
    input  wire [2:0]  yukle_tos,
    input  wire [3:0]  yukle_drn,
    input  wire [247:0] yukle_yuva,    // 8 x 31 bit, ham yuva dizisi
    input  wire [14:0] yukle_dok_taban,
    input  wire [14:0] yukle_dok_n,
    output wire [247:0] yuva_duz,      // ham yuva dizisi (BAGLAM_KAYDET icin)
    output reg  [14:0] dokulme_tabani,

    // --- Dokulme/dolma bellek portu ---------------------------------------
    output reg         m_istek,
    output reg         m_yaz,
    output reg  [30:0] m_adres,
    output reg  [30:0] m_yaz_veri,
    input  wire [30:0] m_oku_veri,
    input  wire        m_hazir,

    // --- Durum -------------------------------------------------------------
    output wire [3:0]  derinlik,
    output wire [2:0]  taban,
    output reg  [30:0] sayac_dokulme,
    output reg  [30:0] sayac_dolma,
    output reg  [14:0] dokulme_sayisi,
    output reg         tuzak_bosalma,  // POP bos pencerede
    output reg         tuzak_tasma     // dokulme alani doldu
);

    localparam [1:0] ISLEM_PUSH = 2'd0;
    localparam [1:0] ISLEM_POP  = 2'd1;
    localparam [1:0] ISLEM_YAZ  = 2'd2;

    localparam [1:0] D_BOSTA  = 2'd0;
    localparam [1:0] D_DOK    = 2'd1;
    localparam [1:0] D_DOLDUR = 2'd2;

    reg [30:0] yuva [0:7];
    reg [2:0]  tos;          // taban gostergesi
    reg [3:0]  drn;          // 0..8
    reg [1:0]  durum;
    reg [30:0] bekleyen_veri;  // DOK sirasinda tamamlanacak PUSH'un verisi

    integer i;

    // Ham yuva dizisi tek bir vektore serilir: Verilog-2001'de dizi portu yok.
    genvar g;
    generate
        for (g = 0; g < 8; g = g + 1) begin : yuva_seri
            assign yuva_duz[31*g +: 31] = yuva[g];
        end
    endgenerate

    // --- Mantiksal -> fiziksel adres cevirisi (kombinasyonel) -------------
    // mod 8 uc bitte bedavadir: toplayicinin tasmasi zaten atilir.
    wire [2:0] slot_a = tos + oku_a;
    wire [2:0] slot_b = tos + oku_b;

    assign veri_a    = yuva[slot_a];
    assign veri_b    = yuva[slot_b];
    assign gecerli_a = ({1'b0, oku_a} < drn);
    assign gecerli_b = ({1'b0, oku_b} < drn);

    assign derinlik = drn;
    assign taban    = tos;
    assign mesgul   = (durum != D_BOSTA);

    // Dokulme alanindaki mutlak konum: taban + o baglama ait sayac.
    wire [14:0] dok_ofset = dokulme_tabani + dokulme_sayisi;

    // En eski eleman: derinlik 8 iken slot(7).
    wire [2:0] en_eski_slot = tos + 3'd7;
    // Dolma hedefi: derinlik dusurulduikten sonra slot(derinlik).
    wire [2:0] dolma_slot   = tos + drn[2:0];

    always @(posedge clk) begin
        if (rst) begin
            tos            <= 3'd0;
            drn            <= 4'd0;
            durum          <= D_BOSTA;
            bitti          <= 1'b0;
            m_istek        <= 1'b0;
            m_yaz          <= 1'b0;
            m_adres        <= 31'd0;
            m_yaz_veri     <= 31'd0;
            bekleyen_veri  <= 31'd0;
            sayac_dokulme  <= 31'd0;
            sayac_dolma    <= 31'd0;
            dokulme_sayisi <= 15'd0;
            dokulme_tabani <= 15'd0;
            tuzak_bosalma  <= 1'b0;
            tuzak_tasma    <= 1'b0;
            for (i = 0; i < 8; i = i + 1) yuva[i] <= 31'd0;
        end else if (tahliye_en) begin
            // Kesme gonderimi: pencere bosalir, dokulmus sozcukler yerinde
            // kalir ve taban onlarin ustune kayar.
            tos            <= 3'd0;
            drn            <= 4'd0;
            dokulme_tabani <= dokulme_tabani + dokulme_sayisi;
            dokulme_sayisi <= 15'd0;
            bitti          <= 1'b0;
            for (i = 0; i < 8; i = i + 1) yuva[i] <= 31'd0;
        end else if (yukle_en) begin
            // KDON: cerceve makineye geri konur.
            tos            <= yukle_tos;
            drn            <= yukle_drn;
            dokulme_tabani <= yukle_dok_taban;
            dokulme_sayisi <= yukle_dok_n;
            bitti          <= 1'b0;
            for (i = 0; i < 8; i = i + 1) yuva[i] <= yukle_yuva[31*i +: 31];
        end else begin
            bitti         <= 1'b0;
            tuzak_bosalma <= 1'b0;
            tuzak_tasma   <= 1'b0;

            case (durum)
            // ---------------------------------------------------------------
            D_BOSTA: if (istek) begin
                case (islem)
                ISLEM_YAZ: begin
                    yuva[tos + islem_y] <= islem_veri;
                    bitti <= 1'b1;
                end

                ISLEM_PUSH: begin
                    if (drn == 4'd8) begin
                        // Pencere dolu: en eskiyi RAM'e tasi, sonra it.
                        if (dok_ofset >= DOKULME_KAPASITESI) begin
                            tuzak_tasma <= 1'b1;
                            bitti       <= 1'b1;
                        end else begin
                            m_istek       <= 1'b1;
                            m_yaz         <= 1'b1;
                            m_adres       <= DOKULME_TABANI + {16'd0, dok_ofset};
                            m_yaz_veri    <= yuva[en_eski_slot];
                            bekleyen_veri <= islem_veri;
                            durum         <= D_DOK;
                        end
                    end else begin
                        tos          <= tos - 3'd1;
                        yuva[tos - 3'd1] <= islem_veri;
                        drn          <= drn + 4'd1;
                        bitti        <= 1'b1;
                    end
                end

                ISLEM_POP: begin
                    if (drn == 4'd0) begin
                        tuzak_bosalma <= 1'b1;
                        bitti         <= 1'b1;
                    end else begin
                        yuva[tos] <= 31'd0;   // dokum okunurlugu icin
                        tos       <= tos + 3'd1;
                        drn       <= drn - 4'd1;
                        if (dokulme_sayisi != 15'd0) begin
                            m_istek <= 1'b1;
                            m_yaz   <= 1'b0;
                            m_adres <= DOKULME_TABANI + {16'd0, dok_ofset} - 31'd1;
                            durum   <= D_DOLDUR;
                        end else begin
                            bitti <= 1'b1;
                        end
                    end
                end

                default: bitti <= 1'b1;
                endcase
            end

            // ---------------------------------------------------------------
            D_DOK: if (m_hazir) begin
                m_istek        <= 1'b0;
                dokulme_sayisi <= dokulme_sayisi + 15'd1;
                sayac_dokulme  <= sayac_dokulme + 31'd1;
                // derinlik-- ve hemen ardindan push: net etki tos-1, drn ayni.
                tos            <= tos - 3'd1;
                yuva[tos - 3'd1] <= bekleyen_veri;
                durum          <= D_BOSTA;
                bitti          <= 1'b1;
            end

            // ---------------------------------------------------------------
            D_DOLDUR: if (m_hazir) begin
                m_istek        <= 1'b0;
                dokulme_sayisi <= dokulme_sayisi - 15'd1;
                sayac_dolma    <= sayac_dolma + 31'd1;
                yuva[dolma_slot] <= m_oku_veri;
                drn            <= drn + 4'd1;
                durum          <= D_BOSTA;
                bitti          <= 1'b1;
            end

            default: durum <= D_BOSTA;
            endcase
        end
    end

endmodule

`default_nettype wire
