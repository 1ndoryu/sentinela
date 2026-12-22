/*! Subcomandos de mando del taller: `up`, `stop`, `status`, `logs`, `open`, `permanente`,
`publicar-host`.

[por que viven en la CLI y no en `sentinela-taller`] El crate del taller sabe hacer cada verbo pero
no sabe de `clap`; aquí solo se traduce la línea de órdenes a sus tipos y se imprime el `Informe`.
Mantener el contrato en un sitio deja las dos mitades probables por separado.

[por que todo devuelve un código] Un `status` que no puede preguntar sale con 2, distinto de «está
parado» (0) y de «está en deriva» (2): el gate y el tablero deciden por el número, no por el texto. */

use std::path::PathBuf;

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
#[allow(clippy::needless_pass_by_value)] // `Vec` opcional de clap: la firma la fija el contrato.
/// E1: typechecks/lints de front son ligeros y no deben esperar el candado Rust (cm-heavy).
fn es_ligero(comando: &[String]) -> bool {
    comando.iter().any(|a| {
        let a = a.as_str();
        a == "tsc" || a.contains("typecheck") || a.contains("type-check")
            || a == "lint" || a.ends_with("lint") || a.contains("eslint")
    })
}

pub fn run(comando: &[String], proyecto: &Option<String>, area: &Option<String>) -> i32 {
    if comando.is_empty() {
        eprintln!("sentinela: falta el comando; ejemplo: sentinela run -- npm run build");
        return 2;
    }
    if cfg!(target_os = "linux") && es_ligero(comando) {
        let st = std::process::Command::new(&comando[0]).args(&comando[1..]).status();
        return st.map(|s| s.code().unwrap_or(1)).unwrap_or(2);
    }
    if cfg!(target_os = "linux") {
        return sentinela_infra::heavy::ejecutar(comando, &sentinela_infra::heavy::Config::default());
    }
    let ajustes = match sentinela_taller::config::ajustes() {
        Ok(a) => a,
        Err(e) => { eprintln!("sentinela: {e}"); return 2; }
    };
    let id = proyecto.clone().unwrap_or_else(proyecto_actual);
    // La réplica al día antes de compilar: un `cargo` sobre un árbol viejo da errores que no existen.
    if let Err(e) = sentinela_taller::mutagen::flush(&sentinela_taller::mutagen::binario(), &id) {
        eprintln!("sentinela: la réplica de {id} no se pudo sincronizar: {e}");
    }
    let dir = format!("{}/{id}", ajustes.dir_remoto.trim_end_matches('/'));
    // `~` entre comillas no lo expande bash: se pasa como `$HOME`, que el taller sí resuelve.
    let dir = dir.strip_prefix("~/").map_or_else(|| dir.clone(), |resto| format!("$HOME/{resto}"));
    let cita_dir = sentinela_taller::cita::cita_remota(&dir)
        .unwrap_or_else(|_| sentinela_taller::cita::cita(&dir));
    let linea = sentinela_taller::cita::unir(comando);
    let orden = if es_ligero(comando) {
        format!("cd {} && bash -lc {}", cita_dir, sentinela_taller::cita::cita(&linea))
    } else {
        format!(
        "cd {} && timeout -k 10s 1200s cm-heavy bash -lc {}",
        cita_dir,
        sentinela_taller::cita::cita(&linea),
    )
    };
    // El `area` no se usa aquí: el proyecto sale del directorio o de `--proyecto`; se acepta por
    // simetría con el resto de los verbos y para no romper un alias que ya lo pase.
    let _ = area;
    match sentinela_taller::transporte::correr_heredando(&ajustes, &orden) {
        Ok(codigo) => codigo,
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
