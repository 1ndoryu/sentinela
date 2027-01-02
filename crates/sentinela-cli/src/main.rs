//! Binario `sentinela`. La lógica vive en los otros crates; aquí solo el contrato de la CLI.
//!
//! [por que `std::process::exit` y no `?`] Un gate necesita decir «hay hallazgos» con el código
//! de salida (1), distinto de «no se pudo ejecutar» (2); `?` siempre saldría con 1.

use std::path::PathBuf;

mod cli;

use clap::Parser;
use cli::{Cli, Comando, HookComando};
#[cfg(feature = "taller")]
use cli::{ColabComando, ConfigComando, KaggleAccion, RamComando, TallerComando};

mod alcance;
mod check;
#[cfg(feature = "taller")]
mod check_todos;
#[cfg(feature = "taller")]
mod lectura;
#[cfg(feature = "taller")]
mod mando;
mod mando_publico;
#[cfg(feature = "taller")]
mod prueba;
#[cfg(feature = "taller")]
mod remoto;
#[cfg(feature = "taller")]
mod remoto_docs;

/// SG-87: el vigía (infra, sin config) recibe las sesiones Colab configuradas por entorno.
#[cfg(feature = "taller")]
fn fijar_sesiones_colab_env() {
    if let Ok(a) = sentinela_base::config::ajustes() {
        if let Ok(t) = sentinela_base::taller::leer(&a) {
            let sesiones = sentinela_taller::overflow::colab::sesiones_desde(&t.overflow.trabajadores);
            if !sesiones.is_empty() { std::env::set_var("SENTINELA_COLAB_SESIONES", sesiones.join(",")); }
        }
    }
}

fn main() {
    // `--reportando-estado` lo pone el envoltorio al relanzarse: se quita antes de que `clap` lo
    // vea, para no registrarlo como argumento de nadie.
    let args: Vec<String> = std::env::args().filter(|a| a != "--reportando-estado").collect();
    #[cfg(feature = "taller")]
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
        Comando::Check { all, todos, tocados_stdin, raiz: r, json, sarif, solo_nuevo, rutas, alcance, en_taller, fix, fix_inseguro } => check::ejecutar(
            &check::Opciones { todo: all, todos, tocados_stdin, raiz: ruta(r), json, sarif, rutas,
                alcance: alcance.map(PathBuf::from), en_taller, solo_nuevo, fix, fix_inseguro }),
        Comando::Alcance { raiz: r, proyecto, completo, completa, motivo, nivel, salida } => {
            let r = ruta(r);
            let proyecto = proyecto.unwrap_or_else(|| sentinela_base::proyecto::nombre_de_proyecto(&r));
            alcance::ejecutar(&alcance::Opciones { raiz: r, proyecto, completo, completa, motivo, nivel, salida: salida.map(PathBuf::from) })
        }
        Comando::Reglas { json, para_agentes } => reglas(json, para_agentes),
        Comando::Explicar { regla, json } => resultado(sentinela_base::explicar(&regla, json)),
        Comando::Problemas { proyecto, json, area, todos } => {
            sentinela_base::problemas::problemas(proyecto.as_deref(), json, area.as_deref(), todos)
        }
        Comando::Leer { archivo, tail, lineas, resumen, completo, max_linea } => sentinela_base::leer::ejecutar(&archivo, &sentinela_base::leer::OpcionesLeer { tail: tail.or(lineas), resumen, completo, max_linea }),
        Comando::Hook(HookComando::Install { raiz: r, global }) => hook_instalar(r, global),
        Comando::Hook(HookComando::Verificar { raiz: r, global }) => {
            if global { sentinela_base::hook::verificar_global() } else { sentinela_base::hook::verificar(&ruta(r)) }
        }
        Comando::Hook(HookComando::PreCommit { raiz: r }) => sentinela_base::hook::pre_commit(&ruta(r)),
        Comando::Hook(HookComando::StopClaude) => hook_stop(sentinela_base::hook::stop::Harness::Claude),
        Comando::Hook(HookComando::StopCodex) => hook_stop(sentinela_base::hook::stop::Harness::Codex),
        Comando::Hook(HookComando::StopOpencode) => hook_stop(sentinela_base::hook::stop::Harness::Opencode),
        Comando::Hook(HookComando::PostClaude) => hook_post(),
        Comando::Sonda { registrar } => sentinela_infra::sonda::ejecutar(registrar),
        Comando::Privacidad { staged, todo, historial, raiz: r, config } => {
            mando_publico::privacidad(staged, todo, historial, &r, &config)
        }
        Comando::Guardia { accion, comando } => mando_publico::guardia(&accion, &comando),
        Comando::Plugin { nombre, args } => mando_publico::plugin(nombre.as_deref(), &args),
        #[cfg(feature = "taller")]
        otro => comando_taller(otro),
        #[cfg(not(feature = "taller"))]
        _ => sin_taller(),
    }
}

/// Comandos que necesitan la feature `taller` (activa por defecto).
#[cfg(feature = "taller")]
fn comando_taller(comando: Comando) -> i32 {
    match comando {
        Comando::Test { filtro, alcance, raiz: r, proyecto, en_taller, completa, motivo, en_head } => {
            mando::preparar::preparar_prueba(&ruta(r), &proyecto, mando::preparar::OpcionesPrueba {
                filtro, alcance: alcance.map(PathBuf::from), en_taller, completa, motivo, en_head,
            })
        }
        Comando::Close { id, tarea, raiz: r } => sentinela_taller::cierre::ejecutar(
            &sentinela_taller::cierre::Opciones { id: id.as_deref(), tarea: &tarea, raiz: ruta(r) }),
        Comando::SelfInstall { host, dir, rollback } => mando::instalar::instalar(host, dir, rollback),
        Comando::DocsSync { host, verificar } => mando::instalar::docs_sync(host, verificar),
        Comando::RespaldoDocs { solo_protocolo, proyecto, sin_push, dry_run } => {
            mando::instalar::respaldo_docs(solo_protocolo, proyecto, sin_push, dry_run)
        }
        Comando::Ignore { id, motivo } => uno(sentinela_taller::proyectos::ignorar(&id, &motivo)),
        Comando::Unignore { id } => uno(sentinela_taller::proyectos::designorar(&id)),
        Comando::Doctor { json, vivo } => sentinela_taller::diagnostico::doctor(json, vivo),
        Comando::Uso { horas, motores } => sentinela_taller::uso::ejecutar(horas, motores),
        Comando::Ruta { proyecto, vivo } => sentinela_taller::gestion::pool::ruta(proyecto.as_deref(), vivo),
        Comando::Cola { liberar } => cola(liberar),
        Comando::Ram(accion) => {
            let accion = match accion { RamComando::Up => "up", RamComando::Down => "down", RamComando::Status => "status", RamComando::Limpiar => "limpiar" };
            uno(sentinela_taller::ram::ejecutar(accion))
        }
        Comando::Colab(accion) => {
            let accion = match accion { ColabComando::Up => "up", ColabComando::Status => "status", ColabComando::Stop => "stop", ColabComando::Limpiar => "limpiar" };
            sentinela_taller::overflow::colab::ejecutar_cli(accion)
        }
        Comando::Kaggle(accion) => kaggle(accion),
        Comando::Alta { objetivo, area, aplicar } => {
            uno(sentinela_taller::proyectos::alta(objetivo.as_deref(), area.as_deref(), aplicar))
        }
        Comando::Bloqueo { id, espera, mantener } => bloquear(&id, espera, mantener),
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
        Comando::Vigilar => { fijar_sesiones_colab_env(); sentinela_infra::vigilante::ejecutar() }
        Comando::Up { id, bd, sin_bd, dev, build, permanente, no_permanente, solo_tunel, sin_compilar, forzar_build, area } => {
            let args = mando::UpArgs {
                id: id.clone(), bd, sin_bd, dev, build,
                permanente: if permanente { Some(true) } else if no_permanente { Some(false) } else { None },
                solo_tunel, sin_compilar, forzar_build, area,
            };
            mando::bloqueo::con_bloqueo(&id, || mando::up(&args))
        }
        Comando::Stop { id, area, ociosos } => stop_despacho(id, area, ociosos),
        Comando::Precalentar { proyecto, todos, instalar_cron, area } => mando::precalentar(proyecto.as_deref(), todos, instalar_cron, &area),
        Comando::Status { id, con_ignorados, area, reparar } => mando::status(id.as_deref(), con_ignorados, &area, reparar),
        Comando::Logs { id, lineas, area } => mando::logs(&id, lineas, &area),
        Comando::Open { id, area } => mando::open(&id, &area),
        Comando::Permanente { id, si, no, area } => {
            mando::permanente(&id, if si { Some(true) } else if no { Some(false) } else { None }, &area)
        }
        Comando::App { id, area } => mando::bloqueo::con_bloqueo(&id, || mando::app(&id, &area)),
        Comando::Artefactos { json, area } => mando::artefactos(json, &area),
        Comando::Puertos { json, area } => mando::puertos(json, &area),
        Comando::Cargo { args, env, prepath, proyecto, area, en_head } => comando_cargo(&args, &env, &prepath, &proyecto, &area, en_head),
        Comando::Audit { proyecto, json, fresco, area, reglas } => mando::audit(&proyecto, json, fresco, &area, reglas),
        Comando::PublicarHost { host, puerto, proyecto, copiar_acceso, repuntar, aplicar, area } => {
            mando::publicar_host(&mando::PublicarArgs { host, puerto, proyecto, copiar_acceso, repuntar, aplicar, area })
        }
        Comando::Run { comando, colab, colab_gpu, stall_s, espera_s, out, proyecto, area, solo_subir, traer } => mando::run(&mando::RunArgs { comando, colab, colab_gpu, stall_s, espera_s, salida: out, proyecto, area, solo_subir, traer }),
        Comando::Config(ConfigComando::Doctor) => resultado(sentinela_base::config::doctor()),
        Comando::Config(ConfigComando::Migrar { area, aplicar }) => {
            resultado(sentinela_taller::config::migrar(area.as_deref(), aplicar))
        }
        Comando::Taller(TallerComando::CambiarHost { alias, modo, sin_mutagen, area }) => {
            mando::cambiar_host(&alias, &modo, sin_mutagen, &area)
        }
        _ => sin_taller(),
    }
}


/// Subcomandos de `sentinela kaggle` (SG-176): manuales, nunca en la cascada automática.
#[cfg(feature = "taller")]
fn kaggle(accion: KaggleAccion) -> i32 {
    match accion {
        KaggleAccion::Doctor => sentinela_taller::gestion::kaggle::doctor(),
        KaggleAccion::Push { ruta, slug, gpu, cpu, internet, sin_internet, entrada, esperar_gpu } => {
            sentinela_taller::gestion::kaggle::api::push(&sentinela_taller::gestion::kaggle::api::OpcionesPush {
                ruta: &ruta, slug: slug.as_deref(), gpu, cpu, internet, sin_internet, entrada: entrada.as_deref(), esperar_gpu,
            })
        }
        KaggleAccion::Status { slug } => sentinela_taller::gestion::kaggle::api::status(slug.as_deref()),
        KaggleAccion::Output { slug, destino, verificar_sha256 } => {
            sentinela_taller::gestion::kaggle::api::output(slug.as_deref(), &destino, verificar_sha256.as_deref())
        }
    }
}

/// `sentinela reglas`: la hoja para agentes del perfil taller añade la nota manual de Kaggle.
fn reglas(json: bool, para_agentes: bool) -> i32 {
    #[cfg(feature = "taller")]
    if para_agentes {
        let mut hoja = sentinela_base::hoja_para_agentes();
        hoja.push_str(sentinela_taller::gestion::kaggle::nota_para_agentes());
        println!("{hoja}");
        return 0;
    }
    resultado(sentinela_base::reglas(json, para_agentes))
}

/// Comando de taller pedido en un binario compilado sin la feature `taller`.
fn sin_taller() -> i32 {
    eprintln!("sentinela: este comando requiere la feature `taller` (compila con `--features taller`; activa por defecto)");
    2
}

/// A2.1: solo serializa `Cargo.lock` (`update`/`generate-lockfile`); check/clippy/test corren en paralelo por motor.
#[cfg(feature = "taller")]
fn comando_cargo(args: &[String], env: &[String], prepath: &[String], proyecto: &Option<String>, area: &Option<String>, en_head: bool) -> i32 {
    if en_head { return mando::cargo(args, env, prepath, proyecto, area, true); }
    let id = proyecto.clone().unwrap_or_else(|| sentinela_base::proyecto::nombre_de_proyecto(&PathBuf::from(".")));
    let muta_lock = args.iter().find(|a| !a.starts_with('-'))
        .is_some_and(|s| matches!(s.as_str(), "update" | "generate-lockfile"));
    if muta_lock {
        mando::bloqueo::con_bloqueo(&id, || mando::cargo(args, env, prepath, proyecto, area, false))
    } else {
        mando::cargo(args, env, prepath, proyecto, area, false)
    }
}

/// `--raiz` opcional: sin valor, el directorio actual.
fn ruta(r: Option<String>) -> PathBuf {
    r.map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// `sentinela hook install`: global o del repo; `2` si falla (no es hallazgo de gate).
fn hook_instalar(raiz: Option<String>, global: bool) -> i32 {
    let resultado = if global {
        sentinela_base::hook::instalar_global()
    } else {
        sentinela_base::hook::instalar(&ruta(raiz))
    };
    match resultado {
        Ok(()) => 0,
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

/// `sentinela hook stop-<harness>`: lee el JSON del harness por stdin y responde el gate.
fn hook_stop(harness: sentinela_base::hook::stop::Harness) -> i32 {
    use std::io::Read as _;
    let mut entrada = String::new();
    if std::io::stdin().read_to_string(&mut entrada).is_err() {
        return 0;
    }
    sentinela_base::hook::stop::stop(&entrada, harness)
}

/// `sentinela hook post-claude`: hechos de runtime si un edit falló (SG-200 P2).
fn hook_post() -> i32 {
    use std::io::Read as _;
    let mut entrada = String::new();
    if std::io::stdin().read_to_string(&mut entrada).is_err() {
        return 0;
    }
    sentinela_base::hook::post::post_claude(&entrada)
}

/// Error de uso o de contrato con `1`; los comandos de gestión usan este código.
#[cfg(feature = "taller")]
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
#[cfg(feature = "taller")]
fn cola(liberar: Option<u32>) -> i32 {
    if cfg!(target_os = "linux") {
        let config = sentinela_infra::heavy::Config::default();
        return match liberar {
            Some(pid) => sentinela_infra::heavy::liberar_titular(&config, pid),
            None => { println!("{}", sentinela_infra::heavy::foto_cola(&config)); 0 }
        };
    }
    match sentinela_base::config::ajustes() {
        Ok(a) => {
            let sub = match liberar {
                Some(pid) => format!("{} cola --liberar {pid}", remoto::SENTINELA_REMOTO),
                None => format!("{} cola", remoto::SENTINELA_REMOTO),
            };
            remoto::delegar(&a.host, &sub, &[])
        }
        Err(_) if !sentinela_base::config::ruta_config().is_file() => {
            println!("sin config.toml (perfil público): sin taller que consultar");
            0
        }
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

/// `stop [<id>] [--ociosos]`: con id manda el bloqueo por proyecto; sin id, solo ociosos.
#[cfg(feature = "taller")]
fn stop_despacho(id: Option<String>, area: Option<String>, ociosos: bool) -> i32 {
    match (id, ociosos) {
        (Some(id), _) => mando::bloqueo::con_bloqueo(&id, || mando::stop(&id, &area)),
        (None, true) => mando::stop_ociosos(&area),
        (None, false) => { eprintln!("sentinela: stop sin <id> (usa --ociosos para las sesiones --dev ociosas)"); 2 }
    }
}

#[cfg(feature = "taller")]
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


