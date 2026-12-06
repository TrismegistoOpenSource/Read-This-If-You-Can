// SPDX-License-Identifier: MIT
//! Lettore TrueType minimo (solo contorni `glyf`, niente CFF) e disegno dei contorni
//! con copertura antialias. Serve solo a generare righe di addestramento.
//! Ogni lettura è controllata: un font rovinato dà «glifo vuoto», mai un crash.

use std::collections::HashMap;

pub struct Font {
    d: Vec<u8>,
    glyf: usize,
    glyf_fine: usize,
    loca: usize,
    loca_lunga: bool,
    hmtx: usize,
    n_hmetrics: usize,
    n_glifi: usize,
    cmap: usize,
    cmap_formato: u16,
    pub upem: f32,
    pub ascent: f32,
    pub descent: f32,
}

/// Punto del contorno: x, y, sulla curva.
pub type Punto = (f32, f32, bool);

impl Font {
    fn b(&self, o: usize) -> u8 {
        *self.d.get(o).unwrap_or(&0)
    }
    fn u16(&self, o: usize) -> u16 {
        (self.b(o) as u16) << 8 | self.b(o + 1) as u16
    }
    fn i16(&self, o: usize) -> i16 {
        self.u16(o) as i16
    }
    fn u32(&self, o: usize) -> u32 {
        (self.u16(o) as u32) << 16 | self.u16(o + 2) as u32
    }

    pub fn carica(d: Vec<u8>) -> Result<Font, String> {
        let mut f = Font {
            d,
            glyf: 0,
            glyf_fine: 0,
            loca: 0,
            loca_lunga: false,
            hmtx: 0,
            n_hmetrics: 0,
            n_glifi: 0,
            cmap: 0,
            cmap_formato: 0,
            upem: 1000.0,
            ascent: 800.0,
            descent: -200.0,
        };
        if f.d.len() < 12 {
            return Err("file troppo corto".into());
        }
        let ver = f.u32(0);
        if ver != 0x0001_0000 && ver != 0x7472_7565 {
            return Err("non è un TrueType con contorni glyf".into());
        }
        let nt = f.u16(4) as usize;
        let mut tab: HashMap<[u8; 4], (usize, usize)> = HashMap::new();
        for i in 0..nt {
            let r = 12 + 16 * i;
            if r + 16 > f.d.len() {
                return Err("tabella dei contenuti rovinata".into());
            }
            let tag = [f.d[r], f.d[r + 1], f.d[r + 2], f.d[r + 3]];
            let off = f.u32(r + 8) as usize;
            let len = f.u32(r + 12) as usize;
            if off.checked_add(len).map_or(true, |e| e > f.d.len()) {
                continue;
            }
            tab.insert(tag, (off, len));
        }
        let t = |n: &[u8; 4]| tab.get(n).copied().ok_or_else(|| format!("manca la tabella {}", String::from_utf8_lossy(n)));
        let (head, _) = t(b"head")?;
        let (maxp, _) = t(b"maxp")?;
        let (hhea, _) = t(b"hhea")?;
        let (hmtx, _) = t(b"hmtx")?;
        let (loca, _) = t(b"loca")?;
        let (glyf, glen) = t(b"glyf")?;
        let (cmap, _) = t(b"cmap")?;
        f.upem = f.u16(head + 18).max(16) as f32;
        f.loca_lunga = f.i16(head + 50) != 0;
        f.n_glifi = f.u16(maxp + 4) as usize;
        f.ascent = f.i16(hhea + 4) as f32;
        f.descent = f.i16(hhea + 6) as f32;
        if f.ascent <= 0.0 {
            f.ascent = f.upem * 0.8;
        }
        if f.descent >= 0.0 {
            f.descent = -f.upem * 0.2;
        }
        f.n_hmetrics = (f.u16(hhea + 34) as usize).max(1);
        f.hmtx = hmtx;
        f.loca = loca;
        f.glyf = glyf;
        f.glyf_fine = glyf + glen;
        // sottotabella cmap: prima Unicode completo (formato 12), poi BMP (formato 4)
        let n = f.u16(cmap + 2) as usize;
        let mut migliore = (0usize, 0u16, 0);
        for i in 0..n {
            let r = cmap + 4 + 8 * i;
            let (pid, eid) = (f.u16(r), f.u16(r + 2));
            let off = cmap + f.u32(r + 4) as usize;
            let fmt = f.u16(off);
            let punti = match (pid, eid, fmt) {
                (3, 10, 12) | (0, 4, 12) | (0, 6, 12) => 3,
                (3, 1, 4) | (0, 3, 4) | (0, 4, 4) => 2,
                (0, _, 4) => 1,
                _ => 0,
            };
            if punti > migliore.2 {
                migliore = (off, fmt, punti);
            }
        }
        if migliore.2 == 0 {
            return Err("nessuna cmap Unicode".into());
        }
        f.cmap = migliore.0;
        f.cmap_formato = migliore.1;
        Ok(f)
    }

    /// Numero del glifo per un carattere; None se il font non lo ha.
    pub fn glifo(&self, c: char) -> Option<u16> {
        let c = c as u32;
        let s = self.cmap;
        let g = if self.cmap_formato == 12 {
            let n = self.u32(s + 12) as usize;
            let (mut lo, mut hi) = (0usize, n);
            let mut trovato = 0u32;
            while lo < hi {
                let m = (lo + hi) / 2;
                let r = s + 16 + 12 * m;
                let (a, b) = (self.u32(r), self.u32(r + 4));
                if c < a {
                    hi = m;
                } else if c > b {
                    lo = m + 1;
                } else {
                    trovato = self.u32(r + 8) + (c - a);
                    break;
                }
            }
            trovato
        } else {
            if c > 0xFFFF {
                return None;
            }
            let segx2 = self.u16(s + 6) as usize;
            let seg = segx2 / 2;
            let ends = s + 14;
            let starts = ends + segx2 + 2;
            let deltas = starts + segx2;
            let ranges = deltas + segx2;
            let mut g = 0u32;
            for i in 0..seg {
                let end = self.u16(ends + 2 * i) as u32;
                if c <= end {
                    let start = self.u16(starts + 2 * i) as u32;
                    if c < start {
                        break;
                    }
                    let delta = self.u16(deltas + 2 * i) as u32;
                    let ro = self.u16(ranges + 2 * i) as usize;
                    if ro == 0 {
                        g = (c + delta) & 0xFFFF;
                    } else {
                        let addr = ranges + 2 * i + ro + 2 * (c - start) as usize;
                        let v = self.u16(addr) as u32;
                        if v != 0 {
                            g = (v + delta) & 0xFFFF;
                        }
                    }
                    break;
                }
            }
            g
        };
        if g == 0 || g as usize >= self.n_glifi {
            None
        } else {
            Some(g as u16)
        }
    }

    pub fn avanzamento(&self, g: u16) -> f32 {
        let g = (g as usize).min(self.n_hmetrics - 1);
        self.u16(self.hmtx + 4 * g) as f32
    }

    fn posizione(&self, g: u16) -> Option<(usize, usize)> {
        let g = g as usize;
        if g + 1 > self.n_glifi {
            return None;
        }
        let (a, b) = if self.loca_lunga {
            (self.u32(self.loca + 4 * g) as usize, self.u32(self.loca + 4 * g + 4) as usize)
        } else {
            (2 * self.u16(self.loca + 2 * g) as usize, 2 * self.u16(self.loca + 2 * g + 2) as usize)
        };
        if b <= a || self.glyf + b > self.glyf_fine {
            return None;
        }
        Some((self.glyf + a, self.glyf + b))
    }

    /// Contorni del glifo in unità del font, trasformati con m = [a b c d e f]
    /// (x' = a·x + c·y + e, y' = b·x + d·y + f).
    pub fn contorni(&self, g: u16, out: &mut Vec<Vec<Punto>>) {
        self.contorni_m(g, 0, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], out);
    }

    fn contorni_m(&self, g: u16, prof: u32, m: [f32; 6], out: &mut Vec<Vec<Punto>>) {
        let Some((a, fine)) = self.posizione(g) else { return };
        let nc = self.i16(a);
        if nc >= 0 {
            let nc = nc as usize;
            if nc == 0 {
                return;
            }
            let mut ends = Vec::with_capacity(nc);
            for i in 0..nc {
                ends.push(self.u16(a + 10 + 2 * i) as usize);
            }
            let npts = ends[nc - 1] + 1;
            if npts > 20000 {
                return;
            }
            let il = self.u16(a + 10 + 2 * nc) as usize;
            let mut p = a + 12 + 2 * nc + il;
            let mut flags = Vec::with_capacity(npts);
            while flags.len() < npts {
                if p >= fine {
                    return;
                }
                let f = self.b(p);
                p += 1;
                flags.push(f);
                if f & 8 != 0 {
                    let r = self.b(p);
                    p += 1;
                    for _ in 0..r {
                        flags.push(f);
                    }
                }
            }
            flags.truncate(npts);
            let mut xs = Vec::with_capacity(npts);
            let mut v = 0i32;
            for &f in &flags {
                if f & 2 != 0 {
                    let d = self.b(p) as i32;
                    p += 1;
                    v += if f & 16 != 0 { d } else { -d };
                } else if f & 16 == 0 {
                    v += self.i16(p) as i32;
                    p += 2;
                }
                xs.push(v as f32);
            }
            let mut ys = Vec::with_capacity(npts);
            v = 0;
            for &f in &flags {
                if f & 4 != 0 {
                    let d = self.b(p) as i32;
                    p += 1;
                    v += if f & 32 != 0 { d } else { -d };
                } else if f & 32 == 0 {
                    v += self.i16(p) as i32;
                    p += 2;
                }
                ys.push(v as f32);
            }
            let mut inizio = 0usize;
            for &e in &ends {
                if e < inizio || e >= npts {
                    return;
                }
                let c: Vec<Punto> = (inizio..=e)
                    .map(|i| {
                        let (x, y) = (xs[i], ys[i]);
                        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5], flags[i] & 1 != 0)
                    })
                    .collect();
                out.push(c);
                inizio = e + 1;
            }
        } else {
            if prof > 6 {
                return;
            }
            let f2 = |v: i16| v as f32 / 16384.0;
            let mut p = a + 10;
            loop {
                if p + 4 > fine {
                    return;
                }
                let fl = self.u16(p);
                let gi = self.u16(p + 2);
                p += 4;
                let (mut dx, mut dy) = if fl & 1 != 0 {
                    let r = (self.i16(p) as f32, self.i16(p + 2) as f32);
                    p += 4;
                    r
                } else {
                    let r = (self.b(p) as i8 as f32, self.b(p + 1) as i8 as f32);
                    p += 2;
                    r
                };
                if fl & 2 == 0 {
                    // shortcut: l'aggancio per punti non è gestito; componente lasciata dov'è
                    dx = 0.0;
                    dy = 0.0;
                }
                let (mut a0, mut b0, mut c0, mut d0) = (1.0, 0.0, 0.0, 1.0);
                if fl & 8 != 0 {
                    a0 = f2(self.i16(p));
                    d0 = a0;
                    p += 2;
                } else if fl & 0x40 != 0 {
                    a0 = f2(self.i16(p));
                    d0 = f2(self.i16(p + 2));
                    p += 4;
                } else if fl & 0x80 != 0 {
                    a0 = f2(self.i16(p));
                    b0 = f2(self.i16(p + 2));
                    c0 = f2(self.i16(p + 4));
                    d0 = f2(self.i16(p + 6));
                    p += 8;
                }
                let n = [
                    m[0] * a0 + m[2] * b0,
                    m[1] * a0 + m[3] * b0,
                    m[0] * c0 + m[2] * d0,
                    m[1] * c0 + m[3] * d0,
                    m[0] * dx + m[2] * dy + m[4],
                    m[1] * dx + m[3] * dy + m[5],
                ];
                self.contorni_m(gi, prof + 1, n, out);
                if fl & 0x20 == 0 {
                    break;
                }
            }
        }
    }
}

/// Trasforma un contorno quadratico (già in punti immagine) in segmenti [x0,y0,x1,y1].
pub fn appiattisci(c: &[Punto], segs: &mut Vec<[f32; 4]>) {
    let n = c.len();
    if n < 2 {
        return;
    }
    // punti impliciti sulla curva fra due punti di controllo consecutivi
    let mut p: Vec<Punto> = Vec::with_capacity(2 * n);
    for i in 0..n {
        let a = c[i];
        let b = c[(i + 1) % n];
        p.push(a);
        if !a.2 && !b.2 {
            p.push(((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5, true));
        }
    }
    let Some(k) = p.iter().position(|q| q.2) else { return };
    p.rotate_left(k);
    let m = p.len();
    let mut cur = (p[0].0, p[0].1);
    let mut i = 1;
    while i <= m {
        let q = p[i % m];
        if q.2 {
            segs.push([cur.0, cur.1, q.0, q.1]);
            cur = (q.0, q.1);
            i += 1;
        } else {
            let e = p[(i + 1) % m];
            let lung = ((q.0 - cur.0).hypot(q.1 - cur.1) + (e.0 - q.0).hypot(e.1 - q.1)) * 0.5;
            let passi = (lung.ceil() as usize).clamp(1, 16);
            let mut prec = cur;
            for s in 1..=passi {
                let t = s as f32 / passi as f32;
                let u = 1.0 - t;
                let x = u * u * cur.0 + 2.0 * u * t * q.0 + t * t * e.0;
                let y = u * u * cur.1 + 2.0 * u * t * q.1 + t * t * e.1;
                segs.push([prec.0, prec.1, x, y]);
                prec = (x, y);
            }
            cur = (e.0, e.1);
            i += 2;
        }
    }
}

/// Copertura 0..1 dei segmenti chiusi (regola non-zero), 4 sottorighe per riga e
/// copertura orizzontale esatta. `cov` è w*h, si somma a ciò che c'è.
pub fn rasterizza(segs: &[[f32; 4]], w: usize, h: usize, cov: &mut [f32]) {
    const SS: usize = 4;
    // lati orientati: (ymin, ymax, x a ymin, dx/dy, verso)
    let mut lati: Vec<(f32, f32, f32, f32, f32)> = segs
        .iter()
        .filter(|s| (s[1] - s[3]).abs() > 1e-6)
        .map(|s| {
            let (x0, y0, x1, y1, v) = if s[1] < s[3] { (s[0], s[1], s[2], s[3], 1.0) } else { (s[2], s[3], s[0], s[1], -1.0) };
            (y0, y1, x0, (x1 - x0) / (y1 - y0), v)
        })
        .collect();
    lati.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut attivi: Vec<usize> = Vec::new();
    let mut prossimo = 0usize;
    let mut incroci: Vec<(f32, f32)> = Vec::new();
    let mut riga = vec![0f32; w + 1];
    for y in 0..h {
        let yf = y as f32;
        while prossimo < lati.len() && lati[prossimo].0 < yf + 1.0 {
            attivi.push(prossimo);
            prossimo += 1;
        }
        attivi.retain(|&i| lati[i].1 > yf);
        if attivi.is_empty() {
            continue;
        }
        riga.iter_mut().for_each(|v| *v = 0.0);
        for s in 0..SS {
            let sy = yf + (s as f32 + 0.5) / SS as f32;
            incroci.clear();
            for &i in &attivi {
                let l = lati[i];
                if l.0 <= sy && sy < l.1 {
                    incroci.push((l.2 + (sy - l.0) * l.3, l.4));
                }
            }
            if incroci.len() < 2 {
                continue;
            }
            incroci.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut avv = 0.0;
            for k in 0..incroci.len() - 1 {
                avv += incroci[k].1;
                if avv != 0.0 {
                    aggiungi_tratto(&mut riga, w, incroci[k].0, incroci[k + 1].0, 1.0 / SS as f32);
                }
            }
        }
        let r = &mut cov[y * w..(y + 1) * w];
        for x in 0..w {
            r[x] = (r[x] + riga[x]).min(1.0);
        }
    }
}

fn aggiungi_tratto(riga: &mut [f32], w: usize, xa: f32, xb: f32, peso: f32) {
    let xa = xa.clamp(0.0, w as f32);
    let xb = xb.clamp(0.0, w as f32);
    if xb <= xa {
        return;
    }
    let ia = xa.floor() as usize;
    let ib = xb.floor() as usize;
    if ia == ib {
        riga[ia] += (xb - xa) * peso;
    } else {
        riga[ia] += (ia as f32 + 1.0 - xa) * peso;
        for v in &mut riga[ia + 1..ib] {
            *v += peso;
        }
        if ib < w {
            riga[ib] += (xb - ib as f32) * peso;
        }
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn quadrato_pieno() {
        let q = vec![(1.0, 1.0, true), (5.0, 1.0, true), (5.0, 5.0, true), (1.0, 5.0, true)];
        let mut s = Vec::new();
        appiattisci(&q, &mut s);
        let mut cov = vec![0f32; 8 * 8];
        rasterizza(&s, 8, 8, &mut cov);
        let tot: f32 = cov.iter().sum();
        assert!((tot - 16.0).abs() < 0.01, "area {tot}");
        assert!((cov[2 * 8 + 2] - 1.0).abs() < 1e-5 && cov[0] == 0.0);
    }
}
