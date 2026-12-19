// SPDX-License-Identifier: MIT
//! Righe di addestramento sintetiche: testo (corpora liberi + stringhe inventate),
//! font OFL disegnati da ttf.rs, degrado (sfocatura, rumore, bassa risoluzione, soglia, linea che ondeggia,
//! inchiostro irregolare, tratti rotti, trasparenza dal retro, blocchi JPEG...).

use crate::caso::Caso;
use crate::immagine::{prepara_riga, ridimensiona, sfoca, ALTEZZA};
use crate::ttf::{appiattisci, rasterizza, Font};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

/// Caratteri del modulo «italiano + inglese». Vanno nel file del modello (decisione D-010).
pub const CARATTERI: &str = concat!(
    " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~",
    "àèéìíîòóùúÀÈÉÌÍÒÓÙÚâêôûäëïöüÄÖÜçÇñÑß",
    "«»‘’“”–—…€£°§•ªº",
    // 04/12/2026: spagnolo, francese, nomi stranieri, virgolette tedesche (sempre in fondo:
    // il modello già addestrato si allarga aggiungendo classi, vedi Rete::allarga)
    "áÁ¿¡œŒæÆÂÊÎÔÛËÏÿŸãõÃÕåÅøØ„‚‹›",
    // 06/12/2026: Europa centrale, macron e traslitterazione del sanscrito (Tilak)
    "šŠžŽčČćĆđĐřŘěĚůŮýÝňŇťŤďĎľĽĺĹŕŔőŐűŰłŁńŃśŚźŹżŻąĄęĘāĀēĒīĪōŌūŪṛṚṣṢṇṆṭṬḍḌḥḤṃṂ"
);

/// Varianti con segni delle lettere semplici: i corpora le hanno di rado, così la rete ne vede le forme.
const VARIANTI: &[(char, &str)] = &[
    ('s', "šśṣ"), ('S', "ŠŚṢ"), ('z', "žźż"), ('Z', "ŽŹŻ"), ('c', "čć"), ('C', "ČĆ"), ('d', "đďḍ"), ('D', "ĐĎḌ"),
    ('r', "řŕṛ"), ('R', "ŘŔṚ"), ('e', "ěēę"), ('E', "ĚĒĘ"), ('u', "ůűū"), ('U', "ŮŰŪ"), ('y', "ý"), ('Y', "Ý"),
    ('n', "ňńṇ"), ('N', "ŇŃṆ"), ('t', "ťṭ"), ('T', "ŤṬ"), ('l', "ľĺł"), ('L', "ĽĹŁ"), ('o', "őō"), ('O', "ŐŌ"),
    ('a', "āą"), ('A', "ĀĄ"), ('i', "ī"), ('I', "Ī"), ('h', "ḥ"), ('H', "Ḥ"), ('m', "ṃ"), ('M', "Ṃ"),
];

/// Sostituzioni prima di scartare una frase con caratteri sconosciuti.
fn normalizza_car(c: char) -> Option<char> {
    Some(match c {
        'ſ' => 's',
        '‐' | '‑' | '‒' | '−' => '-',
        '\u{a0}' | '\t' | '\u{2009}' | '\u{202f}' => ' ',
        '´' | '`' => '\'',
        'ﬁ' | 'ﬂ' => return None,
        _ => c,
    })
}

pub struct Corpus {
    pub percorso: PathBuf,
    pub dim: u64,
    pub peso: f32,
}

/// Tutti i *.txt della cartella; ogni lingua (prefisso del nome: «it-», «en-»…) ha la sua quota.
pub fn trova_corpora(dir: &std::path::Path) -> Vec<Corpus> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("txt") {
                continue;
            }
            let dim = e.metadata().map(|m| m.len()).unwrap_or(0);
            if dim < 10_000 {
                continue;
            }
            v.push(Corpus { percorso: p, dim, peso: 0.0 });
        }
    }
    // quota fissa per lingua (priorità dell'utente, 04/12/2026: italiano, poi inglese, poi le altre
    // a pari merito); dentro una lingua i file si dividono la quota in proporzione a √dimensione
    let lingua = |c: &Corpus| c.percorso.file_name().and_then(|x| x.to_str()).unwrap_or("").split('-').next().unwrap_or("").to_string();
    let quota = |l: &str| match l {
        "it" => 0.60,
        "en" => 0.25,
        _ => 0.05,
    };
    let mut somme: std::collections::HashMap<String, f32> = Default::default();
    for c in &v {
        *somme.entry(lingua(c)).or_default() += (c.dim as f32).sqrt();
    }
    for c in v.iter_mut() {
        let l = lingua(c);
        c.peso = quota(&l) / somme[&l];
    }
    v.sort_by(|a, b| a.percorso.cmp(&b.percorso));
    v
}

pub fn trova_font(dir_ofl: &std::path::Path, scelti: &[String]) -> Vec<PathBuf> {
    let mut v = Vec::new();
    for fam in scelti {
        if let Ok(rd) = std::fs::read_dir(dir_ofl.join(fam)) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("ttf")) == Some(true) {
                    v.push(p);
                }
            }
        }
    }
    v.sort();
    v
}

/// Quota dei campioni per categoria di font: i libri d'epoca sono quasi tutti con le grazie.
fn quota_categoria(c: &str) -> f32 {
    match c {
        "SERIF" => 0.55,
        "SANS_SERIF" => 0.27,
        "HANDWRITING" => 0.08,
        _ => 0.05, // MONOSPACE e altro
    }
}

/// Peso di ogni file: la quota della sua categoria divisa per i file di quella categoria.
/// `categoria` riceve il nome della famiglia (la cartella del file).
pub fn pesi_font(font: &[PathBuf], categoria: &dyn Fn(&str) -> String) -> Vec<f32> {
    let cat: Vec<String> = font.iter().map(|p| categoria(p.parent().and_then(|d| d.file_name()).and_then(|x| x.to_str()).unwrap_or(""))).collect();
    let mut quanti: HashMap<&str, usize> = HashMap::new();
    for c in &cat {
        *quanti.entry(c.as_str()).or_default() += 1;
    }
    cat.iter().map(|c| quota_categoria(c) / quanti[c.as_str()] as f32).collect()
}

pub struct Generatore {
    pub caso: Caso,
    pub font: Vec<PathBuf>,
    cache: Vec<(usize, Font)>,
    scartati: std::collections::HashSet<usize>,
    cumulati: Vec<f32>,
    pub indice: HashMap<char, usize>,
    car: Vec<char>,
}

const PROVA_FONT: &str = "aAbBgGzZ09èéàòùìÈ.,;:!?()'";

impl Generatore {
    pub fn nuovo(seme: u64, font: Vec<PathBuf>) -> Generatore {
        let car: Vec<char> = CARATTERI.chars().collect();
        let indice = car.iter().enumerate().map(|(i, &c)| (c, i + 1)).collect();
        Generatore { caso: Caso::new(seme), font, cache: Vec::new(), scartati: Default::default(), cumulati: Vec::new(), indice, car }
    }

    /// Pesi per file (vedi `pesi_font`): senza pesi ogni file vale uguale.
    pub fn con_pesi(mut self, pesi: &[f32]) -> Generatore {
        assert_eq!(pesi.len(), self.font.len());
        let mut s = 0.0;
        self.cumulati = pesi.iter().map(|p| {
            s += p.max(0.0);
            s
        }).collect();
        self
    }

    fn indice_font(&mut self) -> usize {
        match self.cumulati.last() {
            Some(&tot) if tot > 0.0 => {
                let u = self.caso.f() * tot;
                self.cumulati.partition_point(|&c| c <= u).min(self.font.len() - 1)
            }
            _ => self.caso.n(self.font.len()),
        }
    }

    fn font_a_caso(&mut self) -> Option<usize> {
        // di solito un font già letto; una volta su 10 uno nuovo, che a cache piena ne sostituisce uno
        // (prima, a cache piena, non entrava più nessun font nuovo: 24 font per filo in tutto)
        if !self.cache.is_empty() && self.caso.prob(0.9) {
            return Some(self.caso.n(self.cache.len()));
        }
        for _ in 0..20 {
            let i = self.indice_font();
            if self.scartati.contains(&i) {
                continue;
            }
            let ok = std::fs::read(&self.font[i]).ok().and_then(|d| Font::carica(d).ok()).filter(|f| PROVA_FONT.chars().all(|c| f.glifo(c).is_some()));
            match ok {
                Some(f) => {
                    if self.cache.len() >= 24 {
                        let j = self.caso.n(self.cache.len());
                        self.cache.swap_remove(j);
                    }
                    self.cache.push((i, f));
                    return Some(self.cache.len() - 1);
                }
                None => {
                    self.scartati.insert(i);
                }
            }
        }
        if self.cache.is_empty() {
            None
        } else {
            Some(0)
        }
    }

    fn riga_corpus(&mut self, corpora: &[Corpus]) -> Option<String> {
        let tot: f32 = corpora.iter().map(|c| c.peso * (c.dim as f32).sqrt()).sum();
        let mut r = self.caso.f() * tot;
        let mut scelto = &corpora[0];
        for c in corpora {
            r -= c.peso * (c.dim as f32).sqrt();
            if r <= 0.0 {
                scelto = c;
                break;
            }
        }
        let mut f = std::fs::File::open(&scelto.percorso).ok()?;
        let off = (self.caso.u64() % scelto.dim.saturating_sub(4096).max(1)) as u64;
        f.seek(SeekFrom::Start(off)).ok()?;
        let mut buf = vec![0u8; 4096];
        let n = f.read(&mut buf).ok()?;
        let s = String::from_utf8_lossy(&buf[..n]);
        let mut it = s.split('\n');
        it.next();
        it.find(|l| l.chars().count() > 10).map(|l| l.trim().to_string())
    }

    fn numero(&mut self, cifre: usize) -> String {
        (0..cifre).map(|_| char::from(b'0' + self.caso.n(10) as u8)).collect()
    }

    /// Stringhe che i libri dell'Ottocento non hanno: importi, date, codici, indirizzi.
    fn inventata(&mut self) -> String {
        let mesi = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
        let parole = ["Totale", "Importo", "IVA", "Fattura n.", "Data", "Scadenza", "Codice cliente", "Tel.", "Via", "Piazza", "Euro", "Saldo", "Rata", "Pagina", "Art.", "Prot.", "CAP", "Rif.", "Ordine", "Quantità"];
        let k = self.caso.n(10);
        let p = parole[self.caso.n(parole.len())];
        match k {
            0 => format!("{} € {}.{},{}", p, 1 + self.caso.n(999), self.numero(3), self.numero(2)),
            1 => format!("{}/{}/{}", 1 + self.caso.n(28), 1 + self.caso.n(12), 1950 + self.caso.n(80)),
            2 => format!("{} {} {}", 1 + self.caso.n(28), mesi[self.caso.n(12)], 1900 + self.caso.n(130)),
            3 => {
                let mut s = format!("IT{}X{}", self.numero(2), self.numero(10));
                s.push_str(&self.numero(12));
                if self.caso.prob(0.5) {
                    s = s.as_bytes().chunks(4).map(|x| String::from_utf8_lossy(x).into_owned()).collect::<Vec<_>>().join(" ");
                }
                s
            }
            4 => {
                let l: String = (0..6).map(|_| char::from(b'A' + self.caso.n(26) as u8)).collect();
                format!("{}{}{}{}{}", l, self.numero(2), char::from(b'A' + self.caso.n(26) as u8), self.numero(2), char::from(b'A' + self.caso.n(26) as u8)) + &self.numero(3) + &char::from(b'A' + self.caso.n(26) as u8).to_string()
            }
            5 => format!("{}: {},{} %", p, self.caso.n(100), self.numero(2)),
            6 => format!("{}{}@{}.{}", ["mario.rossi", "info", "ufficio", "a.bianchi", "segreteria"][self.caso.n(5)], self.caso.n(99), ["esempio", "posta", "studio-legale", "comune"][self.caso.n(4)], ["it", "com", "eu", "org"][self.caso.n(4)]),
            7 => format!("https://www.{}.{}/{}", ["esempio", "comune", "ministero"][self.caso.n(3)], ["it", "eu"][self.caso.n(2)], ["pagina", "servizi/elenco", "doc?id=12"][self.caso.n(3)]),
            8 => {
                let n = 1 + self.caso.n(8);
                format!("{} {} {}", p, self.numero(n), parole[self.caso.n(parole.len())])
            }
            _ => format!("+39 {} {}", self.numero(3), self.numero(7)),
        }
    }

    fn casuale(&mut self) -> String {
        let n = 3 + self.caso.n(25);
        let mut s = String::new();
        for i in 0..n {
            if i > 0 && self.caso.prob(0.2) {
                s.push(' ');
            }
            s.push(self.car[1 + self.caso.n(self.car.len() - 1)]);
        }
        s
    }

    /// Una frase già normalizzata sui CARATTERI, lunga 1..=max caratteri.
    pub fn frase(&mut self, corpora: &[Corpus], max: usize) -> String {
        for _ in 0..20 {
            let r = self.caso.f();
            let grezza = if r < 0.72 && !corpora.is_empty() {
                match self.riga_corpus(corpora) {
                    Some(s) => s,
                    None => continue,
                }
            } else if r < 0.88 {
                self.inventata()
            } else if r < 0.93 && !corpora.is_empty() {
                match self.riga_corpus(corpora) {
                    Some(s) => s.to_uppercase(),
                    None => continue,
                }
            } else {
                self.casuale()
            };
            let mut s = String::new();
            let mut ok = true;
            for c in grezza.chars() {
                match normalizza_car(c) {
                    Some(c) if self.indice.contains_key(&c) => {
                        if !(c == ' ' && s.ends_with(' ')) {
                            s.push(c);
                        }
                    }
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                continue;
            }
            // una frase su 12: alcune lettere con segni (š, ā, ṛ…), una su 6 in media
            if self.caso.prob(0.08) {
                s = s.chars().map(|c| match VARIANTI.iter().find(|v| v.0 == c) {
                    Some((_, alt)) if self.caso.prob(0.17) => {
                        let a: Vec<char> = alt.chars().collect();
                        a[self.caso.n(a.len())]
                    }
                    _ => c,
                }).collect();
            }
            // apostrofi e virgolette tipografiche: metà delle volte
            if self.caso.prob(0.4) {
                s = s.replace('\'', "’");
            }
            let parole: Vec<&str> = s.split(' ').filter(|x| !x.is_empty()).collect();
            if parole.is_empty() {
                continue;
            }
            // finestra di parole lunga al massimo `lung`
            let lung = (2 + self.caso.n(max.saturating_sub(1))).min(max);
            let i0 = self.caso.n(parole.len());
            let mut out = String::new();
            for p in &parole[i0..] {
                if !out.is_empty() && out.chars().count() + 1 + p.chars().count() > lung {
                    break;
                }
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(p);
            }
            let out: String = out.chars().take(max).collect();
            if !out.trim().is_empty() {
                return out.trim().to_string();
            }
        }
        "read this if you can".to_string()
    }

    /// Copertura della riga disegnata (w, h) o None se il font non ha un carattere.
    fn disegna(&self, f: &Font, testo: &str, px_em: f32, ang: f32, spaz: f32) -> Option<(Vec<f32>, usize, usize)> {
        let sc = px_em / f.upem;
        let mut segs: Vec<[f32; 4]> = Vec::new();
        let mut contorni = Vec::new();
        let mut x = 0.0f32;
        let spazio = f.glifo(' ').map(|g| f.avanzamento(g)).unwrap_or(f.upem * 0.28);
        for c in testo.chars() {
            if c == ' ' {
                x += spazio * sc + spaz * px_em;
                continue;
            }
            let g = f.glifo(c)?;
            contorni.clear();
            f.contorni(g, &mut contorni);
            for ct in &contorni {
                let pts: Vec<_> = ct.iter().map(|&(px, py, on)| (x + px * sc, -py * sc, on)).collect();
                appiattisci(&pts, &mut segs);
            }
            x += f.avanzamento(g) * sc + spaz * px_em;
        }
        if segs.is_empty() {
            return None;
        }
        // rotazione intorno all'origine, poi tutto dentro la tela con un margine
        let (sa, ca) = ang.sin_cos();
        let asc = f.ascent * sc;
        let desc = -f.descent * sc;
        let rot = |x: f32, y: f32| (x * ca - y * sa, x * sa + y * ca);
        let ang_tela = [(0.0, -asc), (x, -asc), (0.0, desc), (x, desc)].map(|(a, b)| rot(a, b));
        let (mut mx, mut my, mut nx, mut ny) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (a, b) in ang_tela {
            mx = mx.min(a);
            my = my.min(b);
            nx = nx.max(a);
            ny = ny.max(b);
        }
        let marg = px_em * 0.6;
        let w = (nx - mx + 2.0 * marg).ceil() as usize;
        let h = (ny - my + 2.0 * marg).ceil() as usize;
        if w > 6000 || h > 600 {
            return None;
        }
        for s in segs.iter_mut() {
            let (a, b) = rot(s[0], s[1]);
            let (c, d) = rot(s[2], s[3]);
            *s = [a - mx + marg, b - my + marg, c - mx + marg, d - my + marg];
        }
        let mut cov = vec![0f32; w * h];
        rasterizza(&segs, w, h, &mut cov);
        Some((cov, w, h))
    }

    /// Un esempio: (ingresso della rete alto ALTEZZA, larghezza, etichette, testo).
    pub fn campione(&mut self, corpora: &[Corpus]) -> Option<(Vec<f32>, usize, Vec<usize>, String)> {
        let fi = self.font_a_caso()?;
        for _ in 0..6 {
            let testo = self.frase(corpora, 48);
            let px_em = self.caso.tra(16.0, 60.0);
            let ang = if self.caso.prob(0.3) { self.caso.tra(-0.025, 0.025) } else { 0.0 };
            let spaz = if self.caso.prob(0.2) { self.caso.tra(-0.03, 0.12) } else { 0.0 };
            let Some((cov, w, h)) = self.disegna(&self.cache[fi].1, &testo, px_em, ang, spaz) else { continue };
            let et: Vec<usize> = testo.chars().map(|c| self.indice[&c]).collect();
            // spesso sulla pagina vera le code delle righe sopra e sotto entrano nel ritaglio
            let mut tutto = cov.clone();
            for sopra in [true, false] {
                if !self.caso.prob(0.4) {
                    continue;
                }
                let interl = (self.caso.tra(1.05, 1.6) * px_em) as isize;
                let altra = self.frase(corpora, 48);
                let Some((cv, vw, vh)) = self.disegna(&self.cache[fi].1, &altra, px_em, ang, spaz) else { continue };
                let dx = self.caso.n(vw.max(1)) as isize - (vw / 2) as isize;
                accosta(&mut tutto, w, h, &cv, vw, vh, if sopra { interl } else { -interl }, dx);
            }
            let img = self.degrada(&tutto, w, h, px_em);
            // ritaglio sull'inchiostro con margine casuale (come farà pagina.rs con le righe vere)
            let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
            for y in 0..h {
                for x in 0..w {
                    if cov[y * w + x] > 0.3 {
                        x0 = x0.min(x);
                        x1 = x1.max(x + 1);
                        y0 = y0.min(y);
                        y1 = y1.max(y + 1);
                    }
                }
            }
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let ih = (y1 - y0) as f32;
            let c = &mut self.caso;
            let (pt, pb) = ((c.tra(0.0, 0.2) * ih) as usize, (c.tra(0.0, 0.2) * ih) as usize);
            let (pl, pr) = ((c.tra(0.0, 0.6) * ih) as usize, (c.tra(0.0, 0.6) * ih) as usize);
            let (x0, y0) = (x0.saturating_sub(pl), y0.saturating_sub(pt));
            let (x1, y1) = ((x1 + pr).min(w), (y1 + pb).min(h));
            let (cw, ch) = (x1 - x0, y1 - y0);
            let mut crop = vec![0f32; cw * ch];
            for y in 0..ch {
                crop[y * cw..(y + 1) * cw].copy_from_slice(&img[(y0 + y) * w + x0..(y0 + y) * w + x1]);
            }
            let (inp, nw) = prepara_riga(&crop, cw, ch);
            return Some((inp, nw, et, testo));
        }
        None
    }

    fn degrada(&mut self, cov: &[f32], w: usize, h: usize, px_em: f32) -> Vec<f32> {
        let c = &mut self.caso;
        let scuro = c.prob(0.12);
        let (carta, inch) = if scuro { (c.tra(0.0, 0.3), c.tra(0.65, 1.0)) } else { (c.tra(0.6, 1.0), c.tra(0.0, 0.4)) };
        let mut cov = cov.to_vec();
        // inchiostro più grasso o più magro
        if c.prob(0.15) {
            let g = c.tra(0.6, 1.6);
            cov.iter_mut().for_each(|v| *v = v.powf(g));
        }
        // tratti più grossi o più sottili davvero (minimo o massimo sui vicini), mescolati in parte;
        // il raggio dipende dalla grandezza: a caratteri piccoli niente, per non cancellare i filetti
        if c.prob(0.25) {
            let r = (px_em * c.tra(0.01, 0.035)) as usize;
            if r > 0 {
                let (dilata, a) = (c.prob(0.5), c.tra(0.4, 1.0));
                let m = morfologia(&cov, w, h, r, dilata);
                cov.iter_mut().zip(&m).for_each(|(v, m)| *v += (m - *v) * a);
            }
        }
        // lettere deformate un po', in modo diverso in ogni punto (caratteri consumati, carta piegata):
        // nello studio di Liebl e Burghardt (2020) è l'aggiunta che fa scendere di più l'errore
        if c.prob(0.4) {
            let cella = (px_em * c.tra(0.3, 0.8)).max(3.0);
            let amp = px_em * c.tra(0.015, 0.05);
            cov = deforma(&cov, w, h, cella, amp, c);
        }
        // linea di base che ondeggia (carta non piana, rullo storto): ogni colonna sale o scende un po'
        if c.prob(0.2) {
            let amp = c.tra(0.01, 0.05) * px_em;
            let (per, fase) = (c.tra(3.0, 12.0) * px_em, c.tra(0.0, 6.28));
            let orig = cov.clone();
            for x in 0..w {
                let d = amp * (fase + x as f32 / per * 6.28).sin();
                for y in 0..h {
                    let sy = y as f32 - d;
                    let y0 = sy.floor();
                    let t = sy - y0;
                    let at = |yy: f32| if yy < 0.0 || yy >= h as f32 { 0.0 } else { orig[yy as usize * w + x] };
                    cov[y * w + x] = at(y0) * (1.0 - t) + at(y0 + 1.0) * t;
                }
            }
        }
        // inchiostro irregolare lungo la riga (pressione del torchio, inchiostrazione scarsa)
        if c.prob(0.3) {
            let a = c.tra(0.15, 0.45);
            let (per, fase) = (c.tra(4.0, 20.0) * px_em, c.tra(0.0, 6.28));
            for x in 0..w {
                let f = 1.0 - a * (0.5 + 0.5 * (fase + x as f32 / per * 6.28).sin());
                for y in 0..h {
                    cov[y * w + x] *= f;
                }
            }
        }
        // tratti rotti o consumati: una maschera a chiazze toglie inchiostro qua e là
        if c.prob(0.25) {
            let cella = (px_em * c.tra(0.08, 0.25)).max(2.0);
            let (gw, gh) = ((w as f32 / cella) as usize + 2, (h as f32 / cella) as usize + 2);
            let soglia = c.tra(0.1, 0.3);
            let griglia: Vec<f32> = (0..gw * gh).map(|_| c.f()).collect();
            for y in 0..h {
                for x in 0..w {
                    let (fx, fy) = (x as f32 / cella, y as f32 / cella);
                    let (ix, iy) = (fx as usize, fy as usize);
                    let (tx, ty) = (fx - ix as f32, fy - iy as f32);
                    let g = |a: usize, b: usize| griglia[b * gw + a];
                    let m = (g(ix, iy) * (1.0 - tx) + g(ix + 1, iy) * tx) * (1.0 - ty) + (g(ix, iy + 1) * (1.0 - tx) + g(ix + 1, iy + 1) * tx) * ty;
                    if m < soglia {
                        cov[y * w + x] *= m / soglia;
                    }
                }
            }
        }
        let mut img: Vec<f32> = cov.iter().map(|&v| carta + (inch - carta) * v).collect();
        // trasparenza dal retro: il testo dell'altra facciata, specchiato e sbiadito
        if c.prob(0.15) {
            let forza = c.tra(0.06, 0.22);
            let dy = (c.tra(-0.5, 0.5) * h as f32) as isize;
            let dx = c.n(w.max(1)) as isize;
            for y in 0..h {
                let sy = y as isize + dy;
                if sy < 0 || sy >= h as isize {
                    continue;
                }
                for x in 0..w {
                    let sx = ((w - 1 - x) as isize + dx).rem_euclid(w as isize) as usize;
                    img[y * w + x] += (inch - carta) * forza * cov[sy as usize * w + sx];
                }
            }
        }
        if c.prob(0.3) {
            let (a, b) = (c.tra(-0.15, 0.15), c.tra(-0.15, 0.15));
            for y in 0..h {
                for x in 0..w {
                    img[y * w + x] += a * x as f32 / w as f32 + b * y as f32 / h as f32;
                }
            }
        }
        if c.prob(0.5) {
            let s = c.tra(0.2, 1.0) * px_em / 24.0;
            sfoca(&mut img, w, h, s);
        }
        if c.prob(0.35) {
            // bassa risoluzione: la riga scende a 7..16 punti di altezza e poi risale
            let alt_bassa = c.tra(7.0, 16.0) * h as f32 / px_em.max(1.0);
            let f = (h as f32 / alt_bassa.max(4.0)).max(1.0);
            let (sw, sh) = (((w as f32 / f) as usize).max(4), ((h as f32 / f) as usize).max(4));
            let piccola = ridimensiona(&img, w, h, sw, sh);
            img = ridimensiona(&piccola, sw, sh, w, h);
        }
        let c = &mut self.caso;
        if c.prob(0.5) {
            let s = c.tra(0.005, 0.08);
            img.iter_mut().for_each(|v| *v += c.gauss() * s);
        }
        // bianco e nero puro (scansioni a 1 bit, frequenti nelle biblioteche digitali)
        if c.prob(0.3) {
            let t = (carta + inch) * 0.5 + c.tra(-0.1, 0.1);
            let (a, b) = if carta > inch { (carta, inch) } else { (inch, carta) };
            img.iter_mut().for_each(|v| *v = if *v > t { a } else { b });
        }
        if c.prob(0.08) {
            for _ in 0..(w * h / 400) {
                let i = c.n(w * h);
                img[i] = if c.prob(0.5) { inch } else { carta };
            }
        }
        // compressione a blocchi 8×8 (scansioni salvate in JPEG): ogni punto va un po' verso la media del blocco
        if c.prob(0.1) {
            let q = c.tra(0.15, 0.5);
            for by in (0..h).step_by(8) {
                for bx in (0..w).step_by(8) {
                    let (ey, ex) = ((by + 8).min(h), (bx + 8).min(w));
                    let n = ((ey - by) * (ex - bx)) as f32;
                    let media = (by..ey).flat_map(|y| (bx..ex).map(move |x| (y, x))).map(|(y, x)| img[y * w + x]).sum::<f32>() / n;
                    for y in by..ey {
                        for x in bx..ex {
                            let v = &mut img[y * w + x];
                            *v += (media - *v) * q;
                        }
                    }
                }
            }
        }
        img.iter_mut().for_each(|v| *v = v.clamp(0.0, 1.0));
        img
    }
}

/// Aggiunge (col massimo) l'inchiostro di un'altra riga spostata di `dy` righe in su (negativo: in giù)
/// e `dx` colonne; le due tele hanno lo stesso margine, quindi le linee di base distano `dy`.
/// Deformazione a griglia: ogni nodo (uno ogni `cella` pixel) si sposta a caso di circa `amp` pixel in x e y;
/// fra i nodi lo spostamento si interpola, e ogni pixel prende il valore del punto spostato.
fn deforma(cov: &[f32], w: usize, h: usize, cella: f32, amp: f32, c: &mut Caso) -> Vec<f32> {
    let (gw, gh) = ((w as f32 / cella) as usize + 2, (h as f32 / cella) as usize + 2);
    let sp: Vec<(f32, f32)> = (0..gw * gh).map(|_| ((c.gauss() * amp).clamp(-2.0 * amp, 2.0 * amp), (c.gauss() * amp).clamp(-2.0 * amp, 2.0 * amp))).collect();
    let at = |x: isize, y: isize| if x < 0 || y < 0 || x >= w as isize || y >= h as isize { 0.0 } else { cov[y as usize * w + x as usize] };
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / cella, y as f32 / cella);
            let (ix, iy) = (fx as usize, fy as usize);
            let (tx, ty) = (fx - ix as f32, fy - iy as f32);
            let g = |a: usize, b: usize| sp[b * gw + a];
            let mix = |p: (f32, f32), q: (f32, f32), t: f32| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
            let (dx, dy) = mix(mix(g(ix, iy), g(ix + 1, iy), tx), mix(g(ix, iy + 1), g(ix + 1, iy + 1), tx), ty);
            let (sx, sy) = (x as f32 + dx, y as f32 + dy);
            let (x0, y0) = (sx.floor(), sy.floor());
            let (ax, ay) = (sx - x0, sy - y0);
            let (x0, y0) = (x0 as isize, y0 as isize);
            out[y * w + x] = (at(x0, y0) * (1.0 - ax) + at(x0 + 1, y0) * ax) * (1.0 - ay) + (at(x0, y0 + 1) * (1.0 - ax) + at(x0 + 1, y0 + 1) * ax) * ay;
        }
    }
    out
}

fn accosta(cov: &mut [f32], w: usize, h: usize, altra: &[f32], aw: usize, ah: usize, dy: isize, dx: isize) {
    for y in 0..h {
        let sy = y as isize + dy;
        if sy < 0 || sy >= ah as isize {
            continue;
        }
        for x in 0..w {
            let sx = x as isize + dx;
            if sx < 0 || sx >= aw as isize {
                continue;
            }
            let v = &mut cov[y * w + x];
            *v = v.max(altra[sy as usize * aw + sx as usize]);
        }
    }
}

/// Massimo (dilata) o minimo (erode) su un quadrato di lato 2r+1, in due passate.
fn morfologia(cov: &[f32], w: usize, h: usize, r: usize, dilata: bool) -> Vec<f32> {
    let scegli = |a: f32, b: f32| if dilata { a.max(b) } else { a.min(b) };
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let (a, b) = (x.saturating_sub(r), (x + r).min(w - 1));
            tmp[y * w + x] = (a..=b).map(|i| cov[y * w + i]).reduce(scegli).unwrap();
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let (a, b) = (y.saturating_sub(r), (y + r).min(h - 1));
        for x in 0..w {
            out[y * w + x] = (a..=b).map(|i| tmp[i * w + x]).reduce(scegli).unwrap();
        }
    }
    out
}

pub fn altezza() -> usize {
    ALTEZZA
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn varianti_dentro_i_caratteri() {
        let car: Vec<char> = CARATTERI.chars().collect();
        let mut u = car.clone();
        u.sort();
        u.dedup();
        assert_eq!(u.len(), car.len(), "caratteri doppi");
        assert!(VARIANTI.iter().all(|(c, a)| car.contains(c) && a.chars().all(|x| car.contains(&x))));
    }

    #[test]
    fn quote_delle_lingue() {
        let dir = std::env::temp_dir().join(format!("rtiyc-quote-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (n, kb) in [("it-a.txt", 400), ("it-b.txt", 100), ("en-c.txt", 50), ("de-d.txt", 900), ("fr-e.txt", 20)] {
            std::fs::write(dir.join(n), vec![b'x'; kb * 1024]).unwrap();
        }
        let v = trova_corpora(&dir);
        let quota = |pre: &str| v.iter().filter(|c| c.percorso.file_name().unwrap().to_str().unwrap().starts_with(pre)).map(|c| c.peso * (c.dim as f32).sqrt()).sum::<f32>();
        // il tedesco è il file più grande ma resta alla sua quota; l'inglese piccolo tiene la sua
        assert!((quota("it-") - 0.60).abs() < 1e-4 && (quota("en-") - 0.25).abs() < 1e-4);
        assert!((quota("de-") - 0.05).abs() < 1e-4 && (quota("fr-") - 0.05).abs() < 1e-4);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn i_font_cambiano_nel_tempo() {
        // 30 copie di un font di sistema con nomi diversi: contano come 30 font
        let Some(ttf) = std::fs::read_dir("/System/Library/Fonts/Supplemental").ok().and_then(|rd| {
            rd.flatten().map(|e| e.path()).find(|p| p.extension().and_then(|x| x.to_str()) == Some("ttf") && std::fs::read(p).ok().and_then(|d| Font::carica(d).ok()).is_some_and(|f| PROVA_FONT.chars().all(|c| f.glifo(c).is_some())))
        }) else {
            eprintln!("nessun font di sistema: prova saltata");
            return;
        };
        let dir = std::env::temp_dir().join(format!("rtiyc-font-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let font: Vec<PathBuf> = (0..30).map(|i| dir.join(format!("f{i}.ttf"))).collect();
        font.iter().for_each(|p| {
            std::fs::copy(&ttf, p).unwrap();
        });
        let mut g = Generatore::nuovo(1, font);
        let mut visti = std::collections::HashSet::new();
        for _ in 0..3000 {
            let i = g.font_a_caso().unwrap();
            visti.insert(g.cache[i].0);
            assert!(g.cache.len() <= 24);
        }
        assert!(visti.len() > 24, "solo {} font usati", visti.len());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn pesi_per_categoria() {
        let f: Vec<PathBuf> = ["s/a.ttf", "s/b.ttf", "s/c.ttf", "n/d.ttf"].iter().map(PathBuf::from).collect();
        let p = pesi_font(&f, &|fam| if fam == "s" { "SERIF".into() } else { "SANS_SERIF".into() });
        assert!((p[0] * 3.0 - 0.55).abs() < 1e-6 && (p[3] - 0.27).abs() < 1e-6);
        let mut g = Generatore::nuovo(3, f).con_pesi(&[0.0, 0.0, 1.0, 0.0]);
        assert!((0..50).all(|_| g.indice_font() == 2));
    }

    #[test]
    fn deformazione_a_griglia() {
        let (w, h) = (60, 30);
        let cov: Vec<f32> = (0..w * h).map(|i| if (i % w) / 6 % 2 == 0 && (i / w) > 5 && (i / w) < 25 { 1.0 } else { 0.0 }).collect();
        let mut c = Caso::new(3);
        // spostamento nullo: immagine uguale
        assert_eq!(deforma(&cov, w, h, 10.0, 0.0, &mut c), cov);
        // spostamento piccolo: cambia, ma l'inchiostro resta quasi lo stesso
        let d = deforma(&cov, w, h, 10.0, 1.0, &mut c);
        assert!(d != cov);
        let (a, b): (f32, f32) = (cov.iter().sum(), d.iter().sum());
        assert!((a - b).abs() / a < 0.15, "inchiostro da {a} a {b}");
    }

    #[test]
    fn tratti_e_righe_vicine() {
        // un punto solo: la dilatazione lo allarga a 3×3, l'erosione lo toglie
        let mut c = vec![0f32; 25];
        c[12] = 1.0;
        assert_eq!(morfologia(&c, 5, 5, 1, true).iter().filter(|&&v| v == 1.0).count(), 9);
        assert!(morfologia(&c, 5, 5, 1, false).iter().all(|&v| v == 0.0));
        // la riga sopra (spostata di 3 in su) mette il suo punto 3 righe più in alto
        let mut t = vec![0f32; 25];
        let mut a = vec![0f32; 25];
        a[4 * 5 + 2] = 1.0;
        accosta(&mut t, 5, 5, &a, 5, 5, 3, 0);
        assert_eq!(t[5 + 2], 1.0);
        assert_eq!(t.iter().sum::<f32>(), 1.0);
    }
}
