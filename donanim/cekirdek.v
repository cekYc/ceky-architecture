// cekirdek.v -- CEKY-31 cok cevrimli cekirdek (FSM).
//
// NEDEN BORU HATTI DEGIL DE FSM?
//
// Plan 3 asamali bir boru hatti oneriyordu. Bring-up icin cok cevrimli FSM
// secildi, cunku bu ISA'da komutlarin cogu zaten duraklatiyor: pencere
// dokulmesi/dolmasi bellek islemidir, AL/YAZ bellek islemidir, bolme 31
// cevrimdir, kesme vektoru dolayli okumadir. Nerdeyse her komutun duraklatti-
// gi bir boru hatti, cok cevrimli bir cekirdegin uzerine sadece tehlike
// mantigi ekler. Once altin modele bit-tam esitlik kilitlendi; boru hatti
// ayni testbench'in altinda guvenle eklenebilir (bkz. DONANIM_PLANI.md).
//
// KAPSAM: kesme birimi (SISTEM/KDON/IRQ, baglam serilestirme) bu surumde yok;
// bu opcode'lar tuzak uretir. `.flow` programlari kesme kullanmaz.

`default_nettype none

module cekirdek #(
    parameter [30:0] SIFIRLAMA_SK = 31'h4000_FF80   // maske ROM tabani
) (
    input  wire        clk,
    input  wire        rst,

    // --- Bellek veri yolu --------------------------------------------------
    output reg         b_istek,
    output reg         b_yaz,
    output reg         b_getir,       // 1 = komut getirme (ROM/kod bolgesi)
    output reg  [30:0] b_adres,
    output reg  [30:0] b_yaz_veri,
    input  wire [30:0] b_oku_veri,
    input  wire        b_hazir,
    input  wire [2:0]  b_hata,        // 0 = yok
    input  wire        dur_istegi,    // CIKIS yazmaci: makineyi durdur

    // --- Durum -------------------------------------------------------------
    output reg         calisiyor,
    output reg  [30:0] sk,
    output reg  [30:0] dongu,         // yurutulen komut sayisi
    output wire [30:0] sayac_dokulme,
    output wire [30:0] sayac_dolma,
    output wire [3:0]  derinlik,
    output reg  [3:0]  tuzak_kod,     // TUZAK_*
    output reg         tuzak
);

    // --- Opcode'lar ---------------------------------------------------------
    localparam [5:0] OP_BOS=6'h00, OP_DUR=6'h01, OP_AT=6'h02, OP_KOP=6'h03,
                     OP_DEG=6'h04, OP_SISKON=6'h07,
                     OP_TOP=6'h08, OP_KARS=6'h14, OP_DEGIL=6'h10,
                     OP_BOL=6'h0B, OP_KAL=6'h0C,
                     OP_AL=6'h20, OP_YAZ=6'h21,
                     OP_ATLA=6'h28, OP_SIFSA=6'h29, OP_DEGSA=6'h2A,
                     OP_POZSA=6'h2B, OP_NEGSA=6'h2C, OP_CAGIR=6'h2D, OP_DON=6'h2E,
                     OP_YUKLE=6'h30, OP_TOPLA_S=6'h31,
                     OP_SISTEM=6'h32, OP_KDON=6'h33;

    // --- Tuzak kodlari ------------------------------------------------------
    localparam [3:0] TUZAK_YOK=4'd0, TUZAK_OPKOD=4'd1, TUZAK_BELLEK=4'd2,
                     TUZAK_SIFIR_BOLME=4'd3, TUZAK_YIGIN_BOSALMA=4'd4,
                     TUZAK_YIGIN_TASMA=4'd5, TUZAK_DONUS_BOSALMA=4'd6,
                     TUZAK_DONUS_TASMA=4'd7, TUZAK_SK_VERIDE=4'd8;

    localparam KOD_BITI = 31'h4000_0000;

    // --- Durumlar -----------------------------------------------------------
    localparam [3:0] S_GETIR=4'd0, S_GETIR_BEK=4'd1, S_YURUT=4'd2,
                     S_PEN_BEK=4'd3, S_VERI_BEK=4'd4, S_BOL_BEK=4'd5,
                     S_YAZGERI=4'd6, S_PEN_BEK2=4'd7, S_DUR=4'd8;

    reg [3:0]  durum;
    reg [30:0] komut, komut_sk;

    // --- Komut alanlari (kombinasyonel cozme) ------------------------------
    wire [5:0]  opkod  = komut[30:25];
    wire [2:0]  alan_a = komut[24:22];
    wire [2:0]  alan_b = komut[21:19];
    wire        p_biti = komut[18];
    wire [2:0]  dst    = komut[17:15];
    wire [21:0] imm22  = komut[21:0];
    wire [17:0] ofs18  = komut[17:0];
    wire signed [31:0] sabit22 = {{10{imm22[21]}}, imm22};
    wire signed [31:0] sabit18 = {{14{ofs18[17]}}, ofs18};

    wire alu_araligi = (opkod >= OP_TOP) && (opkod <= OP_KARS);
    wire dallanma    = (opkod >= OP_ATLA) && (opkod <= OP_DON);

    // --- Pencere ------------------------------------------------------------
    reg  [2:0]  p_oku_a, p_oku_b;
    wire [30:0] p_veri_a, p_veri_b;
    wire        p_gecerli_a, p_gecerli_b;
    reg         p_istek;
    reg  [1:0]  p_islem;
    reg  [2:0]  p_islem_y;
    reg  [30:0] p_islem_veri;
    wire        p_bitti, p_mesgul;
    wire        p_m_istek, p_m_yaz;
    wire [30:0] p_m_adres, p_m_yaz_veri;
    wire        p_tuzak_bosalma, p_tuzak_tasma;

    localparam [1:0] PEN_PUSH=2'd0, PEN_POP=2'd1, PEN_YAZ=2'd2;

    pencere u_pencere (
        .clk(clk), .rst(rst),
        .oku_a(p_oku_a), .oku_b(p_oku_b),
        .veri_a(p_veri_a), .veri_b(p_veri_b),
        .gecerli_a(p_gecerli_a), .gecerli_b(p_gecerli_b),
        .istek(p_istek), .islem(p_islem), .islem_y(p_islem_y),
        .islem_veri(p_islem_veri),
        .bitti(p_bitti), .mesgul(p_mesgul),
        .m_istek(p_m_istek), .m_yaz(p_m_yaz), .m_adres(p_m_adres),
        .m_yaz_veri(p_m_yaz_veri), .m_oku_veri(b_oku_veri), .m_hazir(b_hazir),
        .derinlik(derinlik), .taban(),
        .sayac_dokulme(sayac_dokulme), .sayac_dolma(sayac_dolma),
        .dokulme_sayisi(),
        .tuzak_bosalma(p_tuzak_bosalma), .tuzak_tasma(p_tuzak_tasma)
    );

    // --- ALU ----------------------------------------------------------------
    wire [30:0] alu_sonuc;
    wire        alu_bolme, alu_gecersiz;
    alu u_alu (.opkod(opkod), .a(p_veri_a), .b(p_veri_b),
               .sonuc(alu_sonuc), .bolme(alu_bolme), .gecersiz(alu_gecersiz));

    reg         bol_basla;
    wire [30:0] bol_sonuc;
    wire        bol_bitti, bol_mesgul, bol_tuzak;
    bolucu u_bolucu (
        .clk(clk), .rst(rst), .basla(bol_basla), .kalan_mi(opkod == OP_KAL),
        .bolunen(p_veri_a), .bolen(p_veri_b),
        .sonuc(bol_sonuc), .bitti(bol_bitti), .mesgul(bol_mesgul),
        .tuzak_sifir(bol_tuzak)
    );

    // --- Donus yigini -------------------------------------------------------
    reg [30:0] donus [0:255];
    reg [8:0]  donus_sp;

    // --- Yazgeri ara kaydi --------------------------------------------------
    reg [30:0] yazgeri_veri;
    reg [2:0]  yazgeri_y;
    reg        yazgeri_push;
    reg [30:0] deg_veri2;      // DEG'in ikinci yazmasi
    reg [2:0]  deg_y2;
    reg        deg_ikinci;

    integer i;

    task tuzak_kur(input [3:0] kod);
        begin
            tuzak_kod <= kod;
            tuzak     <= 1'b1;
            calisiyor <= 1'b0;
            durum     <= S_DUR;
            b_istek   <= 1'b0;
            p_istek   <= 1'b0;
        end
    endtask

    // Cekirdegin kendi veri yolu istegi (pencere mesgul degilken gecerli).
    reg        cek_istek, cek_yaz, cek_getir;
    reg [30:0] cek_adres, cek_yaz_veri;

    // Dallanma kosulu: pencere yuvasi sinanir, bayrak yazmaci YOKTUR.
    wire signed [31:0] kosul = {p_veri_a[30], p_veri_a};
    reg dal_alinacak;
    always @* begin
        case (opkod)
            OP_SIFSA: dal_alinacak = (kosul == 0);
            OP_DEGSA: dal_alinacak = (kosul != 0);
            OP_POZSA: dal_alinacak = (kosul >  0);
            OP_NEGSA: dal_alinacak = (kosul <  0);
            default:  dal_alinacak = 1'b0;
        endcase
    end

    // Pencere veri yolunu kullaniyorsa cekirdek kendi istegini bastirir.
    always @* begin
        if (p_mesgul || p_m_istek) begin
            b_istek    = p_m_istek;
            b_yaz      = p_m_yaz;
            b_getir    = 1'b0;
            b_adres    = p_m_adres;
            b_yaz_veri = p_m_yaz_veri;
        end else begin
            b_istek    = cek_istek;
            b_yaz      = cek_yaz;
            b_getir    = cek_getir;
            b_adres    = cek_adres;
            b_yaz_veri = cek_yaz_veri;
        end
    end

    always @(posedge clk) begin
        if (rst) begin
            durum        <= S_GETIR;
            sk           <= SIFIRLAMA_SK;
            komut_sk     <= SIFIRLAMA_SK;
            komut        <= 31'd0;
            calisiyor    <= 1'b1;
            dongu        <= 31'd0;
            tuzak        <= 1'b0;
            tuzak_kod    <= TUZAK_YOK;
            cek_istek    <= 1'b0;
            cek_yaz      <= 1'b0;
            cek_getir    <= 1'b0;
            cek_adres    <= 31'd0;
            cek_yaz_veri <= 31'd0;
            p_istek      <= 1'b0;
            p_oku_a      <= 3'd0;
            p_oku_b      <= 3'd0;
            bol_basla    <= 1'b0;
            donus_sp     <= 9'd0;
            deg_ikinci   <= 1'b0;
            yazgeri_push <= 1'b0;
        end else if (dur_istegi) begin
            // CIKIS yazmacina yazildi: islemci durur (oykunucudeki gibi,
            // yazan komut tamamlanmis sayilir).
            calisiyor <= 1'b0;
            cek_istek <= 1'b0;
            p_istek   <= 1'b0;
            durum     <= S_DUR;
        end else begin
            p_istek   <= 1'b0;
            bol_basla <= 1'b0;

            case (durum)
            // ================= GETIR ==========================
            S_GETIR: begin
                if (!calisiyor) begin
                    durum <= S_DUR;
                end else if (sk[30] == 1'b0) begin
                    tuzak_kur(TUZAK_SK_VERIDE);
                end else begin
                    cek_istek <= 1'b1;
                    cek_yaz   <= 1'b0;
                    cek_getir <= 1'b1;
                    cek_adres <= sk;
                    durum     <= S_GETIR_BEK;
                end
            end

            S_GETIR_BEK: if (b_hazir) begin
                cek_istek <= 1'b0;
                cek_getir <= 1'b0;
                if (b_hata != 3'd0) begin
                    tuzak_kur(TUZAK_BELLEK);
                end else begin
                    komut    <= b_oku_veri;
                    komut_sk <= sk;
                    sk       <= sk + 31'd1;
                    dongu    <= dongu + 31'd1;
                    // Operand okuma adresleri bir sonraki cevrimde gecerli olur.
                    p_oku_a  <= b_oku_veri[24:22];
                    p_oku_b  <= b_oku_veri[21:19];
                    durum    <= S_YURUT;
                end
            end

            // ================= YURUT ==========================
            S_YURUT: begin
                deg_ikinci <= 1'b0;
                casez (opkod)
                OP_BOS: durum <= S_GETIR;

                OP_DUR: begin
                    calisiyor <= 1'b0;
                    durum     <= S_DUR;
                end

                OP_SISKON: durum <= S_GETIR;   // kesme ac/kapa: kesme birimi yok

                OP_AT: begin
                    p_istek <= 1'b1;
                    p_islem <= PEN_POP;
                    durum   <= S_PEN_BEK;
                end

                OP_KOP: begin
                    if (!p_gecerli_a) tuzak_kur(TUZAK_YIGIN_BOSALMA);
                    else begin
                        p_istek      <= 1'b1;
                        p_islem      <= PEN_PUSH;
                        p_islem_veri <= p_veri_a;
                        durum        <= S_PEN_BEK;
                    end
                end

                OP_DEG: begin
                    if (!p_gecerli_a || !p_gecerli_b) tuzak_kur(TUZAK_YIGIN_BOSALMA);
                    else begin
                        p_istek      <= 1'b1;
                        p_islem      <= PEN_YAZ;
                        p_islem_y    <= alan_a;
                        p_islem_veri <= p_veri_b;
                        deg_veri2    <= p_veri_a;
                        deg_y2       <= alan_b;
                        deg_ikinci   <= 1'b1;
                        durum        <= S_PEN_BEK;
                    end
                end

                OP_YUKLE: begin
                    p_istek      <= 1'b1;
                    p_islem      <= PEN_PUSH;
                    p_islem_veri <= sabit22[30:0];
                    durum        <= S_PEN_BEK;
                end

                OP_TOPLA_S: begin
                    if (!p_gecerli_a) tuzak_kur(TUZAK_YIGIN_BOSALMA);
                    else begin
                        p_istek      <= 1'b1;
                        p_islem      <= PEN_YAZ;
                        p_islem_y    <= alan_a;
                        p_islem_veri <= ({p_veri_a[30], p_veri_a} + sabit22) & 31'h7FFF_FFFF;
                        durum        <= S_PEN_BEK;
                    end
                end

                OP_AL: begin
                    if (!p_gecerli_a) tuzak_kur(TUZAK_YIGIN_BOSALMA);
                    else begin
                        cek_istek    <= 1'b1;
                        cek_yaz      <= 1'b0;
                        cek_getir    <= 1'b0;
                        cek_adres    <= ({p_veri_a[30], p_veri_a} + sabit18) & 31'h7FFF_FFFF;
                        yazgeri_push <= p_biti;
                        yazgeri_y    <= alan_b;
                        durum        <= S_VERI_BEK;
                    end
                end

                OP_YAZ: begin
                    if (!p_gecerli_a || !p_gecerli_b) tuzak_kur(TUZAK_YIGIN_BOSALMA);
                    else begin
                        cek_istek    <= 1'b1;
                        cek_yaz      <= 1'b1;
                        cek_getir    <= 1'b0;
                        cek_adres    <= ({p_veri_a[30], p_veri_a} + sabit18) & 31'h7FFF_FFFF;
                        cek_yaz_veri <= p_veri_b;
                        yazgeri_push <= 1'b0;
                        yazgeri_y    <= 3'd7;    // yazgeri yok
                        durum        <= S_VERI_BEK;
                    end
                end

                OP_ATLA: begin
                    sk    <= KOD_BITI | {9'd0, imm22};
                    durum <= S_GETIR;
                end

                OP_CAGIR: begin
                    if (donus_sp == 9'd256) tuzak_kur(TUZAK_DONUS_TASMA);
                    else begin
                        donus[donus_sp[7:0]] <= sk;
                        donus_sp <= donus_sp + 9'd1;
                        sk       <= KOD_BITI | {9'd0, imm22};
                        durum    <= S_GETIR;
                    end
                end

                OP_DON: begin
                    if (donus_sp == 9'd0) tuzak_kur(TUZAK_DONUS_BOSALMA);
                    else begin
                        sk       <= donus[donus_sp[7:0] - 8'd1];
                        donus_sp <= donus_sp - 9'd1;
                        durum    <= S_GETIR;
                    end
                end

                OP_SIFSA, OP_DEGSA, OP_POZSA, OP_NEGSA: begin
                    if (!p_gecerli_a) tuzak_kur(TUZAK_YIGIN_BOSALMA);
                    else begin
                        if (dal_alinacak) sk <= KOD_BITI | {9'd0, imm22};
                        durum <= S_GETIR;
                    end
                end

                OP_SISTEM, OP_KDON: tuzak_kur(TUZAK_OPKOD);

                default: begin
                    if (alu_araligi) begin
                        if (!p_gecerli_a || (!p_gecerli_b && opkod != OP_DEGIL))
                            tuzak_kur(TUZAK_YIGIN_BOSALMA);
                        else if (alu_bolme) begin
                            bol_basla <= 1'b1;
                            durum     <= S_BOL_BEK;
                        end else begin
                            yazgeri_veri <= alu_sonuc;
                            yazgeri_push <= p_biti;
                            yazgeri_y    <= dst;
                            durum        <= S_YAZGERI;
                        end
                    end else begin
                        tuzak_kur(TUZAK_OPKOD);
                    end
                end
                endcase
            end

            // ================= BEKLEMELER ==========================
            S_BOL_BEK: if (bol_bitti) begin
                if (bol_tuzak) tuzak_kur(TUZAK_SIFIR_BOLME);
                else begin
                    yazgeri_veri <= bol_sonuc;
                    yazgeri_push <= p_biti;
                    yazgeri_y    <= dst;
                    durum        <= S_YAZGERI;
                end
            end

            S_VERI_BEK: if (b_hazir) begin
                cek_istek <= 1'b0;
                cek_yaz   <= 1'b0;
                if (b_hata != 3'd0) begin
                    tuzak_kur(TUZAK_BELLEK);
                end else if (opkod == OP_YAZ) begin
                    durum <= S_GETIR;
                end else begin
                    yazgeri_veri <= b_oku_veri;
                    durum        <= S_YAZGERI;
                end
            end

            S_YAZGERI: begin
                p_istek      <= 1'b1;
                p_islem_veri <= yazgeri_veri;
                if (yazgeri_push) begin
                    p_islem <= PEN_PUSH;
                end else begin
                    p_islem   <= PEN_YAZ;
                    p_islem_y <= yazgeri_y;
                end
                durum <= S_PEN_BEK;
            end

            S_PEN_BEK: if (p_bitti) begin
                if (p_tuzak_bosalma)   tuzak_kur(TUZAK_YIGIN_BOSALMA);
                else if (p_tuzak_tasma) tuzak_kur(TUZAK_YIGIN_TASMA);
                else if (deg_ikinci) begin
                    deg_ikinci   <= 1'b0;
                    p_istek      <= 1'b1;
                    p_islem      <= PEN_YAZ;
                    p_islem_y    <= deg_y2;
                    p_islem_veri <= deg_veri2;
                    durum        <= S_PEN_BEK2;
                end else begin
                    durum <= S_GETIR;
                end
            end

            S_PEN_BEK2: if (p_bitti) begin
                if (p_tuzak_bosalma)    tuzak_kur(TUZAK_YIGIN_BOSALMA);
                else if (p_tuzak_tasma) tuzak_kur(TUZAK_YIGIN_TASMA);
                else                    durum <= S_GETIR;
            end

            S_DUR: begin
                cek_istek <= 1'b0;
                calisiyor <= 1'b0;
            end

            default: durum <= S_GETIR;
            endcase
        end
    end

    initial begin
        for (i = 0; i < 256; i = i + 1) donus[i] = 31'd0;
    end

endmodule

`default_nettype wire
