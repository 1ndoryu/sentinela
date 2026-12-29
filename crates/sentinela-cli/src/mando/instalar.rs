//! `docs-sync`, `respaldo-docs` y `self-install` tal como llegan de la CLI: el host y la carpeta por
//! defecto salen de la config del taller (SG-73 REV-36: fuera de `main.rs`).

use crate::remoto;

/// `docs-sync` (y `--verificar`): SG-210e bloquea con `1` si algún `AGENTS*.md` o skill instalada
/// supera su tope; con `--verificar` solo hace ese chequeo y no copia nada. SG-210f: con
/// `[respaldo_docs] activo = true` llama después a `respaldo-docs --solo-protocolo`.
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
    let codigo = remoto::docs_sync(&host, &area, &casa);
    if codigo == 0 {
        respaldar_protocolo_tras_sync(&area, &casa);
    }
    codigo
}

/// Enganche automático de `docs-sync` (SG-210f): solo con `[respaldo_docs] activo` y repo puesto.
fn respaldar_protocolo_tras_sync(area: &std::path::Path, casa: &std::path::Path) {
    let Some(cfg) = sentinela_base::config::respaldo_docs() else { return; };
    if !cfg.activo || cfg.repo_protocolo.is_none() { return; }
    let op = sentinela_taller::respaldo_docs::Opciones { solo_protocolo: true, ..Default::default() };
    let rc = sentinela_taller::respaldo_docs::ejecutar(&cfg, area, casa, &op);
    if rc == 1 { eprintln!("sentinela: docs-sync: respaldo-docs bloqueado por privacidad (ver arriba)"); }
}

/// `sentinela respaldo-docs [--solo-protocolo] [--proyecto <id>] [--sin-push] [--dry-run]`.
pub fn respaldo_docs(solo_protocolo: bool, proyecto: Option<String>, sin_push: bool, dry_run: bool) -> i32 {
    let Some(cfg) = sentinela_base::config::respaldo_docs() else {
        eprintln!("sentinela: falta [respaldo_docs] en config.toml (ver config/config.global.ejemplo.toml)");
        return 2;
    };
    let area = match sentinela_base::area::area_por_defecto() {
        Ok(a) => a,
        Err(e) => { eprintln!("sentinela: {e}"); return 2; }
    };
    let casa = sentinela_base::salud::protocolo_area::casa_local();
    let op = sentinela_taller::respaldo_docs::Opciones { solo_protocolo, proyecto, sin_push, dry_run, ..Default::default() };
    sentinela_taller::respaldo_docs::ejecutar(&cfg, &area, &casa, &op)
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
