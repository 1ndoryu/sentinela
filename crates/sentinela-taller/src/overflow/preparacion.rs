//! SG-95: preparacion y causa de la celda Colab. Vive fuera de colab.rs para que
//! ese archivo no pase de 450 lineas efectivas (regla archivo-enorme).

/// SG-95: extracto de causa de la cola de la celda (primera linea de error/stall/refused
/// desde el final; si no hay ninguna, la ultima linea no vacia). Una linea, sin tabuladores.
pub(super) fn causa_en_cola(cola: &str) -> String {
    let limpia = |l: &str| l.chars().filter(|c| *c != '\t').take(160).collect::<String>();
    let intereses = ["error", "stall", "refused", "not found", "ALLOCATE", "failed"];
    for linea in cola.lines().rev() {
        let baja = linea.to_ascii_lowercase();
        if intereses.iter().any(|i| baja.contains(i)) { return limpia(linea.trim()); }
    }
    cola.lines().rev().find(|l| !l.trim().is_empty()).map(|l| limpia(l.trim())).unwrap_or_else(|| "sin-salida".to_owned())
}

/// SG-95: targets a preparar en la VM: wasm32 siempre (replica-wasm) + los `--target` del plan.
pub(super) fn targets_de_plan(args: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec!["wasm32-unknown-unknown".to_owned()];
    let valido = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let t = if a == "--target" { it.next().map(String::as_str) } else { a.strip_prefix("--target=") };
        if let Some(t) = t.filter(|t| valido(t)) { if !out.iter().any(|x| x == t) { out.push(t.to_owned()); } }
    }
    out
}


/// Adapta rutas del target de la 66 a /content/target/<id> dentro de Colab (movida desde colab.rs, SG-115).
pub(super) fn reescribir_rutas_target(linea: &str, seguro: &str) -> String {
    let mut out = String::with_capacity(linea.len());
    let mut resto = linea;
    while let Some(pos) = resto.find("/var/tmp/glory-target/") {
        out.push_str(&resto[..pos]);
        let tras = &resto[pos + "/var/tmp/glory-target/".len()..];
        let fin = tras.find('/').unwrap_or(tras.len());
        out.push_str("/content/target/");
        out.push_str(seguro);
        resto = &tras[fin..];
    }
    out.push_str(resto);
    out
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn sg95_targets_y_causa_en_cola() {
        use super::{causa_en_cola, targets_de_plan};
        assert_eq!(targets_de_plan(&["build".into()]), vec!["wasm32-unknown-unknown"]);
        assert_eq!(targets_de_plan(&["build".into(), "--target".into(), "wasm32-unknown-unknown".into()]), vec!["wasm32-unknown-unknown"]);
        assert_eq!(targets_de_plan(&["build".into(), "--target=thumbv7em-none-eabi".into(), "--target".into(), "x86_64-unknown-linux-gnu".into()]), vec!["wasm32-unknown-unknown", "thumbv7em-none-eabi", "x86_64-unknown-linux-gnu"]);
        assert_eq!(targets_de_plan(&["build".into(), "--target".into(), "../evil;rm".into()]), vec!["wasm32-unknown-unknown"]);
        let cola = "compiling x\nerror[E0308]: mismatched types\n  --> src/lib.rs:10\nerror: could not compile `replica-wasm`";
        assert_eq!(causa_en_cola(cola), "error: could not compile `replica-wasm`");
        assert_eq!(causa_en_cola("__SENTINELA_COLAB_STALL__=1 sin salida en 240s"), "__SENTINELA_COLAB_STALL__=1 sin salida en 240s");
        assert_eq!(causa_en_cola("linea uno\nlinea dos"), "linea dos");
        assert_eq!(causa_en_cola(""), "sin-salida");
        assert!(!causa_en_cola("error\tcon tabulador").contains('\t'));
    }
}

pub(super) fn extraer_marcador_i32(texto: &str, prefijo: &str) -> Option<i32> {
    texto.lines().rev().find_map(|l| l.trim().strip_prefix(prefijo)?.trim().parse::<i32>().ok())
}

pub(super) fn extraer_marcador_u64(texto: &str, prefijo: &str) -> Option<u64> {
    texto.lines().rev().find_map(|l| l.trim().strip_prefix(prefijo)?.trim().parse::<u64>().ok())
}

pub(super) fn base64_ascii(datos: &[u8]) -> String {
    const TAB: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(datos.len().div_ceil(3) * 4);
    for c in datos.chunks(3) {
        let b0 = c[0] as usize;
        let b1 = *c.get(1).unwrap_or(&0) as usize;
        let b2 = *c.get(2).unwrap_or(&0) as usize;
        s.push(TAB[b0 >> 2] as char);
        s.push(TAB[((b0 & 3) << 4) | (b1 >> 4)] as char);
        s.push(if c.len() > 1 { TAB[((b1 & 15) << 2) | (b2 >> 6)] as char } else { '=' });
        s.push(if c.len() > 2 { TAB[b2 & 63] as char } else { '=' });
    }
    s
}
