/*! El papel que viaja del portátil al taller: qué se tocó y qué nivel hay que verificar.

[por que un archivo y no flags] Son seis datos que van juntos y que se escriben una vez para
leerlos otra: un JSON se inspecciona, se guarda en un log y no obliga a inventar un flag por campo.
El taller lo recibe con `--alcance <ruta>` y nunca consulta git.

[por que lleva también las rutas] Es lo que `check --touched-stdin` ya sabía hacer; con el
manifiesto van en la misma pieza y no se pueden desincronizar. */

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::nivel::Nivel;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifiesto {
    /// Huella BLAKE3 del estado, calculada en el portátil.
    pub huella: String,
    pub commit: String,
    pub rama: String,
    /// Nombre del proyecto: es la carpeta de la caché.
    pub proyecto: String,
    pub nivel: Nivel,
    /// Versión del binario que calculó el alcance.
    pub version: String,
    /// Rutas relativas a la raíz del proyecto, como las da git.
    pub rutas: Vec<String>,
    /// SG-129: rangos de lineas anadidas/modificadas por ruta (1-based inclusivos),
    /// calculados en el portatil con git diff -U0 (fichero nuevo: todas sus lineas).
    /// Vacio en manifiestos viejos: --solo-nuevo sin rangos falla claro, nunca verde falso.
    #[serde(default)]
    pub lineas_nuevas: BTreeMap<String, Vec<(usize, usize)>>,
}

impl Manifiesto {
    /// SG-129: rellena los rangos de lineas nuevas desde git en el portatil (nunca en el taller).
    pub fn rellenar_lineas_nuevas(&mut self, raiz: &Path) {
        self.lineas_nuevas = crate::git::lineas_anadidas(raiz, &self.rutas);
    }

    pub fn leer(ruta: &Path) -> Result<Self> {
        let texto = std::fs::read_to_string(ruta)
            .with_context(|| format!("no se pudo leer el alcance {}", ruta.display()))?;
        serde_json::from_str(&texto).context("el alcance no es un JSON válido")
    }

    pub fn escribir(&self, ruta: &Path) -> Result<()> {
        if let Some(dir) = ruta.parent() { std::fs::create_dir_all(dir)?; }
        std::fs::write(ruta, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("no se pudo escribir el alcance {}", ruta.display()))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// SG-129: un manifiesto anterior a lineas_nuevas deserializa con el mapa vacio.
    #[test]
    fn sg129_manifiesto_viejo_sin_rangos_deserializa() {
        let json = "{\"huella\":\"h\",\"commit\":\"c\",\"rama\":\"main\",\"proyecto\":\"p\",\"nivel\":\"completo\",\"version\":\"0.1.0\",\"rutas\":[\"src/lib.rs\"]}";
        let m: Manifiesto = serde_json::from_str(json).expect("manifiesto viejo valido");
        assert!(m.lineas_nuevas.is_empty());
    }
}
