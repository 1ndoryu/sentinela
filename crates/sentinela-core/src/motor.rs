/*! Motor: descubre, pre-procesa y analiza en paralelo con `rayon`.

[por que `rayon` por archivo] Cada archivo es independiente: el pre-procesado y las ~30 reglas de
un archivo no comparten estado. Paralelizar por archivo reparte mejor que por regla (una `Vista`
se calcula una vez) y el resultado se ordena al final para que dos pasadas coincidan.

Un archivo que no se puede leer no se calla: va a `avisos` y el llamador decide si es fatal. */

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use rayon::prelude::*;

use crate::descubrir::{self, Descubierto};
use crate::excepciones;
use crate::hallazgo::{self, Hallazgo};
use crate::lenguaje::Lenguaje;
use crate::reglas;
use crate::vista::Vista;

/// Más allá de este tamaño no se analiza: un bundle pegado en `src/` no es código a revisar.
pub const TAMANO_MAXIMO: u64 = 2 * 1024 * 1024;

/// Por debajo de esto, repetir un helper de tres líneas es más legible que importarlo.
pub const LINEAS_PARA_DUPLICADO: u32 = 20;

#[derive(Default)]
pub struct Resultado {
    pub hallazgos: Vec<Hallazgo>,
    pub avisos: Vec<String>,
    /// `rs=… ts=… js=… css=…`; siempre se imprime.
    pub escaneados: String,
    pub archivos: u64,
    pub bytes: u64,
    /// Cuerpos de función de 20+ líneas, para las reglas que miran el árbol entero.
    cuerpos: Vec<(String, usize, String)>,
    /// Hallazgos callados por `sentinela.toml`; se informan para que la deuda sea visible.
    pub callados: usize,
    /// Parte de cada archivo para el índice CSS; se funde al final, cuando ya hay árbol entero.
    pub indice: reglas::css::indice::Indice,
}

/// Analiza los archivos indicados (o todo lo que hay bajo `raiz`).
pub fn correr(raiz: &Path, archivos: Vec<Descubierto>) -> Resultado {
    let rutas: Vec<String> = archivos.iter().map(|a| a.ruta.clone()).collect();
    let avisos = std::sync::Mutex::new(Vec::new());
    let bytes = AtomicU64::new(0);

    let mut resultado: Resultado = archivos
        .par_iter()
        .map(|archivo| analizar_uno(raiz, archivo, &avisos, &bytes))
        .reduce(Resultado::default, fusionar);

    // El índice CSS sale de la misma lectura paralela: fundirlo aquí evita releer el árbol.
    resultado.hallazgos.extend(reglas::css(&resultado.indice));
    resultado.hallazgos.extend(reglas::agregadas(raiz, &rutas));
    let cuerpos: Vec<reglas::universal::codigo_duplicado::Cuerpo<'_>> = resultado
        .cuerpos
        .iter()
        .map(|(ruta, linea, texto)| reglas::universal::codigo_duplicado::Cuerpo {
            ruta: ruta.as_str(),
            linea: *linea,
            texto: texto.as_str(),
        })
        .collect();
    resultado.hallazgos.extend(reglas::universal::codigo_duplicado::hallazgos(&cuerpos));

    // Las excepciones con motivo se aplican después de agregar: un archivo callado por
    // `sentinela.toml` tampoco cuenta como copia duplicada frente a otro.
    let excepciones = excepciones::Excepciones::cargar(raiz);
    resultado.avisos.extend(excepciones.avisos.iter().cloned());
    resultado.callados = excepciones.aplicar(&mut resultado.hallazgos);
    hallazgo::ordenar(&mut resultado.hallazgos);
    resultado.avisos = avisos.into_inner().unwrap_or_default();
    resultado.bytes = bytes.load(Ordering::Relaxed);
    resultado.escaneados = formato_escaneados(&rutas);
    resultado
}

fn analizar_uno(raiz: &Path, archivo: &Descubierto, avisos: &std::sync::Mutex<Vec<String>>, bytes: &AtomicU64) -> Resultado {
    let _ = raiz;
    let mut r = Resultado::default();
    if archivo.bytes > TAMANO_MAXIMO {
        if let Ok(mut a) = avisos.lock() {
            a.push(format!("{}: {} MiB, se salta (tope 2 MiB)", archivo.ruta, archivo.bytes / (1024 * 1024)));
        }
        return r;
    }
    let texto = match std::fs::read_to_string(&archivo.absoluta) {
        Ok(t) => t,
        Err(e) => {
            if let Ok(mut a) = avisos.lock() {
                a.push(format!("{}: no se pudo leer: {e}", archivo.ruta));
            }
            return r;
        }
    };
    bytes.fetch_add(texto.len() as u64, Ordering::Relaxed);
    let vista = Vista::nueva(Lenguaje::de(&archivo.absoluta), texto);
    let estructura = vista.estructura(&archivo.ruta);
    r.indice.sumar(&archivo.ruta, &vista);
    for f in &estructura.funciones {
        if f.lineas < LINEAS_PARA_DUPLICADO || estructura.en_test(f.linea) { continue; }
        let cuerpo = cuerpo_de(&vista, f);
        r.cuerpos.push((archivo.ruta.clone(), f.linea, cuerpo));
    }
    for regla in reglas::TODAS {
        if regla.aplica(&vista) {
            r.hallazgos.extend(regla.analizar(&archivo.ruta, &vista));
        }
    }
    r.archivos = 1;
    r
}

/// Texto del cuerpo de una función, sin comentarios (la vista `codigo` ya los tiene en blanco).
fn cuerpo_de(vista: &Vista, f: &crate::estructura::Funcion) -> String {
    let lineas: Vec<&str> = vista.codigo.split('\n').collect();
    let desde = f.linea.saturating_sub(1);
    let hasta = desde + f.lineas as usize;
    lineas.get(desde..hasta).map_or_else(String::new, |t| t.join("\n"))
}

fn fusionar(mut a: Resultado, b: Resultado) -> Resultado {
    a.hallazgos.extend(b.hallazgos);
    a.cuerpos.extend(b.cuerpos);
    a.indice.absorber(b.indice);
    a.archivos += b.archivos;
    a
}

/// `escaneados: rs=3 ts=10 js=2 css=1`, sumando por extensión de todo lo analizado.
pub fn formato_escaneados(rutas: &[String]) -> String {
    let mut rs = 0;
    let mut ts = 0;
    let mut js = 0;
    let mut css = 0;
    for ruta in rutas {
        // La ruta ya es relativa y trae su extensión: no se compone ningún camino.
        match Lenguaje::de(std::path::Path::new(ruta)) {
            Lenguaje::Rust => rs += 1,
            Lenguaje::Ts => ts += 1,
            Lenguaje::Js => js += 1,
            Lenguaje::Css => css += 1,
            _ => {}
        }
    }
    format!("escaneados: rs={rs} ts={ts} js={js} css={css}")
}

/// Punto de entrada de una pasada completa sobre `raiz`.
pub fn analizar_arbol(raiz: &Path) -> Resultado {
    correr(raiz, descubrir::descubrir(raiz))
}
