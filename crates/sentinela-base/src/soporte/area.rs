//! Área de trabajo: carpeta con los documentos del protocolo (`AGENTS.md` y `AGENTS-detalle.md`).

use std::path::{Path, PathBuf};

/// ¿Es esta carpeta la raíz del área? Lleva los tres documentos del protocolo juntos.
pub fn es_area(dir: &Path) -> bool {
    dir.join("AGENTS.md").is_file() && dir.join("AGENTS-detalle.md").is_file()
}

/// Busca el área: `SENTINELA_AREA`, el padre de `WS_CONFIG_ROOT` (compatibilidad), o un ancestro
/// con los documentos del protocolo.
pub fn area_por_defecto() -> anyhow::Result<PathBuf> {
    if let Some(area) = std::env::var_os("SENTINELA_AREA") { return Ok(PathBuf::from(area)); }
    if let Some(config) = std::env::var_os("WS_CONFIG_ROOT") {
        if let Some(padre) = Path::new(&config).parent() { return Ok(padre.to_path_buf()); }
    }
    let inicio = std::env::current_dir()?;
    for candidata in inicio.ancestors() {
        if es_area(candidata) { return Ok(candidata.to_path_buf()); }
    }
    anyhow::bail!("no encuentro el área de trabajo (ningún ancestro con AGENTS.md y AGENTS-detalle.md); pásala con --area o SENTINELA_AREA")
}
