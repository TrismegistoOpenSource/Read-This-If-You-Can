// SPDX-License-Identifier: MIT
//! Il motore come modulo WebAssembly (wasm32-unknown-unknown): nessun file, nessuna rete, nessun filo.
//! Chi lo ospita (Neuron, con wazero) mette i byte nella memoria del modulo e chiama queste funzioni.
//!
//! Ordine delle chiamate:
//!   1. `rtiyc_alloca(n)` → puntatore; l'ospite ci scrive n byte.
//!   2. `rtiyc_carica_modello(p, n)`: il modello (.bin). Il buffer passa al modulo.
//!   3. facoltativo `rtiyc_carica_lessico(pl, nl, pc, nc)`: lessico.txt e contesto.bin (nc = 0 se manca).
//!   4. `rtiyc_leggi(p, w, h)`: pagina in grigio, w×h byte. Il buffer resta dell'ospite (`rtiyc_libera`).
//!   5. `rtiyc_uscita()` e `rtiyc_uscita_lunghezza()`: il JSON di rtiyc-ocr, o il messaggio d'errore.
//! Le funzioni rispondono 0 se va bene, -1 se no. Un panic ferma il modulo: l'ospite lo rifà da capo.

use rtiyc::{contesto::Contesto, lessico::Lessico, lettura::leggi, rete::Rete};
use std::sync::Mutex;

/// Versione dell'interfaccia: cambia solo se cambiano queste funzioni (l'ospite la controlla).
const ABI: u32 = 1;

struct Stato {
    rete: Option<Rete>,
    lessico: Option<Lessico>,
    uscita: Vec<u8>,
}

static STATO: Mutex<Stato> = Mutex::new(Stato { rete: None, lessico: None, uscita: Vec::new() });

fn stato() -> std::sync::MutexGuard<'static, Stato> {
    STATO.lock().unwrap_or_else(|e| e.into_inner())
}

/// I byte che l'ospite ha scritto con rtiyc_alloca, ripresi dal modulo.
unsafe fn prendi(p: *mut u8, n: usize) -> Vec<u8> {
    if p.is_null() || n == 0 {
        return Vec::new();
    }
    Vec::from_raw_parts(p, n, n)
}

fn esito(r: Result<(), String>) -> i32 {
    match r {
        Ok(()) => 0,
        Err(e) => {
            stato().uscita = e.into_bytes();
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn rtiyc_abi() -> u32 {
    ABI
}

#[no_mangle]
pub extern "C" fn rtiyc_alloca(n: usize) -> *mut u8 {
    let mut v = vec![0u8; n.max(1)];
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// # Safety
/// `p` e `n` devono venire da `rtiyc_alloca` e non essere già stati ripresi dal modulo.
#[no_mangle]
pub unsafe extern "C" fn rtiyc_libera(p: *mut u8, n: usize) {
    drop(prendi(p, n.max(1)));
}

/// # Safety
/// Buffer di `rtiyc_alloca`; dopo la chiamata appartiene al modulo.
#[no_mangle]
pub unsafe extern "C" fn rtiyc_carica_modello(p: *mut u8, n: usize) -> i32 {
    let d = prendi(p, n);
    esito(Rete::da_byte(&d).map(|r| stato().rete = Some(r)))
}

/// # Safety
/// Buffer di `rtiyc_alloca` (il contesto può mancare: nc = 0); dopo la chiamata appartengono al modulo.
#[no_mangle]
pub unsafe extern "C" fn rtiyc_carica_lessico(pl: *mut u8, nl: usize, pc: *mut u8, nc: usize) -> i32 {
    let testo = prendi(pl, nl);
    let contesto = prendi(pc, nc);
    esito((|| {
        let testo = String::from_utf8(testo).map_err(|_| "lessico: non è UTF-8".to_string())?;
        let contesto = if contesto.is_empty() { None } else { Some(Contesto::da_byte(contesto)?) };
        stato().lessico = Some(Lessico::da_testo(&testo, contesto)?);
        Ok(())
    })())
}

/// # Safety
/// `p` punta a w×h byte scritti dall'ospite.
#[no_mangle]
pub unsafe extern "C" fn rtiyc_leggi(p: *const u8, w: usize, h: usize) -> i32 {
    if p.is_null() || w == 0 || h == 0 || w.saturating_mul(h) > 100_000_000 {
        return esito(Err("dimensioni della pagina non valide".into()));
    }
    let g = std::slice::from_raw_parts(p, w * h);
    let mut s = stato();
    let Some(rete) = s.rete.take() else {
        drop(s);
        return esito(Err("modello non caricato".into()));
    };
    let json = leggi(std::slice::from_ref(&rete), s.lessico.as_ref(), g, w, h, None);
    s.rete = Some(rete);
    s.uscita = json.into_bytes();
    0
}

#[no_mangle]
pub extern "C" fn rtiyc_uscita() -> *const u8 {
    stato().uscita.as_ptr()
}

#[no_mangle]
pub extern "C" fn rtiyc_uscita_lunghezza() -> usize {
    stato().uscita.len()
}
