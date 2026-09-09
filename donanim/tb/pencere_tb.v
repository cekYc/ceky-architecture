// pencere_tb.v -- doner pencerenin oykunucu semantigine karsi sinanmasi.
//
// Sinanan olgular (kaynak: src/cpu.rs push/pop/y_oku/y_yaz):
//   * Yk = yuva[(taban + k) % 8]
//   * PUSH dolu pencerede en eskiyi 0xF000'e doker, program surer
//   * POP dokulmus eleman varsa birini geri ceker
//   * Dokulme == Dolma: is bitince yigin girdigi derinlige doner
//   * k >= derinlik erisimi gecersizdir
//   * Dokulme alani dolarsa tuzak

`timescale 1ns / 1ps
`default_nettype none

module pencere_tb;

    reg         clk = 0;
    reg         rst = 1;
    reg  [2:0]  oku_a = 0, oku_b = 0;
    wire [30:0] veri_a, veri_b;
    wire        gecerli_a, gecerli_b;
    reg         istek = 0;
    reg  [1:0]  islem = 0;
    reg  [2:0]  islem_y = 0;
    reg  [30:0] islem_veri = 0;
    wire        bitti, mesgul;
    wire        m_istek, m_yaz;
    wire [30:0] m_adres, m_yaz_veri;
    reg  [30:0] m_oku_veri = 0;
    reg         m_hazir = 0;
    wire [3:0]  derinlik;
    wire [2:0]  taban;
    wire [30:0] sayac_dokulme, sayac_dolma;
    wire [14:0] dokulme_sayisi;
    wire        tuzak_bosalma, tuzak_tasma;
    reg         tahliye_en = 0, yukle_en = 0;
    reg  [2:0]  yukle_tos = 0;
    reg  [3:0]  yukle_drn = 0;
    reg  [247:0] yukle_yuva = 0;
    wire [247:0] yuva_duz;
    wire [14:0]  dokulme_tabani;

    integer hata = 0;
    integer k;

    // Kucuk bir dokulme alani modeli (gercek RAM'in yerine).
    reg [30:0] dok_ram [0:4095];

    pencere #(
        .DOKULME_TABANI(31'h0000_F000),
        .DOKULME_KAPASITESI(15'd4)      // tasma yolunu sinamak icin kucuk
    ) u (
        .clk(clk), .rst(rst),
        .oku_a(oku_a), .oku_b(oku_b),
        .veri_a(veri_a), .veri_b(veri_b),
        .gecerli_a(gecerli_a), .gecerli_b(gecerli_b),
        .istek(istek), .islem(islem), .islem_y(islem_y), .islem_veri(islem_veri),
        .bitti(bitti), .mesgul(mesgul),
        .tahliye_en(tahliye_en), .yukle_en(yukle_en),
        .yukle_tos(yukle_tos), .yukle_drn(yukle_drn), .yukle_yuva(yukle_yuva),
        .yukle_dok_taban(15'd0), .yukle_dok_n(15'd0),
        .yuva_duz(yuva_duz), .dokulme_tabani(dokulme_tabani),
        .m_istek(m_istek), .m_yaz(m_yaz), .m_adres(m_adres),
        .m_yaz_veri(m_yaz_veri), .m_oku_veri(m_oku_veri), .m_hazir(m_hazir),
        .derinlik(derinlik), .taban(taban),
        .sayac_dokulme(sayac_dokulme), .sayac_dolma(sayac_dolma),
        .dokulme_sayisi(dokulme_sayisi),
        .tuzak_bosalma(tuzak_bosalma), .tuzak_tasma(tuzak_tasma)
    );

    always #5 clk = ~clk;

    // Bellek: bir cevrim gecikmeli (stall agini gercekten calistirir).
    reg m_bekle = 0;
    always @(posedge clk) begin
        m_hazir <= 1'b0;
        if (m_istek && !m_hazir) begin
            if (m_bekle) begin
                m_bekle <= 1'b0;
                if (m_yaz) dok_ram[m_adres[11:0]] <= m_yaz_veri;
                else       m_oku_veri <= dok_ram[m_adres[11:0]];
                m_hazir <= 1'b1;
            end else begin
                m_bekle <= 1'b1;
            end
        end
    end

    task sina(input [255:0] ad, input [31:0] beklenen, input [31:0] bulunan);
        begin
            if (beklenen !== bulunan) begin
                $display("HATA %0s: beklenen %0d, bulunan %0d", ad, beklenen, bulunan);
                hata = hata + 1;
            end
        end
    endtask

    task komut(input [1:0] op, input [2:0] y, input [30:0] veri);
        begin
            @(negedge clk);
            istek = 1; islem = op; islem_y = y; islem_veri = veri;
            @(negedge clk);
            istek = 0;
            while (!bitti) @(negedge clk);
        end
    endtask

    task it(input [30:0] veri); komut(2'd0, 3'd0, veri); endtask
    task cek;                   komut(2'd1, 3'd0, 31'd0); endtask
    task yaz(input [2:0] y, input [30:0] veri); komut(2'd2, y, veri); endtask

    initial begin
        repeat (3) @(negedge clk);
        rst = 0;
        @(negedge clk);

        // --- 1. Dairesel adresleme: Y0 en son itilen ---------------------
        it(31'd10); it(31'd20); it(31'd30);
        sina("derinlik-3", 3, derinlik);
        oku_a = 0; oku_b = 2; #1;
        sina("Y0", 30, veri_a);
        sina("Y2", 10, veri_b);
        sina("Y0 gecerli", 1, gecerli_a);
        oku_a = 3; #1;
        sina("Y3 gecersiz", 0, gecerli_a);

        // --- 2. Yerinde yazma --------------------------------------------
        yaz(3'd1, 31'd99);
        oku_a = 1; #1;
        sina("Y1 yazildi", 99, veri_a);

        // --- 3. Cekme: Y0 dusup Y1 yeni Y0 olur --------------------------
        cek();
        oku_a = 0; #1;
        sina("cekme sonrasi Y0", 99, veri_a);
        sina("derinlik-2", 2, derinlik);

        // --- 4. Pencereyi doldur, dokulmeyi tetikle -----------------------
        // Su an 2 eleman var; 6 daha itince tam 8 olur, 9. itis dokulur.
        for (k = 0; k < 6; k = k + 1) it(31'd100 + k[30:0]);
        sina("derinlik-8", 8, derinlik);
        sina("henuz dokulme yok", 0, sayac_dokulme);

        it(31'd777);
        sina("dokulme oldu", 1, sayac_dokulme);
        sina("derinlik hala 8", 8, derinlik);
        oku_a = 0; #1;
        sina("yeni Y0", 777, veri_a);
        // Yigin (Y0..Y7): 105,104,103,102,101,100,99,10 -> en eski 10 dokuldu.
        sina("dokulen deger", 10, dok_ram[12'h000]);

        // --- 5. Cekme dolmayi tetikler ------------------------------------
        cek();
        sina("dolma oldu", 1, sayac_dolma);
        sina("dokulme sayisi sifir", 0, dokulme_sayisi);
        sina("derinlik yine 8", 8, derinlik);
        oku_a = 7; #1;
        sina("geri cekilen Y7", 10, veri_a);

        // --- 6. Dokulme alani tasarsa tuzak -------------------------------
        // Kapasite 4: dort dokulme sonrasi besincisi tuzak.
        // Dordu de dolu pencereye dusuyor: onceki 1 ile birlikte 5 dokulme.
        for (k = 0; k < 4; k = k + 1) it(31'd200 + k[30:0]);
        sina("bes dokulme", 5, sayac_dokulme);
        sina("dokulme alani dolu", 4, dokulme_sayisi);
        @(negedge clk);
        istek = 1; islem = 2'd0; islem_veri = 31'd555;
        @(negedge clk);
        istek = 0;
        while (!bitti) @(negedge clk);
        sina("tasma tuzagi", 1, tuzak_tasma);

        // --- 7. Bos pencerede cekme tuzagi --------------------------------
        rst = 1; @(negedge clk); rst = 0; @(negedge clk);
        @(negedge clk);
        istek = 1; islem = 2'd1;
        @(negedge clk);
        istek = 0;
        while (!bitti) @(negedge clk);
        sina("bosalma tuzagi", 1, tuzak_bosalma);

        if (hata == 0) $display("pencere_tb: TAMAM");
        else           $display("pencere_tb: %0d HATA", hata);
        $finish;
    end

    initial begin
        #200000;
        $display("pencere_tb: ZAMAN ASIMI");
        $finish;
    end

endmodule

`default_nettype wire
