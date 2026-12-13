/*! Descubrimiento de archivos con `ignore`: respeta `.gitignore` y salta lo que no es fuente.

[por que `ignore` y no un recorrido propio] El crate ya implementa la precedencia de
`.gitignore`/`.git/info/exclude`, los directorios anidados y los enlaces simbólicos con ciclo
protegido. Escribirlo aquí sería una copia peor.

Lo que se salta no es configurable por proyecto (invariante §3.1): las exclusiones técnicas son
universales para que dos repos comparables den el mismo resultado. */

use std::path::{Path, PathBuf};

use ignore::WalkBuilder;

use crate::lenguaje::Lenguaje;

/// Tecnología que nunca se analiza: es salida de un build o una dependencia, no código propio.
const DIRS_TECNICOS: &[&str] = &[
    "target", "node_modules", "dist", "dist-server", "out", "build", ".git", ".sentinel",
    ".quality-reports", ".next", ".vite", "coverage", "vendor",
    // `.freebuff` es el borrador de los agentes: pruebas y sondas de un rato, no código servido.
    ".freebuff",
];

/// Archivo generado o de datos que jamás se lee.
fn es_tecnico(ruta: &Path) -> bool {
    let nombre = ruta.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if matches!(nombre, "package-lock.json" | "Cargo.lock" | "pnpm-lock.yaml" | "yarn.lock" | "bun.lockb") {
        return true;
    }
    // `*.min.js`, `*.min.css`, mapas de fuente y binarios.
    if nombre.contains(".min.") || nombre.ends_with(".map") { return true; }
    // Los testigos (`tests/fixtures/<regla>/malo.*`) son código malo a propósito: analizarlos
    // haría que la autovigilancia fallara siempre por su propia razón de existir.
    let partes: Vec<&str> = ruta.components().filter_map(|c| c.as_os_str().to_str()).collect();
    // Un directorio llamado `fixtures` es dato de prueba, esté donde esté (`tests/fixtures`,
    // `tools/<herramienta>/fixtures/equivalence`): su código es malo a propósito.
    if partes.contains(&"fixtures") { return true; }
    ruta.components().any(|c| {
        c.as_os_str().to_str().is_some_and(|s| DIRS_TECNICOS.contains(&s))
    })
}

pub struct Descubierto {
    /// Relativa a la raíz, con `/` como separador.
    pub ruta: String,
    pub absoluta: PathBuf,
    pub bytes: u64,
}

/// Archivos fuente bajo `raiz`, ordenados por ruta (el orden importa: dos pasadas deben coincidir).
pub fn descubrir(raiz: &Path) -> Vec<Descubierto> {
    let mut salida: Vec<Descubierto> = Vec::new();
    let raiz_propia = raiz.to_path_buf();
    let caminata = WalkBuilder::new(raiz)
        .hidden(false)          // `.env` y `.github` sí importan; `.git` cae por `es_tecnico`.
        .git_ignore(true)
        .git_global(false)      // el global del usuario no debe cambiar el resultado entre máquinas
        .git_exclude(true)
        .filter_entry(move |e| {
            let p = e.path();
            p != raiz_propia && !es_tecnico(p)
        })
        .build();

    for entrada in caminata.flatten() {
        let ruta = entrada.path();
        if !entrada.file_type().is_some_and(|t| t.is_file()) { continue; }
        if !Lenguaje::de(ruta).es_fuente() { continue; }
        let bytes = entrada.metadata().map(|m| m.len()).unwrap_or(0);
        let rel = ruta.strip_prefix(raiz).unwrap_or(ruta).to_string_lossy().replace('\\', "/");
        salida.push(Descubierto { ruta: rel, absoluta: ruta.to_path_buf(), bytes });
    }
    salida.sort_by(|a, b| a.ruta.cmp(&b.ruta));
    salida
}

/// Archivos pasados por `--touched-stdin`, normalizados y sin los que no son fuente.
pub fn filtrar_tocados(raiz: &Path, lineas: impl Iterator<Item = String>) -> Vec<Descubierto> {
    // [por que canonicalizar] La lista la escribe un agente: un `../..` no debe poder leer fuera
    // del repo. Se resuelve y se exige que siga dentro de la raíz ya resuelta.
    let base = raiz.canonicalize().unwrap_or_else(|_| raiz.to_path_buf());
    let mut salida: Vec<Descubierto> = lineas
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty())
        .filter_map(|l| {
            let pedida = PathBuf::from(&l);
            let absoluta = if pedida.is_absolute() { pedida } else { base.join(pedida) };
            let absoluta = absoluta.canonicalize().ok()?;
            absoluta.starts_with(&base).then_some(absoluta)
        })
        .filter(|p| !es_tecnico(p) && Lenguaje::de(p).es_fuente())
        .filter_map(|absoluta| {
            let bytes = std::fs::metadata(&absoluta).ok()?.len();
            let rel = absoluta.strip_prefix(&base).unwrap_or(&absoluta).to_string_lossy().replace('\\', "/");
            Some(Descubierto { ruta: rel, absoluta, bytes })
        })
        .collect();
    salida.sort_by(|a, b| a.ruta.cmp(&b.ruta));
    salida.dedup_by(|a, b| a.ruta == b.ruta);
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_directorios_tecnicos_nunca_entran() {
        assert!(es_tecnico(Path::new("a/node_modules/x.js")));
        assert!(es_tecnico(Path::new("a/target/debug/x.rs")));
        assert!(!es_tecnico(Path::new("src/main.rs")));
    }

    #[test]
    fn reconoce_lockfiles_y_minificados() {
        assert!(es_tecnico(Path::new("Cargo.lock")));
        assert!(es_tecnico(Path::new("web/app.min.js")));
    }
}
