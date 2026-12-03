/*! `console-en-produccion`: `console.log`/`debug` en código que se sirve al usuario.

[por que no todos] `console.error` y `console.warn` son la salida mínima de un fallo sin logger;
lo que se cuela en producción es el `log` de depuración. Se exime un archivo que ya es un logger
propio (`logger`, `log.ts`), donde imprimir es su trabajo. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static CONSOLA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"\bconsole\s*\.\s*(log|debug|trace|dir|table)\s*\(")
});

/// Archivos cuyo oficio es imprimir: ahí `console.log` es la implementación, no un resto.
///
/// [por que los scripts] Un script de construcción o de despliegue habla con una persona por la
/// consola: no hay logger del proyecto que valga, y su salida no se sirve a ningún usuario.
fn es_logger(ruta: &str) -> bool {
    let norm = ruta.replace('\\', "/").to_ascii_lowercase();
    let archivo = norm.rsplit('/').next().unwrap_or("");
    norm.contains("/logger/") || norm.contains("/logging/")
        || norm.starts_with("scripts/") || norm.contains("/scripts/")
        || ["logger.ts", "logger.js", "log.ts", "log.js"].contains(&archivo)
}

pub struct ConsoleEnProduccion;

impl Regla for ConsoleEnProduccion {
    fn nombre(&self) -> &'static str { "console-en-produccion" }
    fn familia(&self) -> Familia { Familia::Ts }
    fn descripcion(&self) -> &'static str { "`console.log`/`debug` en código productivo" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        if es_logger(ruta) { return Vec::new(); }
        let Some(consola) = CONSOLA.as_ref() else { return Vec::new() };
        let e = vista.estructura(ruta);
        apoyo::lineas_codigo(vista).iter().enumerate()
            .filter(|(i, l)| {
                let ln = i + 1;
                !e.en_test(ln) && !apoyo::es_definicion_de_patron(l) && consola.is_match(l)
                    && !apoyo::suprimida(ruta, vista, self.nombre(), ln)
            })
            .map(|(i, _)| Hallazgo::nuevo(self.nombre(), ruta, i + 1,
                "salida de depuración en producción; usa el logger del proyecto"))
            .collect()
    }
}
