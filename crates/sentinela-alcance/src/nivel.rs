/*! Nivel de alcance y las etapas que exige cada uno.

[por que etapas y no un rango] `front-rapido` y `rust-rapido` no son el mismo peldaño: uno exige
`tsc` y el otro `cargo`. Comparar conjuntos de etapas deja que un sello sirva entre los dos sin
repetir lo ya verde, y que un `completo` corra solo lo que falta sobre un `rapido` anterior.

[por que hay un nivel `docs`] Un cambio de solo documentación no puede cambiar el resultado de un
analizador ni de un compilador: se responde con el sello que ya existe, o con nada. */

use serde::{Deserialize, Serialize};

use crate::stack::Stack;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Nivel {
    Docs,
    Scripts,
    FrontRapido,
    RustRapido,
    Completo,
}

impl Nivel {
    pub fn de(texto: &str) -> Option<Self> {
        match texto {
            "docs" => Some(Self::Docs),
            "scripts" => Some(Self::Scripts),
            "front-rapido" => Some(Self::FrontRapido),
            "rust-rapido" => Some(Self::RustRapido),
            "completo" => Some(Self::Completo),
            _ => None,
        }
    }

    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Docs => "docs",
            Self::Scripts => "scripts",
            Self::FrontRapido => "front-rapido",
            Self::RustRapido => "rust-rapido",
            Self::Completo => "completo",
        }
    }

    /// Etapas del análisis de calidad (`sentinela check`).
    ///
    /// Un cambio de documentación no se analiza: los `.md` no son fuente para el motor.
    /// Un script de herramientas (`.py` bajo `scripts/`, `herramientas/` o `tools/`) tampoco:
    /// no entra en el compilador ni en el analizador del producto.
    pub fn etapas_analisis(self) -> &'static [Etapa] {
        match self {
            Self::Docs | Self::Scripts => &[],
            _ => &[Etapa::Analisis],
        }
    }

    /// Etapas de compilación y prueba (`sentinela test`).
    ///
    /// [por que depende del stack] Un proyecto solo Rust no tiene `package.json` que pasar por
    /// `tsc` (pedirlo salía con `exit 2` en cada cierre) y uno solo TS no tiene `cargo`. Cada stack
    /// exige lo que de verdad puede correr.
    pub fn etapas_prueba(self, stack: &Stack) -> &'static [Etapa] {
        match self {
            Self::Docs | Self::Scripts => &[],
            Self::FrontRapido if stack.front => &[Etapa::Tsc],
            Self::FrontRapido => &[],
            Self::RustRapido if stack.rust => &[Etapa::CargoCheck, Etapa::TestsCrate],
            Self::RustRapido => &[],
            Self::Completo if stack.rust && stack.front => &[Etapa::Clippy, Etapa::SuiteCompleta, Etapa::Tsc],
            Self::Completo if stack.rust => &[Etapa::Clippy, Etapa::SuiteCompleta],
            Self::Completo if stack.front => &[Etapa::Tsc],
            Self::Completo => &[Etapa::Clippy, Etapa::SuiteCompleta],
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

    /// ¿Tener esta etapa verde deja verde a `otra`?
    ///
    /// [por que] `completo` corre `clippy --all-targets` y `cargo test --workspace`, más estrictos
    /// que `cargo check --tests` y `cargo test -p <crate> <filtro>` de `rust-rapido`: un sello
    /// `completo` ya cubre esas dos etapas y `close` no debe volver a compilar por ellas.
    pub fn cubre(self, otra: Etapa) -> bool {
        self == otra
            || matches!((self, otra), (Etapa::Clippy, Etapa::CargoCheck) | (Etapa::SuiteCompleta, Etapa::TestsCrate))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn completo() -> Stack { Stack { rust: true, front: true, ..Stack::default() } }

    #[test]
    fn el_nivel_completo_contiene_el_front_rapido() {
        // Un sello de `front-rapido` (árbol solo TS) ya pasó `tsc`: no se repite al subir de nivel.
        let s = completo();
        for etapa in Nivel::FrontRapido.etapas_prueba(&s) {
            assert!(Nivel::Completo.etapas_prueba(&s).contains(etapa), "falta {etapa:?}");
        }
        // En Rust, `completo` cambia de etapa (`clippy` + suite del workspace): no hereda las del rápido.
        assert!(!Nivel::RustRapido.etapas_prueba(&s).is_empty());
    }

    #[test]
    fn los_docs_no_exigen_nada() {
        assert!(Nivel::Docs.etapas_analisis().is_empty());
        assert!(Nivel::Docs.etapas_prueba(&completo()).is_empty());
    }

    #[test]
    fn sg185_los_scripts_de_herramientas_no_exigen_nada() {
        assert!(Nivel::Scripts.etapas_analisis().is_empty());
        assert!(Nivel::Scripts.etapas_prueba(&completo()).is_empty());
        assert_eq!(Nivel::de("scripts"), Some(Nivel::Scripts));
        assert_eq!(Nivel::Scripts.etiqueta(), "scripts");
    }

    #[test]
    fn un_repo_solo_rust_no_pide_tsc() {
        let solo_rust = Stack { rust: true, front: false, ..Stack::default() };
        assert!(!Nivel::Completo.etapas_prueba(&solo_rust).contains(&Etapa::Tsc));
        assert!(Nivel::Completo.etapas_prueba(&solo_rust).contains(&Etapa::SuiteCompleta));
    }

    #[test]
    fn un_repo_solo_ts_no_pide_cargo() {
        let solo_front = Stack { rust: false, front: true, ..Stack::default() };
        let etapas = Nivel::Completo.etapas_prueba(&solo_front);
        assert!(etapas.contains(&Etapa::Tsc));
        assert!(!etapas.contains(&Etapa::SuiteCompleta));
    }

    #[test]
    fn una_etapa_completa_cubre_la_rapida() {
        assert!(Etapa::Clippy.cubre(Etapa::CargoCheck));
        assert!(Etapa::SuiteCompleta.cubre(Etapa::TestsCrate));
        assert!(!Etapa::CargoCheck.cubre(Etapa::Clippy));
        assert!(!Etapa::Clippy.cubre(Etapa::TestsCrate));
        assert!(Etapa::Analisis.cubre(Etapa::Analisis));
    }
}
