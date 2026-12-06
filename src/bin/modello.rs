//! rtiyc-modello: legge o mette la versione di un modello.
//!   rtiyc-modello <modello.bin>                                     stampa versione, passo e caratteri
//!   rtiyc-modello <modello.bin> --versione 0.1.0 --uscita <nuovo.bin>   scrive il modello pubblicato (RTIYC003)
//! I pesi non cambiano: cambia solo l'intestazione. Il file di partenza non si tocca.
use rtiyc::rete::Rete;

fn esci(m: &str) -> ! {
    eprintln!("rtiyc-modello: {m}");
    std::process::exit(2)
}

/// Versione del modello: tre numeri separati da punti («0.1.0»).
fn valida(v: &str) -> bool {
    let p: Vec<&str> = v.split('.').collect();
    p.len() == 3 && p.iter().all(|n| !n.is_empty() && n.len() <= 6 && n.bytes().all(|b| b.is_ascii_digit()))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let uso = "uso: rtiyc-modello <modello.bin> [--versione X.Y.Z --uscita <nuovo.bin>]";
    let Some(ingresso) = a.first() else { esci(uso) };
    let (mut versione, mut uscita) = (None, None);
    let mut i = 1;
    while i < a.len() {
        match (a[i].as_str(), a.get(i + 1)) {
            ("--versione", Some(v)) => versione = Some(v.clone()),
            ("--uscita", Some(u)) => uscita = Some(u.clone()),
            _ => esci(uso),
        }
        i += 2;
    }
    let mut r = Rete::carica(std::path::Path::new(ingresso)).unwrap_or_else(|e| esci(&e));
    match (versione, uscita) {
        (None, None) => println!("modello {}  passo {}  caratteri {}", if r.versione.is_empty() { "senza versione" } else { &r.versione }, r.passo, r.caratteri.len()),
        (Some(v), Some(u)) => {
            if !valida(&v) {
                esci("la versione si scrive con tre numeri: 0.1.0");
            }
            let u = std::path::Path::new(&u);
            if u.exists() {
                esci("il file di uscita c'è già: non lo sovrascrivo");
            }
            r.versione = v;
            r.salva(u).unwrap_or_else(|e| esci(&e.to_string()));
            println!("scritto {} (modello {})", u.display(), r.versione);
        }
        _ => esci(uso),
    }
}

#[cfg(test)]
mod prove {
    #[test]
    fn versioni() {
        assert!(super::valida("0.1.0") && super::valida("12.0.3"));
        assert!(!super::valida("0.1") && !super::valida("0.1.x") && !super::valida("0..1") && !super::valida("\"0.1.0"));
    }
}
