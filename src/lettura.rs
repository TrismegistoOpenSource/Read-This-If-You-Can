// SPDX-License-Identifier: MIT
//! Lettura di una pagina intera: la usano il programma rtiyc-ocr e il modulo WebAssembly.

use crate::{ctc, immagine, lessico::Lessico, pagina, rete::Rete};
use std::io::BufRead;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Una pagina PGM P5 dallo stream; None a fine file.
pub fn leggi_pgm(r: &mut impl BufRead) -> Result<Option<(Vec<u8>, usize, usize)>, String> {
    let mut campi: Vec<String> = Vec::new();
    let mut cur = Vec::new();
    let mut commento = false;
    while campi.len() < 4 {
        let mut b = [0u8; 1];
        match r.read(&mut b) {
            Ok(0) => {
                if campi.is_empty() && cur.is_empty() {
                    return Ok(None);
                }
                return Err("intestazione PGM troncata".into());
            }
            Ok(_) => {}
            Err(e) => return Err(e.to_string()),
        }
        let c = b[0];
        if commento {
            commento = c != b'\n';
            continue;
        }
        if c == b'#' && cur.is_empty() {
            commento = true;
        } else if c.is_ascii_whitespace() {
            if !cur.is_empty() {
                campi.push(String::from_utf8_lossy(&cur).into_owned());
                cur.clear();
            }
        } else {
            cur.push(c);
            if cur.len() > 16 {
                return Err("intestazione PGM non valida".into());
            }
        }
    }
    if campi[0] != "P5" || campi[3] != "255" {
        return Err("serve un PGM P5 a 8 bit".into());
    }
    let w: usize = campi[1].parse().map_err(|_| "larghezza non valida")?;
    let h: usize = campi[2].parse().map_err(|_| "altezza non valida")?;
    if w == 0 || h == 0 || w.saturating_mul(h) > 100_000_000 {
        return Err("dimensioni PGM non valide".into());
    }
    let mut d = vec![0u8; w * h];
    r.read_exact(&mut d).map_err(|e| format!("pagina troncata: {e}"))?;
    Ok(Some((d, w, h)))
}

fn json(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Una riga letta: testo grezzo con i frame dei caratteri e le log-probabilità della rete.
#[derive(Default)]
struct Lettura {
    testo: Vec<char>,
    frame: Vec<usize>,
    lp: Vec<f32>,
    t: usize,
    fiducia: f32,
}

/// Lavoro in parallelo sulle righe: `f(i)` per ogni i < n.
fn in_parallelo<F: Fn(usize) + Sync>(n: usize, f: F) {
    // WebAssembly: niente fili, si lavora in fila
    if cfg!(target_family = "wasm") {
        (0..n).for_each(f);
        return;
    }
    let prossima = AtomicUsize::new(0);
    let fili = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    std::thread::scope(|s| {
        for _ in 0..fili {
            s.spawn(|| loop {
                let i = prossima.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                f(i);
            });
        }
    });
}

/// Voto fra più modelli (dallo stesso training, quindi allineati frame per frame): media delle
/// probabilità di ogni carattere in ogni frame. Con un modello solo è la sua uscita.
fn voto(reti: &[Rete], inp: &[f32], nw: usize) -> (Vec<f32>, usize) {
    let (mut lp, t) = crate::rete::avanti(&reti[0], inp, immagine::ALTEZZA, nw);
    if reti.len() == 1 {
        return (lp, t);
    }
    let mut somma: Vec<f32> = lp.iter().map(|v| v.exp()).collect();
    let mut n = 1.0f32;
    for r in &reti[1..] {
        let (l2, t2) = crate::rete::avanti(r, inp, immagine::ALTEZZA, nw);
        if t2 != t || l2.len() != lp.len() {
            continue; // architettura diversa: non vota
        }
        somma.iter_mut().zip(&l2).for_each(|(s, v)| *s += v.exp());
        n += 1.0;
    }
    lp.iter_mut().zip(&somma).for_each(|(l, s)| *l = (s / n).max(1e-30).ln());
    (lp, t)
}

/// Il margine aggiunto sopra (righe < sopra) e sotto (righe >= sotto) la riga, e a sinistra (colonne < sx)
/// e a destra (colonne >= dx), prende il colore della carta: lì ci sarebbero solo pezzi delle righe vicine,
/// dell'altra colonna o del filetto, mentre nel training c'è carta pulita. Carta = 80° percentile del ritaglio.
fn carta_nel_margine(crop: &mut [f32], cw: usize, sopra: usize, sotto: usize, sx: usize, dx: usize) {
    let mut v: Vec<f32> = crop.to_vec();
    if v.is_empty() {
        return;
    }
    let k = (v.len() * 4 / 5).min(v.len() - 1);
    let carta = *v.select_nth_unstable_by(k, |a, b| a.total_cmp(b)).1;
    let ch = crop.len() / cw;
    for y in 0..ch {
        let r = &mut crop[y * cw..(y + 1) * cw];
        if y < sopra || y >= sotto {
            r.iter_mut().for_each(|p| *p = carta);
        } else {
            r[..sx.min(cw)].fill(carta);
            r[dx.min(cw)..].fill(carta);
        }
    }
}

/// Sotto questo angolo la pagina non si ruota: niente sfocatura dell'interpolazione per nulla.
const INCLINAZIONE_MIN: f32 = 0.2;
/// Verso delle righe (`pagina::esame`): sotto questo valore la pagina è di sicuro diritta o capovolta,
/// sopra `VERSO_TRAVERSO` di sicuro girata di 90°; nel mezzo decide la rete leggendo nei due modi.
const VERSO_DIRITTO: f64 = 0.5;
const VERSO_TRAVERSO: f64 = 2.0;
/// Righe più lunghe lette due volte (così come sono e capovolte) per riconoscere la pagina capovolta.
const RIGHE_PER_VERSO: usize = 8;

/// Pagina pronta da leggere: girata di `quarti` × 90° in senso orario, poi raddrizzata se storta.
struct Preparata {
    quarti: u32,
    gq: Vec<u8>,
    wq: usize,
    hq: usize,
    gradi: f32,
    dritta: Option<pagina::Raddrizzata>,
    righe: Vec<pagina::Box>,
    /// righe già lette diritte per scegliere il verso (indice in `righe`): non si rileggono
    lette: Vec<(usize, Lettura)>,
}

impl Preparata {
    /// `gradi`: inclinazione già misurata (per 0° e 180° è la stessa), altrimenti si misura qui.
    fn nuova(g0: &[u8], w0: usize, h0: usize, quarti: u32, gradi: Option<f32>) -> Preparata {
        let (gq, wq, hq) = pagina::gira(g0, w0, h0, quarti);
        let gradi = gradi.unwrap_or_else(|| pagina::inclinazione(&gq, wq, hq));
        // pagina storta: oltre 2-3° le fasce bianche fra le righe spariscono e le righe si uniscono o si tagliano
        let dritta = (gradi.abs() >= INCLINAZIONE_MIN).then(|| pagina::raddrizza(&gq, wq, hq, gradi));
        let mut p = Preparata { quarti, gq, wq, hq, gradi, dritta, righe: Vec::new(), lette: Vec::new() };
        let (g, w, h) = p.vista();
        p.righe = pagina::righe(g, w, h);
        p
    }
    fn vista(&self) -> (&[u8], usize, usize) {
        self.dritta.as_ref().map_or((&self.gq[..], self.wq, self.hq), |d| (&d.g[..], d.w, d.h))
    }
}

/// Ritaglio di una riga con il margine (0 = nero, 1 = bianco), larghezza e altezza.
fn ritaglio(g: &[u8], w: usize, h: usize, b: pagina::Box) -> (Vec<f32>, usize, usize) {
    let bh = b.y1 - b.y0;
    let (mv, mo) = ((bh as f32 * 0.12) as usize, (bh as f32 * 0.3) as usize);
    let (x0, y0) = (b.x0.saturating_sub(mo), b.y0.saturating_sub(mv));
    let (x1, y1) = ((b.x1 + mo).min(w), (b.y1 + mv).min(h));
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut crop = vec![0f32; cw * ch];
    for y in 0..ch {
        for x in 0..cw {
            crop[y * cw + x] = g[(y0 + y) * w + x0 + x] as f32 / 255.0;
        }
    }
    // misurato il 04/12/2026 sulle 6 pagine: parole sbagliate 14,4% → 13,8%, nessuna pagina peggiore
    // ai lati si lascia 1/8 d'altezza di respiro: un punto o un trattino finale può stare appena fuori
    let r = bh / 8;
    carta_nel_margine(&mut crop, cw, b.y0 - y0, b.y1 - y0, (b.x0 - x0).saturating_sub(r), b.x1 - x0 + r);
    (crop, cw, ch)
}

/// La rete legge una riga della pagina; `capovolta`: la riga girata di 180° (per il verso della pagina).
fn leggi_riga(reti: &[Rete], g: &[u8], w: usize, h: usize, b: pagina::Box, capovolta: bool, con_lp: bool) -> Lettura {
    let rete = &reti[0];
    let (mut crop, cw, ch) = ritaglio(g, w, h, b);
    if capovolta {
        crop.reverse();
    }
    let (inp, nw) = immagine::prepara_riga(&crop, cw, ch);
    let (lp, t) = voto(reti, &inp, nw);
    let (cl, fr, pr) = ctc::decodifica(&lp, t, rete.classi());
    let fiducia = if pr.is_empty() { 0.0 } else { pr.iter().sum::<f32>() / pr.len() as f32 };
    let testo = cl.iter().map(|&c| rete.caratteri[c - 1]).collect();
    // le log-probabilità servono solo per la correzione
    let lp = if con_lp { lp } else { Vec::new() };
    Lettura { testo, frame: fr, lp, t, fiducia }
}

/// Fiducia media della rete sulle righe più lunghe, lette così come sono e capovolte. Le letture diritte
/// restano in `p.lette`, così la lettura vera non le rifà.
fn fiducia_dei_versi(reti: &[Rete], p: &mut Preparata, con_lp: bool) -> (f32, f32) {
    let (g, w, h) = p.vista();
    let mut lunghe: Vec<usize> = (0..p.righe.len()).filter(|&i| p.righe[i].x1 - p.righe[i].x0 >= 4 * (p.righe[i].y1 - p.righe[i].y0)).collect();
    lunghe.sort_by_key(|&i| std::cmp::Reverse(p.righe[i].x1 - p.righe[i].x0));
    lunghe.truncate(RIGHE_PER_VERSO);
    if lunghe.is_empty() {
        return (0.0, 0.0);
    }
    let f: Vec<std::sync::Mutex<Lettura>> = (0..2 * lunghe.len()).map(|_| Default::default()).collect();
    in_parallelo(f.len(), |i| *f[i].lock().unwrap() = leggi_riga(reti, g, w, h, p.righe[lunghe[i / 2]], i % 2 == 1, con_lp && i % 2 == 0));
    let f: Vec<Lettura> = f.into_iter().map(|m| m.into_inner().unwrap()).collect();
    let somma = |c: usize| f.iter().skip(c).step_by(2).map(|l| l.fiducia).sum::<f32>() / lunghe.len() as f32;
    let (d, r) = (somma(0), somma(1));
    p.lette = lunghe.into_iter().zip(f.into_iter().step_by(2)).collect();
    (d, r)
}

/// Pagina girata di 90°, 180° o 270°: il profilo dice se le righe sono orizzontali o verticali (quando è
/// netto), la rete dice in quale dei due versi si legge meglio.
fn prepara_pagina(reti: &[Rete], g0: &[u8], w0: usize, h0: usize, con_lp: bool) -> Preparata {
    let (gradi0, verso) = pagina::esame(g0, w0, h0);
    let mut candidate = Vec::new();
    if verso < VERSO_TRAVERSO {
        candidate.push(Preparata::nuova(g0, w0, h0, 0, Some(gradi0)));
    }
    if verso > VERSO_DIRITTO {
        candidate.push(Preparata::nuova(g0, w0, h0, 1, None));
    }
    if candidate.len() == 1 && candidate[0].righe.is_empty() {
        return candidate.pop().unwrap();
    }
    let (mut scelta, mut capovolta, mut meglio) = (0, false, f32::MIN);
    for (i, p) in candidate.iter_mut().enumerate() {
        let (diritta, rovescia) = fiducia_dei_versi(reti, p, con_lp);
        if diritta > meglio {
            (scelta, capovolta, meglio) = (i, false, diritta);
        }
        if rovescia > meglio {
            (scelta, capovolta, meglio) = (i, true, rovescia);
        }
    }
    let p = candidate.swap_remove(scelta);
    if capovolta {
        // girare di 180° non cambia l'inclinazione delle righe
        return Preparata::nuova(g0, w0, h0, p.quarti + 2, Some(p.gradi));
    }
    p
}

/// Legge una pagina: due pagine affiancate (`pagina::piega`) si leggono una alla volta, ognuna
/// raddrizzata col suo angolo; se una delle due risulta girata, si legge l'immagine intera.
pub fn leggi(reti: &[Rete], lessico: Option<&Lessico>, g0: &[u8], w0: usize, h0: usize, ritagli: Option<&str>) -> String {
    let mut n = 0usize;
    let mut spianata = g0.to_vec();
    let g0: &[u8] = if pagina::spiana_ombra(&mut spianata, w0, h0) { &spianata } else { g0 };
    if let Some(xp) = pagina::piega(g0, w0, h0) {
        let meta = |a: usize, b: usize| -> Vec<u8> { (0..h0).flat_map(|y| g0[y * w0 + a..y * w0 + b].iter().copied()).collect() };
        let (sx, dx) = (meta(0, xp), meta(xp, w0));
        let a = leggi_parte(reti, lessico, &sx, xp, h0, ritagli, 0, &mut n);
        let b = leggi_parte(reti, lessico, &dx, w0 - xp, h0, ritagli, xp, &mut n);
        if a.2 == 0 && b.2 == 0 {
            // intestazione della metà con più righe (lingua, inclinazione)
            let testa = if b.1.len() > a.1.len() { b.0 } else { a.0 };
            return format!("{{{testa}\"righe\":[{}]}}\n", [a.1, b.1].concat().join(","));
        }
        n = 0;
    }
    let (testa, righe, _) = leggi_parte(reti, lessico, g0, w0, h0, ritagli, 0, &mut n);
    format!("{{{testa}\"righe\":[{}]}}\n", righe.join(","))
}

/// Intestazione JSON (senza graffe), righe JSON e rotazione in quarti; `dx` si somma alle x
/// (metà destra di due pagine affiancate), `n` numera i ritagli.
#[allow(clippy::too_many_arguments)]
fn leggi_parte(reti: &[Rete], lessico: Option<&Lessico>, g0: &[u8], w0: usize, h0: usize, ritagli: Option<&str>, dx: usize, n: &mut usize) -> (String, Vec<String>, u32) {
    let rete = &reti[0];
    let mut pag = prepara_pagina(reti, g0, w0, h0, lessico.is_some());
    let gia = std::mem::take(&mut pag.lette);
    let (g, w, h) = pag.vista();
    let righe = &pag.righe;
    let k = rete.classi();
    // 1) la rete legge tutte le righe
    let letture: Vec<std::sync::Mutex<Lettura>> = righe.iter().map(|_| Default::default()).collect();
    let mut fatte = vec![false; righe.len()];
    for (i, l) in gia {
        fatte[i] = true;
        *letture[i].lock().unwrap() = l;
    }
    in_parallelo(righe.len(), |i| {
        if !fatte[i] {
            *letture[i].lock().unwrap() = leggi_riga(reti, g, w, h, righe[i], false, lessico.is_some());
        }
    });
    // 2) lingua prevalente della pagina, poi correzione di ogni riga in quella lingua
    let mut lingua = String::new();
    let mut li = 0;
    if let Some(lx) = lessico {
        let grezze: Vec<Vec<char>> = letture.iter().map(|l| l.lock().unwrap().testo.clone()).collect();
        li = lx.lingua(&grezze);
        lingua = lx.nome_lingua(li).to_string();
        let (mu, mi) = grezze.iter().flatten().fold((0, 0), |(u, l), c| (u + c.is_uppercase() as usize, l + c.is_lowercase() as usize));
        let pagina_maiuscola = mu > mi;
        let classe = |c: char| rete.caratteri.iter().position(|&x| x == c).map(|i| i + 1);
        // le alternative di ogni riga (la parte lenta) in parallelo, poi la scelta su tutta la pagina
        let voci: Vec<std::sync::Mutex<Vec<crate::lessico::Voce>>> = letture.iter().map(|_| Default::default()).collect();
        in_parallelo(letture.len(), |i| {
            let mut l = letture[i].lock().unwrap();
            let l = &mut *l;
            lx.maiuscole(&mut l.testo, li, pagina_maiuscola);
            lx.unisci(&mut l.testo, &mut l.frame, &l.lp, l.t, k, &classe, li);
            *voci[i].lock().unwrap() = lx.proposte(&l.testo, &l.frame, &l.lp, l.t, k, &classe, li);
            l.lp = Vec::new();
        });
        let voci: Vec<Vec<crate::lessico::Voce>> = voci.into_iter().map(|v| v.into_inner().unwrap()).collect();
        let mut testi: Vec<Vec<char>> = letture.iter().map(|l| std::mem::take(&mut l.lock().unwrap().testo)).collect();
        lx.decidi(&mut testi, &voci, li);
        for (l, t) in letture.iter().zip(testi) {
            l.lock().unwrap().testo = t;
        }
    }
    let testa = format!("\"modello\":{},\"passo\":{},\"lessico\":{},\"contesto\":{},\"lingua\":{},\"rotazione\":{},\"inclinazione\":{:.2},", json(&rete.versione), rete.passo, lessico.map_or(0, |l| l.parole()), lessico.map_or(0, |l| l.voci_contesto()), json(&lingua), pag.quarti % 4 * 90, pag.gradi);
    let mut o = Vec::new();
    let gw = pag.vista().1;
    for (b, l) in righe.iter().zip(&letture) {
        let l = l.lock().unwrap();
        let t: String = l.testo.iter().collect();
        let t = t.trim();
        // un segno o due letti con poca fiducia sono macchie del margine; i numeri (pagina, capitolo: anche
        // romani come «IV») restano; una «I» sola con fiducia bassa è quasi sempre una macchia
        let romano = t.trim_end_matches('.').chars().all(|c| "IVXLCDM".contains(c));
        // «I» o «II» nell'8% esterno a sinistra o a destra: sono il bordo della pagina o l'ombra della rilegatura
        let al_bordo = b.x0 < gw * 8 / 100 || b.x1 + gw * 8 / 100 > gw;
        let numero = t.chars().any(|c| c.is_ascii_digit()) || (romano && !(al_bordo && t.chars().all(|c| c == 'I')) && l.fiducia >= if t.chars().count() == 1 { 0.5 } else { 0.3 });
        let solo_aste = t.chars().all(|c| "Il|".contains(c));
        if t.is_empty() || (t.chars().count() <= 2 && (l.fiducia < 0.9 || (al_bordo && solo_aste)) && !numero) || crate::lessico::filigrana(t) {
            continue;
        }
        // riga di sola spazzatura (disegni, macchie, ombra della rilegatura): poca fiducia e quasi nessuna parola vera
        if let Some(lx) = lessico {
            let (vere, tutte) = lx.parole_vere(t, li);
            if l.fiducia < 0.5 && 3 * vere < tutte {
                continue;
            }
        }
        if let Some(pre) = ritagli {
            let (crop, cw, ch) = ritaglio(g, w, h, *b);
            let mut d = format!("P5\n{cw} {ch}\n255\n").into_bytes();
            d.extend(crop.iter().map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8));
            std::fs::write(format!("{pre}-{n}.pgm"), d).ok();
        }
        *n += 1;
        // riquadro sulla pagina girata di "rotazione" gradi (non raddrizzata): stesso centro (riportato
        // indietro) e stessa misura, dentro la pagina; lo strato di testo del PDF è orizzontale, quindi un
        // riquadro allargato agli angoli ruotati darebbe solo caratteri più alti del vero
        let (wq, hq) = (pag.wq, pag.hq);
        let k = pag.dritta.as_ref().map_or(1.0, |d| d.scala);
        let (bw, bh) = ((((b.x1 - b.x0) as f32 / k) as usize).min(wq), (((b.y1 - b.y0) as f32 / k) as usize).min(hq));
        let (x, y) = match &pag.dritta {
            Some(d) => {
                let (cx, cy) = d.indietro((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0);
                let x = (cx - bw as f32 / 2.0).round().clamp(0.0, (wq - bw) as f32) as usize;
                let y = (cy - bh as f32 / 2.0).round().clamp(0.0, (hq - bh) as f32) as usize;
                (x, y)
            }
            None => (b.x0, b.y0),
        };
        o.push(format!("{{\"x\":{},\"y\":{},\"w\":{},\"h\":{},\"testo\":{},\"fiducia\":{:.3}}}", x + dx, y, bw, bh, json(t), l.fiducia));
    }
    (testa, o, pag.quarti % 4)
}

