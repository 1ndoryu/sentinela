/*! `sql-interpolado`: una consulta que se arma pegando datos.

[por que dos formas] En TS se concatena o se interpola en la plantilla; en Rust se usa `format!`
con la consulta. Las consultas con `?`/`$1` no cuentan: son las parametrizadas.

[por que mira `con_cadenas`] La consulta vive dentro de la cadena; en `codigo` estaría en blanco. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static SQL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(?i)\b(select|insert\s+into|update|delete\s+from)\b")
});
static FORMATO: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(format!\s*\(|\.format\s*\(|\+\s*[a-zA-Z_$]|\$\{[^}]+\})")
});

/// La coincidencia cae dentro de un literal de patrón: es la regla, no una consulta.
fn en_patron(linea: &str, patron: &Regex) -> bool {
    apoyo::en_literal_de_patron(linea, patron.find(linea).map_or(0, |m| m.start()))
}

pub struct SqlInterpolado;

impl Regla for SqlInterpolado {
    fn nombre(&self) -> &'static str { "sql-interpolado" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "Consulta SQL construida por concatenación o formato" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let (Some(sql), Some(formato)) = (SQL.as_ref(), FORMATO.as_ref()) else { return Vec::new() };
        let e = vista.estructura(ruta);
        vista.con_cadenas.split('\n').enumerate()
            .filter(|(i, l)| {
                let ln = i + 1;
                if apoyo::es_definicion_de_patron(l) { return false; }
                !e.en_test(ln)
                    && sql.is_match(l)
                    && !en_patron(l, sql)
                    && formato.is_match(l)
                    && !apoyo::suprimida(ruta, vista, self.nombre(), ln)
            })
            .map(|(i, _)| Hallazgo::nuevo(self.nombre(), ruta, i + 1,
                "consulta armada con datos; usa parámetros (`?` / `$1`)"))
            .collect()
    }
}
