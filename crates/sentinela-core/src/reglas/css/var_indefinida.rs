/*! `css-var-indefinida`: `var(--x)` donde nada declara `--x`.

[por que siempre error] Un token sin definir no tiene valor de reserva: el navegador descarta la
declaración entera y el estilo desaparece en silencio. No es deuda de estilo, es un bug.

La comprobación es de árbol, no de archivo: el token puede vivir en otro CSS o declararse en
tiempo de ejecución con `setProperty`. Por eso la resuelve el motor una vez, sobre el índice.

[por que un valor de reserva la calla] `var(--x, auto)` no es un bug: el navegador usa `auto` si
nadie declara `--x`, y `--accordion-panel-height` es exactamente eso en el CSS de Radix, que trae
la variable solo mientras el componente está montado. Sin reserva, la declaración desaparece. */

use crate::hallazgo::Hallazgo;
use crate::reglas::css::indice::Indice;

pub fn hallazgos(indice: &Indice) -> Vec<Hallazgo> {
    indice.usos.iter()
        .filter(|uso| !uso.con_reserva)
        .filter(|uso| !indice.declarado(&uso.token))
        .filter(|uso| !indice.suprimida(&uso.ruta, "css-var-indefinida", uso.linea))
        .map(|uso| Hallazgo::nuevo("css-var-indefinida", &uso.ruta, uso.linea,
            format!("`{}` no está declarado en ningún CSS ni por `setProperty`", uso.token)))
        .collect()
}
