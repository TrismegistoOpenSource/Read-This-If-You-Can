// SPDX-License-Identifier: MIT
//! Modello di contesto: quanto è probabile una parola dopo le 8 parole che la precedono.
//! Conteggi di sequenze di parole (n-grammi fino a 9 parole) per lingua, presi dai corpora liberi;
//! la probabilità si stima con lo «Stupid Backoff» (Brants e altri, 2007): si usa la sequenza più
//! lunga già vista; se la parola non l'ha mai seguita, si accorcia il contesto e si moltiplica per 0,4.
//! Le parole fuori dal lessico spezzano il contesto (così gli errori di OCR dei corpora non contano).
//!
//! File (lo scrive rtiyc-contesto): «RTCTX001», poi n (u64), poi n record (chiave u64, conteggio u32),
//! little endian, ordinati per chiave. Si legge tutto in memoria e si cerca per bisezione.

/// Parole per sequenza: le 8 prima più la parola stessa.
pub const ORDINE: usize = 9;
const MAGIA: &[u8; 8] = b"RTCTX001";
const RECORD: usize = 12;

/// Impronta di una parola (FNV-1a a 64 bit), anche per il nome della lingua.
pub fn impronta(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn mescola(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Chiave di una sequenza di parole in una lingua; i 4 bit alti sono la lunghezza (0 = totale parole).
pub fn chiave(lingua: u64, parole: &[u64]) -> u64 {
    let mut h = mescola(lingua);
    for &p in parole {
        h = mescola(h ^ p.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    }
    (h & ((1u64 << 60) - 1)) | ((parole.len() as u64) << 60)
}

pub fn lunghezza(chiave: u64) -> usize {
    (chiave >> 60) as usize
}

pub struct Contesto {
    dati: Vec<u8>,
    n: usize,
}

impl Contesto {
    pub fn carica(p: &std::path::Path) -> Result<Contesto, String> {
        let dati = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
        Contesto::da_byte(dati).map_err(|e| format!("{}: {e}", p.display()))
    }

    /// Come `carica`, ma dai byte già in memoria.
    pub fn da_byte(dati: Vec<u8>) -> Result<Contesto, String> {
        if dati.len() < 16 || &dati[..8] != MAGIA {
            return Err("non è un modello di contesto".into());
        }
        let n = u64::from_le_bytes(dati[8..16].try_into().unwrap()) as usize;
        if n.checked_mul(RECORD).and_then(|x| x.checked_add(16)) != Some(dati.len()) {
            return Err("lunghezza sbagliata".into());
        }
        Ok(Contesto { dati, n })
    }

    pub fn voci(&self) -> usize {
        self.n
    }

    fn chiave_a(&self, i: usize) -> u64 {
        let o = 16 + i * RECORD;
        u64::from_le_bytes(self.dati[o..o + 8].try_into().unwrap())
    }

    pub fn conta(&self, k: u64) -> u32 {
        let (mut a, mut b) = (0, self.n);
        while a < b {
            let m = (a + b) / 2;
            let c = self.chiave_a(m);
            if c == k {
                let o = 16 + m * RECORD + 8;
                return u32::from_le_bytes(self.dati[o..o + 4].try_into().unwrap());
            }
            if c < k {
                a = m + 1;
            } else {
                b = m;
            }
        }
        0
    }

    /// log S(parola | storia): `storia` sono le parole prima (la più vecchia per prima), già senza
    /// parole sconosciute; se ne usano al massimo le ultime ORDINE-1.
    pub fn log_s(&self, lingua: u64, storia: &[u64], w: u64) -> f32 {
        let storia = &storia[storia.len().saturating_sub(ORDINE - 1)..];
        let totale = self.conta(chiave(lingua, &[])).max(1) as f32;
        // il contesto più lungo che il modello conosce
        let mut k = storia.len();
        while k > 0 && self.conta(chiave(lingua, &storia[storia.len() - k..])) == 0 {
            k -= 1;
        }
        let mut seq = [0u64; ORDINE];
        let mut pen = 0.0f32;
        loop {
            let ctx = &storia[storia.len() - k..];
            seq[..k].copy_from_slice(ctx);
            seq[k] = w;
            let num = self.conta(chiave(lingua, &seq[..=k]));
            if num > 0 {
                let den = if k == 0 { totale } else { self.conta(chiave(lingua, ctx)).max(num) as f32 };
                return pen + (num as f32 / den).ln();
            }
            if k == 0 {
                return pen + (0.5 / totale).ln();
            }
            pen += 0.4f32.ln();
            k -= 1;
        }
    }
}

/// Tutti i record di un file di contesto (per ridurlo, vedi `rtiyc-contesto --riduci`).
pub fn leggi_voci(p: &std::path::Path) -> Result<Vec<(u64, u32)>, String> {
    let c = Contesto::carica(p)?;
    Ok((0..c.n)
        .map(|i| {
            let o = 16 + i * RECORD;
            (c.chiave_a(i), u32::from_le_bytes(c.dati[o + 8..o + 12].try_into().unwrap()))
        })
        .collect())
}

/// Scrive il file: record ordinati per chiave.
pub fn scrivi(p: &std::path::Path, voci: &mut [(u64, u32)]) -> std::io::Result<()> {
    use std::io::Write;
    voci.sort_unstable_by_key(|v| v.0);
    let tmp = p.with_extension("tmp");
    let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
    f.write_all(MAGIA)?;
    f.write_all(&(voci.len() as u64).to_le_bytes())?;
    for (k, c) in voci.iter() {
        f.write_all(&k.to_le_bytes())?;
        f.write_all(&c.to_le_bytes())?;
    }
    f.flush()?;
    drop(f);
    std::fs::rename(&tmp, p)
}

/// Conta le sequenze di una frase (parole già in minuscolo; `nota` dice se la parola è nel lessico).
pub fn conta_frase(lingua: u64, parole: &[String], nota: &dyn Fn(&str) -> bool, conti: &mut std::collections::HashMap<u64, u32>) {
    let mut storia: Vec<u64> = Vec::with_capacity(ORDINE);
    let mut seq = [0u64; ORDINE];
    for w in parole {
        if !nota(w) {
            storia.clear();
            continue;
        }
        let h = impronta(w);
        *conti.entry(chiave(lingua, &[])).or_default() += 1;
        for k in 0..=storia.len() {
            seq[..k].copy_from_slice(&storia[storia.len() - k..]);
            seq[k] = h;
            let e = conti.entry(chiave(lingua, &seq[..=k])).or_default();
            *e = e.saturating_add(1);
        }
        storia.push(h);
        if storia.len() > ORDINE - 1 {
            storia.remove(0);
        }
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn contesto_lungo_e_ritorno() {
        let it = impronta("it");
        let mut conti = HashMap::new();
        let nota = |w: &str| w != "xq";
        let f = |s: &str| s.split(' ').map(|x| x.to_string()).collect::<Vec<_>>();
        for _ in 0..3 {
            conta_frase(it, &f("nel mezzo del cammin di nostra vita"), &nota, &mut conti);
            conta_frase(it, &f("il tempo passa e il lampo brilla"), &nota, &mut conti);
        }
        conta_frase(it, &f("nostra xq vita"), &nota, &mut conti);
        let mut v: Vec<(u64, u32)> = conti.into_iter().collect();
        let p = std::env::temp_dir().join(format!("rtiyc-ctx-{}.bin", std::process::id()));
        scrivi(&p, &mut v).unwrap();
        let c = Contesto::carica(&p).unwrap();
        let s = |storia: &str, w: &str| c.log_s(it, &storia.split(' ').map(impronta).collect::<Vec<_>>(), impronta(w));
        // dopo «nel mezzo del cammin di nostra» viene «vita» con certezza
        assert!(s("nel mezzo del cammin di nostra", "vita").abs() < 1e-6);
        // «tempo» dopo «il» è più probabile di «lampo» da sola? tutte e due seguono «il»: uguali
        assert!((s("il", "tempo") - s("il", "lampo")).abs() < 1e-6);
        // una parola mai vista dopo questo contesto costa di più di una vista
        assert!(s("e il", "tempo") > s("e il", "mezzo"));
        // la parola sconosciuta spezza il contesto: «xq vita» non è stata contata come sequenza
        assert_eq!(c.conta(chiave(it, &[impronta("xq"), impronta("vita")])), 0);
        assert!(lunghezza(chiave(it, &[1, 2, 3])) == 3);
        std::fs::remove_file(&p).ok();
        // un file sbagliato non manda in crisi
        let q = std::env::temp_dir().join(format!("rtiyc-ctx-{}-rotto.bin", std::process::id()));
        std::fs::write(&q, b"RTCTX001\x05\0\0\0\0\0\0\0abc").unwrap();
        assert!(Contesto::carica(&q).is_err());
        std::fs::remove_file(&q).ok();
    }
}
