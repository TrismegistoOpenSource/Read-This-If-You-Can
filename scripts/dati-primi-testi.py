# Pulisce i testi liberi scaricati (solo sviluppo, non fa parte del sorgente).
import pyarrow.parquet as pq, re, collections, sys, os, tarfile, io, csv
D = os.path.join(os.environ.get("RTIYC_DATI") or os.path.expanduser("~/Desktop/RTIYC-addestramento"), "testi")
PAROLA = re.compile(r"[A-Za-zÀ-ÖØ-öø-ÿ]+(?:['’][A-Za-zÀ-ÖØ-öø-ÿ]+)?")
# --- Europarl (moderno): già pulito, serve solo il vocabolario ---
voc_eu = collections.Counter()
for r in open(os.path.join(D, "it-europarl.txt")):
    for w in PAROLA.findall(r): voc_eu[w.lower()] += 1
# --- libri: passata 1, frequenze ---
FILES = ["italian_pd_10.parquet", "italian_pd_50.parquet"]
DAL, AL = 1815, 1883
libri = []
voc = collections.Counter()
for fn in FILES:
    tab = pq.ParquetFile(os.path.join(D, fn)).read()
    for r in tab.to_pylist():
        if r["publication_date"] is None or not (DAL <= r["publication_date"] <= AL): continue
        libri.append(r)
        # righe: gli a capo sono diventati 3 o più spazi
        for w in PAROLA.findall(r["text"]): voc[w.lower()] += 1
print("libri tenuti per data:", len(libri), "parole:", sum(voc.values()))
def valida(w): return voc[w] >= 150 or voc_eu[w] >= 5
PUNT_PRIMA = re.compile(r"\s+([,.;:!?»)\]])")
PUNT_DOPO = re.compile(r"([«(\[])\s+")
APOS = re.compile(r"(\w)['’]\s+(\w)")
FINE_FRASE = re.compile(r"(?<=[.!?])\s+(?=[A-ZÀ-ÖØ-Þ«\"])")
out = open(os.path.join(D, "it-libri-1815-1883.txt"), "w")
meta = open(os.path.join(D, "it-libri-1815-1883-elenco.tsv"), "w")
meta.write("identifier\tcreator\ttitle\tpublication_date\tword_count\tfrasi_tenute\n")
tot = 0
for r in libri:
    paragrafi = re.split(r"\n\s*\n", r["text"])
    tenute = 0
    for p in paragrafi:
        p = re.sub(r"-\s*\n\s*(?=[a-zà-ÿ])", "", p)        # parola spezzata a fine riga
        p = re.sub(r"\s+", " ", p).strip()
        p = PUNT_PRIMA.sub(r"\1", p); p = PUNT_DOPO.sub(r"\1", p); p = APOS.sub(r"\1'\2", p)
        for x in FINE_FRASE.split(p):
            x = x.strip()
            if len(x) < 40 or len(x) > 300: continue
            toks = PAROLA.findall(x)
            if len(toks) < 6: continue
            lettere = sum(c.isalpha() for c in x)
            if lettere / len(x) < 0.82: continue
            ok = sum(valida(w.lower()) for w in toks)
            if ok / len(toks) < 0.95: continue
            if sum(1 for c in x if c.isupper()) / max(1, lettere) > 0.30: continue
            out.write(x + "\n"); tenute += 1
    tot += tenute
    meta.write("%s\t%s\t%s\t%s\t%s\t%d\n" % (r["identifier"], (r["creator"] or "").replace("\t", " "), (r["title"] or "").replace("\t", " ").replace("\n", " ")[:120], r["publication_date"], r["word_count"], tenute))
print("frasi pulite tenute:", tot)
