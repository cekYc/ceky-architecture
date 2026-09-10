// coklu_gorev_tb.v -- kesme biriminin pin seviyesinde dogrulanmasi.
//
// `cekirdek_tb.v` cikti esitligini sinar: RTL ile oykunucu ayni komutlari
// yurutup ayni bayti mi basiyor. Bu testbench farkli bir soru sorar:
// **dogru sonuca dogru yoldan mi varildi?** Cunku bir cizelgeleyici, kesme
// hic gonderilmeden de tesadufen dogru ciktiyi uretebilirdi.
//
// Sinanan olgular:
//   1. IRQ0 gonderimi gerceklesti ve sayisi altin modelinkiyle ayni.
//   2. Gonderimde vektor 16 hucresi **dolayli** okundu (adres pininde 16).
//   3. Tahliye edilen her gonderimde kesme yordami derinlik 0'da uyandi.
//   4. Kesme cercevesi kesilen gorevin kod adresini tasidi (0xFE0E).
//   5. BAGLAM_KAYDET ve BAGLAM_YUKLE gercekten kullanildi.
//   6. Vektor 5 (gorev bitisi) iki kez tetiklendi -- iki gorev de bitti.
//   7. UART'tan A ve B glifleri ic ice akti (on alimin gozle gorulur izi).
//
//   iverilog -g2012 -o x pencere.v alu.v bolucu.v cekirdek.v bellek.v \
//       tb/coklu_gorev_tb.v && vvp x

`timescale 1ns / 1ps
`default_nettype none

module coklu_gorev_tb;

    // Altin modelden gelen beklentiler (bkz. tb/coklu_gorev_beklenen.txt).
    localparam integer BEKLENEN_KOMUT    = 174476;
    localparam integer BEKLENEN_GONDERIM = 71;   // 174547 adim - 174476 komut
    localparam integer BEKLENEN_UART     = 141;

    reg clk = 0, rst = 1;

    wire        b_istek, b_yaz, b_getir;
    wire [30:0] b_adres, b_yaz_veri, b_oku_veri;
    wire        b_hazir;
    wire [2:0]  b_hata;

    wire        calisiyor, tuzak;
    wire [30:0] sk, dongu, sayac_dokulme, sayac_dolma;
    wire [3:0]  derinlik, tuzak_kod;

    wire        irq0_istek, irq0_onay, tam_tahliye_izni;
    wire        baglam_kaydet, baglam_yukle, komut_bitti;
    wire [30:0] baglam_tcb, kesme_sk_disari, kesme_bayrak_disari, kesme_sayaci;
    wire [30:0] tuzak_sk_disari;

    wire        uart_yaz;
    wire [7:0]  uart_veri;
    wire        cikis_istek;
    wire [30:0] cikis_kodu;
    wire        sayac_komut_sifirla;

    reg  [30:0] sayac_komut_tabani = 0;
    wire [30:0] sayac_komut = dongu - sayac_komut_tabani;

    cekirdek #(.SIFIRLAMA_SK(31'h4000_0000)) u_cek (
        .clk(clk), .rst(rst),
        .b_istek(b_istek), .b_yaz(b_yaz), .b_getir(b_getir),
        .b_adres(b_adres), .b_yaz_veri(b_yaz_veri),
        .b_oku_veri(b_oku_veri), .b_hazir(b_hazir), .b_hata(b_hata),
        .dur_istegi(cikis_istek),
        .irq0_istek(irq0_istek), .tam_tahliye_izni(tam_tahliye_izni),
        .baglam_kaydet_istek(baglam_kaydet), .baglam_yukle_istek(baglam_yukle),
        .baglam_tcb(baglam_tcb), .irq0_onay(irq0_onay),
        .komut_bitti(komut_bitti), .kesme_sayaci(kesme_sayaci),
        .kesme_sk_disari(kesme_sk_disari),
        .kesme_bayrak_disari(kesme_bayrak_disari),
        .tuzak_sk(tuzak_sk_disari),
        .calisiyor(calisiyor), .sk(sk), .dongu(dongu),
        .sayac_dokulme(sayac_dokulme), .sayac_dolma(sayac_dolma),
        .derinlik(derinlik), .tuzak_kod(tuzak_kod), .tuzak(tuzak)
    );

    bellek #(.VERI_BITI(17), .KOD_BITI_SAY(16), .BEKLEME(0)) u_bel (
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
        .klavye_bas(1'b0), .klavye_glif(7'd0),
        .fare_x_i(16'd0), .fare_y_i(16'd0), .fare_dugme_i(2'd0),
        // Disk denetleyicisi bu testte yok: yazmaclar 0 okunur, DMA hic istek
        // vermez. Oykunucuda disk takili degilken gorulen durum budur.
        .disk_yaz(), .disk_adres(), .disk_veri(),
        .disk_sektor(31'd0), .disk_hedef(31'd0),
        .disk_durum(31'd0), .disk_kapasite(31'd0),
        .dma_istek(1'b0), .dma_yaz_mi(1'b0),
        .dma_adres(31'd0), .dma_veri(31'd0),
        .dma_hazir(), .dma_hata()
    );

    always #5 clk = ~clk;

    // --- Gozlemciler ---------------------------------------------------------
    integer cevrim = 0;
    integer gonderim = 0;         // irq0_onay darbeleri
    integer vektor16_okuma = 0;   // adres pininde 16 gorulen okumalar
    integer vektor5_okuma  = 0;   // gorev bitisi vektoru
    integer kaydet_adet = 0, yukle_adet = 0;
    integer derinlik_ihlali = 0;  // tahliyeli gonderimde derinlik != 0
    integer sk_ihlali = 0;        // cerceve kod adresi tasimiyor
    integer olculen_derinlik = 0;
    integer uart_adet = 0, degisim = 0;
    reg [7:0] son_glif = 0;
    reg       cerceve_gecmis = 0;
    reg       ilk_komut_bekle = 0;
    integer   hata = 0;

    always @(posedge clk) if (!rst) begin
        cevrim <= cevrim + 1;
        if (sayac_komut_sifirla) sayac_komut_tabani <= dongu;

        if (irq0_onay)    gonderim <= gonderim + 1;
        if (baglam_kaydet) kaydet_adet <= kaydet_adet + 1;
        if (baglam_yukle)  yukle_adet  <= yukle_adet + 1;

        // Vektor hucresi dolayli okunuyor mu: adres pininde vektor numarasi.
        if (b_istek && !b_yaz && !b_getir && b_hazir) begin
            if (b_adres == 31'd16) vektor16_okuma <= vektor16_okuma + 1;
            if (b_adres == 31'd5)  vektor5_okuma  <= vektor5_okuma + 1;
        end

        // Cerceve yigildigi an: tahliyeli gonderimde yordam derinlik 0'da
        // uyanmali. Olcum ilk komut getirildiginde yapilir -- yordamin ilk
        // itmesi henuz olmamistir.
        if (u_cek.cerceve_var && !cerceve_gecmis) begin
            ilk_komut_bekle <= u_cek.c_tahliye;
            if (kesme_sk_disari[30] !== 1'b1) sk_ihlali <= sk_ihlali + 1;
        end
        if (ilk_komut_bekle && komut_bitti) begin
            ilk_komut_bekle <= 1'b0;
            olculen_derinlik <= olculen_derinlik + 1;
            if (derinlik !== 4'd0) derinlik_ihlali <= derinlik_ihlali + 1;
        end
        cerceve_gecmis <= u_cek.cerceve_var;

        // UART: A ve B ic ice mi akiyor.
        if (uart_yaz) begin
            uart_adet <= uart_adet + 1;
            if ((uart_veri == 8'd65 || uart_veri == 8'd66) &&
                (son_glif  == 8'd65 || son_glif  == 8'd66) &&
                 uart_veri != son_glif)
                degisim <= degisim + 1;
            son_glif <= uart_veri;
        end
    end

    task denetle(input dogru, input [255:0] ad);
        begin
            if (!dogru) begin
                $display("  HATA: %0s", ad);
                hata = hata + 1;
            end
        end
    endtask

    initial begin
        $readmemh("tb/coklu_gorev_kod.hex", u_bel.kod_ram);
        $readmemh("tb/coklu_gorev_veri.hex", u_bel.veri_ram);
        repeat (3) @(negedge clk);
        rst = 0;

        while (calisiyor && cevrim < 20000000) @(posedge clk);

        $display("coklu_gorev_tb: komut %0d, gonderim %0d, vektor16 %0d, vektor5 %0d,",
                 dongu, gonderim, vektor16_okuma, vektor5_okuma);
        $display("                kaydet %0d, yukle %0d, uart %0d, A<->B %0d,",
                 kaydet_adet, yukle_adet, uart_adet, degisim);
        $display("                tahliyeli gonderim %0d, derinlik ihlali %0d",
                 olculen_derinlik, derinlik_ihlali);

        denetle(!calisiyor,                      "cekirdek durmadi");
        denetle(tuzak_kod == 4'd0,               "tuzak uretildi");
        denetle(dongu == BEKLENEN_KOMUT,         "komut sayisi altin modelden farkli");
        denetle(gonderim == BEKLENEN_GONDERIM,   "IRQ gonderim sayisi farkli");
        denetle(vektor16_okuma == gonderim,      "her gonderimde vektor 16 okunmali");
        denetle(vektor5_okuma == 2,              "iki gorev de vektor 5 ile bitmeli");
        denetle(kaydet_adet == gonderim,         "her gonderimde BAGLAM_KAYDET");
        denetle(yukle_adet == gonderim + 2,      "gonderim + iki gorev bitisi kadar BAGLAM_YUKLE");
        denetle(olculen_derinlik == gonderim,    "her gonderim tahliyeli olmali");
        denetle(derinlik_ihlali == 0,            "cizelgeleyici bos pencerede uyanmali");
        denetle(sk_ihlali == 0,                  "cerceve kod adresi tasimali");
        denetle(uart_adet == BEKLENEN_UART,      "uart bayt sayisi farkli");
        denetle(degisim >= 20,                   "A ve B ic ice akmali");

        if (hata == 0) $display("coklu_gorev_tb: TAMAM -- on alim pin seviyesinde dogrulandi");
        else           $display("coklu_gorev_tb: HATA (%0d denetim basarisiz)", hata);
        $finish;
    end

endmodule

`default_nettype wire
