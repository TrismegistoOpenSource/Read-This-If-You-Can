#!/bin/bash
# SPDX-License-Identifier: MIT
# Scarica i corpora del 04/12/2026 in $RTIYC_DATI/scaricati (predefinito ~/Desktop/RTIYC-addestramento), con verifica SHA-256
# (oid LFS di Hugging Face). Riprende i file a metà (.parz); salta quelli già finiti.
# Solo sviluppo. Uso: bash scripts/dati-scarica.sh   (scrive «FINITO» o «ERRORI» in fondo)
set -u
S="${RTIYC_DATI:-$HOME/Desktop/RTIYC-addestramento}/scaricati"
mkdir -p "$S/pleias" "$S/gutenberg-manu" "$S/geonames"
errori=0
prendi() { # url destinazione sha
  for t in 1 2 3; do
    curl -sSfL --retry 3 -C - -o "$2.parz" "$1" && break
  done
  h=$(shasum -a 256 "$2.parz" | cut -d' ' -f1)
  if [ -n "$3" ] && [ "$h" != "$3" ]; then echo "SHA DIVERSO $2 $h"; errori=1; return 1; fi
  mv "$2.parz" "$2"; echo "ok $2 $h"
}
HF=https://huggingface.co/datasets
python3 -I - > "$S/elenco-scarico.tsv" <<'PY'
import json,urllib.request
def oid(ds,path):
    v=json.load(urllib.request.urlopen(f"https://huggingface.co/api/datasets/{ds}/tree/main"))
    return [f for f in v if f['path']==path][0]['lfs']['oid']
for ds,p in [("PleIAs/Italian-PD","italian_pd_1.parquet"),("PleIAs/Italian-PD","italian_pd_97.parquet"),("PleIAs/Italian-PD","italian_pd_100.parquet"),("PleIAs/German-PD","german_pd_0.parquet")]:
    print(ds,p,"pleias",oid(ds,p),sep="\t")
v=json.load(urllib.request.urlopen("https://huggingface.co/api/datasets/manu/project_gutenberg/tree/main/data"))
for f in v:
    n=f['path'].split('/')[-1]
    # inglese (dal 04/12/2026): 4 file su 52 (~0,9 GB), bastano per lessico e righe sintetiche
    if n[:2] in ('it','de','fr','es') or n[:9] in ('en-00000-','en-00001-','en-00002-','en-00003-'):
        print("manu/project_gutenberg",f['path'],"gutenberg-manu",f['lfs']['oid'],sep="\t")
PY
while IFS=$'\t' read -r ds p dir sha; do
  out="$S/$dir/$(basename "$p")"
  [ -f "$out" ] && { echo "già $out"; continue; }
  prendi "$HF/$ds/resolve/main/$p" "$out" "$sha"
done < "$S/elenco-scarico.tsv"
for g in cities15000.zip IT.zip; do
  [ -f "$S/geonames/$g" ] || prendi "https://download.geonames.org/export/dump/$g" "$S/geonames/$g" ""
done
[ "$errori" = 0 ] && echo FINITO || echo ERRORI
