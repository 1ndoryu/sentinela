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
        Ok(ctx) => imprimir(sentinela_taller::escritorio::ejecutar(&ctx, id)),
        Err(c) => c,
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

/// `cargo <args…>`: compila en la 89 con el entorno del taller y devuelve su código tal cual.
pub fn cargo(args: &[String], proyecto: &Option<String>, area: &Option<String>) -> i32 {
    let ctx = match contexto(area) { Ok(c) => c, Err(c) => return c };
    if let Err(e) = ctx.exigir_taller() {
        eprintln!("sentinela: {e}");
        return 2;
    }
    sentinela_taller::cargo::ejecutar(&ctx, &sentinela_taller::cargo::Opciones { proyecto: proyecto.clone() }, args)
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

pub fn publicar_host(a: &PublicarArgs) -> i32 {
    let ctx = match contexto(&a.area) { Ok(c) => c, Err(c) => return c };
    // Escribir en DNS es de la usuaria (§3): sin `--aplicar` solo se enseña el plan.
    imprimir(ciclo::cloudflare::ejecutar(&ctx, &ciclo::cloudflare::Opciones {
        host: a.host.clone(), puerto: a.puerto, proyecto: a.proyecto.clone(),
        copiar_acceso: a.copiar_acceso.clone(), repuntar: a.repuntar, aplicar: a.aplicar,
    }))
}
