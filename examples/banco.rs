// SPDX-License-Identifier: MIT
//! Misura su un filo: quanto costa generare una riga e quanto il passo avanti/indietro.
use rtiyc::genera::*;
use rtiyc::rete::*;
use std::time::Instant;
fn main() {
    let dati = std::path::PathBuf::from(std::env::args().nth(1).expect("cartella dati"));
    let scelti: Vec<String> = std::fs::read_to_string(dati.join("fonts-scelti.json")).unwrap().split('"').enumerate().filter(|(i, s)| i % 2 == 1 && !s.is_empty()).map(|(_, s)| s.to_string()).collect();
    let font = trova_font(&dati.join("google-fonts/ofl"), &scelti);
    let corpora = trova_corpora(&dati.join("testi"));
    let mut g = Generatore::nuovo(1, font);
    let car: Vec<char> = CARATTERI.chars().collect();
    let r = Rete::nuova(car.clone(), &architettura(car.len() + 1), 1);
    let mut gr = Gradienti::nuovi(&r);
    for _ in 0..30 { g.campione(&corpora); }
    let t = Instant::now();
    let c: Vec<_> = (0..100).filter_map(|_| g.campione(&corpora)).collect();
    let tg = t.elapsed().as_secs_f64();
    let lw: usize = c.iter().map(|x| x.1).sum();
    let t = Instant::now();
    for (inp, w, et, _) in &c { avanti_indietro(&r, inp, 32, *w, et, &mut gr); }
    let tr = t.elapsed().as_secs_f64();
    println!("genera {:.1} ms/riga, rete {:.1} ms/riga, larghezza media {}", tg * 10.0, tr * 10.0, lw / c.len());
}
