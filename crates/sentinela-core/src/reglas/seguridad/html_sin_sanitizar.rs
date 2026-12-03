/*! `html-sin-sanitizar`: HTML construido con datos que no se sanitizan.

[por que no toda plantilla] Asignar `innerHTML` con un literal es estático y seguro; con una
variable abre XSS. Se marca solo cuando el valor inyectado no es un literal de cadena. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static ASIGNACION: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"\.(innerHTML|outerHTML|insertAdjacentHTML)\s*(=|\()")
});
static PELIGROSO: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(dangerouslySetInnerHTML|\{\{\s*[a-zA-Z_])")
});

pub struct HtmlSinSanitizar;

impl Regla for HtmlSinSanitizar {
    fn nombre(&self) -> &'static str { "html-sin-sanitizar" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "HTML inyectado con datos sin sanitizar" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let (Some(asignacion), Some(peligroso)) = (ASIGNACION.as_ref(), PELIGROSO.as_ref()) else {
            return Vec::new();
        };
        let e = vista.estructura(ruta);
        vista.codigo.split('\n').enumerate()
            .filter(|(i, l)| {
                let ln = i + 1;
                if apoyo::es_definicion_de_patron(l) { return false; }
                if e.en_test(ln) || apoyo::suprimida(ruta, vista, self.nombre(), ln) { return false; }
                if !(asignacion.is_match(l) || peligroso.is_match(l)) { return false; }
                es_dinamica(l, peligroso)
            })
            .map(|(i, _)| Hallazgo::nuevo(self.nombre(), ruta, i + 1,
                "HTML con datos sin sanitizar; escapa o usa un constructor seguro"))
            .collect()
    }
}

/// ¿El valor inyectado es dinámico? Un literal de cadena a la derecha del `=` es estático y seguro.
fn es_dinamica(linea: &str, peligroso: &Regex) -> bool {
    match linea.split_once('=') {
        Some((_, derecha)) => {
            let d = derecha.trim_start();
            !(d.starts_with('"') || d.starts_with('\'') || d.starts_with('`'))
        }
        None => peligroso.is_match(linea),
    }
}
