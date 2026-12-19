// SPDX-License-Identifier: MIT
//! rtiyc-addestra --dati <cartella> --uscita <cartella> [--fili 8] [--lotto 32] [--passi-max N] [--senza-scrittura]
//!                [--parti-da <modello.bin>] [--righe-vere <cartella> [--quota-vere 0.3]] [--discesa N]
//! (--righe-vere: righe di scansioni vere, <nome>.pgm come le ritaglia rtiyc-ocr --ritagli e <nome>.txt col
//!  testo; ogni riga del lotto è vera con probabilità --quota-vere, le altre restano sintetiche)
//! (--discesa N: il tasso scende a coseno da quello attuale a 3e-5 in N passi, poi il programma si ferma)
//! (--senza-scrittura: solo font a stampa, per misurare quanto pesa la scrittura a mano)
//! (--parti-da: solo se <uscita> è vuota, copia gli strati uguali da un modello già addestrato)
//!
//! Addestramento senza sorveglianza: genera righe sintetiche, impara, salva da solo.
//! - riprende da <uscita>/ultimo.bin + ultimo.adam se ci sono;
//! - salva ultimo.bin ogni 10 minuti, migliore.bin quando l'errore di prova scende;
//! - rilegge <dati>/testi/*.txt ogni 200 passi (un corpus nuovo entra senza riavvio);
//! - si ferma pulito se compare il file <uscita>/FERMA.

use rtiyc::ctc;
use rtiyc::genera::{pesi_font, trova_corpora, trova_font, Generatore, CARATTERI};
use rtiyc::immagine::ALTEZZA;
use rtiyc::rete::{architettura, avanti, avanti_indietro, Adam, Gradienti, Rete};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Instant, SystemTime};

struct Lavoratore {
    gen: Generatore,
    g: Gradienti,
    perdita: f64,
    buoni: usize,
}

fn ora() -> String {
    let s = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // ora UTC semplice, basta per il registro
    format!("{:02}:{:02}:{:02}Z", (s / 3600) % 24, (s / 60) % 60, s % 60)
}

fn registra(f: &Mutex<std::fs::File>, msg: &str) {
    println!("{msg}");
    if let Ok(mut f) = f.lock() {
        let _ = writeln!(f, "{} {msg}", ora());
    }
}

fn lr(passo: u64) -> f32 {
    let base = 1e-3f32;
    if passo < 500 {
        return 1e-4 + (base - 1e-4) * passo as f32 / 500.0;
    }
    (base * 0.5f32.powf(passo as f32 / 150_000.0)).max(5e-5)
}

/// Righe vere (ritaglio PGM + testo) pronte per la rete; scarta quelle con caratteri sconosciuti.
fn carica_vere(dir: &std::path::Path, car: &[char]) -> Vec<(Vec<f32>, usize, Vec<usize>)> {
    let indice: std::collections::HashMap<char, usize> = car.iter().enumerate().map(|(i, &c)| (c, i + 1)).collect();
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    let mut nomi: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
    nomi.sort();
    for t in nomi {
        let (Ok(testo), Ok(pgm)) = (std::fs::read_to_string(&t), std::fs::read(t.with_extension("pgm"))) else { continue };
        let Some(et) = testo.trim().chars().map(|c| indice.get(&c).copied()).collect::<Option<Vec<usize>>>() else { continue };
        // intestazione «P5\nW H\n255\n» come la scrive rtiyc-ocr
        let mut campi = pgm.splitn(4, |&b| b == b'\n');
        let (_, dim, _, dati) = (campi.next(), campi.next(), campi.next(), campi.next());
        let Some((w, h)) = dim.and_then(|d| std::str::from_utf8(d).ok()).and_then(|d| {
            let mut it = d.split_whitespace().map(|x| x.parse::<usize>().ok());
            Some((it.next()??, it.next()??))
        }) else {
            continue;
        };
        let Some(dati) = dati.filter(|d| d.len() == w * h && !et.is_empty()) else { continue };
        let crop: Vec<f32> = dati.iter().map(|&v| v as f32 / 255.0).collect();
        let (inp, nw) = rtiyc::immagine::prepara_riga(&crop, w, h);
        out.push((inp, nw, et));
    }
    out
}

fn valida(rete: &Rete, set: &[(Vec<f32>, usize, Vec<usize>)], fili: usize) -> f64 {
    let err = AtomicUsize::new(0);
    let tot = AtomicUsize::new(0);
    let prossimo = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..fili {
            s.spawn(|| loop {
                let i = prossimo.fetch_add(1, Ordering::Relaxed);
                if i >= set.len() {
                    break;
                }
                let (inp, w, et) = &set[i];
                let (lp, t) = avanti(rete, inp, ALTEZZA, *w);
                let (cl, _, _) = ctc::decodifica(&lp, t, rete.classi());
                err.fetch_add(ctc::distanza(&cl, et), Ordering::Relaxed);
                tot.fetch_add(et.len(), Ordering::Relaxed);
            });
        }
    });
    err.into_inner() as f64 / tot.into_inner().max(1) as f64
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut dati = None;
    let mut uscita = None;
    let mut fili = 8usize;
    let mut lotto = 32usize;
    let mut passi_max = u64::MAX;
    let mut senza_scrittura = false;
    let mut parti_da: Option<PathBuf> = None;
    let mut dir_vere: Option<PathBuf> = None;
    let mut quota_vere = 0.3f64;
    let mut discesa: Option<u64> = None;
    let mut i = 1;
    while i < args.len() {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        if args[i] == "--senza-scrittura" {
            senza_scrittura = true;
            i += 1;
            continue;
        }
        match args[i].as_str() {
            "--dati" => dati = Some(PathBuf::from(v)),
            "--uscita" => uscita = Some(PathBuf::from(v)),
            "--fili" => fili = v.parse().unwrap_or(8).clamp(1, 64),
            "--lotto" => lotto = v.parse().unwrap_or(32).clamp(1, 1024),
            "--passi-max" => passi_max = v.parse().unwrap_or(u64::MAX),
            "--parti-da" => parti_da = Some(PathBuf::from(v)),
            "--righe-vere" => dir_vere = Some(PathBuf::from(v)),
            "--quota-vere" => quota_vere = v.parse().unwrap_or(0.3f64).clamp(0.0, 1.0),
            "--discesa" => discesa = v.parse().ok(),
            a => {
                eprintln!("argomento sconosciuto: {a}");
                std::process::exit(2);
            }
        }
        i += 2;
    }
    let (Some(dati), Some(uscita)) = (dati, uscita) else {
        eprintln!("uso: rtiyc-addestra --dati <cartella> --uscita <cartella> [--fili 8] [--lotto 32] [--passi-max N]");
        std::process::exit(2);
    };
    std::fs::create_dir_all(&uscita).expect("cartella di uscita");
    let log = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(uscita.join("registro.log")).expect("registro"));

    // famiglie di font: quelle a stampa e (dal 04/12/2026) quelle in stile scrittura a mano
    let famiglie = |n: &str| -> Vec<String> {
        std::fs::read_to_string(dati.join(n)).unwrap_or_default().split('"').enumerate().filter(|(i, s)| i % 2 == 1 && !s.is_empty()).map(|(_, s)| s.to_string()).collect()
    };
    let mut scelti = famiglie("fonts-scelti.json");
    let scrittura: std::collections::HashSet<String> = famiglie("fonts-scrittura.json").into_iter().collect();
    if !senza_scrittura {
        scelti.extend(scrittura.iter().cloned());
    }
    let font = trova_font(&dati.join("google-fonts/ofl"), &scelti);
    if font.is_empty() {
        registra(&log, "nessun font trovato: mi fermo");
        std::process::exit(1);
    }
    // categoria di ogni famiglia dal catalogo (righe tipo {"famiglia": "x", "categoria": "SERIF", …})
    let catalogo = std::fs::read_to_string(dati.join("fonts-catalogo.json")).unwrap_or_default();
    let categorie: std::collections::HashMap<String, String> = catalogo
        .split("\"famiglia\"")
        .skip(1)
        .filter_map(|pezzo| {
            let nome = pezzo.split('"').nth(1)?;
            let cat = pezzo.split("\"categoria\"").nth(1)?.split('"').nth(1)?;
            Some((nome.to_string(), cat.to_string()))
        })
        .collect();
    let categoria = |fam: &str| if scrittura.contains(fam) { "HANDWRITING".to_string() } else { categorie.get(fam).cloned().unwrap_or_default() };
    let pesi = pesi_font(&font, &categoria);
    let mut per_cat: std::collections::BTreeMap<String, (usize, f32)> = Default::default();
    for (p, w) in font.iter().zip(&pesi) {
        let e = per_cat.entry(categoria(p.parent().and_then(|d| d.file_name()).and_then(|x| x.to_str()).unwrap_or(""))).or_default();
        e.0 += 1;
        e.1 += w;
    }
    registra(&log, &format!("font per categoria (file, quota): {per_cat:?}"));
    let dir_testi = dati.join("testi");
    let mut corpora = trova_corpora(&dir_testi);
    registra(&log, &format!("avvio: {} font, {} corpora, {} fili, lotto {}", font.len(), corpora.len(), fili, lotto));

    // --passi-max 0: scrive 40 righe di esempio come PGM in <uscita>/esempi e si ferma (per guardarle)
    if passi_max == 0 {
        let mut g = Generatore::nuovo(5, font.clone()).con_pesi(&pesi);
        let dir = uscita.join("esempi");
        std::fs::create_dir_all(&dir).ok();
        for n in 0..40 {
            if let Some((inp, w, _, testo)) = g.campione(&corpora) {
                let mut d = format!("P5\n{w} {ALTEZZA}\n255\n").into_bytes();
                d.extend(inp.iter().map(|v| 255 - (v * 255.0) as u8));
                std::fs::write(dir.join(format!("{n:02}.pgm")), d).ok();
                std::fs::write(dir.join(format!("{n:02}.txt")), testo).ok();
            }
        }
        return;
    }
    let p_ultimo = uscita.join("ultimo.bin");
    let p_adam = uscita.join("ultimo.adam");
    let p_migliore = uscita.join("migliore.bin");
    let car: Vec<char> = CARATTERI.chars().collect();
    let forme = architettura(car.len() + 1);
    // l'addestramento cambia i pesi: il modello che salva non è più una versione pubblicata (rtiyc-modello la mette)
    // un modello con un'altra architettura non si riprende in silenzio (si userebbe la rete vecchia)
    if let Ok(r) = Rete::carica(&p_ultimo) {
        if !r.ha_forma(&forme) {
            registra(&log, &format!("{} ha un'architettura diversa da quella del programma: uso un'altra cartella di uscita (o --parti-da)", p_ultimo.display()));
            std::process::exit(1);
        }
    }
    let (mut rete, mut adam) = match Rete::carica(&p_ultimo) {
        Ok(r) if r.caratteri == car => {
            let a = Adam::carica(&r, &p_adam).unwrap_or_else(|| Adam::nuovo(&r));
            registra(&log, &format!("riprendo dal passo {}", r.passo));
            (r, a)
        }
        // caratteri nuovi aggiunti in fondo a CARATTERI: si allarga il modello, non si riparte da zero
        Ok(mut r) if car.len() > r.caratteri.len() && car.starts_with(&r.caratteri) => {
            let vecchi = r.caratteri.len();
            let mut a = Adam::carica(&r, &p_adam).unwrap_or_else(|| Adam::nuovo(&r));
            // copie del modello di prima; il «migliore» riparte perché la prova ora ha caratteri nuovi
            std::fs::copy(&p_ultimo, uscita.join(format!("ultimo-{vecchi}car.bin"))).ok();
            if p_migliore.exists() {
                std::fs::copy(&p_migliore, uscita.join(format!("migliore-{vecchi}car.bin"))).ok();
            }
            std::fs::rename(uscita.join("migliore.txt"), uscita.join(format!("migliore-{vecchi}car.txt"))).ok();
            r.allarga(&car[vecchi..], r.passo ^ 0xA11A);
            a.allarga(&r);
            registra(&log, &format!("allargato da {vecchi} a {} caratteri; riprendo dal passo {}", car.len(), r.passo));
            (r, a)
        }
        _ => {
            let mut r = Rete::nuova(car.clone(), &forme, 2026);
            if let Some(p) = &parti_da {
                match Rete::carica(p) {
                    Ok(v) if v.caratteri == car => {
                        let n = r.copia_strati(&v);
                        registra(&log, &format!("parto da {}: copiati i primi {n} strati (passo {})", p.display(), v.passo));
                    }
                    Ok(_) => registra(&log, &format!("{}: caratteri diversi, non copio niente", p.display())),
                    Err(e) => registra(&log, &format!("--parti-da {}: {e}", p.display())),
                }
            }
            let a = Adam::nuovo(&r);
            registra(&log, &format!("modello nuovo: {} parametri, {} classi", r.parametri(), r.classi()));
            (r, a)
        }
    };
    rete.versione.clear();
    let vere = dir_vere.as_deref().map(|d| carica_vere(d, &car)).unwrap_or_default();
    if dir_vere.is_some() {
        registra(&log, &format!("righe vere: {} (quota {:.0}%)", vere.len(), quota_vere * 100.0));
    }
    // discesa del tasso: da quello di adesso a 3e-5 a coseno, poi fermo
    let inizio = rete.passo;
    if let Some(n) = discesa {
        passi_max = passi_max.min(inizio + n);
        registra(&log, &format!("discesa del tasso in {n} passi: dal passo {inizio} al {}", inizio + n));
    }
    let tasso_a = |passo: u64| -> f32 {
        match discesa {
            Some(n) if n > 0 => {
                let (a, b) = (lr(inizio), 3e-5f32);
                let f = ((passo - inizio) as f32 / n as f32).min(1.0);
                b + (a - b) * 0.5 * (1.0 + (std::f32::consts::PI * f).cos())
            }
            _ => lr(passo),
        }
    };
    let mut migliore: f64 = std::fs::read_to_string(uscita.join("migliore.txt")).ok().and_then(|s| s.split_whitespace().next()?.parse().ok()).unwrap_or(f64::MAX);

    // insieme di prova fisso (stesso seme a ogni avvio)
    let mut gv = Generatore::nuovo(777, font.clone()).con_pesi(&pesi);
    let set: Vec<(Vec<f32>, usize, Vec<usize>)> = (0..400).filter_map(|_| gv.campione(&corpora)).map(|(a, w, e, _)| (a, w, e)).collect();
    registra(&log, &format!("insieme di prova: {} righe", set.len()));

    let mut lav: Vec<Lavoratore> = (0..fili)
        .map(|i| Lavoratore { gen: Generatore::nuovo(rete.passo * 1000 + i as u64 + 1, font.clone()).con_pesi(&pesi), g: Gradienti::nuovi(&rete), perdita: 0.0, buoni: 0 })
        .collect();
    let mut totale = Gradienti::nuovi(&rete);
    let mut ultimo_salvataggio = Instant::now();
    if !p_ultimo.exists() {
        rete.salva(&p_ultimo).ok();
    }
    let mut finestra = (0.0f64, 0usize, Instant::now(), 0usize);
    loop {
        if uscita.join("FERMA").exists() || rete.passo >= passi_max {
            rete.salva(&p_ultimo).ok();
            adam.salva(&p_adam).ok();
            std::fs::remove_file(uscita.join("FERMA")).ok();
            registra(&log, &format!("fermo al passo {}: salvato", rete.passo));
            return;
        }
        if rete.passo % 200 == 0 {
            corpora = trova_corpora(&dir_testi);
        }
        let prossimo = AtomicUsize::new(0);
        let corp = &corpora;
        let r = &rete;
        let vere = &vere;
        let passo_ora = rete.passo;
        std::thread::scope(|s| {
            for (li, l) in lav.iter_mut().enumerate() {
                let prossimo = &prossimo;
                s.spawn(move || {
                    // sorteggio semplice e ripetibile per scegliere fra righe vere e sintetiche
                    let mut seme = passo_ora.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (li as u64 + 1).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                    let mut sorte = move || {
                        seme ^= seme << 13;
                        seme ^= seme >> 7;
                        seme ^= seme << 17;
                        seme
                    };
                    l.g.azzera();
                    l.perdita = 0.0;
                    l.buoni = 0;
                    while prossimo.fetch_add(1, Ordering::Relaxed) < lotto {
                        let preso;
                        let (inp, w, et): (&[f32], usize, &[usize]) = if !vere.is_empty() && (sorte() % 10_000) as f64 / 10_000.0 < quota_vere {
                            let v = &vere[(sorte() % vere.len() as u64) as usize];
                            (&v.0, v.1, &v.2)
                        } else {
                            let Some((a, b, c, _)) = l.gen.campione(corp) else { continue };
                            preso = (a, b, c);
                            (&preso.0, preso.1, &preso.2)
                        };
                        if let Some(p) = avanti_indietro(r, inp, ALTEZZA, w, et, &mut l.g) {
                            if p.is_finite() {
                                l.perdita += p as f64;
                                l.buoni += 1;
                            }
                        }
                    }
                });
            }
        });
        totale.azzera();
        let mut perdita = 0.0;
        let mut buoni = 0;
        for l in &lav {
            totale.somma(&l.g);
            perdita += l.perdita;
            buoni += l.buoni;
        }
        if buoni == 0 {
            continue;
        }
        let k = 1.0 / buoni as f32;
        totale.w.iter_mut().chain(totale.b.iter_mut()).for_each(|v| v.iter_mut().for_each(|x| *x *= k));
        let tasso = tasso_a(rete.passo);
        let norma = adam.passo(&mut rete, &totale, tasso, 5.0);
        rete.passo += 1;
        finestra.0 += perdita;
        finestra.1 += buoni;
        finestra.3 += 1;
        if rete.passo % 20 == 0 {
            let dt = finestra.2.elapsed().as_secs_f64();
            registra(&log, &format!("passo {} perdita {:.3} norma {:.2} lr {:.2e} righe/s {:.1}", rete.passo, finestra.0 / finestra.1.max(1) as f64, norma, tasso_a(rete.passo), finestra.1 as f64 / dt.max(1e-6)));
            finestra = (0.0, 0, Instant::now(), 0);
        }
        let valida_ora = rete.passo % 1000 == 0;
        if valida_ora {
            let cer = valida(&rete, &set, fili);
            registra(&log, &format!("PROVA passo {} errore sui caratteri {:.2}% (migliore {:.2}%)", rete.passo, cer * 100.0, if migliore < 1e9 { migliore * 100.0 } else { 100.0 }));
            if cer < migliore {
                migliore = cer;
                rete.salva(&p_migliore).ok();
                std::fs::write(uscita.join("migliore.txt"), format!("{cer} passo {}\n", rete.passo)).ok();
            }
        }
        if valida_ora || ultimo_salvataggio.elapsed().as_secs() >= 600 {
            rete.salva(&p_ultimo).ok();
            adam.salva(&p_adam).ok();
            std::fs::write(
                uscita.join("stato.txt"),
                format!("passo {}\nerrore di prova migliore {:.2}%\naggiornato {}\n", rete.passo, if migliore < 1e9 { migliore * 100.0 } else { 100.0 }, ora()),
            )
            .ok();
            ultimo_salvataggio = Instant::now();
        }
    }
}
