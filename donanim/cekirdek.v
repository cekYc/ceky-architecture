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
// KESME BIRIMI
//
// Kesme gonderimi komut sinirindadir: `S_GETIR`'de, komut getirilmeden once
// IE ve `irq0_istek` sinanir. Oykunucu de tam olarak boyle yapar -- once
// bekleyen kesmeye bakar, sonra getirir -- ve zamanlayici komut saydigi icin
// iki gerceklem ayni komutta kesilir.
//
// CERCEVE TEK DERINLIKTIR. Oykunucu 32 kesme cercevesi yigar; burada bir
// tane var ve ic ice kesme tuzak uretir. Gerekcesi olcumdur: IRQ gonderimi
// IE'yi kapatir, dolayisiyla ic ice kesme yalnizca kesme yordami icinden
// SISTEM/vektor 5 ile olusabilir. Cizelgeleyici ikisini de yapmaz.
//
// BAGLAM SERILESTIRME (0xFE07 / 0xFE08)
//
// Cerceve 112 sozcukluk TCB'ye yazilir; is bir donguyle yurutulur ve
// `S_SER`/`S_SER_BEK` cifti her sozcuk icin bir bellek islemi yapar.
//
// DOKULME VE DONUS YIGINI KOPYALANMAZ, TASINIR
//
// Oykunucunun cercevesi dokulmus sozcukleri ve donus adreslerini **kopyalar**
// (Vec). RTL'de 256 donus + 3584 dokulme sozcugu icin golge yazmac yok. Onun
// yerine ikisi de bir taban gostergesiyle yeniden konumlandirilir:
//
//   tahliye:  taban += sayac;  sayac = 0
//   KDON:     taban, sayac cerceveden geri
//
// Kesme yordami boylece kesilen gorevin verisinin **ustune** degil **ardina**
// yazar; kopyalama yok, geri yukleme iki sayacin geri konmasi. Gorunur tek
// fark: kesme yordami calisirken dokulme kapasitesi kesilen gorevin isgali
// kadar azdir.
//
// SINIR: `BAGLAM_YUKLE`'den sonra `BAGLAM_KAYDET` tanimsizdir. Yukleme
// dokulme ve donus sozcuklerini hemen tasimaz (tasisaydi kesme yordaminin
// kendi bolgesini ezerdi); onlari `KDON` sirasinda getirir. Cizelgeleyici
// zaten once kaydedip sonra yukluyor.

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

    // --- Kesme birimi ------------------------------------------------------
    input  wire        irq0_istek,          // zamanlayici hatti (seviye)
    input  wire        tam_tahliye_izni,    // ZAMANLAYICI_KONTROL bit 2
    input  wire        baglam_kaydet_istek, // 0xFE07 yazildi (bir cevrim)
    input  wire        baglam_yukle_istek,  // 0xFE08 yazildi (bir cevrim)
    input  wire [30:0] baglam_tcb,
    output reg         irq0_onay,           // hatti dusur (bir cevrim)
    output reg         komut_bitti,         // bir komut tamamlandi (bir cevrim)
    output reg  [30:0] kesme_sayaci,        // gonderilen IRQ sayisi
    output wire [30:0] kesme_sk_disari,     // 0xFE0E
    output wire [30:0] kesme_bayrak_disari, // 0xFE0F
    output reg  [30:0] tuzak_sk,            // 0xFE0D: son arizanin komut adresi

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
                     TUZAK_DONUS_TASMA=4'd7, TUZAK_SK_VERIDE=4'd8,
                     TUZAK_KESME_TASMA=4'd9, TUZAK_KESME_BOSALMA=4'd10,
                     TUZAK_VEKTOR_YOK=4'd11;

    localparam KOD_BITI = 31'h4000_0000;
    localparam [30:0] DOKULME_TABANI = 31'h0000_F000;

    // Vektor numaralari (veri belleginin ilk 256 sozcugu).
    // Ariza vektorleri: numaralar oykunucudeki `VEKTOR_*` sabitleriyle ayni.
    localparam [7:0] VEK_GECERSIZ_KOMUT = 8'd1;
    localparam [7:0] VEK_BELLEK_IHLAL   = 8'd2;
    localparam [7:0] VEK_SIFIR_BOLME    = 8'd3;
    localparam [7:0] VEK_YIGIN_TASMA    = 8'd4;
    localparam [7:0] VEK_DONUS_BOSALMA = 8'd5;
    localparam [7:0] VEK_IRQ0          = 8'd16;
    localparam [7:0] VEK_SISTEM        = 8'd32;

    // TCB yerlesimi (oykunucudaki TCB_* sabitleriyle ayni).
    localparam [30:0] TCB_DOKULME_ALANI = 31'd16;
    localparam [30:0] TCB_DONUS_ALANI   = 31'd80;
    localparam [14:0] TCB_DOKULME_KAP   = 15'd64;
    localparam [8:0]  TCB_DONUS_KAP     = 9'd32;

    // --- Durumlar -----------------------------------------------------------
    localparam [3:0] S_GETIR=4'd0, S_GETIR_BEK=4'd1, S_YURUT=4'd2,
                     S_PEN_BEK=4'd3, S_VERI_BEK=4'd4, S_BOL_BEK=4'd5,
                     S_YAZGERI=4'd6, S_PEN_BEK2=4'd7, S_DUR=4'd8,
                     S_KESME_VEK=4'd9, S_KESME_VEK_BEK=4'd10,
                     S_SER=4'd11, S_SER_BEK=4'd12, S_KDON=4'd13;

    localparam [1:0] SER_KAYDET=2'd0, SER_YUKLE=2'd1, SER_KDON=2'd2;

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

    // --- Kesme cercevesi (tek derinlik) -------------------------------------
    reg         ie;             // kuresel kesme izni (KES_AC / KES_KAP)
    reg         cerceve_var;
    reg  [30:0] c_sk;
    reg         c_ie, c_tahliye;
    reg  [2:0]  c_tos;
    reg  [3:0]  c_drn;
    reg  [247:0] c_yuva;
    reg  [14:0] c_dok_taban, c_dok_n;
    reg  [8:0]  c_don_taban, c_don_n;

    reg         pen_tahliye, pen_yukle;
    wire [2:0]  pen_taban;
    wire [14:0] pen_dok_n, pen_dok_taban;
    wire [247:0] pen_yuva;

    // Degismez kural: dokulmus eleman varsa pencere doludur.
    wire [3:0] kdon_drn = (c_dok_n != 15'd0) ? 4'd8 : c_drn;

    pencere u_pencere (
        .clk(clk), .rst(rst),
        .oku_a(p_oku_a), .oku_b(p_oku_b),
        .veri_a(p_veri_a), .veri_b(p_veri_b),
        .gecerli_a(p_gecerli_a), .gecerli_b(p_gecerli_b),
        .istek(p_istek), .islem(p_islem), .islem_y(p_islem_y),
        .islem_veri(p_islem_veri),
        .bitti(p_bitti), .mesgul(p_mesgul),
        .tahliye_en(pen_tahliye), .yukle_en(pen_yukle),
        .yukle_tos(c_tos), .yukle_drn(kdon_drn), .yukle_yuva(c_yuva),
        .yukle_dok_taban(c_dok_taban), .yukle_dok_n(c_dok_n),
        .yuva_duz(pen_yuva), .dokulme_tabani(pen_dok_taban),
        .m_istek(p_m_istek), .m_yaz(p_m_yaz), .m_adres(p_m_adres),
        .m_yaz_veri(p_m_yaz_veri), .m_oku_veri(b_oku_veri), .m_hazir(b_hazir),
        .derinlik(derinlik), .taban(pen_taban),
        .sayac_dokulme(sayac_dokulme), .sayac_dolma(sayac_dolma),
        .dokulme_sayisi(pen_dok_n),
        .tuzak_bosalma(p_tuzak_bosalma), .tuzak_tasma(p_tuzak_tasma)
    );

    // 0xFE0E / 0xFE0F: kesme yiginin tepesindeki cerceveye salt okunur bakis.
    assign kesme_sk_disari     = cerceve_var ? c_sk : 31'd0;
    assign kesme_bayrak_disari = cerceve_var
        ? (({27'd0, c_drn} << 8) | {30'd0, c_ie} | {29'd0, c_tahliye, 1'b0})
        : 31'd0;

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
    //
    // `donus_taban` kesme gonderiminde kayar: kesme yordami kesilen gorevin
    // adreslerinin ustune degil ardina yazar, boylece hicbir sey kopyalanmaz.
    reg [30:0] donus [0:255];
    reg [8:0]  donus_sp;        // o baglama ait eleman sayisi
    reg [8:0]  donus_taban;     // baglamin dip indeksi
    wire [8:0] donus_tepe = donus_taban + donus_sp;

    // --- Baglam serilestirme motoru -----------------------------------------
    reg [1:0]  ser_mod;         // SER_KAYDET / SER_YUKLE / SER_KDON
    reg [1:0]  ser_faz;         // 0 baslik, 1 dokulme, 2 donus, 3 bitti
    reg        ser_alt;         // iki adimli fazlarda 0 oku, 1 yaz
    reg [8:0]  ser_i;
    reg [30:0] ser_tcb, ser_gecici;
    reg        yukle_var;       // KDON'da TCB'den getirilecek yigin var mi
    reg [30:0] yukle_tcb;

    // --- Vektor gonderimi ----------------------------------------------------
    reg [7:0]  vek_no;
    reg        vek_irq;         // 1 = IRQ (kurulu degilse dusurulur)
    reg [3:0]  vek_tuzak;       // vektor kurulu degilse uretilecek tuzak
    reg        vek_ariza;       // 1 = donanimsal ariza (vektor 1..4)

    // Ariza da tahliye ister: IRQ0 komut sinirinda gelir ve derinligi
    // ongorulebilir, ariza ise **herhangi** bir derinlikte patlayabilir.
    // Sekiz yuvasi da dolu bir gorev sifira bolerse, tahliye olmadan yordam
    // daha ilk yerel degiskeninde dokulmeye baslardi.
    wire tahliye_yapilacak = (vek_irq || vek_ariza) && tam_tahliye_izni;

    // TCB basligindaki i. sozcugun degeri (BAGLAM_KAYDET).
    reg [30:0] ser_baslik;
    always @* begin
        case (ser_i[3:0])
            4'd0:  ser_baslik = c_sk;
            4'd1:  ser_baslik = {28'd0, c_tos};
            4'd2:  ser_baslik = c_yuva[31*0 +: 31];
            4'd3:  ser_baslik = c_yuva[31*1 +: 31];
            4'd4:  ser_baslik = c_yuva[31*2 +: 31];
            4'd5:  ser_baslik = c_yuva[31*3 +: 31];
            4'd6:  ser_baslik = c_yuva[31*4 +: 31];
            4'd7:  ser_baslik = c_yuva[31*5 +: 31];
            4'd8:  ser_baslik = c_yuva[31*6 +: 31];
            4'd9:  ser_baslik = c_yuva[31*7 +: 31];
            4'd10: ser_baslik = {16'd0, c_dok_n};
            4'd11: ser_baslik = {22'd0, c_don_n};
            4'd12: ser_baslik = {27'd0, c_drn};
            4'd13: ser_baslik = {30'd0, c_ie};
            default: ser_baslik = 31'd0;
        endcase
    end

    wire [8:0]  yuva_indeks = ser_i - 9'd2;
    wire [30:0] dok_adresi  = DOKULME_TABANI + {16'd0, c_dok_taban} + {22'd0, ser_i};
    wire [30:0] tcb_dok_adr = ser_tcb + TCB_DOKULME_ALANI + {22'd0, ser_i};
    wire [30:0] tcb_don_adr = ser_tcb + TCB_DONUS_ALANI + {22'd0, ser_i};
    wire [7:0]  don_indeks  = (c_don_taban + ser_i) & 9'h0FF;

    // --- Yazgeri ara kaydi --------------------------------------------------
    reg [30:0] yazgeri_veri;
    reg [2:0]  yazgeri_y;
    reg        yazgeri_push;
    reg [30:0] deg_veri2;      // DEG'in ikinci yazmasi
    reg [2:0]  deg_y2;
    reg        deg_ikinci;

    integer i;

    // Arizayi vektore gonderir. Vektor kurulu degilse `S_KESME_VEK_BEK`
    // `vek_tuzak` ile eski davranisi surdurur: makine durur. Boylece tuzak
    // yordami olmayan programlar icin hicbir sey degismez.
    task ariza_gonder(input [7:0] no, input [3:0] kod, input [30:0] adres);
        begin
            vek_no    <= no;
            vek_irq   <= 1'b0;
            vek_ariza <= 1'b1;
            vek_tuzak <= kod;
            tuzak_sk  <= adres;
            durum     <= S_KESME_VEK;
            b_istek   <= 1'b0;
            p_istek   <= 1'b0;
        end
    endtask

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
            donus_taban  <= 9'd0;
            deg_ikinci   <= 1'b0;
            yazgeri_push <= 1'b0;
            ie           <= 1'b0;
            cerceve_var  <= 1'b0;
            c_sk         <= 31'd0;
            c_ie         <= 1'b0;
            c_tahliye    <= 1'b0;
            c_tos        <= 3'd0;
            c_drn        <= 4'd0;
            c_yuva       <= 248'd0;
            c_dok_taban  <= 15'd0;
            c_dok_n      <= 15'd0;
            c_don_taban  <= 9'd0;
            c_don_n      <= 9'd0;
            pen_tahliye  <= 1'b0;
            pen_yukle    <= 1'b0;
            yukle_var    <= 1'b0;
            yukle_tcb    <= 31'd0;
            ser_mod      <= 2'd0;
            ser_faz      <= 2'd0;
            ser_alt      <= 1'b0;
            ser_i        <= 9'd0;
            ser_tcb      <= 31'd0;
            ser_gecici   <= 31'd0;
            vek_no       <= 8'd0;
            vek_irq      <= 1'b0;
            vek_tuzak    <= TUZAK_YOK;
            vek_ariza    <= 1'b0;
            tuzak_sk     <= 31'd0;
            irq0_onay    <= 1'b0;
            komut_bitti  <= 1'b0;
            kesme_sayaci <= 31'd0;
        end else if (dur_istegi) begin
            // CIKIS yazmacina yazildi: islemci durur (oykunucudeki gibi,
            // yazan komut tamamlanmis sayilir).
            calisiyor   <= 1'b0;
            cek_istek   <= 1'b0;
            p_istek     <= 1'b0;
            pen_tahliye <= 1'b0;
            pen_yukle   <= 1'b0;
            irq0_onay   <= 1'b0;
            komut_bitti <= 1'b0;
            durum       <= S_DUR;
        end else begin
            p_istek     <= 1'b0;
            bol_basla   <= 1'b0;
            pen_tahliye <= 1'b0;
            pen_yukle   <= 1'b0;
            irq0_onay   <= 1'b0;
            komut_bitti <= 1'b0;

            case (durum)
            // ================= GETIR ==========================
            S_GETIR: begin
                if (!calisiyor) begin
                    durum <= S_DUR;
                end else if (ie && irq0_istek) begin
                    // Kesme komut sinirinda gonderilir: bu adimda komut
                    // yurutulmez ve `dongu` ilerlemez (oykunucudaki gibi).
                    irq0_onay <= 1'b1;
                    vek_no    <= VEK_IRQ0;
                    vek_irq   <= 1'b1;
                    vek_ariza <= 1'b0;
                    vek_tuzak <= TUZAK_YOK;
                    durum     <= S_KESME_VEK;
                end else if (sk[30] == 1'b0) begin
                    ariza_gonder(VEK_BELLEK_IHLAL, TUZAK_SK_VERIDE, sk);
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
                    ariza_gonder(VEK_BELLEK_IHLAL, TUZAK_BELLEK, sk);
                end else begin
                    komut       <= b_oku_veri;
                    komut_sk    <= sk;
                    sk          <= sk + 31'd1;
                    dongu       <= dongu + 31'd1;
                    komut_bitti <= 1'b1;   // zamanlayici darbesi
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

                // KES_AC / KES_KAP: alt islem SRC_A alanindadir.
                OP_SISKON: begin
                    if (alan_a == 3'd1)      begin ie <= 1'b1; durum <= S_GETIR; end
                    else if (alan_a == 3'd2) begin ie <= 1'b0; durum <= S_GETIR; end
                    else                     ariza_gonder(VEK_GECERSIZ_KOMUT, TUZAK_OPKOD, komut_sk);
                end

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
                    if (donus_tepe == 9'd256)
                        ariza_gonder(VEK_YIGIN_TASMA, TUZAK_DONUS_TASMA, komut_sk);
                    else begin
                        donus[donus_tepe[7:0]] <= sk;
                        donus_sp <= donus_sp + 9'd1;
                        sk       <= KOD_BITI | {9'd0, imm22};
                        durum    <= S_GETIR;
                    end
                end

                // Bos donus yigininda DON, vektor 5'e dallanir. Cekirdek bunu
                // "gorev bitti" olarak kullanir; vektor kurulu degilse eski
                // davranis surer ve tuzak yayilir.
                OP_DON: begin
                    if (donus_sp == 9'd0) begin
                        vek_no    <= VEK_DONUS_BOSALMA;
                        vek_irq   <= 1'b0;
                        vek_ariza <= 1'b0;
                        vek_tuzak <= TUZAK_DONUS_BOSALMA;
                        durum     <= S_KESME_VEK;
                    end else begin
                        sk       <= donus[donus_tepe[7:0] - 8'd1];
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

                OP_SISTEM: begin
                    vek_no    <= VEK_SISTEM;
                    vek_irq   <= 1'b0;
                    vek_ariza <= 1'b0;
                    vek_tuzak <= TUZAK_VEKTOR_YOK;
                    durum     <= S_KESME_VEK;
                end

                OP_KDON: begin
                    if (!cerceve_var) begin
                        tuzak_kur(TUZAK_KESME_BOSALMA);
                    end else if (yukle_var) begin
                        // BAGLAM_YUKLE'nin ertelenmis yigin tasimasi.
                        ser_mod <= SER_KDON;
                        ser_faz <= 2'd1;
                        ser_alt <= 1'b0;
                        ser_i   <= 9'd0;
                        ser_tcb <= yukle_tcb;
                        durum   <= S_SER;
                    end else begin
                        durum <= S_KDON;
                    end
                end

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
                        ariza_gonder(VEK_GECERSIZ_KOMUT, TUZAK_OPKOD, komut_sk);
                    end
                end
                endcase
            end

            // ================= BEKLEMELER ==========================
            S_BOL_BEK: if (bol_bitti) begin
                if (bol_tuzak) ariza_gonder(VEK_SIFIR_BOLME, TUZAK_SIFIR_BOLME, komut_sk);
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
                    ariza_gonder(VEK_BELLEK_IHLAL, TUZAK_BELLEK, komut_sk);
                end else if (baglam_kaydet_istek) begin
                    // 0xFE07: kesme cercevesini TCB'ye dok.
                    if (!cerceve_var)                    tuzak_kur(TUZAK_KESME_BOSALMA);
                    else if (c_dok_n > TCB_DOKULME_KAP)  tuzak_kur(TUZAK_YIGIN_TASMA);
                    else if (c_don_n > TCB_DONUS_KAP)    tuzak_kur(TUZAK_DONUS_TASMA);
                    else begin
                        ser_mod <= SER_KAYDET;
                        ser_faz <= 2'd0;
                        ser_alt <= 1'b0;
                        ser_i   <= 9'd0;
                        ser_tcb <= baglam_tcb;
                        durum   <= S_SER;
                    end
                end else if (baglam_yukle_istek) begin
                    // 0xFE08: cerceveyi TCB'den kur. Dokulme ve donus
                    // sozcukleri KDON'a birakilir (bkz. modul basligi).
                    if (!cerceve_var) tuzak_kur(TUZAK_KESME_BOSALMA);
                    else begin
                        ser_mod   <= SER_YUKLE;
                        ser_faz   <= 2'd0;
                        ser_alt   <= 1'b0;
                        ser_i     <= 9'd0;
                        ser_tcb   <= baglam_tcb;
                        yukle_tcb <= baglam_tcb;
                        yukle_var <= 1'b1;
                        durum     <= S_SER;
                    end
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
                else if (p_tuzak_tasma)
                    ariza_gonder(VEK_YIGIN_TASMA, TUZAK_YIGIN_TASMA, komut_sk);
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
                else if (p_tuzak_tasma)
                    ariza_gonder(VEK_YIGIN_TASMA, TUZAK_YIGIN_TASMA, komut_sk);
                else                    durum <= S_GETIR;
            end

            // ================= KESME GONDERIMI ==========================
            //
            // Vektor hucresi dolayli okunur: hucre isleyicinin adresini
            // tasir. Bit 30 (kod biti) kurulu degilse vektor "kurulmamis"
            // sayilir -- IRQ dusurulur, tuzak ise yayilir.
            S_KESME_VEK: begin
                cek_istek <= 1'b1;
                cek_yaz   <= 1'b0;
                cek_getir <= 1'b0;
                cek_adres <= {23'd0, vek_no};
                durum     <= S_KESME_VEK_BEK;
            end

            S_KESME_VEK_BEK: if (b_hazir) begin
                cek_istek <= 1'b0;
                if (b_hata != 3'd0) begin
                    tuzak_kur(TUZAK_BELLEK);
                end else if (b_oku_veri[30] == 1'b0) begin
                    if (vek_irq) durum <= S_GETIR;   // kurulu degil: dusur
                    else         tuzak_kur(vek_tuzak);
                end else if (cerceve_var) begin
                    // Cerceve tek derinliktir; ic ice kesme desteklenmiyor.
                    tuzak_kur(TUZAK_KESME_TASMA);
                end else begin
                    c_sk        <= sk;
                    c_ie        <= ie;
                    c_tos       <= pen_taban;
                    c_drn       <= derinlik;
                    c_yuva      <= pen_yuva;
                    c_dok_taban <= pen_dok_taban;
                    c_dok_n     <= pen_dok_n;
                    c_don_taban <= donus_taban;
                    c_don_n     <= donus_sp;
                    c_tahliye   <= tahliye_yapilacak;
                    cerceve_var <= 1'b1;
                    ie          <= 1'b0;
                    if (tahliye_yapilacak) begin
                        // Pencere bosalir; donus yigini da yeni bir bolgeye
                        // kayar. Hicbir sozcuk kopyalanmaz.
                        pen_tahliye <= 1'b1;
                        donus_taban <= donus_taban + donus_sp;
                        donus_sp    <= 9'd0;
                    end
                    // Oykunucu kesme gonderimini bir "adim" sayar ama komut
                    // saymaz; bu sayac iki bicimi karsilastirilabilir kilar.
                    if (vek_irq) kesme_sayaci <= kesme_sayaci + 31'd1;
                    sk    <= b_oku_veri;
                    durum <= S_GETIR;
                end
            end

            // ================= BAGLAM SERILESTIRME ======================
            S_SER: begin
                case (ser_faz)
                2'd0: begin
                    if (ser_i < 9'd14) begin
                        cek_istek <= 1'b1;
                        cek_getir <= 1'b0;
                        cek_adres <= ser_tcb + {22'd0, ser_i};
                        if (ser_mod == SER_KAYDET) begin
                            cek_yaz      <= 1'b1;
                            cek_yaz_veri <= ser_baslik;
                        end else begin
                            cek_yaz <= 1'b0;
                        end
                        durum <= S_SER_BEK;
                    end else begin
                        ser_i   <= 9'd0;
                        ser_alt <= 1'b0;
                        // BAGLAM_YUKLE burada biter: yiginlar KDON'da tasinir.
                        ser_faz <= (ser_mod == SER_YUKLE) ? 2'd3 : 2'd1;
                    end
                end

                2'd1: begin
                    if (ser_i < c_dok_n[8:0]) begin
                        cek_istek <= 1'b1;
                        cek_getir <= 1'b0;
                        if (ser_alt == 1'b0) begin
                            cek_yaz   <= 1'b0;
                            cek_adres <= (ser_mod == SER_KAYDET) ? dok_adresi
                                                                 : tcb_dok_adr;
                        end else begin
                            cek_yaz      <= 1'b1;
                            cek_adres    <= (ser_mod == SER_KAYDET) ? tcb_dok_adr
                                                                    : dok_adresi;
                            cek_yaz_veri <= ser_gecici;
                        end
                        durum <= S_SER_BEK;
                    end else begin
                        ser_i   <= 9'd0;
                        ser_alt <= 1'b0;
                        ser_faz <= 2'd2;
                    end
                end

                2'd2: begin
                    if (ser_i < c_don_n) begin
                        cek_istek <= 1'b1;
                        cek_getir <= 1'b0;
                        cek_adres <= tcb_don_adr;
                        if (ser_mod == SER_KAYDET) begin
                            cek_yaz      <= 1'b1;
                            cek_yaz_veri <= donus[don_indeks];
                        end else begin
                            cek_yaz <= 1'b0;
                        end
                        durum <= S_SER_BEK;
                    end else begin
                        ser_i   <= 9'd0;
                        ser_faz <= 2'd3;
                    end
                end

                default: durum <= (ser_mod == SER_KDON) ? S_KDON : S_GETIR;
                endcase
            end

            S_SER_BEK: if (b_hazir) begin
                cek_istek <= 1'b0;
                cek_yaz   <= 1'b0;
                if (b_hata != 3'd0) begin
                    tuzak_kur(TUZAK_BELLEK);
                end else begin
                    durum <= S_SER;
                    case (ser_faz)
                    2'd0: begin
                        if (ser_mod == SER_YUKLE) begin
                            if (ser_i >= 9'd2 && ser_i <= 9'd9)
                                c_yuva[yuva_indeks*31 +: 31] <= b_oku_veri;
                            else case (ser_i[3:0])
                                4'd0:  c_sk    <= b_oku_veri;
                                4'd1:  c_tos   <= b_oku_veri[2:0];
                                4'd10: c_dok_n <= b_oku_veri[14:0];
                                4'd11: c_don_n <= b_oku_veri[8:0];
                                // Derinlik 8'i asamaz; dokulme varsa zaten 8.
                                4'd12: c_drn   <= (b_oku_veri > 31'd8) ? 4'd8
                                                                       : b_oku_veri[3:0];
                                4'd13: c_ie    <= b_oku_veri[0];
                                default: ;
                            endcase
                            // Yedekleme alanlarinin siniri TCB bicimindedir.
                            if (ser_i == 9'd10 && b_oku_veri > {16'd0, TCB_DOKULME_KAP})
                                tuzak_kur(TUZAK_YIGIN_TASMA);
                            if (ser_i == 9'd11 && b_oku_veri > {22'd0, TCB_DONUS_KAP})
                                tuzak_kur(TUZAK_DONUS_TASMA);
                        end
                        ser_i <= ser_i + 9'd1;
                    end

                    2'd1: begin
                        if (ser_alt == 1'b0) begin
                            ser_gecici <= b_oku_veri;
                            ser_alt    <= 1'b1;
                        end else begin
                            ser_alt <= 1'b0;
                            ser_i   <= ser_i + 9'd1;
                        end
                    end

                    2'd2: begin
                        if (ser_mod != SER_KAYDET) donus[don_indeks] <= b_oku_veri;
                        ser_i <= ser_i + 9'd1;
                    end

                    default: ;
                    endcase
                end
            end

            // KDON: cerceve makineye geri konur.
            S_KDON: begin
                sk          <= c_sk;
                ie          <= c_ie;
                donus_taban <= c_don_taban;
                donus_sp    <= c_don_n;
                pen_yukle   <= 1'b1;
                cerceve_var <= 1'b0;
                yukle_var   <= 1'b0;
                durum       <= S_GETIR;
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
