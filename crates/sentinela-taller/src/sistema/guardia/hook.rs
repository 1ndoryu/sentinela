//! Hook `PreToolUse`/OpenCode y payloads de `sentinela run` (SG-29).

use super::*;

/// Extrae `tool_input.command` del JSON de `PreToolUse` (Claude Code / DeepSeek).
pub fn comando_de_pretooluse(json: &str) -> Option<String> {
    let valor: serde_json::Value = serde_json::from_str(json).ok()?;
    valor.get("tool_input")?.get("command")?.as_str().map(str::to_owned)
}

/// Divide la línea en segmentos por operadores fuera de comillas (`&&`, `||`, `;`, `|`, `&`).
fn segmentos(linea: &str) -> Vec<String> {
    let mut salida = Vec::new();
    let mut actual = String::new();
    let mut comilla: Option<char> = None;
    let mut it = linea.chars().peekable();
    while let Some(c) = it.next() {
        if let Some(q) = comilla {
            actual.push(c);
            if c == '\\' && q == '"' {
                if let Some(sig) = it.next() { actual.push(sig); }
            } else if c == q {
                comilla = None;
            }
            continue;
        }
        match c {
            '\'' | '"' => { comilla = Some(c); actual.push(c); }
            '&' | '|' => {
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

/// Tokeniza respetando comillas simples, dobles y escapes dentro de comillas dobles.
///
/// [por que la barra fuera de comillas no escapa] Las rutas de Windows
/// (`C:\Windows\System32\OpenSSH\ssh.exe`) usan `\` como separador; tratarlo como escape
/// rompería el nombre del binario justo en el caso que el hook tiene que detectar.
/// Carácter dentro de comillas: resuelve escape en comillas dobles; `true` si cerró la comilla.
fn paso_en_comillas(
    c: char, q: char, actual: &mut String, it: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> bool {
    if c == '\\' && q == '"' && matches!(it.peek(), Some('"') | Some('\\')) {
        if let Some(sig) = it.next() { actual.push(sig); }
        return false;
    }
    if c == q { return true; }
    actual.push(c);
    false
}

fn tokenizar(segmento: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut actual = String::new();
    let mut en_token = false;
    let mut comilla: Option<char> = None;
    let mut it = segmento.chars().peekable();
    while let Some(c) = it.next() {
        if let Some(q) = comilla {
            if paso_en_comillas(c, q, &mut actual, &mut it) { comilla = None; en_token = true; }
            continue;
        }
        if c == '\'' || c == '"' { comilla = Some(c); en_token = true; continue; }
        if c.is_whitespace() {
            if en_token { tokens.push(std::mem::take(&mut actual)); en_token = false; }
            continue;
        }
        actual.push(c);
        en_token = true;
    }
    if en_token || !actual.is_empty() { tokens.push(actual); }
    tokens
}

/// `NOMBRE=valor`: asignación de entorno al inicio de un segmento.
fn es_asignacion(token: &str) -> bool {
    match token.split_once('=') {
        Some((clave, _)) => !clave.is_empty()
            && clave.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
        None => false,
    }
}

/// SG-34: salta los prefijos neutros que ejecutan otro comando (`timeout 5`, `env X=1`,
/// `nice -n 5`, `command`, `xargs`, `nohup`, `setsid`, `exec`, `time`, `stdbuf`, `ionice`)
/// y devuelve los tokens desde el comando real. `command -v`/`-V` solo consultan la ruta.
fn desenvolver_prefijos(tokens: &[String]) -> &[String] {
    let mut i = 0;
    loop {
        while i < tokens.len() && es_asignacion(&tokens[i]) { i += 1; }
        let Some(tok) = tokens.get(i) else { break };
        match base(tok).as_str() {
            "env" => {
                i += 1;
                while i < tokens.len() {
                    let b = tokens[i].as_str();
                    if es_asignacion(b) { i += 1; continue; }
                    if matches!(b, "-u" | "--unset" | "-C" | "--chdir" | "-S" | "--split-string") {
                        i += 2; continue;
                    }
                    if b.starts_with('-') { i += 1; continue; }
                    break;
                }
            }
            "timeout" => {
                i += 1;
                while i < tokens.len() {
                    let b = tokens[i].as_str();
                    if b == "--" { i += 1; break; }
                    if matches!(b, "-k" | "--kill-after" | "-s" | "--signal") { i += 2; continue; }
                    if b.starts_with('-') { i += 1; continue; }
                    break;
                }
                if i < tokens.len() { i += 1; }
            }
            "nice" => {
                i += 1;
                while i < tokens.len() {
                    let b = tokens[i].as_str();
                    if matches!(b, "-n" | "--adjustment") { i += 2; continue; }
                    if b.starts_with('-') { i += 1; continue; }
                    break;
                }
            }
            "ionice" | "stdbuf" => {
                i += 1;
                while i < tokens.len() {
                    let b = tokens[i].as_str();
                    if matches!(b, "-c" | "-n" | "-p" | "-P" | "-u" | "-i" | "-o" | "-e"
                        | "--input" | "--output" | "--error" | "--class" | "--classdata") {
                        i += 2; continue;
                    }
                    if b.starts_with('-') { i += 1; continue; }
                    break;
                }
            }
            "time" => {
                i += 1;
                while i < tokens.len() && tokens[i].starts_with('-') {
                    let b = tokens[i].as_str();
                    if matches!(b, "-f" | "-o" | "--format" | "--output") { i += 2; continue; }
                    i += 1;
                }
            }
            "command" => {
                if tokens.get(i + 1).is_some_and(|t| t.as_str() == "-v" || t.as_str() == "-V") { break; }
                i += 1;
                while i < tokens.len() && tokens[i].starts_with('-') { i += 1; }
            }
            "exec" | "nohup" | "setsid" => {
                i += 1;
                while i < tokens.len() && tokens[i].starts_with('-') { i += 1; }
            }
            "xargs" => {
                i += 1;
                while i < tokens.len() {
                    let b = tokens[i].as_str();
                    if b == "--" { i += 1; break; }
                    if matches!(b, "-a" | "--arg-file" | "-d" | "--delimiter" | "-E" | "--eof"
                        | "-I" | "--replace" | "-L" | "--max-lines" | "-n" | "--max-args"
                        | "-P" | "--max-procs" | "-s" | "--max-chars") {
                        i += 2; continue;
                    }
                    if b.starts_with('-') { i += 1; continue; }
                    break;
                }
            }
            _ => break,
        }
    }
    let i = i.min(tokens.len());
    &tokens[i..]
}

/// `sentinela guardia hook-claude`: lee el JSON de `PreToolUse` por stdin.
///
/// Devuelve `2` (bloqueo de Claude Code) con una línea accionable en stderr si algún segmento
/// infringe; `0` si pasa o si `SENTINELA_PASAR=1`. Solo evalúa ejecutable y flags: el texto dentro
/// de comillas (`git commit -m "..."`, `rg "ssh"`, `node -e "..."`) nunca dispara.
pub fn hook_claude(entrada_json: &str) -> i32 {
    let Some(comando) = comando_de_pretooluse(entrada_json) else { return 0 };
    if std::env::var_os("SENTINELA_PASAR").is_some_and(|v| v == "1") {
        registrar_bypass(&comando);
        return 0;
    }
    let estado = leer();
    let codigo = hook_claude_con(&comando, &estado);
    if codigo == 2 {
        // SG-37: el motivo queda en guardia-bloqueos.log (sin el comando, por privacidad).
        let mut bloqueos = Vec::new();
        recolectar_bloqueos(&comando, 0, &mut bloqueos);
        if let Some(b) = bloqueos.first() {
            super::registrar_bloqueo(&b.motivo, &b.sugerencia);
        }
    }
    codigo
}

/// Clasificación del hook con el estado ya leído (no acepta `SENTINELA_PASAR=1` inline).
pub(super) fn hook_claude_con(comando: &str, estado: &Estado) -> i32 {
    hook_claude_nivel(comando, estado, 0)
}

/// Devuelve `2` en modo bloqueo al primer bloqueo; en aviso imprime todos y devuelve `0`.
fn hook_claude_nivel(comando: &str, estado: &Estado, prof: u8) -> i32 {
    if !estado.activo { return 0; }
    let mut bloqueos = Vec::new();
    recolectar_bloqueos(comando, prof, &mut bloqueos);
    if bloqueos.is_empty() { return 0; }
    if estado.modo == "bloqueo" {
        let b = &bloqueos[0];
        eprintln!("guardia: {}. Usa: {} (o SENTINELA_PASAR=1 fuera de inline)", b.motivo, b.sugerencia);
        return 2;
    }
    for b in &bloqueos {
        eprintln!("guardia: aviso: {}. Usa: {}", b.motivo, b.sugerencia);
    }
    0
}

fn recolectar_bloqueos(texto: &str, prof: u8, salida: &mut Vec<Bloqueo>) {
    for segmento in segmentos(texto) {
        let tokens = tokenizar(&segmento);
        recolectar_en_tokens(&tokens, prof, salida);
    }
}

fn recolectar_en_tokens(tokens: &[String], prof: u8, salida: &mut Vec<Bloqueo>) {
    let tokens = desenvolver_prefijos(tokens);
    if tokens.is_empty() { return; }
    if let Some(bloqueo) = clasificar(tokens) {
        salida.push(bloqueo);
        return;
    }
    if prof >= 2 { return; }
    if let Some(sub) = payload_subshell(tokens) {
        recolectar_bloqueos(&sub, prof + 1, salida);
        return;
    }
    if let Some(sub) = payload_run(tokens) {
        if let Some(b) = bloqueo_en_payload(&sub, 0) {
            salida.push(b);
            return;
        }
        let mut del_run = Vec::new();
        recolectar_bloqueos(&sub, prof + 1, &mut del_run);
        let primero = tokenizar(&sub).first().map(|t| base(t)).unwrap_or_default();
        for mut b in del_run {
            if RED.contains(&primero.as_str()) {
                b.motivo = format!("{primero} dentro de sentinela run está bloqueado");
                b.sugerencia = "sentinela run -- <comando directo en la 66>".to_owned();
            } else {
                b.motivo = b.motivo.replacen(" en el portátil", " dentro de sentinela run", 1);
            }
            salida.push(b);
        }
    }
}

/// Payload real de `sentinela run [flags] -- <comando...>` (o sin `--`, saltando flags).
fn payload_run(tokens: &[String]) -> Option<String> {
    if tokens.first().map(|t| base(t)).as_deref() != Some("sentinela") { return None; }
    if tokens.get(1).map(|t| base(t)).as_deref() != Some("run") { return None; }
    let resto = if let Some(pos) = tokens.iter().position(|t| t == "--") {
        &tokens[pos + 1..]
    } else {
        let mut i = 2;
        while i < tokens.len() && tokens[i].starts_with('-') { i += 1; }
        &tokens[i..]
    };
    (!resto.is_empty()).then(|| resto.join(" "))
}

/// SG-32: dentro de `sentinela run` no se duerme (`sleep`), no se desacopla trabajo con
/// `tmux new-session`/`new` y no se oculta el comando en `base64 -d`. Mira subshells `bash -c`.
fn bloqueo_en_payload(texto: &str, prof: u8) -> Option<Bloqueo> {
    for segmento in segmentos(texto) {
        let tokens = tokenizar(&segmento);
        let resto = desenvolver_prefijos(&tokens);
        if resto.is_empty() { continue; }
        let primero = base(&resto[0]);
        let bloq = |motivo: &str, sug: &str| Some(Bloqueo { motivo: motivo.to_owned(), sugerencia: sug.to_owned() });
        if matches!(primero.as_str(), "sleep" | "start-sleep") {
            return bloq("no se duerme dentro de cm-heavy", "espera en el portátil y haz una lectura puntual (`tail`/`sentinela logs`)");
        }
        if primero == "tmux" && resto.get(1).is_some_and(|t| t.to_ascii_lowercase().starts_with("new")) {
            return bloq("prohibido desacoplar trabajo en la 66 con `tmux new-session`", "sentinela cargo <args> o sentinela run --colab -- <comando>; para servidores, sentinela up");
        }
        let decodifica = resto.iter().skip(1).any(|t| {
            let b = t.to_ascii_lowercase();
            b == "--decode" || (b.starts_with("-d") && !b.starts_with("--"))
        });
        if primero == "base64" && decodifica {
            return bloq("comando codificado en base64 dentro de sentinela run", "pasa el comando directo por `sentinela cargo` o `sentinela run --colab -- ...`");
        }
        if prof < 2 {
            if let Some(sub) = payload_subshell(resto) {
                if let Some(b) = bloqueo_en_payload(&sub, prof + 1) { return Some(b); }
            }
        }
    }
    None
}

/// Bloqueo del payload de `sentinela run` para `mando::run` (defensa aunque no pase el hook).
pub fn bloqueo_en_run(comando: &[String]) -> Option<String> {
    if let Some(b) = bloqueo_en_payload(&comando.join(" "), 0) {
        return Some(format!("sentinela run: {}. Usa: {}", b.motivo, b.sugerencia));
    }
    let mut bloqueos = Vec::new();
    recolectar_en_tokens(comando, 0, &mut bloqueos);
    let b = bloqueos.into_iter().next()?;
    let primero = comando.first().map(|t| base(t)).unwrap_or_default();
    let (motivo, sugerencia) = if RED.contains(&primero.as_str()) {
        (
            format!("{primero} dentro de sentinela run está bloqueado"),
            "sentinela run -- <comando directo en la 66>".to_owned(),
        )
    } else {
        (b.motivo.replacen(" en el portátil", " dentro de sentinela run", 1), b.sugerencia)
    };
    Some(format!("sentinela run: {motivo}. Usa: {sugerencia}"))
}

fn payload_subshell(tokens: &[String]) -> Option<String> {
    let primero = base(tokens.first()?);
    if !matches!(primero.as_str(), "bash" | "sh" | "pwsh" | "powershell" | "cmd") { return None; }
    for (idx, t) in tokens.iter().enumerate().skip(1) {
        let baja = t.to_ascii_lowercase();
        if matches!(baja.as_str(), "-c" | "-lc" | "/c" | "-command") {
            let resto = &tokens[idx + 1..];
            if !resto.is_empty() { return Some(resto.join(" ")); }
        }
    }
    None
}
