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
const TARGET_WINDOWS: &str = "x86_64-pc-windows-msvc";

/// Caché del SDK de cargo-xwin, fuera de `~/.cache` (que `cm-sweep` barre).
const XWIN_CACHE: &str = "XWIN_CACHE_DIR=~/.local/share/cargo-xwin";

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
}

/// Ejecuta cargo en el taller y devuelve su código, sin traducirlo: quien llama decide.
pub fn ejecutar(ctx: &Contexto, op: &Opciones, args: &[String]) -> i32 {
    // Los flags del taller también se aceptan dentro de `args`: los scripts viejos los metían
    // detrás del subcomando y perderlos cambiaría el build en silencio.
    let (completa, motivo, args) = partir_completa(args);
    let args: &[String] = &args;
    let (env, prepath, proyecto, cargo_args, local_ram) = match partir_flags(args) {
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
    // Candado SG-12: `cargo test` sin filtro es la suite entera (ver `candado_suite`).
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
pub type FlagsCargo = (Vec<String>, Vec<String>, Option<String>, Vec<String>, bool);

pub fn partir_flags(args: &[String]) -> anyhow::Result<FlagsCargo> {
    let mut env = Vec::new();
    let mut prepath = Vec::new();
    let mut proyecto = None;
    let mut cargo_args = Vec::new();
    let mut local_ram = false;
    for a in args {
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
        } else if matches!(a.as_str(), "--local" | "--remoto" | "--dry-run") {
            eprintln!("sentinela cargo: {a} no aplica; siempre compila en el taller");
        } else {
            cargo_args.push(a.clone());
        }
    }
    Ok((env, prepath, proyecto, cargo_args, local_ram))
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

/// ¿Lleva `cargo test` un filtro posicional? Los flags con valor (`-p`, `--features`…) no cuentan.
pub fn tiene_filtro(args: &[String]) -> bool {
    const CON_VALOR: &[&str] = &["-p", "--package", "--features", "--target", "--manifest-path", "--test", "--bench", "--example", "--bin", "-j", "--jobs", "--profile", "--crate-type"];
    let (mut i, mut tras_guion) = (0, false);
    while i < args.len() {
        let a = &args[i];
        if !tras_guion && a == "--" { tras_guion = true; i += 1; continue; }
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
}

fn intentar(ctx: &Contexto, op: &Opciones, args: &[String]) -> anyhow::Result<i32> {
    eprintln!("{}", crate::overflow::creditos::linea_pool(&ctx.taller));
    let mut plan = planificar(ctx, op, args)?;
    plan.args = crate::uso::con_perfil_rapido_si_ignored(&plan.raiz, plan.args);
    // Pista 4 (L2): sesion RAM local si aplica; si no, la cascada normal (66/overflow) sigue intacta.
    if let Some(codigo) = super::local_ram::correr_local_si_aplica(ctx, op, &plan) { return Ok(codigo); }
    // Réplica al día: compilar sobre un árbol viejo da un verde que no corresponde a este código.
    let mutagen = if cfg!(target_os = "windows") {
        Some(ctx.taller.mutagen.as_deref().ok_or_else(|| anyhow::anyhow!("config.toml no declara [sync] binario (Mutagen)"))?)
    } else { None };
    if let Some(m) = mutagen { sync::asegurar(m, &plan.id, &plan.raiz, &ctx.taller.ignores(&plan.id), &ctx.ajustes)?; }

    let sqlx_offline = es_sqlx_offline(&plan.raiz);
    // Overflow SG-23: solo si aplica; si la 66 está libre, la sonda la ejecuta igual (atómico).
    let orden_sin_espera = orden_remota(&plan, &ctx.ajustes, &ctx.taller.bd, sqlx_offline, Some(ctx.taller.overflow.umbral_cola_s));
    if let Some(resultado) = crate::overflow::despachar(ctx, &plan, &orden_sin_espera) { return resultado; }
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
    let mut nombre_bd = None;
    let mut base_bd = None;
    let mut semilla = None;
    if ctx.taller.bd_subcomandos.iter().any(|s| s == &args[0]) {
        // El nombre sale de la misma función que usa el `up`: dos derivaciones distintas acabarían
        // apuntando a bases diferentes y los tests correrían contra una que el `up` no prepara.
        let toml = std::fs::read_to_string(raiz.join("Cargo.toml")).unwrap_or_default();
        if let Some(nombre) = entorno::nombre_base(&toml, &rama, proyecto.basedatos.as_deref())? {
            // En `main` la base de rama ES la de trabajo: no hay nada que clonar ni sembrar.
            let base = entorno::nombre_base(&toml, "main", proyecto.basedatos.as_deref())?;
            if base.as_deref() != Some(nombre.as_str()) {
                base_bd = base;
                semilla = proyecto.semilla.clone();
            }
            nombre_bd = Some(nombre);
        }
    }
    Ok(Plan {
        id, raiz, rutas, args: con_target(args),
        env: op.env.clone(), prepath: op.prepath.clone(),
        nombre_bd, base_bd, semilla,
    })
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

/// La orden que corre en el taller: base de datos de la rama, entorno del taller y `cm-heavy` delante.
fn orden_remota(plan: &Plan, ajustes: &Ajustes, bd: &BaseDatos, sqlx_offline: bool, sin_espera: Option<u64>) -> String {
    let mut pasos = vec![format!("cd {}", cita(&plan.rutas.dir_remoto))];
    let mut entorno = vec![
        crate::comandos::SIN_RUSTC_WRAPPER.to_owned(),
        format!("CARGO_TARGET_DIR={}", cita(&plan.rutas.target)),
    ];
    if plan.args.first().map(String::as_str) == Some("xwin") { entorno.push(XWIN_CACHE.to_owned()); }
    if sqlx_offline { entorno.push(crate::comandos::SQLX_OFFLINE.trim_end().to_owned()); }
    // Modo sin-espera del overflow (SG-23): la 66 sale con 76 si está ocupada y desborda.
    if let Some(umbral) = sin_espera {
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
    pasos.push(format!("{} {} cargo {}", entorno.join(" "), ajustes.lock, unir(&plan.args)));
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
mod pruebas {
    use super::*;

    fn bd() -> BaseDatos {
        BaseDatos { usuario: "dev".into(), socket: "/var/run/postgresql".into(), pg_dump_local: None }
    }

    fn plan(args: &[&str]) -> Plan {
        Plan {
            id: "app".into(), raiz: PathBuf::from("/area/app"),
            rutas: Rutas {
                dir_remoto: "~/taller/app".into(), dir_logs: "~/taller/_logs/app".into(),
                target: "/var/tmp/glory-target/app_main".into(),
            },
            args: args.iter().map(|s| (*s).to_owned()).collect(),
            env: Vec::new(), prepath: Vec::new(),
            nombre_bd: None, base_bd: None, semilla: None,
        }
    }

    #[test]
    fn la_base_del_subcomando_es_la_del_up() {
        // El nombre se deriva con `entorno::nombre_base`, la misma que usa `up`: una segunda
        // derivación acabaría apuntando a otra base y los tests correrían contra lo que no se preparó.
        let toml = "[package]
name = \"glory-backend\"
";
        assert_eq!(entorno::nombre_base(toml, "feat/x-1", None).ok().flatten().as_deref(), Some("glory_backend_feat_x_1"));
        // `basedatos` del taller gana: dos proyectos del mismo template no comparten base.
        assert_eq!(entorno::nombre_base(toml, "main", Some("kamples")).ok().flatten().as_deref(), Some("kamples"));
        // Sin `[package]` ni `basedatos` (workspace virtual): no hay base que nombrar.
        assert_eq!(entorno::nombre_base("[workspace]
members = []
", "main", None).ok().flatten(), None);
    }

    #[test]
    fn xwin_lleva_su_target_si_o_si() {
        let sin = con_target(&["xwin".into(), "build".into()]);
        assert_eq!(sin.last().map(String::as_str), Some(TARGET_WINDOWS));
        assert!(sin.contains(&"--target".to_owned()));
        let con = vec!["xwin".to_owned(), "build".to_owned(), "--target".to_owned(), "aarch64-pc-windows-msvc".to_owned()];
        assert_eq!(con_target(&con), con, "un target explícito no se toca");
        // `cargo test` no se toca: el target de Windows en tests corrientes duplicaría el build.
        let test = vec!["test".to_owned()];
        assert_eq!(con_target(&test), test);
    }

    #[test]
    fn el_lock_sale_de_la_carpeta_de_su_manifiesto() {
        assert_eq!(carpeta_del_lock(&["update".into()]), ".");
        assert_eq!(carpeta_del_lock(&["update".into(), "--manifest-path".into(), "pulse/Cargo.toml".into()]), "pulse");
        assert_eq!(carpeta_del_lock(&["update".into(), "--manifest-path=pulse/Cargo.toml".into()]), "pulse");
        assert_eq!(carpeta_del_lock(&["update".into(), "--manifest-path".into(), r"pulse\Cargo.toml".into()]), "pulse");
        assert!(escribe_lock(&["update".into()]));
        assert!(!escribe_lock(&["test".into()]));
    }

    #[test]
    fn la_orden_crea_la_base_antes_de_cargo() {
        let mut p = plan(&["test"]);
        p.nombre_bd = Some("app_feat".into());
        p.base_bd = Some("app".into());
        p.semilla = Some("scripts/s.sql".into());
        let ajustes = Ajustes {
            lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(), dir_remoto: "/home/dev/taller".into(),
            target_base: "/var/tmp/glory-target".into(), lock: "/usr/local/bin/cm-heavy".into(),
        };
        let orden = orden_remota(&p, &ajustes, &bd(), true, None);
        let crear = orden.find("CREATE DATABASE").unwrap_or(usize::MAX);
        let clon = orden.find("pg_dump").unwrap_or(usize::MAX);
        let cargo = orden.find("cargo test").unwrap_or(usize::MAX);
        assert!(crear < clon && clon < cargo, "{orden}");
        assert!(orden.contains("SQLX_OFFLINE=true"), "{orden}");
        // La orden entera va citada para `bash -lc`, así que las comillas internas quedan escapadas:
        // se comprueba el dato, no su cita.
        // Misma URL que arma `up` (socket codificado): si difiriera, la prueba iría a otra base.
        assert!(orden.contains("postgres://dev@%2Fvar%2Frun%2Fpostgresql/app_feat"), "{orden}");
        assert!(orden.contains("/usr/local/bin/cm-heavy cargo"), "{orden}");
        // En `main` no se clona la base de trabajo sobre sí misma: no hay ningún `pg_dump`.
        let mut main = p.clone();
        main.nombre_bd = Some("app".into());
        main.base_bd = None;
        assert!(!orden_remota(&main, &ajustes, &bd(), false, None).contains("pg_dump"));
    }

    fn ajustes() -> Ajustes {
        Ajustes {
            lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(), dir_remoto: "/home/dev/taller".into(),
            target_base: "/var/tmp/glory-target".into(), lock: "/usr/local/bin/cm-heavy".into(),
        }
    }

    #[test]
    fn el_entorno_extra_llega_al_taller_citado() {
        // [por que] Un build cruzado necesita RUSTFLAGS y el llvm de lld-link; sin ellos cada
        // proyecto abrió su propio `ssh … cargo` fuera de `cm-heavy` (caso 2026-10-19).
        let mut p = plan(&["xwin", "build"]);
        p.env = vec!["RUSTFLAGS=-C link-arg=a b".into()];
        p.prepath = vec!["/home/dev/.local/bin".into()];
        let orden = orden_remota(&p, &ajustes(), &bd(), false, None);
        assert!(orden.contains("RUSTFLAGS=") && orden.contains("-C link-arg=a b"), "{orden}");
        // La orden va citada para `bash -lc` y las comillas salen escapadas: se comprueba el dato.
        assert!(orden.contains("/home/dev/.local/bin"), "{orden}");
        assert!(orden.contains(":\"$PATH\""), "{orden}");
        assert!(orden.contains("XWIN_CACHE_DIR=~"), "{orden}");
    }

    #[test]
    fn los_flags_del_taller_no_llegan_a_cargo() {
        let args: Vec<String> = ["--env=A=1", "--prepath=/x", "--proyecto=app", "--local", "--dry-run", "test", "-p", "app"]
            .iter().map(|s| (*s).to_owned()).collect();
        let Ok((env, prepath, proyecto, cargo, _local_ram)) = partir_flags(&args) else { return };
        assert_eq!(proyecto.as_deref(), Some("app"));
        assert_eq!(env, vec!["A=1".to_owned()]);
        assert_eq!(prepath, vec!["/x".to_owned()]);
        assert_eq!(cargo, vec!["test".to_owned(), "-p".to_owned(), "app".to_owned()]);
        assert!(partir_flags(&["--local-ram".into(), "check".into()]).is_ok_and(|f| f.4 && f.3 == vec!["check".to_owned()]));
        // Un `--env` sin `NOMBRE=` válido es un error, no un argumento que cargo no entiende.
        assert!(partir_flags(&["--env=1A=x".into()]).is_err());
        assert!(partir_flags(&["--env=SOLO".into()]).is_err());
        assert!(nombre_de_variable("A=1"));
        assert!(!nombre_de_variable("A"));
    }

    #[test]
    fn sin_base_de_datos_la_orden_no_lleva_sqlx_ni_url() {
        let ajustes = Ajustes {
            lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(), dir_remoto: "/home/dev/taller".into(),
            target_base: "/var/tmp/glory-target".into(), lock: "/usr/local/bin/cm-heavy".into(),
        };
        let orden = orden_remota(&plan(&["check"]), &ajustes, &bd(), false, None);
        assert!(!orden.contains("DATABASE_URL"), "{orden}");
        assert!(!orden.contains("SQLX_OFFLINE"), "{orden}");
        assert!(orden.starts_with("bash -lc "), "{orden}");
        assert!(orden.contains("RUSTC_WRAPPER= "), "{orden}");
    }

    #[test]
    fn la_suite_sin_filtro_se_detecta_entre_flags() {
        let v = |xs: &[&str]| xs.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
        assert!(!tiene_filtro(&v(&["--workspace"])));
        assert!(!tiene_filtro(&v(&["-p", "app", "--no-default-features"])));
        assert!(!tiene_filtro(&v(&["--features", "x", "--", "--nocapture"])));
        assert!(tiene_filtro(&v(&["mi_filtro"])));
        assert!(tiene_filtro(&v(&["-p", "app", "mi_filtro"])));
        assert!(tiene_filtro(&v(&["--", "mi_filtro"])));
    }

    #[test]
    fn completa_y_motivo_no_llegan_a_cargo() {
        let args: Vec<String> = ["test", "--completa", "--motivo", "pre-deploy v2", "-p", "app"]
            .iter().map(|s| (*s).to_owned()).collect();
        let (completa, motivo, resto) = partir_completa(&args);
        assert!(completa);
        assert_eq!(motivo.as_deref(), Some("pre-deploy v2"));
        assert_eq!(resto, vec!["test".to_owned(), "-p".to_owned(), "app".to_owned()]);
        let (c2, m2, r2) = partir_completa(&["test".to_owned(), "--motivo=porque sí".to_owned()]);
        assert!(!c2);
        assert_eq!(m2.as_deref(), Some("porque sí"));
        assert_eq!(r2, vec!["test".to_owned()]);
    }
}
