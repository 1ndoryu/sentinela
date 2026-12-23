/*! Subcomandos de mando del taller: `up`, `stop`, `status`, `logs`, `open`, `permanente`,
`publicar-host`.

[por que viven en la CLI y no en `sentinela-taller`] El crate del taller sabe hacer cada verbo pero
no sabe de `clap`; aquí solo se traduce la línea de órdenes a sus tipos y se imprime el `Informe`.
Mantener el contrato en un sitio deja las dos mitades probables por separado.

[por que todo devuelve un código] Un `status` que no puede preguntar sale con 2, distinto de «está
parado» (0) y de «está en deriva» (2): el gate y el tablero deciden por el número, no por el texto. */

use std::path::PathBuf;
mod scripts;
use scripts::bloqueo_script;

use sentinela_taller::ciclo::{self, arranque, Informe};
use sentinela_taller::contexto::Contexto;

/// Abre el contexto y, si falla, lo dice con el código de «no se pudo ejecutar».
fn contexto(area: &Option<String>) -> Result<Contexto, i32> {
    match Contexto::nuevo(area.as_ref().map(PathBuf::from).as_deref()) {
        Ok(c) => Ok(c),
        Err(e) => {
            eprintln!("sentinela: {e}");
            Err(2)
        }
    }
}

/// Imprime el informe y devuelve su código.
fn imprimir(informe: Informe) -> i32 {
    if informe.codigo == 0 { println!("{}", informe.resumen); } else { eprintln!("{}", informe.resumen); }
    informe.codigo
}

/// Opciones de `up`, tal como llegan de `clap`.
#[derive(Debug, Clone, Default)]
pub struct UpArgs {
    pub id: String,
    pub bd: bool,
    pub sin_bd: bool,
    pub dev: bool,
    pub build: bool,
    pub permanente: Option<bool>,
    pub solo_tunel: bool,
    pub area: Option<String>,
}

pub fn up(a: &UpArgs) -> i32 {
    let ctx = match contexto(&a.area) { Ok(c) => c, Err(c) => return c };
    let op = arranque::Opciones {
        bd: a.bd, sin_bd: a.sin_bd, dev: a.dev, build: a.build,
        permanente: a.permanente, solo_tunel: a.solo_tunel,
    };
    imprimir(arranque::ejecutar(&ctx, &a.id, &op))
}

pub fn stop(id: &str, area: &Option<String>) -> i32 {
    match contexto(area) {
        Ok(ctx) => imprimir(ciclo::mando::stop(&ctx, id)),
        Err(c) => c,
    }
}

pub fn status(id: Option<&str>, con_ignorados: bool, area: &Option<String>) -> i32 {
    match contexto(area) {
        Ok(ctx) => imprimir(ciclo::mando::status(&ctx, id, con_ignorados)),
        Err(c) => c,
    }
}

pub fn logs(id: &str, lineas: usize, area: &Option<String>) -> i32 {
    match contexto(area) {
        Ok(ctx) => imprimir(ciclo::mando::logs(&ctx, id, lineas)),
        Err(c) => c,
    }
}

pub fn open(id: &str, area: &Option<String>) -> i32 {
    match contexto(area) {
        Ok(ctx) => imprimir(ciclo::mando::open(&ctx, id)),
        Err(c) => c,
    }
}

pub fn permanente(id: &str, valor: Option<bool>, area: &Option<String>) -> i32 {
    match contexto(area) {
        Ok(ctx) => imprimir(ciclo::mando::permanente(&ctx, id, valor)),
        Err(c) => c,
    }
}

/// `app <id>`: el `.exe` de Windows de una app de escritorio.
pub fn app(id: &str, area: &Option<String>) -> i32 {
    match contexto(area) {
        // Un `.exe` de consola se prueba con `--version`; una app Tauri, con su sha256.
        Ok(ctx) if ctx.ficha(id).is_ok_and(|f| f.app_gui.is_some()) => {
            imprimir(sentinela_taller::cli_exe::ejecutar_gui(&ctx, id))
        }
        Ok(ctx) if ctx.ficha(id).is_ok_and(|f| f.app_cli.is_some()) => {
            imprimir(sentinela_taller::cli_exe::ejecutar(&ctx, id))
        }
        Ok(ctx) => imprimir(sentinela_taller::escritorio::ejecutar(&ctx, id)),
        Err(c) => c,
    }
}

/// `sentinela taller cambiar-host <alias> [--modo ...]`.
pub fn cambiar_host(alias: &str, modo: &str, sin_mutagen: bool, area: &Option<String>) -> i32 {
    let opciones = sentinela_taller::host::Opciones {
        alias, modo, tocar_mutagen: !sin_mutagen, area: area.as_deref(),
    };
    match sentinela_taller::host::cambiar(&opciones) {
        Ok(resumen) => { println!("{resumen}"); 0 }
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

/// `artefactos [--json]`: quién consume el artefacto de otro y si está al día.
pub fn artefactos(json: bool, area: &Option<String>) -> i32 {
    let ctx = match contexto(area) { Ok(c) => c, Err(c) => return c };
    let (codigo, texto) = sentinela_taller::artefactos::ejecutar(&ctx, json);
    if codigo == 0 { println!("{texto}"); } else { eprintln!("{texto}"); }
    codigo
}

/// `puertos [--json]`: mapa del área, colisiones, deriva de `.env` y quién ocupa cada puerto.
pub fn puertos(json: bool, area: &Option<String>) -> i32 {
    let ctx = match contexto(area) { Ok(c) => c, Err(c) => return c };
    let (codigo, texto) = sentinela_taller::puertos::ejecutar(&ctx, json);
    if codigo == 0 { println!("{texto}"); } else { eprintln!("{texto}"); }
    codigo
}

/// `cargo <args…>`: compila en el taller con el entorno del taller y devuelve su código tal cual.
pub fn cargo(args: &[String], env: &[String], prepath: &[String], proyecto: &Option<String>, area: &Option<String>) -> i32 {
    let ctx = match contexto(area) { Ok(c) => c, Err(c) => return c };
    if let Err(e) = ctx.exigir_taller() {
        eprintln!("sentinela: {e}");
        return 2;
    }
    let op = sentinela_taller::cargo::Opciones {
        proyecto: proyecto.clone(),
        env: env.to_vec(),
        prepath: prepath.to_vec(),
        local_ram: false,
    };
    sentinela_taller::cargo::ejecutar(&ctx, &op, args)
}

/// `audit [--proyecto <id>] [--json] [--fresco]`: vulnerabilidades de las dependencias.
pub fn audit(proyecto: &Option<String>, json: bool, fresco: bool, area: &Option<String>) -> i32 {
    let ctx = match contexto(area) { Ok(c) => c, Err(c) => return c };
    sentinela_taller::audit::ejecutar(&ctx, &sentinela_taller::audit::Opciones {
        proyecto: proyecto.clone(), json, fresco,
    })
}

/// `privacidad [--staged|--todo|--historial]`: datos personales antes de publicar.
pub fn privacidad(staged: bool, todo: bool, historial: bool, raiz: &Option<String>, config: &Option<String>) -> i32 {
    use sentinela_taller::privacidad::{Modo, Opciones};
    let modo = if historial { Modo::Historial } else if todo { Modo::Todo } else { Modo::Staged };
    let _ = staged; // es el modo por defecto; la bandera existe para que la orden sea explícita
    sentinela_taller::privacidad::ejecutar(&Opciones {
        modo,
        raiz: raiz.as_ref().map(PathBuf::from),
        config: config.as_ref().map(PathBuf::from),
    })
}

/// Opciones de `publicar-host`.
#[derive(Debug, Clone, Default)]
pub struct PublicarArgs {
    pub host: String,
    pub puerto: Option<u16>,
    pub proyecto: Option<String>,
    pub copiar_acceso: Option<String>,
    pub repuntar: bool,
    pub aplicar: bool,
    pub area: Option<String>,
}

/// Nombre del proyecto desde el directorio actual (sin `.git`, sirve en cualquier repo).
fn proyecto_actual() -> String {
    std::env::current_dir().ok()
        .and_then(|d| d.canonicalize().ok())
        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "proyecto".to_owned())
}

/// `sentinela run <cmd...>`: el único canal para un comando pesado puntual (§3.13).
///
/// En el taller ejecuta bajo `cm-heavy` (y por tanto bajo su candado y su `taller.slice`); en el
/// portátil sincroniza la réplica de Mutagen del proyecto y lanza la misma orden por `ssh`. Un
/// comando pesado lanzado a mano no tiene ni la cola ni el techo de disco, y ese es el fallo que
/// este verbo existe para evitar.
/// Binarios de lectura pura que no deben esperar el candado Rust (`cm-heavy`).
const LECTURA: &[&str] = &["echo", "grep", "rg", "tail", "head", "cat", "ls", "stat", "ps", "pgrep", "wc", "du", "df", "test", "md5sum", "jq", "printf", "true"];

fn binario_base(token: &str) -> String {
    token.rsplit(['/', '\\']).next().unwrap_or(token).to_ascii_lowercase()
}

fn contiene_token(texto: &str, token: &str) -> bool {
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
fn es_ligero(comando: &[String]) -> bool {
    let Some(primero) = comando.first() else { return false };
    let bin = binario_base(primero);
    if matches!(bin.as_str(), "tsc" | "eslint" | "prettier" | "biome") {
        return true;
    }
    if bin == "cargo" && comando.get(1).map(|s| binario_base(s)).as_deref() == Some("fmt") { return true; }
    if matches!(bin.as_str(), "npm" | "pnpm" | "yarn") {
        return es_typecheck(comando);
    }
    if LECTURA.contains(&bin.as_str()) {
        return sin_escritura(&comando.join(" "));
    }
    if matches!(bin.as_str(), "bash" | "sh") {
        return cuerpo_shell(comando).is_some_and(|cuerpo| es_ligero_shell(&cuerpo));
    }
    false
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
        && tokens.iter().any(|t| *t == "--en-taller") { return sin_escritura(segmento); }
    LECTURA.contains(&bin.as_str()) && sin_escritura(segmento)
}

/// SG-58: orden de solo lectura (`LECTURA` o `bash -c` con todos los segmentos de lectura).
fn es_lectura_pura(comando: &[String]) -> bool {
    let Some(primero) = comando.first() else { return false };
    let bin = binario_base(primero);
    if LECTURA.contains(&bin.as_str()) { return sin_escritura(&comando.join(" ")); }
    if matches!(bin.as_str(), "bash" | "sh") {
        return cuerpo_shell(comando).is_some_and(|cuerpo| es_ligero_shell(&cuerpo));
    }
    false
}

/// Divide por operadores fuera de comillas (`&&`, `||`, `;`, `|`, `&`, salto de línea).
fn segmentos_shell(texto: &str) -> Vec<String> {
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
fn bloqueo_run(comando: &[String]) -> Option<&'static str> {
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

pub fn run(comando: &[String], colab: bool, proyecto: &Option<String>, area: &Option<String>) -> i32 {
    if comando.is_empty() {
        eprintln!("sentinela: falta el comando; ejemplo: sentinela run -- npm run build");
        return 2;
    }
    if !colab {
        if let Some(msg) = bloqueo_run(comando) {
            eprintln!("{msg}");
            return 75;
        }
        if let Some(msg) = bloqueo_script(comando) {
            eprintln!("{msg}");
            return 75;
        }
        if let Some(msg) = sentinela_taller::guardia::bloqueo_en_run(comando) {
            eprintln!("{msg}");
            return 75;
        }
    }
    if colab {
        if let Some(canon) = sentinela_taller::guardia::bloqueo_node_envuelto(comando) {
            eprintln!("sentinela run --colab: no envuelvas npm/vite con `node …`; usa `sentinela run --colab -- {canon}`");
            return 75;
        }
        // SG-58: una lectura pura sobre la réplica no justifica Colab (225 s y 6 MB por un `ls`);
        // la 66 la responde sin `cm-heavy`, salvo que apunte a `/content`, que solo existe allí.
        let texto = comando.join(" ");
        if es_lectura_pura(comando) && !texto.contains("/content") {
            eprintln!("sentinela run --colab: `{texto}` es lectura pura; usa `sentinela run -- {texto}` (sin `--colab`, no toma `cm-heavy`)");
            return 75;
        }
    }
    let ligero = es_ligero(comando);
    if cfg!(target_os = "linux") && ligero {
        let st = std::process::Command::new(&comando[0]).args(&comando[1..]).status();
        return st.map(|s| s.code().unwrap_or(1)).unwrap_or(2);
    }
    if cfg!(target_os = "linux") {
        return sentinela_infra::heavy::ejecutar(comando, &sentinela_infra::heavy::Config::default());
    }
    let ctx = match contexto(area) { Ok(c) => c, Err(c) => return c };
    let id = proyecto.clone().unwrap_or_else(proyecto_actual);
    if colab {
        let raiz = ctx.ficha(&id).map(|f| ctx.raiz(f))
            .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        return sentinela_taller::overflow::colab::correr_run_en_colab(&ctx, &id, &raiz, comando);
    }
    // La réplica al día antes de compilar: un `cargo` sobre un árbol viejo da errores que no existen.
    // SG-26: una lectura pura sobre `/var/tmp` no depende del árbol sincronizado.
    if !ligero {
        if let Err(e) = sentinela_taller::mutagen::flush(&sentinela_taller::mutagen::binario(), &id) {
            eprintln!("sentinela: la réplica de {id} no se pudo sincronizar: {e}");
        }
    }
    let dir = format!("{}/{id}", ctx.ajustes.dir_remoto.trim_end_matches('/'));
    let dir = dir.strip_prefix("~/").map_or_else(|| dir.clone(), |resto| format!("$HOME/{resto}"));
    let cita_dir = sentinela_taller::cita::cita_remota(&dir)
        .unwrap_or_else(|_| sentinela_taller::cita::cita(&dir));
    let linea = sentinela_taller::cita::unir(comando);
    let orden = if ligero {
        format!("cd {} && bash -lc {}", cita_dir, sentinela_taller::cita::cita(&linea))
    } else {
        format!("cd {} && timeout -k 10s 1200s cm-heavy bash -lc {}", cita_dir, sentinela_taller::cita::cita(&linea))
    };
    let inicio = std::time::Instant::now();
    match sentinela_taller::transporte::correr_heredando(&ctx.ajustes, &orden) {
        Ok(c) => {
            if !ligero {
                let res = if c == 0 { "ok".to_owned() } else { format!("error:{c}") };
                sentinela_taller::uso::registrar_motor("66", &id, &format!("run {}", comando.join(" ")), &res, inicio.elapsed().as_secs(), 0, 0, 0.0);
            }
            c
        }
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

/// `sentinela guardia on | off | estado | comprobar -- <cmd...> | modo <aviso|bloqueo> | hook-claude`.
pub fn guardia(accion: &str, comando: &[String]) -> i32 {
    if accion == "estado" { return sentinela_taller::guardia::estado(); }
    if accion == "comprobar" { return sentinela_taller::guardia::comprobar(comando); }
    if accion == "modo" {
        return match sentinela_taller::guardia::fijar_modo(comando.first().map(String::as_str)) {
            Ok(()) => 0,
            Err(e) => { eprintln!("sentinela: {e}"); 2 }
        };
    }
    if accion == "instalar-opencode" {
        return sentinela_taller::guardia::instalar_opencode();
    }
    if accion == "hook-claude" {
        use std::io::Read as _;
        let mut entrada = String::new();
        if std::io::stdin().read_to_string(&mut entrada).is_err() { return 0; }
        return sentinela_taller::guardia::hook_claude(&entrada);
    }
    match sentinela_taller::guardia::fijar(accion) {
        Ok(()) => 0,
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

pub fn publicar_host(a: &PublicarArgs) -> i32 {
    let ctx = match contexto(&a.area) { Ok(c) => c, Err(c) => return c };
    // Escribir en DNS es de la usuaria (§3): sin `--aplicar` solo se enseña el plan.
    imprimir(ciclo::cloudflare::ejecutar(&ctx, &ciclo::cloudflare::Opciones {
        host: a.host.clone(), puerto: a.puerto, proyecto: a.proyecto.clone(),
        copiar_acceso: a.copiar_acceso.clone(), repuntar: a.repuntar, aplicar: a.aplicar,
    }))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn vecs(s: &[&str]) -> Vec<String> { s.iter().map(|x| (*x).to_owned()).collect() }

    #[test]
    fn ligero_solo_lecturas_y_typecheck_real() {
        assert!(es_ligero(&vecs(&["tail", "-1", "/var/tmp/a.log"])));
        assert!(es_ligero(&vecs(&["grep", "-n", "x", "archivo"])));
        assert!(es_ligero(&vecs(&["npm", "--prefix", "interfaz", "run", "typecheck"])));
        assert!(!es_ligero(&vecs(&["cargo", "build", "--bin", "splint"])));
        assert!(!es_ligero(&vecs(&["grep", "x", "archivo", ">", "salida"])));
    }

    #[test]
    fn bash_c_es_ligero_solo_con_lecturas_puras() {
        assert!(es_ligero(&vecs(&["bash", "-c", "grep -n x | tail -12"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "test -f /var/tmp/x && echo ok"])));
        assert!(es_ligero(&vecs(&["bash", "-lc", "tail -5 log"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "md5sum /var/tmp/x 2>/dev/null; tail -3 /var/tmp/f.log"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "grep -n x f 2>&1 | tail -5"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "echo hola > /dev/null; echo ok"])));
        assert!(es_ligero(&vecs(&["bash", "-c", "md5sum /etc/hostname 2> /dev/null"])));
        assert!(!es_ligero(&vecs(&["bash", "-c", "tail a >> b"])));
        for malo in [
            ["bash", "-c", "while true; do sleep 1; tail a; done"],
            ["bash", "-c", "sleep 290; tail -3 a"],
            ["bash", "-c", "tail a > b"],
            ["bash", "-c", "tail a | tee b"],
            ["bash", "-c", "date; tmux ls; ps aux"],
            ["bash", "-c", "echo $(cat a)"],
        ] {
            assert!(!es_ligero(&vecs(&malo)), "debió ser pesado: {malo:?}");
        }
    }

    #[test]
    fn check_en_taller_anidado_es_ligero_y_la_lectura_pura_se_detecta() {
        assert!(es_ligero(&vecs(&["bash", "-lc", "cd /home/dev/taller/granulador-vst && ~/.local/bin/sentinela check --en-taller interfaz/src/ModalEnvolvente.tsx"])));
        assert!(!es_ligero(&vecs(&["bash", "-lc", "cd /home/dev/taller/x && cargo test filtro"])));
        assert!(es_lectura_pura(&vecs(&["bash", "-c", "ls ref/ckh6e | head -8; echo RC=$?"])));
        assert!(!es_lectura_pura(&vecs(&["bash", "ref/ckh6e/sh/rd-i2-3-verify.sh"])));
        assert!(!es_lectura_pura(&vecs(&["npm", "run", "typecheck"])));
    }

    #[test]
    fn bloquea_polling_y_daemons_en_run() {
        assert!(bloqueo_run(&vecs(&["bash", "-c", "while true; do sleep 60; tail a; done"])).is_some());
        assert!(bloqueo_run(&vecs(&["nohup", "mi-bin", "&"])).is_some());
        assert!(bloqueo_run(&vecs(&["cargo", "build", "--release"])).is_none());
    }

    #[test]
    fn los_prefijos_no_esquivan_el_bloqueo_en_run() {
        let c = |v: &[&str]| sentinela_taller::guardia::bloqueo_en_run(&vecs(v));
        assert!(c(&["bash", "-c", "timeout 5 sleep 5"]).is_some());
        assert!(c(&["bash", "-c", "nice -n 5 cargo test"]).is_some());
        assert!(c(&["env", "X=1", "ssh", "dev66", "ls"]).is_some());
        assert!(c(&["timeout", "5", "tail", "-5", "/tmp/x"]).is_none());
        assert!(c(&["env", "X=1", "grep", "-n", "x", "archivo"]).is_none());
    }
}
