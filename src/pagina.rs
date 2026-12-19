// SPDX-License-Identifier: MIT
//! Struttura della pagina: soglia di Otsu, componenti connesse, taglio XY ricorsivo
//! (prima le colonne larghe, poi le righe). Restituisce le righe in ordine di lettura.

#[derive(Clone, Copy, Debug)]
pub struct Box {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize, // escluso
    pub y1: usize, // escluso
}

impl Box {
    fn h(&self) -> usize {
        self.y1 - self.y0
    }
    fn w(&self) -> usize {
        self.x1 - self.x0
    }
    fn unisci(&self, o: &Box) -> Box {
        Box { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
}

fn otsu(g: &[u8]) -> u8 {
    let mut ist = [0f64; 256];
    for &v in g {
        ist[v as usize] += 1.0;
    }
    let tot = g.len() as f64;
    let somma: f64 = ist.iter().enumerate().map(|(i, c)| i as f64 * c).sum();
    let (mut sb, mut wb, mut best, mut soglia) = (0.0, 0.0, 0.0, 128u8);
    for t in 0..256 {
        wb += ist[t];
        if wb == 0.0 {
            continue;
        }
        let wf = tot - wb;
        if wf == 0.0 {
            break;
        }
        sb += t as f64 * ist[t];
        let mb = sb / wb;
        let mf = (somma - sb) / wf;
        let v = wb * wf * (mb - mf) * (mb - mf);
        if v > best {
            best = v;
            soglia = t as u8;
        }
    }
    soglia
}

/// Componenti connesse (8 vicini) dell'inchiostro, come riquadri con numero di punti.
fn componenti(ink: &[bool], w: usize, h: usize) -> Vec<(Box, usize)> {
    // tratti orizzontali per riga, uniti con quelli della riga sopra
    let mut padre: Vec<u32> = Vec::new();
    fn radice(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    let mut tratti: Vec<(usize, usize, usize, u32)> = Vec::new(); // y, x0, x1 (escluso), etichetta
    let mut prec: (usize, usize) = (0, 0); // intervallo in `tratti` della riga precedente
    for y in 0..h {
        let inizio = tratti.len();
        let r = &ink[y * w..(y + 1) * w];
        let mut x = 0;
        while x < w {
            if !r[x] {
                x += 1;
                continue;
            }
            let x0 = x;
            while x < w && r[x] {
                x += 1;
            }
            let id = padre.len() as u32;
            padre.push(id);
            for j in prec.0..prec.1 {
                let (_, a0, a1, e) = tratti[j];
                if a0 <= x && a1 + 1 > x0 {
                    let (ra, rb) = (radice(&mut padre, e), radice(&mut padre, id));
                    if ra != rb {
                        padre[ra.max(rb) as usize] = ra.min(rb);
                    }
                }
            }
            tratti.push((y, x0, x, id));
        }
        prec = (inizio, tratti.len());
    }
    let mut mappa: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    let mut out: Vec<(Box, usize)> = Vec::new();
    for &(y, x0, x1, e) in &tratti {
        let r = radice(&mut padre, e);
        let i = *mappa.entry(r).or_insert_with(|| {
            out.push((Box { x0, y0: y, x1, y1: y + 1 }, 0));
            out.len() - 1
        });
        let b = &mut out[i];
        b.0 = b.0.unisci(&Box { x0, y0: y, x1, y1: y + 1 });
        b.1 += x1 - x0;
    }
    out
}

fn mediana(mut v: Vec<usize>) -> usize {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    v[v.len() / 2]
}

fn mediana_pesata(mut v: Vec<(usize, usize)>) -> usize {
    v.sort_unstable();
    let tot: usize = v.iter().map(|p| p.1).sum();
    let mut acc = 0;
    for (x, p) in v {
        acc += p;
        if acc * 2 >= tot {
            return x;
        }
    }
    0
}

/// Gruppi di riquadri separati da vuoti più larghi di `vuoto` lungo un asse.
fn gruppi(boxes: &[Box], orizzontale: bool, vuoto: usize) -> Vec<Vec<Box>> {
    let mut b = boxes.to_vec();
    if orizzontale {
        b.sort_by_key(|x| x.x0);
    } else {
        b.sort_by_key(|x| x.y0);
    }
    let mut out: Vec<Vec<Box>> = Vec::new();
    let mut fine = 0usize;
    for x in b {
        let (a0, a1) = if orizzontale { (x.x0, x.x1) } else { (x.y0, x.y1) };
        if out.is_empty() || a0 > fine + vuoto {
            out.push(vec![x]);
            fine = a1;
        } else {
            out.last_mut().unwrap().push(x);
            fine = fine.max(a1);
        }
    }
    out
}

fn riquadro(v: &[Box]) -> Box {
    v.iter().skip(1).fold(v[0], |a, b| a.unisci(b))
}

/// Riquadro di una riga: le lettere fanno la riga; i pezzi piccoli (accenti, punti, virgole) entrano
/// solo se le stanno vicino, così una macchiolina sopra o un filetto sotto non allargano il ritaglio.
fn riquadro_riga(v: &[Box], mh: usize) -> Box {
    // un pezzo alto più di 2,5 lettere è fatto di due righe che si toccano (gamba della p sull'asta della t):
    // non decide l'altezza della riga
    let corpo: Vec<Box> = v.iter().filter(|b| b.h() * 2 >= mh && b.h() * 2 <= 5 * mh).cloned().collect();
    if corpo.is_empty() {
        return riquadro(v);
    }
    let mut r = riquadro(&corpo);
    let m = mh / 2;
    for b in v.iter().filter(|b| b.h() * 2 < mh) {
        if b.y1 + m >= r.y0 && b.y0 <= r.y1 + m && b.x1 + mh >= r.x0 && b.x0 <= r.x1 + mh {
            r = r.unisci(b);
        }
    }
    r
}

/// Unisce le fasce piccole (puntini delle i, accenti staccati) alla fascia vicina.
fn unisci_piccole(mut fasce: Vec<Vec<Box>>, mh: usize) -> Vec<Vec<Box>> {
    let piccola = |f: &Vec<Box>| f.iter().map(|b| b.h()).max().unwrap_or(0) * 2 < mh;
    let mut i = 0;
    while fasce.len() > 1 && i < fasce.len() {
        if piccola(&fasce[i]) {
            let r = riquadro(&fasce[i]);
            let c = (r.y0 + r.y1) / 2;
            let dist = |j: usize| {
                let q = riquadro(&fasce[j]);
                if c < q.y0 { q.y0 - c } else { c.saturating_sub(q.y1) }
            };
            let j = if i == 0 {
                1
            } else if i + 1 == fasce.len() {
                i - 1
            } else if dist(i - 1) <= dist(i + 1) {
                i - 1
            } else {
                i + 1
            };
            let f = fasce.remove(i);
            let j = if j > i { j - 1 } else { j };
            fasce[j].extend(f);
            i = 0;
            continue;
        }
        i += 1;
    }
    fasce
}

/// Divide una fascia di più righe che si toccano (discendenti sugli ascendenti, pagina un po' storta)
/// con il profilo orizzontale dell'inchiostro: una riga per ogni picco, taglio nella valle fra due picchi.
/// Ogni componente va alla riga che contiene il suo centro. None se la fascia è una riga sola.
fn dividi_profilo(boxes: &[Box], ink: &[bool], w: usize, mh: usize) -> Option<Vec<Vec<Box>>> {
    let r = riquadro(boxes);
    let p: Vec<f32> = (r.y0..r.y1).map(|y| ink[y * w + r.x0..y * w + r.x1].iter().filter(|&&b| b).count() as f32).collect();
    let s = (mh / 6).max(1);
    let ps: Vec<f32> = (0..p.len()).map(|i| p[i.saturating_sub(s)..(i + s + 1).min(p.len())].iter().sum::<f32>()).collect();
    let massimo = ps.iter().cloned().fold(0.0, f32::max);
    // mezza altezza: con righe fitte il picco di una riga può stare a meno di 0,7 altezze da quello dopo; due
    // picchi della stessa riga non passano comunque il controllo della valle
    let d = (mh / 2).max(2);
    // un picco piatto (stesso valore su più righe, frequente coi caratteri a spaziatura fissa) conta una volta
    let mut picchi: Vec<usize> = Vec::new();
    for i in 0..ps.len() {
        let picco = ps[i] >= 0.1 * massimo
            && (i.saturating_sub(d)..i).all(|j| ps[j] <= ps[i])
            && (i + 1..(i + d + 1).min(ps.len())).all(|j| ps[j] <= ps[i]);
        if picco && picchi.last().is_none_or(|&u| i > u + d) {
            picchi.push(i);
        }
    }
    let mut tagli = Vec::new();
    for c in picchi.windows(2) {
        let v = (c[0]..c[1]).min_by(|&a, &b| ps[a].total_cmp(&ps[b])).unwrap();
        if ps[v] < 0.6 * ps[c[0]].min(ps[c[1]]) {
            tagli.push(r.y0 + v);
            continue;
        }
        // righe fitte (interlinea quasi zero): la media su ±s nasconde lo stacco di 1–3 righe di pixel;
        // si guarda allora il profilo quasi grezzo (±1) contro la media per riga dei due picchi
        let m3 = |i: usize| p[i.saturating_sub(1)..(i + 2).min(p.len())].iter().sum::<f32>() / 3.0;
        let v1 = (c[0]..c[1]).min_by(|&a, &b| m3(a).total_cmp(&m3(b))).unwrap();
        if m3(v1) < 0.15 * ps[c[0]].min(ps[c[1]]) / (2 * s + 1) as f32 {
            tagli.push(r.y0 + v1);
        }
    }
    if tagli.is_empty() {
        return None;
    }
    let mut parti = vec![Vec::new(); tagli.len() + 1];
    for b in boxes {
        let c = (b.y0 + b.y1) / 2;
        parti[tagli.iter().filter(|&&t| c >= t).count()].push(*b);
    }
    parti.retain(|x| !x.is_empty());
    Some(parti)
}

/// Colonne di un gruppo, in ordine di lettura. Un vuoto di due altezze di lettera da cima a fondo separa
/// sempre. In un blocco alto si cerca poi un canale bianco largo un'altezza che resti vuoto per almeno
/// 8 fasce alte una lettera (circa 4 righe): ciò che sta sopra il canale (testata, titolo largo) si legge
/// prima, poi la colonna di sinistra intera, poi quella di destra, poi ciò che sta sotto. Le due parti
/// devono essere larghe almeno 8 altezze: i numeri di un elenco restano con il loro testo.
fn colonne(boxes: &[Box], fil: &[Box], mh: usize) -> Vec<Vec<Box>> {
    let col = gruppi(boxes, true, 2 * mh);
    let r = riquadro(boxes);
    if col.len() > 1 || r.h() < 6 * mh || r.w() < 17 * mh {
        return col;
    }
    // dividi: sopra la striscia, sinistra, destra, sotto; None se una delle due parti è troppo piccola
    // `fx`: per un taglio su filetto, i suoi bordi; i pezzi stretti che ci stanno sopra sono resti del
    // filetto spezzato (legherebbero due righe in una) e si scartano
    let dividi = |ys: usize, ye: usize, cx: usize, fx: Option<(usize, usize)>| -> Option<Vec<Vec<Box>>> {
        let mut parti = vec![Vec::new(); 4];
        for b in boxes {
            if let Some((f0, f1)) = fx {
                if b.w() < mh && b.x1 + 3 > f0 && b.x0 < f1 + 3 && b.y1 > ys && b.y0 < ye {
                    continue;
                }
            }
            let (cy, bx) = ((b.y0 + b.y1) / 2, (b.x0 + b.x1) / 2);
            let k = if cy < ys { 0 } else if cy >= ye { 3 } else if bx < cx { 1 } else { 2 };
            parti[k].push(*b);
        }
        let largo = |v: &Vec<Box>| v.len() >= 3 && riquadro(v).w() >= 8 * mh;
        if !largo(&parti[1]) || !largo(&parti[2]) {
            return None;
        }
        parti.retain(|p| !p.is_empty());
        Some(parti)
    };
    // un filetto verticale lungo dentro il gruppo separa le colonne anche se il testo gli arriva vicino
    let mut fil_dentro: Vec<(usize, usize, Box)> = fil
        .iter()
        .filter(|f| f.x0 > r.x0 && f.x1 < r.x1)
        .map(|f| (f.y0.max(r.y0), f.y1.min(r.y1), *f))
        .filter(|f| f.1 > f.0 && f.1 - f.0 >= (8 * mh).max(r.h() / 4))
        .collect();
    fil_dentro.sort_by_key(|f| std::cmp::Reverse(f.1 - f.0));
    for (ys, ye, f) in fil_dentro {
        if let Some(p) = dividi(ys, ye, (f.x0 + f.x1) / 2, Some((f.x0, f.x1))) {
            return p;
        }
    }
    let (nr, w) = (r.h().div_ceil(mh), r.w());
    // occupato[riga][x] in somme prefisse: una striscia [x, x+mh) è vuota nella fascia se la somma è 0
    let mut pre = vec![0u32; nr * (w + 1)];
    {
        let mut diff = vec![0i32; nr * (w + 1)];
        for b in boxes {
            for f in (b.y0 - r.y0) / mh..=(b.y1 - 1 - r.y0) / mh {
                diff[f * (w + 1) + b.x0 - r.x0] += 1;
                diff[f * (w + 1) + b.x1 - r.x0] -= 1;
            }
        }
        for f in 0..nr {
            let (mut c, mut s) = (0i32, 0u32);
            for x in 0..w {
                c += diff[f * (w + 1) + x];
                s += (c > 0) as u32;
                pre[f * (w + 1) + x + 1] = s;
            }
        }
    }
    // il canale deve restare vuoto per metà del blocco: in una pagina a una colonna gli spazi fra parole
    // non si allineano così a lungo
    let soglia = (nr / 2).max(12);
    // per ogni x: la serie più lunga di fasce in cui la striscia è vuota
    let mut migliore: Option<(usize, Vec<Vec<Box>>)> = None; // (lunghezza del canale, parti)
    let mut x = 0;
    while x + mh <= w {
        let (mut lung, mut ini, mut cur) = (0, 0, 0);
        for f in 0..nr {
            if pre[f * (w + 1) + x + mh] == pre[f * (w + 1) + x] {
                cur += 1;
                if cur > lung {
                    lung = cur;
                    ini = f + 1 - cur;
                }
            } else {
                cur = 0;
            }
        }
        if lung >= soglia && migliore.as_ref().is_none_or(|m| lung > m.0) {
            let (ys, ye, cx) = (r.y0 + ini * mh, r.y0 + (ini + lung) * mh, r.x0 + x + mh / 2);
            if let Some(p) = dividi(ys, ye, cx, None) {
                migliore = Some((lung, p));
            }
        }
        x += 1;
    }
    match migliore {
        Some((_, p)) => p,
        None => col,
    }
}

fn taglia(boxes: Vec<Box>, fil: &[Box], ink: &[bool], w: usize, mh: usize, prof: u32, out: &mut Vec<Box>) {
    if boxes.is_empty() {
        return;
    }
    if prof < 40 {
        let col = colonne(&boxes, fil, mh);
        if col.len() > 1 {
            for c in col {
                taglia(c, fil, ink, w, mh, prof + 1, out);
            }
            return;
        }
        let fasce = unisci_piccole(gruppi(&boxes, false, 0), mh);
        if fasce.len() > 1 {
            for f in fasce {
                taglia(f, fil, ink, w, mh, prof + 1, out);
            }
            return;
        }
    }
    // una sola fascia: se è alta come più righe (ascendenti e discendenti che si toccano), si divide per centri
    let r = riquadro(&boxes);
    if r.h() * 2 > 3 * mh && boxes.len() > 3 {
        if let Some(parti) = dividi_profilo(&boxes, ink, w, mh) {
            for p in unisci_piccole(parti, mh) {
                out.push(riquadro_riga(&p, mh));
            }
            return;
        }
    }
    if r.h() > 3 * mh && boxes.len() > 3 {
        let mut b = boxes.clone();
        b.sort_by_key(|x| x.y0 + x.y1);
        let mut parti: Vec<Vec<Box>> = vec![vec![b[0]]];
        for w in b.windows(2) {
            let (c0, c1) = ((w[0].y0 + w[0].y1) / 2, (w[1].y0 + w[1].y1) / 2);
            if c1 > c0 + mh {
                parti.push(vec![]);
            }
            parti.last_mut().unwrap().push(w[1]);
        }
        if parti.len() > 1 {
            for p in unisci_piccole(parti, mh) {
                out.push(riquadro_riga(&p, mh));
            }
            return;
        }
    }
    out.push(riquadro_riga(&boxes, mh));
}

/// Righe della pagina in ordine di lettura.
/// Inchiostro (soglia di Otsu; l'inchiostro è la parte meno estesa, così vale anche per pagine in
/// negativo) e colore della carta (mediana dei punti non d'inchiostro).
fn maschera(g: &[u8]) -> (Vec<bool>, u8) {
    let t = otsu(g);
    let scuri = g.iter().filter(|&&v| v <= t).count();
    let inchiostro_scuro = scuri * 2 <= g.len();
    let ink: Vec<bool> = g.iter().map(|&v| if inchiostro_scuro { v <= t } else { v > t }).collect();
    let mut ist = [0usize; 256];
    g.iter().zip(&ink).filter(|(_, &i)| !i).for_each(|(&v, _)| ist[v as usize] += 1);
    let (tot, mut acc) = (ist.iter().sum::<usize>(), 0);
    let carta = (0..256).find(|&v| {
        acc += ist[v];
        acc * 2 >= tot
    });
    (ink, carta.unwrap_or(255) as u8)
}

/// Inclinazione delle righe in gradi (positiva = la riga scende verso destra), fra −6° e +6°; 0 se la
/// pagina non ha righe riconoscibili. Metodo dei profili (lo stesso di Leptonica): la pagina ridotta si
/// inclina di molti angoli, prima a passi di 0,25° poi di 0,02°, e vince l'angolo col profilo orizzontale
/// più netto (somma dei quadrati delle differenze fra righe vicine). Si inclina con uno scorrimento
/// (y − x·tan θ), che per angoli piccoli è uguale a una rotazione e costa molto meno.
pub fn inclinazione(g: &[u8], w: usize, h: usize) -> f32 {
    if w < 16 || h < 16 {
        return 0.0;
    }
    let (cella, wr, hr) = celle(g, w, h);
    match profilo(&cella, wr, hr) {
        // senza righe di testo il profilo è piatto a ogni angolo: meglio non toccare niente
        Some((a, massimo, minimo)) if massimo >= minimo * 1.2 => a,
        _ => 0.0,
    }
}

/// Inclinazione (come `inclinazione`) e verso delle righe: rapporto fra il profilo migliore delle colonne
/// e quello delle righe. Con le righe di testo orizzontali di solito è sotto 0,4, con la pagina girata di
/// 90° sopra 2,5; pagine fitte o a 1 bit (dizionari, bibliografie) possono stare intorno a 1.
pub fn esame(g: &[u8], w: usize, h: usize) -> (f32, f64) {
    if w < 16 || h < 16 {
        return (0.0, 0.0);
    }
    let (cella, wr, hr) = celle(g, w, h);
    let mut trasposta = vec![false; wr * hr];
    for y in 0..hr {
        for x in 0..wr {
            trasposta[x * hr + y] = cella[y * wr + x];
        }
    }
    match (profilo(&cella, wr, hr), profilo(&trasposta, hr, wr)) {
        (Some((a, righe, minimo)), Some((_, colonne, _))) if righe > 0.0 => (if righe >= minimo * 1.2 { a } else { 0.0 }, colonne / righe),
        (Some((a, righe, minimo)), _) => (if righe >= minimo * 1.2 { a } else { 0.0 }, 0.0),
        _ => (0.0, 0.0),
    }
}

/// Cancella dall'inchiostro, dentro il riquadro (x0, y0, x1, y1), i tratti orizzontali lunghi almeno `lo`
/// e quelli verticali lunghi almeno `lv` (linee di tabelle e filetti). Restituisce i punti cancellati in
/// verticale, che servono a ritrovare i filetti delle colonne.
fn togli_filetti(ink: &mut [bool], w: usize, r: (usize, usize, usize, usize), lo: usize, lv: usize) -> Vec<bool> {
    let (x0, y0, x1, y1) = r;
    let (rw, rh) = (x1 - x0, y1 - y0);
    let mut via = vec![false; rw * rh];
    let mut vert = vec![false; rw * rh];
    for y in 0..rh {
        let mut x = 0;
        while x < rw {
            let a = x;
            while x < rw && ink[(y0 + y) * w + x0 + x] {
                x += 1;
            }
            if x - a >= lo {
                via[y * rw + a..y * rw + x].iter_mut().for_each(|v| *v = true);
            }
            x += 1;
        }
    }
    for x in 0..rw {
        let mut y = 0;
        while y < rh {
            let a = y;
            while y < rh && ink[(y0 + y) * w + x0 + x] {
                y += 1;
            }
            if y - a >= lv {
                (a..y).for_each(|yy| {
                    via[yy * rw + x] = true;
                    vert[yy * rw + x] = true;
                });
            }
            y += 1;
        }
    }
    for y in 0..rh {
        for x in 0..rw {
            if via[y * rw + x] {
                ink[(y0 + y) * w + x0 + x] = false;
            }
        }
    }
    vert
}

/// Pagina ridotta a ~1500 punti sul lato lungo: una cella con inchiostro vale un punto.
fn celle(g: &[u8], w: usize, h: usize) -> (Vec<bool>, usize, usize) {
    let (mut ink, _) = maschera(g);
    // le linee lunghe di una tabella non sono righe di testo: girerebbero la pagina di 90°
    let l = (w.max(h) / 25).max(20);
    togli_filetti(&mut ink, w, (0, 0, w, h), l, l);
    let r = (w.max(h) / 1500).max(1);
    let (wr, hr) = (w.div_ceil(r), h.div_ceil(r));
    let mut cella = vec![false; wr * hr];
    for y in 0..h {
        for x in 0..w {
            if ink[y * w + x] {
                cella[(y / r) * wr + x / r] = true;
            }
        }
    }
    (cella, wr, hr)
}

/// Angolo col profilo orizzontale più netto, il suo punteggio e il punteggio peggiore fra gli angoli grossi
/// (sulla pagina ridotta da `celle`).
fn profilo(cella: &[bool], wr: usize, hr: usize) -> Option<(f32, f64, f64)> {
    let punti: Vec<(f32, f32)> = (0..wr * hr).filter(|&i| cella[i]).map(|i| ((i % wr) as f32 - wr as f32 / 2.0, (i / wr) as f32)).collect();
    if punti.len() < 200 {
        return None;
    }
    let bordo = (wr as f32 / 2.0 * 0.11).ceil() as usize + 2; // tan 6° ≈ 0,105
    let mut prof = vec![0u32; hr + 2 * bordo];
    let mut punteggio = |gradi: f32| -> f64 {
        prof.iter_mut().for_each(|v| *v = 0);
        let t = gradi.to_radians().tan();
        for &(x, y) in &punti {
            prof[(y - x * t + bordo as f32) as usize] += 1;
        }
        prof.windows(2).map(|p| (p[1] as f64 - p[0] as f64).powi(2)).sum()
    };
    let grossi: Vec<(f32, f64)> = (-24..=24).map(|k| k as f32 * 0.25).map(|a| (a, punteggio(a))).collect();
    let (mut meglio, mut massimo) = grossi.iter().fold((0.0, f64::MIN), |m, &(a, s)| if s > m.1 { (a, s) } else { m });
    let minimo = grossi.iter().map(|g| g.1).fold(f64::MAX, f64::min);
    let centro = meglio;
    for k in -12..=12 {
        let a = centro + k as f32 * 0.02;
        let s = punteggio(a);
        if s > massimo {
            (meglio, massimo) = (a, s);
        }
    }
    Some((meglio, massimo, minimo))
}

/// Due pagine affiancate (libro scansionato aperto): l'immagine è più larga che alta e verso il centro
/// c'è una striscia senza inchiostro fra due blocchi scritti. Restituisce la x della piega, così ogni
/// pagina si raddrizza col suo angolo (le due metà di una scansione sono spesso storte in modo diverso).
/// Toglie le ombre larghe della carta (rilegatura, pieghe): per ogni striscia di 128 righe e ogni colonna
/// il livello della carta è il 90° percentile; nella metà centrale della larghezza, dove è grigio (60..0,85 della carta tipica) i pixel si
/// schiariscono in proporzione. Le zone nere (bordi della scansione, foto) non si toccano. Restituisce
/// false e non cambia niente se l'ombra non c'è.
pub fn spiana_ombra(g: &mut [u8], w: usize, h: usize) -> bool {
    const B: usize = 128;
    // solo scansioni ad alta risoluzione (circa 200 dpi o più): a bassa risoluzione le aste sottili
    // sembrerebbero fondo e sparirebbero (newamericancycl, 130 dpi: CER da 34% a 94%)
    if w * h < 2_500_000 {
        return false;
    }
    // media 5×5: l'ombra stampata a puntini (retino) diventa grigia e si misura come quella continua
    let mut ii = vec![0u32; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut riga = 0u32;
        for x in 0..w {
            riga += g[y * w + x] as u32;
            ii[(y + 1) * (w + 1) + x + 1] = ii[y * (w + 1) + x + 1] + riga;
        }
    }
    let m: Vec<u8> = (0..w * h)
        .map(|i| {
            let (y, x) = (i / w, i % w);
            let (ya, yb, xa, xb) = (y.saturating_sub(2), (y + 3).min(h), x.saturating_sub(2), (x + 3).min(w));
            let s = ii[yb * (w + 1) + xb] + ii[ya * (w + 1) + xa] - ii[ya * (w + 1) + xb] - ii[yb * (w + 1) + xa];
            (s / ((yb - ya) * (xb - xa)) as u32) as u8
        })
        .collect();
    let nb = h.div_ceil(B);
    let mut liv = vec![0f32; nb * w];
    let mut ist = vec![0u32; 256];
    for b in 0..nb {
        let (y0, y1) = (b * B, ((b + 1) * B).min(h));
        for x in 0..w {
            ist.iter_mut().for_each(|v| *v = 0);
            for y in (y0..y1).step_by(2) {
                ist[m[y * w + x] as usize] += 1;
            }
            let tot: u32 = ist.iter().sum();
            let (mut acc, mut v) = (0u32, 255usize);
            for (i, &c) in ist.iter().enumerate() {
                acc += c;
                if acc * 10 >= tot * 9 {
                    v = i;
                    break;
                }
            }
            liv[b * w + x] = v as f32;
        }
    }
    // media su ±12 colonne: una colonna di testo fitto non deve sembrare ombra
    let r = 12;
    let mut lisc = vec![0f32; nb * w];
    for b in 0..nb {
        let riga = &liv[b * w..(b + 1) * w];
        for x in 0..w {
            let (a, z) = (x.saturating_sub(r), (x + r + 1).min(w));
            let mut v: Vec<f32> = riga[a..z].to_vec();
            v.sort_by(|p, q| p.total_cmp(q));
            lisc[b * w + x] = v[v.len() * 3 / 4];
        }
    }
    let mut tutti = lisc.clone();
    tutti.sort_by(|p, q| p.total_cmp(q));
    let carta = tutti[tutti.len() * 3 / 4].max(1.0);
    // solo la fascia centrale (piega di due pagine affiancate): le ombre ai bordi della scansione non si
    // toccano (su cassellshousehol, carta scura con ombra al bordo, schiarirle portava il CER da 0,2% a 94%)
    let (xa, xb) = (w / 4, w * 3 / 4);
    let ombra = |v: f32| (60.0..0.85 * carta).contains(&v);
    let in_ombra = (0..nb).map(|b| (xa..xb).filter(|&x| ombra(lisc[b * w + x])).count()).sum::<usize>();
    if in_ombra * 50 < nb * (xb - xa) {
        return false;
    }
    for y in 0..h {
        // fra le strisce si interpola, per non vedere gradini
        let t = (y as f32 + 0.5) / B as f32 - 0.5;
        let b0 = (t.floor().max(0.0) as usize).min(nb - 1);
        let b1 = (b0 + 1).min(nb - 1);
        let f = (t - b0 as f32).clamp(0.0, 1.0);
        for x in xa..xb {
            let l = lisc[b0 * w + x] * (1.0 - f) + lisc[b1 * w + x] * f;
            if l >= 60.0 && l < 0.97 * carta {
                // nell'ombra il pixel si schiarisce fino alla carta; dove anche la media 5×5 schiarita è carta
                // (fondo, o i puntini del retino) diventa bianco; l'inchiostro resta nitido
                let i = y * w + x;
                g[i] = if m[i] as f32 * carta / l > 0.8 * carta { 255 } else { (g[i] as f32 * carta / l).min(255.0) as u8 };
            }
        }
    }
    true
}

pub fn piega(g: &[u8], w: usize, h: usize) -> Option<usize> {
    if w * 10 < h * 12 || w < 200 {
        return None;
    }
    let mut col = vec![0usize; w];
    for y in (0..h).step_by(2) {
        for (c, &p) in col.iter_mut().zip(&g[y * w..(y + 1) * w]) {
            *c += (p < 128) as usize;
        }
    }
    // inchiostro per colonna mediato su una finestra di w/100
    let k = w / 100;
    let mut acc = vec![0usize; w + 1];
    for x in 0..w {
        acc[x + 1] = acc[x] + col[x];
    }
    let sm = |x: usize| acc[(x + k + 1).min(w)] - acc[x.saturating_sub(k)];
    let mut lati: Vec<usize> = (w / 10..w * 35 / 100).chain(w * 65 / 100..w * 9 / 10).map(sm).collect();
    let lato = mediana(std::mem::take(&mut lati));
    let (lo, hi) = (w * 35 / 100, w * 65 / 100);
    let xm = (lo..hi).min_by_key(|&x| sm(x))?;
    // la striscia deve essere quasi vuota rispetto ai due lati scritti
    let soglia = lato / 50;
    if lato == 0 || sm(xm) > soglia {
        return None;
    }
    // il centro della striscia vuota che contiene il minimo
    let (mut a, mut b) = (xm, xm);
    while a > lo && sm(a - 1) <= soglia {
        a -= 1;
    }
    while b + 1 < hi && sm(b + 1) <= soglia {
        b += 1;
    }
    Some((a + b) / 2)
}

/// Pagina girata di `quarti` × 90° in senso orario (come /Rotate di un PDF), senza interpolazione.
pub fn gira(g: &[u8], w: usize, h: usize, quarti: u32) -> (Vec<u8>, usize, usize) {
    let mut o = vec![0u8; w * h];
    match quarti % 4 {
        1 => {
            for y in 0..h {
                for x in 0..w {
                    o[x * h + (h - 1 - y)] = g[y * w + x];
                }
            }
            (o, h, w)
        }
        2 => {
            for (i, &v) in g.iter().enumerate() {
                o[w * h - 1 - i] = v;
            }
            (o, w, h)
        }
        3 => {
            for y in 0..h {
                for x in 0..w {
                    o[(w - 1 - x) * h + y] = g[y * w + x];
                }
            }
            (o, h, w)
        }
        _ => (g.to_vec(), w, h),
    }
}

/// Pagina raddrizzata: la tela si allarga perché gli angoli non escano, il bordo nuovo è color carta.
pub struct Raddrizzata {
    pub g: Vec<u8>,
    pub w: usize,
    pub h: usize,
    gradi: f32,
    w0: usize,
    h0: usize,
    pub scala: f32,
}

impl Raddrizzata {
    /// Dal punto (x, y) della pagina raddrizzata al punto della pagina originale.
    pub fn indietro(&self, x: f32, y: f32) -> (f32, f32) {
        let (s, c) = self.gradi.to_radians().sin_cos();
        let (dx, dy) = ((x - self.w as f32 / 2.0) / self.scala, (y - self.h as f32 / 2.0) / self.scala);
        (self.w0 as f32 / 2.0 + dx * c - dy * s, self.h0 as f32 / 2.0 + dx * s + dy * c)
    }
}

/// Ruota la pagina perché le righe inclinate di `gradi` (vedi `inclinazione`) tornino orizzontali.
/// Le pagine piccole (scansioni a bassa risoluzione) si ruotano a misura doppia: l'interpolazione
/// sfoca meno le lettere alte pochi punti.
pub fn raddrizza(g: &[u8], w: usize, h: usize, gradi: f32) -> Raddrizzata {
    let (_, carta) = maschera(g);
    let scala = if w.max(h) < 1600 { 2.0 } else { 1.0 };
    let (s, c) = gradi.to_radians().sin_cos();
    let nw = ((w as f32 * c.abs() + h as f32 * s.abs()) * scala).ceil() as usize;
    let nh = ((h as f32 * c.abs() + w as f32 * s.abs()) * scala).ceil() as usize;
    let mut r = Raddrizzata { g: vec![carta; nw * nh], w: nw, h: nh, gradi, w0: w, h0: h, scala };
    for y in 0..nh {
        for x in 0..nw {
            let (sx, sy) = r.indietro(x as f32 + 0.5, y as f32 + 0.5);
            let (fx, fy) = (sx - 0.5, sy - 0.5);
            if fx < 0.0 || fy < 0.0 || fx > (w - 1) as f32 || fy > (h - 1) as f32 {
                continue;
            }
            // interpolazione bilineare
            let (x0, y0) = (fx as usize, fy as usize);
            let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
            let (ax, ay) = (fx - x0 as f32, fy - y0 as f32);
            let p = |xx: usize, yy: usize| g[yy * w + xx] as f32;
            let v = (p(x0, y0) * (1.0 - ax) + p(x1, y0) * ax) * (1.0 - ay) + (p(x0, y1) * (1.0 - ax) + p(x1, y1) * ax) * ay;
            r.g[y * nw + x] = v.round() as u8;
        }
    }
    r
}

pub fn righe(g: &[u8], w: usize, h: usize) -> Vec<Box> {
    if w < 4 || h < 4 {
        return vec![];
    }
    let (mut ink, _) = maschera(g);
    let comp = componenti(&ink, w, h);
    // altezza tipica delle lettere in due passi: la mediana pesata con l'inchiostro dice quali pezzi
    // sono troppo piccoli per essere lettere (puntini di una foto a retino, sporco della scansione);
    // poi la mediana semplice dei pezzi rimasti, così i titoli grossi in grassetto non la alzano
    let pesata = mediana_pesata(comp.iter().filter(|(b, n)| *n >= 4 && b.h() >= 3 && b.h() * 15 <= h).map(|(b, n)| (b.h(), *n)).collect());
    let mh = mediana(comp.iter().filter(|(b, n)| *n >= 4 && b.h() >= 3 && b.h() * 3 >= pesata).map(|(b, _)| b.h()).collect()).max(4);
    let mut verticali: Vec<Box> = Vec::new();
    let mut boxes: Vec<Box> = Vec::new();
    // un pezzo grande e rado è una tabella: tolte le sue linee, il testo che le toccava torna a essere testo
    let mut tabelle: Vec<Box> = Vec::new();
    let scegli = |b: Box, n: usize, tabelle: &mut Vec<Box>, verticali: &mut Vec<Box>, boxes: &mut Vec<Box>, in_tabella: bool| {
        let macchia = n < 3;
        // filetto: sottile, oppure più spesso ma pieno (riga di stampa larga 10-15 punti), oppure
        // verticale lunghissimo e sottile in media (filetto un po' storto)
        let pieno = n * 10 > b.w() * b.h() * 6;
        let verticale = (b.h() > 5 * mh && (b.w() * 3 < mh || (b.w() < mh && pieno)))
            || (b.h() > 15 * mh && n * 3 < b.h() * mh);
        let filetto = verticale || (b.w() > 5 * mh && (b.h() * 3 < mh || (b.h() < mh && pieno)));
        if verticale {
            verticali.push(b);
        }
        let figura = b.h() > 5 * mh && b.w() > 5 * mh;
        if figura && !in_tabella && n * 5 < b.w() * b.h() {
            tabelle.push(b);
        } else if !(macchia || filetto || figura) {
            boxes.push(b);
        }
    };
    for (b, n) in comp {
        scegli(b, n, &mut tabelle, &mut verticali, &mut boxes, false);
    }
    for t in tabelle.clone() {
        let vert = togli_filetti(&mut ink, w, (t.x0, t.y0, t.x1, t.y1), 12 * mh, 3 * mh);
        let (tw, th) = (t.w(), t.h());
        let sotto: Vec<bool> = (0..tw * th).map(|i| ink[(t.y0 + i / tw) * w + t.x0 + i % tw]).collect();
        let sposta = |b: Box| Box { x0: b.x0 + t.x0, y0: b.y0 + t.y0, x1: b.x1 + t.x0, y1: b.y1 + t.y0 };
        for (b, n) in componenti(&sotto, tw, th) {
            scegli(sposta(b), n, &mut Vec::new(), &mut verticali, &mut boxes, true);
        }
        // le linee verticali della tabella separano le sue colonne
        for (b, _) in componenti(&vert, tw, th) {
            if b.h() > 5 * mh {
                verticali.push(sposta(b));
            }
        }
    }
    // pezzi dello stesso filetto interrotto (scansione, carta piegata) diventano un filetto solo
    verticali.sort_by_key(|f| f.y0);
    let mut fil: Vec<Box> = Vec::new();
    for f in verticali {
        let c = (f.x0 + f.x1) / 2;
        match fil.iter_mut().find(|g| (g.x0 + g.x1) / 2 + mh >= c && c + mh >= (g.x0 + g.x1) / 2 && f.y0 <= g.y1 + 4 * mh) {
            Some(g) => *g = g.unisci(&f),
            None => fil.push(f),
        }
    }
    let mut out = Vec::new();
    taglia(boxes, &fil, &ink, w, mh, 0, &mut out);
    let hr = mediana(out.iter().map(|b| b.h()).collect()).max(1);
    out.retain(|b| b.h() >= 5 && b.h() <= 4 * hr.max(mh));
    out
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn due_colonne_tre_righe() {
        // due colonne di «parole» (rettangoli), tre righe ciascuna
        let (w, h) = (400, 200);
        let mut g = vec![255u8; w * h];
        let mut rett = |x0: usize, y0: usize, x1: usize, y1: usize| {
            for y in y0..y1 {
                for x in x0..x1 {
                    g[y * w + x] = 0;
                }
            }
        };
        for r in 0..3 {
            let y = 20 + r * 40;
            for k in 0..4 {
                rett(10 + k * 40, y, 40 + k * 40, y + 16);
                rett(230 + k * 40, y + 5, 260 + k * 40, y + 21);
            }
        }
        let r = righe(&g, w, h);
        assert_eq!(r.len(), 6, "{r:?}");
        assert!(r[0].x0 < 100 && r[2].x0 < 100 && r[3].x0 > 200, "ordine colonne: {r:?}");
        assert!(r[0].y0 < r[1].y0);
    }

    #[test]
    fn colonne_con_filetto_e_testata() {
        // testata larga, poi due colonne di 6 righe sfalsate, separate da un filetto con poco bianco
        // (meno di due altezze di lettera): ordine atteso testata, colonna sinistra, colonna destra
        let (w, h) = (900, 400);
        let mut g = vec![255u8; w * h];
        let mut rett = |x0: usize, y0: usize, x1: usize, y1: usize| {
            for y in y0..y1 {
                for x in x0..x1 {
                    g[y * w + x] = 0;
                }
            }
        };
        for k in 0..20 {
            rett(20 + k * 43, 10, 50 + k * 43, 26); // testata da un bordo all'altro
        }
        rett(448, 50, 452, 390); // filetto
        for r in 0..6 {
            let y = 60 + r * 50;
            for k in 0..10 {
                rett(20 + k * 42, y, 50 + k * 42, y + 16); // sinistra fino a 428
                rett(460 + k * 42, y + 9, 490 + k * 42, y + 25); // destra da 460: bianco 32 = 2 altezze
            }
        }
        let r = righe(&g, w, h);
        assert_eq!(r.len(), 13, "{r:?}");
        assert!(r[0].y0 < 30 && r[0].w() > 800, "testata prima: {r:?}");
        assert!(r[1..7].iter().all(|b| b.x1 < 450) && r[7..].iter().all(|b| b.x0 > 450), "colonne: {r:?}");
        assert!(r[1..7].windows(2).all(|p| p[0].y0 < p[1].y0), "ordine a sinistra: {r:?}");
    }

    /// Pagina di 18 righe di «parole» di larghezza varia, 1200 × 900.
    fn pagina_di_prova() -> (Vec<u8>, usize, usize) {
        let (w, h) = (1200, 900);
        let mut g = vec![235u8; w * h];
        let mut seme = 7u32;
        for r in 0..18 {
            let y = 60 + r * 44;
            let mut x = 80;
            while x < 1080 {
                seme = seme.wrapping_mul(1103515245).wrapping_add(12345);
                let lung = 20 + (seme >> 16) as usize % 70;
                for yy in y..y + 18 {
                    for xx in x..(x + lung).min(1120) {
                        g[yy * w + xx] = 30;
                    }
                }
                x += lung + 14;
            }
        }
        (g, w, h)
    }

    #[test]
    fn pagina_storta_si_raddrizza() {
        let (g, w, h) = pagina_di_prova();
        assert!(inclinazione(&g, w, h).abs() < 0.05);
        assert_eq!(righe(&g, w, h).len(), 18);
        for gradi in [1.0f32, -1.0, 3.0, -3.0, 5.0, -5.0] {
            // ruotare al contrario di `gradi` dà una pagina con le righe inclinate di `gradi`
            let s = raddrizza(&g, w, h, -gradi);
            let a = inclinazione(&s.g, s.w, s.h);
            assert!((a - gradi).abs() < 0.1, "storta di {gradi}°, misurati {a}°");
            if gradi.abs() >= 3.0 {
                assert!(righe(&s.g, s.w, s.h).len() < 18, "a {gradi}° senza raddrizzare le righe dovrebbero unirsi");
            }
            let d = raddrizza(&s.g, s.w, s.h, a);
            let r = righe(&d.g, d.w, d.h);
            assert_eq!(r.len(), 18, "dopo il raddrizzamento di {gradi}°: {r:?}");
            // il centro della prima riga torna nel punto giusto della pagina storta
            let (cx, cy) = d.indietro((r[0].x0 + r[0].x1) as f32 / 2.0, (r[0].y0 + r[0].y1) as f32 / 2.0);
            let (vx, vy) = s.indietro(cx, cy);
            assert!((vx - 595.0).abs() < 25.0 && (vy - 69.0).abs() < 6.0, "{gradi}°: centro ({vx}, {vy})");
        }
        // pagina bianca: niente angolo
        let bianca = vec![240u8; w * h];
        assert_eq!(inclinazione(&bianca, w, h), 0.0);
    }

    #[test]
    fn pagina_girata() {
        let (g, w, h) = pagina_di_prova();
        // in senso orario: l'angolo in alto a sinistra va in alto a destra
        let mut p = g.clone();
        p[0] = 1;
        let (q, wq, hq) = gira(&p, w, h, 1);
        assert_eq!((wq, hq, q[wq - 1]), (h, w, 1));
        // quattro quarti tornano alla pagina di partenza
        let mut r = (p.clone(), w, h);
        for _ in 0..4 {
            r = gira(&r.0, r.1, r.2, 1);
        }
        assert!(r.0 == p && r.1 == w);
        assert_eq!(gira(&gira(&p, w, h, 2).0, w, h, 2).0, p);
        // righe orizzontali: verso basso; girata di 90° o 270°: alto; capovolta: uguale alla diritta
        let (_, v0) = esame(&g, w, h);
        assert!(v0 < 0.5, "diritta: {v0}");
        for quarti in [1, 3] {
            let (q, wq, hq) = gira(&g, w, h, quarti);
            let (_, v) = esame(&q, wq, hq);
            assert!(v > 2.0, "girata di {quarti} quarti: {v}");
        }
        let (q, _, _) = gira(&g, w, h, 2);
        assert!(esame(&q, w, h).1 < 0.5);
    }

    #[test]
    fn righe_che_si_toccano() {
        // due righe di «lettere» unite da una discendente che tocca la riga sotto
        let (w, h) = (400, 100);
        let mut g = vec![255u8; w * h];
        let mut rett = |x0: usize, y0: usize, x1: usize, y1: usize| {
            for y in y0..y1 {
                for x in x0..x1 {
                    g[y * w + x] = 0;
                }
            }
        };
        for k in 0..12 {
            rett(10 + k * 30, 20, 30 + k * 30, 36);
            rett(10 + k * 30, 44, 30 + k * 30, 60);
        }
        rett(50, 30, 53, 50);
        let r = righe(&g, w, h);
        assert_eq!(r.len(), 2, "{r:?}");
        assert!(r[0].y0 < 25 && r[1].y1 > 55, "{r:?}");
    }
    /// Tela bianca w × h e un pennello che riempie rettangoli di nero.
    fn tela(w: usize, h: usize) -> Vec<u8> {
        vec![255u8; w * h]
    }
    fn rett(g: &mut [u8], w: usize, x0: usize, y0: usize, x1: usize, y1: usize) {
        for y in y0..y1 {
            for x in x0..x1 {
                g[y * w + x] = 0;
            }
        }
    }
    /// Una riga di «parole» alte `a` da x0 a x1.
    fn riga(g: &mut [u8], w: usize, x0: usize, x1: usize, y: usize, a: usize) {
        let mut x = x0;
        while x + a < x1 {
            rett(g, w, x, y, (x + 2 * a).min(x1), y + a);
            x += 2 * a + a / 2 + 1;
        }
    }

    #[test]
    fn piega_fra_due_pagine() {
        // due pagine affiancate, ognuna con 12 righe; in mezzo 60 punti di carta
        let (w, h) = (1300, 900);
        let mut g = tela(w, h);
        for r in 0..12 {
            riga(&mut g, w, 40, 610, 60 + r * 60, 18);
            riga(&mut g, w, 690, 1260, 70 + r * 60, 18);
        }
        let x = piega(&g, w, h).expect("piega non trovata");
        assert!((610..690).contains(&x), "{x}");
        // pagina singola larga, scritta da bordo a bordo: niente piega
        let mut s = tela(w, h);
        for r in 0..12 {
            riga(&mut s, w, 40, 1260, 60 + r * 60, 18);
        }
        assert_eq!(piega(&s, w, h), None);
        // pagina verticale a due colonne: non si divide (un titolo largo verrebbe tagliato)
        let (w2, h2) = (900, 1300);
        let mut c = tela(w2, h2);
        for r in 0..15 {
            riga(&mut c, w2, 40, 420, 60 + r * 60, 18);
            riga(&mut c, w2, 480, 860, 60 + r * 60, 18);
        }
        assert_eq!(piega(&c, w2, h2), None);
    }

    #[test]
    fn tabella_col_testo_che_tocca_le_linee() {
        // griglia 3 colonne × 4 righe; in ogni cella una riga di parole che tocca la linea di sinistra
        let (w, h) = (960, 420);
        let mut g = tela(w, h);
        for x in [10, 330, 650, 950] {
            rett(&mut g, w, x, 10, x + 3, 410);
        }
        for y in [10, 110, 210, 310, 407] {
            rett(&mut g, w, 10, y, 953, y + 3);
        }
        for r in 0..4 {
            for c in 0..3 {
                let x = 13 + c * 320;
                riga(&mut g, w, x, x + 300, 50 + r * 100, 16);
            }
        }
        let r = righe(&g, w, h);
        assert_eq!(r.len(), 12, "{r:?}");
        // la prima parola di ogni cella (attaccata alla linea) c'è
        assert!(r.iter().all(|q| [13, 333, 653].iter().any(|&x| q.x0 >= x && q.x0 <= x + 4)), "{r:?}");
    }

    #[test]
    fn linee_di_tabella_non_girano_la_pagina() {
        let (mut g, w, h) = pagina_di_prova();
        for x in (40..1160).step_by(80) {
            for y in 20..880 {
                for xx in x..x + 6 {
                    g[y * w + xx] = 0;
                }
            }
        }
        let (_, v) = esame(&g, w, h);
        assert!(v < 0.5, "pagina con linee verticali lunghe: {v}");
    }

    #[test]
    fn due_colonne_e_note_a_pie_di_pagina() {
        // due colonne di 12 righe (bianco fra le colonne 24 punti: meno di due altezze), sotto un filetto
        // corto e tre righe di note larghe come la pagina, più piccole
        let (w, h) = (900, 820);
        let mut g = tela(w, h);
        for r in 0..12 {
            riga(&mut g, w, 20, 428, 30 + r * 40, 16);
            riga(&mut g, w, 452, 880, 30 + r * 40, 16);
        }
        rett(&mut g, w, 20, 520, 200, 522);
        for r in 0..3 {
            riga(&mut g, w, 20, 880, 540 + r * 24, 11);
        }
        let r = righe(&g, w, h);
        assert_eq!(r.len(), 27, "{r:?}");
        assert!(r[..12].iter().all(|b| b.x1 < 440) && r[12..24].iter().all(|b| b.x0 > 440), "colonne: {r:?}");
        assert!(r[24..].iter().all(|b| b.y0 > 530 && b.w() > 700), "note in fondo: {r:?}");
    }

    #[test]
    fn foto_a_retino_sopra_il_testo() {
        // sopra, una foto stampata a retino (migliaia di puntini 3×3); sotto, 10 righe di testo:
        // i puntini non devono far crollare l'altezza delle lettere né spezzare le righe in parole
        let (w, h) = (900, 760);
        let mut g = tela(w, h);
        for y in (20..320).step_by(5) {
            for x in (20..880).step_by(5) {
                rett(&mut g, w, x, y, x + 3, y + 3);
            }
        }
        for r in 0..10 {
            riga(&mut g, w, 20, 880, 350 + r * 40, 16);
        }
        let r = righe(&g, w, h);
        let testo: Vec<&Box> = r.iter().filter(|b| b.y0 >= 340).collect();
        assert_eq!(testo.len(), 10, "{r:?}");
        assert!(testo.iter().all(|b| b.w() > 800), "righe intere: {testo:?}");
    }

    #[test]
    fn tre_colonne() {
        let (w, h) = (1000, 560);
        let mut g = tela(w, h);
        for r in 0..12 {
            for c in 0..3 {
                let x = 20 + c * 330;
                riga(&mut g, w, x, x + 306, 30 + r * 42, 16);
            }
        }
        let r = righe(&g, w, h);
        assert_eq!(r.len(), 36, "{r:?}");
        for c in 0..3 {
            let (a, b) = (20 + c * 330, 20 + c * 330 + 306);
            assert!(r[c * 12..(c + 1) * 12].iter().all(|q| q.x0 >= a && q.x1 <= b), "colonna {c}: {r:?}");
        }
    }

    #[test]
    fn ombra_della_rilegatura_tolta() {
        let (w, h) = (2000, 1300);
        // carta 240 con una fascia d'ombra 160 fra x=180 e x=220, e un tratto d'inchiostro 40 dentro l'ombra
        let mut g: Vec<u8> = (0..w * h).map(|i| if (940..1060).contains(&(i % w)) { 160 } else { 240 }).collect();
        for y in 140..160 {
            for x in 997..1004 {
                g[y * w + x] = 40;
            }
        }
        assert!(spiana_ombra(&mut g, w, h));
        assert!(g[50 * w + 1000] > 225, "ombra rimasta: {}", g[50 * w + 1000]);
        assert!(g[150 * w + 1000] < 100, "inchiostro schiarito troppo");
        let mut pulita = vec![240u8; w * h];
        assert!(!spiana_ombra(&mut pulita, w, h));
    }
}
