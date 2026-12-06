# SPDX-License-Identifier: MIT
# Elenco dei caratteri a licenza OFL scaricati (da METADATA.pb di Google Fonts): famiglia, categoria, file, peso, stile, se variabile.
import os, re, json, sys
RAD = os.environ.get("RTIYC_DATI") or os.path.expanduser("~/Desktop/RTIYC-addestramento")
OFL = os.path.join(RAD, "google-fonts", "ofl")
out = []
for fam in sorted(json.load(open(os.path.join(RAD, "fonts-scelti.json")))):
    t = open(os.path.join(OFL, fam, "METADATA.pb")).read()
    cat = re.search(r'category: "([A-Z_]+)"', t).group(1)
    voci = re.findall(r'fonts \{\s*name: "([^"]*)"\s*style: "([a-z]+)"\s*weight: (\d+)\s*filename: "([^"]+)"', t)
    files = []
    for nome, stile, peso, fn in voci:
        p = os.path.join(OFL, fam, fn)
        if os.path.exists(p):
            files.append({"file": f"ofl/{fam}/{fn}", "stile": stile, "peso": int(peso), "variabile": "[" in fn, "bytes": os.path.getsize(p)})
    if files:
        out.append({"famiglia": fam, "categoria": cat, "licenza": f"ofl/{fam}/OFL.txt", "file": files})
json.dump(out, open(os.path.join(RAD, "fonts-catalogo.json"), "w"), ensure_ascii=False, indent=1)
n = sum(len(f["file"]) for f in out)
print(len(out), "famiglie,", n, "file TTF con voce nei metadati")
