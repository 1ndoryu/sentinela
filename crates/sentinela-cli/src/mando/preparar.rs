//! Preparación del subcomando `test`: resuelve de la config lo que la prueba necesita para
//! llegar al taller (SG-73 REV-36: fuera de `main.rs`, que solo despacha).

#[cfg(feature = "taller")]
use std::path::PathBuf;

#[cfg(feature = "taller")]
use crate::prueba;

/// Opciones de `sentinela test` ya separadas de la CLI.
#[cfg(feature = "taller")]
pub struct OpcionesPrueba {
    pub filtro: Option<String>,
    pub alcance: Option<PathBuf>,
    pub en_taller: bool,
    pub completa: bool,
    pub motivo: Option<String>,
    pub en_head: bool,
}

/// Resuelve de la config lo que `test` necesita para llegar al taller.
#[cfg(feature = "taller")]
pub fn preparar_prueba(raiz: &std::path::Path, proyecto: &Option<String>, op: OpcionesPrueba) -> i32 {
    let OpcionesPrueba { filtro, alcance, en_taller, completa, motivo, en_head } = op;
    if en_head { return prueba_en_head(raiz, filtro, completa); }
    let ajustes = match sentinela_base::config::ajustes() {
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
        raiz: sentinela_base::ruta::con_tilde(raiz),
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
        lock: sentinela_base::config::ruta_lock(&ajustes.lock),
        en_taller,
    })
}

/// `--en-head`: valida HEAD en un worktree temporal, sin tocar el árbol de trabajo sucio.
#[cfg(feature = "taller")]
fn prueba_en_head(raiz: &std::path::Path, filtro: Option<String>, completa: bool) -> i32 {
    let wt = match sentinela_base::worktree::crear_en_head(raiz) {
        Ok(w) => w,
        Err(e) => { eprintln!("sentinela: {e}"); return 2; }
    };
    let mut args = vec!["test".to_owned()];
    let manifiesto = std::fs::read_to_string(wt.ruta().join("Cargo.toml")).unwrap_or_default();
    if (completa || filtro.is_none()) && manifiesto.contains("[workspace]") {
        args.push("--workspace".to_owned());
    }
    if let Some(f) = filtro { args.push(f); }
    match sentinela_base::worktree::ejecutar(&wt, "cargo", &args, &[], &[]) {
        Ok(codigo) => codigo,
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

/// Rama del manifiesto, saneada como `rcargo`: el target es `<proyecto>_<rama-slug>`.
#[cfg(feature = "taller")]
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

pub use sentinela_base::proyecto::nombre_de_proyecto;
