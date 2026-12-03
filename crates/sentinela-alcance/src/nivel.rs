/*! Nivel de alcance y las etapas que exige cada uno.

[por que etapas y no un rango] `front-rapido` y `rust-rapido` no son el mismo peldaño: uno exige
`tsc` y el otro `cargo`. Comparar conjuntos de etapas deja que un sello sirva entre los dos sin
repetir lo ya verde, y que un `completo` corra solo lo que falta sobre un `rapido` anterior.

[por que hay un nivel `docs`] Un cambio de solo documentación no puede cambiar el resultado de un
analizador ni de un compilador: se responde con el sello que ya existe, o con nada. */

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Nivel {
    Docs,
    FrontRapido,
    RustRapido,
    Completo,
}

impl Nivel {
    pub fn de(texto: &str) -> Option<Self> {
        match texto {
            "docs" => Some(Self::Docs),
            "front-rapido" => Some(Self::FrontRapido),
            "rust-rapido" => Some(Self::RustRapido),
            "completo" => Some(Self::Completo),
            _ => None,
        }
    }

    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Docs => "docs",
            Self::FrontRapido => "front-rapido",
            Self::RustRapido => "rust-rapido",
            Self::Completo => "completo",
        }
    }

    /// Etapas del análisis de calidad (`sentinela check`).
    ///
    /// Un cambio de documentación no se analiza: los `.md` no son fuente para el motor.
    pub fn etapas_analisis(self) -> &'static [Etapa] {
        match self {
            Self::Docs => &[],
            _ => &[Etapa::Analisis],
        }
    }

    /// Etapas de compilación y prueba (`sentinela test`).
    pub fn etapas_prueba(self) -> &'static [Etapa] {
        match self {
            Self::Docs => &[],
            Self::FrontRapido => &[Etapa::Tsc],
            Self::RustRapido => &[Etapa::CargoCheck, Etapa::TestsCrate],
            Self::Completo => &[Etapa::Clippy, Etapa::SuiteCompleta, Etapa::Tsc],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Etapa {
    Analisis,
    Tsc,
    CargoCheck,
    TestsCrate,
    Clippy,
    SuiteCompleta,
}

impl Etapa {
    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Analisis => "analisis",
            Self::Tsc => "tsc",
            Self::CargoCheck => "cargo-check",
            Self::TestsCrate => "tests-crate",
            Self::Clippy => "clippy",
            Self::SuiteCompleta => "suite-completa",
        }
    }

    pub fn de(texto: &str) -> Option<Self> {
        [
            Self::Analisis, Self::Tsc, Self::CargoCheck, Self::TestsCrate, Self::Clippy,
            Self::SuiteCompleta,
        ]
        .into_iter()
        .find(|e| e.etiqueta() == texto)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_nivel_completo_contiene_lo_rapido() {
        // Es lo que permite subir de sello sin repetir: lo requerido ya está en el anterior.
        for etapa in Nivel::FrontRapido.etapas_prueba() {
            assert!(Nivel::Completo.etapas_prueba().contains(etapa), "falta {etapa:?}");
        }
    }

    #[test]
    fn los_docs_no_exigen_nada() {
        assert!(Nivel::Docs.etapas_analisis().is_empty());
        assert!(Nivel::Docs.etapas_prueba().is_empty());
    }
}
