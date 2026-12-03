/*! `block-en-async-rs`: bloqueo del hilo del ejecutor dentro de una función async.

[por que] `block_on` o `thread::sleep` detienen todas las tareas de ese hilo, no solo la que
duerme. Si de verdad hace falta, `spawn_blocking` lo declara y esta regla lo respeta. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static BLOQUEO: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(\bblock_on\s*\(|std::thread::sleep\s*\(|\bthread::sleep\s*\()")
});
static HAY_ASYNC: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"\basync\s+(fn|move|block)\b")
});

pub struct BlockEnAsync;

impl Regla for BlockEnAsync {
    fn nombre(&self) -> &'static str { "block-en-async-rs" }
    fn familia(&self) -> Familia { Familia::Rust }
    fn descripcion(&self) -> &'static str { "Bloqueo del ejecutor dentro de una función async" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let (Some(bloqueo), Some(es_async)) = (BLOQUEO.as_ref(), HAY_ASYNC.as_ref()) else { return Vec::new() };
        if !es_async.is_match(&vista.codigo) { return Vec::new(); }
        let e = vista.estructura(ruta);
        vista.codigo.split('\n').enumerate()
            .filter(|(i, l)| {
                let ln = i + 1;
                if apoyo::es_definicion_de_patron(l) { return false; }
                !e.en_test(ln)
                    && bloqueo.is_match(l)
                    && !l.contains("spawn_blocking")
                    && !apoyo::suprimida(ruta, vista, self.nombre(), ln)
            })
            .map(|(i, _)| Hallazgo::nuevo(self.nombre(), ruta, i + 1,
                "bloquea el hilo del ejecutor; usa `.await` o `spawn_blocking`"))
            .collect()
    }
}
