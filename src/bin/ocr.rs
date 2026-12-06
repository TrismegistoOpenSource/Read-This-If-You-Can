// SPDX-License-Identifier: MIT
//! rtiyc-ocr --modello <file.bin> [--modello <altro.bin>…] [--lessico <lessico.txt>] [--continuo] [--info]
//!           [--ritagli <prefisso>]
//! --ritagli: salva ogni riga come la vede la rete (<prefisso>-<n>.pgm, n = posizione nel JSON): servono
//! per rifinire il training con righe vere.
//! Con più --modello i modelli votano: si fa la media delle loro probabilità (stesso training).
//! Legge una pagina in grigio (PGM binario, P5) da stdin e scrive su stdout un JSON su una riga.
//! --continuo: legge una pagina dopo l'altra dallo stesso stdin (modello e lessico si caricano una volta).
//! --lessico: accende la correzione delle parole (/think); IBAN, codici e numeri non si toccano.
//! Se accanto al lessico c'è contesto.bin (rtiyc-contesto), la correzione guarda 8 parole prima e una dopo.
//! La lingua prevalente della pagina si stabilisce prima di correggere ("lingua" nel JSON).
//! Una pagina girata (90°, 180°, 270°) si gira diritta e una storta si raddrizza prima di cercare le righe.
//! "rotazione": gradi in senso orario di cui è stata girata la pagina; i riquadri stanno su quella pagina
//! girata (non raddrizzata). Chi esporta il PDF ricercabile gira l'immagine allo stesso modo.
//! {"modello":"0.1.0","passo":N,"lessico":P,"lingua":"it","rotazione":0,"inclinazione":0.00,"righe":[{"x":..,"y":..,"w":..,"h":..,"testo":"..","fiducia":0.93}, ...]}
use rtiyc::{lessico::Lessico, lettura::{leggi, leggi_pgm}, rete::Rete};
use std::io::Write;

fn esci(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(1)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut modelli: Vec<String> = Vec::new();
    let mut lessico = None;
    let mut info = false;
    let mut continuo = false;
    let mut ritagli: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--modello" if i + 1 < args.len() => {
                modelli.push(args[i + 1].clone());
                i += 1;
            }
            "--lessico" if i + 1 < args.len() => {
                lessico = Some(args[i + 1].clone());
                i += 1;
            }
            "--ritagli" if i + 1 < args.len() => {
                ritagli = Some(args[i + 1].clone());
                i += 1;
            }
            "--info" => info = true,
            "--continuo" => continuo = true,
            a => esci(&format!("argomento sconosciuto: {a}")),
        }
        i += 1;
    }
    if modelli.is_empty() {
        esci("uso: rtiyc-ocr --modello <file.bin> [--modello <altro.bin>] [--lessico <lessico.txt>] [--continuo] [--info] < pagina.pgm");
    }
    let reti: Vec<Rete> = modelli.iter().map(|m| Rete::carica(std::path::Path::new(m)).unwrap_or_else(|e| esci(&format!("modello non leggibile ({m}): {e}")))).collect();
    if reti.iter().any(|r| r.caratteri != reti[0].caratteri) {
        esci("i modelli non hanno gli stessi caratteri: non possono votare insieme");
    }
    let rete = &reti[0];
    if info {
        println!("{{\"modello\":\"{}\",\"passo\":{},\"caratteri\":{},\"parametri\":{}}}", rete.versione, rete.passo, rete.caratteri.len(), rete.parametri());
        return;
    }
    let lessico = lessico.map(|p| Lessico::carica(std::path::Path::new(&p)).unwrap_or_else(|e| esci(&format!("lessico non leggibile: {e}"))));
    let stdin = std::io::stdin();
    let mut r = std::io::BufReader::with_capacity(1 << 20, stdin.lock());
    let mut out = std::io::stdout();
    loop {
        match leggi_pgm(&mut r) {
            Ok(Some((g, w, h))) => {
                out.write_all(leggi(&reti, lessico.as_ref(), &g, w, h, ritagli.as_deref()).as_bytes()).ok();
                out.flush().ok();
            }
            Ok(None) => break,
            Err(e) => esci(&e),
        }
        if !continuo {
            break;
        }
    }
}
