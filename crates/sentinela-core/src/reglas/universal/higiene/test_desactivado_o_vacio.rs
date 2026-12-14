/*! `test-desactivado-o-vacio`: una prueba apagada o que no prueba nada.

[por que es una regla] Un `it.skip` deja la suite en verde sin medir lo que decía medir; es peor que
no tener la prueba. El plan lo prohíbe salvo con motivo, así que aquí se ve en el diff.

[por que también el cuerpo vacío] `#[test] fn x() {}` compila, pasa y no comprueba nada: es un
apagado con otra forma. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::vista::Vista;

static APAGADA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    crate::reglas::apoyo::compilar(r"(?i)\b(it|test|describe)\.skip\s*\(|\bxit\s*\(|\bxdescribe\s*\(|\bit\.todo\s*\(")
});
static IGNORAR: LazyLock<Option<Regex>> = LazyLock::new(|| {
    crate::reglas::apoyo::compilar(r"#\[ignore\]")
});
static PRUEBA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    crate::reglas::apoyo::compilar(r"#\[(test|tokio::test)\]")
});
static FIRMA_VACIA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    crate::reglas::apoyo::compilar(r"fn\s+\w+\s*\([^)]*\)\s*\{\s*\}")
});

pub struct TestDesactivadoOVacio;

impl Regla for TestDesactivadoOVacio {
    fn nombre(&self) -> &'static str { "test-desactivado-o-vacio" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "Prueba desactivada (`.skip`, `#[ignore]`) o con el cuerpo vacío" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let lineas: Vec<&str> = vista.codigo.split('\n').collect();
        let mut salida = Vec::new();
        for (i, linea) in lineas.iter().enumerate() {
            if APAGADA.as_ref().is_some_and(|r| r.is_match(linea)) {
                salida.push(Hallazgo::nuevo(self.nombre(), ruta, i + 1, "prueba apagada; enciéndela o bórrala"));
                continue;
            }
            if IGNORAR.as_ref().is_some_and(|r| r.is_match(linea)) {
                salida.push(Hallazgo::nuevo(self.nombre(), ruta, i + 1,
                    "`#[ignore]` sin motivo: usa `#[ignore = \"<por qué>\"]`"));
                continue;
            }
            if PRUEBA.as_ref().is_some_and(|r| r.is_match(linea)) && cuerpo_vacio(&lineas, i) {
                salida.push(Hallazgo::nuevo(self.nombre(), ruta, i + 1, "prueba sin cuerpo: no comprueba nada"));
            }
        }
        salida
    }
}

/// ¿La prueba que empieza en `desde` cierra su cuerpo en la misma línea o en las dos siguientes?
fn cuerpo_vacio(lineas: &[&str], desde: usize) -> bool {
    lineas.iter().enumerate()
        .filter(|(i, _)| *i > desde && *i <= desde + 3)
        .any(|(_, l)| FIRMA_VACIA.as_ref().is_some_and(|r| r.is_match(l)))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn hallazgos(lenguaje: crate::lenguaje::Lenguaje, texto: &str) -> usize {
        TestDesactivadoOVacio.analizar("a", &Vista::nueva(lenguaje, texto.to_owned())).len()
    }

    #[test]
    fn el_skip_y_el_ignore_disparan() {
        assert_eq!(hallazgos(crate::lenguaje::Lenguaje::Ts, "it.skip(\"x\", () => {});\n"), 1);
        assert_eq!(hallazgos(crate::lenguaje::Lenguaje::Ts, "describe(\"x\", () => {\n  test(\"y\", () => {});\n});\n"), 0);
        assert_eq!(hallazgos(crate::lenguaje::Lenguaje::Rust, "#[ignore]\n#[test]\nfn t() { assert!(true); }\n"), 1);
        assert_eq!(hallazgos(crate::lenguaje::Lenguaje::Rust, "#[ignore = \"necesital taller\"]\n#[test]\nfn t() { assert!(true); }\n"), 0);
    }

    #[test]
    fn el_cuerpo_vacio_dispara() {
        assert_eq!(hallazgos(crate::lenguaje::Lenguaje::Rust, "#[test]\nfn t() {}\n"), 1);
        assert_eq!(hallazgos(crate::lenguaje::Lenguaje::Rust, "#[test]\nfn t() { assert!(1 == 1); }\n"), 0);
    }
}
