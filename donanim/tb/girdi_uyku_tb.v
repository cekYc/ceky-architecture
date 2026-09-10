// girdi_uyku_tb.v -- olay uykusunun gercek girdiyle erken uyanmasi.
//
// `girdi_tb.v` yazmaclarin semantigini sinar; bu testbench zinciri sinar:
// gorev uyur -> cizelgeleyici 0xFE44'u yoklar -> pin uzerinden olay gelir ->
// gorev derhal HAZIR olur ve icraya devam eder.
//
// Uyaricinin zamanlamasi sabit bir cevrim sayisina baglanmadi: testbench
// **0xFE44 okumasini gorene kadar** bekler. O okuma yalnizca girdi bekleyen
// bir gorev varken olur, dolayisiyla uyarici tam dogru anda gelir ve test
// bekleme cevrimlerinden (0/3) bagimsiz calisir.
//
// Programin tavan suresi 0x3FFFFF (4 194 303) komut ve iki asama var:
// zaman asimiyla bitseydi ~8,7 milyon komut gerekirdi (oykunucude girdisiz
// kosu tam olarak bunu veriyor). Olcum ~18 300 komut -- yaklasik 475 kat
// fark. Program bu kadar erken bitiyorsa uyanma zaman asimindan degil,
// pinden gelen olaydan gelmistir.
//
//   iverilog -g2012 -DBEKLEME=0 -DAZAMI_CEVRIM=20000000 \
//       pencere.v alu.v bolucu.v cekirdek.v bellek.v tb/girdi_uyku_tb.v

`timescale 1ns / 1ps
`default_nettype none

module girdi_uyku_tb;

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

    reg         klavye_bas = 0;
    reg  [6:0]  klavye_glif = 0;
    reg  [15:0] fare_x_i = 0, fare_y_i = 0;
    reg  [1:0]  fare_dugme_i = 0;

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

    bellek #(.VERI_BITI(17), .KOD_BITI_SAY(16), .BEKLEME(`BEKLEME)) u_bel (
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

    integer cevrim = 0, uart_adet = 0, girdi_yoklama = 0;
    reg [7:0] cikti [0:255];
    integer hatalar = 0;
    integer i;

    always @(posedge clk) if (!rst) begin
        cevrim <= cevrim + 1;
        if (sayac_komut_sifirla) sayac_komut_tabani <= dongu;
        // 0xFE44 okumasi = cizelgeleyici girdi bekleyen bir gorev buldu.
        if (b_istek && !b_yaz && !b_getir && b_hazir && b_adres == 31'h0000_FE44)
            girdi_yoklama <= girdi_yoklama + 1;
        if (uart_yaz) begin
            cikti[uart_adet] <= uart_veri;
            uart_adet <= uart_adet + 1;
        end
    end

    task denetle(input dogru, input [255:0] ad);
        begin
            if (!dogru) begin
                $display("  HATA: %0s", ad);
                hatalar = hatalar + 1;
            end
        end
    endtask

    initial begin
        $readmemh("tb/girdi_uyku_kod.hex", u_bel.kod_ram);
        $readmemh("tb/girdi_uyku_veri.hex", u_bel.veri_ram);
        repeat (3) @(negedge clk);
        rst = 0;

        // --- 1. asama: gorev uyusun, sonra fareyi oynat ---------------------
        wait (girdi_yoklama > 2 || cevrim > `AZAMI_CEVRIM);
        denetle(girdi_yoklama > 2, "cizelgeleyici 0xFE44'u yoklamali");
        @(negedge clk);
        fare_x_i = 16'd137;

        // --- 2. asama: ilk satir basilsin, sonra tusa bas -------------------
        wait (uart_adet >= 6 || cevrim > `AZAMI_CEVRIM);
        denetle(uart_adet >= 6, "fare olayi gorevi uyandirmali");
        @(negedge clk);
        klavye_glif = 7'd65;
        klavye_bas  = 1'b1;
        @(negedge clk);
        klavye_bas  = 1'b0;

        // --- Bitis ----------------------------------------------------------
        while (calisiyor && cevrim < `AZAMI_CEVRIM) @(posedge clk);

        $write("girdi_uyku_tb: cevrim %0d, komut %0d, yoklama %0d, uart %0d -- \"",
               cevrim, dongu, girdi_yoklama, uart_adet);
        for (i = 0; i < uart_adet; i = i + 1)
            if (cikti[i] == 8'd10) $write("\\n"); else $write("%c", cikti[i]);
        $display("\"");

        denetle(!calisiyor,          "program bitmeli");
        // Zaman asimi yolu 8,7 milyon komut ister; bu sinir onu disliyor.
        denetle(dongu < 31'd100000,  "uyanma zaman asimindan degil olaydan gelmeli");
        denetle(tuzak_kod == 4'd0,   "tuzak uretilmemeli");
        denetle(uart_adet == 12,     "iki satir basilmali");
        denetle(cikti[4] == 8'd50,   "ilk uyanma fare olmali (kod 2)");
        denetle(cikti[10] == 8'd49,  "ikinci uyanma klavye olmali (kod 1)");

        if (hatalar == 0)
            $display("girdi_uyku_tb: TAMAM -- olay uykusu girdiyle uyaniyor (bekleme %0d)",
                     `BEKLEME);
        else
            $display("girdi_uyku_tb: HATA (%0d denetim basarisiz)", hatalar);
        $finish;
    end

endmodule

`default_nettype wire
