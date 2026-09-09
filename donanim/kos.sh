#!/bin/sh
# kos.sh <ad> [bekleme] -- RTL cekirdegini bir program goruntusuyle kosturur.
AD=${1:-tam_akis}
BEK=${2:-0}
iverilog -g2012 -o /tmp/cek_$AD.out \
  -DKOD_DOSYA=\"tb/${AD}_kod.hex\" \
  -DVERI_DOSYA=\"tb/${AD}_veri.hex\" \
  -DGIRIS=31\'h40000000 \
  -DBEKLEME=$BEK \
  -DAZAMI_CEVRIM=20000000 \
  pencere.v alu.v bolucu.v cekirdek.v bellek.v tb/cekirdek_tb.v || exit 1
vvp /tmp/cek_$AD.out
