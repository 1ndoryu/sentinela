/*! `n-plus-1-query`: una consulta dentro de un bucle.

[por que se mira la ventana] La consulta y el bucle rara vez están en la misma línea. Se abre un
bucle (`for`, `.map`, `.forEach`, `while`) y se cierra con su llave; si dentro aparece una llamada
de consulta, el patrón es N+1 aunque esté partido en varias líneas.

[por que no cuenta `join!`] Una consulta por iteración con `join_all` sigue siendo N consultas;
lo que se evita es el viaje redondo por elemento. La regla solo avisa; el arreglo es del autor. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static BUCLE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"\b(for\s*\(|for\s+[a-zA-Z_].*\bin\b|while\s*\(|\.(map|forEach|filter)\s*\()")
});
static CONSULTA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(?i)(sqlx::query|\.query\(|\.execute\(|\.fetch_one\(|\.fetch_all\(|\bSELECT\b)")
});

pub struct NPlus1Query;

/// Si la línea es una consulta dentro del bucle (y nadie la ha silenciado), su hallazgo.
fn consulta_en_bucle(consulta: &Regex, ruta: &str, vista: &Vista, (linea, ln, ini): (&str, usize, usize)) -> Option<Hallazgo> {
    let e = vista.estructura(ruta);
    if !consulta.is_match(linea) || e.en_test(ln) || apoyo::suprimida(ruta, vista, "n-plus-1-query", ln) {
        return None;
    }
    Some(Hallazgo::nuevo("n-plus-1-query", ruta, ln,
        format!("consulta dentro del bucle de la línea {ini}: N+1 viajes a la base")))
}

impl Regla for NPlus1Query {
    fn nombre(&self) -> &'static str { "n-plus-1-query" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "Consulta a base de datos dentro de un bucle" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let (Some(bucle), Some(consulta)) = (BUCLE.as_ref(), CONSULTA.as_ref()) else { return Vec::new() };
        let mut salida = Vec::new();
        let mut abierto: Option<(usize, i32)> = None;
        for (i, linea) in vista.codigo.split('\n').enumerate() {
            let ln = i + 1;
            if let Some((ini, nivel)) = abierto.as_mut() {
                salida.extend(consulta_en_bucle(consulta, ruta, vista, (linea, ln, *ini)));
                *nivel += linea.matches('{').count() as i32 - linea.matches('}').count() as i32;
                if *nivel <= 0 { abierto = None; }
                continue;
            }
            if bucle.is_match(linea) && linea.contains('{') {
                let nivel = linea.matches('{').count() as i32 - linea.matches('}').count() as i32;
                if nivel > 0 { abierto = Some((ln, nivel)); }
            }
        }
        salida
    }
}
