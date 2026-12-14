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

/// Copias de terceros y material archivado dentro de un proyecto: tampoco son código propio.
///
/// [por que se filtran] Antes sumaban **13 540 de los 20 218 hallazgos** del barrido del taller
/// (13 111 en `glory-harness/data/referencias-cli/`, que son fuentes de `vscode`, `opencode` y
/// similares) y 11 de los 25 segundos que tardaba el barrido completo. Ninguna regla puede
/// arreglar ese código: solo infla el total y esconde el ruido propio.
const DIRS_AJENOS: &[&str] = &[
    "referencias-cli", ".quality-tools", "_archivo", "_archivado", "third_party", "third-party",
];

/// Archivo generado, de datos o de terceros que jamás se lee.
///
/// Público para que las reglas que recorren el árbol por su cuenta (por ejemplo `higiene-cargo`
/// con los `Cargo.toml`) apliquen la misma lista y no analicen copias ajenas.
pub fn es_tecnico(ruta: &Path) -> bool {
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
        c.as_os_str().to_str().is_some_and(|s| DIRS_TECNICOS.contains(&s) || DIRS_AJENOS.contains(&s))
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

    /// Las copias de terceros y el archivo no entran al análisis; el código propio, sí.
    #[test]
    fn las_copias_de_terceros_no_se_analizan() {
        assert!(es_tecnico(Path::new("data/referencias-cli/vscode/src/a.ts")));
        assert!(es_tecnico(Path::new(".quality-tools/sentinel/src/a.ts")));
        assert!(es_tecnico(Path::new("_archivo/viejo/a.rs")));
        assert!(!es_tecnico(Path::new("src/archivo/a.rs")));
        assert!(!es_tecnico(Path::new("data/pagos.json")));
    }

    #[test]
    fn reconoce_lockfiles_y_minificados() {
        assert!(es_tecnico(Path::new("Cargo.lock")));
        assert!(es_tecnico(Path::new("web/app.min.js")));
    }
}
