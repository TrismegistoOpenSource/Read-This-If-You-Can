# SPDX-License-Identifier: MIT
# Anno di morte delle persone di ogni libro di Project Gutenberg, dal catalogo ufficiale
# (pg_catalog.csv, mirror gutenberg.pglaf.org: www.gutenberg.org non risponde da questo Mac).
# Per ogni libro conta TUTTE le persone (autori, traduttori, curatori, illustratori): l'anno
# scritto è il più recente; vuoto se anche una sola non ha l'anno di morte.
# Uscita: TSV PG<numero><TAB>anno. Uso: python3 -I questo.py <catalogo.csv> <uscita.tsv>
import csv, re, sys

MORTE = re.compile(r"(?:^|[\s,])(?:\d{1,4}\??(?: BCE)? ?)?-\s*(?:approximately |active |\?)?(\d{1,4})(\?)?( BCE)?")


def anno_morte(persona):
    m = MORTE.search(persona)
    if not m:
        return None
    return -int(m.group(1)) if m.group(3) else int(m.group(1))


out = open(sys.argv[2], "w")
n = noti = 0
for r in csv.DictReader(open(sys.argv[1], encoding="utf-8", newline="")):
    if r.get("Type") != "Text":
        continue
    persone = [p for p in (r.get("Authors") or "").split(";") if p.strip()]
    anni = [anno_morte(p) for p in persone]
    a = "" if not anni or any(x is None for x in anni) else str(max(anni))
    out.write("PG%s\t%s\n" % (r["Text#"].strip(), a))
    n += 1; noti += a != ""
print("libri", n, "con anno di morte di tutte le persone", noti)
