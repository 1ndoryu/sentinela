//! SG-170: lectura pura en payloads de `sentinela run --colab[-gpu]`.

use super::hook::{segmentos, tokenizar};
use super::{base, Bloqueo};

const LECTURA: &[&str] = &[
    "echo", "grep", "rg", "tail", "head", "cat", "ls", "stat", "ps", "pgrep", "ldd",
    "nproc", "uname", "uptime", "which", "realpath", "readlink", "dirname", "basename",
    "wc", "du", "df", "test", "md5sum", "sha256sum", "jq", "printf", "true", "cut", "pwd",
];

/// Bloqueo de lectura pura dentro de `run --colab`/`--colab-gpu` (en GPU ni `/content`).
pub(super) fn bloqueo_lectura_pura_colab(tokens: &[String], sub: &str) -> Option<Bloqueo> {
    if !es_lectura_pura_payload(sub) { return None; }
    let es_gpu = tokens.iter().any(|t| t == "--colab-gpu");
    let usa_content = sub.contains("/content");
    if !es_gpu && usa_content { return None; }
    let sugerencia = if usa_content {
        format!("sentinela run --colab -- {sub} (lectura pura: usa CPU Colab, no GPU)")
    } else {
        format!("sentinela run -- {sub} (lectura pura en la 66 sin cm-heavy ni cuota Colab)")
    };
    Some(Bloqueo { regla: "guardia-lectura-pura", motivo: "lectura pura dentro de sentinela run --colab".to_owned(), sugerencia })
}

pub(super) fn es_lectura_pura_payload(texto: &str) -> bool {
    let tokens = tokenizar(texto);
    let Some(primero) = tokens.first().map(|t| base(t)) else { return false };
    if matches!(primero.as_str(), "python" | "python3") { return python_lectura_pura(&tokens); }
    if matches!(primero.as_str(), "bash" | "sh") {
        return cuerpo_shell(&tokens).is_some_and(|cuerpo| es_lectura_shell(&cuerpo));
    }
    if primero == "sed" {
        return !tokens.iter().skip(1).any(|t| t == "-i" || t.starts_with("--in-place"))
            && sin_escritura(texto);
    }
    LECTURA.contains(&primero.as_str()) && sin_escritura(texto)
}

fn cuerpo_shell(tokens: &[String]) -> Option<String> {
    let mut i = 1;
    while i < tokens.len() {
        let baja = tokens[i].to_ascii_lowercase();
        if baja == "-c" || baja == "-lc" {
            let resto = tokens.get(i + 1..)?;
            return (!resto.is_empty()).then(|| resto.join(" "));
        }
        i += 1;
    }
    None
}

fn es_lectura_shell(texto: &str) -> bool {
    let segs = segmentos(texto);
    !segs.is_empty() && segs.iter().all(|seg| {
        let tokens = tokenizar(seg);
        let tokens = super::hook::desenvolver_prefijos(&tokens);
        let Some(primero) = tokens.first().map(|t| base(t)) else { return false };
        if primero == "sed" {
            return !tokens.iter().skip(1).any(|t| t == "-i" || t.starts_with("--in-place"))
                && sin_escritura(seg);
        }
        LECTURA.contains(&primero.as_str()) && sin_escritura(seg)
    })
}

fn python_lectura_pura(tokens: &[String]) -> bool {
    let mut i = 1;
    while i < tokens.len() {
        let a = &tokens[i];
        if a == "-c" {
            let script = tokens.get(i + 1).map(String::as_str).unwrap_or("");
            return script_lectura_pura(script);
        }
        if a.starts_with('-') { i += 1; continue; }
        return false;
    }
    false
}

fn script_lectura_pura(script: &str) -> bool {
    let l = script.to_ascii_lowercase();
    const PELIGRO: &[&str] = &[
        "write", "remove", "unlink", "mkdir", "rmdir", "rename", "replace", "chmod",
        "chown", "system", "popen", "subprocess", "exec", "eval", "compile", "socket",
        "urllib", "requests", "http", "shutil", "touch", "truncate", "send", "connect",
        "upload", "download",
    ];
    if PELIGRO.iter().any(|p| l.contains(p)) { return false; }
    if l.contains("open(")
        && ["'w'", "\"w\"", "'a'", "\"a\"", "'x'", "\"x\"", "'+'", "\"+\""].iter().any(|m| l.contains(m))
    {
        return false;
    }
    const LECTURA_PY: &[&str] = &[
        "os.listdir", "os.walk", "os.scandir", "os.stat", "os.path", "glob", "pathlib",
        "json.load", "open(", "read_text", "read_bytes", "os.environ", "os.getcwd",
    ];
    LECTURA_PY.iter().any(|p| l.contains(p))
}

fn sin_escritura(texto: &str) -> bool {
    let l = texto.to_ascii_lowercase();
    let c: Vec<char> = l.chars().collect();
    let mut limpio = String::with_capacity(l.len());
    let mut i = 0;
    while i < c.len() {
        if c[i] == '>' {
            if let Some(fin) = fin_redireccion_inocua(&c, i) { i = fin; continue; }
        }
        limpio.push(c[i]);
        i += 1;
    }
    !limpio.contains('>') && !limpio.contains('`') && !limpio.contains("$(")
        && !limpio.contains("tee") && !limpio.contains("sed -i")
}

fn fin_redireccion_inocua(c: &[char], i: usize) -> Option<usize> {
    let mut j = i + 1;
    while j < c.len() && c[j] == ' ' { j += 1; }
    const NULO: [char; 9] = ['/', 'd', 'e', 'v', '/', 'n', 'u', 'l', 'l'];
    if c.get(j..j + NULO.len()) == Some(&NULO) {
        let fin = j + NULO.len();
        let sigue_ok = c.get(fin).is_none_or(|x| !x.is_ascii_alphanumeric() && *x != '_' && *x != '/');
        if sigue_ok { return Some(fin); }
    }
    if c.get(j) == Some(&'&') {
        let mut k = j + 1;
        while k < c.len() && c[k].is_ascii_digit() { k += 1; }
        if k > j + 1 { return Some(k); }
    }
    None
}
