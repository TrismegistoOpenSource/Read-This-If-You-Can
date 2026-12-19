#!/bin/bash
# SPDX-License-Identifier: MIT
# Dopo dati-scarica.sh: pulisce Gutenberg e PleIAs, poi ricostruisce il lessico (vecchio salvato
# con la data). Si ferma se lo scaricamento è finito male. Solo sviluppo.
# Uso: bash scripts/dati-catena.sh <pid di dati-scarica.sh, o 0 se già finito>
set -u
D="${RTIYC_DATI:-$HOME/Desktop/RTIYC-addestramento}"; SC="$(cd "$(dirname "$0")" && pwd)"
PY="$D/venv/bin/python3 -I"
LOG="$D/scaricati/scarica.log"
while [ "${1:-0}" != 0 ] && kill -0 "$1" 2>/dev/null; do sleep 30; done
grep -q "^FINITO" "$LOG" || { echo "scaricamento non finito bene: vedi $LOG"; exit 1; }
if grep -q "SHA DIVERSO" "$LOG" || ls "$D"/scaricati/*/*.parz >/dev/null 2>&1; then echo "file incompleti o SHA diversi: vedi $LOG"; exit 1; fi
echo "== scaricato $(date)"
$PY "$SC/dati-pulisci.py" gutenberg || exit 1
echo "== gutenberg pulito $(date)"
$PY "$SC/dati-pulisci.py" pleias || exit 1
echo "== pleias pulito $(date)"
[ -f "$D/lessico/lessico.txt" ] && cp "$D/lessico/lessico.txt" "$D/lessico/lessico-$(date +%Y%m%d-%H%M).txt"
nice -n 5 "$D/bin/rtiyc-lessico" --testi "$D/testi" --elenchi "$D/lessico/elenchi" --uscita "$D/lessico/lessico.txt" || exit 1
echo "== lessico fatto $(date)"
