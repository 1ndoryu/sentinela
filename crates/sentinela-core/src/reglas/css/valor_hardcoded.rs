/*! `css-valor-hardcoded`: color o tamaño literal donde el proyecto ya tiene tokens.

[por que solo con tokens] Sin un sistema de tokens, un `#fff` es el único camino y marcarlo sería
castigar a todo proyecto pequeño. La regla solo tiene sentido cuando existe contra qué comparar,
y esa condición la da el árbol entero, no el archivo.

[por que solo estas propiedades] `color`, `background`/`background-color`, `border-color` y
`font-size` son las que un token de diseño define; el resto (`gap`, `padding`) tiene escalas
propias que no siempre se tokenizan.

[por que `allowedValues`] Hay valores que no son un color ni una medida elegida: `transparent`,
`inherit`, `currentColor`, `100%`, `0`… Marcarlos como deuda obligaría a inventar un token para
«ninguno». La lista copia la de VarSense para que el corte no cambie el veredicto. */

use std::collections::BTreeSet;

use crate::hallazgo::Hallazgo;
use crate::reglas::css::indice::Indice;

/// Propiedades cuyo valor debería venir de un token cuando el proyecto tiene tokens.
const PROPIEDADES: &[&str] = &["color", "background", "background-color", "border-color", "font-size"];

/// Valores que no representan una decisión de diseño y no se marcan.
const PERMITIDOS: &[&str] = &[
    "0", "auto", "inherit", "initial", "unset", "none", "100%", "50%", "transparent", "currentcolor",
];

pub fn hallazgos(indice: &Indice) -> Vec<Hallazgo> {
    if !indice.hay_tokens() { return Vec::new(); }
    let permitidos: BTreeSet<&str> = PERMITIDOS.iter().copied().collect();
    indice.valores.iter()
        .filter(|v| PROPIEDADES.contains(&v.propiedad.as_str()))
        .filter(|v| !es_permitido(&v.valor, &permitidos))
        .filter(|v| !indice.suprimida(&v.ruta, "css-valor-hardcoded", v.linea))
        .map(|v| Hallazgo::nuevo("css-valor-hardcoded", &v.ruta, v.linea,
            format!("`{}: {}` literal; el proyecto tiene tokens", v.propiedad, v.valor)))
        .collect()
}

/// ¿El valor ya usa un token, es una palabra clave neutra o está en la lista blanca?
fn es_permitido(valor: &str, permitidos: &BTreeSet<&str>) -> bool {
    valor.starts_with("var(")
        || valor.contains("var(")
        || permitidos.contains(valor)
        || valor.split_whitespace().all(|t| permitidos.contains(t))
}
