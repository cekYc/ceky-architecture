// ceky31.v -- Tang Nano ust modulu: cekirdek + bellek + UART.
//
// Program goruntusu sentez aninda bellege gomulur (`$readmemh`); Gowin EDA
// bunu BRAM ilk degeri olarak isler.
//
// Diskten onyukleme de mumkundur: `GIRIS` parametresi maske ROM'un tabanina
// (0x4000_FF80) kurulursa makine SD karttan acilir ve gomulu goruntuye hic
// bakmaz. Bu durumda `bellek.v` icindeki `rom` dizisinin dolu olmasi gerekir
// -- sentezde gomulur, simulasyonda testbench yukler.
//
// KOD ALANI 32768 SOZCUK
//
// `KOD_BITI_SAY` 14 iken kod bolgesi 16384 sozcuktu ve masaustunun kod
// haritasinin **ustu disarida kaliyordu**:
//
//   0x0000  masaustu cekirdegi (15224 sozcuk)
//   0x4000  diskten gelen konuklar     <- 16384: sinirin tam ustunde
//   0x5000  mikro-derleyicinin canli kodu (20480)
//   0xFF80  maske ROM (ayri kod cozucu, sinir denetiminden once suzulur)
//
// Yani `kos <AD>` ile yuklenen bir konuk ya da duzenleyicinin urettigi canli
// kod, RTL'de daha ilk erisimde aralik disi tuzagi uretirdi. Oykunucu bunu
// gormuyordu cunku orada kod bolgesi 65536 sozcuk (`VARSAYILAN_KOD_BOYU`).
// 15 bit ikisini de icine aliyor ve iki gerceklem ayni haritayi tasiyor.
//
// Maske ROM'un yeri degismedi: 0x4000_FF80 kod alaninin disinda kalir ama
// `rom_mu` kod cozucude sinir denetiminden **once** gelir, dolayisiyla ROM
// her iki boyda da okunur. Adresi oykunucudaki `ROM_TABANI` ile ortak
// oldugundan tasinamaz da.
//
// UART geri baski: konsol yazmasi seri verici mesgulken cekirdek duraklatilir.
// Oykunucuda KONSOL_YAZ her zaman aninda biter; RTL'de bitmez, bu yuzden
// duraklatma agina bir kaynak daha eklenir. Sonuc yine bit-tam ayni kalir,
// yalnizca cevrim sayisi buyur.

`default_nettype none

module ceky31 #(
    parameter        SAAT_HZ   = 27_000_000,
    parameter        BAUD      = 115_200,
    parameter [30:0] GIRIS     = 31'h4000_0000,
    parameter        VERI_BITI = 17,
    parameter        KOD_BITI_SAY = 15,   // 32768 sozcuk (bkz. baslik)
    parameter        BEKLEME   = 0,
    parameter        DISK_SEKTOR_SAYISI = 512
) (
    input  wire clk,
    input  wire rst_n,
    output wire uart_tx_pin,
    output wire [1:0] led,         // [0] calisiyor, [1] tuzak

    // --- Girdi aygitlari -----------------------------------------------------
    // Kart uzerinde bir klavye/fare denetleyicisi yok; bu hatlar disaridan
    // (PS/2 ya da USB kopruleri, ya da simulasyonda testbench) surulur.
    input  wire        klavye_bas,
    input  wire [6:0]  klavye_glif,
    input  wire [15:0] fare_x_i,
    input  wire [15:0] fare_y_i,
    input  wire [1:0]  fare_dugme_i,

    // --- SD kart (SPI kipi) --------------------------------------------------
    output wire        sd_cs_n,
    output wire        sd_sck,
    output wire        sd_mosi,
    input  wire        sd_miso
);

    wire rst = ~rst_n;

    wire        b_istek, b_yaz, b_getir;
    wire [30:0] b_adres, b_yaz_veri, b_oku_veri;
    wire        b_hazir;
    wire [2:0]  b_hata;

    wire        calisiyor, tuzak;
    wire [30:0] sk, dongu, sayac_dokulme, sayac_dolma;
    wire [3:0]  derinlik, tuzak_kod;

    wire        uart_yaz;
    wire [7:0]  uart_veri;
    wire        uart_hazir;
    wire        cikis_istek;
    wire [30:0] cikis_kodu;
    wire        sayac_komut_sifirla;

    // --- Kesme birimi -------------------------------------------------------
    wire        irq0_istek, irq0_onay, tam_tahliye_izni;
    wire        baglam_kaydet, baglam_yukle, komut_bitti;
    wire [30:0] baglam_tcb, kesme_sk_disari, kesme_bayrak_disari;
    wire [30:0] tuzak_sk_disari;

    // SAYAC_KOMUT bir kronometredir: yazmak tabani simdiki komut sayisina kurar.
    reg [30:0] sayac_tabani;
    always @(posedge clk) begin
        if (rst) sayac_tabani <= 31'd0;
        else if (sayac_komut_sifirla) sayac_tabani <= dongu;
    end
    wire [30:0] sayac_komut = dongu - sayac_tabani;

    // --- Disk -----------------------------------------------------------------
    wire        disk_yaz;
    wire [30:0] disk_adres, disk_veri;
    wire [30:0] reg_sektor, reg_hedef, reg_durum, reg_kapasite;
    wire        dma_istek, dma_yaz_mi, dma_hazir, dma_hata;
    wire [30:0] dma_adres, dma_veri;
    wire        sd_oku_istek, sd_duraklat;
    wire [31:0] sd_blok;
    wire        sd_mesgul, sd_kart_hazir, sd_hata, sd_bayt_gecerli;
    wire [7:0]  sd_bayt;

    // UART mesgulken bellek "hazir" demez: cekirdek duraklar.
    wire uart_bekletiyor = uart_yaz && !uart_hazir;
    wire b_hazir_kapili  = b_hazir && !uart_bekletiyor;

    cekirdek #(.SIFIRLAMA_SK(GIRIS)) u_cekirdek (
        .clk(clk), .rst(rst),
        .b_istek(b_istek), .b_yaz(b_yaz), .b_getir(b_getir),
        .b_adres(b_adres), .b_yaz_veri(b_yaz_veri),
        .b_oku_veri(b_oku_veri), .b_hazir(b_hazir_kapili), .b_hata(b_hata),
        .dur_istegi(cikis_istek),
        .irq0_istek(irq0_istek), .tam_tahliye_izni(tam_tahliye_izni),
        .baglam_kaydet_istek(baglam_kaydet), .baglam_yukle_istek(baglam_yukle),
        .baglam_tcb(baglam_tcb), .irq0_onay(irq0_onay),
        .komut_bitti(komut_bitti), .kesme_sayaci(),
        .kesme_sk_disari(kesme_sk_disari),
        .kesme_bayrak_disari(kesme_bayrak_disari),
        .tuzak_sk(tuzak_sk_disari),
        .calisiyor(calisiyor), .sk(sk), .dongu(dongu),
        .sayac_dokulme(sayac_dokulme), .sayac_dolma(sayac_dolma),
        .derinlik(derinlik), .tuzak_kod(tuzak_kod), .tuzak(tuzak)
    );

    bellek #(
        .VERI_BITI(VERI_BITI), .KOD_BITI_SAY(KOD_BITI_SAY), .BEKLEME(BEKLEME)
    ) u_bellek (
        .clk(clk), .rst(rst),
        .istek(b_istek), .yaz(b_yaz), .getir(b_getir),
        .adres(b_adres), .yaz_veri(b_yaz_veri),
        .oku_veri(b_oku_veri), .hazir(b_hazir), .hata(b_hata),
        .uart_yaz(uart_yaz), .uart_veri(uart_veri),
        .cikis_istek(cikis_istek), .cikis_kodu(cikis_kodu),
        .sayac_komut(sayac_komut),
        .sayac_dokulme(sayac_dokulme), .sayac_dolma(sayac_dolma),
        .sayac_komut_sifirla(sayac_komut_sifirla),
        .komut_bitti(komut_bitti), .irq0_onay(irq0_onay),
        .irq0_istek(irq0_istek), .tam_tahliye_izni(tam_tahliye_izni),
        .baglam_kaydet(baglam_kaydet), .baglam_yukle(baglam_yukle),
        .baglam_tcb(baglam_tcb),
        .kesme_sk(kesme_sk_disari), .kesme_bayrak(kesme_bayrak_disari),
        .tuzak_sk(tuzak_sk_disari),
        .klavye_bas(klavye_bas), .klavye_glif(klavye_glif),
        .fare_x_i(fare_x_i), .fare_y_i(fare_y_i), .fare_dugme_i(fare_dugme_i),
        .disk_yaz(disk_yaz), .disk_adres(disk_adres), .disk_veri(disk_veri),
        .disk_sektor(reg_sektor), .disk_hedef(reg_hedef),
        .disk_durum(reg_durum), .disk_kapasite(reg_kapasite),
        .dma_istek(dma_istek), .dma_yaz_mi(dma_yaz_mi),
        .dma_adres(dma_adres), .dma_veri(dma_veri),
        .dma_hazir(dma_hazir), .dma_hata(dma_hata)
    );

    disk_denetleyici #(.KAPASITE(DISK_SEKTOR_SAYISI)) u_disk (
        .clk(clk), .rst(rst),
        .mmio_yaz(disk_yaz), .mmio_adres(disk_adres), .mmio_veri(disk_veri),
        .reg_sektor(reg_sektor), .reg_hedef(reg_hedef),
        .reg_durum(reg_durum), .reg_kapasite(reg_kapasite),
        .dma_istek(dma_istek), .dma_yaz_mi(dma_yaz_mi),
        .dma_adres(dma_adres), .dma_veri(dma_veri),
        .dma_hazir(dma_hazir), .dma_hata(dma_hata),
        .sd_oku_istek(sd_oku_istek), .sd_blok(sd_blok),
        .sd_duraklat(sd_duraklat),
        .sd_mesgul(sd_mesgul), .sd_kart_hazir(sd_kart_hazir), .sd_hata(sd_hata),
        .sd_bayt_gecerli(sd_bayt_gecerli), .sd_bayt(sd_bayt)
    );

    // Bolenler SAAT_HZ'den turetilir: ilklendirme 400 kHz'in altinda kalmali,
    // sonrasinda saat serbest. `+ 1` yukari yuvarlar -- asagi yuvarlamak
    // sinirin ustune cikardi.
    sd_spi #(
        .BOLEN_YAVAS(SAAT_HZ / 800_000 + 1),
        .BOLEN_HIZLI(SAAT_HZ / 27_000_000 + 1)
    ) u_spi (
        .clk(clk), .rst(rst),
        .oku_istek(sd_oku_istek), .blok_adresi(sd_blok), .duraklat(sd_duraklat),
        .mesgul(sd_mesgul), .kart_hazir(sd_kart_hazir), .hata(sd_hata),
        .bayt_gecerli(sd_bayt_gecerli), .bayt(sd_bayt),
        .sd_cs_n(sd_cs_n), .sd_sck(sd_sck), .sd_mosi(sd_mosi), .sd_miso(sd_miso)
    );

    uart_tx #(.BOLEN(SAAT_HZ / BAUD)) u_uart (
        .clk(clk), .rst(rst),
        .yaz(uart_yaz && uart_hazir), .veri(uart_veri),
        .tx(uart_tx_pin), .hazir(uart_hazir)
    );

    assign led = {tuzak, calisiyor};

endmodule

`default_nettype wire
