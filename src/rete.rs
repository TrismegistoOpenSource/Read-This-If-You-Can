// SPDX-License-Identifier: MIT
//! Rete per righe di testo (convoluzioni, poi LSTM bidirezionali), con retropropagazione scritta a mano.
//! Tutto è [canali][altezza][larghezza]: dopo l'ultima riduzione in altezza la mappa
//! [C][H][T] è già, in memoria, [C·H][1][T], quindi gli strati 1×k e le LSTM lavorano sul tempo.
//! LSTM (Hochreiter e Schmidhuber, 1997): ogni direzione legge tutta la riga, una da sinistra e una
//! da destra, così ogni lettera si decide guardando anche le parole intorno.

use crate::caso::Caso;
use crate::ctc;
use std::io::{Read, Write};

#[derive(Clone)]
pub struct Strato {
    pub cin: usize,
    pub cout: usize,
    pub kh: usize,
    pub kw: usize,
    pub relu: bool,
    pub ph: usize,
    pub pw: usize,
    /// LSTM bidirezionale: cin ingressi, cout = 2·H uscite (H per direzione). Pesi per direzione:
    /// Wx [4H×cin], poi Wh [4H×H]; bias [4H] per direzione. Porte in ordine i, f, g, o.
    pub lstm: bool,
    pub w: Vec<f32>,
    pub b: Vec<f32>,
}

#[derive(Clone)]
pub struct Rete {
    pub caratteri: Vec<char>,
    pub strati: Vec<Strato>,
    pub passo: u64,
    /// Versione del modello pubblicato («0.1.0»); vuota per i modelli dell'addestramento.
    pub versione: String,
}

/// (cin, cout, kh, kw, relu, ph, pw, lstm).
pub type Forma = (usize, usize, usize, usize, bool, usize, usize, bool);

/// Unità LSTM per direzione.
const H_LSTM: usize = 192;

pub fn architettura(classi: usize) -> Vec<Forma> {
    vec![
        (1, 32, 3, 3, true, 2, 2, false),   // 32×W   → 16×W/2
        (32, 64, 3, 3, true, 2, 2, false),  // 16     → 8×W/4
        (64, 96, 3, 3, true, 2, 1, false),  // 8      → 4
        (96, 128, 3, 3, true, 2, 1, false), // 4      → 2  ⇒ 256 valori per colonna
        (256, 2 * H_LSTM, 1, 1, false, 1, 1, true),
        (2 * H_LSTM, 2 * H_LSTM, 1, 1, false, 1, 1, true),
        (2 * H_LSTM, classi, 1, 1, false, 1, 1, false),
    ]
}

/// Architettura della rete prima del 04/12/2026 sera (solo convoluzioni): serve a riconoscerla.
pub fn architettura_conv(classi: usize) -> Vec<Forma> {
    vec![
        (1, 32, 3, 3, true, 2, 2, false),
        (32, 64, 3, 3, true, 2, 2, false),
        (64, 96, 3, 3, true, 2, 1, false),
        (96, 128, 3, 3, true, 2, 1, false),
        (256, 256, 1, 5, true, 1, 1, false),
        (256, 256, 1, 5, true, 1, 1, false),
        (256, classi, 1, 1, false, 1, 1, false),
    ]
}

/// Numero di pesi e di bias di uno strato.
fn misure(cin: usize, cout: usize, kh: usize, kw: usize, lstm: bool) -> (usize, usize) {
    if lstm {
        let h = cout / 2;
        (2 * 4 * h * (cin + h), 2 * 4 * h)
    } else {
        (cout * cin * kh * kw, cout)
    }
}

impl Rete {
    pub fn nuova(caratteri: Vec<char>, forme: &[Forma], seme: u64) -> Rete {
        let mut c = Caso::new(seme);
        let strati = forme
            .iter()
            .map(|&(cin, cout, kh, kw, relu, ph, pw, lstm)| {
                let (nw, nb) = misure(cin, cout, kh, kw, lstm);
                if lstm {
                    let h = cout / 2;
                    let sd = (1.0 / (cin + h) as f32).sqrt();
                    let mut b = vec![0.0; nb];
                    // porta «dimentica» aperta all'inizio (bias +1): la memoria non si perde subito
                    for d in 0..2 {
                        b[d * 4 * h + h..d * 4 * h + 2 * h].iter_mut().for_each(|v| *v = 1.0);
                    }
                    return Strato { cin, cout, kh, kw, relu, ph, pw, lstm, w: (0..nw).map(|_| c.gauss() * sd).collect(), b };
                }
                let k = cin * kh * kw;
                let sd = (2.0 / k as f32).sqrt() * if relu { 1.0 } else { 0.5 };
                Strato { cin, cout, kh, kw, relu, ph, pw, lstm, w: (0..nw).map(|_| c.gauss() * sd).collect(), b: vec![0.0; nb] }
            })
            .collect();
        Rete { caratteri, strati, passo: 0, versione: String::new() }
    }

    /// Aggiunge caratteri in fondo: nuove classi (righe) nell'ultimo strato, il resto non cambia.
    /// Le classi nuove partono con pesi piccoli e bias basso: all'inizio la rete non le sceglie mai.
    pub fn allarga(&mut self, nuovi: &[char], seme: u64) {
        let mut c = Caso::new(seme);
        let s = self.strati.last_mut().unwrap();
        let k = s.cin * s.kh * s.kw;
        let sd = (2.0 / k as f32).sqrt() * 0.05;
        let bias = s.b[1..].iter().sum::<f32>() / (s.b.len() - 1).max(1) as f32 - 4.0;
        for _ in nuovi {
            s.w.extend((0..k).map(|_| c.gauss() * sd));
            s.b.push(bias);
        }
        s.cout += nuovi.len();
        self.caratteri.extend_from_slice(nuovi);
    }

    pub fn forme(&self) -> Vec<Forma> {
        self.strati.iter().map(|s| (s.cin, s.cout, s.kh, s.kw, s.relu, s.ph, s.pw, s.lstm)).collect()
    }

    /// Stessa struttura di `forme`, a parte il numero di classi dell'ultimo strato.
    pub fn ha_forma(&self, forme: &[Forma]) -> bool {
        let mie = self.forme();
        mie.len() == forme.len()
            && mie.iter().zip(forme).enumerate().all(|(i, (a, b))| {
                let ultimo = i + 1 == forme.len();
                (a.0, a.2, a.3, a.4, a.5, a.6, a.7) == (b.0, b.2, b.3, b.4, b.5, b.6, b.7) && (ultimo || a.1 == b.1)
            })
    }

    /// Copia i pesi dei primi strati di `altra` che hanno la stessa forma (per partire da un modello già
    /// addestrato quando cambia solo la parte alta della rete). Restituisce quanti strati ha copiato.
    pub fn copia_strati(&mut self, altra: &Rete) -> usize {
        let mut n = 0;
        for (s, a) in self.strati.iter_mut().zip(&altra.strati) {
            if (s.cin, s.cout, s.kh, s.kw, s.relu, s.ph, s.pw, s.lstm) != (a.cin, a.cout, a.kh, a.kw, a.relu, a.ph, a.pw, a.lstm) {
                break;
            }
            s.w.clone_from(&a.w);
            s.b.clone_from(&a.b);
            n += 1;
        }
        n
    }

    pub fn classi(&self) -> usize {
        self.caratteri.len() + 1
    }

    pub fn parametri(&self) -> usize {
        self.strati.iter().map(|s| s.w.len() + s.b.len()).sum()
    }

    /// Frame di uscita per una riga larga w.
    pub fn frame(&self, w: usize) -> usize {
        self.strati.iter().fold(w, |w, s| w / s.pw)
    }

    pub fn salva(&self, percorso: &std::path::Path) -> std::io::Result<()> {
        let tmp = percorso.with_extension("tmp");
        {
            let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
            // RTIYC003 = RTIYC002 + versione del modello; senza versione resta il formato di prima,
            // e senza LSTM quello ancora prima: i programmi vecchi leggono i modelli dell'addestramento
            let versionato = !self.versione.is_empty();
            let nuovo = versionato || self.strati.iter().any(|s| s.lstm);
            f.write_all(if versionato { b"RTIYC003" } else if nuovo { b"RTIYC002" } else { b"RTIYC001" })?;
            f.write_all(&self.passo.to_le_bytes())?;
            if versionato {
                f.write_all(&(self.versione.len() as u32).to_le_bytes())?;
                f.write_all(self.versione.as_bytes())?;
            }
            let s: String = self.caratteri.iter().collect();
            f.write_all(&(s.len() as u32).to_le_bytes())?;
            f.write_all(s.as_bytes())?;
            f.write_all(&(self.strati.len() as u32).to_le_bytes())?;
            for st in &self.strati {
                for v in [st.cin, st.cout, st.kh, st.kw, st.relu as usize, st.ph, st.pw] {
                    f.write_all(&(v as u32).to_le_bytes())?;
                }
                if nuovo {
                    f.write_all(&(st.lstm as u32).to_le_bytes())?;
                }
                for v in st.w.iter().chain(&st.b) {
                    f.write_all(&v.to_le_bytes())?;
                }
            }
            f.flush()?;
            f.get_ref().sync_all()?;
        }
        std::fs::rename(&tmp, percorso)
    }

    pub fn carica(percorso: &std::path::Path) -> Result<Rete, String> {
        let mut d = Vec::new();
        std::fs::File::open(percorso).and_then(|mut f| f.read_to_end(&mut d)).map_err(|e| format!("{}: {e}", percorso.display()))?;
        Rete::da_byte(&d)
    }

    /// Come `carica`, ma dai byte già in memoria (lo usa il modulo WebAssembly).
    pub fn da_byte(d: &[u8]) -> Result<Rete, String> {
        let mut p = 0usize;
        let mut leggi = |n: usize| -> Result<&[u8], String> {
            if p + n > d.len() {
                return Err("file del modello troncato".into());
            }
            p += n;
            Ok(&d[p - n..p])
        };
        let (nuovo, versionato) = match leggi(8)? {
            b"RTIYC001" => (false, false),
            b"RTIYC002" => (true, false),
            b"RTIYC003" => (true, true),
            _ => return Err("non è un modello read-this-if-you-can".into()),
        };
        let passo = u64::from_le_bytes(leggi(8)?.try_into().unwrap());
        let u = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap()) as usize;
        let mut versione = String::new();
        if versionato {
            let lv = u(leggi(4)?);
            if lv > 64 {
                return Err("versione del modello troppo lunga".into());
            }
            versione = std::str::from_utf8(leggi(lv)?).map_err(|_| "versione del modello rovinata")?.to_string();
        }
        let ls = u(leggi(4)?);
        let caratteri: Vec<char> = std::str::from_utf8(leggi(ls)?).map_err(|_| "insieme di caratteri rovinato")?.chars().collect();
        let n = u(leggi(4)?);
        if n > 64 {
            return Err("troppi strati".into());
        }
        let mut strati = Vec::new();
        for _ in 0..n {
            let mut v = [0usize; 8];
            for x in v.iter_mut().take(if nuovo { 8 } else { 7 }) {
                *x = u(leggi(4)?);
            }
            let (cin, cout, kh, kw, lstm) = (v[0], v[1], v[2], v[3], v[7] != 0);
            if cin > 100_000 || cout > 100_000 || kh > 64 || kw > 64 || (lstm && cout % 2 != 0) {
                return Err("strato troppo grande".into());
            }
            let (nw, nb) = misure(cin, cout, kh, kw, lstm);
            if nw >= 50_000_000 {
                return Err("strato troppo grande".into());
            }
            let mut leggi_f = |n: usize| -> Result<Vec<f32>, String> { Ok(leggi(4 * n)?.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect()) };
            let w = leggi_f(nw)?;
            let b = leggi_f(nb)?;
            strati.push(Strato { cin, cout, kh, kw, relu: v[4] != 0, ph: v[5].max(1), pw: v[6].max(1), lstm, w, b });
        }
        Ok(Rete { caratteri, strati, passo, versione })
    }
}

// ---------- prodotti di matrici (righe contigue, il compilatore vettorizza i cicli interni) ----------

/// c[m×n] += a[m×k] · b[k×n]
pub fn mm_nn(m: usize, n: usize, k: usize, a: &[f32], b: &[f32], c: &mut [f32]) {
    const TJ: usize = 512;
    let mut j0 = 0;
    while j0 < n {
        let j1 = (j0 + TJ).min(n);
        let mut i = 0;
        // blocchi 4 righe × 16 colonne tenuti nei registri per tutta la somma su p: c si legge e si scrive
        // una volta sola invece che k volte (stesso ordine delle somme: risultato identico)
        while i + 4 <= m {
            let mut j = j0;
            while j + 16 <= j1 {
                let r0 = i * n + j;
                #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
                {
                    // WebAssembly: il compilatore non vettorizza da solo questo blocco; stesse somme, stesso ordine
                    unsafe { blocco_simd(k, n, &a[i * k..(i + 4) * k], &b[j..], &mut c[r0..]) };
                    j += 16;
                    continue;
                }
                #[allow(unreachable_code)]
                let (r1, r2, r3) = (r0 + n, r0 + 2 * n, r0 + 3 * n);
                let mut x0: [f32; 16] = c[r0..r0 + 16].try_into().unwrap();
                let mut x1: [f32; 16] = c[r1..r1 + 16].try_into().unwrap();
                let mut x2: [f32; 16] = c[r2..r2 + 16].try_into().unwrap();
                let mut x3: [f32; 16] = c[r3..r3 + 16].try_into().unwrap();
                let (ar0, ar1, ar2, ar3) = (&a[i * k..(i + 1) * k], &a[(i + 1) * k..(i + 2) * k], &a[(i + 2) * k..(i + 3) * k], &a[(i + 3) * k..(i + 4) * k]);
                for p in 0..k {
                    let bp: &[f32; 16] = b[p * n + j..p * n + j + 16].try_into().unwrap();
                    let (a0, a1, a2, a3) = (ar0[p], ar1[p], ar2[p], ar3[p]);
                    for l in 0..16 {
                        x0[l] += a0 * bp[l];
                        x1[l] += a1 * bp[l];
                        x2[l] += a2 * bp[l];
                        x3[l] += a3 * bp[l];
                    }
                }
                c[r0..r0 + 16].copy_from_slice(&x0);
                c[r1..r1 + 16].copy_from_slice(&x1);
                c[r2..r2 + 16].copy_from_slice(&x2);
                c[r3..r3 + 16].copy_from_slice(&x3);
                j += 16;
            }
            if j == j1 {
                i += 4;
                continue;
            }
            let (c0, resto) = c[i * n..].split_at_mut(n);
            let (c1, resto) = resto.split_at_mut(n);
            let (c2, resto) = resto.split_at_mut(n);
            let c3 = &mut resto[..n];
            let (c0, c1, c2, c3) = (&mut c0[j..j1], &mut c1[j..j1], &mut c2[j..j1], &mut c3[j..j1]);
            for p in 0..k {
                let bp = &b[p * n + j..p * n + j1];
                let (a0, a1, a2, a3) = (a[i * k + p], a[(i + 1) * k + p], a[(i + 2) * k + p], a[(i + 3) * k + p]);
                for j in 0..bp.len() {
                    let v = bp[j];
                    c0[j] += a0 * v;
                    c1[j] += a1 * v;
                    c2[j] += a2 * v;
                    c3[j] += a3 * v;
                }
            }
            i += 4;
        }
        while i < m {
            let ci = &mut c[i * n + j0..i * n + j1];
            for p in 0..k {
                let av = a[i * k + p];
                let bp = &b[p * n + j0..p * n + j1];
                for (x, y) in ci.iter_mut().zip(bp) {
                    *x += av * y;
                }
            }
            i += 1;
        }
        j0 = j1;
    }
}

/// Il blocco 4×16 di mm_nn con le istruzioni SIMD del WebAssembly. `a`: 4 righe da k; `b` parte dalla
/// colonna j (righe da n); `c` parte da r0 (righe da n).
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
unsafe fn blocco_simd(k: usize, n: usize, a: &[f32], b: &[f32], c: &mut [f32]) {
    use core::arch::wasm32::*;
    assert!(a.len() >= 4 * k && b.len() >= (k.max(1) - 1) * n + 16 && c.len() >= 3 * n + 16);
    let pc = c.as_mut_ptr();
    let mut x = [f32x4_splat(0.0); 16];
    for r in 0..4 {
        for q in 0..4 {
            x[r * 4 + q] = v128_load(pc.add(r * n + q * 4) as *const v128);
        }
    }
    let (pa, pb) = (a.as_ptr(), b.as_ptr());
    for p in 0..k {
        let bp = pb.add(p * n);
        let bv = [v128_load(bp as *const v128), v128_load(bp.add(4) as *const v128), v128_load(bp.add(8) as *const v128), v128_load(bp.add(12) as *const v128)];
        for r in 0..4 {
            let av = f32x4_splat(*pa.add(r * k + p));
            for q in 0..4 {
                x[r * 4 + q] = f32x4_add(x[r * 4 + q], f32x4_mul(av, bv[q]));
            }
        }
    }
    for r in 0..4 {
        for q in 0..4 {
            v128_store(pc.add(r * n + q * 4) as *mut v128, x[r * 4 + q]);
        }
    }
}

fn punto(a: &[f32], b: &[f32]) -> f32 {
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    unsafe {
        use core::arch::wasm32::*;
        let n8 = a.len().min(b.len()) / 8 * 8;
        let (pa, pb) = (a.as_ptr(), b.as_ptr());
        let (mut s0, mut s1) = (f32x4_splat(0.0), f32x4_splat(0.0));
        let mut i = 0;
        while i < n8 {
            s0 = f32x4_add(s0, f32x4_mul(v128_load(pa.add(i) as *const v128), v128_load(pb.add(i) as *const v128)));
            s1 = f32x4_add(s1, f32x4_mul(v128_load(pa.add(i + 4) as *const v128), v128_load(pb.add(i + 4) as *const v128)));
            i += 8;
        }
        let mut s = [0f32; 8];
        v128_store(s.as_mut_ptr() as *mut v128, s0);
        v128_store(s.as_mut_ptr().add(4) as *mut v128, s1);
        let mut t: f32 = s.iter().sum();
        for (x, y) in a[n8..].iter().zip(&b[n8..]) {
            t += x * y;
        }
        return t;
    }
    #[allow(unreachable_code)]
    let mut s = [0f32; 8];
    let ca = a.chunks_exact(8);
    let cb = b.chunks_exact(8);
    let (ra, rb) = (ca.remainder(), cb.remainder());
    for (x, y) in ca.zip(cb) {
        for l in 0..8 {
            s[l] += x[l] * y[l];
        }
    }
    let mut t: f32 = s.iter().sum();
    for (x, y) in ra.iter().zip(rb) {
        t += x * y;
    }
    t
}

/// c[m×n] += a[m×k] · b[n×k]ᵀ
pub fn mm_nt(m: usize, n: usize, k: usize, a: &[f32], b: &[f32], c: &mut [f32]) {
    for i in 0..m {
        let ai = &a[i * k..(i + 1) * k];
        for j in 0..n {
            c[i * n + j] += punto(ai, &b[j * k..(j + 1) * k]);
        }
    }
}

fn trasponi(a: &[f32], r: usize, c: usize) -> Vec<f32> {
    let mut t = vec![0f32; a.len()];
    for i in 0..r {
        for j in 0..c {
            t[j * r + i] = a[i * c + j];
        }
    }
    t
}

fn im2col(s: &Strato, x: &[f32], h: usize, w: usize, col: &mut Vec<f32>) {
    let hw = h * w;
    let (ph, pw) = (s.kh / 2, s.kw / 2);
    col.clear();
    col.resize(s.cin * s.kh * s.kw * hw, 0.0);
    for ci in 0..s.cin {
        for dy in 0..s.kh {
            for dx in 0..s.kw {
                let r = ((ci * s.kh + dy) * s.kw + dx) * hw;
                for y in 0..h {
                    let sy = y as isize + dy as isize - ph as isize;
                    if sy < 0 || sy >= h as isize {
                        continue;
                    }
                    let src = &x[ci * hw + sy as usize * w..ci * hw + sy as usize * w + w];
                    let dst = &mut col[r + y * w..r + y * w + w];
                    let off = dx as isize - pw as isize;
                    let (x0, x1) = ((-off).max(0) as usize, (w as isize - off).min(w as isize).max(0) as usize);
                    for xx in x0..x1 {
                        dst[xx] = src[(xx as isize + off) as usize];
                    }
                }
            }
        }
    }
}

fn col2im(s: &Strato, col: &[f32], h: usize, w: usize, dx_out: &mut [f32]) {
    let hw = h * w;
    let (ph, pw) = (s.kh / 2, s.kw / 2);
    for ci in 0..s.cin {
        for dy in 0..s.kh {
            for dx in 0..s.kw {
                let r = ((ci * s.kh + dy) * s.kw + dx) * hw;
                for y in 0..h {
                    let sy = y as isize + dy as isize - ph as isize;
                    if sy < 0 || sy >= h as isize {
                        continue;
                    }
                    let off = dx as isize - pw as isize;
                    let (x0, x1) = ((-off).max(0) as usize, (w as isize - off).min(w as isize).max(0) as usize);
                    let base = ci * hw + sy as usize * w;
                    for xx in x0..x1 {
                        dx_out[base + (xx as isize + off) as usize] += col[r + y * w + xx];
                    }
                }
            }
        }
    }
}

/// Uscita della convoluzione (+ ReLU) di uno strato. `col` è memoria di lavoro.
fn conv_avanti(s: &Strato, x: &[f32], h: usize, w: usize, col: &mut Vec<f32>) -> Vec<f32> {
    let hw = h * w;
    let k = s.cin * s.kh * s.kw;
    let mut out = vec![0f32; s.cout * hw];
    for o in 0..s.cout {
        out[o * hw..(o + 1) * hw].iter_mut().for_each(|v| *v = s.b[o]);
    }
    if s.kh == 1 && s.kw == 1 {
        mm_nn(s.cout, hw, k, &s.w, x, &mut out);
    } else {
        im2col(s, x, h, w, col);
        mm_nn(s.cout, hw, k, &s.w, col, &mut out);
    }
    if s.relu {
        out.iter_mut().for_each(|v| *v = v.max(0.0));
    }
    out
}

fn pool_avanti(x: &[f32], c: usize, h: usize, w: usize, ph: usize, pw: usize) -> (Vec<f32>, Vec<u32>, usize, usize) {
    let (nh, nw) = (h / ph, w / pw);
    let mut out = vec![0f32; c * nh * nw];
    let mut arg = vec![0u32; c * nh * nw];
    for ci in 0..c {
        for y in 0..nh {
            for xx in 0..nw {
                let mut best = f32::NEG_INFINITY;
                let mut bi = 0;
                for dy in 0..ph {
                    for dx in 0..pw {
                        let i = ci * h * w + (y * ph + dy) * w + xx * pw + dx;
                        if x[i] > best {
                            best = x[i];
                            bi = i;
                        }
                    }
                }
                let o = ci * nh * nw + y * nw + xx;
                out[o] = best;
                arg[o] = bi as u32;
            }
        }
    }
    (out, arg, nh, nw)
}

/// Memoria della passata in avanti di una LSTM, per direzione: porte già attivate [T][4H]
/// (i, f, g, o), stato della cella [T][H] e uscita [T][H], in ordine di posizione nella riga.
pub struct CacheLstm {
    porte: [Vec<f32>; 2],
    cella: [Vec<f32>; 2],
    usc: [Vec<f32>; 2],
}

fn sigmoide(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// Pesi di una direzione: (Wx [4H×I], Wh [4H×H], bias [4H]).
fn pesi_dir(s: &Strato, d: usize) -> (&[f32], &[f32], &[f32]) {
    let (i, h) = (s.cin, s.cout / 2);
    let per = 4 * h * (i + h);
    let w = &s.w[d * per..(d + 1) * per];
    (&w[..4 * h * i], &w[4 * h * i..], &s.b[d * 4 * h..(d + 1) * 4 * h])
}

/// LSTM bidirezionale su x [I][T]: uscita [2H][T] (prima le H della direzione da sinistra).
fn lstm_avanti(s: &Strato, x: &[f32], t: usize) -> (Vec<f32>, CacheLstm) {
    let (ni, h) = (s.cin, s.cout / 2);
    let g4 = 4 * h;
    let mut y = vec![0f32; 2 * h * t];
    let mut cache = CacheLstm { porte: [Vec::new(), Vec::new()], cella: [Vec::new(), Vec::new()], usc: [Vec::new(), Vec::new()] };
    for d in 0..2 {
        let (wx, wh, b) = pesi_dir(s, d);
        // la parte che dipende solo dall'ingresso, per tutta la riga in un prodotto solo
        let mut pre = vec![0f32; g4 * t];
        mm_nn(g4, t, ni, wx, x, &mut pre);
        let pre = trasponi(&pre, g4, t); // [T][4H]
        let mut porte = vec![0f32; t * g4];
        let mut cella = vec![0f32; t * h];
        let mut usc = vec![0f32; t * h];
        let mut hp = vec![0f32; h];
        let mut cp = vec![0f32; h];
        for passo in 0..t {
            let tt = if d == 0 { passo } else { t - 1 - passo };
            let z = &mut porte[tt * g4..(tt + 1) * g4];
            for j in 0..g4 {
                z[j] = pre[tt * g4 + j] + b[j] + punto(&wh[j * h..(j + 1) * h], &hp);
            }
            for k in 0..h {
                let (i, f, g, o) = (sigmoide(z[k]), sigmoide(z[h + k]), z[2 * h + k].tanh(), sigmoide(z[3 * h + k]));
                z[k] = i;
                z[h + k] = f;
                z[2 * h + k] = g;
                z[3 * h + k] = o;
                let c = f * cp[k] + i * g;
                cp[k] = c;
                hp[k] = o * c.tanh();
            }
            cella[tt * h..(tt + 1) * h].copy_from_slice(&cp);
            usc[tt * h..(tt + 1) * h].copy_from_slice(&hp);
        }
        for tt in 0..t {
            for k in 0..h {
                y[(d * h + k) * t + tt] = usc[tt * h + k];
            }
        }
        cache.porte[d] = porte;
        cache.cella[d] = cella;
        cache.usc[d] = usc;
    }
    (y, cache)
}

/// Indietro nella LSTM: dy [2H][T] → dx [I][T]; somma i gradienti dei pesi in gw, gb.
fn lstm_indietro(s: &Strato, x: &[f32], t: usize, cache: &CacheLstm, dy: &[f32], gw: &mut [f32], gb: &mut [f32]) -> Vec<f32> {
    let (ni, h) = (s.cin, s.cout / 2);
    let g4 = 4 * h;
    let per = g4 * (ni + h);
    let mut dx = vec![0f32; ni * t];
    for d in 0..2 {
        let (wx, wh, _) = pesi_dir(s, d);
        let (porte, cella, usc) = (&cache.porte[d], &cache.cella[d], &cache.usc[d]);
        let mut dz = vec![0f32; g4 * t]; // [4H][T]
        let mut hprec = vec![0f32; h * t]; // [H][T]: uscita del passo prima, per il gradiente di Wh
        let mut dh_dopo = vec![0f32; h];
        let mut dc_dopo = vec![0f32; h];
        let mut dzt = vec![0f32; g4];
        for passo in (0..t).rev() {
            let tt = if d == 0 { passo } else { t - 1 - passo };
            // posizione letta subito prima in questa direzione
            let prima = if d == 0 { tt.checked_sub(1) } else { (tt + 1 < t).then_some(tt + 1) };
            let z = &porte[tt * g4..(tt + 1) * g4];
            for k in 0..h {
                let (i, f, g, o) = (z[k], z[h + k], z[2 * h + k], z[3 * h + k]);
                let c = cella[tt * h + k];
                let cp = prima.map_or(0.0, |p| cella[p * h + k]);
                let tc = c.tanh();
                let dh = dy[(d * h + k) * t + tt] + dh_dopo[k];
                let dc = dh * o * (1.0 - tc * tc) + dc_dopo[k];
                dc_dopo[k] = dc * f;
                dzt[k] = dc * g * i * (1.0 - i);
                dzt[h + k] = dc * cp * f * (1.0 - f);
                dzt[2 * h + k] = dc * i * (1.0 - g * g);
                dzt[3 * h + k] = dh * tc * o * (1.0 - o);
                hprec[k * t + tt] = prima.map_or(0.0, |p| usc[p * h + k]);
            }
            for j in 0..g4 {
                dz[j * t + tt] = dzt[j];
            }
            // dh verso il passo prima = Whᵀ · dz
            dh_dopo.iter_mut().for_each(|v| *v = 0.0);
            for j in 0..g4 {
                let a = dzt[j];
                if a != 0.0 {
                    for (v, w) in dh_dopo.iter_mut().zip(&wh[j * h..(j + 1) * h]) {
                        *v += a * w;
                    }
                }
            }
        }
        let gwd = &mut gw[d * per..(d + 1) * per];
        let (gwx, gwh) = gwd.split_at_mut(g4 * ni);
        mm_nt(g4, ni, t, &dz, x, gwx);
        mm_nt(g4, h, t, &dz, &hprec, gwh);
        for j in 0..g4 {
            gb[d * g4 + j] += dz[j * t..(j + 1) * t].iter().sum::<f32>();
        }
        let wxt = trasponi(wx, g4, ni);
        mm_nn(ni, t, g4, &wxt, &dz, &mut dx);
    }
    dx
}

/// [C][H][T] letto come [C·H][1][T] quando lo strato vuole C·H canali; dopo lo strato i canali sono cout.
fn rimodella(s: &Strato, canali: &mut usize, h: &mut usize) -> bool {
    if s.cin != *canali {
        if *canali * *h != s.cin {
            return false;
        }
        *h = 1;
    }
    if s.lstm && *h != 1 {
        return false;
    }
    *canali = s.cout;
    true
}

pub struct Gradienti {
    pub w: Vec<Vec<f32>>,
    pub b: Vec<Vec<f32>>,
}

impl Gradienti {
    pub fn nuovi(r: &Rete) -> Gradienti {
        Gradienti { w: r.strati.iter().map(|s| vec![0.0; s.w.len()]).collect(), b: r.strati.iter().map(|s| vec![0.0; s.b.len()]).collect() }
    }
    pub fn azzera(&mut self) {
        self.w.iter_mut().chain(self.b.iter_mut()).for_each(|v| v.iter_mut().for_each(|x| *x = 0.0));
    }
    pub fn somma(&mut self, altro: &Gradienti) {
        for (a, b) in self.w.iter_mut().zip(&altro.w).chain(self.b.iter_mut().zip(&altro.b)) {
            a.iter_mut().zip(b).for_each(|(x, y)| *x += y);
        }
    }
}

/// Uscita della rete: log-probabilità [T][classi].
pub fn avanti(r: &Rete, img: &[f32], h: usize, w: usize) -> (Vec<f32>, usize) {
    let mut col = Vec::new();
    let mut x = img.to_vec();
    let (mut h, mut w) = (h, w);
    let mut canali = 1;
    for s in &r.strati {
        if w == 0 || h == 0 || !rimodella(s, &mut canali, &mut h) {
            return (Vec::new(), 0);
        }
        if s.lstm {
            x = lstm_avanti(s, &x, w).0;
            continue;
        }
        let y = conv_avanti(s, &x, h, w, &mut col);
        if s.ph > 1 || s.pw > 1 {
            let (p, _, nh, nw) = pool_avanti(&y, s.cout, h, w, s.ph, s.pw);
            x = p;
            h = nh;
            w = nw;
        } else {
            x = y;
        }
    }
    let k = r.classi();
    let t = w * h; // h è 1 alla fine
    let mut lp = vec![0f32; t * k];
    for ti in 0..t {
        let mut m = f32::NEG_INFINITY;
        for c in 0..k {
            m = m.max(x[c * t + ti]);
        }
        let mut s = 0.0;
        for c in 0..k {
            s += (x[c * t + ti] - m).exp();
        }
        let ls = m + s.ln();
        for c in 0..k {
            lp[ti * k + c] = x[c * t + ti] - ls;
        }
    }
    (lp, t)
}

/// Un passo avanti e indietro con la perdita CTC; somma i gradienti in `g`.
/// Restituisce la perdita, o None se la riga è troppo corta per le sue etichette.
pub fn avanti_indietro(r: &Rete, img: &[f32], h: usize, w: usize, etichette: &[usize], g: &mut Gradienti) -> Option<f32> {
    let mut col = Vec::new();
    // per ogni strato: ingresso (x,h,w), uscita conv post-ReLU, argmax del pooling
    let mut ingressi: Vec<(Vec<f32>, usize, usize)> = Vec::with_capacity(r.strati.len());
    let mut uscite: Vec<Vec<f32>> = Vec::with_capacity(r.strati.len());
    let mut argmax: Vec<Option<Vec<u32>>> = Vec::with_capacity(r.strati.len());
    let mut memorie: Vec<Option<CacheLstm>> = Vec::with_capacity(r.strati.len());
    let mut x = img.to_vec();
    let (mut ch, mut cw) = (h, w);
    let mut canali = 1;
    for s in &r.strati {
        if cw == 0 || ch == 0 || !rimodella(s, &mut canali, &mut ch) {
            return None;
        }
        if s.lstm {
            let (y, m) = lstm_avanti(s, &x, cw);
            ingressi.push((std::mem::replace(&mut x, y), ch, cw));
            argmax.push(None);
            uscite.push(Vec::new());
            memorie.push(Some(m));
            continue;
        }
        memorie.push(None);
        let y = conv_avanti(s, &x, ch, cw, &mut col);
        ingressi.push((std::mem::take(&mut x), ch, cw));
        if s.ph > 1 || s.pw > 1 {
            let (p, a, nh, nw) = pool_avanti(&y, s.cout, ch, cw, s.ph, s.pw);
            x = p;
            argmax.push(Some(a));
            ch = nh;
            cw = nw;
        } else {
            x = y.clone();
            argmax.push(None);
        }
        uscite.push(y);
    }
    let k = r.classi();
    let t = cw * ch;
    if t == 0 {
        return None;
    }
    // log-softmax [T][K]
    let mut lp = vec![0f32; t * k];
    for ti in 0..t {
        let mut m = f32::NEG_INFINITY;
        for c in 0..k {
            m = m.max(x[c * t + ti]);
        }
        let mut s = 0.0;
        for c in 0..k {
            s += (x[c * t + ti] - m).exp();
        }
        let ls = m + s.ln();
        for c in 0..k {
            lp[ti * k + c] = x[c * t + ti] - ls;
        }
    }
    let (perdita, gz) = ctc::perdita(&lp, t, k, etichette)?;
    // gradiente rispetto all'uscita dell'ultimo strato, in [K][T]
    let mut d = vec![0f32; k * t];
    for ti in 0..t {
        for c in 0..k {
            d[c * t + ti] = gz[ti * k + c];
        }
    }
    for li in (0..r.strati.len()).rev() {
        let s = &r.strati[li];
        let (ref xin, ih, iw) = ingressi[li];
        let hw = ih * iw;
        if let Some(m) = &memorie[li] {
            let (gw, gb) = (&mut g.w[li], &mut g.b[li]);
            d = lstm_indietro(s, xin, iw, m, &d, gw, gb);
            continue;
        }
        // indietro nel pooling
        let mut dy = match &argmax[li] {
            Some(a) => {
                let mut dy = vec![0f32; s.cout * hw];
                for (o, &i) in a.iter().enumerate() {
                    dy[i as usize] += d[o];
                }
                dy
            }
            None => std::mem::take(&mut d),
        };
        if s.relu {
            for (v, y) in dy.iter_mut().zip(&uscite[li]) {
                if *y <= 0.0 {
                    *v = 0.0;
                }
            }
        }
        for o in 0..s.cout {
            g.b[li][o] += dy[o * hw..(o + 1) * hw].iter().sum::<f32>();
        }
        let kk = s.cin * s.kh * s.kw;
        let uno = s.kh == 1 && s.kw == 1;
        if !uno {
            im2col(s, xin, ih, iw, &mut col);
        }
        let colref: &[f32] = if uno { xin } else { &col };
        mm_nt(s.cout, kk, hw, &dy, colref, &mut g.w[li]);
        if li > 0 {
            let wt = trasponi(&s.w, s.cout, kk);
            let mut dcol = vec![0f32; kk * hw];
            mm_nn(kk, hw, s.cout, &wt, &dy, &mut dcol);
            if uno {
                d = dcol;
            } else {
                let mut dx = vec![0f32; s.cin * hw];
                col2im(s, &dcol, ih, iw, &mut dx);
                d = dx;
            }
        }
    }
    Some(perdita)
}

/// Adam con taglio della norma del gradiente.
pub struct Adam {
    pub m: Gradienti,
    pub v: Gradienti,
    pub t: u64,
}

impl Adam {
    pub fn nuovo(r: &Rete) -> Adam {
        Adam { m: Gradienti::nuovi(r), v: Gradienti::nuovi(r), t: 0 }
    }

    /// Dopo `Rete::allarga`: stato a zero per le righe nuove dell'ultimo strato.
    pub fn allarga(&mut self, r: &Rete) {
        let li = r.strati.len() - 1;
        for g in [&mut self.m, &mut self.v] {
            g.w[li].resize(r.strati[li].w.len(), 0.0);
            g.b[li].resize(r.strati[li].b.len(), 0.0);
        }
    }

    pub fn passo(&mut self, r: &mut Rete, g: &Gradienti, lr: f32, norma_max: f32) -> f32 {
        let norma: f32 = g.w.iter().chain(&g.b).flat_map(|v| v.iter()).map(|x| x * x).sum::<f32>().sqrt();
        let scala = if norma > norma_max { norma_max / norma } else { 1.0 };
        self.t += 1;
        let (b1, b2, eps) = (0.9f32, 0.999f32, 1e-8f32);
        let c1 = 1.0 - b1.powi(self.t as i32);
        let c2 = 1.0 - b2.powi(self.t as i32);
        for (li, s) in r.strati.iter_mut().enumerate() {
            for (p, (gv, (m, v))) in [(&mut s.w, (&g.w[li], (&mut self.m.w[li], &mut self.v.w[li]))), (&mut s.b, (&g.b[li], (&mut self.m.b[li], &mut self.v.b[li])))] {
                for i in 0..p.len() {
                    let gi = gv[i] * scala;
                    m[i] = b1 * m[i] + (1.0 - b1) * gi;
                    v[i] = b2 * v[i] + (1.0 - b2) * gi * gi;
                    p[i] -= lr * (m[i] / c1) / ((v[i] / c2).sqrt() + eps);
                }
            }
        }
        norma
    }

    pub fn salva(&self, percorso: &std::path::Path) -> std::io::Result<()> {
        let tmp = percorso.with_extension("tmp");
        {
            let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
            f.write_all(b"RTIYCADM")?;
            f.write_all(&self.t.to_le_bytes())?;
            for v in self.m.w.iter().chain(&self.m.b).chain(&self.v.w).chain(&self.v.b) {
                for x in v {
                    f.write_all(&x.to_le_bytes())?;
                }
            }
            f.flush()?;
        }
        std::fs::rename(&tmp, percorso)
    }

    pub fn carica(r: &Rete, percorso: &std::path::Path) -> Option<Adam> {
        let d = std::fs::read(percorso).ok()?;
        if d.len() < 16 || &d[..8] != b"RTIYCADM" {
            return None;
        }
        let mut a = Adam::nuovo(r);
        a.t = u64::from_le_bytes(d[8..16].try_into().ok()?);
        let mut p = 16;
        for v in a.m.w.iter_mut().chain(a.m.b.iter_mut()).chain(a.v.w.iter_mut()).chain(a.v.b.iter_mut()) {
            for x in v.iter_mut() {
                *x = f32::from_le_bytes(d.get(p..p + 4)?.try_into().ok()?);
                p += 4;
            }
        }
        (p == d.len()).then_some(a)
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    fn rete_piccola() -> Rete {
        let forme = vec![(1, 3, 3, 3, true, 2, 2, false), (3, 4, 3, 3, true, 2, 1, false), (8, 6, 1, 3, true, 1, 1, false), (6, 5, 1, 1, false, 1, 1, false)];
        Rete::nuova(vec!['a', 'b', 'c', 'd'], &forme, 3)
    }

    /// Convoluzioni, due LSTM bidirezionali (H = 3), uscita: come la rete vera, in piccolo.
    fn rete_lstm() -> Rete {
        let forme = vec![
            (1, 3, 3, 3, true, 2, 2, false),
            (3, 4, 3, 3, true, 2, 1, false),
            (8, 6, 1, 1, false, 1, 1, true),
            (6, 6, 1, 1, false, 1, 1, true),
            (6, 5, 1, 1, false, 1, 1, false),
        ];
        Rete::nuova(vec!['a', 'b', 'c', 'd'], &forme, 5)
    }

    /// Confronta il gradiente calcolato con quello numerico, su pesi scelti di ogni strato.
    fn controlla_gradiente(r: &Rete, pesi: &[(usize, Vec<usize>)], bias: &[(usize, Vec<usize>)]) -> usize {
        let (h, w) = (8, 24);
        let mut c = Caso::new(9);
        let img: Vec<f32> = (0..h * w).map(|_| c.f()).collect();
        let et = vec![1, 2, 2];
        let mut g = Gradienti::nuovi(r);
        avanti_indietro(r, &img, h, w, &et, &mut g).unwrap();
        let perdita = |r: &Rete| {
            let mut gg = Gradienti::nuovi(r);
            avanti_indietro(r, &img, h, w, &et, &mut gg).unwrap() as f64
        };
        let mut n = 0;
        for (sono_bias, elenco) in [(false, pesi), (true, bias)] {
            for (li, indici) in elenco {
                for &i in indici {
                    let eps = 1e-2f32;
                    let (mut rp, mut rm) = (r.clone(), r.clone());
                    if sono_bias {
                        rp.strati[*li].b[i] += eps;
                        rm.strati[*li].b[i] -= eps;
                    } else {
                        rp.strati[*li].w[i] += eps;
                        rm.strati[*li].w[i] -= eps;
                    }
                    let num = (perdita(&rp) - perdita(&rm)) / (2.0 * eps as f64);
                    let an = if sono_bias { g.b[*li][i] } else { g.w[*li][i] } as f64;
                    // l'errore di arrotondamento della perdita in f32, diviso per 2·eps, vale circa 2e-4
                    let err = ((num - an).abs() - 2e-4).max(0.0) / (num.abs() + an.abs()).max(1e-3);
                    if std::env::var("RTIYC_STAMPA").is_ok() {
                        eprintln!("strato {li} bias={sono_bias} {i}: {num:.6} {an:.6}");
                    }
                    assert!(err < 0.05, "strato {li} {} {i}: numerico {num} analitico {an}", if sono_bias { "bias" } else { "peso" });
                    n += 1;
                }
            }
        }
        n
    }

    #[test]
    fn gradiente_lstm() {
        let r = rete_lstm();
        // strato 2: I = 8, H = 3 → per direzione Wx 12×8 = 96 pesi, poi Wh 12×3 = 36; seconda direzione da 132
        // strato 3: I = 6 → Wx 72, Wh 36, seconda direzione da 108
        let pesi = vec![
            (0, vec![0, 5, 11, 20]),
            (1, vec![0, 7, 50, 100]),
            (2, vec![0, 13, 50, 95, 96, 100, 110, 131, 132, 180, 228, 235, 263]),
            (3, vec![0, 40, 71, 72, 80, 107, 108, 150, 180, 200, 215]),
            (4, vec![0, 9, 17, 29]),
        ];
        let bias = vec![(1, vec![0, 3]), (2, vec![0, 4, 7, 10, 12, 16, 19, 23]), (3, vec![1, 5, 8, 11, 13, 17, 21]), (4, vec![0, 2])];
        assert!(controlla_gradiente(&r, &pesi, &bias) > 50);
    }

    #[test]
    fn lstm_impara_una_riga() {
        let mut r = rete_lstm();
        let (h, w) = (8, 32);
        let mut c = Caso::new(4);
        let img: Vec<f32> = (0..h * w).map(|_| c.f()).collect();
        let et = vec![1, 3, 2, 3];
        let mut adam = Adam::nuovo(&r);
        let mut g = Gradienti::nuovi(&r);
        let p0 = avanti_indietro(&r, &img, h, w, &et, &mut g).unwrap();
        let mut p = p0;
        for _ in 0..400 {
            g.azzera();
            p = avanti_indietro(&r, &img, h, w, &et, &mut g).unwrap();
            adam.passo(&mut r, &g, 1e-2, 5.0);
        }
        assert!(p < p0 * 0.2, "perdita da {p0} a {p}");
        let (lp, t) = avanti(&r, &img, h, w);
        assert_eq!(ctc::decodifica(&lp, t, r.classi()).0, et);
    }

    #[test]
    fn lstm_salva_ricarica_e_parte_dalle_convoluzioni() {
        let r = rete_lstm();
        let dir = std::env::temp_dir().join(format!("rtiyc-lstm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("m.bin");
        r.salva(&p).unwrap();
        assert_eq!(&std::fs::read(&p).unwrap()[..8], b"RTIYC002");
        let q = Rete::carica(&p).unwrap();
        assert!(q.ha_forma(&r.forme()));
        assert_eq!(q.strati[2].w, r.strati[2].w);
        assert_eq!(q.strati[3].b, r.strati[3].b);
        let img: Vec<f32> = (0..8 * 24).map(|i| ((i * 31) % 17) as f32 / 17.0).collect();
        assert_eq!(avanti(&r, &img, 8, 24).0, avanti(&q, &img, 8, 24).0);
        // una rete solo convoluzionale resta nel formato vecchio
        rete_piccola().salva(&p).unwrap();
        assert_eq!(&std::fs::read(&p).unwrap()[..8], b"RTIYC001");
        // il modello pubblicato porta la sua versione (RTIYC003) e pesi identici
        let mut v = r.clone();
        v.versione = "0.1.0".into();
        v.salva(&p).unwrap();
        assert_eq!(&std::fs::read(&p).unwrap()[..8], b"RTIYC003");
        let q = Rete::carica(&p).unwrap();
        assert_eq!(q.versione, "0.1.0");
        assert_eq!(q.passo, r.passo);
        assert_eq!(avanti(&r, &img, 8, 24).0, avanti(&q, &img, 8, 24).0);
        // partenza dalle convoluzioni di un modello vecchio: si copiano solo gli strati uguali
        let vecchia = rete_piccola();
        let mut nuova = rete_lstm();
        assert_eq!(nuova.copia_strati(&vecchia), 2);
        assert_eq!(nuova.strati[1].w, vecchia.strati[1].w);
        assert!(!nuova.ha_forma(&vecchia.forme()));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn gradiente_numerico() {
        let r = rete_piccola();
        let (h, w) = (8, 24);
        let mut c = Caso::new(9);
        let img: Vec<f32> = (0..h * w).map(|_| c.f()).collect();
        let et = vec![1, 2, 2];
        let mut g = Gradienti::nuovi(&r);
        avanti_indietro(&r, &img, h, w, &et, &mut g).unwrap();
        let perdita = |r: &Rete| {
            let mut gg = Gradienti::nuovi(r);
            avanti_indietro(r, &img, h, w, &et, &mut gg).unwrap() as f64
        };
        let mut controllati = 0;
        for li in 0..r.strati.len() {
            for &i in &[0usize, 5, 11] {
                if i >= r.strati[li].w.len() {
                    continue;
                }
                let eps = 1e-2f32;
                let mut rp = r.clone();
                rp.strati[li].w[i] += eps;
                let mut rm = r.clone();
                rm.strati[li].w[i] -= eps;
                let num = (perdita(&rp) - perdita(&rm)) / (2.0 * eps as f64);
                let an = g.w[li][i] as f64;
                let err = (num - an).abs() / (num.abs() + an.abs()).max(1e-3);
                assert!(err < 0.05, "strato {li} peso {i}: numerico {num} analitico {an}");
                controllati += 1;
            }
            let eps = 1e-2f32;
            let mut rp = r.clone();
            rp.strati[li].b[0] += eps;
            let mut rm = r.clone();
            rm.strati[li].b[0] -= eps;
            let num = (perdita(&rp) - perdita(&rm)) / (2.0 * eps as f64);
            let an = g.b[li][0] as f64;
            assert!((num - an).abs() / (num.abs() + an.abs()).max(1e-3) < 0.05, "strato {li} bias: {num} vs {an}");
        }
        assert!(controllati >= 8);
    }

    #[test]
    fn impara_una_riga() {
        // la perdita su un solo esempio deve scendere molto: prova che tutto il giro funziona
        let mut r = rete_piccola();
        let (h, w) = (8, 32);
        let mut c = Caso::new(4);
        let img: Vec<f32> = (0..h * w).map(|_| c.f()).collect();
        let et = vec![1, 3, 2];
        let mut adam = Adam::nuovo(&r);
        let mut g = Gradienti::nuovi(&r);
        let p0 = avanti_indietro(&r, &img, h, w, &et, &mut g).unwrap();
        let mut p = p0;
        for _ in 0..300 {
            g.azzera();
            p = avanti_indietro(&r, &img, h, w, &et, &mut g).unwrap();
            adam.passo(&mut r, &g, 3e-3, 5.0);
        }
        assert!(p < p0 * 0.2, "perdita da {p0} a {p}");
        let (lp, t) = avanti(&r, &img, h, w);
        assert_eq!(ctc::decodifica(&lp, t, r.classi()).0, et);
    }

    #[test]
    fn salva_e_ricarica() {
        let r = rete_piccola();
        let dir = std::env::temp_dir().join(format!("rtiyc-prova-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("m.bin");
        r.salva(&p).unwrap();
        let q = Rete::carica(&p).unwrap();
        assert_eq!(q.caratteri, r.caratteri);
        assert_eq!(q.strati[1].w, r.strati[1].w);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn prodotti() {
        let mut c = Caso::new(1);
        let (m, n, k) = (7, 13, 5);
        let a: Vec<f32> = (0..m * k).map(|_| c.f()).collect();
        let b: Vec<f32> = (0..k * n).map(|_| c.f()).collect();
        let mut c1 = vec![0f32; m * n];
        mm_nn(m, n, k, &a, &b, &mut c1);
        let bt = trasponi(&b, k, n);
        let mut c2 = vec![0f32; m * n];
        mm_nt(m, n, k, &a, &bt, &mut c2);
        for i in 0..m * n {
            let mut e = 0.0;
            for p in 0..k {
                e += a[(i / n) * k + p] * b[p * n + i % n];
            }
            assert!((c1[i] - e).abs() < 1e-4 && (c2[i] - e).abs() < 1e-4);
        }
    }

    #[test]
    fn allarga_non_cambia_le_vecchie() {
        let car: Vec<char> = "abc".chars().collect();
        let r = Rete::nuova(car.clone(), &architettura(4), 3);
        let mut a = Adam::nuovo(&r);
        let mut r2 = r.clone();
        r2.allarga(&['x', 'y'], 9);
        a.allarga(&r2);
        assert_eq!(r2.classi(), 6);
        assert_eq!(r2.strati.last().unwrap().w.len(), 6 * 2 * H_LSTM);
        assert_eq!(a.m.w.last().unwrap().len(), r2.strati.last().unwrap().w.len());
        let img: Vec<f32> = (0..32 * 64).map(|i| ((i * 7919) % 13) as f32 / 13.0).collect();
        let (lp1, t1) = avanti(&r, &img, 32, 64);
        let (lp2, t2) = avanti(&r2, &img, 32, 64);
        assert_eq!(t1, t2);
        // le classi vecchie restano quasi uguali (le nuove pesano pochissimo nel softmax)
        for f in 0..t1 {
            for c in 0..4 {
                assert!((lp1[f * 4 + c] - lp2[f * 6 + c]).abs() < 0.05, "frame {f} classe {c}");
            }
        }
        // dopo un salvataggio Adam si ricarica con la rete allargata
        let dir = std::env::temp_dir().join(format!("rtiyc-allarga-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        a.salva(&dir.join("a.adam")).unwrap();
        assert!(Adam::carica(&r2, &dir.join("a.adam")).is_some());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn mm_nn_uguale_al_calcolo_semplice() {
        let mut c = Caso::new(7);
        for &(m, n, k) in &[(5, 37, 9), (8, 600, 33), (4, 16, 1), (3, 5, 2), (9, 1030, 70)] {
            let a: Vec<f32> = (0..m * k).map(|_| c.gauss()).collect();
            let b: Vec<f32> = (0..k * n).map(|_| c.gauss()).collect();
            let c0: Vec<f32> = (0..m * n).map(|_| c.gauss()).collect();
            let mut atteso = c0.clone();
            for i in 0..m {
                for j in 0..n {
                    for p in 0..k {
                        atteso[i * n + j] += a[i * k + p] * b[p * n + j];
                    }
                }
            }
            let mut got = c0.clone();
            mm_nn(m, n, k, &a, &b, &mut got);
            assert_eq!(got, atteso, "{m}×{n}×{k}");
        }
    }
}
