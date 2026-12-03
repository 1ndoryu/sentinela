/*! `error-enmascarado`: un `catch` que responde como si hubiera ido bien.

[por que importa más que el vacío] El vacío deja seguir el error; éste lo convierte en un dato
plausible (`return []`, `return null`, `return true`) y el fallo se descubre en producción. No se
marca `throw`, `return { error }` ni `return Promise.reject`: ésos sí declaran el fallo. */

use std::sync::LazyLock;

use regex::Regex;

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
        let mut dentro_desde: Option<usize> = None; // línea del `catch` abierto
        let mut nivel = 0i32;
        for (i, linea) in lineas.iter().enumerate() {
            if let Some(ini) = dentro_desde {
                if exito.is_match(linea) && !e.en_test(i + 1) && !apoyo::suprimida(ruta, vista, self.nombre(), i + 1) {
                    salida.push(Hallazgo::nuevo(self.nombre(), ruta, i + 1,
                        format!("el `catch` de la línea {ini} responde como si no hubiera fallado")));
                    dentro_desde = None;
                    continue;
                }
                nivel += linea.matches('{').count() as i32 - linea.matches('}').count() as i32;
                if nivel <= 0 { dentro_desde = None; }
                continue;
            }
            if let Some(p) = linea.find("catch") {
                let cola = linea.get(p..).unwrap_or("");
                if let Some(abre) = cola.find('{') {
                    let resto = cola.get(abre + 1..).unwrap_or("");
                    nivel = 1 + resto.matches('{').count() as i32 - resto.matches('}').count() as i32;
                    if nivel > 0 { dentro_desde = Some(i + 1); }
                }
            }
        }
        salida
    }
}
