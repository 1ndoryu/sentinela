/*! `higiene-cargo`: un `Cargo.toml` que no se puede reconstruir igual dentro de un año.

[por que existe] `clippy` no mira manifiestos y el build de hoy no dice nada del de mañana: una
dependencia en `*` o una rama git sin `rev` resuelven a otra cosa en cada máquina. Un `path` que
sale del workspace ata el repo a una carpeta del portátil.

[por que es una regla de árbol] Los manifiestos no son lenguaje fuente (`.toml` queda fuera del
motor léxico), así que el motor la llama una vez con la raíz y ella recorre los `Cargo.toml`. */

use std::path::Path;

use ignore::WalkBuilder;

use crate::hallazgo::Hallazgo;

pub const NOMBRE: &str = "higiene-cargo";

pub struct HigieneCargo;

/// `Cargo.toml` del árbol, sin dependencias ni salidas de build.
pub fn hallazgos(raiz: &Path) -> Vec<Hallazgo> {
    let mut salida = Vec::new();
    let mut rutas: Vec<std::path::PathBuf> = Vec::new();
    for entrada in WalkBuilder::new(raiz).hidden(false).git_ignore(true).build().flatten() {
        if entrada.file_name() == "Cargo.toml" && entrada.file_type().is_some_and(|t| t.is_file()) {
            rutas.push(entrada.path().to_path_buf());
        }
    }
    rutas.sort();
    for ruta in rutas {
        let Ok(texto) = std::fs::read_to_string(&ruta) else { continue };
        let rel = ruta.strip_prefix(raiz).unwrap_or(&ruta).to_string_lossy().replace('\\', "/");
        salida.extend(revisar(&rel, &texto));
    }
    salida
}

/// Los hallazgos de un manifiesto concreto, en el formato común.
fn revisar(ruta: &str, texto: &str) -> Vec<Hallazgo> {
    let mut salida = Vec::new();
    for (i, linea) in texto.split('\n').enumerate() {
        let ln = i + 1;
        let limpia = linea.trim();
        if limpia.starts_with('#') { continue; }
        // `version = "*"` o rangos abiertos (`>=1`) dejan que cada build resuelva distinto.
        if let Some(p) = limpia.find("version") {
            let resto = limpia.get(p + "version".len()..).unwrap_or("");
            if resto.contains('=') && (resto.contains("\"*\"") || resto.contains("'>=") || resto.contains("\">=")) {
                salida.push(Hallazgo::nuevo(NOMBRE, ruta, ln, "versión abierta: fija una versión o un rango acotado"));
                continue;
            }
        }
        // Rama git sin `rev` ni `tag`: el mismo `lock` no basta, el remoto puede moverse.
        if limpia.contains("git =") && !limpia.contains("rev =") && !limpia.contains("tag =") && !limpia.contains("branch =") {
            salida.push(Hallazgo::nuevo(NOMBRE, ruta, ln, "dependencia git sin `rev`/`tag`/`branch`: no es reproducible"));
            continue;
        }
        // `path` que sale del directorio del paquete: ata el repo a una carpeta de una máquina.
        if limpia.contains("path =") && limpia.contains("../..") {
            salida.push(Hallazgo::nuevo(NOMBRE, ruta, ln, "`path` sale del workspace; declara la dependencia arriba"));
        }
    }
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn marca_version_abierta_git_sin_revision_y_path_externo() {
        let texto = "[dependencies]\na = { version = \"*\" }\nb = { git = \"https://x/y\" }\nc = { path = \"../../fuera\" }\nd = { version = \"1.2\", git = \"https://x/y\", rev = \"abc\" }\n";
        let h = revisar("Cargo.toml", texto);
        assert_eq!(h.len(), 3, "{h:?}");
        assert!(h.iter().all(|x| x.linea >= 2 && x.linea <= 4));
    }
}
