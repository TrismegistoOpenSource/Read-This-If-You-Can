// SPDX-License-Identifier: MIT
//! rtiyc-lessico --testi <cartella> [--elenchi <cartella>] [--con-bigrammi] --uscita <lessico.txt>
//! I bigrammi (coppie di parole) si scrivono solo con --con-bigrammi: il programma li usa soltanto se manca contesto.bin.
//!
//! Conta le parole di tutti i *.txt di --testi (corpora liberi), **separate per lingua**: la
//! lingua è il prefisso del nome del file («it-europarl.txt» → it). Aggiunge le voci degli
//! elenchi (*.txt in --elenchi: una voce per riga, nomi e luoghi) in una colonna «nomi»,
//! valida per tutte le lingue. Scrive le parole frequenti di ogni lingua e i bigrammi.
//! Formato: «##lingue\tit\tde\t…\tnomi», poi «parola\tn_it\tn_de\t…\tn_nomi», poi «##bigrammi».
//! I corpora che sono già OCR (nome con «-libri-»: PleIAs) contengono errori di lettura («lempo»):
//! una parola vista solo lì vale per quella lingua soltanto se è molto frequente.

use rtiyc::lessico::{parole_di, MAX_LINGUE};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};

const PAROLE_PER_LINGUA: usize = 400_000;
const MAX_BIGRAMMI: usize = 1_500_000;
const MIN_CONTEGGIO: u32 = 4;
const BYTE_BIGRAMMI: u64 = 120 << 20; // i bigrammi si contano sui primi 120 MB di ogni corpus
/// Una parola vista solo nei corpora OCR resta nella lingua se è vista almeno tante volte.
const MIN_SOLO_OCR: u32 = 200;

fn corpus_ocr(p: &std::path::Path) -> bool {
    p.file_name().and_then(|x| x.to_str()).is_some_and(|n| n.contains("-libri-"))
}

/// Conteggio di una parola in una lingua dopo il filtro dei corpora OCR.
fn valido(conto: u32, pulita: bool) -> u32 {
    if pulita || conto >= MIN_SOLO_OCR { conto } else { 0 }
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

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let arg = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned();
    let (Some(testi), Some(uscita)) = (arg("--testi"), arg("--uscita")) else {
        eprintln!("uso: rtiyc-lessico --testi <cartella> [--elenchi <cartella>] [--con-bigrammi] --uscita <lessico.txt>");
        std::process::exit(2);
    };
    let mut lingue: Vec<String> = Vec::new();
    for p in txt(&testi) {
        let l = lingua_del_file(&p);
        if !l.is_empty() && !lingue.contains(&l) {
            lingue.push(l);
        }
    }
    if lingue.len() + 1 > MAX_LINGUE {
        eprintln!("troppe lingue: {lingue:?} (al massimo {})", MAX_LINGUE - 1);
        std::process::exit(2);
    }
    let nomi = lingue.len(); // ultima colonna: nomi e luoghi
    let con_bigrammi = a.iter().any(|x| x == "--con-bigrammi");
    // conteggi per lingua e, a bit, le lingue in cui la parola compare in un corpus pulito
    let mut uni: HashMap<String, ([u32; MAX_LINGUE], u8)> = HashMap::new();
    let mut bi: HashMap<(String, String), u32> = HashMap::new();
    for p in txt(&testi) {
        let li = lingue.iter().position(|l| *l == lingua_del_file(&p)).unwrap();
        let bit_pulito = if corpus_ocr(&p) { 0u8 } else { 1u8 << li };
        let f = std::fs::File::open(&p).expect("corpus");
        let mut letti = 0u64;
        let mut r = BufReader::with_capacity(1 << 20, f);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match r.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => letti += n as u64,
            }
            let riga = String::from_utf8_lossy(&buf);
            let pp = parole_di(&riga);
            for w in &pp {
                if w.chars().count() <= 30 {
                    let e = uni.entry(w.clone()).or_default();
                    e.0[li] = e.0[li].saturating_add(1);
                    e.1 |= bit_pulito;
                }
            }
            if con_bigrammi && letti < BYTE_BIGRAMMI {
                for w in pp.windows(2) {
                    let c = bi.entry((w[0].clone(), w[1].clone())).or_default();
                    *c = c.saturating_add(1);
                }
            }
        }
        eprintln!("{} [{}{}]: {} MB, {} parole diverse finora", p.display(), lingue[li], if bit_pulito == 0 { ", OCR" } else { "" }, letti >> 20, uni.len());
        // tiene a bada la memoria: via i bigrammi visti una volta sola
        if bi.len() > 30_000_000 {
            bi.retain(|_, c| *c > 1);
        }
    }
    if let Some(el) = arg("--elenchi") {
        for p in txt(&el) {
            let mut s = String::new();
            std::fs::File::open(&p).and_then(|mut f| f.read_to_string(&mut s)).ok();
            let mut n = 0;
            for riga in s.lines() {
                // parole di almeno 3 lettere: «di», «la» dei nomi composti non devono diventare «nomi»
                for w in parole_di(riga).into_iter().filter(|w| w.chars().count() >= 3) {
                    let e = uni.entry(w).or_default();
                    e.0[nomi] = e.0[nomi].max(MIN_CONTEGGIO * 5);
                    n += 1;
                }
            }
            eprintln!("{}: {} parole da elenco", p.display(), n);
        }
    }
    let uni: HashMap<String, [u32; MAX_LINGUE]> = uni
        .into_iter()
        .map(|(w, (c, pulite))| {
            let mut v = [0u32; MAX_LINGUE];
            for l in 0..MAX_LINGUE {
                v[l] = if l == nomi { c[l] } else { valido(c[l], pulite & (1 << l) != 0) };
            }
            (w, v)
        })
        .filter(|(_, v)| v.iter().any(|&x| x > 0))
        .collect();
    // per ogni lingua le sue parole più frequenti (così una lingua grande non schiaccia le altre)
    let mut tenute: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for li in 0..=nomi {
        let mut v: Vec<(&str, u32)> = uni.iter().filter(|(_, c)| c[li] >= MIN_CONTEGGIO).map(|(w, c)| (w.as_str(), c[li])).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        // i nomi hanno tutti lo stesso conteggio: tagliarli vorrebbe dire tenerli in ordine alfabetico
        if li != nomi {
            v.truncate(PAROLE_PER_LINGUA);
        }
        eprintln!("{}: {} parole", lingue.get(li).map_or("nomi", |s| s.as_str()), v.len());
        tenute.extend(v.into_iter().map(|x| x.0));
    }
    let mut parole: Vec<(&str, &[u32; MAX_LINGUE])> = tenute.iter().map(|w| (*w, &uni[*w])).collect();
    let somma = |c: &[u32; MAX_LINGUE]| c.iter().map(|&x| x as u64).sum::<u64>();
    parole.sort_by(|a, b| somma(b.1).cmp(&somma(a.1)).then(a.0.cmp(b.0)));
    let mut bg: Vec<((String, String), u32)> = bi.into_iter().filter(|((a, b), c)| *c >= MIN_CONTEGGIO && tenute.contains(a.as_str()) && tenute.contains(b.as_str())).collect();
    bg.sort_by(|a, b| b.1.cmp(&a.1));
    bg.truncate(MAX_BIGRAMMI);
    let tmp = format!("{uscita}.tmp");
    let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp).expect("uscita"));
    writeln!(f, "##lingue\t{}\tnomi", lingue.join("\t")).unwrap();
    for (w, c) in &parole {
        let col: Vec<String> = c[..=nomi].iter().map(|x| x.to_string()).collect();
        writeln!(f, "{w}\t{}", col.join("\t")).unwrap();
    }
    writeln!(f, "##bigrammi").unwrap();
    for ((a, b), c) in &bg {
        writeln!(f, "{a} {b}\t{c}").unwrap();
    }
    f.flush().unwrap();
    drop(f);
    std::fs::rename(&tmp, &uscita).expect("rinomina");
    eprintln!("lessico: {} parole, {} bigrammi, lingue {:?} → {uscita}", parole.len(), bg.len(), lingue);
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn parole_solo_ocr() {
        assert!(corpus_ocr(std::path::Path::new("testi/it-libri-1815-1883.txt")));
        assert!(!corpus_ocr(std::path::Path::new("testi/it-gutenberg.txt")));
        assert_eq!(valido(19, false), 0); // «lempo»: solo OCR, rara → fuori
        assert_eq!(valido(19, true), 19); // vista anche in un testo pulito → resta
        assert_eq!(valido(500, false), 500); // solo OCR ma frequente (forme antiche) → resta
    }
}
