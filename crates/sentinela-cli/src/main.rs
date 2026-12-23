//! Binario `sentinela`. La lógica vive en los otros crates; aquí solo el contrato de la CLI.
//!
//! [por que `std::process::exit` y no `?`] Un gate necesita decir «hay hallazgos» con el código
//! de salida (1), distinto de «no se pudo ejecutar» (2); `?` siempre saldría con 1.

use std::path::PathBuf;

mod cli;

use clap::Parser;
use cli::{Cli, ColabComando, Comando, ConfigComando, HookComando, RamComando, TallerComando};

mod alcance;
mod check;
mod check_todos;
mod lectura;
mod mando;
mod prueba;
mod remoto;

fn main() {
    // `--reportando-estado` lo pone el envoltorio al relanzarse: se quita antes de que `clap` lo
    // vea, para no registrarlo como argumento de nadie.
    let args: Vec<String> = std::env::args().filter(|a| a != "--reportando-estado").collect();
    if let Some(codigo) = sentinela_taller::estado_linea::envolver() {
        std::process::exit(codigo);
    }
    std::process::exit(comando(Cli::parse_from(args)));
}

/// Traduce el comando al crate que lo ejecuta y devuelve su código de salida.
///
/// [por que una función y no todo en `main`] Las ramas del contrato crecen con cada subcomando; una
/// `main` de cien líneas esconde el despacho entre la lógica de cada rama.
fn comando(cli: Cli) -> i32 {
    match cli.comando {
        Comando::Check { all, todos, tocados_stdin, raiz: r, json, rutas, alcance, en_taller } => check::ejecutar(
            &check::Opciones { todo: all, todos, tocados_stdin, raiz: ruta(r), json, rutas,
                alcance: alcance.map(PathBuf::from), en_taller }),
        Comando::Alcance { raiz: r, proyecto, completo, completa, motivo, nivel, salida } => {
            let r = ruta(r);
            let proyecto = proyecto.unwrap_or_else(|| nombre_de_proyecto(&r));
            alcance::ejecutar(&alcance::Opciones { raiz: r, proyecto, completo, completa, motivo, nivel, salida: salida.map(PathBuf::from) })
        }
        Comando::Test { filtro, alcance, raiz: r, proyecto, en_taller, completa, motivo } => {
            preparar_prueba(&ruta(r), &proyecto, filtro, alcance.map(PathBuf::from), en_taller, completa, motivo)
        }
        Comando::Close { id, tarea, raiz: r } => sentinela_taller::cierre::ejecutar(
            &sentinela_taller::cierre::Opciones { id: id.as_deref(), tarea: &tarea, raiz: ruta(r) }),
        Comando::Reglas { json } => resultado(sentinela_taller::reglas(json)),
        Comando::Explicar { regla, json } => resultado(sentinela_taller::explicar(&regla, json)),
        Comando::SelfInstall { host, dir, rollback } => instalar(host, dir, rollback),
        Comando::DocsSync { host } => docs_sync(host),
        Comando::Ignore { id, motivo } => uno(sentinela_taller::proyectos::ignorar(&id, &motivo)),
        Comando::Unignore { id } => uno(sentinela_taller::proyectos::designorar(&id)),
        Comando::Doctor { json } => sentinela_taller::diagnostico::doctor(json),
        Comando::Problemas { proyecto, json, area } => {
            sentinela_taller::diagnostico::problemas(proyecto.as_deref(), json, area.as_deref())
        }
        Comando::Uso { horas, motores } => sentinela_taller::uso::ejecutar(horas, motores),
        Comando::Ruta { proyecto, vivo } => sentinela_taller::gestion::pool::ruta(proyecto.as_deref(), vivo),
        Comando::Cola => cola(),
        Comando::Ram(accion) => {
            let accion = match accion { RamComando::Up => "up", RamComando::Down => "down", RamComando::Status => "status", RamComando::Limpiar => "limpiar" };
            uno(sentinela_taller::ram::ejecutar(accion))
        }
        Comando::Colab(accion) => {
            let accion = match accion { ColabComando::Up => "up", ColabComando::Status => "status", ColabComando::Stop => "stop", ColabComando::Limpiar => "limpiar" };
            sentinela_taller::overflow::colab::ejecutar_cli(accion)
        }
        Comando::Alta { objetivo, area, aplicar } => {
            uno(sentinela_taller::proyectos::alta(objetivo.as_deref(), area.as_deref(), aplicar))
        }
        Comando::Bloqueo { id, espera, mantener } => bloquear(&id, espera, mantener),
        Comando::Hook(HookComando::Install { raiz: r, global }) => hook_instalar(r, global),
        Comando::Hook(HookComando::Verificar { raiz: r, global }) => {
            if global { sentinela_taller::hook::verificar_global() } else { sentinela_taller::hook::verificar(&ruta(r)) }
        }
        Comando::Heavy { comando } => {
            // Un `heavy` de fuera del taller es casi siempre un error de dedo: el contrato del taller
            // dice que nada compila fuera de `cm-heavy`, y aquí estamos dentro de él.
            if cfg!(not(target_os = "linux")) {
                eprintln!("sentinela: `heavy` solo tiene sentido en el taller (Linux); aquí no hay cola que pedir");
                return 2;
            }
            sentinela_infra::heavy::ejecutar(&comando, &sentinela_infra::heavy::Config::default())
        }
        Comando::SweepDev { dry_run } => {
            if cfg!(not(target_os = "linux")) {
                eprintln!("sentinela: `sweep-dev` corre en el taller (Linux); nada que barrer aquí");
                return 2;
            }
            sentinela_infra::sweep::ejecutar(dry_run)
        }
        Comando::Sonda { registrar } => sentinela_infra::sonda::ejecutar(registrar),
        Comando::Vigilar => sentinela_infra::vigilante::ejecutar(),
        Comando::Up { id, bd, sin_bd, dev, build, permanente, no_permanente, solo_tunel, sin_compilar, forzar_build, area } => {
            let args = mando::UpArgs {
                id: id.clone(), bd, sin_bd, dev, build,
                permanente: if permanente { Some(true) } else if no_permanente { Some(false) } else { None },
                solo_tunel, sin_compilar, forzar_build, area,
            };
            con_bloqueo(&id, || mando::up(&args))
        }
        Comando::Stop { id, area, ociosos } => stop_despacho(id, area, ociosos),
        Comando::Precalentar { proyecto, todos, instalar_cron } => mando::precalentar(proyecto.as_deref(), todos, instalar_cron, &None),
        Comando::Status { id, con_ignorados, area } => mando::status(id.as_deref(), con_ignorados, &area),
        Comando::Logs { id, lineas, area } => mando::logs(&id, lineas, &area),
        Comando::Open { id, area } => mando::open(&id, &area),
        Comando::Permanente { id, si, no, area } => {
            mando::permanente(&id, if si { Some(true) } else if no { Some(false) } else { None }, &area)
        }
        Comando::App { id, area } => con_bloqueo(&id, || mando::app(&id, &area)),
        Comando::Artefactos { json, area } => mando::artefactos(json, &area),
        Comando::Puertos { json, area } => mando::puertos(json, &area),
        Comando::Cargo { args, env, prepath, proyecto, area } => comando_cargo(&args, &env, &prepath, &proyecto, &area),
        Comando::Audit { proyecto, json, fresco, area } => mando::audit(&proyecto, json, fresco, &area),
        Comando::Privacidad { staged, todo, historial, raiz: r, config } => {
            mando::privacidad(staged, todo, historial, &r, &config)
        }
        Comando::PublicarHost { host, puerto, proyecto, copiar_acceso, repuntar, aplicar, area } => {
            mando::publicar_host(&mando::PublicarArgs { host, puerto, proyecto, copiar_acceso, repuntar, aplicar, area })
        }
        Comando::Run { comando, colab, proyecto, area } => mando::run(&comando, colab, &proyecto, &area),
        Comando::Guardia { accion, comando } => mando::guardia(&accion, &comando),
        Comando::Config(ConfigComando::Doctor) => resultado(sentinela_taller::config::doctor()),
        Comando::Config(ConfigComando::Migrar { area, aplicar }) => {
            resultado(sentinela_taller::config::migrar(area.as_deref(), aplicar))
        }
        Comando::Taller(TallerComando::CambiarHost { alias, modo, sin_mutagen, area }) => {
            mando::cambiar_host(&alias, &modo, sin_mutagen, &area)
        }
    }
}

/// A2.1: solo serializa `Cargo.lock` (`update`/`generate-lockfile`); check/clippy/test corren en paralelo por motor.
fn comando_cargo(args: &[String], env: &[String], prepath: &[String], proyecto: &Option<String>, area: &Option<String>) -> i32 {
    let id = proyecto.clone().unwrap_or_else(|| nombre_de_proyecto(&PathBuf::from(".")));
    let muta_lock = args.iter().find(|a| !a.starts_with('-'))
        .is_some_and(|s| matches!(s.as_str(), "update" | "generate-lockfile"));
    if muta_lock {
        con_bloqueo(&id, || mando::cargo(args, env, prepath, proyecto, area))
    } else {
        mando::cargo(args, env, prepath, proyecto, area)
    }
}

/// `--raiz` opcional: sin valor, el directorio actual.
fn ruta(r: Option<String>) -> PathBuf {
    r.map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// `sentinela hook install`: global o del repo; `2` si falla (no es hallazgo de gate).
fn hook_instalar(raiz: Option<String>, global: bool) -> i32 {
    let resultado = if global {
        sentinela_taller::hook::instalar_global()
    } else {
        sentinela_taller::hook::instalar(&ruta(raiz))
    };
    match resultado {
        Ok(()) => 0,
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

/// Error de uso o de contrato con `1`; los comandos de gestión usan este código.
fn uno(r: anyhow::Result<()>) -> i32 {
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("sentinela: {e}");
            1
        }
    }
}

/// `sentinela bloqueo`: exclusión local del proyecto, con `75` si otro agente lo tiene.
/// SG-15: foto de la cola; en el portatil se delega en el taller, en el taller se lee local.
fn cola() -> i32 {
    if cfg!(target_os = "linux") {
        println!("{}", sentinela_infra::heavy::foto_cola(&sentinela_infra::heavy::Config::default()));
        return 0;
    }
    match sentinela_taller::config::ajustes() {
        Ok(a) => remoto::delegar(&a.host, &format!("{} cola", remoto::SENTINELA_REMOTO), &[]),
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

/// `stop [<id>] [--ociosos]`: con id manda el bloqueo por proyecto; sin id, solo ociosos.
fn stop_despacho(id: Option<String>, area: Option<String>, ociosos: bool) -> i32 {
    match (id, ociosos) {
        (Some(id), _) => con_bloqueo(&id, || mando::stop(&id, &area)),
        (None, true) => mando::stop_ociosos(&area),
        (None, false) => { eprintln!("sentinela: stop sin <id> (usa --ociosos para las sesiones --dev ociosas)"); 2 }
    }
}

fn bloquear(id: &str, espera: u64, mantener: u64) -> i32 {
    match sentinela_taller::bloqueo::tomar(id, std::time::Duration::from_secs(espera)) {
        Ok(bloqueo) => {
            println!("OK (lock {id} tomado en {})", bloqueo.camino().display());
            if mantener > 0 { std::thread::sleep(std::time::Duration::from_secs(mantener)); }
            bloqueo.soltar();
            0
        }
        Err(e) => {
            eprintln!("sentinela: BLOQUEADO(75): {e}");
            75
        }
    }
}

/// Resuelve de la config lo que `test` necesita para llegar al taller.
fn preparar_prueba(
    raiz: &std::path::Path,
    proyecto: &Option<String>,
    filtro: Option<String>,
    alcance: Option<PathBuf>,
    en_taller: bool,
    completa: bool,
    motivo: Option<String>,
) -> i32 {
    let ajustes = match sentinela_taller::config::ajustes() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    // El análisis vive en el taller; sin esta parada, `--local` compilaría en el portátil.
    if !en_taller && ajustes.lugar != "taller" {
        eprintln!("sentinela: [analisis] lugar = {:?}: `test` solo sabe correr en el taller", ajustes.lugar);
        return 2;
    }
    let nombre = proyecto.clone().or_else(|| {
        alcance.as_ref().and_then(|r| sentinela_alcance::Manifiesto::leer(r).ok()).map(|m| m.proyecto)
    }).unwrap_or_else(|| nombre_de_proyecto(raiz));
    let rama = alcance_de_rama(&alcance);
    prueba::ejecutar(&prueba::Opciones {
        alcance,
        // En el taller la réplica ya es la raíz; llega con `~` y se expande aquí.
        raiz: sentinela_taller::ruta::con_tilde(raiz),
        proyecto: Some(nombre.clone()),
        filtro,
        completa,
        motivo,
        host: ajustes.host,
        dir_remoto: format!("{}/{}", ajustes.dir_remoto.trim_end_matches('/'), nombre),
        target: format!("{}/{}_{}", ajustes.target_base.trim_end_matches('/'), nombre, rama),
        target_base: ajustes.target_base.clone(),
        // `cm-heavy` vive en `/usr/local/bin`, que el PATH no interactivo de ssh puede no traer
        // (y el `preludio` del taller mete el node por delante). Ruta absoluta, sin adivinar.
        lock: sentinela_taller::config::ruta_lock(&ajustes.lock),
        en_taller,
    })
}

/// Rama del manifiesto, saneada como `rcargo`: el target es `<proyecto>_<rama-slug>`.
fn alcance_de_rama(alcance: &Option<PathBuf>) -> String {
    let rama = alcance.as_ref()
        .and_then(|r| sentinela_alcance::Manifiesto::leer(r).ok())
        .map(|m| m.rama)
        .unwrap_or_else(|| "main".to_owned());
    let limpio: String = rama.to_lowercase().chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let limpio = limpio.trim_matches('-').to_owned();
    if limpio.is_empty() { "main".to_owned() } else { limpio }
}

/// Nombre del proyecto a partir de su carpeta: `MN-Inmobiliaria`, no `MN-Inmobiliaria/.`.
fn nombre_de_proyecto(raiz: &std::path::Path) -> String {
    raiz.canonicalize().ok()
        .and_then(|r| r.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "proyecto".to_owned())
}

/// Traduce un `Result` de la CLI a código de salida, diciendo el error por stderr.
fn resultado(r: anyhow::Result<()>) -> i32 {
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("sentinela: {e}");
            2
        }
    }
}
/// `self-install`: host y carpeta por defecto salen de la config del taller.
fn docs_sync(host: Option<String>) -> i32 {
    let ajustes = match sentinela_taller::config::ajustes() {
        Ok(a) => a,
        Err(e) => { eprintln!("sentinela: {e}"); return 2; }
    };
    let host = host.unwrap_or_else(|| ajustes.host.clone());
    let area = match sentinela_taller::contexto::area_por_defecto() {
        Ok(a) => a,
        Err(e) => { eprintln!("sentinela: {e}"); return 2; }
    };
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| std::path::PathBuf::from("."), std::path::PathBuf::from);
    remoto::docs_sync(&host, &area, &casa)
}

fn instalar(host: Option<String>, dir: Option<String>, rollback: bool) -> i32 {
    let ajustes = match sentinela_taller::config::ajustes() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    let host = host.unwrap_or_else(|| ajustes.host.clone());
    let dir = dir.unwrap_or_else(|| format!("{}/sentinela", ajustes.dir_remoto.trim_end_matches('/')));
    remoto::self_install(&host, &dir, rollback)
}

/// Serializa los comandos que mueven un proyecto: dos agentes en el mismo repo se esperan.
fn con_bloqueo(id: &str, dentro: impl FnOnce() -> i32) -> i32 {
    match sentinela_taller::bloqueo::tomar_o_bloquear(id) {
        Ok(bloqueo) => {
            let codigo = dentro();
            bloqueo.soltar();
            codigo
        }
        Err(codigo) => codigo,
    }
}
