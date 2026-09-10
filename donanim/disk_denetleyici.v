// disk_denetleyici.v -- CekyFS sektoru ile SD blogu arasindaki koprü.
//
// MMIO YAZMACLARI (bellek.v bunlari buraya yonlendirir)
//
//   0xFE10 DISK_SEKTOR      hedef CekyFS sektoru (LBA)
//   0xFE11 DISK_RAM_HEDEF   aktarimin varacagi @data adresi
//   0xFE12 DISK_KOMUT       1 = oku, 2 = yaz
//   0xFE13 DISK_DURUM       0 bosta, 1 mesgul, 2 hata
//   0xFE14 DISK_KAPASITE    sektor sayisi; kart hazir degilse 0
//
// SEKTOR ESLEME
//
// 1 CekyFS sektoru 64 sozcuk = 256 bayttir; SDHC karti 512 baytlik bloklarla
// adresler. Bir fiziksel blok tam iki sektor tasir:
//
//   SD_blok = LBA >> 1        yarim = LBA & 1   (0 -> ilk 256, 1 -> son 256)
//
// Blogun tamami okunur, istenmeyen yarisi atilir. SD kartta kismi blok okuma
// yoktur; CMD17 daima 512 bayt getirir.
//
// SOZCUK COZME
//
// Imaj dosyasinda her sozcuk 4 baytlik kucuk uclu bir tam sayidir ve en ust
// bit sifirdir (31-bit kelime). Baytlar dusukten yukseğe geldigi icin sozcuk
// bir kaydirma yazmacinda ustten doldurulur; dorduncu bayt geldiginde deger
// tamamlanir ve 31 bite kirpilir. Kirpma oykunucudeki `imajdan` ile ayni
// islemdir (`& 0x7FFF_FFFF`).
//
// GERI BASKI
//
// Sozcuk tamamlaninca `dma_istek` kalkar ve `dma_hazir` gelene kadar yuksek
// kalir. O sure boyunca `sd_duraklat` da yuksektir: SPI hatti bayt sinirinda
// dondurulur, cunku SD karta "biraz bekle" demenin baska yolu yoktur ve bayt
// kaybetmek sektoru bozardi. Cekirdek ile DMA ayni bellek portunu paylastigi
// icin bu bekleme normalde bir kac cevrimdir.
//
// ISTEK NE ZAMAN VERILIR
//
// `sd_spi.v` `oku_istek`i yalnizca bosta durumundayken dinler; baska bir anda
// gelen darbe kaybolur. Ilklendirme biter bitmez komut veren bir yazilim tam
// buna denk gelir: `kart_hazir` SPI daha kapanis baytini gonderirken kalkar.
// Bu yuzden komut burada bir **bekleyen istege** cevrilir ve hat bosaldiginda
// verilir. Ayni mekanizma "komut mesgulken geldi" durumunu da tasir.
//
// HANGI BAYT HANGI AKTARIMIN
//
// Aktarim yarida kesilirse (DMA korumaya takildi, SPI hata verdi) SD karti
// bunu bilmez: blogun kalan baytlarini gondermeye devam eder. `aktif` bayragi
// olmasa o baytlar bir sonraki komutun sayaclarina akar ve sektoru kaydirirdi.
// Bayraga yalnizca istek verildiginde kurulur, aktarim bitince ya da hata
// aninda dusurulur; disarida kalan baytlar sessizce atilir.
//
// ACILISTA KART HAZIR DEGILDIR
//
// Oykunucude disk `ceky baslat` aninda takilidir ve `DISK_KAPASITE` ilk
// komuttan itibaren dogru sayiyi verir. Silikonda kart ~44 000 cevrim suren
// bir el sikismasindan geciyor; islemci o sirada coktan kosuyor. Kapasiteyi o
// pencerede 0 okuyan maske ROM "disk yok" der ve durur.
//
// Cozum yalan soylemek degil, dogruyu soylemek: ilklendirme suren bir aygit
// **mesguldur**. `DISK_DURUM` bu pencerede 1 doner, dolayisiyla ROM'un zaten
// sahip oldugu yoklama kalibi kartin hazir olmasini da bekler. Kart gercekten
// yoksa SPI zaman asimina girer, `sd_hata` kalkar, durum MESGUL olmaktan
// cikar ve kapasite 0 okunur -- ROM DISK_YOK dalina gider.
//
// MESGUL BITININ ANLAMI
//
// Oykunucude aktarim komutun icinde biter ve `DISK_DURUM` hicbir zaman 1
// gozlenmez. Silikonda oyle degil: bir sektor ~8500 cevrim surer. `MESGUL`
// yalnizca son sozcuk RAM'e yazildiginda **ve** SPI islemi (CRC + CS) bittiginde
// duser -- yani 0 okumak "bir sonraki komut verilebilir" demektir.
//
// SINIRLAR
//
//   * Yazma (DISK_KOMUT = 2) yoktur: CMD24 uygulanmadi, komut DISK_HATA doner.
//   * Kapasite karttan (CMD9/CSD) okunmaz, `KAPASITE` parametresidir. Maske
//     ROM'u bu yazmaca yalnizca "disk var mi" diye bakar.
//   * DMA yazmasi korumaya takilirsa (maske ROM, MMIO penceresi, aralik disi)
//     aktarim DISK_HATA ile biter. Oykunucu ayni durumda CPU'yu tuzaga
//     dusurur; DMA motorunun cekirdege hata hatti yoktur.

`default_nettype none

module disk_denetleyici #(
    parameter KAPASITE = 512          // sektor sayisi (CekyFS sektoru)
) (
    input  wire        clk,
    input  wire        rst,

    // --- MMIO (bellek.v) -----------------------------------------------------
    input  wire        mmio_yaz,      // bir cevrim
    input  wire [30:0] mmio_adres,
    input  wire [30:0] mmio_veri,
    output wire [30:0] reg_sektor,
    output wire [30:0] reg_hedef,
    output wire [30:0] reg_durum,
    output wire [30:0] reg_kapasite,

    // --- DMA (bellek.v) ------------------------------------------------------
    output reg         dma_istek,
    output wire        dma_yaz_mi,
    output reg  [30:0] dma_adres,
    output reg  [30:0] dma_veri,
    input  wire        dma_hazir,     // bir cevrim: yazma yapildi
    input  wire        dma_hata,      // yazma korumaya takildi

    // --- SPI -----------------------------------------------------------------
    output reg         sd_oku_istek,
    output reg  [31:0] sd_blok,
    output wire        sd_duraklat,
    input  wire        sd_mesgul,
    input  wire        sd_kart_hazir,
    input  wire        sd_hata,
    input  wire        sd_bayt_gecerli,
    input  wire [7:0]  sd_bayt
);

    localparam A_SEKTOR   = 31'h0000_FE10;
    localparam A_HEDEF    = 31'h0000_FE11;
    localparam A_KOMUT    = 31'h0000_FE12;

    localparam DURUM_BOSTA  = 31'd0;
    localparam DURUM_MESGUL = 31'd1;
    localparam DURUM_HATA   = 31'd2;

    localparam KOMUT_OKU = 31'd1;

    reg [30:0] d_sektor, d_hedef, d_durum;
    reg [31:0] sozcuk;
    reg [8:0]  bayt_no;              // 0..511, blok icindeki sira
    reg [1:0]  bayt_i;               // sozcuk icindeki bayt
    reg [6:0]  sozcuk_i;             // 0..64
    reg        yarim;
    reg        aktarim_bitti;
    reg        oku_bekliyor;      // komut alindi, SPI hattinin bosalmasi bekleniyor
    reg        aktif;             // gelen baytlar bu aktarima ait mi

    assign reg_sektor   = d_sektor;
    assign reg_hedef    = d_hedef;
    // Ilklendirme bitene kadar aygit mesguldur (bkz. baslik).
    assign reg_durum    = (!sd_kart_hazir && !sd_hata) ? DURUM_MESGUL : d_durum;
    assign reg_kapasite = sd_kart_hazir ? KAPASITE[30:0] : 31'd0;
    assign dma_yaz_mi   = 1'b1;                    // DMA yalnizca yazar
    assign sd_duraklat  = dma_istek;

    // Bu bayt istenen yarimda mi.
    wire kabul = (bayt_no[8] == yarim);
    // Sozcugun tamamlanan hali: gelen bayt en ust siraya girer (kucuk uclu).
    wire [31:0] tam_sozcuk = {sd_bayt, sozcuk[31:8]};

    always @(posedge clk) begin
        if (rst) begin
            d_sektor      <= 31'd0;
            d_hedef       <= 31'd0;
            d_durum       <= DURUM_BOSTA;
            dma_istek     <= 1'b0;
            dma_adres     <= 31'd0;
            dma_veri      <= 31'd0;
            sd_oku_istek  <= 1'b0;
            sd_blok       <= 32'd0;
            sozcuk        <= 32'd0;
            bayt_no       <= 9'd0;
            bayt_i        <= 2'd0;
            sozcuk_i      <= 7'd0;
            yarim         <= 1'b0;
            aktarim_bitti <= 1'b0;
            oku_bekliyor  <= 1'b0;
            aktif         <= 1'b0;
        end else begin
            sd_oku_istek <= 1'b0;

            // --- MMIO yazmalari ---------------------------------------------
            if (mmio_yaz) begin
                case (mmio_adres)
                    A_SEKTOR: d_sektor <= mmio_veri;
                    A_HEDEF:  d_hedef  <= mmio_veri;
                    A_KOMUT: begin
                        // Mesgulken gelen komut sessizce yutulmaz: yazilim
                        // MESGUL'u yoklamak zorunda oldugunu boyle ogrenir.
                        if (d_durum == DURUM_MESGUL) begin
                            d_durum <= DURUM_HATA;
                        end else if (mmio_veri != KOMUT_OKU) begin
                            d_durum <= DURUM_HATA;      // yazma uygulanmadi
                        end else if (!sd_kart_hazir || sd_hata) begin
                            d_durum <= DURUM_HATA;
                        end else if (d_sektor >= KAPASITE) begin
                            d_durum <= DURUM_HATA;
                        end else begin
                            d_durum       <= DURUM_MESGUL;
                            sd_blok       <= {1'b0, d_sektor[30:1]};
                            yarim         <= d_sektor[0];
                            oku_bekliyor  <= 1'b1;
                            bayt_no       <= 9'd0;
                            bayt_i        <= 2'd0;
                            sozcuk_i      <= 7'd0;
                            sozcuk        <= 32'd0;
                            aktarim_bitti <= 1'b0;
                        end
                    end
                    default: ;
                endcase
            end

            // Hat bosaldiginda bekleyen istek verilir.
            if (oku_bekliyor && !sd_mesgul) begin
                oku_bekliyor <= 1'b0;
                sd_oku_istek <= 1'b1;
                aktif        <= 1'b1;
            end

            // --- DMA el sikismasi -------------------------------------------
            if (dma_istek && dma_hazir) begin
                dma_istek <= 1'b0;
                if (dma_hata) begin
                    d_durum <= DURUM_HATA;
                    aktif   <= 1'b0;      // kalan baytlar bu aktarima ait degil
                end
            end

            // --- Gelen baytlar ----------------------------------------------
            if (sd_bayt_gecerli && aktif) begin
                bayt_no <= bayt_no + 9'd1;
                if (kabul) begin
                    sozcuk <= tam_sozcuk;
                    if (bayt_i == 2'd3) begin
                        bayt_i    <= 2'd0;
                        sozcuk_i  <= sozcuk_i + 7'd1;
                        dma_istek <= 1'b1;
                        dma_adres <= d_hedef + {24'd0, sozcuk_i};
                        dma_veri  <= tam_sozcuk[30:0];   // 31 bite kirpilir
                        if (sozcuk_i == 7'd63) begin
                            aktarim_bitti <= 1'b1;
                            aktif         <= 1'b0;
                        end
                    end else begin
                        bayt_i <= bayt_i + 2'd1;
                    end
                end
            end

            // SPI islemi bitmeden MESGUL dusurulmez: 0 okumak "yeni komut
            // verilebilir" demek olmali.
            if (aktarim_bitti && !dma_istek && !sd_mesgul && !oku_bekliyor) begin
                aktarim_bitti <= 1'b0;
                if (d_durum == DURUM_MESGUL) d_durum <= DURUM_BOSTA;
            end

            // SPI kendini hata durumuna atarsa aktarim tamamlanmaz.
            if (sd_hata && d_durum == DURUM_MESGUL) begin
                d_durum <= DURUM_HATA;
                aktif   <= 1'b0;
            end
        end
    end

endmodule

`default_nettype wire
