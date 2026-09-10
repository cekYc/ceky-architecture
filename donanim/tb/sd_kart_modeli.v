// sd_kart_modeli.v -- simulasyon icin davranissal SD kart (SPI kipi).
//
// Sentezlenmez; yalnizca `sd_spi.v`'nin karsisina gercek bir kart yerine
// konur. Kartin tamamini degil, denetleyicinin gectigi yolu modeller:
//
//   CMD0   -> R1 = 0x01
//   CMD8   -> R1 = 0x01 + 4 bayt R7 (0x00 0x00 0x01 0xAA)
//   CMD55  -> R1 = 0x01
//   ACMD41 -> ilk `ACMD41_TEKRAR` kez 0x01, sonra 0x00
//   CMD17  -> R1 = 0x00, `JETON_GECIKME` bayt oyalama, 0xFE, 512 bayt, 2 CRC
//
// ACMD41'in ilk denemelerde 0x01 dondurmesi kasitlidir: denetleyicinin
// CMD55/ACMD41 dongusu boylece gercekten kosar. Ayni sekilde `JETON_GECIKME`
// sifir degildir -- kart veri jetonundan once oyalayabilir ve denetleyici bunu
// beklemek zorundadir.
//
// Bayt sinirlari CS dusuk oldugu surece saat kenarlarindan sayilir; efendinin
// bayt hizasi ile burasi CS'in dusmesiyle ortaklanir. Yanit **bir sonraki**
// bayt penceresinde cikar (Ncr = 1), sartnamenin izin verdigi araliktadir.
//
// BIT HIZASI (SPI kip 0): efendi her biti **yukselen** kenarda ornekeler, kole
// de **dusen** kenarda surer. Bir baytin ilk bitinden once dusen kenar yoktur:
// o bit ya CS'in dusmesiyle ya da bir onceki baytin son dusen kenariyla hatta
// konmak zorundadir. Asagidaki `negedge cs_n` blogu ilkini, `tx_sayac == 0`
// dali ikincisini yapar. Bu hiza kacarsa butun akis bir bit kayar ve hicbir
// yanit tanininmaz.
//
// Veri kaynagi `$readmemh` ile okunan bayt basina bir satirlik onaltilik
// dosyadir; `imaj_hex` parametresi dosyayi, `bayt_sayisi` boyutu verir.

// `+define+KART_IZLE` verilirse kartin aldigi her bayt ve o andaki durumu
// basilir. Bit hizasi kacinca akis anlamsizlasir ve tek teshis yolu budur;
// SPI getirilirken tam olarak bu kanca gerekti.

`default_nettype none

module sd_kart_modeli #(
    parameter imaj_hex       = "tb/onyukleme_img.hex",
    parameter bayt_sayisi    = 16384,
    parameter ACMD41_TEKRAR  = 2,
    parameter JETON_GECIKME  = 3
) (
    input  wire cs_n,
    input  wire sck,
    input  wire mosi,
    output reg  miso
);

    reg [7:0] hafiza [0:bayt_sayisi-1];

    // --- Alis --------------------------------------------------------------
    reg [7:0] gelen;
    reg [3:0] gelen_bit;
    reg [7:0] komut [0:5];
    reg [2:0] komut_i;
    reg       komut_topluyor;

    // --- Verme -------------------------------------------------------------
    reg [7:0] cikis_bayt;
    reg [7:0] tx_kalan;
    reg [3:0] tx_sayac;

    localparam K_BOS   = 3'd0;
    localparam K_R1    = 3'd1;
    localparam K_R7    = 3'd2;
    localparam K_BEKLE = 3'd3;
    localparam K_JETON = 3'd4;
    localparam K_VERI  = 3'd5;
    localparam K_CRC   = 3'd6;

    reg [2:0]  kdurum;
    reg [7:0]  r1;
    reg [5:0]  komut_no;
    reg [31:0] arguman;
    reg [2:0]  ek_i;
    reg [9:0]  veri_i;
    reg [31:0] blok_ofset;
    reg [15:0] acmd_sayaci;
    reg [3:0]  bekle_i;

    integer i;
    initial begin
        for (i = 0; i < bayt_sayisi; i = i + 1) hafiza[i] = 8'h00;
        $readmemh(imaj_hex, hafiza);
        miso        = 1'b1;
        gelen       = 8'd0;
        gelen_bit   = 4'd0;
        komut_i     = 3'd0;
        komut_topluyor = 1'b0;
        cikis_bayt  = 8'hFF;
        tx_kalan    = 8'hFF;
        tx_sayac    = 4'd0;
        kdurum      = K_BOS;
        r1          = 8'hFF;
        komut_no    = 6'd0;
        arguman     = 32'd0;
        ek_i        = 3'd0;
        veri_i      = 10'd0;
        blok_ofset  = 32'd0;
        acmd_sayaci = 16'd0;
        bekle_i     = 4'd0;
    end

    // CS duserken ilk bitin hatta olmasi gerekir: efendi ilk yukselen kenarda
    // onu ornekeleyecek ve o kenardan once hic dusen kenar olmayacak.
    always @(negedge cs_n) begin
        miso     = cikis_bayt[7];
        tx_kalan = {cikis_bayt[6:0], 1'b1};
        tx_sayac = 4'd7;
    end

    // CS yukselince bayt hizasi sifirlanir.
    always @(posedge cs_n) begin
        gelen_bit      = 4'd0;
        tx_sayac       = 4'd0;
        komut_topluyor = 1'b0;
        komut_i        = 3'd0;
        miso           = 1'b1;
    end

    // --- Yukselen kenar: efendi ornekelir, biz aliriz ----------------------
    always @(posedge sck) if (!cs_n) begin
        gelen = {gelen[6:0], mosi};
        if (gelen_bit == 4'd7) begin
            gelen_bit = 4'd0;
            bayti_isle(gelen);
        end else begin
            gelen_bit = gelen_bit + 4'd1;
        end
    end

    // Tam bir bayt alindi: komutu topla ve bir sonraki yanit baytini hazirla.
    task bayti_isle(input [7:0] b);
        begin
            if (komut_topluyor) begin
                komut[komut_i] = b;
                if (komut_i == 3'd5) begin
                    komut_topluyor = 1'b0;
                    komut_i        = 3'd0;
                    komut_no       = komut[0][5:0];
                    arguman        = {komut[1], komut[2], komut[3], komut[4]};
                    yaniti_kur();
                end else begin
                    komut_i = komut_i + 3'd1;
                end
            end else if (b[7:6] == 2'b01 && kdurum == K_BOS) begin
                // Komut basligi: 01xxxxxx. Veri akisi sirasinda komut aranmaz.
                komut_topluyor = 1'b1;
                komut[0]       = b;
                komut_i        = 3'd1;
            end
            sonraki_cikisi_sec();
`ifdef KART_IZLE
            $display("KART t=%0t aldi=%02h topluyor=%b i=%0d kdurum=%0d cikis=%02h",
                     $time, b, komut_topluyor, komut_i, kdurum, cikis_bayt);
`endif
        end
    endtask

    // Komut tamamlandi: hangi yanit dizisi baslayacak?
    task yaniti_kur;
        begin
            case (komut_no)
                6'd0:  begin r1 = 8'h01; kdurum = K_R1; end
                6'd8:  begin r1 = 8'h01; kdurum = K_R1; ek_i = 3'd0; end
                6'd55: begin r1 = 8'h01; kdurum = K_R1; end
                6'd41: begin
                    if (acmd_sayaci >= ACMD41_TEKRAR) begin
                        r1 = 8'h00;
                    end else begin
                        r1 = 8'h01;
                        acmd_sayaci = acmd_sayaci + 16'd1;
                    end
                    kdurum = K_R1;
                end
                6'd17: begin
                    blok_ofset = arguman * 32'd512;
                    if (blok_ofset + 32'd512 > bayt_sayisi) begin
                        r1 = 8'h20;                  // adres hatasi
                    end else begin
                        r1 = 8'h00;
                    end
                    kdurum  = K_R1;
                    bekle_i = 4'd0;
                    veri_i  = 10'd0;
                end
                default: begin r1 = 8'h04; kdurum = K_R1; end  // gecersiz komut
            endcase
        end
    endtask

    // Bir sonraki bayt penceresinde hangi deger surulecek.
    task sonraki_cikisi_sec;
        begin
            case (kdurum)
                K_R1: begin
                    cikis_bayt = r1;
                    if (komut_no == 6'd8) begin
                        kdurum = K_R7;
                        ek_i   = 3'd0;
                    end else if (komut_no == 6'd17 && r1 == 8'h00) begin
                        kdurum = K_BEKLE;
                    end else begin
                        kdurum = K_BOS;
                    end
                end
                K_R7: begin
                    case (ek_i)
                        3'd0: cikis_bayt = 8'h00;
                        3'd1: cikis_bayt = 8'h00;
                        3'd2: cikis_bayt = 8'h01;
                        default: cikis_bayt = 8'hAA;
                    endcase
                    if (ek_i == 3'd3) kdurum = K_BOS;
                    else              ek_i   = ek_i + 3'd1;
                end
                K_BEKLE: begin
                    cikis_bayt = 8'hFF;              // kart oyaliyor
                    if (bekle_i >= JETON_GECIKME) kdurum = K_JETON;
                    else                          bekle_i = bekle_i + 4'd1;
                end
                K_JETON: begin
                    cikis_bayt = 8'hFE;              // veri baslangic jetonu
                    kdurum     = K_VERI;
                    veri_i     = 10'd0;
                end
                K_VERI: begin
                    cikis_bayt = hafiza[blok_ofset + veri_i];
                    if (veri_i == 10'd511) begin
                        kdurum = K_CRC;
                        ek_i   = 3'd0;
                    end else begin
                        veri_i = veri_i + 10'd1;
                    end
                end
                K_CRC: begin
                    cikis_bayt = 8'hFF;
                    if (ek_i == 3'd1) kdurum = K_BOS;
                    else              ek_i   = ek_i + 3'd1;
                end
                default: cikis_bayt = 8'hFF;
            endcase
        end
    endtask

    // --- Dusen kenar: veriyi hatta koyariz --------------------------------
    always @(negedge sck) if (!cs_n) begin
        if (tx_sayac == 4'd0) begin
            miso     = cikis_bayt[7];
            tx_kalan = {cikis_bayt[6:0], 1'b1};
            tx_sayac = 4'd7;
        end else begin
            miso     = tx_kalan[7];
            tx_kalan = {tx_kalan[6:0], 1'b1};
            tx_sayac = tx_sayac - 4'd1;
        end
    end

endmodule

`default_nettype wire
