# Decisioni di read-this-if-you-can

Una voce per decisione: numero, data, scelta, motivo.

## D-001 — Il motore è tutto nostro, senza Tesseract (20/11/2026)
Nessun codice, peso o dato di Tesseract. Si usano solo idee generali pubblicate (rete che legge righe, decodifica CTC). Il codice e il modello li scriviamo noi, zero dipendenze se possibile.

## D-002 — `/think`: modello di lingua piccolo, scelto a ogni OCR (20/11/2026)
Spento di serie; si accende per ogni OCR (opzione, comando `/think`, tasto 🧠). Corregge parole dentro l'ordine di lettura dato dalla struttura di pagina; non trova colonne né tabelle. Protezione fissa (IBAN, codice fiscale, partita IVA, importi, date, URL, e-mail) che lo tiene fuori da quelle stringhe, in più dell'addestramento.

## D-003 — La struttura della pagina è una fase a sé, sempre accesa (20/11/2026)
Blocchi, colonne, ordine di lettura e celle delle tabelle si trovano con la geometria, non con il modello di lingua. Il contesto del modello si azzera a ogni cella e blocco.

## D-004 — Super-risoluzione scartata per gli ingressi attuali (20/11/2026)
Uno screenshot, una scansione e un PDF danno un solo campione: non si crea informazione nuova. L'ingrandimento «con IA» inventa dettagli e rischia di sbagliare IBAN e importi. Si usano: interpolazione fino all'altezza di riga attesa, addestramento su testo sfocato, catture a zoom più grande o Retina 2×, PDF a DPI alto. Più foto dello stesso foglio: «non ora».

## D-005 — Linguaggio: Rust (20/11/2026)
Deciso dall'utente. Il motore è scritto in Rust (senza crate esterni se possibile) e gira in Neuron come WebAssembly con wazero. La fase 1 verifica il collegamento (velocità, memoria, SIMD a 128 bit), non sceglie il linguaggio. Sostituisce la prova Go contro Rust.

## D-006 — Niente GPU (20/11/2026)
Decisione dell'utente («fai senza GPU»): tutto il calcolo, anche l'addestramento, su CPU. Sostituisce la bozza con la GPU come ultima fase.

## D-007 — GUI standalone: PDF ricercabili in batch, finestra con testo correggibile (20/11/2026)
Piccola app: elabora più file, per ognuno scrive un PDF con testo ricercabile (immagine con testo nascosto), mostra in una finestra il testo letto (copiabile e correggibile a mano) e risalva il PDF con il testo corretto. Il motore deve quindi restituire parole con posizione, non solo testo.

## D-008 — Nome del progetto: read-this-if-you-can (20/11/2026)
Scelto dall'utente. Nessuna corrispondenza trovata con una ricerca sul web; registri dei marchi non consultati. Ricontrollare prima di pubblicare.

## D-009 — Materiali di prova in `test-dati/`, fuori dal sorgente (20/11/2026)
Cartella `test-dati/` accanto a `sourcecode/`, con `LEGGIMI.md` (nomi originali, metadati). Alcuni file sono documenti personali o libri coperti da copyright: mai nel sorgente né su GitHub.

## D-010 — Solo italiano e al massimo inglese; le lingue sono moduli (20/11/2026)
Si addestrano italiano e, al massimo, inglese. Ogni lingua è un modulo separato (caratteri, pesi, modello di lingua) che si aggiunge senza cambiare il motore, come i `.traineddata` di Tesseract. Il codice del motore non contiene alfabeti.

## D-011 — Rust installato (20/11/2026)
L'utente ha dato l'OK: rustc/cargo 1.100.0 (profilo minimo, target `wasm32-unknown-unknown`) in `~/.cargo` e `~/.rustup`, senza modificare file di configurazione. L'installazione non decide il linguaggio del motore: resta la fase 1.

## D-012 — Materiali ridotti per le prove veloci (20/11/2026)
`test-dati/ocr-corti/`: 30 pagine scelte a intervalli regolari di ciascun libro (solo immagini, nessuno strato di testo; elenco delle pagine originali accanto), e i due PDF di posta resi solo immagine con il testo giusto in `verita/`. I PDF originali restano interi. I libri non hanno testo «giusto»: serve una verità a parte.

## D-013 — Solo materiali liberi (20/11/2026)
L'utente: «i testi con copyright lasciali perdere, cancella tutto lì dentro». I due libri (Tragici greci 2010; Tilak, edizione italiana moderna) e le versioni ridotte sono nel Cestino. Restano screenshot e PDF di posta dell'utente. Nessun materiale con diritti forma i pesi. Pagine di prova mai nell'addestramento.

## D-014 — Dati di addestramento: caratteri OFL, testi liberi, testo creato da noi con filtri, in Rust (20/11/2026)
792 famiglie OFL da Google Fonts; testi italiani di pubblico dominio (Italian-PD, solo prima del 1884) ed Europarl; testo creato da noi; filtri di degrado. Generatore in Rust con lettore TrueType e disegno propri. I dati grandi stanno fuori dal sorgente (`$RTIYC_DATI`, vedi `docs/DATI.md`). Niente etichette da Tesseract. Wikipedia/Wikisource (CC BY-SA) e Liber Liber (non commerciale) non scaricati.

## D-015 — Il testo di Italian-PD viene da OCR vecchi e va pulito (20/11/2026)
Errori di riconoscimento e ortografia anteriore al 1884: filtro per parole comuni prima dell'uso; per `/think` anche italiano moderno.

## D-016 — Scansioni libere dall'Internet Archive per misurare; niente Wikipedia (20/11/2026)
7 libri italiani del 1846–1883, 60 pagine rese. Scaricati con l'OK dell'utente. Wikipedia/Wikisource: no. La bozza di testo già nei PDF non è verità.
