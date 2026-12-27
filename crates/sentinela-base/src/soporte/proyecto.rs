//! Nombre del proyecto a partir de su carpeta: `MN-Inmobiliaria`, no `MN-Inmobiliaria/.`.

/// Nombre del proyecto a partir de su carpeta: `MN-Inmobiliaria`, no `MN-Inmobiliaria/.`.
pub fn nombre_de_proyecto(raiz: &std::path::Path) -> String {
    raiz.canonicalize().ok()
        .and_then(|r| r.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "proyecto".to_owned())
}
