#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
#
# Pubblica il pacchetto del motore (quello di scripts/pacchetto-wasm.sh) come release v<versione del motore> di questo
# repository: lo scaricano Neuron (al primo avvio e per gli aggiornamenti) e la build della GUI. Carica file su
# GitHub: è un atto di pubblicazione, LO LANCIA L'UTENTE, dopo il push del ramo e del tag.
#
#   bash scripts/pubblica-pacchetto.sh <cartella del pacchetto>
#
# Asset della release: pacchetto.json, motore.wasm, modello.bin.gz, lessico.txt.gz, contesto.bin.gz e SHA256SUMS.txt
# (impronte dei file così come si scaricano). Poi la firma: bash scripts/firma-release.sh <repo> <tag>.
set -euo pipefail
cd "$(dirname "$0")/.."
SRC="${1:?uso: bash scripts/pubblica-pacchetto.sh <cartella del pacchetto>}"
REPO=TrismegistoOpenSource/Read-This-If-You-Can
FILE="pacchetto.json motore.wasm modello.bin.gz lessico.txt.gz contesto.bin.gz"
command -v gh >/dev/null || { echo "serve la GitHub CLI (gh), già autenticata" >&2; exit 1; }
sha() { if command -v sha256sum >/dev/null; then sha256sum < "$1"; else shasum -a 256 < "$1"; fi | cut -d' ' -f1; }

for f in $FILE; do [ -s "$SRC/$f" ] || { echo "manca $SRC/$f" >&2; exit 1; }; done
campo() { sed -n "s/.*\"$1\": *\"\([^\"]*\)\".*/\1/p" "$SRC/pacchetto.json" | head -1; }
V="$(campo versione)"; M="$(campo modello)"
[ -n "$V" ] && [ -n "$M" ] || { echo "pacchetto.json senza versione del motore o del modello" >&2; exit 1; }
[ "$V" = "$(sed -n 's/^version = "\(.*\)"/\1/p' wasm/Cargo.toml | head -1)" ] \
  || { echo "il pacchetto è del motore $V, il sorgente è un'altra versione: rifare scripts/pacchetto-wasm.sh" >&2; exit 1; }
TAG="v$V"
# il motore.wasm del pacchetto deve essere quello dichiarato in pacchetto.json (gli altri sono compressi: li controlla Neuron)
[ "$(sha "$SRC/motore.wasm")" = "$(campo motore.wasm)" ] || { echo "motore.wasm diverso da pacchetto.json" >&2; exit 1; }
git rev-parse -q --verify "refs/tags/$TAG" >/dev/null || { echo "manca il tag $TAG in locale" >&2; exit 1; }
[ -n "$(git ls-remote --tags origin "refs/tags/$TAG")" ] || { echo "il tag $TAG non è ancora su GitHub: prima il push" >&2; exit 1; }

L="$(mktemp -d)"
trap 'rm -rf "$L"' EXIT
for f in $FILE; do cp "$SRC/$f" "$L/$f"; done
(cd "$L" && for f in $FILE; do echo "$(sha "$f")  $f"; done > SHA256SUMS.txt)
cat "$L/SHA256SUMS.txt"
# shellcheck disable=SC2086
gh release create "$TAG" -R "$REPO" --verify-tag --latest \
  --title "read-this-if-you-can $V, modello rtiyc $M" \
  --notes "Motore OCR read-this-if-you-can $V (WebAssembly) con il modello rtiyc $M, il lessico e il contesto del correttore. Lo usano Neuron e Read This If You Can GUI. Citazioni obbligatorie per modello e lessico: GeoNames, geonames.org (CC BY 4.0); © Unione europea – Fonte: Parlamento europeo." \
  $(for f in $FILE; do echo "$L/$f"; done) "$L/SHA256SUMS.txt"
echo "release $TAG pubblicata. Ora la firma:  bash scripts/firma-release.sh $REPO $TAG"
