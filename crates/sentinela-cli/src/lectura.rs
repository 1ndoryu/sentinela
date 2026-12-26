//! Clasificación de comandos de solo lectura para `sentinela run` (SG-58/SG-60):
//! qué puede correr fuera de `cm-heavy` y qué se bloquea antes de salir del portátil.

const LECTURA: &[&str] = &["echo", "grep", "rg", "tail", "head", "cat", "ls", "stat", "ps", "pgrep", "ldd", "nproc", "uname", "uptime", "which", "realpath", "readlink", "dirname", "basename", "wc", "du", "df", "test", "md5sum", "sha256sum", "jq", "printf", "true", "cut"];

pub(crate) fn binario_base(token: &str) -> String {
    token.rsplit(['/', '\\']).next().unwrap_or(token).to_ascii_lowercase()
}

/// SG-92: `sed` sin `-i`/`--in-place` (incluidos clusters como `-ni`) solo escribe a stdout;
/// con redirección la caza `sin_escritura`. Con `-i` modifica el fichero: no es lectura.
fn sed_sin_inplace<'a>(args: impl IntoIterator<Item = &'a str>) -> bool {
    // SG-98: -f/--file (script externo no inspeccionado) y el comando w (escribe a un fichero)
    // tampoco son lectura, igual que -i.
    !args.into_iter().any(|a| {
        a.starts_with("--in-place") || a.starts_with("--file") || a == "-f"
            || a.starts_with("-f") && !a.starts_with("--")
            || (a.starts_with('-') && !a.starts_with("--") && a.len() > 1 && a[1..].chars().any(|c| c == 'i'))
            || sed_escribe(a)
    })
}

/// SG-98: patrones del comando w de sed (escribe a un fichero): segmentos que empiezan por
/// direccion o van directos a w, p. ej. "1w /tmp/x", "w salida", "s/a/b/;w x".
fn sed_escribe(arg: &str) -> bool {
    arg.split(';').any(|seg| {
        let s = seg.trim();
        let s = s.strip_prefix(|c: char| c.is_ascii_digit() || c == '$' || c == ',' || c.is_whitespace()).unwrap_or(s);
        let s = s.trim_start();
        s == "w" || s.starts_with("w ") || s.starts_with("w\t")
    })
}

pub(crate) fn contiene_token(texto: &str, token: &str) -> bool {
    let bytes = texto.as_bytes();
    let mut desde = 0;
    while let Some(rel) = texto[desde..].find(token) {
        let i = desde + rel;
        let antes = i == 0 || !es_parte_token(bytes[i - 1]);
        let fin = i + token.len();
        let despues = fin >= bytes.len() || !es_parte_token(bytes[fin]);
        if antes && despues { return true; }
        desde = i + 1;
    }
    false
}

fn es_parte_token(b: u8) -> bool { b.is_ascii_alphanumeric() || b == b'_' || b == b'-' }

/// E1 + SG-26: typechecks y lecturas puras no esperan `cm-heavy`. Dentro de `bash -c`/`-lc`
/// todos los segmentos deben empezar por binario de lectura, sin salida redirigida ni `tee`.
pub(crate) fn es_ligero(comando: &[String]) -> bool {
    let Some(primero) = comando.first() else { return false };
    let bin = binario_base(primero);
    if matches!(bin.as_str(), "tsc" | "eslint" | "prettier" | "biome") {
        return true;
    }
    if bin == "cargo" && comando.get(1).map(|s| binario_base(s)).as_deref() == Some("fmt") { return true; }
    // SG-64: consultas de solo lectura aunque el binario no lo sea en general.
    if bin == "tmux" && matches!(comando.get(1).map(|s| binario_base(s)).as_deref(), Some("ls" | "list-sessions" | "has-session")) {
        return sin_escritura(&comando.join(" "));
    }
    if bin == "sentinela" && matches!(comando.get(1).map(String::as_str), Some("--version" | "-V" | "version" | "reglas")) {
        return sin_escritura(&comando.join(" "));
    }
    // SG-96: npx tsc es el envoltorio del typecheck ligero (la sugerencia de la guardia).
    if bin == "npx" {
        return comando.iter().any(|a| binario_base(a) == "tsc");
    }
    if matches!(bin.as_str(), "npm" | "pnpm" | "yarn") {
        return es_typecheck(comando);
    }
    if bin == "sed" && sed_sin_inplace(comando[1..].iter().map(String::as_str)) {
        return sin_escritura(&comando.join(" "));
    }
    if LECTURA.contains(&bin.as_str()) {
        return sin_escritura(&comando.join(" "));
    }
    if matches!(bin.as_str(), "bash" | "sh") {
        return cuerpo_shell(comando).is_some_and(|cuerpo| es_ligero_shell(&cuerpo));
    }
    es_lectura_pura_python(comando)
}

fn es_typecheck(comando: &[String]) -> bool {
    let mut i = 1;
    while let Some(a) = comando.get(i) {
        if a == "--prefix" { i += 2; continue; }
        if a.starts_with('-') { i += 1; continue; }
        let paso = if a == "run" { comando.get(i + 1).map(String::as_str).unwrap_or("") } else { a.as_str() };
        return matches!(paso, "typecheck" | "type-check" | "lint" | "lint:check");
    }
    false
}

/// Fin de una redirección inocua (`> /dev/null`, `2>&1`, `>&2`) que empieza en `i`, si la hay.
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
        && !contiene_token(&limpio, "tee") && !limpio.contains("sed -i")
}

fn cuerpo_shell(comando: &[String]) -> Option<String> {
    let mut i = 1;
    while i < comando.len() {
        let baja = comando[i].to_ascii_lowercase();
        if baja == "-c" || baja == "-lc" {
            let resto = comando.get(i + 1..)?;
            return (!resto.is_empty()).then(|| resto.join(" "));
        }
        i += 1;
    }
    None
}

fn es_ligero_shell(texto: &str) -> bool {
    let segmentos = segmentos_shell(texto);
    !segmentos.is_empty() && segmentos.iter().all(|s| es_ligero_segmento(s))
}

fn es_ligero_segmento(segmento: &str) -> bool {
    let tokens: Vec<&str> = segmento.split_whitespace().collect();
    let mut i = 0;
    while i < tokens.len() && tokens[i].contains('=') && !tokens[i].starts_with('-') && !tokens[i].contains('/') { i += 1; }
    let Some(primero) = tokens.get(i) else { return false };
    let bin = binario_base(primero);
    // SG-60: `cd <dir>` no ejecuta nada y `sentinela check --en-taller` es análisis de solo
    // lectura en la 66; la orden anidada no debe esperar a `cm-heavy`.
    if bin == "cd" { return tokens.len() == i + 2 && sin_escritura(segmento); }
    if bin == "sentinela" && tokens.get(i + 1).copied() == Some("check")
        && tokens.contains(&"--en-taller") { return sin_escritura(segmento); }
    if bin == "tmux" && matches!(tokens.get(i + 1).copied(), Some("ls" | "list-sessions" | "has-session")) { return sin_escritura(segmento); }
    if bin == "sentinela" && matches!(tokens.get(i + 1).copied(), Some("--version" | "-V" | "version" | "reglas")) { return sin_escritura(segmento); }
    if bin == "sed" && sed_sin_inplace(tokens[i + 1..].iter().copied()) { return sin_escritura(segmento); }
    LECTURA.contains(&bin.as_str()) && sin_escritura(segmento)
}

/// SG-58: orden de solo lectura (`LECTURA` o `bash -c` con todos los segmentos de lectura).
/// SG-170: `python3 -c` que solo lista/lee el repo también es lectura pura.
pub(crate) fn es_lectura_pura(comando: &[String]) -> bool {
    let Some(primero) = comando.first() else { return false };
    let bin = binario_base(primero);
    if bin == "sed" && sed_sin_inplace(comando[1..].iter().map(String::as_str)) { return sin_escritura(&comando.join(" ")); }
    if LECTURA.contains(&bin.as_str()) { return sin_escritura(&comando.join(" ")); }
    if matches!(bin.as_str(), "bash" | "sh") {
        return cuerpo_shell(comando).is_some_and(|cuerpo| es_ligero_shell(&cuerpo));
    }
    es_lectura_pura_python(comando)
}

fn es_lectura_pura_python(comando: &[String]) -> bool {
    let Some(primero) = comando.first() else { return false };
    let bin = binario_base(primero);
    if !matches!(bin.as_str(), "python" | "python3") { return false; }
    let mut i = 1;
    while i < comando.len() {
        let a = &comando[i];
        if a == "-c" {
            let script = comando.get(i + 1).map(String::as_str).unwrap_or("");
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

/// Divide por operadores fuera de comillas (`&&`, `||`, `;`, `|`, `&`, salto de línea).
pub(crate) fn segmentos_shell(texto: &str) -> Vec<String> {
    let mut salida = Vec::new();
    let mut actual = String::new();
    let mut comilla: Option<char> = None;
    let mut it = texto.chars().peekable();
    while let Some(c) = it.next() {
        if let Some(q) = comilla {
            actual.push(c);
            if c == '\\' && q == '"' { if let Some(sig) = it.next() { actual.push(sig); } }
            else if c == q { comilla = None; }
            continue;
        }
        match c {
            '\'' | '"' => { comilla = Some(c); actual.push(c); }
            '&' | '|' => {
                let es_redireccion = c == '&' && (actual.ends_with('>') || it.peek() == Some(&'>'));
                if es_redireccion { actual.push(c); continue; }
                if it.peek() == Some(&c) { it.next(); }
                salida.push(std::mem::take(&mut actual));
            }
            ';' | '\n' => salida.push(std::mem::take(&mut actual)),
            _ => actual.push(c),
        }
    }
    if !actual.trim().is_empty() { salida.push(actual); }
    salida.into_iter().filter(|s| !s.trim().is_empty()).collect()
}

/// A0.3 + SG-32: evita que bucles de polling (`while ... sleep`) o daemons (`nohup`/`setsid`)
/// tomen o escapen de `cm-heavy`; `sleep` suelto, `tmux new-session` y `base64 -d` los bloquea
/// `guardia::bloqueo_en_run`.
pub(crate) fn bloqueo_run(comando: &[String]) -> Option<&'static str> {
    let linea = comando.join(" ").to_ascii_lowercase();
    let es_polling = linea.contains("while ") && (linea.contains("sleep ") || linea.contains("sleep\t"));
    if es_polling {
        return Some("sentinela run: prohibido polling con `while ... sleep` en cm-heavy; usa `sentinela logs` o una lectura puntual (`tail`/`cat`)");
    }
    let es_daemon = ["nohup ", "setsid ", "disown"].iter().any(|p| linea.contains(p));
    if es_daemon {
        return Some("sentinela run: prohibido desacoplar procesos en la 66 (`nohup`/`setsid`); usa `sentinela up` o `sentinela run --colab -- ...`");
    }
    None
}
