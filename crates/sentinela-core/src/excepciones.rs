/*! Excepciones locales declaradas en `sentinela.toml` de la raíz del repo.

[por que existe] La deuda heredada no se arregla el día que se enciende el gate, y silenciarla con
un comentario en cada línea la esconde del diff del dueño. Una excepción vive en un archivo único,
con motivo obligatorio, y se puede revisar de una vez.

[por que solo `excepcion`] El plan prohíbe `includePatterns` y cualquier otra clave: un proyecto no
elige qué se mira (invariante §3.1). `deny_unknown_fields` convierte esas claves en un error de
configuración, no en un silencio. */

use std::path::Path;

use serde::Deserialize;

use crate::hallazgo::Hallazgo;

/// Nombre del archivo que se busca en la raíz analizada.
pub const ARCHIVO: &str = "sentinela.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    #[serde(default)]
    excepcion: Vec<Entrada>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entrada {
    /// Ruta relativa (con `/`); si termina en `/` vale para todo el directorio.
    ruta: String,
    /// Regla concreta; sin ella, se calla el archivo entero.
    regla: Option<String>,
    /// Obligatorio: una excepción sin motivo es una excepción que nadie revisa.
    motivo: String,
}

pub struct Excepciones {
    lista: Vec<Entrada>,
    /// Problemas de configuración: se imprimen y no se aplican.
    pub avisos: Vec<String>,
}

impl Excepciones {
    /// Carga `sentinela.toml` si existe; sin archivo, lista vacía.
    pub fn cargar(raiz: &Path) -> Self {
        let ruta = raiz.join(ARCHIVO);
        let texto = match std::fs::read_to_string(&ruta) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Self { lista: Vec::new(), avisos: Vec::new() };
            }
            Err(e) => {
                return Self { lista: Vec::new(), avisos: vec![format!("{ARCHIVO}: no se pudo leer: {e}")] };
            }
        };
        match toml::from_str::<Config>(&texto) {
            Ok(c) => {
                let mut avisos: Vec<String> = c
                    .excepcion
                    .iter()
                    .filter(|e| e.motivo.trim().is_empty())
                    .map(|e| format!("{ARCHIVO}: la excepción de {} no tiene motivo; se ignora", e.ruta))
                    .collect();
                let lista = c.excepcion.into_iter().filter(|e| !e.motivo.trim().is_empty()).collect();
                avisos.shrink_to_fit();
                Self { lista, avisos }
            }
            Err(e) => Self { lista: Vec::new(), avisos: vec![format!("{ARCHIVO}: {e}")] },
        }
    }

    pub fn llamadas(&self) -> usize {
        self.lista.len()
    }

    /// ¿El hallazgo cae en una excepción con motivo?
    pub fn cubre(&self, h: &Hallazgo) -> bool {
        self.lista.iter().any(|e| {
            // Sin `regla`, la excepción calla el archivo entero.
            e.regla.as_ref().map_or(true, |r| r == h.regla) && coincide(&e.ruta, &h.ruta)
        })
    }

    /// Aplica las excepciones y devuelve cuántos hallazgos se callaron.
    pub fn aplicar(&self, hallazgos: &mut Vec<Hallazgo>) -> usize {
        let antes = hallazgos.len();
        hallazgos.retain(|h| !self.cubre(h));
        antes - hallazgos.len()
    }
}

/// Ruta exacta, o prefijo de directorio cuando termina en `/`.
fn coincide(patron: &str, ruta: &str) -> bool {
    match patron.strip_suffix('/') {
        Some(dir) => ruta.starts_with(dir) && ruta.as_bytes().get(dir.len()) == Some(&b'/'),
        None => patron == ruta,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn h(regla: &'static str, ruta: &str) -> Hallazgo {
        Hallazgo::nuevo(regla, ruta, 1, "x")
    }

    #[test]
    fn cubre_archivo_exacto_directorio_y_regla() {
        let e = Excepciones {
            lista: vec![
                Entrada { ruta: "a/b.rs".into(), regla: Some("funcion-larga".into()), motivo: "m".into() },
                Entrada { ruta: "legado/".into(), regla: None, motivo: "m".into() },
            ],
            avisos: Vec::new(),
        };
        assert!(e.cubre(&h("funcion-larga", "a/b.rs")));
        assert!(!e.cubre(&h("archivo-enorme", "a/b.rs")));
        assert!(e.cubre(&h("archivo-enorme", "legado/x.rs")));
        assert!(!e.cubre(&h("archivo-enorme", "legado.rs")));
    }
}
