// bellek.v -- birlesik bellek, adres kod cozucu ve MMIO penceresi.
//
// Adres haritasi (DONANIM_PLANI.md §5):
//   0x0000_0000..0x0003_FFFF  veri bolgesi (RAM)
//   0x0000_F000..0x0000_FDFF  dokulme alani (sirasi RAM)
//   0x0000_FE00..0x0000_FFFF  MMIO -- RAM'den ONCE suzulur
//   0x4000_0000..0x4000_FF7F  kod bolgesi (W^X kapisi)
//   0x4000_FF80..0x4000_FFFF  maske ROM (salt okunur, DMA da yazamaz)
//
// `BEKLEME` parametresi harici PSRAM gecikmesini benzetir: 0 iken tek
// cevrim, >0 iken duraklatma agi gercekten calisir.
//
// ZAMANLAYICI (0xFE50..0xFE52)
//
// Sayac **cevrim degil komut** sayar: `komut_bitti` darbesi cekirdekten gelir.
// Boylece RTL ile oykunucu ayni komutta kesilir -- cevrim sayisi iki
// gerceklemede farkli oldugu icin cevrim tabanli bir sayac esdegerligi
// imkansiz kilardi.
//
//   0xFE50 bit 0  ETKIN   sayac ilerler
//          bit 1  IRQ     sayac sifirlaninca IRQ0 mandali kalkar
//          bit 2  TAHLIYE IRQ0'a dallanirken pencere tam tahliye edilir
//   0xFE51        periyot   0xFE52  canli sayac
//   0xFE05        eski tek yazmacli arayuz (periyot + ETKIN|IRQ)
//
// Zamanlayici durdurulunca (`ETKIN` dusunce) biriken IRQ0 mandali da
// dusurulur: yoksa "zamanlayiciyi kapattim" diyen yordam bir kesme daha
// alirdi.
//
// GIRDI BLOGU (0xFE40..0xFE44)
//
// Fare konumu ve dugmeleri seviye sinyalidir; klavye 16 gliflik bir FIFO.
// Iki okuma yikicidir ve ikisi de **yalnizca islem tamamlandiginda** etki
// eder, istek geldiginde degil:
//
//   0xFE43 KLAVYE_KOD   en eski glifi kuyruktan dusurur (bos ise 0 doner)
//   0xFE44 GIRDI_DURUM  bit 1 (fare degisti) mandalini temizler
//
// Ayrim bekleme cevrimlerinde onemli: `BEKLEME > 0` iken istek birkac cevrim
// yuksek kalir; temizlik istek kenarina baglansaydi mandal vaktinden once
// dusurulur ve olay kaybolurdu. Ikisi de `hazir` uretilen cevrimde yapiliyor.
//
// 0xFE44 bit 0 (klavye hazir) **seviye** duyarlidir: 0xFE44 okumak tusu
// dusurmez, yalnizca 0xFE43 dusurur.
//
// Ayni cevrimde hem okuma temizligi hem yeni bir fare olayi olursa olay
// kazanir: kenar algilama temizligin ardina yazildi. Bir olayi iki kez
// bildirmek, hic bildirmemekten iyidir.
//
// DISK VE DMA (0xFE10..0xFE14)
//
// Disk yazmaclari burada tutulmaz; `disk_denetleyici.v`'ye yonlendirilir.
// Yazma bir cevrimlik `disk_yaz` darbesi olur, okuma dogrudan denetleyicinin
// yazmaclarindan gelir.
//
// DMA cekirdekle **ayni** bellek portunu kullanir ve onceliklidir: `dma_istek`
// yuksekken cekirdegin istegi o cevrim islenmez ve `hazir` verilmez. Cekirdek
// bunu bir bekleme cevrimi gibi gorur -- `BEKLEME` parametresinin sinadigi
// duraklatma agi zaten bu durumu tasiyor. Sektor basina 64 yazma dustugu ve
// SPI'da iki yazma arasinda ~64 cevrim gectigi icin cekirdegin kaybi kucuktur.
//
// DMA yazmasi cekirdekle ayni korumalara tabidir; farki, ihlalin tuzak degil
// `dma_hata` olmasidir. Maske ROM'a, MMIO penceresine ve aralik disina yazma
// reddedilir; kod bolgesine yazma `KOD_YAZMA_IZNI` ister -- IPL kapiyi zaten
// aciyor. Oykunucu ayni ihlalde CPU'yu tuzaga dusurur, cunku orada aktarim
// komutun icinde biter ve suclu komut bellidir; DMA motorunun cekirdege hata
// hatti yoktur, bu yuzden ihlal `DISK_HATA` olarak bildirilir.

`default_nettype none

module bellek #(
    parameter VERI_BITI = 16,        // 2^16 sozcuk veri (simulasyon icin yeter)
    parameter KOD_BITI_SAY = 16,     // 2^16 sozcuk kod
    parameter BEKLEME = 0
) (
    input  wire        clk,
    input  wire        rst,

    input  wire        istek,
    input  wire        yaz,
    input  wire        getir,        // komut getirme
    input  wire [30:0] adres,
    input  wire [30:0] yaz_veri,
    output reg  [30:0] oku_veri,
    output reg         hazir,
    output reg  [2:0]  hata,         // 0 yok, 1 OutOfRange, 2 WriteToCode, 3 MmioWindow

    // --- MMIO disari ---------------------------------------------------------
    output reg         uart_yaz,
    output reg  [7:0]  uart_veri,
    output reg         cikis_istek,
    output reg  [30:0] cikis_kodu,
    input  wire [30:0] sayac_komut,
    input  wire [30:0] sayac_dokulme,
    input  wire [30:0] sayac_dolma,
    output reg         sayac_komut_sifirla,

    // --- Kesme birimi --------------------------------------------------------
    input  wire        komut_bitti,        // bir komut tamamlandi (zamanlayici darbesi)
    input  wire        irq0_onay,          // cekirdek IRQ0'i aldi: mandali dusur
    output wire        irq0_istek,
    output wire        tam_tahliye_izni,   // ZAMANLAYICI_KONTROL bit 2
    output reg         baglam_kaydet,      // 0xFE07 yazildi (bir cevrim)
    output reg         baglam_yukle,       // 0xFE08 yazildi (bir cevrim)
    output reg  [30:0] baglam_tcb,
    input  wire [30:0] kesme_sk,           // cekirdegin cerceve penceresi
    input  wire [30:0] kesme_bayrak,
    input  wire [30:0] tuzak_sk,           // son arizanin komut adresi (0xFE0D)

    // --- Girdi aygitlari -----------------------------------------------------
    input  wire        klavye_bas,         // bir cevrim: glifi kuyruga it
    input  wire [6:0]  klavye_glif,
    input  wire [15:0] fare_x_i,
    input  wire [15:0] fare_y_i,
    input  wire [1:0]  fare_dugme_i,

    // --- Disk denetleyicisi --------------------------------------------------
    output reg         disk_yaz,           // 0xFE10..0xFE12 yazildi (bir cevrim)
    output reg  [30:0] disk_adres,
    output reg  [30:0] disk_veri,
    input  wire [30:0] disk_sektor,
    input  wire [30:0] disk_hedef,
    input  wire [30:0] disk_durum,
    input  wire [30:0] disk_kapasite,

    // --- DMA (disk -> RAM) ---------------------------------------------------
    input  wire        dma_istek,
    input  wire        dma_yaz_mi,
    input  wire [30:0] dma_adres,
    input  wire [30:0] dma_veri,
    output reg         dma_hazir,          // bir cevrim: yazma yapildi
    output reg         dma_hata
);

    localparam MMIO_TABAN = 31'h0000_FE00;
    localparam MMIO_TAVAN = 31'h0000_FFFF;
    localparam KOD_BIT    = 31'h4000_0000;
    localparam ROM_TABAN  = 31'h4000_FF80;
    localparam ROM_BOYU   = 128;

    reg [30:0] veri_ram [0:(1<<VERI_BITI)-1];
    reg [30:0] kod_ram  [0:(1<<KOD_BITI_SAY)-1];
    reg [30:0] rom      [0:ROM_BOYU-1];

    reg kod_yazma_izni;

    // --- Zamanlayici ---------------------------------------------------------
    reg [30:0] zam_kontrol, zam_periyot, zam_sayac;
    reg        irq0_mandal;

    localparam ZAM_ETKIN   = 31'd1;
    localparam ZAM_IRQ     = 31'd2;
    localparam ZAM_TAHLIYE = 31'd4;

    assign irq0_istek       = irq0_mandal;
    assign tam_tahliye_izni = zam_kontrol[2];

    // --- Girdi aygitlari -----------------------------------------------------
    localparam KLAVYE_BOYU = 16;

    reg [6:0]  klavye_fifo [0:KLAVYE_BOYU-1];
    reg [3:0]  klavye_bas_i, klavye_son_i;
    reg [4:0]  klavye_adet;
    reg [15:0] fare_x, fare_y;
    reg [1:0]  fare_dugme;
    reg        fare_mandal;

    wire klavye_dolu = (klavye_adet == KLAVYE_BOYU);
    wire klavye_var  = (klavye_adet != 5'd0);
    wire fare_oynadi = (fare_x_i != fare_x) || (fare_y_i != fare_y) ||
                       (fare_dugme_i != fare_dugme);

    // Bir komut bitti ve zamanlayici sayiyor mu.
    wire zam_tik = komut_bitti && zam_kontrol[0] && (zam_periyot != 31'd0);
    // Oykunucu once bir dusurur, sonra sifira bakar: 0 ve 1 ayni sonucu verir.
    wire zam_dolu = zam_tik && (zam_sayac <= 31'd1);

    wire        kod_mu   = adres[30];
    wire [30:0] ofset    = {1'b0, adres[29:0]};
    wire        mmio_mu  = !kod_mu && (adres >= MMIO_TABAN) && (adres <= MMIO_TAVAN);
    wire        rom_mu   = kod_mu && (adres >= ROM_TABAN) &&
                           (adres < ROM_TABAN + ROM_BOYU);
    wire        veri_sinir_disi = !kod_mu && (ofset >= (1<<VERI_BITI));
    wire        kod_sinir_disi  = kod_mu  && (ofset >= (1<<KOD_BITI_SAY));

    // DMA adresi cekirdeginkiyle ayni kod cozucuden gecer.
    wire        dma_kod   = dma_adres[30];
    wire [30:0] dma_ofset = {1'b0, dma_adres[29:0]};
    wire        dma_mmio  = !dma_kod && (dma_adres >= MMIO_TABAN) &&
                            (dma_adres <= MMIO_TAVAN);
    wire        dma_rom   = dma_kod && (dma_adres >= ROM_TABAN) &&
                            (dma_adres < ROM_TABAN + ROM_BOYU);
    wire        dma_disi  = (!dma_kod && (dma_ofset >= (1<<VERI_BITI))) ||
                            ( dma_kod && (dma_ofset >= (1<<KOD_BITI_SAY)));
    // Bir istek tam olarak bir kez islenir: `dma_hazir` yuksekken tekrar
    // bakilmaz, cunku denetleyici istegi ancak darbeyi gordukten sonra indirir.
    wire        dma_al    = dma_istek && dma_yaz_mi && !dma_hazir;

    integer bekle;
    integer i;

    // MMIO okumasinin **tamamlandigi** cevrim: yikici etkiler buraya baglanir.
    wire mmio_okuma_bitti = istek && !hazir && !(bekle < BEKLEME) &&
                            mmio_mu && !getir && !yaz;
    wire klavye_cek    = mmio_okuma_bitti && (adres == 31'h0000_FE43) && klavye_var;
    wire girdi_okundu  = mmio_okuma_bitti && (adres == 31'h0000_FE44);
    wire klavye_it     = klavye_bas && !klavye_dolu;

    always @(posedge clk) begin
        if (rst) begin
            hazir <= 1'b0; hata <= 3'd0; bekle <= 0;
            uart_yaz <= 1'b0; cikis_istek <= 1'b0;
            sayac_komut_sifirla <= 1'b0;
            kod_yazma_izni <= 1'b0;
            zam_kontrol <= 31'd0; zam_periyot <= 31'd0; zam_sayac <= 31'd0;
            irq0_mandal <= 1'b0;
            baglam_kaydet <= 1'b0; baglam_yukle <= 1'b0; baglam_tcb <= 31'd0;
            klavye_bas_i <= 4'd0; klavye_son_i <= 4'd0; klavye_adet <= 5'd0;
            fare_x <= 16'd0; fare_y <= 16'd0; fare_dugme <= 2'd0;
            fare_mandal <= 1'b0;
            disk_yaz <= 1'b0; disk_adres <= 31'd0; disk_veri <= 31'd0;
            dma_hazir <= 1'b0; dma_hata <= 1'b0;
        end else begin
            hazir               <= 1'b0;
            uart_yaz            <= 1'b0;
            sayac_komut_sifirla <= 1'b0;
            hata                <= 3'd0;
            baglam_kaydet       <= 1'b0;
            baglam_yukle        <= 1'b0;
            disk_yaz            <= 1'b0;
            dma_hazir           <= 1'b0;
            dma_hata            <= 1'b0;

            // --- Zamanlayici: komut darbesiyle ilerler -----------------------
            if (zam_tik) begin
                if (zam_dolu) zam_sayac <= zam_periyot;
                else          zam_sayac <= zam_sayac - 31'd1;
            end
            if (zam_dolu && zam_kontrol[1]) irq0_mandal <= 1'b1;
            if (irq0_onay)                  irq0_mandal <= 1'b0;

            // --- Girdi: FIFO ve fare mandali ---------------------------------
            // Sayac tek yerden guncellenir; ayni cevrimde hem itme hem cekme
            // olabilir.
            if (klavye_it && !klavye_cek)      klavye_adet <= klavye_adet + 5'd1;
            else if (!klavye_it && klavye_cek) klavye_adet <= klavye_adet - 5'd1;
            if (klavye_it) begin
                klavye_fifo[klavye_son_i] <= klavye_glif;
                klavye_son_i <= klavye_son_i + 4'd1;
            end
            if (klavye_cek) klavye_bas_i <= klavye_bas_i + 4'd1;

            // Once okuma temizler, sonra kenar algilanir: ayni cevrimde
            // gelen olay kaybolmaz.
            if (girdi_okundu) fare_mandal <= 1'b0;
            if (fare_oynadi) begin
                fare_x      <= fare_x_i;
                fare_y      <= fare_y_i;
                fare_dugme  <= fare_dugme_i;
                fare_mandal <= 1'b1;
            end
            // cikis_istek darbe degil, mandal: bir kez kuruldu mu yuksek kalir.

            // DMA once: cekirdek o cevrim bekler.
            if (dma_al) begin
                dma_hazir <= 1'b1;
                if (dma_rom || dma_mmio || dma_disi ||
                    (dma_kod && !kod_yazma_izni)) begin
                    dma_hata <= 1'b1;
                end else if (dma_kod) begin
                    kod_ram[dma_ofset[KOD_BITI_SAY-1:0]] <= dma_veri;
                end else begin
                    veri_ram[dma_ofset[VERI_BITI-1:0]] <= dma_veri;
                end
            end else if (istek && !hazir) begin
                if (bekle < BEKLEME) begin
                    bekle <= bekle + 1;
                end else begin
                    bekle <= 0;
                    hazir <= 1'b1;

                    if (mmio_mu) begin
                        if (getir) begin
                            hata <= 3'd3;               // MMIO'dan komut getirilemez
                        end else if (yaz) begin
                            case (adres)
                                31'h0000_FE00: begin uart_yaz <= 1'b1; uart_veri <= yaz_veri[7:0]; end
                                31'h0000_FE04: begin cikis_istek <= 1'b1; cikis_kodu <= yaz_veri; end
                                31'h0000_FE09: sayac_komut_sifirla <= 1'b1;
                                31'h0000_FE15: kod_yazma_izni <= (yaz_veri != 31'd0);
                                31'h0000_FE10,
                                31'h0000_FE11,
                                31'h0000_FE12: begin
                                    disk_yaz   <= 1'b1;
                                    disk_adres <= adres;
                                    disk_veri  <= yaz_veri;
                                end
                                31'h0000_FE07: begin baglam_kaydet <= 1'b1; baglam_tcb <= yaz_veri; end
                                31'h0000_FE08: begin baglam_yukle  <= 1'b1; baglam_tcb <= yaz_veri; end
                                // Eski tek yazmacli arayuz: periyodu kurar ve
                                // zamanlayiciyi kesmeli kipte acar/kapatir.
                                // TAHLIYE biti korunur -- zaman dilimini
                                // degistirmek tahliye tercihini dusurmemeli.
                                31'h0000_FE05: begin
                                    zam_periyot <= yaz_veri;
                                    zam_sayac   <= yaz_veri;
                                    if (yaz_veri == 31'd0) begin
                                        zam_kontrol <= zam_kontrol & ~(ZAM_ETKIN | ZAM_IRQ);
                                        irq0_mandal <= 1'b0;
                                    end else begin
                                        zam_kontrol <= zam_kontrol | ZAM_ETKIN | ZAM_IRQ;
                                    end
                                end
                                31'h0000_FE50: begin
                                    zam_kontrol <= yaz_veri;
                                    if (yaz_veri[0] == 1'b0) irq0_mandal <= 1'b0;
                                end
                                31'h0000_FE51: zam_periyot <= yaz_veri;
                                31'h0000_FE52: zam_sayac   <= yaz_veri;
                                default: ;                // tanimsiz yazmalar etkisiz
                            endcase
                        end else begin
                            case (adres)
                                31'h0000_FE02: oku_veri <= 31'd1;           // TX hazir
                                31'h0000_FE03: oku_veri <= sayac_komut;     // ZAMANLAYICI
                                31'h0000_FE09: oku_veri <= sayac_komut;
                                31'h0000_FE0A: oku_veri <= sayac_dokulme;
                                31'h0000_FE0B: oku_veri <= sayac_dolma;
                                31'h0000_FE15: oku_veri <= {30'd0, kod_yazma_izni};
                                31'h0000_FE05: oku_veri <= zam_sayac;
                                31'h0000_FE52: oku_veri <= zam_sayac;
                                31'h0000_FE50: oku_veri <= zam_kontrol;
                                31'h0000_FE51: oku_veri <= zam_periyot;
                                31'h0000_FE10: oku_veri <= disk_sektor;
                                31'h0000_FE11: oku_veri <= disk_hedef;
                                31'h0000_FE13: oku_veri <= disk_durum;
                                31'h0000_FE14: oku_veri <= disk_kapasite;
                                // Ariza yordami patlama adresini buradan
                                // okur. 0xFE0E ile karistirilmamali: orasi
                                // KDON'un donecegi adres ve bir komut ileride.
                                31'h0000_FE0D: oku_veri <= tuzak_sk;
                                31'h0000_FE0E: oku_veri <= kesme_sk;
                                31'h0000_FE0F: oku_veri <= kesme_bayrak;
                                31'h0000_FE40: oku_veri <= {15'd0, fare_x};
                                31'h0000_FE41: oku_veri <= {15'd0, fare_y};
                                31'h0000_FE42: oku_veri <= {29'd0, fare_dugme};
                                // Yikici okuma: glif kuyruktan duser (bkz.
                                // `klavye_cek`). Kuyruk bossa 0 -- oykunucu
                                // de boyle yapiyor.
                                31'h0000_FE43: oku_veri <= klavye_var
                                    ? {24'd0, klavye_fifo[klavye_bas_i]}
                                    : 31'd0;
                                31'h0000_FE44: oku_veri <=
                                    {29'd0, fare_mandal, klavye_var};
                                default: oku_veri <= 31'd0;
                            endcase
                        end
                    end else if (rom_mu) begin
                        if (yaz) hata <= 3'd2;           // maske ROM hicbir kosulda yazilamaz
                        else     oku_veri <= rom[adres - ROM_TABAN];
                    end else if (veri_sinir_disi || kod_sinir_disi) begin
                        hata <= 3'd1;
                    end else if (kod_mu) begin
                        if (yaz && !kod_yazma_izni) hata <= 3'd2;
                        else if (yaz)               kod_ram[ofset[KOD_BITI_SAY-1:0]] <= yaz_veri;
                        else                        oku_veri <= kod_ram[ofset[KOD_BITI_SAY-1:0]];
                    end else begin
                        if (yaz) veri_ram[ofset[VERI_BITI-1:0]] <= yaz_veri;
                        else     oku_veri <= veri_ram[ofset[VERI_BITI-1:0]];
                    end
                end
            end
        end
    end

    // Program goruntusu sentez aninda gomulur; Gowin bunu BRAM ilk degeri
    // olarak isler. Simulasyonda testbench de ayni yolu kullanabilir.
    initial begin
        for (i = 0; i < (1<<VERI_BITI); i = i + 1) veri_ram[i] = 31'd0;
        for (i = 0; i < (1<<KOD_BITI_SAY); i = i + 1) kod_ram[i] = 31'd0;
        for (i = 0; i < ROM_BOYU; i = i + 1) rom[i] = 31'd0;
        for (i = 0; i < KLAVYE_BOYU; i = i + 1) klavye_fifo[i] = 7'd0;
`ifdef KOD_DOSYA
        $readmemh(`KOD_DOSYA, kod_ram);
`endif
`ifdef VERI_DOSYA
        $readmemh(`VERI_DOSYA, veri_ram);
`endif
    end

endmodule

`default_nettype wire
