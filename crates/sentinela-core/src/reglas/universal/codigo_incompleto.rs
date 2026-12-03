/*! `codigo-incompleto`: el andamio que se quedó en el código.

[por que mira el original y no `codigo`] Un `// TODO` vive en el comentario que el motor enmascara;
buscarlo en la vista limpia no encontraría nunca ninguno. Se exige el marcador en mayúsculas, que
es la convención universal, para no marcar la palabra española «todo» en prosa.

[por que también `todo!()`] En Rust `todo!()` e `unimplemented!()` son un panic seguro en la
primera llamada: en producción es un fallo diferido, no una promesa. */

use std::sync::LazyLock;

use regex::Regex;

use crate::estructura::Estructura;
use crate::hallazgo::Hallazgo;
use crate::lenguaje::Lenguaje;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static MARCADOR: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r"\b(TODO|FIXME|HACK|XXX)\b"));
static MACRO: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r"\b(todo|unimplemented)!\s*\("));

pub struct CodigoIncompleto;

impl Regla for CodigoIncompleto {
    fn nombre(&self) -> &'static str { "codigo-incompleto" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "`TODO`/`FIXME`/`HACK` o `todo!()` pendiente en producción" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let e = vista.estructura(ruta);
        let mut salida = Vec::new();
        if let Some(marcador) = MARCADOR.as_ref() {
            for (i, linea) in vista.original.split('\n').enumerate() {
                let ln = i + 1;
                if e.en_test(ln) || !es_comentario(linea) || !marcador.is_match(linea) { continue; }
                if apoyo::suprimida(ruta, vista, self.nombre(), ln) { continue; }
                salida.push(Hallazgo::nuevo(self.nombre(), ruta, ln,
                    format!("pendiente sin cerrar: {}", apoyo::recortar(linea, 80))));
            }
        }
        if vista.lenguaje == Lenguaje::Rust {
            salida.extend(marcas_de_macro(ruta, vista, e));
        }
        salida
    }
}

/// Macros `todo!()`/`unimplemented!()` que quedaron en producción (no en pruebas).
fn marcas_de_macro(ruta: &str, vista: &Vista, e: &Estructura) -> Vec<Hallazgo> {
    let Some(macros) = MACRO.as_ref() else { return Vec::new() };
    vista.codigo.split('\n').enumerate()
        .map(|(i, linea)| (i + 1, linea))
        .filter(|(ln, linea)| !e.en_test(*ln) && macros.is_match(linea))
        .filter(|(ln, _)| !apoyo::suprimida(ruta, vista, "codigo-incompleto", *ln))
        .map(|(ln, _)| Hallazgo::nuevo("codigo-incompleto", ruta, ln, "macro de código incompleto en producción"))
        .collect()
}

/// Heurística: la línea trae la marca de un comentario en cualquiera de los lenguajes del motor.
fn es_comentario(linea: &str) -> bool {
    let t = linea.trim_start();
    t.starts_with("//") || t.starts_with("/*") || t.starts_with('*') || t.starts_with("--")
}
