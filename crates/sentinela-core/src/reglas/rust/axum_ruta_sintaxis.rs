/*! `axum-ruta-sintaxis-rs`: parámetros de ruta con la sintaxis del otro axum.

[por que existe] `axum` 0.8 cambió `/:id` por `/{id}` (`matchit` 0.8). Una ruta con la sintaxis
vieja en un axum nuevo no falla al compilar: paniquea al montar el router, en producción. Se
detecta la sintaxis invertida y la pareja `*rest`/`{*rest}`. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static RUTA: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r#"\.route\s*\(\s*"([^"]+)""#));
static DOS_PUNTOS: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r#"/:[a-zA-Z_]"#));
static LLAVE: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r#"\{[a-zA-Z_][a-zA-Z0-9_]*\}"#));

pub struct AxumRutaSintaxis;

impl Regla for AxumRutaSintaxis {
    fn nombre(&self) -> &'static str { "axum-ruta-sintaxis-rs" }
    fn familia(&self) -> Familia { Familia::Rust }
    fn descripcion(&self) -> &'static str { "Rutas con parámetros mezclando `:id` y `{id}`" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let (Some(patron), Some(dos_puntos), Some(llave)) = (RUTA.as_ref(), DOS_PUNTOS.as_ref(), LLAVE.as_ref())
        else { return Vec::new() };
        let e = vista.estructura(ruta);
        let mut salida = Vec::new();
        for (i, linea) in vista.con_cadenas.split('\n').enumerate() {
            let ln = i + 1;
            if e.en_test(ln) || apoyo::suprimida(ruta, vista, self.nombre(), ln) { continue; }
            let Some(c) = patron.captures(linea) else { continue };
            let camino = c.get(1).map(|m| m.as_str()).unwrap_or("");
            let vieja = dos_puntos.is_match(camino);
            let nueva = llave.is_match(camino);
            // En `axum` 0.8 solo existe `{id}`: una ruta `:id` paniquea al montar el router, y
            // `{*rest}` sin llave también. `{id}` bien escrito no es un hallazgo.
            let comodin_suelto = camino.contains("*rest") && !camino.contains("{*rest}");
            if vieja || comodin_suelto {
                salida.push(Hallazgo::nuevo(self.nombre(), ruta, ln, format!("`{camino}` {}", motivo(vieja, nueva))));
            }
        }
        salida
    }
}

/// Motivo del hallazgo según qué sintaxis se mezcló.
fn motivo(vieja: bool, nueva: bool) -> &'static str {
    if vieja && nueva { return "mezcla `:id` y `{id}`; usa una sola sintaxis"; }
    if vieja { return "`:id` es la sintaxis de axum 0.7; en 0.8 es `{id}` y esto paniquea al montar"; }
    "`*rest` sin llave; en axum 0.8 es `{*rest}`"
}
