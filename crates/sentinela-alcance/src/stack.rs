/*! Qué hay en el proyecto: Rust, front, escritorio, migraciones, API. Sin config manual.

[por que se mira el disco y no la config] Un proyecto nuevo tiene que funcionar solo: la primera
orden que corre un agente no puede depender de que alguien lo haya dado de alta. La config queda
para excepciones (estado `ignorado`), no para describir el stack.

Los archivos se buscan solo donde de verdad viven (`frontend/package.json`, `interfaz/package.json`,
`src-tauri/…`), no con un recorrido del árbol entero: el descubrimiento ya cuesta lo suyo y aquí sobra. */

use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Stack {
    pub rust: bool,
    /// `[workspace]` en el `Cargo.toml` de la raíz.
    pub rust_workspace: bool,
    /// `frontend/package.json`, `interfaz/package.json` o `package.json`.
    pub front: bool,
    pub tauri: bool,
    pub migraciones: bool,
    pub openapi: bool,
}

impl Stack {
    pub fn detectar(raiz: &Path) -> Self {
        let cargo = raiz.join("Cargo.toml");
        let rust = cargo.is_file();
        Self {
            rust,
            rust_workspace: rust && leer(&cargo).is_some_and(|t| t.contains("[workspace]")),
            front: raiz.join("frontend/package.json").is_file()
                || raiz.join("interfaz/package.json").is_file()
                || raiz.join("package.json").is_file(),
            tauri: raiz.join("src-tauri/tauri.conf.json").is_file(),
            migraciones: raiz.join("migrations").is_dir(),
            openapi: raiz.join("openapi.json").is_file(),
        }
    }

    /// Carpetas que contienen un `package.json` propio: son los "fronts" del proyecto.
    pub fn fronts(&self, raiz: &Path) -> Vec<PathBuf> {
        [raiz.join("frontend"), raiz.join("interfaz"), raiz.to_path_buf()].into_iter()
            .filter(|dir| dir.join("package.json").is_file())
            .collect()
    }

    /// `true` si el proyecto no tiene nada que compilar (solo documentación o datos).
    pub fn vacio(&self) -> bool {
        !self.rust && !self.front
    }
}

fn leer(ruta: &Path) -> Option<String> {
    std::fs::read_to_string(ruta).ok()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn un_proyecto_sin_archivos_esta_vacio() {
        let base = std::env::temp_dir().join("sentinela-stack-vacio");
        let _ = std::fs::create_dir_all(&base);
        assert!(Stack::detectar(&base).vacio());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn reconoce_el_front_en_interfaz() {
        let base = std::env::temp_dir().join("sentinela-stack-interfaz");
        let front = base.join("interfaz");
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::create_dir_all(&front);
        if std::fs::write(front.join("package.json"), "{}\n").is_ok() {
            let s = Stack::detectar(&base);
            assert!(s.front);
            assert_eq!(s.fronts(&base), vec![front.clone()]);
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn reconoce_un_workspace_rust() {
        let base = std::env::temp_dir().join("sentinela-stack-ws");
        let _ = std::fs::create_dir_all(&base);
        if std::fs::write(base.join("Cargo.toml"), "[workspace]\nmembers = []\n").is_ok() {
            let s = Stack::detectar(&base);
            assert!(s.rust && s.rust_workspace);
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
