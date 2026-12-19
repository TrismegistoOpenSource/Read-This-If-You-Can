# Dati di addestramento — elenco

I dati **non sono nel repository** (circa 12 GB): stanno nella cartella `$RTIYC_DATI` (predefinita `~/Desktop/RTIYC-addestramento`). Qui c'è l'elenco, con fonti, licenze e impronte SHA-256, per poterli rifare. Gli script che li preparano sono in `scripts/` (`dati-*`).

## Caratteri — 792 famiglie, 2142 file TTF, 1,4 GB
- Fonte: repository `https://github.com/google/fonts`, cartella `ofl/`, commit `869789e84da92782c144d83d69b64cec54905b5f`. Clonato con `--depth 1 --filter=blob:none` e `sparse-checkout`.
- Licenza: **SIL Open Font License** (ogni famiglia ha il suo `OFL.txt` accanto). Si usano per disegnare il testo da cui imparare; **i caratteri non si ridistribuiscono**.
- Scelta: serif (293), monospazio (39), sans con file statici (tutte), 100 sans variabili a caso (seme 7); solo famiglie con sottoinsiemi `latin` e `latin-ext` (accenti italiani). Elenco: `fonts-scelti.json`; catalogo con peso e stile: `fonts-catalogo.json`.
- **Aggiunta del 05/12/2026:** 39 famiglie con le grazie e sottoinsieme `latin` ma senza `latin-ext` (gli accenti italiani stanno già in `latin`), 63 file TTF (9,3 MB), stesso repository e commit, aggiunte allo `sparse-checkout` come `/ofl/<famiglia>/*.ttf`: adamina almendrasc amethysta anticdidone anticslab artifika arvo asul belgrano bentham brawler copse dellarespira fanwoodtext fjordone gfsdidot goudybookletter1911 gupter imfelldoublepicasc imfelldwpica imfelldwpicasc imfellenglish imfellenglishsc imfellfrenchcanon imfellfrenchcanonsc imfellgreatprimer imfellgreatprimersc jacquesfrancois josefinslab junge markoone oflsortsmillgoudytt ovo prata prociono solway tienne vidaloka volkhov. Scaricate anche gloock e playfair ma lasciate fuori (categoria principale DISPLAY). Ora 831 famiglie, 2202 file; elenchi vecchi in `fonts-scelti-20261205.json` e `fonts-catalogo-20261205.json`.
- I file variabili (`[wght].ttf`) contengono il disegno del peso normale; le altre variazioni richiedono il supporto a `gvar` nel nostro lettore TrueType (da scrivere).

## Testi italiani antichi — Italian-PD (PleIAs), 2 file di 109
- Fonte: `https://huggingface.co/datasets/PleIAs/Italian-PD`, file `italian_pd_10.parquet` e `italian_pd_50.parquet` (SHA-256 verificati con quelli pubblicati: `aecb693851ea5c77…`, `75ffcbb90eba1519…`).
- Contenuto: libri italiani di **pubblico dominio** (autore morto da oltre 70 anni), pubblicati **prima del 1884**; testo ottenuto con OCR (Internet Archive e biblioteche europee): **contiene errori**.
- Uso: tenute le sole opere del **1815–1883** (2472 libri, 170,8 milioni di parole): prima l'ortografia è troppo diversa e c'è la «s lunga» letta come «f». Pulizia: parole spezzate rimesse insieme, spazi e punteggiatura sistemati, frasi di 40–300 caratteri, **tenute solo le frasi con almeno il 95% di parole comuni** (vocabolario: parole con almeno 150 presenze nei libri o 5 in Europarl).
- Risultato: `testi/it-libri-1815-1883.txt` — 487.412 frasi, 65 MB, ortografia dell'Ottocento (≠ italiano moderno). `it-libri-1815-1883-elenco.tsv`: i libri usati (identificativo, autore, titolo, anno).

## Testi moderni — Europarl v7, italiano e inglese
- Fonte: `https://www.statmt.org/europarl/v7/it-en.tgz` (Parlamento europeo; Koehn, «Europarl: A Parallel Corpus for Statistical Machine Translation», 2005). Riuso libero con la citazione «© Unione europea – Fonte: Parlamento europeo».
- Pulizia: righe di almeno 25 caratteri, senza indicazioni tra parentesi né simbolo ©.
- Risultato: `testi/it-europarl.txt` (1.836.285 righe, 319 MB) e `testi/en-europarl.txt` (1.837.481 righe, 293 MB). Linguaggio parlamentare e formale.

| SHA-256 | righe | byte | file |
|---|---|---|---|
| e2a2383f57535b93bf625f7fec38d4aa825e3fbe9a8695e33af84d61a64a26ea | 487412 | 64939804 | testi/it-libri-1815-1883.txt |
| 4d334696edf40376e5bb1192f340184e3f82255f5a9f0e93effc05c7a8ab0673 | 1836285 | 319482376 | testi/it-europarl.txt |
| 665bf1085e1a55aa80c811d2249684937e92f822c921589a02a461cedb417336 | 1837481 | 293174013 | testi/en-europarl.txt |

## Scansioni libere (per misurare) — Internet Archive, 7 libri, 47 MB di PDF
Vedi `$RTIYC_DATI/test-dati/scansioni-libere/LEGGIMI.md`. Pubblico dominio per data (prima del 1884), scelti a caso tra i titoli di Italian-PD con PDF su archive.org.

## Non scaricati, e perché
- **Project Gutenberg dal sito ufficiale**: non rispondeva; i testi sono arrivati dopo da una copia su Hugging Face (sotto).
- **Wikipedia e Wikisource**: no (licenza CC BY-SA).
- **Liber Liber**: e-book con licenza non commerciale.
- Libri con diritti d'autore: mai usati.

## Strumenti (fuori dal sorgente)
`$RTIYC_DATI/venv` — ambiente Python con `pyarrow` 21.0.0 (solo per leggere i file parquet; installato da PyPI il 20/11/2026). Non fa parte del programma.

## Cosa manca per un addestramento vero
Testo **moderno** italiano più vario (bollette, lettere, e-mail) → lo crea il generatore. Verità per le pagine di `test-dati/scansioni-libere/` (da definire).

---

# Aggiunte del 04/12/2026 (progetto read-this-if-you-can-GUI)
Scaricati in `$RTIYC_DATI/scaricati/` (`scripts/dati-scarica.sh`), puliti con `scripts/dati-pulisci.py` (una frase per riga, 40–300 caratteri, solo i 147 caratteri del motore). Le righe con numero di frasi e SHA-256 dei file puliti si aggiungono sotto quando la pulizia finisce.

## Altri libri di pubblico dominio — PleIAs Italian-PD (3 file) e German-PD (1 file)
- Fonte: `https://huggingface.co/datasets/PleIAs/Italian-PD` (`italian_pd_1`, `_97`, `_100`) e `https://huggingface.co/datasets/PleIAs/German-PD` (`german_pd_0`). SHA-256 uguali all'oid LFS pubblicato: `7a2731227875f6a0…`, `98dc4afbb932c58f…`, `bae1df6ab3f0cd4e…`, `57d65b5c906286cf…`.
- Licenza: pubblico dominio (scheda: autore morto da oltre 70 anni; «can be used for model training and republished without restriction»).
- Uso: italiano 1815–1883 → `testi/it-libri-1815-1883-parte2.txt`; tedesco 1850–1930 (ortografia più vicina a oggi) → `testi/de-libri-1850-1930.txt`. Stesso filtro del 20/11 (95% di parole comuni). Elenco dei libri: `*-elenco.tsv` accanto.

## Project Gutenberg in italiano, tedesco, francese, spagnolo
- Testi: `https://huggingface.co/datasets/manu/project_gutenberg` (cartella `data/`, file `it-`, `de-`, `fr-`, `es-`), SHA-256 uguali all'oid LFS.
- Anni di morte: catalogo ufficiale `pg_catalog.csv` dal mirror `https://gutenberg.pglaf.org/cache/epub/feeds/pg_catalog.csv` (SHA-256 `8c06ec1c46751dc184b640b8a8ed5842c873ae3b621d575f8e76837f12f33eb6`), letto con `scripts/dati-gutenberg-anni.py`.
- **Tenuti solo i libri in cui tutte le persone (autori, traduttori, curatori) sono morte entro il 1955** (pubblico dominio UE nel 2026); persona senza anno = libro scartato. Tolte la licenza di Project Gutenberg in testa e in coda e ogni frase con «Gutenberg» (il marchio non si usa).
- Risultato: `testi/<lingua>-gutenberg.txt` e `testi/<lingua>-gutenberg-elenco.tsv` (numero del libro, anno di morte più recente, frasi tenute).
- Il primo tentativo con `SaylorTwift/Gutenberg` è stato scartato: ha gli anni quasi solo per i libri inglesi.

## Luoghi — GeoNames (CC BY 4.0: **citare «GeoNames, geonames.org»** nelle licenze dell'app)
- `https://download.geonames.org/export/dump/cities15000.zip` (SHA-256 `dc0b8f107c077d7e87342071f951915737ca17fe904643994af4e68bc32268fc`) e `IT.zip` (`838cbbd50bdf931abba51d4c2beff8143a2e63547e16b151834ea623a3c5729e`).
- Città del mondo sopra 15.000 abitanti con i nomi nelle altre lingue (solo quelli con la maiuscola); Italia: centri abitati, comuni, province, regioni, monti, fiumi, laghi. → `lessico/elenchi/luoghi-geonames.txt` (218.863 nomi).

## Nomi e cognomi — Wikidata (CC0)
- Query SPARQL su `https://query.wikidata.org/sparql`: `?x wdt:P31 wd:<classe> ; wdt:P1705 ?n` (nome nella lingua d'origine) per nome maschile `Q12308941`, nome femminile `Q11879590`, cognome `Q101352`. File `scaricati/wikidata/nomi-<classe>.tsv` (SHA-256 `ad4e250d…`, `34f40138…`, `60e548ea…`).
- Wikidata è CC0 (pubblico dominio): non è Wikipedia (CC BY-SA, esclusa dall'utente).
- → `lessico/elenchi/nomi-wikidata.txt` (613.046 nomi, solo con la maiuscola e coi caratteri del motore).

## Font in stile scrittura a mano (04/12/2026)
- Stesso repository e commit dei font a stampa (`google/fonts`, `869789e84da92782c144d83d69b64cec54905b5f`), aggiunti allo `sparse-checkout`: 184 famiglie con categoria `HANDWRITING` e sottoinsiemi `latin` e `latin-ext`, 212 file TTF. Elenco: `$RTIYC_DATI/fonts-scrittura.json`.
- Licenza: SIL Open Font License (ogni famiglia col suo `OFL.txt`). Servono solo a disegnare le righe di addestramento; **non si ridistribuiscono**.
- I caratteri accettati dal motore sono passati da 147 a 176 (aggiunti `áÁ¿¡œŒæÆÂÊÎÔÛËÏÿŸãõÃÕåÅøØ„‚‹›`): da allora le frasi spagnole e francesi con questi caratteri non si scartano più, e `„` tedesco resta `„`.

## File di testo usati dal training (stato al 05/12/2026, dopo la pulizia dei libri di prova)
| SHA-256 | righe | byte | file |
|---|---|---|---|
| 1e6a4ad64df9f97fc834943f2bb686130de077f96eaf5c127fa84372f8baf546 | 2309196 | 313526171 | testi/de-gutenberg.txt |
| 1704079328992b38ce393cf8bff66d4495bd7d1d33fc7f25eecaff30e51fe371 | 918694 | 134625244 | testi/de-libri-1850-1930.txt |
| 665bf1085e1a55aa80c811d2249684937e92f822c921589a02a461cedb417336 | 1837481 | 293174013 | testi/en-europarl.txt |
| 84e5cdabe5c3f9aa946b19380ccda952383b087bd6865f041b229e7ace06e378 | 3215065 | 428780634 | testi/en-gutenberg.txt |
| e34638d71ef4db18a03c430654181c22b412efef03c6a811c5f6468b0e5d263a | 801878 | 110943615 | testi/es-gutenberg.txt |
| ebdf7b9cecb12fb78aec2f4f522772c7b9d67dd07b37d61ee2d7ed33fc472359 | 4669223 | 635948062 | testi/fr-gutenberg.txt |
| 4d334696edf40376e5bb1192f340184e3f82255f5a9f0e93effc05c7a8ab0673 | 1836285 | 319482376 | testi/it-europarl.txt |
| 5143beec4fb2f531a417b9d8f6038fa3feb1948b6db3dfb53f6bccbc3e9c64d7 | 667358 | 91778651 | testi/it-gutenberg.txt |
| 7ad35199c5f23b9dec2ad0fc7404cdb1cfee91633139f83225470c23cf948a9b | 1521987 | 210256531 | testi/it-libri-1815-1883-parte2.txt |
| 0ce918a544c0465cd0aa054db187beeb8f8f39d7c455b5fdb9a51c9e75c0cb1f | 484571 | 64549702 | testi/it-libri-1815-1883.txt |

I libri delle pagine di prova (`confronto/libri-di-prova.txt`) sono tolti dai corpora, altrimenti le misure risultano gonfiate. La tabella in alto per `it-libri-1815-1883.txt` è quella del 20/11, prima della pulizia.

## Righe vere per il fine-tuning (05/12/2026)
- Fonte: Internet Archive (`https://archive.org/download/<id>/page/n<N>.jpg`), libri 1830–1883 in italiano e inglese scelti a caso fra i 300 più scaricati, esclusi quelli di `confronto/libri-di-prova.txt` e la Bibliografia italiana (stessa tipografia di una pagina di prova). Elenco con anno, titolo e stato dei diritti in `$RTIYC_DATI/rifinitura/libri.tsv`.
- Uso: solo le righe che il motore e Tesseract leggono uguali; ritaglio e testo in `rifinitura/righe-vere/`.

## Il modello di oggi
- `modelli-lstm/definitivo.bin`: **modello rtiyc 0.1.0** (versione scritta nel file, RTIYC003; sha256 317df3d1…),
  rete con 4 convoluzioni e 2 LSTM bidirezionali, **248 caratteri**, passo 40665
  (corsa `modelli-lettere/`, allargata da 176 a 248 caratteri al passo 34665, con le righe vere al 30%).
- Lessico e contesto del correttore: `lessico/lessico.txt` (de, en, es, fr, it e nomi) e `lessico/contesto.bin`,
  costruiti con `rtiyc-lessico` e `rtiyc-contesto` dai testi qui sopra e da `lessico/elenchi/`.
  **Versione leggera dal 10/12/2026:** `lessico.txt` senza la sezione `##bigrammi` (con `contesto.bin` il programma non la usa:
  30,8 MB invece di 54,5; sha256 e8e9b617…) e `contesto.bin` senza le coppie e le sequenze viste meno di 20 volte
  (`rtiyc-contesto --riduci … --minimo 20`: 41,6 MB invece di 282; sha256 a2cc14a1…). Misurato: stessi errori di prima
  (banco 2: 495 parole sbagliate con il completo, 496 con questo; v6: 95 caratteri sbagliati, uno in più). Gli originali stanno in
  `lessico/completo/` (`lessico-con-bigrammi.txt`, `contesto-completo.bin`): da lì si rifa ogni versione con `--riduci`, senza
  rifare i 12 minuti di conteggio. Rilanciati il 10/12 (con soglia 20 gli stessi sha256 dei file in uso: la catena è riproducibile). Dal 10/12 `rtiyc-lessico` non scrive più i bigrammi (solo con `--con-bigrammi`) e `rtiyc-contesto` tiene di serie solo le sequenze viste almeno 10 volte (`--minimo N`): rilanciandoli si ottengono già i file leggeri.
