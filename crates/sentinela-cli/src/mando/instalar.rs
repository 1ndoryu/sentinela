//! `docs-sync` y `self-install` tal como llegan de la CLI: el host y la carpeta por defecto
//! salen de la config del taller (SG-73 REV-36: fuera de `main.rs`).

use crate::remoto;

/// `docs-sync` (y `--verificar`): SG-210e bloquea con `1` si algún `AGENTS*.md` o skill instalada
/// supera su tope; con `--verificar` solo hace ese chequeo y no copia nada.
pub fn docs_sync(host: Option<String>, verificar: bool) -> i32 {
    let area = match sentinela_base::area::area_por_defecto() {
        Ok(a) => a,
        Err(e) => { eprintln!("sentinela: {e}"); return 2; }
    };
    let casa = sentinela_base::salud::protocolo_area::casa_local();
    match sentinela_base::salud::protocolo_area::verificar_topes(&area, &casa) {
        Ok(n) if verificar => { println!("docs-sync: OK ({n} archivos del protocolo dentro de su tope)"); return 0; }
        Ok(_) => {}
        Err(excesos) => {
            for (_, d) in &excesos { eprintln!("sentinela: {d}"); }
            eprintln!("sentinela: docs-sync bloqueado: {} archivos sobre tope; compacta o registra un techo motivado en [protocolo.excepciones]", excesos.len());
            return 1;
        }
    }
    let ajustes = match sentinela_base::config::ajustes() {
        Ok(a) => a,
        Err(e) => { eprintln!("sentinela: {e}"); return 2; }
    };
    let host = host.unwrap_or_else(|| ajustes.host.clone());
    remoto::docs_sync(&host, &area, &casa)
}

pub fn instalar(host: Option<String>, dir: Option<String>, rollback: bool) -> i32 {
    let ajustes = match sentinela_base::config::ajustes() {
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
