//! Instalador del plugin local de OpenCode V2 (SG-27).

use std::path::{Path, PathBuf};

/// Plugin versionado en `scripts/guardia-opencode.js`.
pub(super) const PLUGIN_OPENCODE: &str = include_str!("../../../../scripts/guardia-opencode.js");

/// Saltos LF: un checkout Windows con `core.autocrlf` puede dejar el fuente en CRLF y
/// `include_str!` lo embebería así; comparar con el instalado no debe depender del EOL (SG-225).
pub(super) fn normalizar_eol(texto: &str) -> String {
    texto.replace("\r\n", "\n")
}

/// Ruta del plugin local: `~/.config/opencode/plugins/sentinela-guardia.js`.
pub(super) fn ruta_plugin() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(|casa| PathBuf::from(casa).join(".config"))
    })?;
    Some(base.join("opencode").join("plugins").join("sentinela-guardia.js"))
}

/// Copia el plugin y verifica que quedó igual al versionado.
pub(super) fn instalar_en(ruta: &Path) -> anyhow::Result<()> {
    if let Some(padre) = ruta.parent() {
        std::fs::create_dir_all(padre)
            .map_err(|e| anyhow::anyhow!("no se pudo crear {}: {e}", padre.display()))?;
    }
    let contenido = normalizar_eol(PLUGIN_OPENCODE);
    std::fs::write(ruta, &contenido)
        .map_err(|e| anyhow::anyhow!("no se pudo escribir {}: {e}", ruta.display()))?;
    let escrito = std::fs::read_to_string(ruta).unwrap_or_default();
    if normalizar_eol(&escrito) != contenido {
        anyhow::bail!("la verificación del plugin en {} falló", ruta.display());
    }
    Ok(())
}

/// `sentinela guardia instalar-opencode`: instala el plugin local y deja el siguiente paso.
pub(super) fn instalar() -> i32 {
    let Some(ruta) = ruta_plugin() else {
        eprintln!("guardia: no se pudo resolver la carpeta de config del usuario");
        return 2;
    };
    if let Err(e) = instalar_en(&ruta) {
        eprintln!("guardia: {e}");
        return 2;
    }
    println!("guardia: plugin OpenCode instalado en {}", ruta.display());
    println!("siguiente: opencode plugin list | opencode reload");
    0
}
