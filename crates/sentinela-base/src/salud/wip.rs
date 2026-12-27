//! SG-180: separar WIP de docs/roadmap del WIP real de código.

use std::path::Path;
use std::time::SystemTime;

/// ¿La ruta es docs/roadmap que no bloquea el cierre?
pub fn es_docs(ruta: &str) -> bool {
    let r = ruta.replace('\\', "/");
    r == "roadmap.md" || r.starts_with("Agente/")
}

/// Rutas de `git status --porcelain` (una por línea), resolviendo renombrados.
pub fn rutas(porcelain: &str) -> Vec<String> {
    porcelain.lines().filter_map(|linea| {
        let resto = linea.get(3..)?.trim();
        if resto.is_empty() { return None; }
        let ruta = resto.split(" -> ").last().unwrap_or(resto);
        Some(ruta.trim_matches('"').replace('\\', "/"))
    }).collect()
}

/// Separa `(docs, codigo)` según las rutas sucias.
pub fn separar(porcelain: &str) -> (Vec<String>, Vec<String>) {
    let mut docs = Vec::new();
    let mut codigo = Vec::new();
    for r in rutas(porcelain) {
        if es_docs(&r) { docs.push(r); } else { codigo.push(r); }
    }
    (docs, codigo)
}

/// Antigüedad máxima (horas) de los archivos de código sucios; `None` si no se puede leer.
pub fn edad_max_horas(raiz: &Path, rutas: &[String]) -> Option<u64> {
    let ahora = SystemTime::now();
    let base = std::fs::canonicalize(raiz).ok();
    let mut max: Option<u64> = None;
    for r in rutas {
        let Ok(ruta) = std::fs::canonicalize(raiz.join(r)) else { continue; };
        if base.as_ref().is_none_or(|b| !ruta.starts_with(b)) { continue; }
        let Ok(meta) = std::fs::metadata(&ruta) else { continue; };
        let Ok(modificado) = meta.modified() else { continue; };
        let Ok(edad) = ahora.duration_since(modificado) else { continue; };
        let horas = edad.as_secs() / 3600;
        max = Some(max.map_or(horas, |m| m.max(horas)));
    }
    max
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sg180_separa_docs_de_codigo() {
        let sucio = " M roadmap.md\n?? Agente/documentacion/bucle-x.md\n M crates/sentinela-base/src/lib.rs\n?? scripts/bench/x.py\n";
        let (docs, codigo) = separar(sucio);
        assert_eq!(docs, vec!["roadmap.md", "Agente/documentacion/bucle-x.md"]);
        assert_eq!(codigo, vec!["crates/sentinela-base/src/lib.rs", "scripts/bench/x.py"]);
    }

    #[test]
    fn sg180_renombrado_toma_la_ruta_nueva() {
        let (docs, codigo) = separar("R  Agente/viejo.md -> Agente/nuevo.md\nR  a.rs -> b.rs\n");
        assert_eq!(docs, vec!["Agente/nuevo.md"]);
        assert_eq!(codigo, vec!["b.rs"]);
    }

    #[test]
    fn sg180_edad_ignora_rutas_inexistentes() {
        let raiz = std::env::temp_dir();
        assert_eq!(edad_max_horas(&raiz, &["no-existe-sentinela-sg180.rs".into()]), None);
    }
}
