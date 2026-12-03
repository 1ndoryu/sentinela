/*! `promise-sin-catch`: un `.then(` que termina sin `.catch`.

[por que es un fallo de producción] Una promesa rechazada sin manejador no se ve: el usuario ve
una pantalla sin datos y el log no dice nada. No se marca si el `.then(` tiene un segundo
argumento (el manejador de rechazo) ni si la cadena acaba en `.catch`/`.finally`.

La comprobación es por sentencia: se sigue desde el `.then(` hasta que aparece `;` o una línea que
ya no forma parte de la cadena, y se exige un `.catch`/`.finally` dentro de ese tramo. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static ENTONCES: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r"\.then\s*\("));
static MANEJA: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r"\.(catch|finally)\s*\("));

/// ¿El `.then(` de `linea` pasa un manejador de rechazo como segundo argumento?
///
/// Se cuenta la coma a nivel 0 del paréntesis de `then`: un `,` ahí es el segundo argumento.
fn segundo_argumento(linea: &str) -> bool {
    let Some(ini) = linea.find(".then") else { return false };
    let Some(abre) = linea.get(ini..).and_then(|t| t.find('(')).map(|p| ini + p) else { return false };
    let mut nivel = 0i32;
    for c in linea.get(abre..).unwrap_or("").chars() {
        match c {
            '(' | '[' | '{' => nivel += 1,
            ')' | ']' | '}' => {
                nivel -= 1;
                if nivel == 0 { return false; }
            }
            ',' if nivel == 1 => return true,
            _ => {}
        }
    }
    false
}

pub struct PromiseSinCatch;

impl Regla for PromiseSinCatch {
    fn nombre(&self) -> &'static str { "promise-sin-catch" }
    fn familia(&self) -> Familia { Familia::Ts }
    fn descripcion(&self) -> &'static str { "Cadena `.then()` sin `.catch` ni segundo argumento" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let (Some(entonces), Some(maneja)) = (ENTONCES.as_ref(), MANEJA.as_ref()) else {
            return Vec::new();
        };
        let e = vista.estructura(ruta);
        let lineas = apoyo::lineas_codigo(vista);
        let mut salida = Vec::new();
        for (i, linea) in lineas.iter().enumerate() {
            let ln = i + 1;
            if e.en_test(ln) || !entonces.is_match(linea) || apoyo::es_definicion_de_patron(linea) { continue; }
            if apoyo::suprimida(ruta, vista, self.nombre(), ln) || segundo_argumento(linea) { continue; }
            // La cadena puede seguir en las líneas siguientes: se recorre hasta el `;`.
            let mut cubierto = maneja.is_match(linea);
            for siguiente in lineas.iter().skip(i + 1).take(8) {
                cubierto |= maneja.is_match(siguiente);
                if siguiente.contains(';') { break; }
            }
            if !cubierto {
                salida.push(Hallazgo::nuevo(self.nombre(), ruta, ln,
                    "promesa sin manejador de rechazo; añade `.catch` o `await` con `try`"));
            }
        }
        salida
    }
}
