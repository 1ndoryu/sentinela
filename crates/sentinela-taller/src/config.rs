//! Configuración global: re-exporta la base pública y conserva la migración del taller.

pub use sentinela_base::config::*;

use std::path::PathBuf;

/// Genera el TOML a partir de la config privada del taller.
///
/// Sin `--aplicar` solo imprime (paso manual de `S0`, para revisar antes de pisar nada); con
/// `--aplicar` escribe `~/.config/sentinela/config.toml` de forma atómica e idempotente. La
/// migración completa vive en [`crate::config_migrar`].
pub fn migrar(area: Option<&str>, aplicar: bool) -> anyhow::Result<()> {
    let desde = match area {
        Some(a) => PathBuf::from(a),
        None => std::env::current_dir()?,
    };
    let raiz = crate::sistema::config_migrar::area(&desde)?;
    let (escrito, texto) = crate::sistema::config_migrar::migrar_archivo(&raiz, aplicar)?;
    if aplicar {
        println!("{texto}");
        if escrito {
            println!("siguiente: sentinela config doctor");
        }
    } else {
        print!("{texto}");
    }
    Ok(())
}
