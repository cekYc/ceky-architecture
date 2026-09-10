// kod_alani_tb.v -- kod bolgesi sinirinin `KOD_BITI_SAY` ile olceklendigi.
//
// `ceky31.v`'nin kod alani 16384'ten 32768 sozcuge cikarildi. Bu testbench
// degisikligin **ne kazandirdigini** olcer, "derleniyor" demekle yetinmez:
// masaustunun kod haritasindaki iki adres (0x4000 diskten gelen konuklar,
// 0x5000 mikro-derleyicinin canli kodu) 14 bitte aralik disiydi, 15 bitte
// degil.
//
// Iki `bellek` ornegi yan yana kosuyor -- biri 14, digeri 15 bitlik indeksle --
// ve ayni adresler ikisine de soruluyor. Boylece sinirin gercekten parametreye
// bagli oldugu, sabit bir sayiya degil, dogrudan gorunuyor.
//
// Maske ROM ayrica sinaniyor: 0x4000_FF80 her iki boyda da kod alaninin
// disindadir ama `rom_mu` kod cozucude sinir denetiminden **once** gelir,
// dolayisiyla ROM iki ornekte de okunur ve hicbirinde yazilamaz.
//
//   iverilog -g2012 -DBEKLEME=0 -o x bellek.v tb/kod_alani_tb.v && vvp x

`timescale 1ns / 1ps
`default_nettype none

module kod_alani_tb;

    reg clk = 0, rst = 1;

    reg         istek = 0, yaz = 0, getir = 0;
    reg  [30:0] adres = 0, yaz_veri = 0;

    wire [30:0] oku_a, oku_b;
    wire        hazir_a, hazir_b;
    wire [2:0]  hata_a, hata_b;

    integer hatalar = 0;

    // Iki ornek ayni pinlerden surulur; yalnizca indeks genisligi farkli.
    bellek #(.VERI_BITI(12), .KOD_BITI_SAY(14), .BEKLEME(`BEKLEME)) u_dar (
        .clk(clk), .rst(rst),
        .istek(istek), .yaz(yaz), .getir(getir),
        .adres(adres), .yaz_veri(yaz_veri),
        .oku_veri(oku_a), .hazir(hazir_a), .hata(hata_a),
        .uart_yaz(), .uart_veri(), .cikis_istek(), .cikis_kodu(),
        .sayac_komut(31'd0), .sayac_dokulme(31'd0), .sayac_dolma(31'd0),
        .sayac_komut_sifirla(),
        .komut_bitti(1'b0), .irq0_onay(1'b0),
        .irq0_istek(), .tam_tahliye_izni(),
        .baglam_kaydet(), .baglam_yukle(), .baglam_tcb(),
        .kesme_sk(31'd0), .kesme_bayrak(31'd0), .tuzak_sk(31'd0),
        .klavye_bas(1'b0), .klavye_glif(7'd0),
        .fare_x_i(16'd0), .fare_y_i(16'd0), .fare_dugme_i(2'd0),
        .disk_yaz(), .disk_adres(), .disk_veri(),
        .disk_sektor(31'd0), .disk_hedef(31'd0),
        .disk_durum(31'd0), .disk_kapasite(31'd0),
        .dma_istek(1'b0), .dma_yaz_mi(1'b0),
        .dma_adres(31'd0), .dma_veri(31'd0),
        .dma_hazir(), .dma_hata()
    );

    bellek #(.VERI_BITI(12), .KOD_BITI_SAY(15), .BEKLEME(`BEKLEME)) u_genis (
        .clk(clk), .rst(rst),
        .istek(istek), .yaz(yaz), .getir(getir),
        .adres(adres), .yaz_veri(yaz_veri),
        .oku_veri(oku_b), .hazir(hazir_b), .hata(hata_b),
        .uart_yaz(), .uart_veri(), .cikis_istek(), .cikis_kodu(),
        .sayac_komut(31'd0), .sayac_dokulme(31'd0), .sayac_dolma(31'd0),
        .sayac_komut_sifirla(),
        .komut_bitti(1'b0), .irq0_onay(1'b0),
        .irq0_istek(), .tam_tahliye_izni(),
        .baglam_kaydet(), .baglam_yukle(), .baglam_tcb(),
        .kesme_sk(31'd0), .kesme_bayrak(31'd0), .tuzak_sk(31'd0),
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

    reg [2:0] son_hata_a, son_hata_b;
    reg [30:0] son_deger_b;

    // Ayni adresi iki ornege birden sorar; hata kodlarini saklar.
    task erisim(input [30:0] a, input yazma);
        begin
            @(negedge clk);
            adres    = a;
            yaz_veri = 31'h1234;
            yaz      = yazma;
            istek    = 1'b1;
            @(posedge clk);
            while (!hazir_a) @(posedge clk);
            son_hata_a  = hata_a;
            son_hata_b  = hata_b;
            son_deger_b = oku_b;
            @(negedge clk);
            istek = 1'b0;
            yaz   = 1'b0;
            @(posedge clk);
        end
    endtask

    task denetle(input dogru, input [255:0] ad);
        begin
            if (!dogru) begin
                $display("  HATA: %0s", ad);
                hatalar = hatalar + 1;
            end
        end
    endtask

    // 1 = OutOfRange, 2 = WriteToCode (bkz. bellek.v hata kodlari).
    localparam [2:0] H_YOK = 3'd0, H_ARALIK = 3'd1, H_KOD_YAZMA = 3'd2;

    initial begin
        repeat (3) @(negedge clk);
        rst = 0;

        // --- Iki boyda da gecerli olan adres ---------------------------------
        erisim(31'h4000_3FFF, 1'b0);
        denetle(son_hata_a == H_YOK, "0x3FFF 14 bitte gecerli");
        denetle(son_hata_b == H_YOK, "0x3FFF 15 bitte gecerli");

        // --- Masaustunun konuk yukleme tabani --------------------------------
        erisim(31'h4000_4000, 1'b0);
        denetle(son_hata_a == H_ARALIK, "0x4000 14 bitte aralik disi olmali");
        denetle(son_hata_b == H_YOK,    "0x4000 15 bitte adreslenebilmeli");

        // --- Mikro-derleyicinin canli kod alani ------------------------------
        erisim(31'h4000_5000, 1'b0);
        denetle(son_hata_a == H_ARALIK, "0x5000 14 bitte aralik disi olmali");
        denetle(son_hata_b == H_YOK,    "0x5000 15 bitte adreslenebilmeli");

        // --- Yeni sinir --------------------------------------------------------
        erisim(31'h4000_7FFF, 1'b0);
        denetle(son_hata_b == H_YOK, "0x7FFF 15 bitte son gecerli sozcuk");
        erisim(31'h4000_8000, 1'b0);
        denetle(son_hata_b == H_ARALIK, "0x8000 15 bitte de aralik disi");

        // --- W^X kapisi genislemeden etkilenmedi -----------------------------
        erisim(31'h4000_4000, 1'b1);
        denetle(son_hata_b == H_KOD_YAZMA,
                "izin kapaliyken kod bolgesine yazilamaz");

        // --- Maske ROM her iki boyda da kod alaninin disinda ------------------
        // Sinir denetiminden once suzuldugu icin yine de okunur.
        erisim(31'h4000_FF80, 1'b0);
        denetle(son_hata_a == H_YOK, "ROM 14 bitte okunur");
        denetle(son_hata_b == H_YOK, "ROM 15 bitte okunur");
        erisim(31'h4000_FF80, 1'b1);
        denetle(son_hata_a == H_KOD_YAZMA, "ROM 14 bitte yazilamaz");
        denetle(son_hata_b == H_KOD_YAZMA, "ROM 15 bitte yazilamaz");

        if (hatalar == 0)
            $display("kod_alani_tb: TAMAM -- kod siniri parametreye bagli (bekleme %0d)",
                     `BEKLEME);
        else
            $display("kod_alani_tb: HATA (%0d denetim basarisiz)", hatalar);
        $finish;
    end

    initial begin
        #10_000_000;
        $display("kod_alani_tb: ZAMAN ASIMI");
        $finish;
    end

endmodule

`default_nettype wire
