/*! `unsafe-sin-justificacion`: un bloque `unsafe` sin decir por qué es correcto.

[por que] `unsafe` es una promesa al compilador; sin el comentario que la enumera, el siguiente
que lo lea no puede comprobar si sigue siendo válida. Se exige `// SAFETY:` (la convención de
Rust) o `// sentinela-ok(unsafe-sin-justificacion): motivo` en la línea o la anterior. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static UNSAFE: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r"\bunsafe\s*(\{|fn\b|impl\b)"));

pub struct UnsafeSinJustificacion;

impl Regla for UnsafeSinJustificacion {
    fn nombre(&self) -> &'static str { "unsafe-sin-justificacion" }
    fn familia(&self) -> Familia { Familia::Rust }
    fn descripcion(&self) -> &'static str { "`unsafe` sin comentario `// SAFETY:` que lo justifique" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let Some(unsafe_) = UNSAFE.as_ref() else { return Vec::new() };
        let e = vista.estructura(ruta);
        let lineas: Vec<&str> = vista.original.split('\n').collect();
        let mut salida = Vec::new();
        for (i, linea) in vista.codigo.split('\n').enumerate() {
            let ln = i + 1;
            if e.en_test(ln) || !unsafe_.is_match(linea) || apoyo::suprimida(ruta, vista, self.nombre(), ln) {
                continue;
            }
            let contexto = lineas.get(i.saturating_sub(2)..=i).unwrap_or(&[]).join("\n");
            if !contexto.contains("SAFETY:") {
                salida.push(Hallazgo::nuevo(self.nombre(), ruta, ln,
                    "`unsafe` sin `// SAFETY:` que explique por qué es correcto"));
            }
        }
        salida
    }
}
