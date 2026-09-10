// tuzak_tb.v -- ariza vektorlerinin pin seviyesinde dogrulanmasi.
//
// `cekirdek_tb.v` cikti esitligini sinar: RTL ile oykunucu ayni komutlari
// yurutup ayni bayti mi basiyor. Bu testbench farkli bir soru sorar:
// **konuk gercekten donanimsal bir arizayla mi oldu?** Cunku bir program,
// hic ariza uretmeden de "dur:6 kod:257" basacak sekilde yazilabilirdi.
//
// Sinanan olgular (kaynak: donanim/tb/tuzak_gorev.flow):
//   1. Makine hic durmadi -- `tuzak` pini bir kez bile kalkmadi.
//   2. Vektor 3 (sifira bolme) hucresi **dolayli** okundu: adres pininde 3.
//   3. Ariza gonderiminde pencere tahliye edildi ve yordam derinlik 0'da
//      uyandi. Konuk dort yuva doluyken patliyor; tahliye olmasa yordam dolu
//      pencerede uyanirdi.
//   4. `TUZAK_SK` (0xFE0D) patlama adresini tasidi ve o adres kod bolgesinde.
//   5. Ariza cercevesinin `KESME_SK`'si patlama adresinden **farkli**: biri
//      donus adresi, digeri teshis adresi.
//   6. Vektor 5 hic tetiklenmedi -- konuk normal yoldan bitmedi.
//   7. Olumden sonra BAGLAM_YUKLE kullanildi: cizelgeleyici devretti.
//
//   iverilog -g2012 -o x pencere.v alu.v bolucu.v cekirdek.v bellek.v \
//       tb/tuzak_tb.v && vvp x

`timescale 1ns / 1ps
`default_nettype none

module tuzak_tb;

    // Altin modelden gelen beklentiler (bkz. tb/tuzak_gorev_beklenen.txt).
    localparam integer BEKLENEN_KOMUT = 119806;
    localparam integer BEKLENEN_UART  = 47;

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
    integer vektor3_okuma = 0;    // sifira bolme vektoru
    integer vektor5_okuma = 0;    // gorev bitisi vektoru
    integer yukle_adet = 0;
    integer ariza_derinlik_ihlali = 0;
    integer olculen_ariza = 0;
    integer uart_adet = 0;
    integer tuzak_kalkti = 0;
    reg [30:0] ariza_sk = 0;      // ilk arizanin TUZAK_SK degeri
    reg [30:0] ariza_cerceve = 0; // o andaki KESME_SK
    reg        ariza_bekle = 0;
    reg        cerceve_gecmis = 0;
    integer    hata = 0;

    always @(posedge clk) if (!rst) begin
        cevrim <= cevrim + 1;
        if (sayac_komut_sifirla) sayac_komut_tabani <= dongu;
        if (baglam_yukle) yukle_adet <= yukle_adet + 1;
        if (tuzak)        tuzak_kalkti <= tuzak_kalkti + 1;
        if (uart_yaz)     uart_adet <= uart_adet + 1;

        // Vektor hucresi dolayli okunuyor mu: adres pininde vektor numarasi.
        if (b_istek && !b_yaz && !b_getir && b_hazir) begin
            if (b_adres == 31'd3) vektor3_okuma <= vektor3_okuma + 1;
            if (b_adres == 31'd5) vektor5_okuma <= vektor5_okuma + 1;
        end

        // Cerceve yigildigi an: ariza gonderiminde tahliye edilmeli.
        if (u_cek.cerceve_var && !cerceve_gecmis && u_cek.vek_ariza) begin
            ariza_bekle   <= 1'b1;
            ariza_sk      <= tuzak_sk_disari;
            ariza_cerceve <= kesme_sk_disari;
        end
        // Yordamin ilk komutu bittiginde derinlik olculur: henuz hicbir sey
        // itilmemis olmali.
        if (ariza_bekle && komut_bitti) begin
            ariza_bekle    <= 1'b0;
            olculen_ariza  <= olculen_ariza + 1;
            if (derinlik !== 4'd0) ariza_derinlik_ihlali <= ariza_derinlik_ihlali + 1;
        end
        cerceve_gecmis <= u_cek.cerceve_var;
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
        $readmemh("tb/tuzak_gorev_kod.hex", u_bel.kod_ram);
        $readmemh("tb/tuzak_gorev_veri.hex", u_bel.veri_ram);
        repeat (3) @(negedge clk);
        rst = 0;

        while (calisiyor && cevrim < 20000000) @(posedge clk);

        $display("tuzak_tb: komut %0d, vektor3 %0d, vektor5 %0d, ariza %0d, uart %0d",
                 dongu, vektor3_okuma, vektor5_okuma, olculen_ariza, uart_adet);
        $display("          TUZAK_SK %08h, cerceve SK %08h, tuzak pini %0d",
                 ariza_sk, ariza_cerceve, tuzak_kalkti);

        denetle(!calisiyor,                  "makine bitmeli");
        denetle(tuzak_kalkti == 0,           "ariza makineyi durdurmamali");
        denetle(dongu == BEKLENEN_KOMUT,     "komut sayisi altin modelle ayni");
        denetle(uart_adet == BEKLENEN_UART,  "uart bayt sayisi altin modelle ayni");
        denetle(vektor3_okuma == 1,          "vektor 3 tam bir kez dolayli okunmali");
        denetle(vektor5_okuma == 0,          "konuk normal yoldan bitmemeli");
        denetle(olculen_ariza == 1,          "tam bir ariza gonderimi olmali");
        denetle(ariza_derinlik_ihlali == 0,  "ariza yordami derinlik 0'da uyanmali");
        denetle(ariza_sk[30] == 1'b1,        "patlama adresi kod bolgesinde olmali");
        denetle(ariza_sk != ariza_cerceve,   "TUZAK_SK ile KESME_SK ayni olmamali");
        denetle(yukle_adet > 0,              "olumden sonra baglam yuklenmeli");

        if (hata == 0) $display("tuzak_tb: TAMAM -- ariza vektoru pin seviyesinde dogrulandi");
        else           $display("tuzak_tb: %0d HATA", hata);
        $finish;
    end

    initial begin
        #400_000_000;
        $display("tuzak_tb: ZAMAN ASIMI (cevrim %0d, komut %0d)", cevrim, dongu);
        $finish;
    end

endmodule

`default_nettype wire
