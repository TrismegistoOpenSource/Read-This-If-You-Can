// SPDX-License-Identifier: MIT
//! `/think` versione 1: correzione delle parole con un grande lessico (parole, nomi, luoghi;
//! italiano, inglese, tedesco e altre lingue dei corpora liberi) e con la rete stessa.
//!
//! Il lessico tiene i conteggi separati per lingua. Per ogni pagina si stabilisce prima la lingua
//! prevalente; una parola vera di un'altra lingua (ben attestata là) resta com'è.
//! Per ogni parola letta che il lessico non conosce si cercano parole vicine (una modifica,
//! oppure una confusione tipica dell'OCR come rn→m, più una modifica). Ogni candidata riceve:
//!   punteggio = log P(candidata | frame della parola, CTC)       ← quanto «somiglia» a ciò che la rete ha visto
//!             + λ · log frequenza
//!             + μ · quanto le 8 parole prima la rendono più probabile (contesto.rs)  ← contesto
//!             + β · quanto rende più probabile la parola dopo (con un tetto: non decide da sola)
//!             (il contesto dà solo punti quando conferma; una lettura fuori dal lessico parte con −IGNOTA)
//! e sostituisce la lettura solo se vince con margine. Senza contesto.bin si usa il bigramma con
//! la parola prima, come nella prima versione. Le stringhe con cifre, simboli o maiuscole
//! strane (IBAN, codici fiscali, importi, e-mail, indirizzi web, sigle) NON si toccano mai:
//! lì si scrive solo quello che si vede.

use crate::contesto::{self, Contesto};
use crate::ctc;
use std::collections::HashMap;

/// Lingue nel lessico, compresa la colonna «nomi» (luoghi e nomi propri, valida per tutte).
pub const MAX_LINGUE: usize = 8;

pub struct Lessico {
    id: HashMap<String, u32>,
    lingue: Vec<String>,
    nomi: Option<usize>,
    /// conteggi[parola * nl + lingua]
    conteggi: Vec<u32>,
    totali_log: Vec<f32>,
    bigrammi: HashMap<(u32, u32), u32>,
    /// sequenze fino a 8 parole prima (contesto.bin accanto al lessico), se c'è
    contesto: Option<Contesto>,
}

const LAMBDA: f32 = 0.7;
const MU: f32 = 0.8;
/// Peso della parola dopo (metà del contesto prima) e tetti dei due contributi.
/// Tarati il 04/12/2026 su 3 pagine d'epoca, controllati sulle altre 3.
const BETA: f32 = 0.4;
/// Una lettura di almeno 5 lettere che non è nel lessico è quasi sempre un errore (o un nome): parte
/// svantaggiata. Nelle parole corte no: togliere una lettera costa poco e si sbaglia («rant» → «rat»).
const IGNOTA: f32 = 5.0;
const SX_MAX: f32 = 6.0;
const DX_MAX: f32 = 3.0;
/// Alternative tenute per ogni parola incerta.
const MAX_SCELTE: usize = 24;
const MARGINE: f32 = 2.0;
/// Una parola di un'altra lingua resta com'è se è vista almeno tante volte in quella lingua.
const STRANIERA_MIN: u32 = 20;
/// Una correzione verso una parola che esiste solo in un'altra lingua costa di più.
const PENALITA_STRANIERA: f32 = 4.0;
/// Una parola vista meno di tante volte nella lingua della pagina può essere un errore di OCR dei
/// corpora («lempo» per «tempo»): si confronta anche lei con le vicine, alla sua frequenza vera.
const RARA: u32 = 100;

const CONFUSIONI: &[(&str, &str)] = &[
    ("rn", "m"), ("m", "rn"), ("cl", "d"), ("d", "cl"), ("li", "h"), ("h", "li"), ("ii", "u"), ("u", "ii"),
    ("vv", "w"), ("w", "vv"), ("ri", "n"), ("n", "ri"), ("in", "m"), ("m", "in"), ("tl", "d"), ("fi", "f"),
    ("e", "c"), ("c", "e"), ("o", "e"), ("l", "i"), ("i", "l"), ("t", "f"), ("f", "t"), ("a", "o"), ("n", "u"), ("u", "n"),
];

impl Lessico {
    /// File di testo (lo scrive rtiyc-lessico): «##lingue\tit\tde\t…\tnomi», poi «parola\tn_it\tn_de\t…»,
    /// poi la riga «##bigrammi» e «a b\tconteggio». Senza la riga ##lingue: una colonna sola.
    pub fn carica(percorso: &std::path::Path) -> Result<Lessico, String> {
        let s = std::fs::read_to_string(percorso).map_err(|e| format!("{}: {e}", percorso.display()))?;
        // il modello di contesto, se costruito, sta accanto al lessico
        let pc = percorso.with_file_name("contesto.bin");
        let contesto = if pc.exists() { Some(Contesto::carica(&pc)?) } else { None };
        Lessico::da_testo(&s, contesto)
    }

    /// Come `carica`, ma dal testo già in memoria (lo usa il modulo WebAssembly, che non vede file).
    pub fn da_testo(s: &str, contesto: Option<Contesto>) -> Result<Lessico, String> {
        let mut righe = s.lines().peekable();
        let lingue: Vec<String> = match righe.peek().and_then(|r| r.strip_prefix("##lingue\t")) {
            Some(l) => {
                let v = l.split('\t').map(|x| x.to_string()).collect();
                righe.next();
                v
            }
            None => vec!["?".to_string()],
        };
        let nl = lingue.len();
        if nl == 0 || nl > MAX_LINGUE {
            return Err("lessico: numero di lingue non valido".into());
        }
        let nomi = lingue.iter().position(|l| l == "nomi");
        let mut id = HashMap::new();
        let mut conteggi = Vec::new();
        let mut bigrammi = HashMap::new();
        let mut tot = vec![0f64; nl];
        let mut in_bi = false;
        for r in righe {
            if r == "##bigrammi" {
                in_bi = true;
                continue;
            }
            if in_bi {
                let Some((w, c)) = r.rsplit_once('\t') else { continue };
                let Ok(c) = c.parse::<u32>() else { continue };
                if let Some((a, b)) = w.split_once(' ') {
                    if let (Some(&ia), Some(&ib)) = (id.get(a), id.get(b)) {
                        bigrammi.insert((ia, ib), c);
                    }
                }
                continue;
            }
            let mut campi = r.split('\t');
            let Some(w) = campi.next() else { continue };
            let c: Vec<u32> = campi.map(|x| x.parse().unwrap_or(0)).collect();
            if c.len() != nl || w.is_empty() {
                continue;
            }
            for (t, &x) in tot.iter_mut().zip(&c) {
                *t += x as f64;
            }
            id.insert(w.to_string(), (conteggi.len() / nl) as u32);
            conteggi.extend(c);
        }
        if conteggi.is_empty() {
            return Err("lessico vuoto".into());
        }
        let totali_log = tot.iter().map(|&t| (t.max(1.0) as f32).ln()).collect();
        Ok(Lessico { id, lingue, nomi, conteggi, totali_log, bigrammi, contesto })
    }

    /// Voci del modello di contesto (0 se manca).
    pub fn voci_contesto(&self) -> usize {
        self.contesto.as_ref().map_or(0, |c| c.voci())
    }

    pub fn parole(&self) -> usize {
        self.id.len()
    }

    pub fn nome_lingua(&self, l: usize) -> &str {
        &self.lingue[l]
    }

    fn conto(&self, w: &str, l: usize) -> u32 {
        self.id.get(w).map_or(0, |&i| self.conteggi[i as usize * self.lingue.len() + l])
    }

    /// Lingua prevalente di un testo (le parole lette così come sono): quella che rende più
    /// probabili le parole conosciute. I nomi non contano. Senza indizi: l'italiano, se c'è.
    pub fn lingua(&self, righe: &[Vec<char>]) -> usize {
        let candidate: Vec<usize> = (0..self.lingue.len()).filter(|&l| Some(l) != self.nomi).collect();
        let mut punti = vec![0f32; self.lingue.len()];
        let mut indizi = 0;
        for r in righe {
            let s: String = r.iter().collect();
            for w in parole_di(&s) {
                // contano solo le parole di qualche lingua (non i soli nomi: valgono per tutte)
                if w.chars().count() < 2 || candidate.iter().all(|&l| self.conto(&w, l) == 0) {
                    continue;
                }
                indizi += 1;
                for &l in &candidate {
                    punti[l] += (self.conto(&w, l) as f32 + 0.5).ln() - self.totali_log[l];
                }
            }
        }
        let predefinita = self.lingue.iter().position(|l| l == "it").unwrap_or(candidate[0]);
        if indizi < 3 {
            return predefinita;
        }
        *candidate.iter().max_by(|&&a, &&b| punti[a].total_cmp(&punti[b])).unwrap_or(&predefinita)
    }

    /// La parola è vera così com'è? Sì se esiste nella lingua della pagina, oppure se è una parola
    /// ben attestata di un'altra lingua (le parole straniere restano straniere), oppure se è un
    /// nome o un luogo scritto con la maiuscola (`maiuscola`: la parola letta comincia maiuscola).
    fn conosciuta(&self, w: &str, lingua: usize, maiuscola: bool) -> bool {
        let Some(&i) = self.id.get(w) else { return false };
        let nl = self.lingue.len();
        let c = &self.conteggi[i as usize * nl..(i as usize + 1) * nl];
        let nome = self.nomi.is_some_and(|n| c[n] > 0);
        c[lingua] > 0 || (maiuscola && nome) || (0..nl).any(|l| Some(l) != self.nomi && c[l] >= STRANIERA_MIN)
    }

    /// Conosciuta e abbastanza frequente da non toccarla: le parole rare della lingua della pagina
    /// (né nomi con la maiuscola né parole straniere ben attestate) si confrontano con le vicine.
    fn sicura(&self, w: &str, lingua: usize, maiuscola: bool) -> bool {
        if !self.conosciuta(w, lingua, maiuscola) {
            return false;
        }
        let nl = self.lingue.len();
        let i = self.id[w] as usize;
        let c = &self.conteggi[i * nl..(i + 1) * nl];
        let nome = maiuscola && self.nomi.is_some_and(|n| c[n] > 0);
        let straniera = (0..nl).any(|l| l != lingua && Some(l) != self.nomi && c[l] >= STRANIERA_MIN);
        c[lingua] >= RARA || nome || straniera
    }

    /// log frequenza nella lingua della pagina (con i nomi, se `maiuscola`); se la parola c'è solo
    /// in altre lingue, la sua frequenza là, meno una penalità.
    fn logfreq(&self, w: &str, lingua: usize, maiuscola: bool) -> Option<f32> {
        let &i = self.id.get(w)?;
        let nl = self.lingue.len();
        let c = &self.conteggi[i as usize * nl..(i as usize + 1) * nl];
        let qui = c[lingua] + self.nomi.filter(|_| maiuscola).map_or(0, |n| c[n]);
        if qui > 0 {
            return Some((qui as f32).ln() - self.totali_log[lingua]);
        }
        (0..nl).filter(|&l| c[l] > 0 && Some(l) != self.nomi).map(|l| (c[l] as f32).ln() - self.totali_log[l] - PENALITA_STRANIERA).max_by(f32::total_cmp)
    }

    fn bigramma(&self, prima: Option<&str>, w: &str) -> f32 {
        let (Some(p), Some(&iw)) = (prima, self.id.get(w)) else { return 0.0 };
        let Some(&ip) = self.id.get(p) else { return 0.0 };
        self.bigrammi.get(&(ip, iw)).map(|&c| (1.0 + c as f32).ln()).unwrap_or(0.0)
    }

    fn candidate(&self, w: &str, alfabeto: &[char]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut visti = std::collections::HashSet::new();
        let mut prova = |s: String, out: &mut Vec<String>| {
            if s != w && self.id.contains_key(&s) && visti.insert(s.clone()) {
                out.push(s);
            }
        };
        let base = modifiche1(w, alfabeto);
        for s in &base {
            prova(s.clone(), &mut out);
        }
        // confusioni tipiche, da sole e con una modifica in più
        for (da, a) in CONFUSIONI {
            let mut inizio = 0;
            while let Some(p) = w[inizio..].find(da) {
                let pos = inizio + p;
                let s = format!("{}{}{}", &w[..pos], a, &w[pos + da.len()..]);
                prova(s.clone(), &mut out);
                if w.chars().count() >= 5 {
                    for t in modifiche1(&s, alfabeto) {
                        prova(t, &mut out);
                    }
                }
                inizio = pos + da.len();
            }
        }
        out
    }

    /// Parole spezzate da uno spazio («com mercianti», «cer tamente»): si toglie lo spazio quando la
    /// parola intera è comune nella lingua della pagina, almeno un pezzo non è una parola sicura e la
    /// lettura unita, con la sua frequenza, batte quella divisa. Cambia testo e frame sul posto.
    #[allow(clippy::too_many_arguments)]
    pub fn unisci(&self, testo: &mut Vec<char>, frame: &mut Vec<usize>, lp: &[f32], t: usize, k: usize, classe: &dyn Fn(char) -> Option<usize>, lingua: usize) {
        let nl = self.lingue.len();
        let qui = |w: &str| self.id.get(w).map_or(0, |&i| self.conteggi[i as usize * nl + lingua]);
        let lf = |w: &str, m: bool| self.logfreq(w, lingua, m).unwrap_or((0.5f32).ln() - self.totali_log[lingua]);
        let mut s = 1;
        while s + 1 < testo.len() {
            if testo[s] != ' ' || !testo[s - 1].is_alphabetic() || !testo[s + 1].is_alphabetic() || testo[s + 1].is_uppercase() {
                s += 1;
                continue;
            }
            let mut a = s;
            while a > 0 && testo[a - 1].is_alphabetic() {
                a -= 1;
            }
            let mut b = s + 1;
            while b < testo.len() && testo[b].is_alphabetic() {
                b += 1;
            }
            let (sx, dx): (String, String) = (testo[a..s].iter().collect(), testo[s + 1..b].iter().collect());
            let (ms, md) = (sx.to_lowercase(), dx.to_lowercase());
            let unita = format!("{ms}{md}");
            let mai = sx.starts_with(char::is_uppercase);
            if qui(&unita) >= RARA && (!self.sicura(&ms, lingua, mai) || !self.sicura(&md, lingua, false)) {
                let f0 = if a > 0 { frame[a - 1] + 1 } else { 0 };
                let f1 = if b < testo.len() { frame[b].saturating_sub(1) } else { t - 1 };
                if f1 >= f0 && f1 < t {
                    let n = f1 + 1 - f0;
                    let lpw = &lp[f0 * k..(f1 + 1) * k];
                    let ctc_di = |w: &str| -> Option<f32> {
                        let et: Option<Vec<usize>> = w.chars().map(classe).collect();
                        ctc::log_prob(lpw, n, k, &et?)
                    };
                    let forma = format!("{sx}{dx}");
                    if let (Some(pu), Some(pd)) = (ctc_di(&forma), ctc_di(&format!("{sx} {dx}"))) {
                        let su = pu + LAMBDA * lf(&unita, mai);
                        let sd = pd + LAMBDA * (lf(&ms, mai) + lf(&md, false));
                        if su > sd + MARGINE {
                            testo.remove(s);
                            frame.remove(s);
                            continue;
                        }
                    }
                }
            }
            s += 1;
        }
    }

    /// Prima fase, per una riga (si fa in parallelo): le parole della riga e, per quelle incerte, le
    /// letture possibili col loro punteggio senza contesto (CTC + λ · log frequenza).
    /// `testo` è la lettura grezza, `frame[i]` il frame del carattere i, `lp` le log-probabilità
    /// [T][K] della rete; `classe` dà la classe di un carattere; `lingua` è quella della pagina.
    #[allow(clippy::too_many_arguments)]
    pub fn proposte(&self, testo: &[char], frame: &[usize], lp: &[f32], t: usize, k: usize, classe: &dyn Fn(char) -> Option<usize>, lingua: usize) -> Vec<Voce> {
        let alfabeto: Vec<char> = "abcdefghijklmnopqrstuvwxyzàáèéìíîòóùúâêôûäëïöüÿßçñœæøåãõ".chars().collect();
        let mut voci = Vec::new();
        let mut i = 0;
        while i < testo.len() {
            if testo[i] == ' ' {
                i += 1;
                continue;
            }
            // un «pezzo» va fino al prossimo spazio
            let mut j = i;
            while j < testo.len() && testo[j] != ' ' {
                j += 1;
            }
            let protetto = protetto(&testo[i..j]);
            // dentro il pezzo, le sequenze di lettere (dell'anno → dell + anno), come le conta il lessico;
            // una cifra o un segno solo attaccato a lettere è una lettera letta male («po§sa», «Mus0o»)
            let lettera = |x: usize| testo[x].is_alphabetic() || intruso(testo, i, j, x);
            let mut a = i;
            while a < j {
                if !lettera(a) {
                    a += 1;
                    continue;
                }
                let mut b = a;
                while b < j && lettera(b) {
                    b += 1;
                }
                let parola: String = testo[a..b].iter().collect();
                let minus = parola.to_lowercase();
                let mut v = Voce { da: a, a: b, nota: self.id.contains_key(&minus), minus, base: 0.0, scelte: Vec::new() };
                // «Lunione»: non si corregge verso «Unione», le manca solo l'apostrofo (lo mette decidi)
                if !protetto && parola.chars().count() >= 3 && self.elisione(&v.minus, lingua).is_none() && !self.sicura(&v.minus, lingua, parola.starts_with(char::is_uppercase)) && !sigla(&parola) {
                    // frame della parola: dopo il carattere prima, fino a prima del carattere dopo
                    let f0 = if a > 0 { frame[a - 1] + 1 } else { 0 };
                    let f1 = if b < testo.len() { frame[b] - 1 } else { t - 1 };
                    if let Some((base, scelte)) = self.alternative(&parola, &v.minus, &lp[f0 * k..(f1 + 1) * k], f1 + 1 - f0, k, classe, &alfabeto, lingua) {
                        v.base = base;
                        v.scelte = scelte;
                    }
                }
                voci.push(v);
                a = b;
            }
            i = j;
        }
        voci
    }

    #[allow(clippy::too_many_arguments)]
    fn alternative(&self, parola: &str, minus: &str, lp: &[f32], t: usize, k: usize, classe: &dyn Fn(char) -> Option<usize>, alfabeto: &[char], lingua: usize) -> Option<(f32, Vec<(String, f32)>)> {
        let punteggio_ctc = |s: &str| -> Option<f32> {
            let et: Option<Vec<usize>> = s.chars().map(classe).collect();
            ctc::log_prob(lp, t, k, &et?)
        };
        let p0 = punteggio_ctc(parola)?;
        // la parola letta vale la sua frequenza; se sconosciuta, come una vista mezza volta
        let maiuscola = parola.starts_with(char::is_uppercase);
        let base = p0 + LAMBDA * self.logfreq(minus, lingua, maiuscola).unwrap_or((0.5f32).ln() - self.totali_log[lingua]);
        let mut scelte: Vec<(String, f32)> = Vec::new();
        for c in self.candidate(minus, alfabeto) {
            let forma = stessa_forma(parola, &c);
            let Some(pc) = punteggio_ctc(&forma) else { continue };
            let s = pc + LAMBDA * self.logfreq(&c, lingua, maiuscola).unwrap_or(-30.0);
            // il contesto aggiunge al massimo SX_MAX + DX_MAX, e la lettura sconosciuta perde IGNOTA:
            // sotto questa soglia un'alternativa non vincerà mai
            if s + SX_MAX + DX_MAX + IGNOTA > base + MARGINE {
                scelte.push((forma, s));
            }
        }
        scelte.sort_by(|a, b| b.1.total_cmp(&a.1));
        scelte.truncate(MAX_SCELTE);
        Some((base, scelte))
    }

    /// Maiuscole e minuscole mescolate nella stessa parola («PrEFAZIONE», «noN», «raZza»: scrittura a mano,
    /// maiuscoletto). Decide la riga: se le altre lettere sono quasi tutte maiuscole la parola va in
    /// maiuscolo; sennò in minuscolo (la prima lettera resta com'è), ma solo verso una parola del lessico
    /// («McDonald» resta). Con poche altre lettere decide la parola stessa. Non cambia la lunghezza.
    /// `pagina_maiuscola`: più di metà delle lettere della pagina sono maiuscole (fumetti, scritte a mano):
    /// allora ogni parola mista va in maiuscolo, anche dove la riga letta è confusa.
    pub fn maiuscole(&self, testo: &mut [char], lingua: usize, pagina_maiuscola: bool) {
        let conta = |s: &[char]| (s.iter().filter(|c| c.is_uppercase()).count(), s.iter().filter(|c| c.is_lowercase()).count());
        let (su, sl) = conta(testo);
        let mut a = 0;
        while a < testo.len() {
            if !testo[a].is_alphabetic() {
                a += 1;
                continue;
            }
            let mut b = a;
            while b < testo.len() && testo[b].is_alphabetic() {
                b += 1;
            }
            let (wu, wl) = conta(&testo[a..b]);
            let mista = wl > 0 && testo[a + 1..b].iter().any(|c| c.is_uppercase());
            // codici e indirizzi (cifre o segni attaccati) non si toccano
            let mut i = a;
            while i > 0 && !testo[i - 1].is_whitespace() {
                i -= 1;
            }
            let mut j = b;
            while j < testo.len() && !testo[j].is_whitespace() {
                j += 1;
            }
            let codice = testo[i..j].iter().any(|c| c.is_ascii_digit() || "@/\\:_#%€$£&=+<>|~^*{}[]".contains(*c));
            if mista && !codice {
                let (ou, ol) = (su - wu, sl - wl);
                let su_maiuscolo = if pagina_maiuscola {
                    true
                } else if ou + ol >= 4 { ou > 3 * ol } else { wu >= wl };
                let una = |c: char, m: bool| -> char {
                    let mut it: Vec<char> = if m { c.to_uppercase().collect() } else { c.to_lowercase().collect() };
                    if it.len() == 1 { it.pop().unwrap() } else { c }
                };
                if su_maiuscolo {
                    for c in &mut testo[a..b] {
                        *c = una(*c, true);
                    }
                } else {
                    let minus: String = testo[a..b].iter().map(|&c| una(c, false)).collect();
                    if self.conosciuta(&minus, lingua, false) {
                        for c in &mut testo[a + 1..b] {
                            *c = una(*c, false);
                        }
                    }
                }
            }
            a = b;
        }
    }

    /// Parola scritta tutta maiuscola senza l'accento finale («PERO», «REALTA», «PERCHE»): se nella lingua
    /// della pagina la forma accentata è molto più comune (almeno 10 volte), si mette l'accento.
    /// «META» resta (meta/metà: 1393 contro 10326), e anche «PAPA».
    fn accenti_maiuscole(&self, riga: &mut [char], lingua: usize) {
        let mut a = 0;
        while a < riga.len() {
            if !riga[a].is_alphabetic() {
                a += 1;
                continue;
            }
            let mut b = a;
            while b < riga.len() && riga[b].is_alphabetic() {
                b += 1;
            }
            let apostrofo = b < riga.len() && (riga[b] == '\'' || riga[b] == '’');
            if b - a >= 3 && !apostrofo && riga[a..b].iter().all(|c| c.is_uppercase()) {
                let minus: String = riga[a..b].iter().flat_map(|c| c.to_lowercase()).collect();
                let senza = self.conto(&minus, lingua);
                let radice: String = minus.chars().take(b - a - 1).collect();
                let varianti: &[(char, char)] = match riga[b - 1] {
                    'A' => &[('à', 'À')],
                    'E' => &[('è', 'È'), ('é', 'É')],
                    'I' => &[('ì', 'Ì')],
                    'O' => &[('ò', 'Ò')],
                    'U' => &[('ù', 'Ù')],
                    _ => &[],
                };
                let varianti = if radice.ends_with("ch") && riga[b - 1] == 'E' { &[('é', 'É')][..] } else { varianti };
                let meglio = varianti.iter().map(|&(m, g)| (self.conto(&format!("{radice}{m}"), lingua), g)).max_by_key(|x| x.0);
                if let Some((n, g)) = meglio {
                    if n >= RARA && n >= 10 * senza {
                        riga[b - 1] = g;
                    }
                }
            }
            a = b;
        }
    }

    /// Apostrofo perso («Lunione», «dellanno», «lhomme»): la parola non esiste, ma un articolo o una
    /// preposizione che si apostrofa più una parola comune che comincia per vocale sì. Ritorna quante
    /// lettere ha l'articolo. Solo italiano e francese.
    fn elisione(&self, minus: &str, lingua: usize) -> Option<usize> {
        let prefissi: &[&str] = match self.lingue[lingua].as_str() {
            "it" => &["dell", "dall", "nell", "sull", "coll", "all", "quell", "quest", "l", "d"],
            "fr" => &["jusqu", "lorsqu", "puisqu", "qu", "l", "d", "j", "n", "s", "c", "m", "t"],
            _ => return None,
        };
        if self.conosciuta(minus, lingua, false) {
            return None;
        }
        prefissi.iter().find_map(|p| {
            let resto = minus.strip_prefix(p)?;
            let vocale = resto.starts_with(|c: char| "aeiouhàèéìòùâêîôûy".contains(c));
            (vocale && resto.chars().count() >= 3 && self.conto(resto, lingua) >= RARA).then(|| p.chars().count())
        })
    }

    /// Mette l'apostrofo dove manca (vedi `elisione`).
    /// `salta_prima`: la riga comincia col pezzo di una parola andata a capo («re-» / «lazione»).
    fn apostrofi(&self, riga: &mut Vec<char>, lingua: usize, salta_prima: bool) {
        let mut prima = salta_prima;
        let mut a = 0;
        while a < riga.len() {
            if !riga[a].is_alphabetic() {
                a += 1;
                continue;
            }
            let mut b = a;
            while b < riga.len() && riga[b].is_alphabetic() {
                b += 1;
            }
            let attaccata = (a > 0 && !riga[a - 1].is_whitespace() && !"(«\"“‘—-".contains(riga[a - 1])) || (b < riga.len() && "'’-¬".contains(riga[b]));
            let minus: String = riga[a..b].iter().flat_map(|c| c.to_lowercase()).collect();
            let salta = std::mem::take(&mut prima);
            if !attaccata && !salta {
                if let Some(n) = self.elisione(&minus, lingua) {
                    riga.insert(a + n, '’');
                    b += 1;
                }
            }
            a = b;
        }
    }

    /// Righe di sola spazzatura (macchie, disegni, ombra della rilegatura): fiducia bassa e quasi nessuna
    /// parola vera. Ritorna (parole conosciute, parole di almeno 3 lettere).
    pub fn parole_vere(&self, testo: &str, lingua: usize) -> (usize, usize) {
        let ws: Vec<String> = parole_di(testo).into_iter().filter(|w| w.chars().count() >= 3).collect();
        (ws.iter().filter(|w| self.conosciuta(w, lingua, true)).count(), ws.len())
    }

    /// Il trattino corto di fine riga la rete lo legge a volte come punto («talmen.» / «te»): se la riga
    /// dopo comincia minuscola e i due pezzi uniti fanno una parola vera, il punto torna trattino.
    fn trattini_a_capo(&self, righe: &mut [Vec<char>], lingua: usize) {
        for r in 0..righe.len().saturating_sub(1) {
            let Some(fine) = righe[r].iter().rposition(|c| !c.is_whitespace()) else { continue };
            if righe[r][fine] != '.' {
                continue;
            }
            let inizio = righe[r][..fine].iter().rposition(|c| !c.is_alphabetic()).map_or(0, |i| i + 1);
            let dopo: String = righe[r + 1].iter().skip_while(|c| c.is_whitespace()).take_while(|c| c.is_alphabetic()).collect();
            if inizio == fine || !dopo.starts_with(|c: char| c.is_lowercase()) {
                continue;
            }
            let unita: String = righe[r][inizio..fine].iter().collect::<String>().to_lowercase() + &dopo;
            if self.conosciuta(&unita, lingua, false) {
                righe[r][fine] = '-';
            }
        }
    }

    /// Seconda fase, per tutta la pagina in ordine di lettura: per ogni parola incerta sceglie fra la
    /// lettura e le alternative guardando le 8 parole prima (anche della riga sopra) e la parola dopo.
    /// Due giri: nel secondo la parola dopo è già quella corretta nel primo. Cambia `righe` sul posto.
    pub fn decidi(&self, righe: &mut [Vec<char>], voci: &[Vec<Voce>], lingua: usize) {
        self.trattini_a_capo(righe, lingua);
        for r in righe.iter_mut() {
            self.accenti_maiuscole(r, lingua);
        }
        let ordine: Vec<(usize, usize)> = voci.iter().enumerate().flat_map(|(r, v)| (0..v.len()).map(move |i| (r, i))).collect();
        let voce = |j: usize| &voci[ordine[j].0][ordine[j].1];
        // scelta[j]: None = la lettura, Some(i) = l'alternativa i
        let mut scelta: Vec<Option<usize>> = vec![None; ordine.len()];
        let minus_di = |j: usize, s: &[Option<usize>]| -> (String, bool) {
            let v = voce(j);
            match s[j] {
                Some(i) => (v.scelte[i].0.to_lowercase(), true),
                None => (v.minus.clone(), v.nota),
            }
        };
        let hl = contesto::impronta(&self.lingue[lingua]);
        // pezzi di parola andata a capo («ita-» / «liano»): non sono parole, non si correggono
        let finisce_a_capo = |r: usize| righe[r].iter().rev().find(|c| !c.is_whitespace()).is_some_and(|&c| c == '-' || c == '¬');
        let pezzo: Vec<bool> = ordine
            .iter()
            .map(|&(r, i)| {
                let v = &voci[r][i];
                let dopo_a_capo = i + 1 == voci[r].len() && finisce_a_capo(r) && righe[r][v.a..].iter().all(|c| !c.is_alphabetic());
                let prima_da_a_capo = i == 0 && r > 0 && finisce_a_capo(r - 1);
                dopo_a_capo || prima_da_a_capo
            })
            .collect();
        let a_capo: Vec<bool> = (0..righe.len()).map(|r| r > 0 && finisce_a_capo(r - 1)).collect();
        for _giro in 0..2 {
            let prima = scelta.clone();
            let mut storia: Vec<u64> = Vec::new();
            let mut ultima: Option<String> = None;
            for j in 0..ordine.len() {
                let v = voce(j);
                if !v.scelte.is_empty() && !pezzo[j] {
                    let dopo = (j + 1 < ordine.len()).then(|| minus_di(j + 1, &prima));
                    // il contesto dà punti solo quando conferma (dati radi: «mai visto» non vuol dire «sbagliato»).
                    // sx: quanto le parole prima rendono la parola più probabile che da sola;
                    // dx: quanto la parola rende più probabile quella dopo.
                    let punti = |w: &str, nota: bool| -> (f32, f32) {
                        match &self.contesto {
                            Some(cx) if nota => {
                                let hw = contesto::impronta(w);
                                let sx = (MU * (cx.log_s(hl, &storia, hw) - cx.log_s(hl, &[], hw))).clamp(0.0, SX_MAX);
                                let dx = match &dopo {
                                    Some((d, true)) => {
                                        let hd = contesto::impronta(d);
                                        let mut s2 = storia.clone();
                                        s2.push(hw);
                                        (cx.log_s(hl, &s2, hd) - cx.log_s(hl, &[], hd)).max(0.0)
                                    }
                                    _ => 0.0,
                                };
                                (sx, dx)
                            }
                            Some(_) => (0.0, 0.0),
                            None => (MU * self.bigramma(ultima.as_deref(), w), 0.0),
                        }
                    };
                    let (sx0, dx0) = punti(&v.minus, v.nota);
                    // senza modello di contesto la lettura non prende il bigramma (come prima)
                    let s0 = v.base + if self.contesto.is_some() { sx0 } else { 0.0 } - if v.nota || v.minus.chars().count() < 5 { 0.0 } else { IGNOTA };
                    let mut meglio: Option<(f32, usize)> = None;
                    for (i, (forma, pre)) in v.scelte.iter().enumerate() {
                        let (sx, dx) = punti(&forma.to_lowercase(), true);
                        // la parola dopo conta, ma meno e con un tetto: non decide da sola
                        let dx = (BETA * (dx - dx0)).clamp(-DX_MAX, DX_MAX);
                        let s = pre + sx + dx;
                        if s > s0 + MARGINE && meglio.map_or(true, |m| s > m.0) {
                            meglio = Some((s, i));
                        }
                    }
                    scelta[j] = meglio.map(|m| m.1);
                }
                let (w, nota) = minus_di(j, &scelta);
                if nota {
                    storia.push(contesto::impronta(&w));
                    if storia.len() > contesto::ORDINE - 1 {
                        storia.remove(0);
                    }
                } else {
                    storia.clear();
                }
                ultima = Some(w);
            }
        }
        // applica le scelte, dalla fine di ogni riga così gli indici restano validi
        for j in (0..ordine.len()).rev() {
            if let Some(i) = scelta[j] {
                let (r, _) = ordine[j];
                let v = voce(j);
                righe[r].splice(v.da..v.a, v.scelte[i].0.chars());
            }
        }
        // l'apostrofo cambia la lunghezza: per ultimo, quando gli indici delle voci non servono più
        for (r, salta) in righe.iter_mut().zip(a_capo) {
            self.apostrofi(r, lingua, salta);
        }
    }
}

/// Una parola di una riga: posizione nel testo, lettura in minuscolo, se è nel lessico, e per le
/// parole incerte il punteggio della lettura e delle alternative (senza contesto).
pub struct Voce {
    da: usize,
    a: usize,
    minus: String,
    nota: bool,
    base: f32,
    scelte: Vec<(String, f32)>,
}

/// Il carattere x del pezzo [i, j) è una cifra o un segno isolato (niente cifre o segni accanto) con
/// almeno una lettera accanto: dentro una parola è quasi sempre una lettera letta male.
fn intruso(testo: &[char], i: usize, j: usize, x: usize) -> bool {
    let segno = |c: char| c.is_ascii_digit() || "§¢©•°!".contains(c);
    if !segno(testo[x]) {
        return false;
    }
    let prima = (x > i).then(|| testo[x - 1]);
    let dopo = (x + 1 < j).then(|| testo[x + 1]);
    let solo = |c: Option<char>| c.map_or(true, |c| !segno(c) && !c.is_ascii_digit());
    solo(prima) && solo(dopo) && (prima.is_some_and(char::is_alphabetic) || dopo.is_some_and(char::is_alphabetic))
}

/// IBAN, codici, importi, date, e-mail, indirizzi web: si scrive solo ciò che si vede.
pub fn protetto(pezzo: &[char]) -> bool {
    let cifre = pezzo.iter().filter(|c| c.is_ascii_digit()).count();
    let lettere = pezzo.iter().filter(|c| c.is_alphabetic()).count();
    // una cifra sola in mezzo ad almeno 3 lettere è un errore di lettura («Mus0o», «LIBR0»), non un codice
    (cifre > 0 && !(cifre == 1 && lettere >= 3))
        || pezzo.iter().any(|c| "@/\\:_#%€$£&=+<>|~^*{}[]".contains(*c))
        || {
            // maiuscole dentro la parola dopo minuscole (codici tipo «abC12», «iPhone» lo prende comunque come non correggere)
            let l: Vec<char> = pezzo.iter().copied().filter(|c| c.is_alphabetic()).collect();
            l.windows(2).any(|w| w[0].is_lowercase() && w[1].is_uppercase())
        }
}

fn sigla(p: &str) -> bool {
    p.chars().all(|c| c.is_uppercase()) && p.chars().count() <= 6
}

/// La candidata (minuscola) con le maiuscole della parola letta: «Roma», «ROMA», «roma».
fn stessa_forma(letta: &str, c: &str) -> String {
    let tutte = letta.chars().filter(|c| c.is_alphabetic()).all(|c| c.is_uppercase());
    if tutte {
        return c.to_uppercase();
    }
    let mut it = c.chars();
    if letta.chars().next().is_some_and(|x| x.is_uppercase()) {
        match it.next() {
            Some(f) => f.to_uppercase().chain(it).collect(),
            None => String::new(),
        }
    } else {
        c.to_string()
    }
}

fn modifiche1(w: &str, alfabeto: &[char]) -> Vec<String> {
    let c: Vec<char> = w.chars().collect();
    let n = c.len();
    let mut out = Vec::with_capacity(n * alfabeto.len() * 2 + 2 * n);
    let s = |v: &[char]| v.iter().collect::<String>();
    for i in 0..n {
        let mut v = c.clone();
        v.remove(i);
        out.push(s(&v));
        if i + 1 < n {
            let mut v = c.clone();
            v.swap(i, i + 1);
            out.push(s(&v));
        }
        for &a in alfabeto {
            if a != c[i] {
                let mut v = c.clone();
                v[i] = a;
                out.push(s(&v));
            }
        }
    }
    for i in 0..=n {
        for &a in alfabeto {
            let mut v = c.clone();
            v.insert(i, a);
            out.push(s(&v));
        }
    }
    out
}

/// La filigrana delle scansioni di Google Libri («Digitized by Google»), anche letta male: le sole lettere
/// distano poco da «digitizedbygoogle».
pub fn filigrana(riga: &str) -> bool {
    let l: Vec<char> = riga.chars().filter(|c| c.is_alphabetic()).flat_map(|c| c.to_lowercase()).collect();
    let f: Vec<char> = "digitizedbygoogle".chars().collect();
    if l.len() < 10 || l.len() > 24 {
        return false;
    }
    // distanza di modifica (Levenshtein) su una riga sola di tabella
    let mut d: Vec<usize> = (0..=f.len()).collect();
    for (i, &a) in l.iter().enumerate() {
        let mut prec = d[0];
        d[0] = i + 1;
        for (j, &b) in f.iter().enumerate() {
            let t = d[j + 1];
            d[j + 1] = (prec + (a != b) as usize).min(d[j] + 1).min(t + 1);
            prec = t;
        }
    }
    d[f.len()] <= 5 || l.starts_with(&"digitizedby".chars().collect::<Vec<_>>())
}

/// Parole di una riga di corpus, come le conta il lessico: sequenze di lettere, in minuscolo.
pub fn parole_di(riga: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in riga.chars() {
        if c.is_alphabetic() {
            cur.extend(c.to_lowercase());
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn protezioni() {
        let p = |s: &str| protetto(&s.chars().collect::<Vec<_>>());
        assert!(p("IT60X0542811101000000123456"));
        assert!(p("RSSMRA85T10A562S"));
        assert!(p("1.234,56"));
        assert!(p("mario.rossi@posta.it"));
        assert!(p("https://www.esempio.it"));
        assert!(p("abCd"));
        assert!(!p("Torino,"));
        assert!(!p("dell'anno"));
        // una cifra sola dentro una parola: errore di lettura, si può correggere
        assert!(!p("Mus0o.") && !p("LIBR0") && !p("6nisce"));
        assert!(p("Mu800o") && p("1a") && p("B12") && p("1856."));
        // il segno intruso resta dentro la parola
        let r: Vec<char> = "po§sa".chars().collect();
        assert!(intruso(&r, 0, 5, 2));
        let r: Vec<char> = "2°".chars().collect();
        assert!(!intruso(&r, 0, 2, 0) && !intruso(&r, 0, 2, 1));
    }

    #[test]
    fn parole_spezzate_da_uno_spazio() {
        let dir = std::env::temp_dir().join(format!("rtiyc-lex4-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("l.txt");
        std::fs::write(&p, "commercianti\t300\na\t9000\nmare\t800\namare\t500\n##bigrammi\n").unwrap();
        let l = Lessico::carica(&p).unwrap();
        let car: Vec<char> = " acdeimnorst".chars().collect();
        let k = car.len() + 1;
        let classe = |c: char| car.iter().position(|&x| x == c).map(|i| i + 1);
        // un frame per carattere, separati da un vuoto; lo spazio è incerto (0,4 spazio, 0,5 vuoto)
        let righe = |s: &str, spazio_certo: bool| {
            let mut lp = Vec::new();
            let mut frame = Vec::new();
            for c in s.chars() {
                let mut f = vec![0.01f32; k];
                if c == ' ' && !spazio_certo {
                    f[classe(c).unwrap()] = 0.4;
                    f[0] = 0.5;
                } else {
                    f[classe(c).unwrap()] = 0.95;
                }
                frame.push(lp.len() / k);
                lp.extend(f.iter().map(|v| v.ln()));
                let mut vuoto = vec![0.01f32; k];
                vuoto[0] = 0.95;
                lp.extend(vuoto.iter().map(|v| v.ln()));
            }
            let t = lp.len() / k;
            (s.chars().collect::<Vec<char>>(), frame, lp, t)
        };
        let (mut tx, mut fr, lp, t) = righe("com mercianti", false);
        l.unisci(&mut tx, &mut fr, &lp, t, k, &classe, 0);
        assert_eq!(tx.iter().collect::<String>(), "commercianti");
        assert_eq!(fr.len(), tx.len());
        // «a mare»: due parole sicure, lo spazio resta
        let (mut tx, mut fr, lp, t) = righe("a mare", false);
        l.unisci(&mut tx, &mut fr, &lp, t, k, &classe, 0);
        assert_eq!(tx.iter().collect::<String>(), "a mare");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn trattino_letto_come_punto() {
        let dir = std::env::temp_dir().join(format!("rtiyc-lex5-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("l.txt");
        std::fs::write(&p, "talmente\t300\nserie\t200\nfine\t500\npoi\t900\n##bigrammi\n").unwrap();
        let l = Lessico::carica(&p).unwrap();
        let mut righe: Vec<Vec<char>> = ["è talmen.", "te una cosa in se.", "rie, la fine.", "poi altro.", "e poi"].iter().map(|s| s.chars().collect()).collect();
        let voci: Vec<Vec<Voce>> = (0..5).map(|_| Vec::new()).collect();
        l.decidi(&mut righe, &voci, 0);
        let s: Vec<String> = righe.iter().map(|r| r.iter().collect()).collect();
        // «fine.» resta: la riga dopo è maiuscola; «altro.» resta: «altroe» non esiste
        assert_eq!(s, ["è talmen-", "te una cosa in se-", "rie, la fine.", "poi altro.", "e poi"]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn maiuscole_accenti_apostrofi_filigrana() {
        let dir = std::env::temp_dir().join(format!("rtiyc-lex6-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("l.txt");
        std::fs::write(&p, "##lingue\tit\tnomi\nrazza\t500\t0\nnon\t9000\t0\nper\t9000\t0\npero\t390\t0\nperò\t68743\t0\nperchè\t88018\t0\nperché\t71624\t0\nmeta\t1393\t0\nmetà\t10326\t0\nrealtà\t18569\t0\nunione\t175125\t0\nanno\t90000\t0\nazione\t5000\t0\nmcdonald\t0\t50\n##bigrammi\n").unwrap();
        let l = Lessico::carica(&p).unwrap();
        let m = |s: &str| {
            let mut v: Vec<char> = s.chars().collect();
            l.maiuscole(&mut v, 0, false);
            v.iter().collect::<String>()
        };
        assert_eq!(m("PrEFAZIONE"), "PREFAZIONE");
        assert_eq!(m("IO noN CREDO CHE SIA"), "IO NON CREDO CHE SIA");
        assert_eq!(m("una raZza di cani"), "una razza di cani");
        assert_eq!(m("PeR la via"), "Per la via");
        // nome che non è una parola, codice con cifre: restano
        assert_eq!(m("il signor McDonald disse"), "il signor McDonald disse");
        assert_eq!(m("codice AbC12 qui"), "codice AbC12 qui");
        // pagina tutta maiuscola: anche una riga confusa va in maiuscolo
        let mut v: Vec<char> = "ESSErE noN SOltaN".chars().collect();
        l.maiuscole(&mut v, 0, true);
        assert_eq!(v.iter().collect::<String>(), "ESSERE NON SOLTAN");
        let mut righe: Vec<Vec<char>> = ["PERO LA REALTA E LA META PERCHE MORALITA’", "Lunione e dellanno", "una re-", "lazione, lazione"].iter().map(|s| s.chars().collect()).collect();
        let voci: Vec<Vec<Voce>> = (0..4).map(|_| Vec::new()).collect();
        l.decidi(&mut righe, &voci, 0);
        let s: Vec<String> = righe.iter().map(|r| r.iter().collect()).collect();
        // «lazione» dopo «re-» è un pezzo di parola: niente apostrofo; la seconda sì
        assert_eq!(s, ["PERÒ LA REALTÀ E LA META PERCHÉ MORALITA’", "L’unione e dell’anno", "una re-", "lazione, l’azione"]);
        assert!(filigrana("Digitized by Google") && filigrana("Diaitized bv GOOQle") && filigrana("Digitized by"));
        assert!(!filigrana("Statuto della Società") && !filigrana("by Google"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn forma_e_candidate() {
        assert_eq!(stessa_forma("Rorna", "roma"), "Roma");
        assert_eq!(stessa_forma("ROMA", "roma"), "ROMA");
        let dir = std::env::temp_dir().join(format!("rtiyc-lex-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("l.txt");
        std::fs::write(&p, "roma\t1000\nmodo\t500\ncasa\t800\n##bigrammi\n").unwrap();
        let l = Lessico::carica(&p).unwrap();
        let alf: Vec<char> = "abcdefghijklmnopqrstuvwxyz".chars().collect();
        assert!(l.candidate("rorna", &alf).contains(&"roma".to_string()));
        assert!(l.candidate("casz", &alf).contains(&"casa".to_string()));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn lingua_e_parole_straniere() {
        let dir = std::env::temp_dir().join(format!("rtiyc-lex2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("l.txt");
        std::fs::write(
            &p,
            "##lingue\tit\tde\tnomi\nil\t5000\t0\t0\nder\t0\t6000\t0\nund\t0\t5000\t0\ncasa\t800\t0\t0\nhaus\t0\t900\t0\nè\t3000\t0\t0\nbella\t600\t0\t0\nmonaco\t0\t0\t20\nmusei\t40\t0\t0\nmuseum\t0\t300\t0\n##bigrammi\n",
        )
        .unwrap();
        let l = Lessico::carica(&p).unwrap();
        let r = |s: &str| s.chars().collect::<Vec<char>>();
        let it = l.lingua(&[r("il casa è bella"), r("il Monaco")]);
        assert_eq!(l.nome_lingua(it), "it");
        let de = l.lingua(&[r("der Haus und der")]);
        assert_eq!(l.nome_lingua(de), "de");
        // in una pagina italiana «haus» (ben attestata in tedesco) resta com'è; «monaco» è un nome
        assert!(l.conosciuta("haus", it, false) && l.conosciuta("monaco", it, true));
        assert!(!l.conosciuta("hause", it, false));
        // un nome vale solo scritto con la maiuscola
        assert!(!l.conosciuta("monaco", it, false));
        // la stessa parola vale di più nella lingua della pagina
        assert!(l.logfreq("musei", it, false).unwrap() > l.logfreq("museum", it, false).unwrap());
        assert!(l.logfreq("museum", de, false).unwrap() > l.logfreq("musei", de, false).unwrap());
        // «musei» (40) è rara: si confronta con le vicine; «casa» (800) e «haus» (straniera) no
        assert!(!l.sicura("musei", it, false) && l.sicura("casa", it, false) && l.sicura("haus", it, false));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn contesto_prima_e_dopo() {
        let dir = std::env::temp_dir().join(format!("rtiyc-lex3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let parole = "nel mezzo del cammin di nostra vita vota il tempo campo passa";
        let lx: String = parole.split(' ').map(|w| format!("{w}\t500\n")).collect();
        std::fs::write(dir.join("lessico.txt"), format!("{lx}##bigrammi\n")).unwrap();
        let hl = contesto::impronta("?");
        let mut conti = HashMap::new();
        let f = |s: &str| s.split(' ').map(|x| x.to_string()).collect::<Vec<_>>();
        for _ in 0..5 {
            contesto::conta_frase(hl, &f("nel mezzo del cammin di nostra vita"), &|_| true, &mut conti);
            contesto::conta_frase(hl, &f("il tempo passa"), &|_| true, &mut conti);
            contesto::conta_frase(hl, &f("il campo"), &|_| true, &mut conti);
        }
        let mut v: Vec<(u64, u32)> = conti.into_iter().collect();
        contesto::scrivi(&dir.join("contesto.bin"), &mut v).unwrap();
        let l = Lessico::carica(&dir.join("lessico.txt")).unwrap();
        assert!(l.voci_contesto() > 0);
        let voce = |r: &[char], w: &str, base: f32, scelte: &[(&str, f32)]| {
            let s: String = r.iter().collect();
            let da = s.find(w).unwrap();
            Voce { da, a: da + w.len(), minus: w.to_string(), nota: l.id.contains_key(w), base, scelte: scelte.iter().map(|(a, b)| (a.to_string(), *b)).collect() }
        };
        // 1) le parole prima: «vota» somiglia un po' di più, ma dopo «di nostra» viene «vita»
        let r1: Vec<char> = "nel mezzo del cammin di nostra vxta".chars().collect();
        let mut v1: Vec<Voce> = "nel mezzo del cammin di nostra".split(' ').map(|w| voce(&r1, w, 0.0, &[])).collect();
        v1.push(voce(&r1, "vxta", -20.0, &[("vota", -5.0), ("vita", -5.5)]));
        // 2) la parola dopo: «tempo» e «campo» somigliano uguale; «passa» viene dopo «tempo»
        let r2: Vec<char> = "il xempo passa".chars().collect();
        let v2 = vec![voce(&r2, "il", 0.0, &[]), voce(&r2, "xempo", -20.0, &[("campo", -5.0), ("tempo", -5.0)]), voce(&r2, "passa", 0.0, &[])];
        let mut righe = vec![r1, r2];
        l.decidi(&mut righe, &[v1, v2], 0);
        assert_eq!(righe[0].iter().collect::<String>(), "nel mezzo del cammin di nostra vita");
        assert_eq!(righe[1].iter().collect::<String>(), "il tempo passa");
        std::fs::remove_dir_all(&dir).ok();
    }
}
