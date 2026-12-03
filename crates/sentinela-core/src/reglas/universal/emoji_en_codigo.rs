/*! `emoji-en-codigo`: emoji fuera de una cadena.

[por que no se prohíben en cadenas] Un mensaje al usuario con emoji es una decisión de producto;
un emoji en un identificador rompe búsquedas y consolas. Mira `codigo`, donde las cadenas ya están
en blanco. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static EMOJI: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar("[\\x{1F000}-\\x{1FAFF}\\x{2600}-\\x{27BF}\\x{2B00}-\\x{2BFF}]")
});

pub struct EmojiEnCodigo;

impl Regla for EmojiEnCodigo {
    fn nombre(&self) -> &'static str { "emoji-en-codigo" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "Emoji en código o comentario fuera de una cadena" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let Some(emoji) = EMOJI.as_ref() else { return Vec::new() };
        let e = vista.estructura(ruta);
        // [por que `original`] Un emoji dentro de una cadena es decisión de producto; uno en un
        // comentario o en un identificador no se ve, y es el que corrompe consolas y búsquedas.
        // `codigo` borra ambas cosas, así que se mira el original y se descarta la cadena.
        let mut salida = Vec::new();
        let mut desde = 0usize;
        for (i, linea) in vista.original.split('\n').enumerate() {
            let ln = i + 1;
            let ini = desde;
            desde += linea.len() + 1;
            if e.en_test(ln) || apoyo::suprimida(ruta, vista, self.nombre(), ln) { continue; }
            let fuera_de_cadena = emoji.find_iter(linea).any(|m| apoyo::zona(vista, ini + m.start()) != apoyo::Zona::Cadena);
            if fuera_de_cadena {
                salida.push(Hallazgo::nuevo(self.nombre(), ruta, ln, "emoji fuera de una cadena"));
            }
        }
        salida
    }
}
