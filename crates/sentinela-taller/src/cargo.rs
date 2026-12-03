/*! `sentinela cargo <args…>`: cargo remoto en la 89, con lo que el taller exige.

[por que un verbo y no solo `node scripts/run-cargo.mjs`] Ese script es la vía temporal hasta que
`sentinela` sustituya al tablero; aquí la orden vive en el binario que ya se va a quedar, con las
mismas garantías: réplica al día antes de compilar, candado de carga pesada en la 89, target por
proyecto y rama, y base de datos de la rama (`paquete_rama`) preparada cuando el subcomando la usa.

[por que la base se crea en la misma orden] Si `cargo test` arrancara antes de existir la base,
los tests que la tocan fallarían por «database does not exist» y el error parecería del código. La
creación es idempotente y va delante; la clonación del esquema solo si la base de rama está vacía.

[por que `Cargo.lock` tiene su ruta] La réplica es one-way: la 89 devuelve el árbol a la copia del
portátil en segundos. Un lock generado por `cargo update` desaparecería antes de poder copiarlo, así
que se pausa Mutagen, se corre cargo, se trae el lock y se reanuda (siempre, también al fallar).

[por que `SQLX_OFFLINE` solo si hay `.sqlx`] Forzarlo sin caché de consultas hace que `sqlx` no
compile (`no cached data`); sin él, `sqlx` intenta conectarse a la base en tiempo de compilación y
en la 89 puede no haber ninguna. Cada caso pide lo suyo, y el proyecto dice cuál es con su carpeta. */

use std::path::{Path, PathBuf};

use crate::cita::{cita, unir};
use crate::config::Ajustes;
use crate::contexto::Contexto;
use crate::rutas::Rutas;
use crate::taller::BaseDatos;
use crate::{binario, mutagen as sync, transporte};

/// Triple del build cruzado: sin `--target` `cargo xwin` compila para Linux en silencio.
const TARGET_WINDOWS: &str = "x86_64-pc-windows-msvc";

/// Caché del SDK de cargo-xwin, fuera de `~/.cache` (que `cm-sweep` barre).
const XWIN_CACHE: &str = "XWIN_CACHE_DIR=~/.local/share/cargo-xwin";

/// `sentinela cargo <args…>`.
#[derive(Debug, Clone, Default)]
pub struct Opciones {
    /// Proyecto del registro; sin él se toma del repositorio donde está el directorio actual.
    pub proyecto: Option<String>,
}

/// Ejecuta cargo en la 89 y devuelve su código, sin traducirlo: quien llama decide.
pub fn ejecutar(ctx: &Contexto, op: &Opciones, args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("sentinela cargo: falta el subcomando (p. ej. check, test, build)");
        return 64;
    }
    match intentar(ctx, op, args) {
        Ok(codigo) => codigo,
        Err(e) => {
            eprintln!("cargo {}: {e}", args[0]);
            1
        }
    }
}

/// Todo lo que hace falta para armar la orden: proyecto, árbol, rama y rutas.
#[derive(Debug, Clone)]
struct Plan {
    id: String,
    raiz: PathBuf,
    rutas: Rutas,
    args: Vec<String>,
    nombre_bd: Option<String>,
    base_bd: Option<String>,
    semilla: Option<String>,
}

fn intentar(ctx: &Contexto, op: &Opciones, args: &[String]) -> anyhow::Result<i32> {
    let plan = planificar(ctx, op, args)?;
    // Réplica al día: compilar sobre un árbol viejo da un verde que no corresponde a este código.
    let mutagen = ctx.taller.mutagen.as_deref()
        .ok_or_else(|| anyhow::anyhow!("taller.json no declara sync.binario (Mutagen)"))?;
    sync::asegurar(mutagen, &plan.id, &plan.raiz, &ctx.taller.ignores(&plan.id), &ctx.ajustes)?;

    let orden = orden_remota(&plan, &ctx.ajustes, &ctx.taller.bd, es_sqlx_offline(&plan.raiz));
    // Los subcomandos que escriben `Cargo.lock` necesitan la sesión pausada para no perder el archivo.
    if escribe_lock(&plan.args) { return con_lock_pausado(ctx, mutagen, &plan, &orden); }
    let codigo = transporte::correr_heredando(&ctx.ajustes, &orden)?;
    if codigo == 255 {
        eprintln!("cargo: no se pudo conectar a la 89 ({}); reintenta cuando responda", ctx.ajustes.host);
    }
    Ok(codigo)
}

/// Decide proyecto, árbol, rama y base de datos antes de sincronizar nada.
fn planificar(ctx: &Contexto, op: &Opciones, args: &[String]) -> anyhow::Result<Plan> {
    let (id, raiz) = ubicar(ctx, op)?;
    let rama = crate::rutas::rama_local(&raiz);
    let rutas = crate::rutas::de(&ctx.ajustes, &id, &rama);

    let proyecto = ctx.taller.proyectos.get(&id).cloned().unwrap_or_default();
    let mut nombre_bd = None;
    let mut base_bd = None;
    let mut semilla = None;
    if ctx.taller.bd_subcomandos.iter().any(|s| s == &args[0]) {
        let toml = std::fs::read_to_string(raiz.join("Cargo.toml")).ok();
        let paquete = toml.as_deref().and_then(|t| binario::parsear_cargo_toml(t).0);
        // Sin `[package]` (workspace virtual) ni `basedatos` en el taller: proyecto sin base.
        if paquete.is_some() || proyecto.basedatos.is_some() {
            let nombre = nombre_base_datos(paquete.as_deref(), &rama, proyecto.basedatos.as_deref())
                .ok_or_else(|| anyhow::anyhow!("no se pudo derivar el nombre de la base de datos de {id}"))?;
            let base = nombre_base_datos(paquete.as_deref(), "main", proyecto.basedatos.as_deref());
            // En `main` la base de rama ES la de trabajo: no hay nada que clonar ni sembrar.
            if base.as_deref() != Some(nombre.as_str()) {
                base_bd = base;
                semilla = proyecto.semilla.clone();
            }
            nombre_bd = Some(nombre);
        }
    }
    Ok(Plan { id, raiz, rutas, args: con_target(args), nombre_bd, base_bd, semilla })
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

/// Nombre de la base de datos de la rama: `paquete` en `main`/`master`, `paquete_rama` fuera.
///
/// [por que `basedatos` gana al paquete] Proyectos del mismo template comparten `[package].name` y
/// sin él comparten base en la 89, con lo que los tests de uno pisan los del otro.
pub fn nombre_base_datos(paquete: Option<&str>, rama: &str, base: Option<&str>) -> Option<String> {
    let mut nombre = base.map(str::to_owned).or_else(|| paquete.map(|p| p.replace('-', "_")))?;
    if rama != "main" && rama != "master" {
        let sufijo: String = rama.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        nombre = format!("{nombre}_{sufijo}");
    }
    let nombre = nombre.to_lowercase();
    // PostgreSQL recorta a 63 bytes: uno más largo no crea la base con el nombre que se va a usar.
    if nombre.len() > 63 || !nombre.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return None;
    }
    Some(nombre)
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

/// ¿`cargo update` o `generate-lockfile`: los que escriben `Cargo.lock` en la 89?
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

/// La orden que corre la 89: base de datos de la rama, entorno del taller y `cm-heavy` delante.
fn orden_remota(plan: &Plan, ajustes: &Ajustes, bd: &BaseDatos, sqlx_offline: bool) -> String {
    let mut pasos = vec![format!("cd {}", cita(&plan.rutas.dir_remoto))];
    let mut entorno = vec![
        crate::comandos::SIN_RUSTC_WRAPPER.to_owned(),
        format!("CARGO_TARGET_DIR={}", cita(&plan.rutas.target)),
    ];
    if plan.args.first().map(String::as_str) == Some("xwin") { entorno.push(XWIN_CACHE.to_owned()); }
    if sqlx_offline { entorno.push(crate::comandos::SQLX_OFFLINE.trim_end().to_owned()); }
    if let Some(nombre) = &plan.nombre_bd {
        entorno.push(format!("DATABASE_URL={}", cita(&url_bd(bd, nombre))));
        pasos.push(crear_base(bd, nombre));
        if let Some(base) = &plan.base_bd { pasos.push(preparar_base(bd, nombre, base, plan.semilla.as_deref())); }
    }
    pasos.push(format!("{} {} cargo {}", entorno.join(" "), ajustes.lock, unir(&plan.args)));
    format!("bash -lc {}", cita(&pasos.join(" && ")))
}

/// URL de la base por el socket Unix (el rol `dev` entra por `peer`, sin contraseña).
fn url_bd(bd: &BaseDatos, nombre: &str) -> String {
    format!("postgres://{}@{}/{nombre}", bd.usuario, bd.socket)
}

/// `psql` contra una base, con la entrada estándar disponible.
fn psql(bd: &BaseDatos, db: &str, extra: &str) -> String {
    format!("psql -h {} -U {} -d {db} -v ON_ERROR_STOP=1 -q {extra}", bd.socket, bd.usuario)
}

/// `CREATE DATABASE` idempotente; entre paréntesis, para que un fallo de `cd` no cree nada.
pub fn crear_base(bd: &BaseDatos, nombre: &str) -> String {
    let consulta = cita(&format!("SELECT 1 FROM pg_database WHERE datname='{nombre}'"));
    let crear = cita(&format!("CREATE DATABASE \"{nombre}\""));
    let postgres = psql(bd, "postgres", "-qtAc");
    format!("( {postgres} {consulta} | grep -qx 1 || {postgres} {crear} )")
}

/// Clona el esquema de la base de trabajo y aplica la semilla, solo si la base de rama está vacía.
pub fn preparar_base(bd: &BaseDatos, nombre: &str, base: &str, semilla: Option<&str>) -> String {
    let tablas = "SELECT count(*) FROM information_schema.tables WHERE table_schema='public'";
    let vacia = format!("[ \"$({})\" = 0 ]", psql(bd, nombre, &format!("-qtAc {}", cita(tablas))));
    let mut pasos = vec![format!(
        "pg_dump -h {} -U {} --schema-only --no-owner --no-acl {base} | {}",
        bd.socket, bd.usuario, psql(bd, nombre, "-f -"),
    )];
    if let Some(s) = semilla { pasos.push(psql(bd, nombre, &format!("-f {}", cita(s)))); }
    format!("if {vacia}; then {}; fi", pasos.join(" && "))
}

/// Corre la orden con la sesión pausada y trae el `Cargo.lock` generado.
fn con_lock_pausado(ctx: &Contexto, mutagen: &str, plan: &Plan, orden: &str) -> anyhow::Result<i32> {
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
    let destino = plan.raiz.join(&carpeta).join("Cargo.lock");
    if let Err(e) = transporte::traer(&ctx.ajustes, &remoto, &destino) {
        eprintln!("cargo: no se pudo traer Cargo.lock de la 89: {e}");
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
            nombre_bd: None, base_bd: None, semilla: None,
        }
    }

    #[test]
    fn el_nombre_de_base_sigue_la_rama() {
        assert_eq!(nombre_base_datos(Some("glory-backend"), "main", None).as_deref(), Some("glory_backend"));
        assert_eq!(nombre_base_datos(Some("glory-backend"), "master", None).as_deref(), Some("glory_backend"));
        assert_eq!(nombre_base_datos(Some("glory-backend"), "feat/x-1", None).as_deref(), Some("glory_backend_feat_x_1"));
        // `basedatos` del taller gana: dos proyectos del mismo template no comparten base.
        assert_eq!(nombre_base_datos(Some("glory-backend"), "main", Some("kamples")).as_deref(), Some("kamples"));
        // Sin paquete (workspace virtual) ni `basedatos`: no hay base que nombrar.
        assert_eq!(nombre_base_datos(None, "main", None), None);
        assert_eq!(nombre_base_datos(Some(&"x".repeat(70)), "main", None), None);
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
            lugar: "taller".into(), host: "dev89".into(), dir_remoto: "~/taller".into(),
            target_base: "/var/tmp/glory-target".into(), lock: "/usr/local/bin/cm-heavy".into(),
        };
        let orden = orden_remota(&p, &ajustes, &bd(), true);
        let crear = orden.find("CREATE DATABASE").unwrap_or(usize::MAX);
        let clon = orden.find("pg_dump").unwrap_or(usize::MAX);
        let cargo = orden.find("cargo test").unwrap_or(usize::MAX);
        assert!(crear < clon && clon < cargo, "{orden}");
        assert!(orden.contains("SQLX_OFFLINE=true"), "{orden}");
        // La orden entera va citada para `bash -lc`, así que las comillas internas quedan escapadas:
        // se comprueba el dato, no su cita.
        assert!(orden.contains("DATABASE_URL=") && orden.contains("postgres://dev@/var/run/postgresql/app_feat"), "{orden}");
        assert!(orden.contains("/usr/local/bin/cm-heavy cargo"), "{orden}");
        // En `main` no se clona la base de trabajo sobre sí misma: no hay ningún `pg_dump`.
        let mut main = p.clone();
        main.nombre_bd = Some("app".into());
        main.base_bd = None;
        assert!(!orden_remota(&main, &ajustes, &bd(), false).contains("pg_dump"));
    }

    #[test]
    fn sin_base_de_datos_la_orden_no_lleva_sqlx_ni_url() {
        let ajustes = Ajustes {
            lugar: "taller".into(), host: "dev89".into(), dir_remoto: "~/taller".into(),
            target_base: "/var/tmp/glory-target".into(), lock: "/usr/local/bin/cm-heavy".into(),
        };
        let orden = orden_remota(&plan(&["check"]), &ajustes, &bd(), false);
        assert!(!orden.contains("DATABASE_URL"), "{orden}");
        assert!(!orden.contains("SQLX_OFFLINE"), "{orden}");
        assert!(orden.starts_with("bash -lc "), "{orden}");
        assert!(orden.contains("RUSTC_WRAPPER= "), "{orden}");
    }
}
