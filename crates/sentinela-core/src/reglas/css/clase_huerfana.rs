/*! `css-clase-huerfana`: una clase definida en CSS que ningún código usa.

[por que el árbol entero] La clase se define en un CSS y se usa en otro archivo (un componente,
una constante que transporta nombres). Con un archivo suelto no se puede decidir.

[por que el tope de 2 caracteres] Una clase de uno o dos caracteres (`a`, `up`) coincide con
palabras de cualquier texto y produciría falsos positivos en serie; por debajo del mínimo no se
reclama (es el mismo `minClassLength: 3` de VarSense).

[por que exige CSS propio] En un proyecto Tailwind las clases se generan en el build y el CSS no
trae selectores: la lista de definidas sería minúscula y todo parecería usado. Si el proyecto no
tiene ninguna regla de clase propia, la regla calla entera.

[por que `setProperty` no cuenta aquí] Un token es una variable, no una clase: el índice de usos
de clase no lo mira y esta regla tampoco debe. */

use std::collections::BTreeSet;

use crate::hallazgo::Hallazgo;
use crate::reglas::css::indice::Indice;

/// Longitud mínima de una clase para reclamarla; por debajo, cualquier palabra la activa.
pub const MINIMO: usize = 3;

pub fn hallazgos(indice: &Indice) -> Vec<Hallazgo> {
    // Sin ninguna clase definida no hay hoja propia: un proyecto Tailwind o vacío.
    if indice.clases.is_empty() { return Vec::new(); }
    let usadas: BTreeSet<&str> = indice.usadas.iter().map(String::as_str).collect();
    indice.clases.iter()
        .filter(|c| c.nombre.chars().count() >= MINIMO)
        .filter(|c| !usadas.contains(c.nombre.as_str()))
        .filter(|c| !indice.suprimida(&c.ruta, "css-clase-huerfana", c.linea))
        .map(|c| Hallazgo::nuevo("css-clase-huerfana", &c.ruta, c.linea,
            format!("la clase `{}` no la usa ningún archivo", c.nombre)))
        .collect()
}
