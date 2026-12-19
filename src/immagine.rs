// SPDX-License-Identifier: MIT
//! Operazioni sulle immagini in grigio f32 (0 = nero, 1 = bianco).
//! `prepara_riga` è LA stessa per addestramento e lettura: se cambia, il modello va riaddestrato.

pub const ALTEZZA: usize = 32;
pub const LARGHEZZA_MAX: usize = 1600;

/// Ridimensionamento separabile: media d'area quando si rimpicciolisce, lineare quando si ingrandisce.
pub fn ridimensiona(src: &[f32], w: usize, h: usize, nw: usize, nh: usize) -> Vec<f32> {
    let nw = nw.max(1);
    let nh = nh.max(1);
    let mut tmp = vec![0f32; nw * h];
    let mut riga_in = vec![0f32; w];
    let mut riga_out = vec![0f32; nw];
    for y in 0..h {
        riga_in.copy_from_slice(&src[y * w..(y + 1) * w]);
        ricampiona(&riga_in, &mut riga_out);
        tmp[y * nw..(y + 1) * nw].copy_from_slice(&riga_out);
    }
    let mut out = vec![0f32; nw * nh];
    let mut col_in = vec![0f32; h];
    let mut col_out = vec![0f32; nh];
    for x in 0..nw {
        for y in 0..h {
            col_in[y] = tmp[y * nw + x];
        }
        ricampiona(&col_in, &mut col_out);
        for y in 0..nh {
            out[y * nw + x] = col_out[y];
        }
    }
    out
}

fn ricampiona(a: &[f32], b: &mut [f32]) {
    let n = a.len();
    let m = b.len();
    if n == 0 {
        b.iter_mut().for_each(|v| *v = 1.0);
        return;
    }
    let r = n as f32 / m as f32;
    if m < n {
        for (i, v) in b.iter_mut().enumerate() {
            let s0 = i as f32 * r;
            let s1 = s0 + r;
            let mut acc = 0.0;
            let mut j = s0.floor() as usize;
            while (j as f32) < s1 && j < n {
                let lo = s0.max(j as f32);
                let hi = s1.min(j as f32 + 1.0);
                acc += a[j] * (hi - lo);
                j += 1;
            }
            *v = acc / r;
        }
    } else {
        for (i, v) in b.iter_mut().enumerate() {
            let s = ((i as f32 + 0.5) * r - 0.5).clamp(0.0, (n - 1) as f32);
            let j = s.floor() as usize;
            let t = s - j as f32;
            let k = (j + 1).min(n - 1);
            *v = a[j] * (1.0 - t) + a[k] * t;
        }
    }
}

/// Riga ritagliata → ingresso della rete: inchiostro = 1, carta = 0, alta ALTEZZA.
/// Capisce da sola se il testo è scuro su chiaro o chiaro su scuro (temi scuri).
pub fn prepara_riga(img: &[f32], w: usize, h: usize) -> (Vec<f32>, usize) {
    let mut ist = [0u32; 256];
    for &v in img {
        ist[(v.clamp(0.0, 1.0) * 255.0) as usize] += 1;
    }
    let tot = img.len().max(1) as u32;
    let perc = |p: f32| -> f32 {
        let soglia = (tot as f32 * p) as u32;
        let mut acc = 0;
        for (i, &c) in ist.iter().enumerate() {
            acc += c;
            if acc > soglia {
                return i as f32 / 255.0;
            }
        }
        1.0
    };
    let mut lo = perc(0.02);
    let mut hi = perc(0.98);
    let med = perc(0.5);
    // pochissimo inchiostro (meno del 2% dei punti): i percentili vedono solo carta; si usano gli estremi
    if hi - lo < 0.05 {
        lo = img.iter().fold(1.0f32, |a, &v| a.min(v.clamp(0.0, 1.0)));
        hi = img.iter().fold(0.0f32, |a, &v| a.max(v.clamp(0.0, 1.0)));
    }
    if hi - lo < 0.05 {
        hi = lo + 0.05;
    }
    let inchiostro_scuro = (med - lo) >= (hi - med);
    let k = 1.0 / (hi - lo);
    let norm: Vec<f32> = img
        .iter()
        .map(|&v| {
            let t = if inchiostro_scuro { (hi - v) * k } else { (v - lo) * k };
            t.clamp(0.0, 1.0)
        })
        .collect();
    let nw = ((w as f32 * ALTEZZA as f32 / h.max(1) as f32).round() as usize).clamp(8, LARGHEZZA_MAX);
    (ridimensiona(&norm, w, h, nw, ALTEZZA), nw)
}

/// Sfocatura gaussiana separabile, sul posto.
pub fn sfoca(img: &mut [f32], w: usize, h: usize, sigma: f32) {
    if sigma < 0.1 {
        return;
    }
    let r = (sigma * 2.5).ceil() as isize;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let s: f32 = k.iter().sum();
    let k: Vec<f32> = k.iter().map(|v| v / s).collect();
    let mut tmp = vec![0f32; img.len()];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (i, kv) in k.iter().enumerate() {
                let xx = (x as isize + i as isize - r).clamp(0, w as isize - 1) as usize;
                acc += img[y * w + xx] * kv;
            }
            tmp[y * w + x] = acc;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (i, kv) in k.iter().enumerate() {
                let yy = (y as isize + i as isize - r).clamp(0, h as isize - 1) as usize;
                acc += tmp[yy * w + x] * kv;
            }
            img[y * w + x] = acc;
        }
    }
}

#[cfg(test)]
mod prove {
    #[test]
    fn poco_inchiostro_non_sparisce() {
        // riga larga con l'1% di punti d'inchiostro: prima usciva tutta bianca
        let (w, h) = (400, 40);
        let mut img = vec![0.62f32; w * h];
        for i in (0..w * h).step_by(100) {
            img[i] = 0.26;
        }
        let (inp, _) = prepara_riga(&img, w, h);
        assert!(inp.iter().cloned().fold(0.0f32, f32::max) > 0.3);
        // pagina vuota: resta vuota
        let (vuota, _) = prepara_riga(&vec![0.8f32; w * h], w, h);
        assert!(vuota.iter().all(|&v| v < 0.05));
    }

    use super::*;

    #[test]
    fn ridimensiona_conserva_media() {
        let src: Vec<f32> = (0..100 * 40).map(|i| (i % 7) as f32 / 7.0).collect();
        let m0: f32 = src.iter().sum::<f32>() / src.len() as f32;
        let r = ridimensiona(&src, 100, 40, 37, 13);
        let m1: f32 = r.iter().sum::<f32>() / r.len() as f32;
        assert!((m0 - m1).abs() < 0.02);
    }

    #[test]
    fn polarita() {
        // testo nero su bianco e bianco su nero danno lo stesso ingresso
        let mut a = vec![1.0f32; 64 * 32];
        for x in 10..20 {
            for y in 8..24 {
                a[y * 64 + x] = 0.0;
            }
        }
        let b: Vec<f32> = a.iter().map(|v| 1.0 - v).collect();
        let (pa, _) = prepara_riga(&a, 64, 32);
        let (pb, _) = prepara_riga(&b, 64, 32);
        assert!(pa.iter().zip(&pb).all(|(x, y)| (x - y).abs() < 1e-4));
        assert!(pa[16 * 64 + 15] > 0.9 && pa[0] < 0.1);
    }
}
