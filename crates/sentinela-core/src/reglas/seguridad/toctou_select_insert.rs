/*! `toctou-select-insert`: comprobar con un `SELECT` y escribir con un `INSERT`/`UPDATE`.

[por que mide la distancia] Es el clásico «si no existe, insértalo» entre dos peticiones: dos
clientes ven «no existe» a la vez y uno de los dos inserta el duplicado. Cerca de 10 líneas es
donde cabe el patrón sin que sea otra función. `ON CONFLICT` / `INSERT OR IGNORE` no cuentan:
hacen que la base resuelva la carrera. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static LECTURA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(?i)\bselect\b[^;]*\bwhere\b")
});
static ESCRITURA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(?i)\b(insert\s+into|update\s+\w+\s+set)\b")
});
static SEGURO: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(?i)(on\s+conflict|insert\s+or\s+(ignore|replace)|unique)")
});

pub struct ToctouSelectInsert;

impl Regla for ToctouSelectInsert {
    fn nombre(&self) -> &'static str { "toctou-select-insert" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "`SELECT` de comprobación seguido de `INSERT`/`UPDATE` sin conflicto" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let (Some(lectura), Some(escritura), Some(seguro)) = (LECTURA.as_ref(), ESCRITURA.as_ref(), SEGURO.as_ref())
        else { return Vec::new() };
        let e = vista.estructura(ruta);
        let mut salida = Vec::new();
        let mut ultima_lectura: Option<usize> = None;
        for (i, linea) in vista.con_cadenas.split('\n').enumerate() {
            let ln = i + 1;
            // Una regla que busca SQL ve su propio patrón: eso no es una consulta.
            if lectura.is_match(linea) && !apoyo::en_literal_de_patron(linea, lectura.find(linea).map_or(0, |m| m.start())) {
                ultima_lectura = Some(ln);
            }
            let Some(lect) = ultima_lectura else { continue };
            if !escritura.is_match(linea) || ln.saturating_sub(lect) > 10
                || apoyo::en_literal_de_patron(linea, escritura.find(linea).map_or(0, |m| m.start()))
            {
                continue;
            }
            if seguro.is_match(linea) || e.en_test(ln) || apoyo::suprimida(ruta, vista, self.nombre(), ln) {
                continue;
            }
            salida.push(Hallazgo::nuevo(self.nombre(), ruta, ln,
                format!("comprobación en {lect} y escritura aquí: dos peticiones pueden crear el duplicado")));
            ultima_lectura = None;
        }
        salida
    }
}
