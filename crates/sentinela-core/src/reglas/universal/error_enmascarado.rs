/*! `error-enmascarado`: un `catch` que responde como si hubiera ido bien.

[por que importa más que el vacío] El vacío deja seguir el error; éste lo convierte en un dato
plausible (`return []`, `return null`, `return true`) y el fallo se descubre en producción. No se
marca `throw`, `return { error }` ni `return Promise.reject`: ésos sí declaran el fallo. */

use std::sync::LazyLock;

use regex::Regex;

use crate::estructura::Estructura;
use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

/// `return` inmediato con un literal de éxito dentro del cuerpo del `catch`.
static EXITO: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"\breturn\s+(true|false|\[\]|null|undefined|0)\s*;?")
});

pub struct ErrorEnmascarado;

impl Regla for ErrorEnmascarado {
    fn nombre(&self) -> &'static str { "error-enmascarado" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "`catch` que devuelve un valor de éxito" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let Some(exito) = EXITO.as_ref() else { return Vec::new() };
        let e = vista.estructura(ruta);
        let lineas: Vec<&str> = vista.codigo.split('\n').collect();
        let mut salida = Vec::new();
        let mut estado = Estado::default();
        for (i, linea) in lineas.iter().enumerate() {
            let reportable = |l: &str, ln: usize| es_exito_reportable(ruta, vista, e, exito, l, ln);
            if let Avance::Reportar { linea_catch } = estado.avanzar(linea, i, reportable) {
                salida.push(Hallazgo::nuevo(self.nombre(), ruta, i + 1,
                    format!("el `catch` de la línea {linea_catch} responde como si no hubiera fallado")));
            }
        }
        salida
    }
}

/// Dónde está el recorrido: dentro de un `catch` o fuera, y en qué nivel de llaves.
#[derive(Default)]
struct Estado {
    /// Línea del `catch` abierto, mientras se recorre su cuerpo.
    dentro_desde: Option<usize>,
    nivel: i32,
}

enum Avance {
    Nada,
    /// El `catch` de esa línea respondió como un éxito en la línea actual.
    Reportar { linea_catch: usize },
}

impl Estado {
    /// Avanza una línea del archivo; `reportable` decide si el éxito de esa línea se reporta.
    fn avanzar(&mut self, linea: &str, i: usize, reportable: impl Fn(&str, usize) -> bool) -> Avance {
        if let Some(ini) = self.dentro_desde {
            if !reportable(linea, i + 1) {
                // Sigue dentro: se cuenta el nivel y se sale cuando el bloque cierra.
                self.nivel += llaves(linea);
                if self.nivel <= 0 { self.dentro_desde = None; }
                return Avance::Nada;
            }
            self.dentro_desde = None;
            return Avance::Reportar { linea_catch: ini };
        }
        if let Some((nivel, dentro)) = apertura_de_catch(linea, i) {
            self.nivel = nivel;
            self.dentro_desde = dentro;
        }
        Avance::Nada
    }
}

fn llaves(linea: &str) -> i32 {
    linea.matches('{').count() as i32 - linea.matches('}').count() as i32
}

/// ¿La línea de dentro del `catch` devuelve el éxito y esa línea se reporta?
fn es_exito_reportable(
    ruta: &str, vista: &Vista, e: &Estructura, exito: &Regex, linea: &str, ln: usize,
) -> bool {
    exito.is_match(linea)
        && !e.en_test(ln)
        && !apoyo::suprimida(ruta, vista, "error-enmascarado", ln)
}

/// Si la línea abre un `catch`, su nivel de llaves de partida y la línea del cuerpo, si sigue.
fn apertura_de_catch(linea: &str, i: usize) -> Option<(i32, Option<usize>)> {
    let cola = linea.get(linea.find("catch")?..).unwrap_or("");
    let abre = cola.find('{')?;
    let resto = cola.get(abre + 1..).unwrap_or("");
    let nivel = 1 + resto.matches('{').count() as i32 - resto.matches('}').count() as i32;
    Some((nivel, (nivel > 0).then_some(i + 1)))
}
