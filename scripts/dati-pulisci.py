# SPDX-License-Identifier: MIT
# Pulisce i corpora scaricati in $RTIYC_DATI/scaricati → testi/<lingua>-<fonte>.txt
# (una frase per riga, 40–300 caratteri, solo caratteri che il motore sa disegnare).
# Solo sviluppo, non fa parte del programma. Uso:
#   $RTIYC_DATI/venv/bin/python3 -I dati-pulisci.py gutenberg | pleias | luoghi
#   gutenberg: manu/project_gutenberg it/de/fr/es/en, solo libri con autore morto prima del 1956
#   pleias:    Italian-PD (1815–1883) e German-PD (1850–1930), solo frasi con il 95% di parole comuni
#   luoghi:    GeoNames cities15000 + IT → lessico/elenchi/luoghi-geonames.txt (CC BY 4.0)
#   nomi:      nomi e cognomi di Wikidata (CC0, scaricati/wikidata/nomi-*.tsv) → lessico/elenchi/nomi-wikidata.txt
import collections, glob, io, os, re, sys, zipfile
import pyarrow.parquet as pq

D = os.environ.get("RTIYC_DATI") or os.path.expanduser("~/Desktop/RTIYC-addestramento")
S, T = os.path.join(D, "scaricati"), os.path.join(D, "testi")
# libri delle pagine di prova: il loro testo non entra nei corpora (misure gonfiate), vedi il file
_P = os.path.join(D, "confronto", "libri-di-prova.txt")
LIBRI_DI_PROVA = {l.strip() for l in open(_P, encoding="utf-8") if l.strip() and not l.startswith("#")} if os.path.exists(_P) else set()
# gli stessi caratteri di src/genera.rs (CARATTERI)
AMMESSI = set(" !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~"
              "àèéìíîòóùúÀÈÉÌÍÒÓÙÚâêôûäëïöüÄÖÜçÇñÑß«»‘’“”–—…€£°§•ªº"
              "áÁ¿¡œŒæÆÂÊÎÔÛËÏÿŸãõÃÕåÅøØ„‚‹›")
SOST = str.maketrans({"ſ": "s", "‐": "-", "‑": "-", "‒": "-", "−": "-", " ": " ", " ": " ", " ": " ", "´": "'"})
PAROLA = re.compile(r"[A-Za-zÀ-ÖØ-öø-ÿŒœŸ]+(?:['’][A-Za-zÀ-ÖØ-öø-ÿŒœŸ]+)?")
PUNT_PRIMA = re.compile(r"\s+([,.;:!?»)\]])")
PUNT_DOPO = re.compile(r"([«(\[])\s+")
APOS = re.compile(r"(\w)['’]\s+(\w)")
# righe di servizio di Gutenberg e dei correttori volontari, non testo del libro
SERVIZIO = re.compile(r"Gutenberg|Produced by|Proofread|Distributed|pgdp|http|www\.|Internet Archive|transcriber|e-?text|ebook", re.I)
FINE_FRASE = re.compile(r"(?<=[.!?»])\s+(?=[A-ZÀ-ÖØ-Þ«\"—–])")


def frasi(testo):
    """Paragrafi → frasi pulite (parole spezzate a fine riga rimesse insieme)."""
    for p in re.split(r"\n\s*\n", testo):
        p = re.sub(r"-\s*\n\s*(?=[a-zà-ÿ])", "", p)
        p = re.sub(r"_(\S[^_]*?)_", r"\1", p)  # _corsivo_ di Gutenberg
        p = re.sub(r"\s+", " ", p.translate(SOST)).strip()
        p = PUNT_PRIMA.sub(r"\1", p); p = PUNT_DOPO.sub(r"\1", p); p = APOS.sub(r"\1'\2", p)
        for x in FINE_FRASE.split(p):
            x = x.strip()
            if 40 <= len(x) <= 300 and all(c in AMMESSI for c in x):
                yield x


def buona(x, voc=None, soglia=0):
    toks = PAROLA.findall(x)
    if len(toks) < 6:
        return False
    lettere = sum(c.isalpha() for c in x)
    if lettere / len(x) < 0.78 or sum(c.isupper() for c in x) / max(1, lettere) > 0.30:
        return False
    if voc is not None and sum(voc[w.lower()] >= soglia for w in toks) / len(toks) < 0.95:
        return False
    return True


def vocabolario(percorso):
    v = collections.Counter()
    if os.path.exists(percorso):
        for r in open(percorso, encoding="utf-8"):
            for w in PAROLA.findall(r):
                v[w.lower()] += 1
    return v


def gutenberg():
    anni = {}
    for r in open(os.path.join(S, "gutenberg-meta", "anni-morte-completo.tsv")):
        i, a = r.rstrip("\n").split("\t")
        if a.strip():
            try:
                anni[i.strip()] = int(float(a))
            except ValueError:
                pass
    print("anni di morte noti:", len(anni))
    for lingua in ("it", "de", "fr", "es", "en"):
        file = sorted(glob.glob(os.path.join(S, "gutenberg-manu", lingua + "-*.parquet")))
        if not file:
            continue
        out = open(os.path.join(T, lingua + "-gutenberg.txt.tmp"), "w", encoding="utf-8")
        el = open(os.path.join(T, lingua + "-gutenberg-elenco.tsv"), "w", encoding="utf-8")
        el.write("id\tanno_morte_autore\tfrasi_tenute\n")
        libri = scartati = tot = 0
        visti = set()
        for fn in file:
            for b in pq.ParquetFile(fn).iter_batches(batch_size=64, columns=["id", "text"]):
                for i, testo in zip(b.column(0).to_pylist(), b.column(1).to_pylist()):
                    i = str(i).split("-")[0]  # «44722-0» → numero del libro; più file per libro (codifiche)
                    if i in visti:
                        continue
                    visti.add(i)
                    if "PG" + i in LIBRI_DI_PROVA:
                        continue
                    a = anni.get("PG" + i)
                    if a is None or a > 1955:  # pubblico dominio UE: autore morto da oltre 70 anni
                        scartati += 1
                        continue
                    # solo il libro, senza la licenza di Project Gutenberg in testa e in coda
                    m = re.search(r"\*\*\* ?START OF (THE|THIS) PROJECT GUTENBERG[^\n]*\n", testo)
                    if m:
                        testo = testo[m.end():]
                    m = re.search(r"\*\*\* ?END OF (THE|THIS) PROJECT GUTENBERG|End of (the )?Project Gutenberg", testo)
                    if m:
                        testo = testo[:m.start()]
                    testo = testo.replace("\r\n", "\n")
                    n = 0
                    for x in frasi(testo):
                        if buona(x) and not SERVIZIO.search(x):
                            out.write(x + "\n"); n += 1
                    el.write("%s\t%d\t%d\n" % (i, a, n))
                    libri += 1; tot += n
        out.close(); el.close()
        os.replace(os.path.join(T, lingua + "-gutenberg.txt.tmp"), os.path.join(T, lingua + "-gutenberg.txt"))
        print(lingua, "libri tenuti", libri, "scartati (autore recente o sconosciuto)", scartati, "frasi", tot, flush=True)


def anno(x):
    """Anno di stampa: intero in Italian-PD, testo («1910») in German-PD."""
    if isinstance(x, int):
        return x
    m = re.search(r"\d{4}", str(x)) if x is not None else None
    return int(m.group()) if m else None


def pleias():
    lavori = [("it", "italian_pd_*.parquet", 1815, 1883, "it-libri-1815-1883-parte2", "it-europarl.txt"),
              ("de", "german_pd_*.parquet", 1850, 1930, "de-libri-1850-1930", None)]
    for lingua, schema, dal, al, nome, moderno in lavori:
        file = sorted(glob.glob(os.path.join(S, "pleias", schema)))
        if not file:
            continue
        # parole comuni: frequenti nei libri stessi, o presenti in un testo pulito (Europarl, Gutenberg)
        voc_pulito = vocabolario(os.path.join(T, lingua + "-gutenberg.txt"))
        if moderno:
            voc_pulito.update(vocabolario(os.path.join(T, moderno)))
        voc = collections.Counter()
        for fn in file:
            for b in pq.ParquetFile(fn).iter_batches(batch_size=64, columns=["publication_date", "text"]):
                for d, testo in zip(b.column(0).to_pylist(), b.column(1).to_pylist()):
                    d = anno(d)
                    if d is not None and dal <= d <= al:
                        for w in PAROLA.findall(testo or ""):  # qualche libro non ha testo
                            voc[w.lower()] += 1
        comune = collections.Counter({w: 1 for w, c in voc.items() if c >= 150})
        comune.update({w: 1 for w, c in voc_pulito.items() if c >= 5})
        print(lingua, "parole comuni:", len(comune), flush=True)
        out = open(os.path.join(T, nome + ".txt.tmp"), "w", encoding="utf-8")
        el = open(os.path.join(T, nome + "-elenco.tsv"), "w", encoding="utf-8")
        el.write("identifier\tcreator\ttitle\tpublication_date\tfrasi_tenute\n")
        libri = tot = 0
        for fn in file:
            for b in pq.ParquetFile(fn).iter_batches(batch_size=64, columns=["identifier", "creator", "title", "publication_date", "text"]):
                for r in b.to_pylist():
                    d = anno(r["publication_date"])
                    if d is None or not (dal <= d <= al) or r["identifier"] in LIBRI_DI_PROVA:
                        continue
                    n = 0
                    for x in frasi(r["text"] or ""):
                        if buona(x, comune, 1):
                            out.write(x + "\n"); n += 1
                    pulito = lambda s: (s or "").replace("\t", " ").replace("\n", " ")[:120]
                    el.write("%s\t%s\t%s\t%s\t%d\n" % (r["identifier"], pulito(r["creator"]), pulito(r["title"]), d, n))
                    libri += 1; tot += n
        out.close(); el.close()
        os.replace(os.path.join(T, nome + ".txt.tmp"), os.path.join(T, nome + ".txt"))
        print(lingua, "libri", libri, "frasi", tot, flush=True)


def luoghi():
    nomi = set()
    for z in ("cities15000.zip", "IT.zip"):
        with zipfile.ZipFile(os.path.join(S, "geonames", z)) as f:
            txt = [n for n in f.namelist() if n.endswith(".txt") and not n.startswith("readme")][0]
            for r in io.TextIOWrapper(f.open(txt), encoding="utf-8"):
                c = r.rstrip("\n").split("\t")
                if len(c) < 15:
                    continue
                # IT: solo centri abitati, regioni e province, monti, fiumi, laghi (classi P, A, T, H)
                if z == "IT.zip" and c[6] not in ("P", "A", "T", "H"):
                    continue
                voci = [c[1]]
                if z == "cities15000.zip" or c[6] in ("P", "A"):
                    # nomi in altre lingue: solo quelli scritti da nome proprio (non le trascrizioni
                    # da altri alfabeti in minuscolo, come «karubuko»)
                    voci += [x for x in c[3].split(",") if x[:1].isupper() and "'" not in x and len(x) >= 3]
                for v in voci:
                    v = v.strip().translate(SOST)
                    if v and len(v) <= 60 and all(ch in AMMESSI for ch in v) and any(ch.isalpha() for ch in v):
                        nomi.add(v)
    os.makedirs(os.path.join(D, "lessico", "elenchi"), exist_ok=True)
    p = os.path.join(D, "lessico", "elenchi", "luoghi-geonames.txt")
    with open(p + ".tmp", "w", encoding="utf-8") as f:
        for n in sorted(nomi):
            f.write(n + "\n")
    os.replace(p + ".tmp", p)
    print("luoghi:", len(nomi), "→", p)


def nomi():
    # TSV della query SPARQL «?x wdt:P31 wd:<classe> ; wdt:P1705 ?n» (nome nella lingua d'origine)
    out = set()
    for fn in sorted(glob.glob(os.path.join(S, "wikidata", "nomi-*.tsv"))):
        for r in open(fn, encoding="utf-8"):
            m = re.match(r'^"(.*)"@[a-z-]+\s*$', r)
            if not m:
                continue
            v = m.group(1).translate(SOST).strip()
            if 3 <= len(v) <= 40 and v[0].isupper() and all(ch in AMMESSI for ch in v):
                out.add(v)
    p = os.path.join(D, "lessico", "elenchi", "nomi-wikidata.txt")
    with open(p + ".tmp", "w", encoding="utf-8") as f:
        for n in sorted(out):
            f.write(n + "\n")
    os.replace(p + ".tmp", p)
    print("nomi:", len(out), "→", p)


{"gutenberg": gutenberg, "pleias": pleias, "luoghi": luoghi, "nomi": nomi}[sys.argv[1]]()
