#!/bin/bash
# SPDX-License-Identifier: MIT
# Addestramento del motore, da solo, fuori dal workspace (macOS).
#
#   bash scripts/addestra.sh avvia     compila, copia il programma in ~/Library/Caches/rtiyc-cargo/bin e lo avvia in sottofondo
#   bash scripts/addestra.sh stato     passo, errore di prova, ultime righe del registro
#   bash scripts/addestra.sh ferma     si ferma pulito al prossimo passo (salva prima)
#
# Riprende sempre da dove era rimasto (<cartella>/ultimo.bin + ultimo.adam).
# Dati: $RTIYC_DATI (predefinito ~/Desktop/RTIYC-addestramento). MODELLI=<nome> usa $RTIYC_DATI/<nome>
# (predefinito modelli-lettere, la corsa da cui viene il modello definitivo; modelli-lstm/definitivo.bin è il modello in uso).
# PARTI_DA=<modello.bin> alla prima partenza copia gli strati uguali da quel modello.
# ALTRO="<opzioni>" passa opzioni in più a rtiyc-addestra (es. "--passi-max 31665",
# "--righe-vere <cartella> --discesa 3000").
# Un corpus nuovo in $RTIYC_DATI/testi/*.txt entra da solo entro 200 passi.
set -euo pipefail
cd "$(dirname "$0")/.."
DATI="${RTIYC_DATI:-$HOME/Desktop/RTIYC-addestramento}"
OUT="$DATI/${MODELLI:-modelli-lettere}"
BIN="$HOME/Library/Caches/rtiyc-cargo/bin"
FILI="${FILI:-8}"
mkdir -p "$OUT" "$BIN"

vivo() { [ -f "$OUT/pid" ] && kill -0 "$(cat "$OUT/pid")" 2>/dev/null; }

case "${1:-stato}" in
  avvia)
    if vivo; then echo "già in corsa (pid $(cat "$OUT/pid"))"; exit 0; fi
    export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR="$HOME/Library/Caches/rtiyc-cargo/addestra" RUSTFLAGS="-C target-cpu=native"
    cargo build --release --quiet
    # copia stabile: ricompilare non tocca il programma che sta girando
    cp "$CARGO_TARGET_DIR/release/rtiyc-addestra" "$BIN/rtiyc-addestra.nuovo"
    mv -f "$BIN/rtiyc-addestra.nuovo" "$BIN/rtiyc-addestra"
    rm -f "$OUT/FERMA"
    # sessione nuova (setsid): chiudere il terminale non lo ferma
    perl -MPOSIX -e 'POSIX::setsid(); exec @ARGV or die' -- \
      nohup caffeinate -i nice -n 10 "$BIN/rtiyc-addestra" --dati "$DATI" --uscita "$OUT" --fili "$FILI" --lotto 64 ${PARTI_DA:+--parti-da "$PARTI_DA"} ${ALTRO:-} \
      >> "$OUT/console.log" 2>&1 < /dev/null &
    echo $! > "$OUT/pid"
    disown || true
    echo "avviato (pid $(cat "$OUT/pid")); registro: $OUT/registro.log"
    ;;
  ferma)
    if ! vivo; then echo "non è in corsa"; exit 0; fi
    touch "$OUT/FERMA"
    echo "chiesto l'arresto: salva e si ferma entro un passo (pochi secondi)"
    ;;
  stato)
    if vivo; then echo "in corsa (pid $(cat "$OUT/pid"))"; else echo "fermo"; fi
    [ -f "$OUT/stato.txt" ] && cat "$OUT/stato.txt"
    [ -f "$OUT/registro.log" ] && tail -n 5 "$OUT/registro.log"
    ;;
  *) echo "uso: bash scripts/addestra.sh avvia|stato|ferma"; exit 2 ;;
esac
