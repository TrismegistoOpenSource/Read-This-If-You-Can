#!/bin/bash
# SPDX-License-Identifier: MIT
# Prepara il pacchetto del motore in WebAssembly, quello che usa Neuron (cartella <dest>):
#   motore.wasm, modello.bin.gz, lessico.txt.gz, contesto.bin.gz, pacchetto.json, SHA256SUMS
# pacchetto.json ha le impronte dei file NON compressi: Neuron li scompatta e le controlla.
#   bash scripts/pacchetto-wasm.sh <dest>
# Modello e lessico: quelli in $RTIYC_DATI (predefinito ~/Desktop/RTIYC-addestramento). Serve il target wasm32-unknown-unknown.
set -euo pipefail
cd "$(dirname "$0")/.."
DEST="${1:?uso: bash scripts/pacchetto-wasm.sh <cartella>}"
DATI="${RTIYC_DATI:-$HOME/Desktop/RTIYC-addestramento}"
MODELLO="$DATI/modelli-lstm/definitivo.bin"
LESSICO="$DATI/lessico/lessico.txt"
CONTESTO="$DATI/lessico/contesto.bin"
VERSIONE="$(sed -n 's/^version = "\(.*\)"/\1/p' wasm/Cargo.toml | head -1)"
# versione del modello, scritta nel file (RTIYC003, la mette rtiyc-modello --versione): un modello senza non si pubblica
[ "$(head -c 8 "$MODELLO")" = RTIYC003 ] || { echo "il modello non ha versione: rtiyc-modello <modello> --versione X.Y.Z --uscita <nuovo>"; exit 1; }
LV="$(od -An -t u4 -j 16 -N 4 "$MODELLO" | tr -d ' ')"
VMODELLO="$(dd if="$MODELLO" bs=1 skip=20 count="$LV" 2>/dev/null)"
[[ "$VMODELLO" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "versione del modello non valida: $VMODELLO"; exit 1; }
export CARGO_TARGET_DIR="$HOME/Library/Caches/rtiyc-cargo/wasm"
(cd wasm && RUSTFLAGS="-C target-feature=+simd128" cargo build --release --target wasm32-unknown-unknown)
sha() { shasum -a 256 "$1" | cut -d' ' -f1; }
mkdir -p "$DEST"
cp "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/rtiyc_wasm.wasm" "$DEST/motore.wasm"
for f in "$MODELLO:modello.bin" "$LESSICO:lessico.txt" "$CONTESTO:contesto.bin"; do
  gzip -6 -c "${f%%:*}" > "$DEST/${f##*:}.gz"
done
# lingue del lessico (riga ##lingue), in codici di tre lettere
LINGUE="$(head -1 "$LESSICO" | tr '\t' '\n' | sed -n 's/^de$/"deu"/p;s/^en$/"eng"/p;s/^es$/"spa"/p;s/^fr$/"fra"/p;s/^it$/"ita"/p' | paste -sd, -)"
cat > "$DEST/pacchetto.json" <<J
{
  "motore": "rtiyc",
  "versione": "$VERSIONE",
  "modello": "$VMODELLO",
  "abi": 1,
  "lingue": [$LINGUE],
  "file": {
    "motore.wasm": "$(sha "$DEST/motore.wasm")",
    "modello.bin": "$(sha "$MODELLO")",
    "lessico.txt": "$(sha "$LESSICO")",
    "contesto.bin": "$(sha "$CONTESTO")"
  }
}
J
(cd "$DEST" && shasum -a 256 pacchetto.json motore.wasm modello.bin.gz lessico.txt.gz contesto.bin.gz > SHA256SUMS)
echo "pacchetto pronto in $DEST ($(du -sh "$DEST" | cut -f1))"
