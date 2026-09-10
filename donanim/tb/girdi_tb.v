// girdi_tb.v -- girdi yazmaclarinin (0xFE40..0xFE44) birim testi.
//
// Cekirdek yok: `bellek.v` dogrudan surulur. Boylece yikici okuma semantigi
// zamanlama tesadufünden bagimsiz sinanir -- islemcinin o anda ne yaptigi
// karismaz.
//
// Sinanan olgular (kaynak: src/cpu.rs mmio_oku, src/cevre/girdi.rs):
//   * 0xFE44 bit 0 SEVIYE duyarlidir: 0xFE44 okumak tusu dusurmez
//   * 0xFE44 bit 1 KENAR duyarlidir: okundugunda temizlenir
//   * 0xFE43 yikicidir: en eski glifi dusurur, kuyruk bossa 0 doner
//   * Fare konumu ve dugmeleri seviye sinyalidir
//   * Ayni cevrimde okuma ile olay carpisirsa olay kazanir
//
// `BEKLEME` disaridan verilir: bekleme cevrimlerinde yikici etkinin **erken**
// tetiklenmedigi de boylece sinanir.
//
//   iverilog -g2012 -DBEKLEME=3 -o x bellek.v tb/girdi_tb.v && vvp x

`timescale 1ns / 1ps
`default_nettype none

module girdi_tb;

    reg clk = 0, rst = 1;

    reg         istek = 0, yaz = 0, getir = 0;
    reg  [30:0] adres = 0, yaz_veri = 0;
    wire [30:0] oku_veri;
    wire        hazir;
    wire [2:0]  hata;

    reg         klavye_bas = 0;
    reg  [6:0]  klavye_glif = 0;
    reg  [15:0] fare_x_i = 0, fare_y_i = 0;
    reg  [1:0]  fare_dugme_i = 0;

    wire        uart_yaz;
    wire [7:0]  uart_veri;
    wire        cikis_istek;
    wire [30:0] cikis_kodu;
    wire        sayac_komut_sifirla;
    wire        irq0_istek, tam_tahliye_izni, baglam_kaydet, baglam_yukle;
    wire [30:0] baglam_tcb;

    integer hatalar = 0;

    bellek #(.VERI_BITI(12), .KOD_BITI_SAY(12), .BEKLEME(`BEKLEME)) u_bel (
        .clk(clk), .rst(rst),
        .istek(istek), .yaz(yaz), .getir(getir),
        .adres(adres), .yaz_veri(yaz_veri),
        .oku_veri(oku_veri), .hazir(hazir), .hata(hata),
        .uart_yaz(uart_yaz), .uart_veri(uart_veri),
        .cikis_istek(cikis_istek), .cikis_kodu(cikis_kodu),
        .sayac_komut(31'd0), .sayac_dokulme(31'd0), .sayac_dolma(31'd0),
        .sayac_komut_sifirla(sayac_komut_sifirla),
        .komut_bitti(1'b0), .irq0_onay(1'b0),
        .irq0_istek(irq0_istek), .tam_tahliye_izni(tam_tahliye_izni),
        .baglam_kaydet(baglam_kaydet), .baglam_yukle(baglam_yukle),
        .baglam_tcb(baglam_tcb),
        .kesme_sk(31'd0), .kesme_bayrak(31'd0), .tuzak_sk(31'd0),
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

    reg [30:0] son_deger;

    // Tek bir MMIO okumasi: istek yukselir, `hazir` beklenir, deger alinir.
    task oku(input [30:0] a);
        begin
            @(negedge clk);
            adres = a;
            istek = 1'b1;
            yaz   = 1'b0;
            @(posedge clk);
            while (!hazir) @(posedge clk);
            son_deger = oku_veri;
            @(negedge clk);
            istek = 1'b0;
            @(posedge clk);   // hazir dussun
        end
    endtask

    task denetle(input [30:0] bulunan, input [30:0] beklenen, input [255:0] ad);
        begin
            if (bulunan !== beklenen) begin
                $display("  HATA: %0s -- beklenen %0d, bulunan %0d",
                         ad, beklenen, bulunan);
                hatalar = hatalar + 1;
            end
        end
    endtask

    task tus_bas(input [6:0] g);
        begin
            @(negedge clk);
            klavye_glif = g;
            klavye_bas  = 1'b1;
            @(negedge clk);
            klavye_bas  = 1'b0;
        end
    endtask

    initial begin
        repeat (3) @(negedge clk);
        rst = 0;
        @(negedge clk);

        // --- 1. Baslangicta her sey sifir ------------------------------------
        oku(31'h0000_FE44);
        denetle(son_deger, 31'd0, "acilista durum sifir");

        // --- 2. Fare kenari: bir kez okunur, sonra temizlenir ----------------
        @(negedge clk);
        fare_x_i = 16'd42;
        repeat (2) @(negedge clk);
        oku(31'h0000_FE44);
        denetle(son_deger, 31'd2, "fare oynadi biti");
        oku(31'h0000_FE44);
        denetle(son_deger, 31'd0, "ikinci okuma mandali bulmamali");

        // Konum seviye sinyali: mandal temizlense de deger okunur.
        oku(31'h0000_FE40);
        denetle(son_deger, 31'd42, "fare X seviyesi");

        // Dugme degisikligi de kenar uretir.
        @(negedge clk);
        fare_dugme_i = 2'b01;
        repeat (2) @(negedge clk);
        oku(31'h0000_FE44);
        denetle(son_deger, 31'd2, "dugme degisikligi kenar uretir");
        oku(31'h0000_FE42);
        denetle(son_deger, 31'd1, "dugme maskesi");

        // --- 3. Klavye: seviye duyarli, 0xFE44 tusu yemez -------------------
        tus_bas(7'd65);
        repeat (2) @(negedge clk);
        oku(31'h0000_FE44);
        denetle(son_deger, 31'd1, "klavye hazir biti");
        oku(31'h0000_FE44);
        denetle(son_deger, 31'd1, "0xFE44 okumasi tusu dusurmemeli");
        oku(31'h0000_FE43);
        denetle(son_deger, 31'd65, "0xFE43 glifi verir");
        oku(31'h0000_FE44);
        denetle(son_deger, 31'd0, "kuyruk bosaldi");
        oku(31'h0000_FE43);
        denetle(son_deger, 31'd0, "bos kuyruk 0 doner");

        // --- 4. FIFO sirasi -------------------------------------------------
        tus_bas(7'd10);
        tus_bas(7'd20);
        tus_bas(7'd30);
        repeat (2) @(negedge clk);
        oku(31'h0000_FE43);
        denetle(son_deger, 31'd10, "FIFO ilk giren ilk cikar (1)");
        oku(31'h0000_FE43);
        denetle(son_deger, 31'd20, "FIFO ilk giren ilk cikar (2)");
        oku(31'h0000_FE44);
        denetle(son_deger, 31'd1, "kuyrukta hala bir glif var");
        oku(31'h0000_FE43);
        denetle(son_deger, 31'd30, "FIFO ilk giren ilk cikar (3)");

        // --- 5. Iki bit birlikte --------------------------------------------
        tus_bas(7'd77);
        @(negedge clk);
        fare_y_i = 16'd7;
        repeat (2) @(negedge clk);
        oku(31'h0000_FE44);
        denetle(son_deger, 31'd3, "klavye + fare birlikte");
        oku(31'h0000_FE44);
        denetle(son_deger, 31'd1, "fare temizlendi, klavye kaldi");
        oku(31'h0000_FE43);
        denetle(son_deger, 31'd77, "glif yerinde");

        if (hatalar == 0)
            $display("girdi_tb: TAMAM -- girdi yazmaclari (bekleme %0d)", `BEKLEME);
        else
            $display("girdi_tb: HATA (%0d denetim basarisiz)", hatalar);
        $finish;
    end

endmodule

`default_nettype wire
