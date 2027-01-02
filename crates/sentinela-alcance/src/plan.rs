/*! Qué hay que hacer, dado un árbol: lo que exige el nivel menos lo que ya está verde.

[por que un plan y no una decisión booleana] `sentinela close` pide el nivel completo, pero casi
siempre el agente ya corrió `sentinela check` tras su último cambio. Si la decisión fuera binaria,
el cierre compilaría otra vez todo: la doble ejecución que el plan vino a quitar. Con el plan, solo
corren las etapas que faltan.

[por que `docs` no mira el sello] Un cambio de documentación no lo analiza ninguna herramienta:
pedir un sello para cerrarlo obligaría a correr compiladores para editar un `.md`. */

use std::path::Path;

use anyhow::Result;

use crate::cache;
use crate::clasificador;
use crate::huella::Huella;
use crate::manifiesto::Manifiesto;
use crate::nivel::{Etapa, Nivel};
use crate::stack::Stack;

#[derive(Debug, Clone)]
pub struct Plan {
    pub huella: Huella,
    pub nivel: Nivel,
    pub stack: Stack,
    /// Etapas pendientes, en el orden en que deben correr.
    pub pendientes: Vec<Etapa>,
    /// Etapas que un sello verde ya cubre.
    pub cubiertas: Vec<Etapa>,
}

impl Plan {
    /// Ninguna etapa pendiente: el sello vigente basta.
    pub fn cache_hit(&self) -> bool { self.pendientes.is_empty() }

    /// ¿El sello ya cubre todas las etapas de análisis del nivel? Es el cache hit de `check`, que
    /// no mira las de prueba: `test` tiene su propio plan y su propia firma.
    pub fn analisis_cubierto(&self) -> bool {
        self.nivel.etapas_analisis().iter().all(|e| self.cubiertas.contains(e))
            || self.nivel.etapas_analisis().is_empty()
    }

    /// ¿El nivel no exige ninguna etapa? Un cambio de `.md` no compila nada.
    pub fn sin_etapas(&self) -> bool { todas(self.nivel, &self.stack).is_empty() }

    /// Línea de una sola fila para la salida compacta.
    pub fn resumen(&self) -> String {
        if self.sin_etapas() {
            return format!("OK ({} {}, nada que verificar)", self.nivel.etiqueta(), self.huella.corta());
        }
        if self.cache_hit() {
            return format!("OK (cache hit, {} {})", self.nivel.etiqueta(), self.huella.corta());
        }
        let etapas: Vec<&str> = self.pendientes.iter().map(|e| e.etiqueta()).collect();
        format!("{} {} → {}", self.nivel.etiqueta(), self.huella.corta(), etapas.join(" + "))
    }

    /// Etapas de prueba que el nivel pide y el sello no cubre todavía.
    pub fn pruebas_pendientes(&self) -> Vec<Etapa> {
        self.nivel.etapas_prueba(&self.stack).iter().copied()
            .filter(|e| !self.cubiertas.contains(e)).collect()
    }

    /// Etapas de una prueba filtrada (`sentinela test <filtro>`): las de `rust-rapido`, que sí
    /// llevan el filtro, en vez de `clippy` y la suite completa, que lo ignoran y recorren todo
    /// el árbol (V200). Sin Rust en el stack, manda el nivel tal cual.
    pub fn pruebas_con_filtro(&self) -> Vec<Etapa> {
        let nivel = if self.stack.rust { Nivel::RustRapido } else { self.nivel };
        nivel.etapas_prueba(&self.stack).iter().copied()
            .filter(|e| !self.cubiertas.iter().any(|c| c.cubre(*e))).collect()
    }

    /// Resumen para `test`: solo cuenta las etapas de prueba.
    pub fn resumen_pruebas(&self) -> String { self.resumen_pruebas_de(&self.pruebas_pendientes()) }

    /// Resumen de `test` con las etapas que de verdad van a correr (un filtro usa las acotadas).
    pub fn resumen_pruebas_de(&self, pendientes: &[Etapa]) -> String {
        if pendientes.is_empty() {
            return format!("OK (pruebas al día, {} {})", self.nivel.etiqueta(), self.huella.corta());
        }
        let etapas: Vec<&str> = pendientes.iter().map(|e| e.etiqueta()).collect();
        format!("{} {} → {}", self.nivel.etiqueta(), self.huella.corta(), etapas.join(" + "))
    }

    /// Resumen para `check`: solo cuenta las etapas de análisis. Un `rust-rapido` con el análisis
    /// verde está limpio aunque deje sin correr `cargo test`: eso es de `test`.
    pub fn resumen_analisis(&self) -> String {
        if self.sin_etapas() {
            return format!("OK ({} {}, nada que verificar)", self.nivel.etiqueta(), self.huella.corta());
        }
        if self.analisis_cubierto() {
            return format!("OK (análisis al día, {} {})", self.nivel.etiqueta(), self.huella.corta());
        }
        format!("{} {} → analisis", self.nivel.etiqueta(), self.huella.corta())
    }
}

/// Calcula el plan de un proyecto. `proyecto` nombra la carpeta de caché.
pub fn calcular(
    raiz: &Path,
    proyecto: &str,
    version: &str,
    forzar_completo: bool,
    nivel_pedido: Option<Nivel>,
) -> Result<Plan> {
    let stack = Stack::detectar(raiz);
    let huella = Huella::calcular(raiz, version)?;
    let nivel = nivel_pedido.unwrap_or_else(|| clasificador::clasificar(&huella.rutas, &stack, forzar_completo));
    Ok(con_sello(huella, nivel, stack, proyecto, version))
}

/// Plan paral taller: los datos vienen del manifiesto, que calculó la huella en el portátil.
///
/// [por que no recalcula nada] La réplica no tiene `.git`: si se recalculara aquí, «sin cambios»
/// sería siempre la verdad y la caché nunca acertaría. El manifiesto es la única fuente.
pub fn desde_manifiesto(manifiesto: &Manifiesto, raiz: &Path, version: &str) -> Plan {
    let huella = Huella {
        valor: manifiesto.huella.clone(),
        commit: manifiesto.commit.clone(),
        rama: manifiesto.rama.clone(),
        rutas: manifiesto.rutas.clone(),
        raiz: raiz.to_path_buf(),
    };
    let stack = Stack::detectar(raiz);
    con_sello(huella, manifiesto.nivel, stack, &manifiesto.proyecto, version)
}

/// Plan sin manifiesto: huella del árbol entero y nivel completo. Es el camino del taller suelta.
pub fn desde_arbol(raiz: &Path, proyecto: &str, version: &str, nivel: Nivel) -> Result<Plan> {
    let huella = crate::huella::de_arbol(raiz, version)?;
    Ok(con_sello(
        Huella { valor: huella, commit: "sin-git".to_owned(), rama: "?".to_owned(), rutas: vec![], raiz: raiz.to_path_buf() },
        nivel,
        Stack::detectar(raiz),
        proyecto,
        version,
    ))
}

fn con_sello(huella: Huella, nivel: Nivel, stack: Stack, proyecto: &str, version: &str) -> Plan {
    let sello = cache::leer(proyecto, &huella.valor);
    let (cubiertas, pendientes): (Vec<Etapa>, Vec<Etapa>) = todas(nivel, &stack).into_iter()
        .partition(|e| sello.as_ref().is_some_and(|s| s.cubre(*e, version)));
    Plan { huella, nivel, stack, pendientes, cubiertas }
}

/// Etapas exigidas por un nivel, en orden, sin repetir.
pub fn todas(nivel: Nivel, stack: &Stack) -> Vec<Etapa> {
    let mut salida: Vec<Etapa> = nivel.etapas_analisis().to_vec();
    for etapa in nivel.etapas_prueba(stack) {
        if !salida.contains(etapa) { salida.push(*etapa); }
    }
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn los_docs_no_tienen_nada_que_verificar() {
        // Sin esto, un `.md` salía con `1` (falta trabajo) para siempre: nunca hay sello que firmar.
        let huella = Huella {
            valor: "a".repeat(64), commit: "c".into(), rama: "main".into(),
            rutas: vec!["README.md".into()], raiz: PathBuf::from("."),
        };
        let plan = con_sello(huella, Nivel::Docs, Stack::default(), "x", "0.1.0");
        assert!(plan.sin_etapas());
        assert!(plan.resumen().starts_with("OK (docs"));
    }

    #[test]
    fn v200_el_filtro_usa_las_etapas_de_rust_rapido() {
        let stack = Stack { rust: true, front: true, ..Stack::default() };
        let huella = Huella { valor: "b".repeat(64), commit: "c".into(), rama: "main".into(), rutas: vec![], raiz: PathBuf::from(".") };
        let plan = con_sello(huella, Nivel::Completo, stack, "v200-plan", "0.1.0");
        assert_eq!(plan.pruebas_pendientes(), vec![Etapa::Clippy, Etapa::SuiteCompleta, Etapa::Tsc]);
        assert_eq!(plan.pruebas_con_filtro(), vec![Etapa::CargoCheck, Etapa::TestsCrate]);
    }

    #[test]
    fn el_analisis_va_primero_y_no_se_repite() {
        let etapas = todas(Nivel::Completo, &Stack { rust: true, front: true, ..Stack::default() });
        assert_eq!(etapas.first(), Some(&Etapa::Analisis));
        let mut vistos = etapas.clone();
        vistos.dedup();
        assert_eq!(vistos, etapas);
    }
}
