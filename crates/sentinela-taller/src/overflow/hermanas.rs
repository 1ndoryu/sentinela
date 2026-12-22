//! Resolución de path-deps hermanas (`../<hermana>`) para empaquetar en overflow (E0).

use std::path::Path;

fn manifiestos(raiz: &Path) -> Vec<(Vec<String>, String)> {
    let mut v: Vec<(Vec<String>, String)> = vec![(Vec::new(),
        std::fs::read_to_string(raiz.join("Cargo.toml")).unwrap_or_default())];
    if let Ok(le) = std::fs::read_dir(raiz.join("crates")) {
        for e in le.flatten() {
            let nom = e.file_name().to_string_lossy().into_owned();
            let txt = std::fs::read_to_string(e.path().join("Cargo.toml")).unwrap_or_default();
            v.push((vec!["crates".to_owned(), nom], txt));
        }
    }
    v
}

/// Ruta normalizada de un path-dep como pila de componentes desde la raiz (`..` si sale).
pub(super) fn normaliza(dir_rel: &[String], ruta: &str) -> Vec<String> {
    let mut pila: Vec<String> = dir_rel.to_vec();
    for seg in ruta.split('/') {
        match seg {
            "" | "." => {}
            ".." => { if pila.last().is_some_and(|u| u != "..") { pila.pop(); } else { pila.push("..".to_owned()); } }
            s => pila.push(s.to_owned()),
        }
    }
    pila
}

/// Nombres de carpetas hermanas (un nivel sobre la raiz) a empaquetar con el proyecto (E0).
pub(super) fn hermanas_de(raiz: &Path) -> Vec<String> {
    let padre = raiz.parent();
    let mut nombres: Vec<String> = Vec::new();
    for (dir_rel, txt) in manifiestos(raiz) {
        for linea in txt.lines().filter(|l| l.contains("path")) {
            let Some(ruta) = linea.split('"').nth(1) else { continue };
            let pila = normaliza(&dir_rel, ruta);
            if pila.len() >= 2 && pila[0] == ".." && pila[1] != ".." && !nombres.contains(&pila[1]) {
                let padre_real = padre.and_then(|p| p.canonicalize().ok());
                let existe = padre_real.is_some_and(|pr| pr.join(&pila[1]).canonicalize().is_ok_and(|c| c.starts_with(&pr)));
                if existe { nombres.push(pila[1].clone()); }
            }
        }
    }
    nombres
}

/// Escapes de dos o mas niveles: el tar no los cubre (estructura inesperada) -> no desborda.
pub(super) fn hermanas_no_soportadas(raiz: &Path) -> bool {
    manifiestos(raiz).iter().any(|(dir_rel, txt)| {
        txt.lines().filter(|l| l.contains("path")).any(|l| {
            l.split('"').nth(1).is_some_and(|ruta| {
                let pila = normaliza(dir_rel, ruta);
                pila.len() >= 2 && pila[0] == ".." && pila[1] == ".."
            })
        })
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn normaliza_hermanas_un_nivel_y_multiples() {
        assert_eq!(normaliza(&[], "../plugin-base"), vec!["..", "plugin-base"]);
        assert_eq!(normaliza(&["crates".into(), "x".into()], "../sentinela-core"), vec!["crates", "sentinela-core"]);
        assert_eq!(normaliza(&["crates".into(), "x".into()], "../../plugin-base"), vec!["plugin-base"]);
        assert_eq!(normaliza(&["crates".into(), "x".into()], "../../../plugin-base"), vec!["..", "plugin-base"]);
    }
}
