// cekirdek_tb.v -- cekirdegi gercek bir CEKY ikilisiyle kosturur.
//
// Kod ve veri goruntuleri, oykunucunun `ceky derle-flow` cikisindan uretilmis
// onaltilik dosyalardan yuklenir; konsol cikisi toplanip beklenen metinle
// karsilastirilir. Yani RTL, ayni ikiliyi ayni sonucla kosturmak zorunda.
//
//   +define+KOD_DOSYA="..." +define+VERI_DOSYA="..." +define+GIRIS=...

`timescale 1ns / 1ps
`default_nettype none

module cekirdek_tb;

    reg clk = 0, rst = 1;

    wire        b_istek, b_yaz, b_getir;
    wire [30:0] b_adres, b_yaz_veri;
    wire [30:0] b_oku_veri;
    wire        b_hazir;
    wire [2:0]  b_hata;

    wire        calisiyor;
    wire [30:0] sk, dongu, sayac_dokulme, sayac_dolma;
    wire [3:0]  derinlik, tuzak_kod;
    wire        tuzak;

    // --- Kesme birimi ---------------------------------------------------
    wire        irq0_istek, irq0_onay, tam_tahliye_izni;
    wire        baglam_kaydet, baglam_yukle, komut_bitti;
    wire [30:0] baglam_tcb, kesme_sk_disari, kesme_bayrak_disari;
    wire [30:0] tuzak_sk_disari;
    wire [30:0] kesme_sayaci;

    wire        uart_yaz;
    wire [7:0]  uart_veri;
    wire        cikis_istek;
    wire [30:0] cikis_kodu;
    wire        sayac_komut_sifirla;

    reg  [30:0] sayac_komut_tabani = 0;
    wire [30:0] sayac_komut = dongu - sayac_komut_tabani;

    integer cevrim = 0, uart_adet = 0, cikti_dosya;
    reg [7:0] cikti [0:65535];

    cekirdek #(.SIFIRLAMA_SK(`GIRIS)) u_cek (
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

    always @(posedge clk) if (!rst) begin
        cevrim <= cevrim + 1;
        if (sayac_komut_sifirla) sayac_komut_tabani <= dongu;
        if (uart_yaz) begin
            cikti[uart_adet] <= uart_veri;
            uart_adet <= uart_adet + 1;
        end
    end

    integer i;
    initial begin
        // Kod ve veri goruntuleri
        $readmemh(`KOD_DOSYA, u_bel.kod_ram);
`ifdef VERI_DOSYA
        $readmemh(`VERI_DOSYA, u_bel.veri_ram);
`endif
        repeat (3) @(negedge clk);
        rst = 0;

        // Cekirdek durana kadar kostur
        while (calisiyor && cevrim < `AZAMI_CEVRIM) @(posedge clk);

        // Altin modelin bicimiyle yaz ki dogrudan karsilastirilabilsin.
        cikti_dosya = $fopen(`RTL_CIKTI, "w");
        // Altin model "adim" sayar: her komut bir adim, her kesme gonderimi
        // de bir adim (o adimda komut yurutulmez). Ikisinin toplami.
        $fdisplay(cikti_dosya, "durum   : %0s(%0d)",
                  calisiyor ? "SinirAsildi" : "Durdu", dongu + kesme_sayaci);
        $fdisplay(cikti_dosya, "komut   : %0d", dongu);
        $fdisplay(cikti_dosya, "dokulme : %0d", sayac_dokulme);
        $fdisplay(cikti_dosya, "dolma   : %0d", sayac_dolma);
        $fdisplay(cikti_dosya, "uart    : %0d bayt", uart_adet);
        $fdisplay(cikti_dosya, "---");
        for (i = 0; i < uart_adet; i = i + 1) $fwrite(cikti_dosya, "%c", cikti[i]);
        $fclose(cikti_dosya);

        $display("RTL: komut %0d, dokulme %0d, dolma %0d, uart %0d, cevrim %0d, tuzak %0d",
                 dongu, sayac_dokulme, sayac_dolma, uart_adet, cevrim, tuzak_kod);
        $finish;
    end

endmodule

`default_nettype wire
