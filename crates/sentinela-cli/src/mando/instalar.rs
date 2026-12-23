//! `docs-sync` y `self-install` tal como llegan de la CLI: el host y la carpeta por defecto
//! salen de la config del taller (SG-73 REV-36: fuera de `main.rs`).

use crate::remoto;

/// `self-install`: host y carpeta por defecto salen de la config del taller.
pub fn docs_sync(host: Option<String>) -> i32 {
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

pub fn instalar(host: Option<String>, dir: Option<String>, rollback: bool) -> i32 {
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
