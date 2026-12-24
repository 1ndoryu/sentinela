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
    if let Some(padre) = ruta.parent() { let _ = std::fs::create_dir_all(padre); } // si no se puede crear, la marca no se escribe y la guardia sigue sin estado
    let _ = std::fs::write(&ruta, format!("{}\n", estado.etiqueta())); // marca de estado best-effort: leer() vuelve al defecto si falta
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

/// Workers/runners/killers que no deben invocarse directo fuera de `sentinela` o `coolify-manager`.
const PROHIBIDOS: &[&str] = &[
    "colab", "freestyle", "docker", "docker-compose", "podman",
    "pkill", "taskkill", "cmake", "ninja", "msbuild", "tauri", "pytest",
];

/// Subcomandos de `npm`/`npx` que compilan o prueban aunque el binario ejecutado sea ligero
/// (`npx vitest run`, `npx -y vitest`): se saltan flags previos antes de clasificar.
const NPM_EJECUTA: &[&str] = &["vitest", "tsc", "eslint", "jest", "playwright", "vite"];

/// `npm`/`npx`/`pnpm`/`yarn` con subcomando pesado (`test`, `run`, `ci`, `exec`, `dlx`, `install`).
const NPM_PESADOS: &[&str] = &["test", "ci", "exec", "dlx", "install"];

/// ¿Un token tras los flags (`-y`, `--yes`, `-p pkg`, `--prefix dir`) es un subcomando/binario pesado?
fn npm_es_pesado(comando: &[String]) -> bool {
    let primero = base(&comando[0]);
    let mut pos = Vec::new();
    let mut i = 1usize;
    while i < comando.len() {
        let t = comando[i].as_str();
        if matches!(t, "-p" | "--package" | "--prefix" | "--cwd" | "-C") { i += 2; continue; }
        if t.starts_with('-') { i += 1; continue; }
        pos.push(base(t));
        i += 1;
        if pos.len() >= 2 { break; }
    }
    let Some(segundo) = pos.first() else {
        return matches!(primero.as_str(), "pnpm" | "yarn");
    };
    if NPM_PESADOS.contains(&segundo.as_str()) || segundo == "run" { return true; }
    if PESADOS.contains(&segundo.as_str()) || NPM_EJECUTA.contains(&segundo.as_str()) { return true; }
    pos.get(1).is_some_and(|t| PESADOS.contains(&t.as_str()) || NPM_EJECUTA.contains(&t.as_str()))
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

/// SG-48: `node <ruta a npm-cli.js|vite.js|...>` envuelve la herramienta pesada y elude el
/// bloqueo de `npm`/`vite` directo. Devuelve el comando canonico (binario directo) o `None`.
/// `node -e ...` ligero no se bloquea.
pub fn bloqueo_node_envuelto(comando: &[String]) -> Option<String> {
    let primero = base(comando.first()?);
    if !matches!(primero.as_str(), "node" | "nodejs") { return None; }
    if comando.iter().any(|t| t == "-e" || t == "--eval") { return None; }
    for (i, t) in comando.iter().enumerate().skip(1) {
        let norm = t.replace('\\', "/").to_lowercase();
        let resto = comando[i + 1..].join(" ");
        let con_resto = |canon: &str| if resto.is_empty() { canon.to_owned() } else { format!("{canon} {resto}") };
        if norm.contains("npm-cli.js") { return Some(con_resto("npm")); }
        if norm.contains("/vite/bin/") || norm.ends_with("/vite.js") || norm == "vite.js" { return Some(con_resto("npx vite")); }
        if norm.contains("typescript/bin/tsc") { return Some(con_resto("npx tsc")); }
        if let Some(pos) = norm.find("node_modules/.bin/") {
            let bin = norm[pos + "node_modules/.bin/".len()..].split('/').next().unwrap_or("");
            if PESADOS.contains(&bin) || NPM_EJECUTA.contains(&bin) { return Some(con_resto(&format!("npx {bin}"))); }
        }
    }
    None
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
            if fuerza_push(&args) { return Some(bloqueo("git push con force está prohibido", "git push")); }
            if args.iter().any(|t| t.as_str() == "--no-verify") {
                return Some(bloqueo("git push --no-verify está prohibido", "git push"));
            }
            None
        }
        "commit" if args.iter().any(|t| matches!(t.as_str(), "--no-verify" | "-n")) => {
            Some(bloqueo("git commit --no-verify salta el hook de secretos", "git commit -m \"...\""))
        }
        "reset" if args.iter().any(|t| t.as_str() == "--hard") => {
            Some(bloqueo("git reset --hard está prohibido", "git reset --soft HEAD~1"))
        }
        "clean" => {
            let hay = args.iter().any(|t| {
                let s = t.as_str();
                (s.starts_with('-') && !s.starts_with("--") && s.contains('f') && s.contains('d'))
                    || (s == "-f" && args.iter().any(|o| o.as_str() == "-d"))
            });
            hay.then(|| bloqueo("git clean -fd está prohibido", "git clean -i"))
        }
        "add" if args.iter().any(|t| matches!(t.as_str(), "." | "-A" | "--all" | "-u" | "--update" | "*")) => {
            Some(bloqueo("git add global (. / -A / -u / *) está prohibido", "git add <archivo1> <archivo2>"))
        }
        "restore" | "checkout" if args.iter().any(|t| t.as_str() == ".") => {
            Some(bloqueo(&format!("git {sub} . descarta cambios del árbol"), &format!("git {sub} -- <archivo>")))
        }
        "stash" if !args.first().is_some_and(|t| matches!(t.as_str(), "list" | "show")) => {
            Some(bloqueo("git stash está prohibido (no muevas trabajo ajeno)", "git status"))
        }
        "branch" if args.iter().any(|t| t.as_str() == "-D") => {
            Some(bloqueo("git branch -D borra ramas sin validar merge", "git branch -d <rama>"))
        }
        "rebase" if args.iter().any(|t| matches!(t.as_str(), "-i" | "--interactive")) => {
            Some(bloqueo("git rebase interactivo está prohibido para agentes", "git merge --ff-only"))
        }
        _ => None,
    }
}

/// Clasifica un comando. `None` si pasa; `Some` con el motivo y el comando exacto a usar.
pub fn clasificar(comando: &[String]) -> Option<Bloqueo> {
    clasificar_en(comando, None)
}

/// SG-113: como clasificar pero resolviendo rutas relativas contra cwd (el hook lo pasa).
pub fn clasificar_en(comando: &[String], cwd: Option<&std::path::Path>) -> Option<Bloqueo> {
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
                // SG-96: sin ssh ni host: el comando pelado corre en la 66 por run (sugerir run -- ssh era circular).
                let resto = comando_remoto_ssh(&tokens).join(" ");
                if resto.is_empty() { "sentinela run -- <comando en la 66>".to_owned() } else { format!("sentinela run -- {resto}") }
            }
        } else {
            format!("sentinela run -- {}", tokens.join(" "))
        };
        return bloq(&format!("{primero} directo está bloqueado"), sug);
    }
    if PESADOS.contains(&primero.as_str()) {
        if es_consulta(&tokens) { return None; }
        return bloq("comando pesado en el portátil", sugerencia(&tokens));
    }
    if matches!(primero.as_str(), "npm" | "npx" | "pnpm" | "yarn") && npm_es_pesado(&tokens) {
        return bloq("comando pesado en el portátil", sugerencia(&tokens));
    }
    if let Some(canon) = bloqueo_node_envuelto(&tokens) {
        if canon.starts_with("npx tsc") {
            let sug = if canon.contains("--noEmit") { format!("sentinela run -- {canon}") } else { format!("sentinela run -- {canon} --noEmit") };
            return bloq("node envuelve tsc: typecheck ligero en la 66", sug);
        }
        return bloq("node envuelve npm/vite en vez del binario directo", format!("sentinela run --colab -- {canon}"));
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
    if PROHIBIDOS.contains(&primero.as_str())
        || (matches!(primero.as_str(), "bun" | "deno") && tokens.get(1).is_some_and(|s| matches!(base(s).as_str(), "run" | "test" | "install" | "build" | "compile")))
    {
        return bloq(&format!("{primero} directo no debe usarse fuera del flujo del taller"), sugerencia_prohibido(&primero, &tokens));
    }
    if primero == "rm" && tokens.iter().any(|t| t.contains("/var/tmp/glory-target")) {
        return bloq("prohibido borrar /var/tmp/glory-target a mano (poda cm-sweep)", "sentinela sweep-dev --dry-run".to_owned());
    }
    if matches!(primero.as_str(), "curl" | "wget") && apunta_a_produccion(&tokens) {
        return bloq("prohibido consultar la IP de producción directo", "coolify-manager health --name <sitio>".to_owned());
    }
    if primero == "git" {
        return bloqueo_git(&tokens);
    }
    if let Some(bloqueo) = hook::bloqueo_salida_grande(&tokens, cwd) {
        return Some(bloqueo);
    }
    None
}

fn apunta_a_produccion(tokens: &[String]) -> bool {
    static IP_PROD: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let ip = IP_PROD.get_or_init(|| {
        let host = config::ajustes().ok()?.host;
        let out = std::process::Command::new(crate::transporte::cliente()).args(["-G", &host]).output().ok()?;
        String::from_utf8_lossy(&out.stdout).lines()
            .find_map(|l| l.trim().strip_prefix("hostname ").map(|h| h.trim().to_owned()))
    });
    ip.as_deref().is_some_and(|h| !h.is_empty() && tokens.iter().any(|t| t.contains(h)))
}

/// SG-96: comando remoto de un ssh con flags y host (sin host ni flags de conexion).
fn comando_remoto_ssh(tokens: &[String]) -> Vec<String> {
    let mut i = 1usize;
    while i < tokens.len() {
        let t = tokens[i].as_str();
        if matches!(t, "-p" | "-l" | "-i" | "-o" | "-F" | "-J" | "-b" | "-c" | "-m") { i += 2; continue; }
        if t.starts_with('-') { i += 1; continue; }
        return tokens[i + 1..].to_vec();
    }
    Vec::new()
}

/// SG-96: primer argumento efectivo tras el binario, saltando flags y sus valores.
fn primer_argumento(tokens: &[String]) -> String {
    let mut i = 1usize;
    while i < tokens.len() {
        let t = tokens[i].as_str();
        if matches!(t, "-p" | "--package" | "--prefix" | "--cwd" | "-C") { i += 2; continue; }
        if t.starts_with('-') { i += 1; continue; }
        return base(t);
    }
    String::new()
}

fn sugerencia_prohibido(primero: &str, tokens: &[String]) -> String {
    match primero {
        "colab" => match tokens.get(1).map(String::as_str) { Some("up") => "sentinela colab up".to_owned(), Some("stop") => "sentinela colab stop".to_owned(), Some("limpiar") => "sentinela colab limpiar".to_owned(), _ => "sentinela colab status".to_owned() },
        "freestyle" => "sentinela cargo <args>".to_owned(),
        "docker" | "docker-compose" | "podman" => "coolify-manager deploy-service --image ...".to_owned(),
        "pkill" | "taskkill" => "sentinela stop <id>".to_owned(),
        _ => format!("sentinela run -- {}", tokens.join(" ")),
    }
}

/// ¿Es un comando que el guard bloquea?
pub fn es_pesado(comando: &[String]) -> bool {
    clasificar(comando).is_some()
}

/// Typecheck ligero en la 66: `tsc --noEmit` no necesita Colab ni cuota de compilación.
fn sugerencia_tsc(resto: &[String]) -> String {
    let mut s = "sentinela run -- npx tsc".to_owned();
    if !resto.is_empty() { s.push(' '); s.push_str(&resto.join(" ")); }
    if !resto.iter().any(|a| a == "--noEmit") { s.push_str(" --noEmit"); }
    s
}

/// SG-59: consultas informativas (`cargo --version`, `cargo fmt --version`, `cargo --list`,
/// `rustc --version`) no compilan ni tocan el taller; la guardia no debe bloquearlas.
fn es_consulta(tokens: &[String]) -> bool {
    let Some(primero) = tokens.first().map(|t| base(t)) else { return false };
    if !matches!(primero.as_str(), "cargo" | "rustc") { return false; }
    // SG-83: `cargo xwin --version` y `rustc --version 2>&1` son consultas, no compilación.
    let resto: Vec<&String> = tokens[1..].iter().filter(|t| !es_redireccion(t)).collect();
    // SG-96: cualquier subcomando seguido solo de flags de consulta tampoco compila.
    let es_flag = |t: &&String| matches!(t.as_str(), "--version" | "-V" | "--list");
    let flags: &[&String] = if resto.len() > 1 && resto[1..].iter().all(es_flag) { &resto[1..] } else { &resto };
    !flags.is_empty() && flags.iter().all(es_flag)
}

/// Redirecciones de shell que la sugerencia no debe arrastrar (`2>`, `2>&1`, `>`, `&1`).
fn es_redireccion(token: &str) -> bool {
    matches!(token, "2>&1" | "&1") || token.starts_with("2>") || token.starts_with("1>")
        || token.starts_with("&>") || token.ends_with('>')
}

/// El comando exacto de `sentinela` que sustituye a `comando` (una línea, sin ejecutar).
/// SG-83: pesado que sí merece Colab (`npm ci`/`pnpm ci`, `vite build`); `tsc --noEmit` no.
fn es_pesado_colab(tokens: &[String]) -> bool {
    let bases: Vec<String> = tokens.iter().map(|t| base(t)).collect();
    if bases.iter().any(|b| b == "vite") && bases.iter().any(|b| b == "build") { return true; }
    if !matches!(bases.first().map(String::as_str), Some("npm" | "npx" | "pnpm" | "yarn")) { return false; }
    // SG-96: ci/vitest/run build aunque vengan tras --prefix <dir> o flags de npx.
    bases.iter().any(|b| matches!(b.as_str(), "ci" | "vitest"))
        || tokens.windows(2).any(|w| base(&w[0]) == "run" && base(&w[1]) == "build")
}

pub fn sugerencia(comando: &[String]) -> String {
    let tokens: Vec<String> = comando.iter().map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && !es_redireccion(s)).collect();
    if tokens.is_empty() { return "sentinela guardia estado".to_owned(); }
    let primero = base(&tokens[0]);
    let linea = tokens.join(" ");
    if primero == "cargo" {
        let sub = tokens.get(1).map(|s| base(s)).unwrap_or_default();
        if sub == "test" {
            let resto = tokens[2..].join(" ");
            return if resto.is_empty() {
                "sentinela cargo test <filtro>".to_owned()
            } else {
                format!("sentinela cargo test {resto}")
            };
        }
        return format!("sentinela cargo {}", tokens[1..].join(" "));
    }
    // SG-83: solo los pesados de verdad (`npm ci`, `vite build`) van a Colab; tsc no (ligero).
    if es_pesado_colab(&tokens) { return format!("sentinela run --colab -- {linea}"); }
    if primero == "tsc" { return sugerencia_tsc(&tokens[1..]); }
    if matches!(primero.as_str(), "npm" | "npx" | "pnpm" | "yarn") {
        // SG-96: subcomando efectivo tras --prefix o -y, no el token 1 a ciegas.
        let efectivo = primer_argumento(&tokens);
        if efectivo == "test" { return "sentinela test".to_owned(); }
        if efectivo == "tsc" {
            let pos = tokens.iter().position(|t| base(t) == "tsc").unwrap_or(1);
            return sugerencia_tsc(&tokens[pos + 1..]);
        }
    }
    format!("sentinela run -- {linea}")
}

/// Registra cada uso de `SENTINELA_PASAR=1` desde entorno para auditoría.
fn registrar_bypass(comando: &str) {
    use std::io::Write;
    let ruta = marca().with_file_name("guardia-bypass.log");
    if let Some(p) = ruta.parent() { let _ = std::fs::create_dir_all(p); } // sin carpeta no hay log de auditoria; el bloqueo en si no depende de este fichero
    let ep = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let limpio: String = comando.chars().map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c }).collect();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(ruta) {
        let _ = writeln!(f, "{ep}\t{limpio}"); // log de auditoria best-effort: si el disco falla, el bloqueo ya se aplico igual
    }
}

/// SG-37: anota cada bloqueo del hook (fecha, motivo y sugerencia; sin el comando).
pub(super) fn registrar_bloqueo(motivo: &str, sugerencia: &str) {
    use std::io::Write;
    let ruta = marca().with_file_name("guardia-bloqueos.log");
    if let Some(p) = ruta.parent() { let _ = std::fs::create_dir_all(p); } // sin carpeta no hay log de auditoria; el bloqueo en si no depende de este fichero
    let ep = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let limpio = |s: &str| -> String {
        s.chars().map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c }).collect()
    };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(ruta) {
        let _ = writeln!(f, "{ep}\t{}\t{}", limpio(motivo), limpio(sugerencia)); // telemetria best-effort de bloqueos: nunca debe tumbar el hook
    }
}

/// Decisión del guard para un comando: `0` pasa, `75` se rechaza en modo bloqueo.
/// SG-83: `guardia comprobar "cargo test x"` (un solo string) se tokeniza antes de clasificar.
fn tokens_comprobar(comando: &[String]) -> Vec<String> {
    if comando.len() == 1 && comando[0].contains(' ') { comando[0].split_whitespace().map(str::to_owned).collect() } else { comando.to_vec() }
}

pub fn comprobar(comando: &[String]) -> i32 {
    if std::env::var_os("SENTINELA_PASAR").is_some_and(|v| v == "1") {
        registrar_bypass(&comando.join(" "));
        return 0;
    }
    let tokens = tokens_comprobar(comando);
    // SG-133: comprobar usa el mismo recorrido que el hook (payloads de run/heavy y
    // subshells incluidos); antes solo miraba el primer comando y daba verde falso.
    let mut bloqueos = Vec::new();
    hook::recolectar_bloqueos(&tokens.join(" "), 0, &mut bloqueos, std::env::current_dir().ok().as_deref());
    let Some(bloqueo) = bloqueos.into_iter().next().or_else(|| clasificar_en(&tokens, None)) else { return 0 };
    let estado = leer();
    if !estado.activo { return 0; }
    if estado.modo == "bloqueo" {
        eprintln!("guardia: {}. Usa: {} (o SENTINELA_PASAR=1)", bloqueo.motivo, bloqueo.sugerencia);
        return 75;
    }
    eprintln!("guardia: aviso: {}. Usa: {}", bloqueo.motivo, bloqueo.sugerencia);
    0
}

mod hook;
mod plugin;

pub use hook::{bloqueo_en_run, desenvolver_prefijos, hook_claude};

/// `sentinela guardia instalar-opencode`: instala el plugin local y deja el siguiente paso.
pub fn instalar_opencode() -> i32 { plugin::instalar() }

#[cfg(test)]
mod pruebas;
