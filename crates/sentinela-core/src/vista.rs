/*! Vista léxica de un archivo: el texto original y dos copias enmascaradas del mismo tamaño.

[por que dos copias] Las reglas que buscan código (llaves, firmas, anidación) necesitan que un
`{` dentro de una cadena no cuente; las que buscan datos (SQL, comandos, secretos) necesitan ver
el contenido de las cadenas. Ambas copias conservan los desplazamientos de bytes, así que un
acierto se traduce a `archivo:línea` sin recalcular nada.

Un solo pase por archivo: `O(n)` en lugar de una regex por regla sobre el texto entero. */

use std::sync::OnceLock;

use crate::estructura::Estructura;
use crate::lenguaje::Lenguaje;

#[derive(Debug)]
pub struct Vista {
    pub lenguaje: Lenguaje,
    /// Texto tal cual: lo que se lee al mostrar un hallazgo.
    pub original: String,
    /// Comentarios en blanco, cadenas intactas.
    pub con_cadenas: String,
    /// Comentarios y contenido de cadenas en blanco (las comillas se conservan).
    pub codigo: String,
    /// Desplazamiento donde empieza cada línea (la primera es 0).
    pub inicio_lineas: Vec<usize>,
    /// Estructura calculada una vez: varias reglas la necesitan y sería un recorrido por regla.
    estructura: OnceLock<Estructura>,
}

impl Vista {
    pub fn nueva(lenguaje: Lenguaje, original: String) -> Self {
        let (con_cadenas, codigo) = enmascarar(lenguaje, &original);
        let inicio_lineas = inicio_lineas(&original);
        Self { lenguaje, original, con_cadenas, codigo, inicio_lineas, estructura: OnceLock::new() }
    }

    /// Funciones, profundidad y tramos de prueba del archivo, calculados la primera vez.
    pub fn estructura(&self, ruta: &str) -> &Estructura {
        self.estructura.get_or_init(|| crate::estructura::analizar(ruta, self))
    }

    /// Línea (1-based) de un desplazamiento de bytes.
    pub fn linea_de(&self, offset: usize) -> usize {
        match self.inicio_lineas.binary_search(&offset) {
            Ok(i) => i + 1,
            Err(i) => i,
        }
    }

    pub fn texto_linea(&self, linea: usize) -> &str {
        let ini = self.inicio_lineas.get(linea.saturating_sub(1)).copied().unwrap_or(self.original.len());
        let fin = self.inicio_lineas.get(linea).copied().unwrap_or(self.original.len());
        self.original.get(ini..fin).unwrap_or("")
    }
}

fn inicio_lineas(texto: &str) -> Vec<usize> {
    let mut v = vec![0];
    v.extend(texto.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(i, _)| i + 1));
    v
}

/// Enmascara comentarios (y, en la segunda copia, también el interior de las cadenas).
fn enmascarar(lenguaje: Lenguaje, texto: &str) -> (String, String) {
    let mut con = texto.as_bytes().to_vec();
    let mut cod = texto.as_bytes().to_vec();
    let b = texto.as_bytes();
    let mut i = 0;

    // `blanquear` respeta los saltos de línea para no mover la numeración.
    let blanquear = |dst: &mut Vec<u8>, desde: usize, hasta: usize| {
        for c in dst.iter_mut().take(hasta).skip(desde) {
            if *c != b'\n' && *c != b'\r' { *c = b' '; }
        }
    };

    while i < b.len() {
        let c = b[i];
        // Comentario de línea: `#` en shell (y solo en el shell, donde `#` no es operador).
        if lenguaje.comentario_linea() == Some(b'#') && c == b'#' {
            let fin = b[i..].iter().position(|x| *x == b'\n').map_or(b.len(), |p| i + p);
            blanquear(&mut con, i, fin);
            blanquear(&mut cod, i, fin);
            i = fin;
            continue;
        }
        // Comentario de línea.
        if lenguaje.comentario_linea() == Some(b'/') && c == b'/' && b.get(i + 1) == Some(&b'/') {
            let fin = b[i..].iter().position(|x| *x == b'\n').map_or(b.len(), |p| i + p);
            blanquear(&mut con, i, fin);
            blanquear(&mut cod, i, fin);
            i = fin;
            continue;
        }
        // Comentario de bloque (todos los lenguajes del motor menos el shell, donde `/*` es glob).
        if lenguaje != Lenguaje::Sh && c == b'/' && b.get(i + 1) == Some(&b'*') {
            let fin = b[i + 2..].windows(2).position(|w| w == b"*/").map_or(b.len(), |p| i + 2 + p + 2);
            blanquear(&mut con, i, fin);
            blanquear(&mut cod, i, fin);
            i = fin;
            continue;
        }
        // Cadena: se conserva en `con` y se vacía en `cod`.
        if c == b'"' || c == b'\'' || (c == b'`' && matches!(lenguaje, Lenguaje::Ts | Lenguaje::Js)) {
            let fin = fin_de_cadena(b, i, c, lenguaje);
            blanquear(&mut cod, i + 1, fin.saturating_sub(1));
            i = fin;
            continue;
        }
        i += 1;
    }
    (a_texto(con), a_texto(cod))
}

/// Devuelve el desplazamiento posterior a la comilla de cierre (o el final del archivo).
fn fin_de_cadena(b: &[u8], ini: usize, comilla: u8, lenguaje: Lenguaje) -> usize {
    let mut i = ini + 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            c if c == comilla => return i + 1,
            // Una cadena sin cerrar muere en el salto de línea salvo en la plantilla de TS.
            b'\n' if comilla != b'`' || !matches!(lenguaje, Lenguaje::Ts | Lenguaje::Js) => return i,
            _ => i += 1,
        }
    }
    b.len()
}

fn a_texto(v: Vec<u8>) -> String { String::from_utf8_lossy(&v).into_owned() }

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_comentarios_no_alcanzan_a_las_cadenas() {
        let v = Vista::nueva(Lenguaje::Ts, "const a = \"// no es comentario\"; // sí\n".into());
        assert!(v.codigo.contains("const a"));
        assert_eq!(v.linea_de(10), 1);
    }

    #[test]
    fn la_plantilla_de_ts_cruza_lineas() {
        let v = Vista::nueva(Lenguaje::Ts, "const a = `x\n// dentro`; y\n".into());
        assert!(v.codigo.contains("y"), "el comentario de la plantilla debe seguir siendo cadena");
    }
}
