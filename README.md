# read-this-if-you-can 0.2.1

Motore OCR scritto da zero in **Rust**, senza librerie esterne (nessun crate). Legge pagine stampate
(scansioni, foto, schermate) in italiano, inglese, francese, spagnolo e tedesco. Gira solo su CPU, usa tutti i
core e le istruzioni vettoriali. Si compila come programma a riga di comando e come modulo **WebAssembly**:
così lo usa Neuron, dentro wazero, senza cgo.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

## Cosa fa
- **Pagina:** raddrizza e gira la pagina (90/180/270°), divide due pagine affiancate, trova colonne, tabelle e
  righe, e le legge nell'ordine giusto (`src/pagina.rs`).
- **Riga:** 4 convoluzioni e 2 LSTM bidirezionali, decodifica CTC, 248 caratteri (`src/rete.rs`, `src/ctc.rs`).
- **Correttore 🧠 (facoltativo):** per ogni parola incerta sceglie fra le vicine con lessico e contesto
  (`src/lessico.rs`, `src/contesto.rs`). Non tocca mai cifre, importi, sigle, IBAN, codici.
- Restituisce testo e righe con posizione e fiducia (JSON), per fare PDF ricercabili.

## Numeri (errore sui caratteri / sulle parole, in %)
| Banco | correttore spento | acceso | Tesseract 5.5 |
|---|---|---|---|
| 6 pagine italiane dell'Ottocento | 1,1 / 4,6 | 0,8 / 3,3 | 2,2 / 7,5 |
| 14 pagine italiane e inglesi | 4,7 / 9,3 | 4,3 / 7,9 | 4,9 / 8,9 |

Una pagina A4 si legge in circa 5 secondi in WebAssembly (Mac Apple Silicon), meno col programma nativo.

## Contenuto
| Percorso | Cosa |
|---|---|
| `src/` | la libreria `rtiyc` (immagine, pagina, rete, CTC, lessico, contesto, generatore di righe, lettore TrueType) |
| `src/bin/ocr.rs` | `rtiyc-ocr`: legge una pagina PGM da stdin, scrive JSON |
| `src/bin/addestra.rs` | `rtiyc-addestra`: addestramento su CPU, con righe sintetiche e righe vere |
| `src/bin/lessico.rs`, `src/bin/contesto.rs` | costruiscono lessico e contesto del correttore |
| `src/bin/modello.rs` | `rtiyc-modello`: dice la versione di un modello e la scrive in una copia |
| `wasm/` | il modulo WebAssembly (`rtiyc-wasm`, ABI 1, nessuna importazione) |
| `scripts/` | addestramento, preparazione dei dati, pacchetto WebAssembly |
| `docs/DATI.md` | **il materiale di addestramento**: fonti, licenze, impronte, come rifarlo |
| `docs/decisions.md` | le decisioni di progetto |

## Compilare e provare
Serve Rust (stabile). I file compilati stanno fuori dal sorgente.

```bash
CARGO_TARGET_DIR=~/Library/Caches/rtiyc-cargo/prova RUSTFLAGS="-C target-cpu=native" cargo test --release
CARGO_TARGET_DIR=~/Library/Caches/rtiyc-cargo/prova RUSTFLAGS="-C target-cpu=native" cargo build --release
```

Leggere una pagina (immagine in PGM a 8 bit):

```bash
rtiyc-ocr --modello definitivo.bin [--lessico lessico.txt] < pagina.pgm > righe.json
```

Il modello ha una **versione sua** (oggi 0.1.0), scritta nel file (formato RTIYC003); `rtiyc-ocr --info` la dice
e ogni lettura la riporta nel JSON (`"modello"`). Un modello appena addestrato non ne ha: la si dà prima di
pubblicarlo, su una copia:

```bash
rtiyc-modello nuovo.bin --versione 0.2.0 --uscita nuovo-0.2.0.bin
```

Il pacchetto per Neuron (`motore.wasm`, modello, lessico e contesto compressi, `pacchetto.json` con le impronte e la versione del modello; rifiuta un modello senza versione):

```bash
rustup target add wasm32-unknown-unknown
bash scripts/pacchetto-wasm.sh <cartella>
```

## Il materiale di addestramento
Il modello, il lessico e i dati **non sono nel repository** (circa 12 GB). Stanno in una cartella a parte, indicata
da `RTIYC_DATI` (predefinita `~/Desktop/RTIYC-addestramento`):

| Cartella | Cosa |
|---|---|
| `google-fonts/` | 2411 file di caratteri SIL OFL (stampa e scrittura a mano) per disegnare le righe sintetiche; non si ridistribuiscono |
| `testi/` | frasi pulite in it, en, de, fr, es: libri di pubblico dominio (PleIAs, Project Gutenberg) ed Europarl |
| `scaricati/` | i file originali, con SHA-256 verificati, da cui si rifanno `testi/` e `lessico/elenchi/` |
| `lessico/` | lessico e contesto del correttore; `elenchi/` con luoghi (GeoNames) e nomi (Wikidata) |
| `rifinitura/` | righe vere ritagliate da libri dell'Internet Archive (1830–1883) con il loro testo, per il fine-tuning |
| `modelli-lstm/definitivo.bin` | il modello in uso |
| `modelli-lettere/` | la corsa di addestramento da cui viene: si riprende da `ultimo.bin` + `ultimo.adam` |
| `confronto/`, `scansioni/`, `test-dati/` | banchi di prova con le pagine e il loro testo giusto |

Fonti, licenze e come rifare ogni file: **[docs/DATI.md](docs/DATI.md)**. Si usano solo materiali liberi: pubblico
dominio, CC0, CC BY 4.0, font OFL. Niente Wikipedia (CC BY-SA), niente libri con diritti. I libri delle pagine di
prova sono tolti dai corpora, perché le misure siano oneste.

Rifare i dati e addestrare (macOS):

```bash
bash scripts/dati-scarica.sh                 # corpora, con verifica SHA-256
bash scripts/dati-catena.sh 0                # pulizia e lessico
bash scripts/addestra.sh avvia               # addestramento in sottofondo; riprende da dove era
bash scripts/addestra.sh stato
bash scripts/addestra.sh ferma
```

**Citazioni obbligatorie** per chi distribuisce modello o lessico: «GeoNames, geonames.org» (CC BY 4.0) e
«© Unione europea – Fonte: Parlamento europeo».

## Licenza
Codice: [MIT](LICENSE).
