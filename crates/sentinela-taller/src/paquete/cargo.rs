/*! `sentinela cargo <args…>`: cargo remoto en el taller, con lo que el taller exige.

[por que un verbo y no solo `node scripts/run-cargo.mjs`] Ese script es la vía temporal hasta que
`sentinela` sustituya al tablero; aquí la orden vive en el binario que ya se va a quedar, con las
mismas garantías: réplica al día antes de compilar, candado de carga pesada en el taller, target por
proyecto y rama, y base de datos de la rama (`paquete_rama`) preparada cuando el subcomando la usa.

[por que la base se crea en la misma orden] Si `cargo test` arrancara antes de existir la base,
los tests que la tocan fallarían por «database does not exist» y el error parecería del código. La
creación es idempotente y va delante; la clonación del esquema solo si la base de rama está vacía.

[por que `Cargo.lock` tiene su ruta] La réplica es one-way: el taller devuelve el árbol a la copia del
portátil en segundos. Un lock generado por `cargo update` desaparecería antes de poder copiarlo, así
que se pausa Mutagen, se corre cargo, se trae el lock y se reanuda (siempre, también al fallar).

[por que `SQLX_OFFLINE` solo si hay `.sqlx`] Forzarlo sin caché de consultas hace que `sqlx` no
compile (`no cached data`); sin él, `sqlx` intenta conectarse a la base en tiempo de compilación y
en el taller puede no haber ninguna. Cada caso pide lo suyo, y el proyecto dice cuál es con su carpeta. */

use std::path::{Path, PathBuf};

use crate::cita::{cita, unir};
use crate::config::Ajustes;
use crate::contexto::Contexto;
use crate::rutas::Rutas;
use crate::taller::BaseDatos;
use crate::{entorno, mutagen as sync, transporte};

/// Triple del build cruzado: sin `--target` `cargo xwin` compila para Linux en silencio.
use super::comandos::TARGET_WINDOWS;

/// Caché del SDK de cargo-xwin, fuera de `~/.cache` (que `cm-sweep` barre).
use super::comandos::XWIN_CACHE;

/// `sentinela cargo <args…>`.
#[derive(Debug, Clone, Default)]
pub struct Opciones {
    /// Proyecto del registro; sin él se toma del repositorio donde está el directorio actual.
    pub proyecto: Option<String>,
    /// Variables extra para el taller, ya en forma `NOMBRE=valor` (`--env`).
    pub env: Vec<String>,
    /// Directorios que se anteponen al `PATH` del taller (`--prepath`).
    pub prepath: Vec<String>,
    /// Pista local en RAM (SG-22/L2): opt-in por --local-ram en los args o [local_ram] activo.
    pub local_ram: bool,
    /// Techo de stall para Colab (`--stall-s`, SG-76); `None` manda la config/env/240.
    pub stall_s: Option<u64>,
}

/// Ejecuta cargo en el taller y devuelve su código, sin traducirlo: quien llama decide.
pub fn ejecutar(ctx: &Contexto, op: &Opciones, args: &[String]) -> i32 {
    // Los flags del taller también se aceptan dentro de `args`: los scripts viejos los metían
    // detrás del subcomando y perderlos cambiaría el build en silencio.
    let (completa, motivo, args) = partir_completa(args);
    let args: &[String] = &args;
    let (env, prepath, proyecto, cargo_args, local_ram, stall_s) = match partir_flags(args) {
        Ok(partes) => partes,
        Err(e) => {
            eprintln!("sentinela cargo: {e}");
            return 64;
        }
    };
    if cargo_args.is_empty() {
        eprintln!("sentinela cargo: falta el subcomando (p. ej. check, test, build)");
        return 64;
    }
    let mut op = op.clone();
    op.env.extend(env);
    op.prepath.extend(prepath);
    op.proyecto = op.proyecto.clone().or(proyecto);
    op.local_ram = op.local_ram || local_ram;
    op.stall_s = op.stall_s.or(stall_s).filter(|n| *n > 0);
    // Candado SG-12: `cargo test` sin filtro es la suite entera (ver `candado_suite`).
    // SG-78: `cargo run --release` retiene `cm-heavy` minutos y el overflow no devuelve los
    // ficheros que genera (WAV/presets): se bloquea sugiriendo `--colab`, nunca se desborda en silencio.
    if let Some(msg) = bloqueo_cargo_run(&cargo_args) { eprintln!("{msg}"); return 75; }
    if let Some(codigo) = candado_suite(ctx, &op, &cargo_args, completa, motivo.as_deref()) {
        return codigo;
    }
    match intentar(ctx, &op, &cargo_args) {
        Ok(codigo) => codigo,
        Err(e) => {
            eprintln!("cargo {}: {e}", cargo_args[0]);
            1
        }
    }
}

/// Candado SG-12: `cargo test` sin filtro es la suite entera; solo pasa si el alcance real
/// SG-78: `cargo run` con perfil release ocuparía la 66; la salida va a `--colab` (con sus ficheros).
pub(crate) fn bloqueo_cargo_run(args: &[String]) -> Option<String> {
    if args.first().map(String::as_str) != Some("run") || !crate::overflow::es_perfil_release(args) { return None; }
    Some(format!("sentinela cargo: `{}` es CPU largo en la 66 y retiene cm-heavy; usa `sentinela run --colab -- {}` (o `sentinela cargo build --release` si solo quieres compilar)", args.join(" "), args.join(" ")))
}

/// la pide o si llega con --completa --motivo (registrado en uso.log). `Some(codigo)` corta.
fn candado_suite(ctx: &Contexto, op: &Opciones, cargo_args: &[String], completa: bool, motivo: Option<&str>) -> Option<i32> {
    if cargo_args.first().map(String::as_str) != Some("test") || tiene_filtro(&cargo_args[1..]) {
        return None;
    }
    let sin_contraste = |e: &dyn std::fmt::Display| {
        eprintln!("sentinela: sin contraste de alcance para `cargo test` ({e}); se ejecuta sin el candado de nivel")
    };
    let (id, raiz) = match ubicar(ctx, op) {
        Ok(par) => par,
        Err(e) => { sin_contraste(&e); return None; }
    };
    let plan = match sentinela_alcance::plan::calcular(&raiz, &id, env!("CARGO_PKG_VERSION"), false, None) {
        Ok(plan) => plan,
        Err(e) => { sin_contraste(&e); return None; }
    };
    let real = sentinela_alcance::clasificador::clasificar(&plan.huella.rutas, &sentinela_alcance::stack::Stack::detectar(&raiz), false);
    let sugerencia = sentinela_alcance::clasificador::filtro_de_modulo(&plan.huella.rutas)
        .map(|f| format!("sentinela cargo test {f}"))
        .unwrap_or_else(|| "sentinela cargo test <filtro>".to_owned());
    crate::uso::comprobar(&id, plan.huella.corta(), real, sentinela_alcance::nivel::Nivel::Completo, completa, motivo, &sugerencia).err()
}

/// Separa los flags que son del taller (`--env=`, `--prepath=`, `--proyecto=`) de los de cargo.
///
/// `--local`, `--remoto` y `--dry-run` no existen aquí: `sentinela cargo` siempre compila en el
/// taller. Se aceptan para no romper un script viejo, se avisa y no llegan a cargo.
/// `(env, prepath, proyecto, args de cargo, --local-ram)` ya separados.
pub type FlagsCargo = (Vec<String>, Vec<String>, Option<String>, Vec<String>, bool, Option<u64>);

pub fn partir_flags(args: &[String]) -> anyhow::Result<FlagsCargo> {
    let mut env = Vec::new();
    let mut prepath = Vec::new();
    let mut proyecto = None;
    let mut cargo_args = Vec::new();
    let mut local_ram = false;
    let mut stall_s: Option<u64> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(id) = a.strip_prefix("--proyecto=") {
            if id.is_empty() { anyhow::bail!("--proyecto espera un id"); }
            proyecto = Some(id.to_owned());
        } else if let Some(par) = a.strip_prefix("--env=") {
            if !nombre_de_variable(par) {
                anyhow::bail!("--env espera NOMBRE=valor, no «{par}»");
            }
            env.push(par.to_owned());
        } else if let Some(dir) = a.strip_prefix("--prepath=") {
            if dir.is_empty() {
                anyhow::bail!("--prepath espera un directorio");
            }
            prepath.push(dir.to_owned());
        } else if a == "--local-ram" {
            local_ram = true;
        } else if let Some(n) = a.strip_prefix("--stall-s=") {
            stall_s = Some(n.parse().map_err(|_| anyhow::anyhow!("--stall-s espera segundos, no «{n}»"))?);
        } else if a == "--stall-s" {
            let n = args.get(i + 1).ok_or_else(|| anyhow::anyhow!("--stall-s espera segundos"))?;
            stall_s = Some(n.parse().map_err(|_| anyhow::anyhow!("--stall-s espera segundos, no «{n}»"))?);
            i += 1;
        } else if matches!(a.as_str(), "--local" | "--remoto" | "--dry-run") {
            eprintln!("sentinela cargo: {a} no aplica; siempre compila en el taller");
        } else {
            cargo_args.push(a.clone());
        }
        i += 1;
    }
    Ok((env, prepath, proyecto, cargo_args, local_ram, stall_s))
}

/// Separa `--completa`/`--motivo` (del candado SG-12) de los argumentos de cargo.
///
/// Van dentro de `args` y no como flags de la CLI porque `cargo` es `trailing_var_arg`: un flag
/// declarado en clap nunca llegaría hasta aquí. Un filtro de test llamado literalmente
/// `--completa` quedaría secuestrado; es el precio de un solo mecanismo, y cargo no acepta
/// ese nombre como filtro válido en la práctica.
pub fn partir_completa(args: &[String]) -> (bool, Option<String>, Vec<String>) {
    let (mut completa, mut motivo, mut resto, mut i) = (false, None, Vec::new(), 0);
    while i < args.len() {
        let a = &args[i];
        if a == "--completa" {
            completa = true;
        } else if let Some(m) = a.strip_prefix("--motivo=") {
            motivo = Some(m.to_owned());
        } else if a == "--motivo" {
            if i + 1 < args.len() { motivo = Some(args[i + 1].clone()); i += 1; }
        } else {
            resto.push(a.clone());
        }
        i += 1;
    }
    (completa, motivo, resto)
}

/// ¿Lleva `cargo test` un filtro posicional o un `--test <archivo>` acotado (SG-89)? Los flags con valor (`-p`, `--features`…) no cuentan.
pub fn tiene_filtro(args: &[String]) -> bool {
    const CON_VALOR: &[&str] = &["-p", "--package", "--features", "--target", "--manifest-path", "--test", "--bench", "--example", "--bin", "-j", "--jobs", "--profile", "--crate-type"];
    let (mut i, mut tras_guion) = (0, false);
    while i < args.len() {
        let a = &args[i];
        if !tras_guion && a == "--" { tras_guion = true; i += 1; continue; }
        // SG-89: `--test <archivo>` acota la suite a un binario de pruebas: cuenta como filtro.
        if !tras_guion && a == "--test" { return args.get(i + 1).is_some_and(|s| !s.starts_with('-')); }
        if !tras_guion && a.strip_prefix("--test=").is_some_and(|v| !v.is_empty()) { return true; }
        if !a.starts_with('-') { return true; }
        if !tras_guion && CON_VALOR.contains(&a.as_str()) && !a.contains('=') { i += 1; }
        i += 1;
    }
    false
}

/// `true` si el texto empieza por `NOMBRE=` con un nombre de variable válido.
pub fn nombre_de_variable(par: &str) -> bool {
    let Some((nombre, _)) = par.split_once('=') else { return false };
    let mut chars = nombre.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Todo lo que hace falta para armar la orden: proyecto, árbol, rama y rutas.
#[derive(Debug, Clone)]
pub(crate) struct Plan {
    pub(crate) id: String,
    pub(crate) raiz: PathBuf,
    pub(crate) rutas: Rutas,
    pub(crate) args: Vec<String>,
    pub(crate) env: Vec<String>,
    pub(crate) prepath: Vec<String>,
    pub(crate) nombre_bd: Option<String>,
    pub(crate) base_bd: Option<String>,
    pub(crate) semilla: Option<String>,
    pub(crate) stall_s: Option<u64>,
}

fn intentar(ctx: &Contexto, op: &Opciones, args: &[String]) -> anyhow::Result<i32> {
    let ram_libre = if cfg!(windows) && ctx.taller.local_ram.activo { crate::ram::ram_libre_gb() } else { None };
    eprintln!("{}", crate::overflow::creditos::linea_pool_con_ram(&ctx.taller, ram_libre));
    let mut plan = planificar(ctx, op, args)?;
    plan.args = crate::uso::con_perfil_rapido_si_ignored(&plan.raiz, plan.args);
    // Pista 4 (L2): sesion RAM local si aplica; si no, la cascada normal (66/overflow) sigue intacta.
    if let Some(codigo) = super::local_ram::correr_local_si_aplica(ctx, op, &plan, ram_libre) { return Ok(codigo); }
    // Réplica al día: compilar sobre un árbol viejo da un verde que no corresponde a este código.
    let mutagen = if cfg!(target_os = "windows") {
        Some(ctx.taller.mutagen.as_deref().ok_or_else(|| anyhow::anyhow!("config.toml no declara [sync] binario (Mutagen)"))?)
    } else { None };
    if let Some(m) = mutagen { sync::asegurar(m, &plan.id, &plan.raiz, &ctx.taller.ignores_sync(&plan.id), &ctx.ajustes)?; }

    let sqlx_offline = es_sqlx_offline(&plan.raiz);
    // Overflow SG-23: solo si aplica; si la 66 está libre, la sonda la ejecuta igual (atómico).
    let orden_sin_espera = orden_remota(&plan, &ctx.ajustes, &ctx.taller.bd, sqlx_offline, Some(ctx.taller.overflow.umbral_cola_s));
    // SG-108/SG-109: si el pool se agota, se reintenta con presupuesto en vez de encolar
    // a ciegas en cm-heavy (el waiter sobrevivia al exito del pool y re-ejecutaba). Sin
    // saltados (inapto, p. ej. con BD) se va directo a la 66 como siempre.
    let bound_pool = ctx.taller.overflow.reintento_pool_s;
    let inicio_pool = std::time::Instant::now();
    loop {
        let (resultado, saltados) = crate::overflow::despachar_con_resumen(ctx, &plan, &orden_sin_espera);
        if let Some(resultado) = resultado { return resultado; }
        if saltados.is_empty() { break; }
        let resumen = crate::overflow::resumen_saltados(&saltados);
        if !crate::overflow::debe_reintentar_pool(inicio_pool.elapsed().as_secs(), bound_pool) {
            let titular = crate::overflow::titular_cm_heavy(ctx);
            anyhow::bail!("pool agotado tras {bound_pool} s y la 66 ocupada (titular cm-heavy: {titular}): {resumen} (reintenta cuando haya un motor libre o revisa `sentinela cola`)");
        }
        eprintln!("[sentinela -> pool] sin motor libre ({resumen}); reintento en 15 s (presupuesto {bound_pool} s, llevan {} s)", inicio_pool.elapsed().as_secs());
        std::thread::sleep(std::time::Duration::from_secs(15));
    }
    let motivo_66 = if plan.nombre_bd.is_some() { "con-BD" } else { "taller-66" };
    eprintln!("[sentinela -> 66 | {motivo_66} | 0 bytes SSD]");
    let orden = orden_remota(&plan, &ctx.ajustes, &ctx.taller.bd, sqlx_offline, None);
    let inicio_66 = std::time::Instant::now();
    // Los subcomandos que escriben `Cargo.lock` necesitan la sesión pausada para no perder el archivo.
    let codigo = if escribe_lock(&plan.args) {
        con_lock_pausado(ctx, mutagen, &plan, &orden)?
    } else {
        transporte::correr_heredando(&ctx.ajustes, &orden)?
    };
    let dur = inicio_66.elapsed().as_secs();
    let res = if codigo == 0 { "ok".to_owned() } else { format!("error:{codigo}") };
    crate::uso::registrar_motor("66", &plan.id, &plan.args.join(" "), &res, dur, 0, 0, 0.0);
    if codigo == 255 {
        eprintln!("cargo: no se pudo conectar al taller ({}); reintenta cuando responda", ctx.ajustes.host);
    }
    Ok(codigo)
}

/// Decide proyecto, árbol, rama y base de datos antes de sincronizar nada.
fn planificar(ctx: &Contexto, op: &Opciones, args: &[String]) -> anyhow::Result<Plan> {
    // El `--env` de la CLI llega sin pasar por `partir_flags`: se valida también aquí.
    if let Some(malo) = op.env.iter().find(|p| !nombre_de_variable(p)) {
        anyhow::bail!("--env espera NOMBRE=valor, no «{malo}»");
    }
    let (id, raiz) = ubicar(ctx, op)?;
    let rama = crate::rutas::rama_local(&raiz);
    let rutas = crate::rutas::de(&ctx.ajustes, &id, &rama);

    let proyecto = ctx.taller.proyectos.get(&id).cloned().unwrap_or_default();
    let (nombre_bd, base_bd, semilla) = if ctx.taller.bd_subcomandos.iter().any(|s| s == &args[0]) {
        datos_bd_de(&proyecto, &raiz, &rama)?
    } else {
        (None, None, None)
    };
    Ok(Plan {
        id, raiz, rutas, args: con_target(args),
        env: op.env.clone(), prepath: op.prepath.clone(),
        nombre_bd, base_bd, semilla, stall_s: op.stall_s,
    })
}

/// SG-88: ¿declara el `sqlx` de este `Cargo.toml` la feature `postgres`? Se sigue la
/// declaración línea a línea (tabla inline o `[dependencies.sqlx]`): desde la línea que
/// nombra `sqlx` hasta su cierre (`}` o `]`), buscando `"postgres"`.
pub fn sqlx_usa_postgres(cargo_toml: &str) -> bool {
    // SG-97: la cabecera de tabla ([dependencies.sqlx]) abre la seccion sin cerrarla en la
    // misma linea; la forma inline (sqlx = { ... }) se cierra con la llave.
    let mut en_sqlx = false;
    for linea in cargo_toml.lines() {
        let t = linea.trim();
        if t.starts_with('[') { en_sqlx = t.contains("sqlx"); continue; }
        if t.contains("sqlx") { en_sqlx = true; }
        if en_sqlx && t.contains("\"postgres\"") { return true; }
        if en_sqlx && t.contains('}') { en_sqlx = false; }
    }
    false
}

/// SG-38 + SG-88: ¿el proyecto usa PostgreSQL de verdad? La ficha manda (`bd = false` lo niega,
/// `basedatos`/`bd = true` lo confirma); si no hay ficha, manda la feature `postgres` de
/// `sqlx` en `Cargo.toml` (un `sqlx` solo `sqlite`, como cap-rust, no exige Postgres).
/// No vale el nombre derivado del `[package]`: todo paquete lo tiene.
pub fn usa_bd(proyecto: &crate::taller::ProyectoTaller, cargo_toml: &str) -> bool {
    // SG-97: bdSqlite y bd=false son un solo interruptor (SQLite embebido no es Postgres del taller).
    if proyecto.bd == Some(false) || proyecto.bd_sqlite == Some(true) { return false; }
    proyecto.basedatos.is_some() || proyecto.bd == Some(true) || sqlx_usa_postgres(cargo_toml)
}

/// Nombre de base, base de rama y semilla solo cuando el proyecto usa BD de verdad.
/// El nombre sale de la misma función que usa el `up`: dos derivaciones distintas acabarían
/// apuntando a bases diferentes y los tests correrían contra una que el `up` no prepara.
fn datos_bd_de(
    proyecto: &crate::taller::ProyectoTaller,
    raiz: &std::path::Path,
    rama: &str,
) -> anyhow::Result<(Option<String>, Option<String>, Option<String>)> {
    let toml = std::fs::read_to_string(raiz.join("Cargo.toml")).unwrap_or_default();
    if !usa_bd(proyecto, &toml) { return Ok((None, None, None)); }
    let Some(nombre) = entorno::nombre_base(&toml, rama, proyecto.basedatos.as_deref())? else {
        return Ok((None, None, None));
    };
    // En `main` la base de rama ES la de trabajo: no hay nada que clonar ni sembrar.
    let base = entorno::nombre_base(&toml, "main", proyecto.basedatos.as_deref())?;
    if base.as_deref() == Some(nombre.as_str()) { return Ok((Some(nombre), None, None)); }
    Ok((Some(nombre), base, proyecto.semilla.clone()))
}

/// Proyecto y árbol local: el `--proyecto` del registro manda; si no, el repositorio actual.
fn ubicar(ctx: &Contexto, op: &Opciones) -> anyhow::Result<(String, PathBuf)> {
    if let Some(id) = &op.proyecto {
        let ficha = ctx.ficha(id)?;
        return Ok((ficha.id.clone(), ctx.raiz(ficha)));
    }
    let actual = std::env::current_dir().map_err(|e| anyhow::anyhow!("sin directorio actual: {e}"))?;
    let raiz = git_toplevel(&actual).unwrap_or(actual);
    let id = raiz.file_name().map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| anyhow::anyhow!("no se pudo deducir el proyecto de {}", raiz.display()))?;
    Ok((id, raiz))
}

/// Raíz del repositorio, si `git` sabe cuál es.
fn git_toplevel(dir: &Path) -> Option<PathBuf> {
    let salida = std::process::Command::new("git")
        .args(["-C", &dir.display().to_string(), "rev-parse", "--show-toplevel"])
        .output().ok()?;
    if !salida.status.success() { return None; }
    let texto = String::from_utf8_lossy(&salida.stdout).trim().to_owned();
    if texto.is_empty() { None } else { Some(PathBuf::from(texto)) }
}

/// `cargo xwin` sin `--target` compila para Linux en silencio: se añade el triple de Windows.
pub fn con_target(args: &[String]) -> Vec<String> {
    if args.first().map(String::as_str) != Some("xwin") { return args.to_vec(); }
    if args.iter().any(|a| a == "--target" || a.starts_with("--target=")) { return args.to_vec(); }
    let mut salida = args.to_vec();
    salida.push("--target".to_owned());
    salida.push(TARGET_WINDOWS.to_owned());
    salida
}

/// ¿El proyecto compila `sqlx` con caché de consultas?
pub fn es_sqlx_offline(raiz: &Path) -> bool {
    raiz.join(".sqlx").is_dir()
}

/// ¿`cargo update` o `generate-lockfile`: los que escriben `Cargo.lock` en el taller?
pub fn escribe_lock(args: &[String]) -> bool {
    matches!(args.first().map(String::as_str), Some("update" | "generate-lockfile"))
}

/// Carpeta (relativa a la raíz) donde vive el `Cargo.lock` que hay que traer de vuelta.
pub fn carpeta_del_lock(args: &[String]) -> String {
    let Some(i) = args.iter().position(|a| a == "--manifest-path" || a.starts_with("--manifest-path=")) else {
        return ".".to_owned();
    };
    let ruta = if args[i].contains('=') {
        args[i].split('=').nth(1).unwrap_or("")
    } else {
        args.get(i + 1).map(String::as_str).unwrap_or("")
    };
    // Las barras se normalizan antes de partir: el manifiesto puede venir del portátil con `\`.
    let ruta = ruta.replace('\\', "/");
    match Path::new(&ruta).parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_string_lossy().into_owned(),
        _ => ".".to_owned(),
    }
}

/// SG-56: marca de "compilado en la 66 con estos args". Sin ella, la sonda del overflow manda la
/// orden al pool aunque exista el directorio del target: un cambio de features (p. ej.
/// `--no-default-features`) recompila todo y puede retener `cm-heavy` 15 min.
fn marca_caliente(plan: &Plan) -> String {
    // SG-67: hash de los args completos (antes: sanitizados truncados a 64 chars; dos args
    // con el mismo prefijo largo compartían marca y uno heredaba la calidez del otro).
    let firma = crate::transporte::bytes_a_hex(&crate::transporte::sha256(plan.args.join(" ").as_bytes()));
    format!("{}/.sentinela-caliente-{}", plan.rutas.target.trim_end_matches('/'), &firma[..16])
}

/// La orden que corre en el taller: base de datos de la rama, entorno del taller y `cm-heavy` delante.
fn orden_remota(plan: &Plan, ajustes: &Ajustes, bd: &BaseDatos, sqlx_offline: bool, sin_espera: Option<u64>) -> String {
    let mut pasos = vec![format!("cd {}", cita(&plan.rutas.dir_remoto))];
    let mut entorno = vec![format!("CARGO_TARGET_DIR={}", cita(&plan.rutas.target))];
    let marca = marca_caliente(plan);
    pasos.push(crate::comandos::prefijo_rustc(crate::comandos::rustflags_lld_aplica(&plan.args)));
    if plan.args.first().map(String::as_str) == Some("xwin") { entorno.push(XWIN_CACHE.to_owned()); }
    if sqlx_offline { entorno.push(crate::comandos::SQLX_OFFLINE.trim_end().to_owned()); }
    // Modo sin-espera del overflow (SG-23 + A1.2 + SG-56): si la 66 está ocupada o estos args no
    // se compilaron ya en la 66, sale 76 en el mismo SSH.
    if let Some(umbral) = sin_espera {
        // SG-63/SG-56: caliente solo si la marca es de hace <24 h; si no, al pool sin tocar cm-heavy.
        pasos.push(format!(
            "[ -f {m} ] && [ $(( $(date +%s) - $(stat -c %Y {m}) )) -lt 86400 ] || {{ echo 'sentinela: build frio -> pool' >&2; exit 76; }}",
            m = cita(&marca)
        ));
        entorno.push("CM_HEAVY_SIN_ESPERA=1".to_owned());
        entorno.push(format!("CM_HEAVY_UMBRAL_S={umbral}"));
    }
    // Lo que cada proyecto pide para su build: `--env` y `--prepath` son datos, así que se citan.
    for par in &plan.env {
        let (nombre, valor) = par.split_once('=').unwrap_or((par.as_str(), ""));
        entorno.push(format!("{nombre}={}", cita(valor)));
    }
    if !plan.prepath.is_empty() {
        let dirs: Vec<String> = plan.prepath.iter().map(|d| cita(d)).collect();
        entorno.push(format!("PATH={}:\"$PATH\"", dirs.join(":")));
    }
    if let Some(nombre) = &plan.nombre_bd {
        entorno.push(format!("DATABASE_URL={}", cita(&entorno::url_base(&bd.usuario, &bd.socket, nombre))));
        pasos.push(crate::base::orden_crear(bd, nombre));
        if let Some(base) = &plan.base_bd {
            pasos.push(crate::base::orden_preparar(bd, nombre, base, plan.semilla.as_deref()));
        }
    }
    // La marca se refresca aunque el test falle (el build ya calentó el target) y el código de
    // cargo sale intacto; el `exit 76` de la sonda termina antes de llegar al `;`.
    pasos.push(format!(
        "{} {} cargo {}; rc=$?; touch {} 2>/dev/null; exit $rc",
        entorno.join(" "), ajustes.lock, unir(&plan.args), cita(&marca)
    ));
    format!("bash -lc {}", cita(&pasos.join(" && ")))
}

/// Corre la orden con la sesión pausada y trae el `Cargo.lock` generado.
fn con_lock_pausado(ctx: &Contexto, mutagen: Option<&str>, plan: &Plan, orden: &str) -> anyhow::Result<i32> {
    let Some(mutagen) = mutagen else {
        // SG-1: sin sesion que pausar dentro del taller; el lock se escribe en la replica local.
        let codigo = transporte::correr_heredando(&ctx.ajustes, orden)?;
        return Ok(codigo);
    };
    let sesion = sync::nombre_sesion(&plan.id);
    pausar(mutagen, &sesion, "pause")?;
    // `finally`: la sesión vuelve aunque el cargo falle; si no, el árbol queda sin sincronizar para siempre.
    let resultado = (|| -> anyhow::Result<i32> {
        let codigo = transporte::correr_heredando(&ctx.ajustes, orden)?;
        if codigo == 0 { traer_lock(ctx, plan); }
        Ok(codigo)
    })();
    pausar(mutagen, &sesion, "resume")?;
    resultado
}

/// Trae el `Cargo.lock` de la carpeta del manifiesto a la copia local.
fn traer_lock(ctx: &Contexto, plan: &Plan) {
    let carpeta = carpeta_del_lock(&plan.args);
    let dir = plan.rutas.dir_remoto.trim_end_matches('/');
    let remoto = if carpeta == "." { format!("{dir}/Cargo.lock") } else { format!("{dir}/{carpeta}/Cargo.lock") };
    let destino = crate::ruta::dentro(&crate::ruta::dentro(&plan.raiz, &carpeta), "Cargo.lock");
    if let Err(e) = transporte::traer(&ctx.ajustes, &remoto, &destino) {
        eprintln!("cargo: no se pudo traer Cargo.lock del taller: {e}");
    }
}

/// Pausa o reanuda la sesión; el fallo se dice, no se traga.
fn pausar(mutagen: &str, sesion: &str, accion: &str) -> anyhow::Result<()> {
    let salida = std::process::Command::new(mutagen)
        .args(["sync", accion, sesion]).output()
        .map_err(|e| anyhow::anyhow!("no se pudo abrir {mutagen}: {e}"))?;
    if !salida.status.success() {
        anyhow::bail!("mutagen sync {accion} {sesion}: {}", String::from_utf8_lossy(&salida.stderr).trim());
    }
    Ok(())
}

#[cfg(test)]
mod pruebas;
