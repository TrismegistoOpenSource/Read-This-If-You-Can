// SPDX-License-Identifier: MIT
//! rtiyc-contesto --testi <cartella> --lessico <lessico.txt> [--minimo N] --uscita <contesto.bin>
//!   Tiene le coppie e le sequenze viste almeno N volte (di serie 10: misurato il 10/12/2026, stessi errori con 282 MB e con 73 MB).
//! rtiyc-contesto --riduci <contesto.bin> [--minimo N] [--minimo-lungo M] [--uscita <ridotto.bin>]
//!   Alleggerisce un contesto già fatto: toglie le coppie viste meno di N volte e le sequenze di 3 o più parole
//!   viste meno di M volte (M = N se manca). Totali e parole singole restano sempre. Senza --uscita stampa solo
//!   quante voci restano per lunghezza. Un contesto tolto di sequenze rare resta coerente: ogni sequenza contata
//!   ha almeno le visite delle sue estensioni, quindi il contesto di una voce tenuta c'è ancora.
//!
//! Conta le sequenze di parole (fino a 9: le 8 prima e la parola) dei corpora liberi, separate per
//! lingua (prefisso del nome del file, come rtiyc-lessico). Contano solo le parole del lessico: le
//! altre spezzano la sequenza. Tiene per ogni lingua le sequenze più frequenti, entro un budget.

use rtiyc::contesto::{chiave, conta_frase, impronta, lunghezza, scrivi};
use rtiyc::lessico::parole_di;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};

/// Byte letti al massimo da ogni corpus.
const BYTE_PER_CORPUS: u64 = 200 << 20;
/// Oltre tante voci in memoria si tolgono le sequenze lunghe viste una volta sola.
const MAX_IN_MEMORIA: usize = 50_000_000; // ~1 GB: la tabella non raddoppia

/// Voci tenute per lingua: italiano e inglese prima (priorità dell'utente).
fn budget(l: &str) -> usize {
    match l {
        "it" => 10_000_000,
        "en" => 6_000_000,
        _ => 2_500_000,
    }
}

fn txt(dir: &str) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().and_then(|x| x.to_str()) == Some("txt")).collect()).unwrap_or_default();
    v.sort();
    v
}

fn lingua_del_file(p: &std::path::Path) -> String {
    let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("");
    n.split(['-', '.']).next().unwrap_or("").to_lowercase()
}

/// Le sequenze da tenere: il totale e le parole singole sempre, poi le più frequenti viste almeno `minimo` volte.
fn scegli(conti: HashMap<u64, u32>, budget: usize, minimo: u32) -> Vec<(u64, u32)> {
    let (mut tenute, mut altre): (Vec<(u64, u32)>, Vec<(u64, u32)>) = conti.into_iter().filter(|&(k, c)| lunghezza(k) <= 1 || c >= minimo).partition(|&(k, _)| lunghezza(k) <= 1);
    altre.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    altre.truncate(budget.saturating_sub(tenute.len()));
    tenute.extend(altre);
    tenute
}

/// Toglie le sequenze rare finché la tabella torna sotto il 70% del massimo: prima le lunghe viste
/// una volta, poi anche le coppie, poi alza la soglia. Le parole singole restano sempre.
fn pota(conti: &mut HashMap<u64, u32>) {
    let mut lungh_min = 3;
    let mut soglia = 1;
    while conti.len() > MAX_IN_MEMORIA * 7 / 10 {
        conti.retain(|&k, c| lunghezza(k) < lungh_min || *c > soglia);
        if lungh_min > 2 {
            lungh_min = 2;
        } else {
            soglia += 1;
        }
    }
    eprintln!("  potatura: {} voci (soglia {soglia})", conti.len());
}

fn riduci(entrata: &str, minimo: u32, minimo_lungo: u32, uscita: Option<String>) {
    let mut v = rtiyc::contesto::leggi_voci(std::path::Path::new(entrata)).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    });
    let mut prima = [0usize; 10];
    let mut dopo = [0usize; 10];
    v.retain(|&(k, c)| {
        let l = lunghezza(k);
        prima[l.min(9)] += 1;
        let tieni = l <= 1 || c >= if l == 2 { minimo } else { minimo_lungo };
        if tieni {
            dopo[l.min(9)] += 1;
        }
        tieni
    });
    eprintln!("voci per lunghezza 0..9 prima: {prima:?}");
    eprintln!("voci per lunghezza 0..9 dopo:  {dopo:?}");
    eprintln!("totale: {} → {} ({} MB)", prima.iter().sum::<usize>(), v.len(), v.len() * 12 / 1_000_000);
    if let Some(u) = uscita {
        if let Err(e) = scrivi(std::path::Path::new(&u), &mut v) {
            eprintln!("{u}: {e}");
            std::process::exit(1);
        }
        eprintln!("→ {u}");
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let arg = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned();
    if let Some(e) = arg("--riduci") {
        let n: u32 = arg("--minimo").and_then(|x| x.parse().ok()).unwrap_or(2);
        let m: u32 = arg("--minimo-lungo").and_then(|x| x.parse().ok()).unwrap_or(n);
        riduci(&e, n, m, arg("--uscita"));
        return;
    }
    let minimo: u32 = arg("--minimo").and_then(|x| x.parse().ok()).unwrap_or(10);
    let (Some(testi), Some(lessico), Some(uscita)) = (arg("--testi"), arg("--lessico"), arg("--uscita")) else {
        eprintln!("uso: rtiyc-contesto --testi <cartella> --lessico <lessico.txt> [--minimo N] --uscita <contesto.bin>");
        std::process::exit(2);
    };
    // le parole del lessico (prima colonna, fino a ##bigrammi)
    let f = std::fs::File::open(&lessico).unwrap_or_else(|e| {
        eprintln!("{lessico}: {e}");
        std::process::exit(2)
    });
    let mut note: HashSet<u64> = HashSet::new();
    for r in BufReader::new(f).lines().map_while(Result::ok) {
        if r == "##bigrammi" {
            break;
        }
        if r.starts_with("##") {
            continue;
        }
        if let Some(w) = r.split('\t').next() {
            note.insert(impronta(w));
        }
    }
    eprintln!("lessico: {} parole", note.len());
    let nota = |w: &str| note.contains(&impronta(w));
    let mut lingue: Vec<String> = Vec::new();
    for p in txt(&testi) {
        let l = lingua_del_file(&p);
        if !l.is_empty() && !lingue.contains(&l) {
            lingue.push(l);
        }
    }
    let mut tutte: Vec<(u64, u32)> = Vec::new();
    for l in &lingue {
        let hl = impronta(l);
        let mut conti: HashMap<u64, u32> = HashMap::new();
        for p in txt(&testi).into_iter().filter(|p| lingua_del_file(p) == *l) {
            let Ok(f) = std::fs::File::open(&p) else { continue };
            let mut r = BufReader::with_capacity(1 << 20, f);
            let mut buf = Vec::new();
            let mut letti = 0u64;
            while letti < BYTE_PER_CORPUS {
                buf.clear();
                match r.read_until(b'\n', &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => letti += n as u64,
                }
                conta_frase(hl, &parole_di(&String::from_utf8_lossy(&buf)), &nota, &mut conti);
                if conti.len() > MAX_IN_MEMORIA {
                    pota(&mut conti);
                }
            }
            eprintln!("{} [{l}]: {} MB, {} voci", p.display(), letti >> 20, conti.len());
        }
        let parole = conti.get(&chiave(hl, &[])).copied().unwrap_or(0);
        let scelte = scegli(conti, budget(l), minimo);
        let mut per = [0usize; 10];
        for (k, _) in &scelte {
            per[lunghezza(*k).min(9)] += 1;
        }
        eprintln!("{l}: {parole} parole contate, tenute {} voci (per lunghezza 1..9: {:?})", scelte.len(), &per[1..]);
        tutte.extend(scelte);
    }
    if let Err(e) = scrivi(std::path::Path::new(&uscita), &mut tutte) {
        eprintln!("{uscita}: {e}");
        std::process::exit(1);
    }
    eprintln!("contesto: {} voci → {uscita}", tutte.len());
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn scelta_nel_budget() {
        let mut m = HashMap::new();
        m.insert(chiave(1, &[]), 100);
        m.insert(chiave(1, &[5]), 1);
        m.insert(chiave(1, &[5, 6]), 9);
        m.insert(chiave(1, &[5, 7]), 3);
        m.insert(chiave(1, &[5, 8]), 1); // vista una volta: fuori
        let v = scegli(m, 3, 2);
        assert_eq!(v.len(), 3);
        assert!(v.iter().any(|x| x.0 == chiave(1, &[5]))); // le parole singole restano sempre
        assert!(v.iter().any(|x| x.0 == chiave(1, &[5, 6]))); // la più frequente
        assert!(!v.iter().any(|x| x.0 == chiave(1, &[5, 7])));
    }
}
