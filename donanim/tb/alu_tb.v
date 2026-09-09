// alu_tb.v -- ALU ve bolucunun ALTIN MODELE karsi sinanmasi.
//
// Beklenen degerleri bu testbench hesaplamaz: `donanim/tb/alu_vektor.txt`
// dosyasi oykunucunun kendisi kosturularak uretilir
// (`cargo test --lib donanim_vektor -- --ignored`). Yani RTL, 453 testle
// kilitli davranisa karsi sinaniyor.
//
// Satir bicimi:  opkod a b tuzak sonuc   (hepsi onaltilik)

`timescale 1ns / 1ps
`default_nettype none

module alu_tb;

    reg         clk = 0;
    reg         rst = 1;

    reg  [5:0]  opkod;
    reg  [30:0] a, b;
    wire [30:0] alu_sonuc;
    wire        bolme, gecersiz;

    reg         bol_basla = 0;
    wire [30:0] bol_sonuc;
    wire        bol_bitti, bol_mesgul, bol_tuzak;

    integer dosya, okunan, satir = 0, hata = 0;
    integer v_op, v_a, v_b, v_tuzak, v_sonuc;
    reg [30:0] bulunan;
    reg        bulunan_tuzak;

    alu u_alu (
        .opkod(opkod), .a(a), .b(b),
        .sonuc(alu_sonuc), .bolme(bolme), .gecersiz(gecersiz)
    );

    bolucu u_bol (
        .clk(clk), .rst(rst), .basla(bol_basla),
        .kalan_mi(opkod == 6'h0C),
        .bolunen(a), .bolen(b),
        .sonuc(bol_sonuc), .bitti(bol_bitti),
        .mesgul(bol_mesgul), .tuzak_sifir(bol_tuzak)
    );

    always #5 clk = ~clk;

    initial begin
        repeat (3) @(negedge clk);
        rst = 0;

        dosya = $fopen("tb/alu_vektor.txt", "r");
        if (dosya == 0) begin
            $display("alu_tb: alu_vektor.txt acilamadi");
            $finish;
        end

        while (!$feof(dosya)) begin
            okunan = $fscanf(dosya, "%h %h %h %d %h\n",
                             v_op, v_a, v_b, v_tuzak, v_sonuc);
            if (okunan == 5) begin
                satir = satir + 1;
                @(negedge clk);
                opkod = v_op[5:0];
                a     = v_a[30:0];
                b     = v_b[30:0];
                #1;

                if (bolme) begin
                    // Cok cevrimli birim
                    @(negedge clk);
                    bol_basla = 1;
                    @(negedge clk);
                    bol_basla = 0;
                    while (!bol_bitti) @(negedge clk);
                    bulunan       = bol_sonuc;
                    bulunan_tuzak = bol_tuzak;
                end else begin
                    bulunan       = alu_sonuc;
                    bulunan_tuzak = 1'b0;
                end

                if (v_tuzak == 1) begin
                    if (!bulunan_tuzak) begin
                        $display("HATA satir %0d: op=%02h a=%08h b=%08h tuzak beklendi",
                                 satir, v_op, v_a, v_b);
                        hata = hata + 1;
                    end
                end else if (bulunan_tuzak || bulunan !== v_sonuc[30:0]) begin
                    $display("HATA satir %0d: op=%02h a=%08h b=%08h -> %08h (beklenen %08h)",
                             satir, v_op, v_a, v_b, bulunan, v_sonuc);
                    hata = hata + 1;
                    if (hata > 12) begin
                        $display("... cok fazla hata, duruluyor");
                        $finish;
                    end
                end
            end
        end
        $fclose(dosya);

        $display("alu_tb: %0d vektor, %0d hata%s", satir, hata,
                 (hata == 0) ? " -- TAMAM" : "");
        $finish;
    end

    initial begin
        #50000000;
        $display("alu_tb: ZAMAN ASIMI (satir %0d)", satir);
        $finish;
    end

endmodule

`default_nettype wire
