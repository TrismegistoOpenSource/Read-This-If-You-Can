// SPDX-License-Identifier: MIT
//! CTC (Graves 2006): perdita e gradiente rispetto ai logit, decodifica golosa.
//! Classe 0 = vuoto; il carattere i della rete è la classe i+1.

fn somma_log(a: f32, b: f32) -> f32 {
    if a == f32::NEG_INFINITY {
        return b;
    }
    if b == f32::NEG_INFINITY {
        return a;
    }
    let m = a.max(b);
    m + ((a - m).exp() + (b - m).exp()).ln()
}

/// `lp` = log-softmax [T][K]. Restituisce (−log P, gradiente rispetto ai logit [T][K]).
pub fn perdita(lp: &[f32], t: usize, k: usize, et: &[usize]) -> Option<(f32, Vec<f32>)> {
    let l = et.len();
    let s = 2 * l + 1;
    let lab = |i: usize| if i % 2 == 0 { 0 } else { et[i / 2] };
    // frame minimi: uno per etichetta più uno per ogni ripetizione consecutiva
    let rip = et.windows(2).filter(|w| w[0] == w[1]).count();
    if l == 0 || t < l + rip {
        return None;
    }
    let ni = f32::NEG_INFINITY;
    let mut a = vec![ni; t * s];
    let mut b = vec![ni; t * s];
    a[0] = lp[0];
    a[1] = lp[lab(1)];
    for ti in 1..t {
        for si in 0..s {
            let mut v = a[(ti - 1) * s + si];
            if si >= 1 {
                v = somma_log(v, a[(ti - 1) * s + si - 1]);
            }
            if si >= 2 && lab(si) != 0 && lab(si) != lab(si - 2) {
                v = somma_log(v, a[(ti - 1) * s + si - 2]);
            }
            if v != ni {
                a[ti * s + si] = v + lp[ti * k + lab(si)];
            }
        }
    }
    // b esclude l'emissione al frame t
    b[(t - 1) * s + s - 1] = 0.0;
    b[(t - 1) * s + s - 2] = 0.0;
    for ti in (0..t - 1).rev() {
        for si in 0..s {
            let mut v = b[(ti + 1) * s + si] + lp[(ti + 1) * k + lab(si)];
            if si + 1 < s {
                v = somma_log(v, b[(ti + 1) * s + si + 1] + lp[(ti + 1) * k + lab(si + 1)]);
            }
            if si + 2 < s && lab(si + 2) != 0 && lab(si + 2) != lab(si) {
                v = somma_log(v, b[(ti + 1) * s + si + 2] + lp[(ti + 1) * k + lab(si + 2)]);
            }
            b[ti * s + si] = v;
        }
    }
    let logp = somma_log(a[(t - 1) * s + s - 1], a[(t - 1) * s + s - 2]);
    if !logp.is_finite() {
        return None;
    }
    let mut g = vec![0f32; t * k];
    let mut post = vec![ni; k];
    for ti in 0..t {
        post.iter_mut().for_each(|v| *v = ni);
        for si in 0..s {
            let c = lab(si);
            post[c] = somma_log(post[c], a[ti * s + si] + b[ti * s + si]);
        }
        for c in 0..k {
            g[ti * k + c] = lp[ti * k + c].exp() - (post[c] - logp).exp();
        }
    }
    Some((-logp, g))
}

/// log P(etichette | lp) con la sola passata in avanti (per confrontare letture diverse).
pub fn log_prob(lp: &[f32], t: usize, k: usize, et: &[usize]) -> Option<f32> {
    let l = et.len();
    let s = 2 * l + 1;
    let rip = et.windows(2).filter(|w| w[0] == w[1]).count();
    if l == 0 || t < l + rip {
        return None;
    }
    let lab = |i: usize| if i % 2 == 0 { 0 } else { et[i / 2] };
    let ni = f32::NEG_INFINITY;
    let mut a = vec![ni; s];
    let mut n = vec![ni; s];
    a[0] = lp[0];
    a[1] = lp[lab(1)];
    for ti in 1..t {
        for si in 0..s {
            let mut v = a[si];
            if si >= 1 {
                v = somma_log(v, a[si - 1]);
            }
            if si >= 2 && lab(si) != 0 && lab(si) != lab(si - 2) {
                v = somma_log(v, a[si - 2]);
            }
            n[si] = if v == ni { ni } else { v + lp[ti * k + lab(si)] };
        }
        std::mem::swap(&mut a, &mut n);
    }
    let r = somma_log(a[s - 1], a[s - 2]);
    r.is_finite().then_some(r)
}

/// Decodifica golosa: (classi, frame di ogni classe, probabilità di ogni classe).
pub fn decodifica(lp: &[f32], t: usize, k: usize) -> (Vec<usize>, Vec<usize>, Vec<f32>) {
    let mut out = Vec::new();
    let mut frame = Vec::new();
    let mut prob = Vec::new();
    let mut prec = 0usize;
    for ti in 0..t {
        let r = &lp[ti * k..(ti + 1) * k];
        let (mut best, mut bv) = (0, f32::NEG_INFINITY);
        for (c, &v) in r.iter().enumerate() {
            if v > bv {
                bv = v;
                best = c;
            }
        }
        if best != 0 && best != prec {
            out.push(best);
            frame.push(ti);
            prob.push(bv.exp());
        }
        prec = best;
    }
    (out, frame, prob)
}

/// Distanza di modifica (Levenshtein).
pub fn distanza<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    let mut p: Vec<usize> = (0..=b.len()).collect();
    let mut c = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        c[0] = i;
        for j in 1..=b.len() {
            c[j] = (p[j] + 1).min(c[j - 1] + 1).min(p[j - 1] + (a[i - 1] != b[j - 1]) as usize);
        }
        std::mem::swap(&mut p, &mut c);
    }
    p[b.len()]
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn uniforme() {
        // con probabilità uniformi e T=2, etichetta [1]: cammini validi = (1,1),(0,1),(1,0) su K=2 → P = 3/4
        let lp = vec![(0.5f32).ln(); 4];
        let (l, g) = perdita(&lp, 2, 2, &[1]).unwrap();
        assert!((l - (-(0.75f32).ln())).abs() < 1e-5);
        // ogni riga del gradiente somma a zero
        assert!((g[0] + g[1]).abs() < 1e-5 && (g[2] + g[3]).abs() < 1e-5);
    }

    #[test]
    fn log_prob_uguale_a_perdita() {
        let lp: Vec<f32> = [0.2f32, 0.5, 0.3, 0.6, 0.1, 0.3, 0.1, 0.1, 0.8].iter().map(|v| v.ln()).collect();
        let (l, _) = perdita(&lp, 3, 3, &[1, 2]).unwrap();
        assert!((log_prob(&lp, 3, 3, &[1, 2]).unwrap() + l).abs() < 1e-5);
    }

    #[test]
    fn troppo_corta() {
        let lp = vec![(0.5f32).ln(); 4];
        assert!(perdita(&lp, 2, 2, &[1, 1]).is_none());
    }

    #[test]
    fn lev() {
        assert_eq!(distanza(b"gatto", b"gattino"), 2);
        assert_eq!(distanza::<u8>(b"", b"abc"), 3);
    }
}
