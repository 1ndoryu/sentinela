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
pub fn desenvolver_prefijos(tokens: &[String]) -> &[String] {
    let mut i = 0;
    loop {
        while i < tokens.len() && es_asignacion(&tokens[i]) { i += 1; }
        let Some(tok) = tokens.get(i) else { break };
        let Some(j) = saltar_prefijo(&base(tok), tokens, i) else { break };
        if j <= i { break; }
        i = j;
    }
    let i = i.min(tokens.len());
    &tokens[i..]
}

/// Salta opciones de un prefijo neutro: `--` corta y las opciones con valor consumen dos tokens.
fn saltar_opciones(tokens: &[String], mut i: usize, con_valor: &[&str], asignaciones: bool) -> usize {
    while i < tokens.len() {
        let b = tokens[i].as_str();
        if asignaciones && es_asignacion(b) { i += 1; continue; }
        if b == "--" { return i + 1; }
        if con_valor.contains(&b) { i += 2; continue; }
        if b.starts_with('-') { i += 1; continue; }
        break;
    }
    i
}

/// Devuelve el índice del comando real tras un prefijo neutro, o `None` si `nombre` no lo es.
fn saltar_prefijo(nombre: &str, tokens: &[String], i: usize) -> Option<usize> {
    let j = i + 1;
    match nombre {
        "env" => Some(saltar_opciones(tokens, j, &["-u", "--unset", "-C", "--chdir", "-S", "--split-string"], true)),
        "timeout" => {
            let k = saltar_opciones(tokens, j, &["-k", "--kill-after", "-s", "--signal"], false);
            Some((k + 1).min(tokens.len()))
        }
        "nice" => Some(saltar_opciones(tokens, j, &["-n", "--adjustment"], false)),
        "ionice" | "stdbuf" => Some(saltar_opciones(
            tokens, j,
            &["-c", "-n", "-p", "-P", "-u", "-i", "-o", "-e", "--input", "--output", "--error", "--class", "--classdata"],
            false,
        )),
        "time" => Some(saltar_opciones(tokens, j, &["-f", "-o", "--format", "--output"], false)),
        "command" => {
            if tokens.get(j).is_some_and(|t| t.as_str() == "-v" || t.as_str() == "-V") {
                Some(i)
            } else {
                Some(saltar_opciones(tokens, j, &[], false))
            }
        }
        "exec" | "nohup" | "setsid" => Some(saltar_opciones(tokens, j, &[], false)),
        "xargs" => Some(saltar_opciones(
            tokens, j,
            &["-a", "--arg-file", "-d", "--delimiter", "-E", "--eof", "-I", "--replace", "-L", "--max-lines",
              "-n", "--max-args", "-P", "--max-procs", "-s", "--max-chars"],
            false,
        )),
        _ => None,
    }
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
    if let Some(sub) = payload_heavy(tokens) {
        // SG-96: heavy -- npx/npm se inspecciona como cualquier comando directo.
        recolectar_bloqueos(&sub, prof + 1, salida);
        return;
    }
    if let Some((sub, es_colab)) = payload_run_colab(tokens) {
        // SG-96: el typecheck ligero dentro de run esta permitido (corre en la 66 sin cm-heavy).
        if !es_colab && es_typecheck_ligero(&tokenizar(&sub)) { return; }
        if let Some(b) = bloqueo_en_payload_con(&sub, 0, es_colab) {
            salida.push(b);
            return;
        }
        // SG-83: con `--colab` el payload no corre en la 66: `npm ci`/`npx` están permitidos.
        if es_colab { return; }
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

/// SG-96: typecheck ligero permitido DENTRO de sentinela run: tsc con --noEmit (con o sin
/// envoltorio npx) o npm/pnpm/yarn run typecheck. Fuera de run sigue bloqueado con su sugerencia.
fn es_typecheck_ligero(tokens: &[String]) -> bool {
    let bases: Vec<String> = tokens.iter().map(|t| base(t)).collect();
    if bases.iter().any(|b| b == "tsc") && tokens.iter().any(|t| t == "--noEmit") { return true; }
    matches!(bases.first().map(String::as_str), Some("npm" | "pnpm" | "yarn"))
        && tokens.windows(2).any(|w| base(&w[0]) == "run" && matches!(base(&w[1]).as_str(), "typecheck" | "type-check"))
}

/// SG-96: payload de sentinela heavy (tras -- o saltando flags): tambien se inspecciona.
fn payload_heavy(tokens: &[String]) -> Option<String> {
    if tokens.first().map(|t| base(t)).as_deref() != Some("sentinela") { return None; }
    if tokens.get(1).map(|t| base(t)).as_deref() != Some("heavy") { return None; }
    let resto: &[String] = if let Some(pos) = tokens.iter().position(|t| t == "--") {
        &tokens[pos + 1..]
    } else {
        let mut i = 2usize;
        while i < tokens.len() && tokens[i].starts_with('-') { i += 1; }
        &tokens[i..]
    };
    (!resto.is_empty()).then(|| resto.join(" "))
}

/// Payload real de sentinela run (o sin --, saltando flags).
/// SG-83: además del payload, si el `run` lleva `--colab` (su carga ya no corre en la 66).
pub(super) fn payload_run_colab(tokens: &[String]) -> Option<(String, bool)> {
    if tokens.first().map(|t| base(t)).as_deref() != Some("sentinela") { return None; }
    if tokens.get(1).map(|t| base(t)).as_deref() != Some("run") { return None; }
    let es_colab = tokens.iter().any(|t| t == "--colab");
    let resto = if let Some(pos) = tokens.iter().position(|t| t == "--") {
        &tokens[pos + 1..]
    } else {
        let mut i = 2;
        while i < tokens.len() && tokens[i].starts_with('-') { i += 1; }
        &tokens[i..]
    };
    (!resto.is_empty()).then(|| (resto.join(" "), es_colab))
}

/// SG-32: dentro de `sentinela run` no se duerme (`sleep`), no se desacopla trabajo con
/// `tmux new-session`/`new` y no se oculta el comando en `base64 -d`. Mira subshells `bash -c`.
pub(super) fn bloqueo_en_payload(texto: &str, prof: u8) -> Option<Bloqueo> {
    bloqueo_en_payload_con(texto, prof, false)
}

/// SG-96: permitir_find = el run va a Colab; el find acotado tambien pasa siempre.
fn bloqueo_en_payload_con(texto: &str, prof: u8, permitir_find: bool) -> Option<Bloqueo> {
    // SG-85: la tubería se comprueba entera (`curl … | sh`): los segmentos la cortan en dos.
    let partes: Vec<&str> = texto.split('|').collect();
    if partes.len() > 1 && (partes[0].contains("curl") || partes[0].contains("wget")) {
        let destino_sh = partes[1..].iter().any(|p| { let t = tokenizar(p); t.first().is_some_and(|x| matches!(base(x).as_str(), "sh" | "bash")) });
        if destino_sh { return Some(Bloqueo { motivo: "ejecutar con `curl | sh` dentro de sentinela run".to_owned(), sugerencia: "descarga el script, revísalo y córrelo con `sentinela run --colab -- bash <script>`".to_owned() }); }
    }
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
        // SG-85: `find` sin acotar recorre la réplica entera bajo cm-heavy; se acota con rutas concretas.
        if primero == "find" && !permitir_find && !find_acotado(resto) {
            return bloq("`find` sin acotar dentro de sentinela run", "acota la búsqueda (ruta concreta) o usa `rg --files <ruta>`");
        }
        // SG-85: `curl | sh` ejecuta red sin revisión; pasa por `--colab` o descarga y revisa antes.
        let es_tuberia_sh = resto.iter().position(|t| t == "|").is_some_and(|p| resto[p + 1..].iter().any(|t| matches!(base(t).as_str(), "sh" | "bash")));
        if matches!(primero.as_str(), "curl" | "wget") && es_tuberia_sh {
            return bloq("ejecutar con `curl | sh` dentro de sentinela run", "descarga el script, revísalo y córrelo con `sentinela run --colab -- bash <script>`");
        }
        // SG-85: escrituras en rutas sensibles del taller (binarios/config) no van por run suelto.
        let redirige_sensible = resto.iter().enumerate().any(|(k, t)| t.starts_with('>') && (ruta_sensible(t) || resto.get(k + 1).is_some_and(|n| ruta_sensible(n))));
        let escribe_sensible = redirige_sensible || (resto.iter().any(|t| ruta_sensible(t)) && matches!(primero.as_str(), "cp" | "mv" | "install" | "tee" | "rsync" | "touch" | "mkdir" | "ln"));
        if escribe_sensible {
            return bloq("escritura en ruta sensible (~/.local/bin, ~/.config) dentro de sentinela run", "instala con el flujo previsto (sentinela app/self-install o coolify-manager)");
        }
        if primero == "base64" && decodifica {
            return bloq("comando codificado en base64 dentro de sentinela run", "pasa el comando directo por `sentinela cargo` o `sentinela run --colab -- ...`");
        }
        if prof < 2 {
            if let Some(sub) = payload_subshell(resto) {
                if let Some(b) = bloqueo_en_payload_con(&sub, prof + 1, permitir_find) { return Some(b); }
            }
        }
    }
    None
}

/// Bloqueo del payload de `sentinela run` para `mando::run` (defensa aunque no pase el hook).
/// SG-85: rutas del taller que `run` no debe escribir (binarios y config del portátil/66).
fn ruta_sensible(token: &str) -> bool {
    [".local/bin", ".config"].iter().any(|p| token.contains(p)) && (token.contains('~') || token.contains("$HOME") || token.contains("$home"))
}

/// SG-96: find con ruta concreta (no . ni / ni ~) no recorre la replica entera.
fn find_acotado(resto: &[String]) -> bool {
    resto.iter().skip(1).find(|t| !t.starts_with('-'))
        .is_some_and(|p| !matches!(p.as_str(), "." | "/" | "~" | "$HOME" | "${HOME}" | "*" | ".."))
}

pub fn bloqueo_en_run(comando: &[String]) -> Option<String> {
    // SG-96: el typecheck ligero dentro de run no se bloquea a si mismo.
    if es_typecheck_ligero(comando) { return None; }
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
