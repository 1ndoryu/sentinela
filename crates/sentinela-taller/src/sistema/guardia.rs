/*! Guard global de comandos pesados (§3.13): un solo interruptor, en la config.

[por que global y no un shim por repo] Los bloqueos por proyecto (`guard-plantillas`) se
desincronizaban entre repos y nadie sabía cuál estaba activo. Aquí hay un único estado,
`~/.config/sentinela/config.toml`, y una marca legible por cualquier wrapper.

[por que la marca además del TOML] Un `node` que solo quiere preguntar «¿puedo lanzar esto?»
no debería parsear TOML: lee un archivo de una línea.

[por que `comprobar` no ejecuta nada] El intercepto vive en el shell del portátil (ver
`scripts/guardia.bash` y `scripts/guardia.ps1`): cada comando escrito pasa por aquí antes de
lanzarse. Este verbo solo clasifica y responde en una línea con el comando exacto a usar; quien
lanza sigue siendo la shell, y con `SENTINELA_PASAR=1` el humano pasa sin tocar el guard. */

use std::path::PathBuf;

use crate::config;

/// Lo que dice la config sobre el guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estado {
    pub activo: bool,
    pub modo: String,
}

impl Estado {
    /// Texto para la marca y para la pantalla.
    pub fn etiqueta(&self) -> String {
        if self.activo { self.modo.clone() } else { "off".to_owned() }
    }
}

/// `~/.local/share/sentinela/guardia.estado`: una línea (`aviso`, `bloqueo` u `off`).
pub fn marca() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").map_or_else(
        || match std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            Some(casa) => PathBuf::from(casa).join(".local").join("share"),
            None => PathBuf::from(".local/share"),
        },
        PathBuf::from,
    );
    base.join("sentinela").join("guardia.estado")
}

/// Lee el estado de la config; sin `[guardia]`, el guard está encendido en `aviso`.
pub fn leer() -> Estado {
    let Ok(texto) = std::fs::read_to_string(config::ruta_config()) else {
        return Estado { activo: true, modo: "aviso".to_owned() };
    };
    let Ok(valor) = toml::from_str::<toml::Value>(&texto) else {
        return Estado { activo: true, modo: "aviso".to_owned() };
    };
    let tabla = valor.get("guardia");
    Estado {
        activo: tabla.and_then(|t| t.get("activo")).and_then(toml::Value::as_bool).unwrap_or(true),
        modo: tabla
            .and_then(|t| t.get("modo"))
            .and_then(toml::Value::as_str)
            .unwrap_or("aviso")
            .to_owned(),
    }
}

/// Quita la sección `[guardia]` de un TOML escrito a mano, sin tocar el resto del archivo.
fn sin_seccion(texto: &str) -> String {
    let mut fuera = Vec::new();
    let mut dentro = false;
    for linea in texto.lines() {
        let recortada = linea.trim();
        // Una cabecera `[...]` distinta cierra la sección; los comentarios y las claves no.
        if recortada.starts_with('[') && recortada.ends_with(']') {
            dentro = recortada == "[guardia]";
        }
        if !dentro { fuera.push(linea); }
    }
    // Se conserva el salto final: un archivo sin él cambia de hash en cada escritura.
    let mut salida = fuera.join("\n");
    if !salida.ends_with('\n') { salida.push('\n'); }
    salida
}

/// Escribe `[guardia]` en la config y deja la marca de una línea.
fn guardar(activo: bool, modo: &str) -> anyhow::Result<()> {
    let ruta = config::ruta_config();
    let texto = std::fs::read_to_string(&ruta)
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    let mut nuevo = sin_seccion(&texto);
    nuevo.push_str(&format!("\n[guardia]\nactivo = {activo}\nmodo = \"{modo}\"\n"));
    std::fs::write(&ruta, nuevo.as_bytes())
        .map_err(|e| anyhow::anyhow!("no se pudo escribir {}: {e}", ruta.display()))?;
    dejar_marca(&Estado { activo, modo: modo.to_owned() });
    Ok(())
}

/// `sentinela guardia on | off | estado`. `msg` es el modo que se fija al encender.
pub fn fijar(accion: &str) -> anyhow::Result<()> {
    let actual = leer();
    let (activo, modo) = match accion {
        "on" => (true, actual.modo.clone()),
        "off" => (false, actual.modo),
        otra => anyhow::bail!("acción '{otra}': usa on, off o estado"),
    };
    guardar(activo, &modo)?;
    println!("guardia: {}", if activo { "on".to_owned() } else { "off".to_owned() });
    println!("siguiente: sentinela run -- <comando> sigue siendo el único canal pesado");
    Ok(())
}

/// `sentinela guardia modo aviso|bloqueo`: cambia el modo y enciende el guard.
pub fn fijar_modo(modo: Option<&str>) -> anyhow::Result<()> {
    let modo = modo.unwrap_or("");
    if modo != "aviso" && modo != "bloqueo" {
        anyhow::bail!("modo '{modo}': usa aviso o bloqueo");
    }
    guardar(true, modo)?;
    println!("guardia: on ({modo})");
    Ok(())
}

/// Escribe la marca de una línea para los wrappers; si falla, no se rompe el comando.
fn dejar_marca(estado: &Estado) {
    let ruta = marca();
    if let Some(padre) = ruta.parent() { let _ = std::fs::create_dir_all(padre); }
    let _ = std::fs::write(&ruta, format!("{}\n", estado.etiqueta()));
}

/// Estado legible y el comando siguiente exacto.
pub fn estado() -> i32 {
    let estado = leer();
    dejar_marca(&estado);
    println!("guardia: {} ({})", if estado.activo { "on" } else { "off" }, estado.modo);
    println!("marca: {}", marca().display());
    if !estado.activo {
        println!("siguiente: sentinela guardia on");
    } else if estado.modo == "bloqueo" {
        println!("siguiente: sentinela run -- <comando> (un comando pesado fuera de `run` se rechaza)");
    }
    0
}

/// Binarios pesados en el portátil: compilan o prueban, y por contrato van al taller (§3.13).
/// Solo el nombre (sin ruta); un `cargo` de `~/.cargo/bin` también entra.
const PESADOS: &[&str] = &["cargo", "rustc", "vitest", "tsc", "eslint", "clippy-driver", "nextest", "vite"];

/// SSH y transferencia directa: el taller va por `sentinela`; producción, por `coolify-manager`.
const RED: &[&str] = &["ssh", "scp", "sftp"];

/// Herramientas retiradas (legacy): se redirigen a `sentinela`.
const LEGACY: &[&str] = &["workspace-manager", "glory-sentinel", "varsense", "arranque"];

/// Subcomandos de `npm`/`npx` que compilan o prueban aunque el binario ejecutado sea ligero
/// (`npx vitest run`, `npm exec tsc`): mandan el segundo y el tercer token, no solo el primero.
const NPM_EJECUTA: &[&str] = &["vitest", "tsc", "eslint", "jest", "playwright"];

/// `npm`/`npx`/`pnpm`/`yarn` con subcomando pesado (`test`, `run`, `ci`, `exec`, `dlx`, `install`).
const NPM_PESADOS: &[&str] = &["test", "ci", "exec", "dlx", "install"];

/// ¿Un token intermedio es un ejecutable pesado tras `npm exec`/`npx`? Mira los dos primeros
/// tokens tras el lanzador: `npx vitest run` es pesado por `vitest`, no por `run`.
fn npm_es_pesado(comando: &[String]) -> bool {
    let primero = base(&comando[0]);
    let segundo = comando.get(1).map(|s| base(s));
    let Some(segundo) = segundo else {
        // `pnpm` o `yarn` pelados instalan y compilan; `npm` solo muestra la ayuda.
        return matches!(primero.as_str(), "pnpm" | "yarn");
    };
    if NPM_PESADOS.contains(&segundo.as_str()) || segundo == "run" { return true; }
    // `npx vitest run`: el ejecutable pesado va en el segundo token, no en el tercero.
    if PESADOS.contains(&segundo.as_str()) || NPM_EJECUTA.contains(&segundo.as_str()) { return true; }
    let tercero = comando.get(2).map(|s| base(s)).unwrap_or_default();
    NPM_EJECUTA.contains(&tercero.as_str())
}

/// Motivo del rechazo y comando exacto que lo sustituye.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bloqueo {
    pub motivo: String,
    pub sugerencia: String,
}

/// Nombre del binario sin ruta ni extensión: `C:/x/cargo.exe` → `cargo`.
fn base(token: &str) -> String {
    let nombre = token.rsplit(['/', '\\']).next().unwrap_or(token);
    let nombre = nombre.strip_suffix(".exe").unwrap_or(nombre);
    nombre.to_lowercase()
}

/// ¿La ruta lleva un ejecutable de `node_modules/.bin`?
fn en_node_bin(token: &str) -> bool {
    let t = token.replace('\\', "/").to_lowercase();
    t.contains("node_modules/.bin/")
}

/// ¿Algún token es la bandera `-f`/`--force` de un push (sin mirar otras banderas)?
fn fuerza_push(tokens: &[&String]) -> bool {
    tokens.iter().any(|t| {
        let s = t.as_str();
        s == "--force"
            || s.starts_with("--force-with-lease")
            || s == "--force-if-includes"
            || (s.starts_with('-') && !s.starts_with("--") && s.contains('f'))
    })
}

/// Git destructivo o fuera del protocolo. Devuelve el bloqueo con su alternativa exacta.
fn bloqueo_git(tokens: &[String]) -> Option<Bloqueo> {
    let sub = tokens.get(1).map(|s| base(s)).unwrap_or_default();
    let args: Vec<&String> = tokens.iter().skip(2).collect();
    let bloqueo = |motivo: &str, sugerencia: &str| Bloqueo {
        motivo: motivo.to_owned(),
        sugerencia: sugerencia.to_owned(),
    };
    match sub.as_str() {
        "push" => {
            if fuerza_push(&args) {
                return Some(bloqueo("git push con force está prohibido", "git push"));
            }
            if args.iter().any(|t| t.as_str() == "--no-verify") {
                return Some(bloqueo("git push --no-verify está prohibido", "git push"));
            }
            None
        }
        "reset" => {
            if args.iter().any(|t| t.as_str() == "--hard") {
                return Some(bloqueo("git reset --hard está prohibido", "git reset --soft HEAD~1"));
            }
            None
        }
        "clean" => {
            let hay = args.iter().any(|t| {
                let s = t.as_str();
                (s.starts_with('-') && !s.starts_with("--") && s.contains('f') && s.contains('d'))
                    || (s == "-f" && args.iter().any(|o| o.as_str() == "-d"))
            });
            if hay {
                return Some(bloqueo("git clean -fd está prohibido", "git clean -i"));
            }
            None
        }
        "add" => {
            if args.iter().any(|t| matches!(t.as_str(), "." | "-A" | "--all")) {
                return Some(bloqueo("git add con punto o -A está prohibido", "git add <archivo1> <archivo2>"));
            }
            None
        }
        _ => None,
    }
}

/// Clasifica un comando. `None` si pasa; `Some` con el motivo y el comando exacto a usar.
pub fn clasificar(comando: &[String]) -> Option<Bloqueo> {
    let tokens: Vec<String> = comando.iter().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
    let primero_o = tokens.first()?;
    let primero = base(primero_o);
    // Producción se toca con `coolify-manager` directo: el guard nunca lo bloquea.
    if primero == "coolify-manager" || primero == "coolify-manager-rs" { return None; }
    let bloq = |motivo: &str, sug: String| Some(Bloqueo { motivo: motivo.to_owned(), sugerencia: sug });

    if RED.contains(&primero.as_str()) {
        let sug = if primero == "ssh" {
            if let Some(pos) = tokens.iter().position(|t| base(t) == "cargo") {
                format!("sentinela cargo {}", tokens[pos + 1..].join(" "))
            } else {
                format!("sentinela run -- {}", tokens.join(" "))
            }
        } else {
            format!("sentinela run -- {}", tokens.join(" "))
        };
        return bloq(&format!("{primero} directo está bloqueado"), sug);
    }
    if PESADOS.contains(&primero.as_str()) {
        return bloq("comando pesado en el portátil", sugerencia(&tokens));
    }
    if matches!(primero.as_str(), "npm" | "npx" | "pnpm" | "yarn") && npm_es_pesado(&tokens) {
        return bloq("comando pesado en el portátil", sugerencia(&tokens));
    }
    if en_node_bin(primero_o) {
        return bloq("binario de node_modules en el portátil", sugerencia(&tokens));
    }
    if LEGACY.contains(&primero.as_str()) {
        let sug = match primero.as_str() {
            "workspace-manager" => "sentinela status",
            "arranque" => "sentinela up <id>",
            _ => "sentinela check",
        };
        return bloq(&format!("{primero} está retirado (legacy)"), sug.to_owned());
    }
    if primero == "git" {
        return bloqueo_git(&tokens);
    }
    None
}

/// ¿Es un comando que el guard bloquea?
pub fn es_pesado(comando: &[String]) -> bool {
    clasificar(comando).is_some()
}

/// El comando exacto de `sentinela` que sustituye a `comando` (una línea, sin ejecutar).
pub fn sugerencia(comando: &[String]) -> String {
    let tokens: Vec<String> = comando.iter().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
    if tokens.is_empty() { return "sentinela guardia estado".to_owned(); }
    let primero = base(&tokens[0]);
    let linea = tokens.join(" ");
    if primero == "cargo" {
        let sub = tokens.get(1).map(|s| base(s)).unwrap_or_default();
        if sub == "test" {
            let filtro = tokens.get(2).filter(|s| !s.starts_with('-'));
            return match filtro {
                Some(f) => format!("sentinela test {f}"),
                None => "sentinela test".to_owned(),
            };
        }
        return format!("sentinela cargo {}", tokens[1..].join(" "));
    }
    if matches!(primero.as_str(), "npm" | "npx" | "pnpm" | "yarn") {
        let segundo = tokens.get(1).map(|s| base(s)).unwrap_or_default();
        if segundo == "test" { return "sentinela test".to_owned(); }
    }
    format!("sentinela run -- {linea}")
}

/// Decisión del guard para un comando: `0` pasa, `75` se rechaza en modo bloqueo.
///
/// En `aviso` deja pasar y avisa por stderr; en `bloqueo` no deja pasar y dice el comando
/// exacto. `SENTINELA_PASAR=1` es el escape humano (§3.13): pasa siempre, y queda en el
/// historial de la shell quién lo usó.
pub fn comprobar(comando: &[String]) -> i32 {
    if std::env::var_os("SENTINELA_PASAR").is_some_and(|v| v == "1") { return 0; }
    let Some(bloqueo) = clasificar(comando) else { return 0 };
    let estado = leer();
    if !estado.activo { return 0; }
    if estado.modo == "bloqueo" {
        eprintln!("guardia: {}. Usa: {} (o SENTINELA_PASAR=1)", bloqueo.motivo, bloqueo.sugerencia);
        return 75;
    }
    eprintln!("guardia: aviso: {}. Usa: {}", bloqueo.motivo, bloqueo.sugerencia);
    0
}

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

/// `sentinela guardia hook-claude`: lee el JSON de `PreToolUse` por stdin.
///
/// Devuelve `2` (bloqueo de Claude Code) con una línea accionable en stderr si algún segmento
/// infringe; `0` si pasa o si `SENTINELA_PASAR=1`. Solo evalúa ejecutable y flags: el texto dentro
/// de comillas (`git commit -m "..."`, `rg "ssh"`, `node -e "..."`) nunca dispara.
pub fn hook_claude(entrada_json: &str) -> i32 {
    let Some(comando) = comando_de_pretooluse(entrada_json) else { return 0 };
    if std::env::var_os("SENTINELA_PASAR").is_some_and(|v| v == "1") { return 0; }
    hook_claude_con(&comando, &leer())
}

/// Clasificación del hook con el estado ya leído (separado para probar sin tocar la config).
fn hook_claude_con(comando: &str, estado: &Estado) -> i32 {
    for segmento in segmentos(comando) {
        let tokens = tokenizar(&segmento);
        let mut i = 0;
        let mut pasa_inline = false;
        while i < tokens.len() && es_asignacion(&tokens[i]) {
            if tokens[i] == "SENTINELA_PASAR=1" { pasa_inline = true; }
            i += 1;
        }
        if pasa_inline || i >= tokens.len() { continue; }
        let Some(bloqueo) = clasificar(&tokens[i..]) else { continue };
        if !estado.activo { continue; }
        if estado.modo == "bloqueo" {
            eprintln!("guardia: {}. Usa: {} (o SENTINELA_PASAR=1)", bloqueo.motivo, bloqueo.sugerencia);
            return 2;
        }
        eprintln!("guardia: aviso: {}. Usa: {}", bloqueo.motivo, bloqueo.sugerencia);
    }
    0
}

#[cfg(test)]
mod pruebas;
