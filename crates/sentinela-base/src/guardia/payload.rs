//! SG-170: payloads de `sentinela run`/`heavy` con comillas conservadas.

use super::base;

/// SG-96: payload de sentinela heavy (tras -- o saltando flags): tambien se inspecciona.
pub(super) fn payload_heavy(tokens: &[String]) -> Option<String> {
    if tokens.first().map(|t| base(t)).as_deref() != Some("sentinela") { return None; }
    if tokens.get(1).map(|t| base(t)).as_deref() != Some("heavy") { return None; }
    let resto: &[String] = if let Some(pos) = tokens.iter().position(|t| t == "--") {
        &tokens[pos + 1..]
    } else {
        let mut i = 2usize;
        while i < tokens.len() && tokens[i].starts_with('-') { i += 1; }
        &tokens[i..]
    };
    (!resto.is_empty()).then(|| unir_tokens(resto))
}

/// Payload real de sentinela run (o sin --, saltando flags).
/// SG-83: además del payload, si el `run` lleva `--colab`/`--colab-gpu` (su carga ya no corre en la 66).
pub(super) fn payload_run_colab(tokens: &[String]) -> Option<(String, bool)> {
    if tokens.first().map(|t| base(t)).as_deref() != Some("sentinela") { return None; }
    if tokens.get(1).map(|t| base(t)).as_deref() != Some("run") { return None; }
    let es_colab = tokens.iter().any(|t| t == "--colab" || t == "--colab-gpu");
    let resto = if let Some(pos) = tokens.iter().position(|t| t == "--") {
        &tokens[pos + 1..]
    } else {
        let mut i = 2;
        while i < tokens.len() && tokens[i].starts_with('-') { i += 1; }
        &tokens[i..]
    };
    (!resto.is_empty()).then(|| (unir_tokens(resto), es_colab))
}

/// SG-170: re-serializa tokens conservando comillas para que `;`/`|` dentro de `node -e`
/// o `python3 -c` no partan el payload al analizarlo.
fn citar_token(t: &str) -> String {
    let necesita = t.is_empty()
        || t.chars().any(|c| c.is_whitespace() || matches!(c, ';' | '|' | '&' | '<' | '>' | '(' | ')' | '"' | '\'' | '`' | '$'));
    if !necesita { return t.to_owned(); }
    let mut s = String::with_capacity(t.len() + 2);
    s.push('"');
    for c in t.chars() {
        if c == '"' { s.push('\\'); }
        s.push(c);
    }
    s.push('"');
    s
}

fn unir_tokens(tokens: &[String]) -> String {
    tokens.iter().map(|t| citar_token(t)).collect::<Vec<_>>().join(" ")
}
