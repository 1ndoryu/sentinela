//! Preparación del subcomando `test`: resuelve de la config lo que la prueba necesita para
//! llegar al taller (SG-73 REV-36: fuera de `main.rs`, que solo despacha).

#[cfg(feature = "taller")]
use std::path::PathBuf;

#[cfg(feature = "taller")]
use crate::prueba;

/// Resuelve de la config lo que `test` necesita para llegar al taller.
#[cfg(feature = "taller")]
pub fn preparar_prueba(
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

/// Nombre del proyecto a partir de su carpeta: `MN-Inmobiliaria`, no `MN-Inmobiliaria/.`.
pub fn nombre_de_proyecto(raiz: &std::path::Path) -> String {
    raiz.canonicalize().ok()
        .and_then(|r| r.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "proyecto".to_owned())
}
