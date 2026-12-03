/*! `git-add-all`: `git add .` / `git add -A` se lleva lo que no era tuyo.

[por que en cadenas] El comando vive dentro de un script o de un comentario, que son justo las
zonas que `codigo` enmascara; se busca en `con_cadenas`. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static PATRON: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r#"git\s+add\s+(\.(\s|["']|$)|--all(\s|["']|$)|-A(\s|["']|$))"#)
});

pub struct GitAddAll;

impl Regla for GitAddAll {
    fn nombre(&self) -> &'static str { "git-add-all" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "`git add .` o `-A` que arrastra cambios ajenos" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let Some(patron) = PATRON.as_ref() else { return Vec::new() };
        vista.con_cadenas.split('\n').enumerate()
            .filter(|(i, l)| patron.is_match(l) && !apoyo::suprimida(ruta, vista, self.nombre(), i + 1))
            .map(|(i, _)| Hallazgo::nuevo(self.nombre(), ruta, i + 1, "añade archivos por nombre, nunca con `.` ni `-A`"))
            .collect()
    }
}
