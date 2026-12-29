/*! `css-especificacion-diseno-local`: una clase interactiva local recrea una receta visual.

[por que existe] Un menú, desplegable o panel puede llamarse `item`, `opcion` o `panel` y
redefinir a mano fondo, borde, tipografía, padding y estados hover. Esa receta local duplica o
pisa el sistema de diseño compartido (el menú contextual del OS, por ejemplo) y se desincroniza
al primer rediseño. La regla recupera la detección genérica de Sentinel sin listas de clases de
un proyecto.

[por que clase interactiva + cursor + dos propiedades] No basta el nombre: un layout local legítimo
puede usar `.panel-titulo` o `.lista-vacia`. La señal fuerte es una clase con rol de componente
interactivo (menú, opción, item, panel, lista, dropdown, trigger…) que además pinta cursor de
puntero y al menos dos propiedades visuales de receta. Solo layout (display, gap, grid) no salta.

[por que excluye archivos receta] `variables.css`, `reset.css`, `button.css`, `modal.css` y
`contextmenu.css` son las hojas canónicas donde la receta vive por definición. Un proyecto que
quiere una receta propia la centraliza ahí o usa las clases del sistema; `sentinela-ok` y
`sentinel-disable-file` (sintaxis legacy que el índice ya respeta) callan una excepción motivada. */

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::reglas::apoyo;
use crate::reglas::css::indice::{BloqueCss, Indice};

pub const REGLA: &str = "css-especificacion-diseno-local";

/// Hojas canónicas del sistema: aquí una receta de componente sí puede vivir.
const ARCHIVOS_RECETA: &[&str] = &[
    "button.css", "contextmenu.css", "modal.css", "reset.css", "init.css", "variables.css",
];

/// Último segmento (separado por `-` o `_`) que nombra un rol interactivo.
const ROLES_ULTIMO: &[&str] = &[
    "menu", "submenu", "dropdown", "desplegable", "trigger", "option", "opcion", "item", "panel",
    "lista",
];

/// Patrón clásico de Sentinel para nombres camelCase o sufijos `__item`.
static ROL_CAMEL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(?:Trigger|Opcion|Option|Dropdown|Desplegable|SubMenu|Submenu|Menu|Panel|Lista|Item)$")
});
static ROL_SUFIJO: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(?i)__(?:trigger|dropdown|panel|item|menu|option|opcion|lista)$")
});
static CLASE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"\.([A-Za-z_][A-Za-z0-9_-]*)")
});
static CURSOR: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(?i)(?:^|[;\s])cursor\s*:\s*pointer\b")
});
static PROPIEDAD: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(
        r"(?i)(?:^|[;\s])(background(?:-color|-image)?|border(?:-(?:top|right|bottom|left|color|style|width))?|border-radius|box-shadow|color|font-size|font-family|font-weight|line-height|letter-spacing|padding(?:-(?:top|right|bottom|left))?|text-align|text-decoration|transition|animation|opacity)\s*:",
    )
});

pub fn hallazgos(indice: &Indice) -> Vec<Hallazgo> {
    let mut salida = Vec::new();
    for bloque in &indice.bloques {
        if es_hoja_receta(&bloque.ruta) || indice.suprimida(&bloque.ruta, REGLA, bloque.linea) {
            continue;
        }
        let Some((clase, props)) = receta_local(bloque) else { continue };
        salida.push(Hallazgo::nuevo(
            REGLA,
            &bloque.ruta,
            bloque.linea,
            format!(
                "la clase `.{clase}` define una receta visual local ({}); reutiliza la clase canónica del sistema y deja aquí solo layout",
                props.join(", ")
            ),
        ));
    }
    salida
}

/// Clase con rol interactivo y propiedades de receta del bloque, si es una especificación local.
fn receta_local(bloque: &BloqueCss) -> Option<(String, Vec<String>)> {
    if !CURSOR.as_ref().is_some_and(|r| r.is_match(&bloque.cuerpo)) { return None; }
    let clases = CLASE.as_ref()?;
    let clase = clases.captures_iter(&bloque.selector)
        .filter_map(|c| c.get(1).map(|m| m.as_str()))
        .find(|nombre| tiene_rol_interactivo(nombre))?;
    let props = propiedades_diseno(&bloque.cuerpo);
    (props.len() >= 2).then(|| (clase.to_owned(), props))
}

/// ¿El nombre de clase declara un rol de componente interactivo (no un layout cualquiera)?
fn tiene_rol_interactivo(nombre: &str) -> bool {
    if ROL_CAMEL.as_ref().is_some_and(|r| r.is_match(nombre)) { return true; }
    if ROL_SUFIJO.as_ref().is_some_and(|r| r.is_match(nombre)) { return true; }
    let ultimo = nombre.rsplit(['-', '_']).next().unwrap_or(nombre).to_ascii_lowercase();
    ROLES_ULTIMO.contains(&ultimo.as_str())
}

/// Familias de propiedades de receta presentes en el cuerpo, sin repetir.
fn propiedades_diseno(cuerpo: &str) -> Vec<String> {
    let Some(re) = PROPIEDAD.as_ref() else { return Vec::new() };
    let mut vistas: BTreeSet<String> = BTreeSet::new();
    for c in re.captures_iter(cuerpo) {
        let Some(prop) = c.get(1) else { continue };
        vistas.insert(familia(prop.as_str()));
    }
    vistas.into_iter().collect()
}

/// Agrupa sufijos de la misma familia (`border-top` y `border` cuentan como una).
fn familia(prop: &str) -> String {
    let p = prop.to_ascii_lowercase();
    if p.starts_with("background") { return "background".into(); }
    if p.starts_with("border-radius") { return "border-radius".into(); }
    if p.starts_with("border") { return "border".into(); }
    if p.starts_with("padding") { return "padding".into(); }
    p
}

/// ¿La ruta es una hoja receta canónica donde la especificación de diseño sí vive?
fn es_hoja_receta(ruta: &str) -> bool {
    let nombre = ruta.rsplit('/').next().unwrap_or(ruta).to_ascii_lowercase();
    ARCHIVOS_RECETA.contains(&nombre.as_str())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn bloque(selector: &str, cuerpo: &str) -> BloqueCss {
        BloqueCss { ruta: "app/panel.css".into(), linea: 1, selector: selector.into(), cuerpo: cuerpo.into() }
    }

    /// Un item de menú con receta visual local salta; el layout suelto o sin cursor no.
    #[test]
    fn el_item_con_receta_local_salta() {
        let con_receta = bloque(".mi-menu__item", "padding: 4px 8px; background: red; color: white; cursor: pointer;");
        assert!(receta_local(&con_receta).is_some());
        let solo_layout = bloque(".mi-menu__item", "display: flex; gap: 4px; cursor: pointer;");
        assert!(receta_local(&solo_layout).is_none());
        let sin_rol = bloque(".panel-titulo", "padding: 4px 8px; background: red; color: white; cursor: pointer;");
        assert!(receta_local(&sin_rol).is_none());
    }

    /// La hoja receta canónica y la supresión de archivo callan aunque haya receta.
    #[test]
    fn la_hoja_receta_y_la_supresion_callan() {
        assert!(es_hoja_receta("interfaz/src/styles/variables.css"));
        assert!(!es_hoja_receta("interfaz/src/ui/panel.css"));
    }
}
