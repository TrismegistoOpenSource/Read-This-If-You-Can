// SPDX-License-Identifier: MIT
//! read-this-if-you-can: motore OCR di prova, tutto codice nostro, nessun crate esterno.
//! Pipeline: pagina in grigio → righe (pagina.rs) → riga alta 32 punti (immagine.rs)
//! → rete solo convoluzionale (rete.rs) → CTC (ctc.rs). L'addestramento disegna righe
//! sintetiche con i font OFL (ttf.rs, genera.rs).

pub mod caso;
pub mod contesto;
pub mod ctc;
pub mod genera;
pub mod immagine;
pub mod lessico;
pub mod lettura;
pub mod pagina;
pub mod rete;
pub mod ttf;
