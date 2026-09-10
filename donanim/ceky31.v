// ceky31.v -- Tang Nano ust modulu: cekirdek + bellek + UART.
//
// Program goruntusu sentez aninda bellege gomulur (`$readmemh`); Gowin EDA
// bunu BRAM ilk degeri olarak isler. Diskten onyukleme (maske ROM + DMA)
// bu surumde yoktur -- disk denetleyicisi henuz RTL'e tasinmadi, bu yuzden
// SIFIRLAMA_SK dogrudan programin girisini gosterir.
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
    parameter        KOD_BITI_SAY = 14,
    parameter        BEKLEME   = 0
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
    input  wire [1:0]  fare_dugme_i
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

    // SAYAC_KOMUT bir kronometredir: yazmak tabani simdiki komut sayisina kurar.
    reg [30:0] sayac_tabani;
    always @(posedge clk) begin
        if (rst) sayac_tabani <= 31'd0;
        else if (sayac_komut_sifirla) sayac_tabani <= dongu;
    end
    wire [30:0] sayac_komut = dongu - sayac_tabani;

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
        .klavye_bas(klavye_bas), .klavye_glif(klavye_glif),
        .fare_x_i(fare_x_i), .fare_y_i(fare_y_i), .fare_dugme_i(fare_dugme_i)
    );

    uart_tx #(.BOLEN(SAAT_HZ / BAUD)) u_uart (
        .clk(clk), .rst(rst),
        .yaz(uart_yaz && uart_hazir), .veri(uart_veri),
        .tx(uart_tx_pin), .hazir(uart_hazir)
    );

    assign led = {tuzak, calisiyor};

endmodule

`default_nettype wire
