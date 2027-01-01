//! SG-170: bloqueo de esperas largas y polling en el portátil.

use super::hook::{desenvolver_prefijos, segmentos, tokenizar};
use super::{base, Bloqueo};

/// `Start-Sleep`/`sleep` >= 10 s, o bucle `while`/`do` con `sleep`, en un segmento.
pub(super) fn bloqueo_espera_tokens(tokens: &[String]) -> Option<Bloqueo> {
    let tokens = desenvolver_prefijos(tokens);
    let primero = tokens.first().map(|t| base(t))?;
    let hay_while = tokens.iter().any(|t| matches!(base(t).as_str(), "while" | "do"));
    let pos = tokens.iter().position(|t| matches!(base(t).as_str(), "sleep" | "start-sleep"))?;
    if !matches!(primero.as_str(), "sleep" | "start-sleep") && !hay_while { return None; }
    (hay_while || duracion_sleep_s(&tokens[pos..]) >= 10.0).then(espera_bloqueo)
}

/// `sleep` encadenado a `sentinela cola` o dentro de un `while`, mirando la línea entera.
pub(super) fn bloqueo_polling_portatil(texto: &str) -> Option<Bloqueo> {
    let mut hay_sleep = false;
    let mut hay_while = false;
    let mut hay_cola = false;
    for seg in segmentos(texto) {
        let tokens = tokenizar(&seg);
        let tokens = desenvolver_prefijos(&tokens);
        if tokens.is_empty() { continue; }
        if tokens.iter().any(|t| base(t) == "while") { hay_while = true; }
        if tokens.first().map(|t| base(t)).as_deref() == Some("sentinela")
            && tokens.get(1).map(|t| base(t)).as_deref() == Some("cola")
        {
            hay_cola = true;
        }
        if tokens.iter().any(|t| matches!(base(t).as_str(), "sleep" | "start-sleep")) {
            hay_sleep = true;
        }
    }
    (hay_sleep && (hay_while || hay_cola)).then(espera_bloqueo)
}

/// El payload de `sentinela run`/`heavy` ya lo inspecciona `hook.rs`; no duplicar aquí.
pub(super) fn es_run_o_heavy(texto: &str) -> bool {
    let Some(seg) = segmentos(texto).into_iter().next() else { return false };
    let tokens = tokenizar(&seg);
    let tokens = desenvolver_prefijos(&tokens);
    tokens.first().map(|t| base(t)).as_deref() == Some("sentinela")
        && matches!(tokens.get(1).map(|t| base(t)).as_deref(), Some("run" | "heavy"))
}

fn espera_bloqueo() -> Bloqueo {
    Bloqueo {
        regla: "guardia-espera",
        motivo: "espera larga o polling con Start-Sleep/sleep en el portátil".to_owned(),
        sugerencia: "espera en segundo plano sin bucle Start-Sleep; consulta una vez con sentinela cola al volver".to_owned(),
    }
}

fn duracion_sleep_s(tokens: &[String]) -> f64 {
    let Some(primero) = tokens.first().map(|t| base(t)) else { return 0.0 };
    if primero == "start-sleep" {
        let mut i = 1;
        while i < tokens.len() {
            let t = tokens[i].to_ascii_lowercase();
            if matches!(t.as_str(), "-seconds" | "-s") {
                return tokens.get(i + 1).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            }
            if matches!(t.as_str(), "-milliseconds" | "-ms") {
                return tokens.get(i + 1).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) / 1000.0;
            }
            if let Ok(v) = t.parse::<f64>() { return v; }
            i += 1;
        }
        return 0.0;
    }
    let arg = tokens.iter().skip(1).find(|t| !t.starts_with('-')).map(String::as_str).unwrap_or("");
    let (num, mult) = match arg.chars().last() {
        Some('s') => (&arg[..arg.len() - 1], 1.0),
        Some('m') => (&arg[..arg.len() - 1], 60.0),
        Some('h') => (&arg[..arg.len() - 1], 3600.0),
        _ => (arg, 1.0),
    };
    num.parse::<f64>().map(|v| v * mult).unwrap_or(0.0)
}
