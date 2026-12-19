<h1 align="center">read-this-if-you-can</h1>

<p align="center"><strong>An OCR engine written from scratch in Rust: no external crates, CPU only, runs as a CLI and as WebAssembly.</strong></p>

<p align="center">
  Reads printed pages (scans, photos, screenshots) in Italian, English, French, Spanish and German.<br>
  It is the OCR engine of <a href="https://github.com/TrismegistoOpenSource/Neuron">Neuron</a>, loaded inside wazero without cgo.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-yellow.svg?style=flat-square"></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-no%20crates-orange?style=flat-square">
  <img alt="WebAssembly" src="https://img.shields.io/badge/WebAssembly-ABI%201-654FF0?style=flat-square">
  <img alt="Languages" src="https://img.shields.io/badge/languages-it%20en%20fr%20es%20de-blue?style=flat-square">
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#under-the-hood">Under the hood</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#download">Download</a> ·
  <a href="#license">License</a>
</p>

## Features

| Area | What it does |
|---|---|
| **Page** | Straightens and rotates the page (90/180/270°), splits two facing pages, finds columns, tables and lines, and reads them in the right order (`src/pagina.rs`). |
| **Line** | 4 convolutions and 2 bidirectional LSTMs, CTC decoding, 248 characters (`src/rete.rs`, `src/ctc.rs`). |
| **Corrector (optional)** | For every uncertain word it picks among close candidates using a lexicon and context (`src/lessico.rs`, `src/contesto.rs`). It never touches digits, amounts, acronyms, IBANs or codes. |
| **Output** | Text plus lines with position and confidence (JSON), ready to build searchable PDFs. |

**Accuracy** (error on characters / words, in %):

| Test set | Corrector off | Corrector on | Tesseract 5.5 |
|---|---|---|---|
| 6 Italian pages from the 1800s | 1.1 / 4.6 | 0.8 / 3.3 | 2.2 / 7.5 |
| 14 Italian and English pages | 4.7 / 9.3 | 4.3 / 7.9 | 4.9 / 8.9 |

An A4 page is read in about 5 seconds in WebAssembly (Apple Silicon Mac), faster with the native program.

## Under the hood

- **From scratch, no crates:** image handling, layout analysis, network, CTC, lexicon, TrueType reader and training are all in this repository.
- **CPU only:** uses every core and vector instructions; trained on CPU with synthetic and real lines.
- **Two targets:** the `rtiyc-ocr` command-line program and the `rtiyc-wasm` module (ABI 1, no imports).
- **Free data only:** public domain, CC0, CC BY 4.0 and OFL fonts. Details, licenses and checksums in [docs/DATI.md](docs/DATI.md).

| Path | What |
|---|---|
| `src/` | the `rtiyc` library (image, page, network, CTC, lexicon, context, line generator, TrueType reader) |
| `src/bin/ocr.rs` | `rtiyc-ocr`: reads one 8-bit PGM page from stdin, writes JSON |
| `src/bin/addestra.rs` | `rtiyc-addestra`: CPU training |
| `src/bin/lessico.rs`, `src/bin/contesto.rs` | build the lexicon and the context of the corrector |
| `src/bin/modello.rs` | `rtiyc-modello`: prints a model version and writes one into a copy |
| `wasm/` | the WebAssembly module |
| `scripts/` | training, data preparation, WebAssembly package |
| `docs/` | training data (`DATI.md`) and project decisions (`decisions.md`) |

## Quick start

Needs stable Rust. Compiled files stay outside the source tree.

```bash
CARGO_TARGET_DIR=~/Library/Caches/rtiyc-cargo/prova RUSTFLAGS="-C target-cpu=native" cargo test --release
CARGO_TARGET_DIR=~/Library/Caches/rtiyc-cargo/prova RUSTFLAGS="-C target-cpu=native" cargo build --release
```

Read a page (8-bit PGM image):

```bash
rtiyc-ocr --modello definitivo.bin [--lessico lessico.txt] < pagina.pgm > righe.json
```

The model carries its own **version** (now 0.1.0, format RTIYC003). `rtiyc-ocr --info` prints it and every reading reports it in the JSON (`"modello"`). A freshly trained model has none: give it one on a copy before publishing:

```bash
rtiyc-modello nuovo.bin --versione 0.2.0 --uscita nuovo-0.2.0.bin
```

Build the package for Neuron (`motore.wasm`, compressed model, lexicon and context, `pacchetto.json` with checksums and model version; it refuses a model without a version):

```bash
rustup target add wasm32-unknown-unknown
bash scripts/pacchetto-wasm.sh <folder>
```

**Training data** (about 12 GB) is not in this repository. It lives in a separate folder set by `RTIYC_DATI` (default `~/Desktop/RTIYC-addestramento`) and can be rebuilt:

```bash
bash scripts/dati-scarica.sh        # corpora, with SHA-256 checks
bash scripts/dati-catena.sh 0       # cleaning and lexicon
bash scripts/addestra.sh avvia      # background training, resumes where it stopped (also: stato, ferma)
```

## Download

Latest package: **[Releases](https://github.com/TrismegistoOpenSource/Read-This-If-You-Can/releases/latest)**.

| File | What |
|---|---|
| `motore.wasm` | the engine, WebAssembly |
| `modello.bin.gz`, `lessico.txt.gz`, `contesto.bin.gz` | model, lexicon and context of the corrector |
| `pacchetto.json` | versions and checksums of the package |
| `SHA256SUMS.txt`, `SHA256SUMS.txt.sig` | checksums and their signature |

Verify every file before opening it: `shasum -a 256 -c SHA256SUMS.txt` (macOS and Linux) or `Get-FileHash <file> -Algorithm SHA256` (Windows).

## License

Code: [MIT](LICENSE). Anyone who distributes the model or the lexicon must credit "GeoNames, geonames.org" (CC BY 4.0) and "© European Union – Source: European Parliament".
