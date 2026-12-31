/*! `comparacion-none`: `== None` o `!= None` en vez de `is None` / `is not None`.

[por que solo Python] `==` invoca `__eq__` del objeto: una clase puede devolver algo que no es
`bool`, lanzar o comparar por valor (un `numpy.array` devuelve un array y rompe el `if`). `is`
compara identidad y es lo que pide E711 de ruff. Se mira `vista.codigo` (comentarios y cadenas en
blanco), se salta pruebas y se respeta `sentinela-ok`. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::lenguaje::Lenguaje;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

/// `== None`, `!= None`, `None ==` o `None !=`, con `None` como palabra completa.
static COMPARA_NONE: LazyLock<Option<Regex>> =
    LazyLock::new(|| apoyo::compilar(r"(==|!=)\s*None\b|\bNone\s*(==|!=)"));

pub struct ComparacionNone;

impl Regla for ComparacionNone {
    fn nombre(&self) -> &'static str { "comparacion-none" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "`== None` o `!= None` en vez de `is None` / `is not None`" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        if vista.lenguaje != Lenguaje::Py {
            return Vec::new();
        }
        let Some(patron) = COMPARA_NONE.as_ref() else {
            return Vec::new();
        };
        let e = vista.estructura(ruta);
        if e.es_test {
            return Vec::new();
        }
        let mut salida = Vec::new();
        for (i, linea) in vista.codigo.split('\n').enumerate() {
            if !patron.is_match(linea) {
                continue;
            }
            let ln = i + 1;
            if e.en_test(ln) || apoyo::suprimida(ruta, vista, self.nombre(), ln) {
                continue;
            }
            salida.push(Hallazgo::nuevo(self.nombre(), ruta, ln,
                "`== None` invoca `__eq__`; compara con `is None` / `is not None`"));
        }
        salida
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::regla::Regla;

    fn cuenta(texto: &str) -> usize {
        ComparacionNone.analizar("scripts/tarea.py", &Vista::nueva(Lenguaje::Py, texto.to_owned())).len()
    }

    #[test]
    fn py_igualdad_con_none_dispara() {
        assert_eq!(cuenta("if valor == None:\n    return 0\n"), 1);
        assert_eq!(cuenta("if valor != None:\n    return valor\n"), 1);
        assert_eq!(cuenta("if None == valor:\n    return 0\n"), 1);
        assert_eq!(cuenta("a = x == None\nb = y != None\n"), 2);
    }

    #[test]
    fn py_is_none_y_texto_callan() {
        assert_eq!(cuenta("if valor is None:\n    return 0\n"), 0);
        assert_eq!(cuenta("if valor is not None:\n    return valor\n"), 0);
        assert_eq!(cuenta("if valor == NoneType:\n    pass\n"), 0);
        assert_eq!(cuenta("x = None\n"), 0);
        assert_eq!(cuenta("x = 'a == None'\n"), 0);
        assert_eq!(cuenta("# if valor == None:\n"), 0);
    }

    #[test]
    fn py_fuera_de_python_en_prueba_o_con_sentinela_ok_calla() {
        let rs = Vista::nueva(Lenguaje::Rust, "if valor == None { }\n".to_owned());
        assert!(ComparacionNone.analizar("a.rs", &rs).is_empty());
        let prueba = Vista::nueva(Lenguaje::Py, "if valor == None:\n    return 0\n".to_owned());
        assert!(ComparacionNone.analizar("tests/test_tarea.py", &prueba).is_empty());
        let suave = Vista::nueva(Lenguaje::Py,
            "if valor == None:  # sentinela-ok(comparacion-none): motivo suficientemente largo\n    return 0\n".to_owned());
        assert!(ComparacionNone.analizar("scripts/tarea.py", &suave).is_empty());
    }
}
