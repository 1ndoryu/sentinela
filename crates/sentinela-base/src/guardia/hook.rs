//! Hook `PreToolUse`/OpenCode y payloads de `sentinela run` (SG-29).

use super::*;

/// Extrae `tool_input.command` del JSON de `PreToolUse` (Claude Code / DeepSeek).
/// SG-113: cwd/workdir del JSON de PreToolUse (tool_input o raiz), para rutas relativas.
pub fn cwd_de_pretooluse(json: &str) -> Option<String> {
    let valor: serde_json::Value = serde_json::from_str(json).ok()?;
    let busca = |c: &serde_json::Value| ["cwd", "workdir", "workingDirectory"].iter().find_map(|k| c.get(*k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_owned));
    busca(valor.get("tool_input").unwrap_or(&valor)).or_else(|| busca(&valor))
}

pub fn comando_de_pretooluse(json: &str) -> Option<String> {
    let valor: serde_json::Value = serde_json::from_str(json).ok()?;
    valor.get("tool_input")?.get("command")?.as_str().map(str::to_owned)
}

/// Divide la línea en segmentos por operadores fuera de comillas (`&&`, `||`, `;`, `|`, `&`).
pub(super) fn segmentos(linea: &str) -> Vec<String> {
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

pub(super) fn tokenizar(segmento: &str) -> Vec<String> {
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
    let cwd_txt = cwd_de_pretooluse(entrada_json);
    if std::env::var_os("SENTINELA_PASAR").is_some_and(|v| v == "1") {
        // SG-187 F2: el bypass humano no salta el guard de disco.
        if let Some(b) = super::disco::revisar_texto(&comando, cwd_txt.as_deref().map(std::path::Path::new)) {
            eprintln!("{}", mensaje("guardia-disco", &b.motivo, &b.sugerencia, false, ""));
            return 2;
        }
        registrar_bypass(&comando);
        return 0;
    }
    let estado = leer();
    let codigo = hook_claude_con_cwd(&comando, &estado, cwd_txt.as_deref().map(std::path::Path::new));
    if codigo == 2 {
        // SG-37: el motivo queda en guardia-bloqueos.log (sin el comando, por privacidad).
        let mut bloqueos = Vec::new();
        recolectar_bloqueos(&comando, 0, &mut bloqueos, cwd_txt.as_deref().map(std::path::Path::new));
        if let Some(b) = bloqueos.first() {
            super::registrar_bloqueo(&b.motivo, &b.sugerencia);
        }
    }
    codigo
}

/// Clasificación del hook con el estado ya leído (no acepta `SENTINELA_PASAR=1` inline).
#[allow(dead_code)] // lo usan las pruebas; hook_claude entra por hook_claude_con_cwd
pub(super) fn hook_claude_con(comando: &str, estado: &Estado) -> i32 {
    hook_claude_nivel(comando, estado, 0, None)
}

/// SG-113: variante con cwd para resolver rutas relativas de Get-Content/base64.
pub(super) fn hook_claude_con_cwd(comando: &str, estado: &Estado, cwd: Option<&std::path::Path>) -> i32 {
    hook_claude_nivel(comando, estado, 0, cwd)
}

/// Devuelve `2` en modo bloqueo al primer bloqueo; en aviso imprime todos y devuelve `0`.
fn hook_claude_nivel(comando: &str, estado: &Estado, prof: u8, cwd: Option<&std::path::Path>) -> i32 {
    // SG-187 F2: el guard de disco es duro; no lo apaga `[guardia] activo=false` ni `modo=aviso`.
    if let Some(b) = super::disco::revisar_texto(comando, cwd) {
        eprintln!("{}", mensaje("guardia-disco", &b.motivo, &b.sugerencia, false, ""));
        return 2;
    }
    if !estado.activo { return 0; }
    let mut bloqueos = Vec::new();
    recolectar_bloqueos(comando, prof, &mut bloqueos, cwd);
    if bloqueos.is_empty() { return 0; }
    if estado.modo == "bloqueo" {
        let b = &bloqueos[0];
        eprintln!("{}", mensaje(b.regla, &b.motivo, &b.sugerencia, false, "(o SENTINELA_PASAR=1 fuera de inline)"));
        return 2;
    }
    for b in &bloqueos {
        eprintln!("{}", mensaje(b.regla, &b.motivo, &b.sugerencia, true, ""));
    }
    0
}

/// Intención de una regla (`H153` (2)): qué debe hacer el agente tras el bloqueo.
pub(super) fn intencion(regla: &str) -> &'static str {
    match regla {
        "guardia-secretos" | "guardia-pipa-shell" | "guardia-payload-curl-sh" => "manual_only",
        "guardia-politica" | "guardia-politica-protegida" => "manual_only",
        "guardia-git" | "guardia-payload-sleep" | "guardia-payload-tmux" => "hard_stop",
        "guardia-borrado" | "guardia-salida-grande" | "guardia-payload-find" => "scope_down",
        _ => "use_alternative",
    }
}

/// Línea de bloqueo/aviso con id de regla e intención (`H153` (2)); `escape` es el sufijo humano.
pub(super) fn mensaje(regla: &str, motivo: &str, sugerencia: &str, aviso: bool, escape: &str) -> String {
    let (pre, suf) = (if aviso { "guardia: aviso: " } else { "guardia: " }, if escape.is_empty() { String::new() } else { format!(" {escape}") });
    format!("{pre}{motivo}. Usa: {sugerencia} [regla: {regla}; intencion: {}]{suf}", intencion(regla))
}

pub(super) fn recolectar_bloqueos(texto: &str, prof: u8, salida: &mut Vec<Bloqueo>, cwd: Option<&std::path::Path>) {
    recolectar_bloqueos_con(texto, prof, salida, cwd, true);
}

fn recolectar_bloqueos_con(texto: &str, prof: u8, salida: &mut Vec<Bloqueo>, cwd: Option<&std::path::Path>, local: bool) {
    if prof == 0 && !super::espera::es_run_o_heavy(texto) {
        if let Some(b) = super::espera::bloqueo_polling_portatil(texto) {
            salida.push(b);
            return;
        }
    }
    for segmento in segmentos(texto) {
        let tokens = tokenizar(&segmento);
        recolectar_en_tokens(&tokens, prof, salida, cwd, local);
    }
}

fn recolectar_en_tokens(tokens: &[String], prof: u8, salida: &mut Vec<Bloqueo>, cwd: Option<&std::path::Path>, local: bool) {
    let efectivo = desenvolver_prefijos(tokens);
    if efectivo.is_empty() { return; }
    if let Some(bloqueo) = clasificar_en(efectivo, cwd) {
        if local && super::cuota::es_pesado_local(efectivo) {
            if let Some(b) = super::disco::evaluar_pesado_local(tokens, cwd) { salida.push(b); }
            return;
        }
        salida.push(bloqueo);
        return;
    }
    if prof >= 2 { return; }
    if let Some(sub) = payload_subshell(efectivo) {
        recolectar_bloqueos_con(&sub, prof + 1, salida, cwd, local);
        return;
    }
    if let Some(sub) = super::payload::payload_heavy(efectivo) {
        // SG-96: heavy -- npx/npm se inspecciona como cualquier comando directo.
        recolectar_bloqueos_con(&sub, prof + 1, salida, cwd, local);
        return;
    }
    if let Some((sub, es_colab)) = super::payload::payload_run_colab(efectivo) {
        // SG-96: el typecheck ligero dentro de run esta permitido (corre en la 66 sin cm-heavy).
        if !es_colab && es_typecheck_ligero(&tokenizar(&sub)) { return; }
        if es_colab {
            if let Some(b) = super::lectura_pura::bloqueo_lectura_pura_colab(efectivo, &sub) {
                salida.push(b);
                return;
            }
        }
        if let Some(b) = bloqueo_en_payload_con(&sub, 0, es_colab) {
            salida.push(b);
            return;
        }
        // SG-133: con `--colab` el payload se inspecciona igual (git destructivo, rm de
        // glory-target, ssh, SENTINELA_PASAR inline); solo se eximen las reglas de carga
        // local (SG-83: `npm ci`/`npx`/`cargo` ya no corren en el portatil ni en la 66).
        let mut del_run = Vec::new();
        recolectar_bloqueos_con(&sub, prof + 1, &mut del_run, cwd, false);
        let primero = tokenizar(&sub).first().map(|t| base(t)).unwrap_or_default();
        for mut b in del_run {
            if es_colab && es_carga_local(&primero, &b) { continue; }
            if RED.contains(&primero.as_str()) {
                b.motivo = format!("{primero} dentro de sentinela run está bloqueado");
                b.sugerencia = "sentinela run -- <comando directo en la 66>".to_owned();
            } else {
                b.motivo = b.motivo.replacen(" en el portátil", if es_colab { " dentro de sentinela run --colab" } else { " dentro de sentinela run" }, 1);
            }
            salida.push(b);
        }
    }
}


/// SG-133: bloqueo que solo protege la carga local (no la seguridad): en `run --colab` el
/// trabajo ya corre remoto, asi que estos se eximen; el resto (git, ssh, rm, prod) no.
fn es_carga_local(primero: &str, b: &Bloqueo) -> bool {
    if super::PESADOS.contains(&primero) || matches!(primero, "npm" | "npx" | "pnpm" | "yarn") { return true; }
    // cmake/ninja/msbuild/tauri/pytest/bun/deno son trabajo, no via paralela: su bloqueo
    // de flujo (`directo no debe usarse fuera del flujo`) no aplica dentro de Colab.
    matches!(primero, "cmake" | "ninja" | "msbuild" | "tauri" | "pytest" | "bun" | "deno")
        && b.motivo.contains("fuera del flujo del taller")
}

/// SG-96: typecheck ligero permitido DENTRO de sentinela run: tsc con --noEmit (con o sin
/// envoltorio npx) o npm/pnpm/yarn run typecheck. Fuera de run sigue bloqueado con su sugerencia.
fn es_typecheck_ligero(tokens: &[String]) -> bool {
    let bases: Vec<String> = tokens.iter().map(|t| base(t)).collect();
    if bases.iter().any(|b| b == "tsc") && tokens.iter().any(|t| t == "--noEmit") { return true; }
    matches!(bases.first().map(String::as_str), Some("npm" | "pnpm" | "yarn"))
        && tokens.windows(2).any(|w| base(&w[0]) == "run" && matches!(base(&w[1]).as_str(), "typecheck" | "type-check"))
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
        if destino_sh { return Some(Bloqueo { regla: "guardia-payload-curl-sh", motivo: "ejecutar con `curl | sh` dentro de sentinela run".to_owned(), sugerencia: "descarga el script, revísalo y córrelo con `sentinela run --colab -- bash <script>`".to_owned() }); }
    }
    for segmento in segmentos(texto) {
        let tokens = tokenizar(&segmento);
        let resto = desenvolver_prefijos(&tokens);
        if resto.is_empty() { continue; }
        let primero = base(&resto[0]);
        let bloq = |regla: &'static str, motivo: &str, sug: &str| Some(Bloqueo { regla, motivo: motivo.to_owned(), sugerencia: sug.to_owned() });
        if matches!(primero.as_str(), "sleep" | "start-sleep") {
            return bloq("guardia-payload-sleep", "no se duerme dentro de cm-heavy", "espera en el portátil y haz una lectura puntual (`tail`/`sentinela logs`)");
        }
        if primero == "tmux" && resto.get(1).is_some_and(|t| t.to_ascii_lowercase().starts_with("new")) {
            return bloq("guardia-payload-tmux", "prohibido desacoplar trabajo en la 66 con `tmux new-session`", "sentinela cargo <args> o sentinela run --colab -- <comando>; para servidores, sentinela up");
        }
        // SG-85: `find` sin acotar recorre la réplica entera bajo cm-heavy; se acota con rutas concretas.
        if primero == "find" && !permitir_find && !find_acotado(resto) {
            return bloq("guardia-payload-find", "`find` sin acotar dentro de sentinela run", "acota la búsqueda (ruta concreta) o usa `rg --files <ruta>`");
        }
        // SG-85: `curl | sh` ejecuta red sin revisión; pasa por `--colab` o descarga y revisa antes.
        let es_tuberia_sh = resto.iter().position(|t| t == "|").is_some_and(|p| resto[p + 1..].iter().any(|t| matches!(base(t).as_str(), "sh" | "bash")));
        if matches!(primero.as_str(), "curl" | "wget") && es_tuberia_sh {
            return bloq("guardia-payload-curl-sh", "ejecutar con `curl | sh` dentro de sentinela run", "descarga el script, revísalo y córrelo con `sentinela run --colab -- bash <script>`");
        }
        // SG-85: escrituras en rutas sensibles del taller (binarios/config) no van por run suelto.
        let redirige_sensible = resto.iter().enumerate().any(|(k, t)| t.starts_with('>') && (ruta_sensible(t) || resto.get(k + 1).is_some_and(|n| ruta_sensible(n))));
        let escribe_sensible = redirige_sensible || (resto.iter().any(|t| ruta_sensible(t)) && matches!(primero.as_str(), "cp" | "mv" | "install" | "tee" | "rsync" | "touch" | "mkdir" | "ln"));
        if escribe_sensible {
            return bloq("guardia-payload-escritura", "escritura en ruta sensible (~/.local/bin, ~/.config) dentro de sentinela run", "instala con el flujo previsto (sentinela app/self-install o coolify-manager)");
        }
        // SG-134/SG-166: base64 con salida a archivo es trabajo legitimo (no vuelca a la salida);
        // sin redireccion sigue bloqueado (con o sin espacios tras `>`: `>out.bin` y `> out.bin`
        // cuentan igual). Codificar a archivo es la via de la bajada por trozos de build-web.
        if primero == "base64" {
            let redirige = resto.iter().any(|t| t == ">" || t == ">>" || (t.starts_with('>') && t.chars().nth(1).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '/' | '\\' | '-' | '_' | '$' | '~'))));
            if !redirige {
                return bloq("guardia-payload-base64", "base64 dentro de sentinela run sin salida a archivo", "redirige a archivo (`> archivo.b64`), o usa `sentinela run --out` / `sentinela leer`");
            }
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
    recolectar_en_tokens(comando, 0, &mut bloqueos, None, false);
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

/// SG-113: salidas gigantes que cuelgan al agente (caso 2026-12-23): Get-Content -Tail sobre
/// archivo grande o destino de redireccion, y base64 de archivo grande sin redirigir a fichero.
pub(super) fn bloqueo_salida_grande(tokens: &[String], cwd: Option<&std::path::Path>) -> Option<Bloqueo> {
    let primero = tokens.first().map(|t| base(t)).unwrap_or_default();
    if matches!(primero.as_str(), "get-content" | "gc") { return bloqueo_get_content(tokens, cwd); }
    if primero == "base64" { return bloqueo_base64(tokens, cwd); }
    // SG-134: `cat` de archivo grande (o de linea gigante) inline vuelca MB a la salida.
    if primero == "cat" {
        let fichero = primer_fichero(tokens)?;
        let ruta = resolver_ruta(&fichero, cwd);
        if std::fs::metadata(&ruta).is_ok_and(|m| m.len() > 1_000_000 || linea_supera(&ruta, 65_536)) {
            return Some(Bloqueo { regla: "guardia-salida-grande", motivo: "cat de archivo grande vuelca MB a la salida".to_owned(), sugerencia: format!("sentinela leer {fichero} --tail 40") });
        }
    }
    None
}

fn resolver_ruta(fichero: &str, cwd: Option<&std::path::Path>) -> std::path::PathBuf {
    let p = std::path::Path::new(fichero);
    if p.is_absolute() { return p.to_path_buf(); }
    // Empuje por componentes sobre la base canonizada (la regla path-join-sin-canonicalize).
    let base = cwd.map(|c| c.canonicalize().unwrap_or_else(|_| c.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
    let mut out = base;
    for comp in p.components() {
        match comp {
            std::path::Component::Normal(s) => out.push(s),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => { out.pop(); }
            _ => return out,
        }
    }
    out
}

/// Primer token que no es flag (saltando el valor de -Tail/-TotalCount/-First/-Last).
fn primer_fichero(tokens: &[String]) -> Option<String> {
    let mut i = 1usize;
    while i < tokens.len() {
        let t = tokens[i].as_str();
        if matches!(t.to_ascii_lowercase().as_str(), "-tail" | "-totalcount" | "-first" | "-last") { i += 2; continue; }
        if t.starts_with('-') { i += 1; continue; }
        return Some(t.to_owned());
    }
    None
}

/// SG-113: true si alguna linea supera el limite (streaming por trozos, sin guardar lineas).
fn linea_supera(ruta: &std::path::Path, limite: usize) -> bool {
    use std::io::Read as _;
    let Ok(mut f) = std::fs::File::open(ruta) else { return false };
    let mut trozo = [0u8; 65536];
    let mut actual = 0usize;
    loop {
        match f.read(&mut trozo) {
            Ok(0) => return actual > limite,
            Ok(n) => if trozo_supera_linea(&trozo[..n], &mut actual, limite) { return true; },
            Err(_) => return false,
        }
    }
}

/// Escanea un trozo llevando la cuenta de la linea en curso; true si supera el limite.
fn trozo_supera_linea(trozo: &[u8], actual: &mut usize, limite: usize) -> bool {
    for b in trozo {
        *actual += 1;
        if *b == b'\n' { if *actual - 1 > limite { return true; } *actual = 0; }
        if *actual > limite { return true; }
    }
    false
}

fn bloqueo_get_content(tokens: &[String], cwd: Option<&std::path::Path>) -> Option<Bloqueo> {
    // SG-134: sin cota (-Tail/-TotalCount/-First/-Last) Get-Content vuelca el archivo entero;
    // SG-170: si el archivo existe y es <= 256 KB sin linea gigante, leerlo entero es seguro.
    let mut n_tail = 40usize;
    let mut cota: Option<usize> = None;
    for (i, t) in tokens.iter().enumerate() {
        if ["-tail", "-totalcount", "-first", "-last"].iter().any(|f| t.eq_ignore_ascii_case(f)) {
            cota = tokens.get(i + 1).and_then(|s| s.parse::<usize>().ok()).or(Some(usize::MAX));
            if t.eq_ignore_ascii_case("-tail") { if let Some(v) = tokens.get(i + 1).and_then(|s| s.parse::<usize>().ok()) { n_tail = v; } }
        }
    }
    let fichero = primer_fichero(tokens)?;
    let ruta = resolver_ruta(&fichero, cwd);
    if let Ok(meta) = std::fs::metadata(&ruta) {
        if meta.len() > 256 * 1024 || linea_supera(&ruta, 65_536) {
            return Some(Bloqueo { regla: "guardia-salida-grande", motivo: "Get-Content sobre archivo grande o linea gigante se cuelga en PowerShell".to_owned(), sugerencia: format!("sentinela leer {fichero} --tail {n_tail}") });
        }
        return None;
    }
    if cota.is_none_or(|n| n > 1000) {
        return Some(Bloqueo { regla: "guardia-salida-grande", motivo: "Get-Content sin cota de lineas vuelca el archivo entero".to_owned(), sugerencia: format!("sentinela leer {fichero} --tail 40") });
    }
    let destino = tokens.windows(2).any(|w| (w[0] == ">" || w[0] == ">>") && w[1] == fichero);
    if destino {
        return Some(Bloqueo { regla: "guardia-salida-grande", motivo: "Get-Content -Tail sobre archivo grande se cuelga en PowerShell".to_owned(), sugerencia: format!("sentinela leer {fichero} --tail {n_tail}") });
    }
    None
}

fn bloqueo_base64(tokens: &[String], cwd: Option<&std::path::Path>) -> Option<Bloqueo> {
    let decodifica = tokens.iter().any(|t| t == "-d" || t == "--decode" || (t.starts_with('-') && !t.starts_with("--") && t[1..].chars().any(|c| c == 'd')));
    if decodifica || tokens.iter().any(|t| t == ">") { return None; }
    let fichero = primer_fichero(tokens)?;
    let ruta = resolver_ruta(&fichero, cwd);
    if std::fs::metadata(&ruta).is_ok_and(|m| m.len() > 1_000_000) {
        return Some(Bloqueo { regla: "guardia-salida-grande", motivo: "base64 de archivo grande sin redireccion vuelca MB a la salida".to_owned(), sugerencia: format!("base64 {fichero} > {fichero}.b64 (o sentinela run --colab --out)") });
    }
    None
}

pub(super) fn payload_subshell(tokens: &[String]) -> Option<String> {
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
