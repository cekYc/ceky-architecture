// sd_spi.v -- SD kartin SPI kipi: ilklendirme ve tek blok okuma.
//
// Iki katmanlidir. Alt katman bir **bayt motoru**: `bayt_bas` darbesiyle bir
// bayti MSB onde disari kaydirir ve ayni anda MISO'yu iceri alir (SPI kip 0 --
// MOSI dusen kenarda degisir, MISO yukselen kenarda ornekelenir). Ust katman
// yalnizca bayt siralar; bit sayimi tek yerdedir.
//
// SAAT: kart ilklendirmeyi 400 kHz'in altinda ister (sartname 100..400 kHz),
// ilklendikten sonra tam hiza cikilabilir. `yavas_kip` bayragi bolenleri tek
// yerden secer:
//
//   BOLEN_YAVAS = 27 MHz / (2 * 400 kHz) = 34  ->  ~397 kHz
//   BOLEN_HIZLI = 27 MHz / (2 * 13.5 MHz) = 1  ->  13.5 MHz
//
// ILKLENDIRME ZINCIRI
//
//   CS yuksekken 80 saat darbesi   kart ic durumunu toparlar
//   CMD0   (GO_IDLE_STATE)         R1 = 0x01 beklenir -> SPI kipi
//   CMD8   (SEND_IF_COND)          R7; surum 1 kartlar 0x05 (gecersiz komut)
//                                  doner, ikisi de kabul edilir
//   CMD55 + ACMD41 (HCS=1)         R1 = 0x00 olana kadar tekrarlanir
//
// Sonra saat hizlanir ve modul `kart_hazir` der.
//
// OKUMA (CMD17)
//
// `oku_istek` bir cevrim yuksek oldugunda `blok_adresi` kilitlenir. CMD17
// gonderilir, R1 = 0x00 beklenir, ardindan veri jetonu 0xFE gelene kadar hat
// yoklanir. Jetondan sonra 512 bayt `bayt_gecerli` darbeleriyle disari
// verilir, 2 bayt CRC yutulur.
//
// GERI BASKI: `duraklat` yuksekken **bayt sinirinda** durulur. Ust modul DMA
// yazmasini bitiremediginde hatti dondurur; SPI'da saat efendisi biz oldugumuz
// icin kart bunu sorunsuz bekler. Duraklatma yalnizca veri fazinda bakilir --
// komut ve yanit fazinda durmak kartin zaman asimina girmesine yol acardi.
//
// BIR CEVRIMLIK BOSLUK: bayt baslatma kosullari `!bayt_bitti` de arar. Bir
// bayt bittigi cevrimde durum makinesi sayaclarini gunceller (komut tamponu
// kayar, sozcuk sayaci artar); ayni cevrimde yeni bir bayt baslatilsaydi o
// bayt **eski** sayaclarla yola cikardi. En kotusu S_BITIS'te olur: orada
// fazladan baslayan bayt, CS yeniden dustukten sonra hatta kalir ve kartin
// bayt hizasini kaydirir -- komutlar tanininmaz olur. Bir cevrimlik bosluk bu
// sinifin tamamini kapatiyor.
//
// ZAMAN ASIMI: yanit ve jeton beklemeleri sinirlidir. Kart yoksa MISO surekli
// 1 okunur; modul sonsuza kadar beklemek yerine `hata` der. Sayac **bayt**
// sayar, cevrim degil: sartname yaniti Ncr <= 8 bayt icinde ister, veri
// jetonu icin de bir okuma erisim suresi tanir. 2000 bayt ikisine de genis
// bir pay birakir ve yavas kipte bile makul bir sureye denk duser.
//
// SINIR: yalnizca okuma vardir. CMD24 (blok yazma) uygulanmadi -- oykunucudeki
// `DISK_KOMUT = 2` yolunun RTL karsiligi yoktur ve denetleyici o komutu
// `DISK_HATA` ile reddeder.

`default_nettype none

module sd_spi #(
    parameter BOLEN_YAVAS = 34,      // yarim SCK periyodu (cevrim)
    parameter BOLEN_HIZLI = 1,
    parameter ZAMAN_ASIMI = 24'd2000      // bayt cinsinden
) (
    input  wire        clk,
    input  wire        rst,

    // --- Denetleyici arayuzu -------------------------------------------------
    input  wire        oku_istek,        // bir cevrim: blok_adresi'ni oku
    input  wire [31:0] blok_adresi,      // SDHC blok numarasi (512 bayt)
    input  wire        duraklat,         // veri fazinda bayt sinirinda dur
    output reg         mesgul,
    output reg         kart_hazir,       // ilklendirme tamam
    output reg         hata,
    output reg         bayt_gecerli,     // bir cevrim
    output reg  [7:0]  bayt,

    // --- Fiziksel pinler -----------------------------------------------------
    output reg         sd_cs_n,
    output reg         sd_sck,
    output reg         sd_mosi,
    input  wire        sd_miso
);

    // --- Bayt motoru ---------------------------------------------------------
    reg  [7:0]  tx_bayt, rx_bayt;
    reg  [3:0]  bit_kalan;
    reg         bayt_calisiyor;
    reg         bayt_bitti;
    reg  [7:0]  tik;
    reg         faz;
    reg         yavas_kip;

    reg         bayt_bas;
    reg  [7:0]  bayt_veri;

    wire [7:0] bolen = yavas_kip ? BOLEN_YAVAS[7:0] : BOLEN_HIZLI[7:0];

    always @(posedge clk) begin
        if (rst) begin
            bayt_calisiyor <= 1'b0;
            bayt_bitti     <= 1'b0;
            sd_sck         <= 1'b0;
            sd_mosi        <= 1'b1;
            tik            <= 8'd0;
            faz            <= 1'b0;
            bit_kalan      <= 4'd0;
            rx_bayt        <= 8'd0;
            tx_bayt        <= 8'd0;
        end else begin
            bayt_bitti <= 1'b0;

            if (bayt_bas && !bayt_calisiyor) begin
                bayt_calisiyor <= 1'b1;
                tx_bayt        <= bayt_veri;
                sd_mosi        <= bayt_veri[7];
                sd_sck         <= 1'b0;
                bit_kalan      <= 4'd8;
                tik            <= 8'd0;
                faz            <= 1'b0;
            end else if (bayt_calisiyor) begin
                if (tik + 8'd1 < bolen) begin
                    tik <= tik + 8'd1;
                end else begin
                    tik <= 8'd0;
                    if (!faz) begin
                        // Yukselen kenar: kart veriyi burada gecerli tutar.
                        sd_sck  <= 1'b1;
                        rx_bayt <= {rx_bayt[6:0], sd_miso};
                        faz     <= 1'b1;
                    end else begin
                        sd_sck <= 1'b0;
                        faz    <= 1'b0;
                        if (bit_kalan <= 4'd1) begin
                            bayt_calisiyor <= 1'b0;
                            bayt_bitti     <= 1'b1;
                        end else begin
                            bit_kalan <= bit_kalan - 4'd1;
                            tx_bayt   <= {tx_bayt[6:0], 1'b1};
                            sd_mosi   <= tx_bayt[6];
                        end
                    end
                end
            end
        end
    end

    // --- Komut katmani -------------------------------------------------------
    localparam S_GUC     = 4'd0;
    localparam S_ISINMA  = 4'd1;
    localparam S_KOMUT   = 4'd2;
    localparam S_YANIT   = 4'd3;
    localparam S_EK      = 4'd4;
    localparam S_ADIM    = 4'd5;
    localparam S_HAZIR   = 4'd6;
    localparam S_JETON   = 4'd7;
    localparam S_VERI    = 4'd8;
    localparam S_CRC     = 4'd9;
    localparam S_BITIS   = 4'd10;
    localparam S_HATA    = 4'd11;

    // Ilklendirme adimlari.
    localparam A_CMD0   = 3'd0;
    localparam A_CMD8   = 3'd1;
    localparam A_CMD55  = 3'd2;
    localparam A_ACMD41 = 3'd3;
    localparam A_TAMAM  = 3'd4;

    reg [3:0]  durum;
    reg [2:0]  adim;
    reg [47:0] komut_tampon;
    reg [2:0]  komut_i;
    reg [2:0]  ek_kalan;
    reg [7:0]  yanit;
    reg [23:0] sayac;
    reg [15:0] acmd_deneme;
    reg [3:0]  isinma_kalan;
    reg        veri_fazi;
    reg [8:0]  bayt_indeksi;        // ic sayac: blok icindeki bayt sirasi

    always @(posedge clk) begin
        if (rst) begin
            durum        <= S_GUC;
            adim         <= A_CMD0;
            sd_cs_n      <= 1'b1;
            yavas_kip    <= 1'b1;
            mesgul       <= 1'b1;
            kart_hazir   <= 1'b0;
            hata         <= 1'b0;
            bayt_gecerli <= 1'b0;
            bayt         <= 8'd0;
            bayt_indeksi <= 9'd0;
            bayt_bas     <= 1'b0;
            bayt_veri    <= 8'hFF;
            sayac        <= 24'd0;
            acmd_deneme  <= 16'd0;
            isinma_kalan <= 4'd10;
            komut_i      <= 3'd0;
            ek_kalan     <= 3'd0;
            yanit        <= 8'hFF;
            veri_fazi    <= 1'b0;
            komut_tampon <= 48'd0;
        end else begin
            bayt_bas     <= 1'b0;
            bayt_gecerli <= 1'b0;

            case (durum)
                // Guc acilisi: kart ic devresini toparlasin diye beklenir.
                S_GUC: begin
                    if (sayac >= 24'd2000) begin
                        sayac   <= 24'd0;
                        durum   <= S_ISINMA;
                        sd_cs_n <= 1'b1;
                    end else begin
                        sayac <= sayac + 24'd1;
                    end
                end

                // CS yuksekken 10 bayt (80 saat): kart SPI'yi burada tanir.
                S_ISINMA: begin
                    if (!bayt_calisiyor && !bayt_bas && !bayt_bitti) begin
                        if (isinma_kalan == 4'd0) begin
                            sd_cs_n      <= 1'b0;
                            durum        <= S_KOMUT;
                            komut_tampon <= {2'b01, 6'd0, 32'd0, 8'h95};   // CMD0
                            komut_i      <= 3'd0;
                        end else begin
                            bayt_veri <= 8'hFF;
                            bayt_bas  <= 1'b1;
                        end
                    end
                    if (bayt_bitti) isinma_kalan <= isinma_kalan - 4'd1;
                end

                // Komut tamponundaki 6 bayti sirayla gonder.
                S_KOMUT: begin
                    if (!bayt_calisiyor && !bayt_bas && !bayt_bitti) begin
                        bayt_veri <= komut_tampon[47:40];
                        bayt_bas  <= 1'b1;
                    end
                    if (bayt_bitti) begin
                        komut_tampon <= {komut_tampon[39:0], 8'hFF};
                        if (komut_i >= 3'd5) begin
                            durum <= S_YANIT;
                            sayac <= 24'd0;
                        end else begin
                            komut_i <= komut_i + 3'd1;
                        end
                    end
                end

                // R1 gelene kadar 0xFF sur: kart mesgulken hatti 1 tutar.
                S_YANIT: begin
                    if (!bayt_calisiyor && !bayt_bas && !bayt_bitti) begin
                        bayt_veri <= 8'hFF;
                        bayt_bas  <= 1'b1;
                    end
                    if (bayt_bitti) begin
                        if (rx_bayt[7] == 1'b0) begin
                            yanit <= rx_bayt;
                            sayac <= 24'd0;
                            if (ek_kalan != 3'd0)   durum <= S_EK;
                            else if (veri_fazi)     durum <= (rx_bayt == 8'h00) ? S_JETON : S_HATA;
                            else                    durum <= S_ADIM;
                        end else if (sayac >= ZAMAN_ASIMI) begin
                            durum <= S_HATA;
                        end else begin
                            sayac <= sayac + 24'd1;
                        end
                    end
                end

                // R3/R7'nin kalan 4 bayti: icerigi kullanilmiyor, yutuluyor.
                S_EK: begin
                    if (!bayt_calisiyor && !bayt_bas && !bayt_bitti) begin
                        bayt_veri <= 8'hFF;
                        bayt_bas  <= 1'b1;
                    end
                    if (bayt_bitti) begin
                        if (ek_kalan <= 3'd1) begin
                            ek_kalan <= 3'd0;
                            durum    <= S_ADIM;
                        end else begin
                            ek_kalan <= ek_kalan - 3'd1;
                        end
                    end
                end

                // Ilklendirme zincirinde bir sonraki adim.
                S_ADIM: begin
                    case (adim)
                        A_CMD0: begin
                            // 0x01 = bosta kipi. Baskasi kart yok demektir.
                            if (yanit == 8'h01) begin
                                adim         <= A_CMD8;
                                durum        <= S_KOMUT;
                                // CMD8: 2.7-3.6 V, kontrol deseni 0xAA.
                                komut_tampon <= {2'b01, 6'd8, 32'h0000_01AA, 8'h87};
                                komut_i      <= 3'd0;
                                ek_kalan     <= 3'd4;
                            end else begin
                                durum <= S_HATA;
                            end
                        end
                        A_CMD8: begin
                            // Surum 1 kartlar 0x05 (gecersiz komut) doner;
                            // kabul edilir, HCS biti yine de denenir.
                            adim         <= A_CMD55;
                            durum        <= S_KOMUT;
                            komut_tampon <= {2'b01, 6'd55, 32'd0, 8'h65};
                            komut_i      <= 3'd0;
                        end
                        A_CMD55: begin
                            adim         <= A_ACMD41;
                            durum        <= S_KOMUT;
                            komut_tampon <= {2'b01, 6'd41, 32'h4000_0000, 8'h77};  // HCS
                            komut_i      <= 3'd0;
                        end
                        A_ACMD41: begin
                            if (yanit == 8'h00) begin
                                adim       <= A_TAMAM;
                                yavas_kip  <= 1'b0;      // tam hiza cikilir
                                kart_hazir <= 1'b1;
                                durum      <= S_BITIS;
                            end else if (acmd_deneme >= 16'd20000) begin
                                durum <= S_HATA;
                            end else begin
                                acmd_deneme  <= acmd_deneme + 16'd1;
                                adim         <= A_CMD55;
                                durum        <= S_KOMUT;
                                komut_tampon <= {2'b01, 6'd55, 32'd0, 8'h65};
                                komut_i      <= 3'd0;
                            end
                        end
                        default: durum <= S_HAZIR;
                    endcase
                end

                S_HAZIR: begin
                    mesgul <= 1'b0;
                    if (oku_istek) begin
                        mesgul       <= 1'b1;
                        veri_fazi    <= 1'b1;
                        sd_cs_n      <= 1'b0;
                        durum        <= S_KOMUT;
                        komut_tampon <= {2'b01, 6'd17, blok_adresi, 8'hFF};
                        komut_i      <= 3'd0;
                    end
                end

                // Veri jetonu 0xFE. Oncesinde kart 0xFF ile oyalayabilir.
                S_JETON: begin
                    if (!bayt_calisiyor && !bayt_bas && !bayt_bitti) begin
                        bayt_veri <= 8'hFF;
                        bayt_bas  <= 1'b1;
                    end
                    if (bayt_bitti) begin
                        if (rx_bayt == 8'hFE) begin
                            durum        <= S_VERI;
                            bayt_indeksi <= 9'd0;
                            sayac        <= 24'd0;
                        end else if (rx_bayt != 8'hFF) begin
                            durum <= S_HATA;         // hata jetonu
                        end else if (sayac >= ZAMAN_ASIMI) begin
                            durum <= S_HATA;
                        end else begin
                            sayac <= sayac + 24'd1;
                        end
                    end
                end

                // 512 bayt veri. `duraklat` yuksekken yeni bayt baslatilmaz.
                S_VERI: begin
                    if (!bayt_calisiyor && !bayt_bas && !bayt_bitti && !duraklat) begin
                        bayt_veri <= 8'hFF;
                        bayt_bas  <= 1'b1;
                    end
                    if (bayt_bitti) begin
                        bayt         <= rx_bayt;
                        bayt_gecerli <= 1'b1;
                        if (bayt_indeksi == 9'd511) begin
                            durum    <= S_CRC;
                            ek_kalan <= 3'd2;
                        end else begin
                            bayt_indeksi <= bayt_indeksi + 9'd1;
                        end
                    end
                end

                S_CRC: begin
                    if (!bayt_calisiyor && !bayt_bas && !bayt_bitti) begin
                        bayt_veri <= 8'hFF;
                        bayt_bas  <= 1'b1;
                    end
                    if (bayt_bitti) begin
                        if (ek_kalan <= 3'd1) begin
                            ek_kalan  <= 3'd0;
                            veri_fazi <= 1'b0;
                            durum     <= S_BITIS;
                        end else begin
                            ek_kalan <= ek_kalan - 3'd1;
                        end
                    end
                end

                // Islem sonu: CS yukselir ve kartin hatti birakmasi icin bir
                // bayt daha saat verilir.
                S_BITIS: begin
                    sd_cs_n <= 1'b1;
                    if (!bayt_calisiyor && !bayt_bas && !bayt_bitti) begin
                        bayt_veri <= 8'hFF;
                        bayt_bas  <= 1'b1;
                    end
                    if (bayt_bitti) begin
                        durum  <= S_HAZIR;
                        mesgul <= 1'b0;
                    end
                end

                default: begin                      // S_HATA
                    hata       <= 1'b1;
                    mesgul     <= 1'b0;
                    kart_hazir <= 1'b0;
                    sd_cs_n    <= 1'b1;
                end
            endcase
        end
    end

endmodule

`default_nettype wire
