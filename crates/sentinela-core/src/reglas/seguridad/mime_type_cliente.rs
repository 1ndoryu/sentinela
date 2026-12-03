/*! `mime-type-cliente`: el tipo declarado por el cliente se usa como verdad.

[por que] El navegador (o el cliente HTTP) puede decir `application/pdf` con cualquier contenido;
confiar en su cabecera convierte la validación de subidas en decorativa. Se marca cuando el
valor del campo `content-type`/`mime` se lee de la petición y va directo a una decisión. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static CABECERA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r#"(?i)(content[_-]?type|mime[_-]?type)"#)
});
static DE_PETICION: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r#"(?i)(headers\(\)|header\s*\(|req\.|request\.|part\.content_type|multipart)"#)
});

pub struct MimeTypeCliente;

impl Regla for MimeTypeCliente {
    fn nombre(&self) -> &'static str { "mime-type-cliente" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "El MIME declarado por el cliente decide la validación" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let (Some(cabecera), Some(peticion)) = (CABECERA.as_ref(), DE_PETICION.as_ref()) else {
            return Vec::new();
        };
        let e = vista.estructura(ruta);
        let mut salida = Vec::new();
        let mut desde = 0usize;
        for (i, linea) in vista.con_cadenas.split('\n').enumerate() {
            let ln = i + 1;
            let ini = desde;
            desde += linea.len() + 1;
            if apoyo::es_definicion_de_patron(linea) { continue; }
            if e.en_test(ln) || !cabecera.is_match(linea) || !peticion.is_match(linea) { continue; }
            if apoyo::suprimida(ruta, vista, self.nombre(), ln) { continue; }
            // [por que `con_cadenas`] El nombre de la cabecera viaja como cadena
            // (`req.headers()["content-type"]`); en `codigo` estaría en blanco y la regla no vería
            // nada. El valor leído sigue siendo el que el cliente declara, que es el riesgo.
            let pos = cabecera.find(linea).map_or(0, |m| m.start());
            if apoyo::zona(vista, ini + pos) == apoyo::Zona::Comentario { continue; }
            salida.push(Hallazgo::nuevo(self.nombre(), ruta, ln,
                "el MIME lo declara el cliente; valida el contenido real (magic bytes)"));
        }
        salida
    }
}
