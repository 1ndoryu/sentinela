/*! `block-en-async-rs`: bloqueo del hilo del ejecutor dentro de una función async.

[por que] `block_on` o `thread::sleep` detienen todas las tareas de ese hilo, no solo la que
duerme. Si de verdad hace falta, `spawn_blocking` lo declara y esta regla lo respeta. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static BLOQUEO: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(\bblock_on\s*\(|std::thread::sleep\s*\(|\bthread::sleep\s*\()")
});
static HAY_ASYNC: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"\basync\s+(fn|move|block)\b")
});

/// Marca cada línea que está dentro de una función o bloque `async` (por llaves de `codigo`).
///
/// [por que por tramo] Antes bastaba con que el archivo tuviera un `async` en cualquier parte:
/// un `std::thread::sleep` en un hilo propio del mismo archivo se marcaba aunque no tocara el
/// ejecutor. Las llaves se cuentan sobre `codigo`, donde las cadenas ya están en blanco.
fn lineas_en_async(codigo: &str, es_async: &Regex) -> Vec<bool> {
    let mut res = Vec::new();
    let mut pila: Vec<bool> = Vec::new();
    let mut pendiente = false;
    let mut profundidad = 0usize;
    for linea in codigo.split('\n') {
        if es_async.is_match(linea) { pendiente = true; }
        let marca = profundidad > 0 || pendiente;
        for ch in linea.chars() {
            match ch {
                '{' => abrir_llave(&mut pila, &mut pendiente, &mut profundidad),
                '}' => cerrar_llave(&mut pila, &mut profundidad),
                _ => {}
            }
        }
        res.push(marca);
    }
    res
}

fn abrir_llave(pila: &mut Vec<bool>, pendiente: &mut bool, profundidad: &mut usize) {
    pila.push(*pendiente);
    if *pendiente {
        *profundidad += 1;
        *pendiente = false;
    }
}

fn cerrar_llave(pila: &mut Vec<bool>, profundidad: &mut usize) {
    if let Some(async_block) = pila.pop() {
        if async_block { *profundidad = profundidad.saturating_sub(1); }
    }
}


/// SG-123: lineas dentro de un bloque `spawn_blocking(...)` (por llaves, como el async).
/// Antes solo se eximia la linea que llevaba el nombre y el cuerpo multilinea disparaba.
fn lineas_en_spawn_blocking(codigo: &str) -> Vec<bool> {
    let mut res = Vec::new();
    let mut pila: Vec<bool> = Vec::new();
    let mut pendiente = false;
    let mut dentro = 0usize;
    for linea in codigo.split('\n') {
        if linea.contains("spawn_blocking") { pendiente = true; }
        let marca = dentro > 0 || pendiente;
        for ch in linea.chars() {
            match ch {
                '{' => { pila.push(pendiente); if pendiente { dentro += 1; pendiente = false; } }
                '}' => if let Some(abierto) = pila.pop() { if abierto { dentro = dentro.saturating_sub(1); } },
                _ => {}
            }
        }
        res.push(marca);
    }
    res
}

pub struct BlockEnAsync;

impl Regla for BlockEnAsync {
    fn nombre(&self) -> &'static str { "block-en-async-rs" }
    fn familia(&self) -> Familia { Familia::Rust }
    fn descripcion(&self) -> &'static str { "Bloqueo del ejecutor dentro de una función async" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let (Some(bloqueo), Some(es_async)) = (BLOQUEO.as_ref(), HAY_ASYNC.as_ref()) else { return Vec::new() };
        if !es_async.is_match(&vista.codigo) { return Vec::new(); }
        let e = vista.estructura(ruta);
        let dentro_async = lineas_en_async(&vista.codigo, es_async);
        let en_spawn = lineas_en_spawn_blocking(&vista.codigo);
        vista.codigo.split('\n').enumerate()
            .filter(|(i, l)| {
                let ln = i + 1;
                if apoyo::es_definicion_de_patron(l) { return false; }
                !e.en_test(ln)
                    && dentro_async.get(*i).copied().unwrap_or(false)
                    && bloqueo.is_match(l)
                    && !en_spawn.get(*i).copied().unwrap_or(false)
                    && !apoyo::suprimida(ruta, vista, self.nombre(), ln)
            })
            .map(|(i, _)| Hallazgo::nuevo(self.nombre(), ruta, i + 1,
                "bloquea el hilo del ejecutor; usa `.await` o `spawn_blocking`"))
            .collect()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::lenguaje::Lenguaje;

    #[test]
    fn el_hilo_propio_no_se_confunde_con_el_ejecutor() {
        let fuente = "fn hilo() {\n    std::thread::sleep(d);\n}\n\npub fn lanzar() {\n    tokio::spawn(async move {\n        let _ = 1;\n    });\n}\n";
        let vista = Vista::nueva(Lenguaje::Rust, fuente.to_owned());
        assert!(BlockEnAsync.analizar("a.rs", &vista).is_empty());
    }

    /// SG-123: el cuerpo multilinea de un spawn_blocking queda exento entero, no solo su primera linea.
    #[test]
    fn sg123_spawn_blocking_multilinea_queda_exento() {
        let fuente = "async fn tarea() {\n    tokio::task::spawn_blocking(|| {\n        std::thread::sleep(d);\n    }).await;\n}\n";
        let vista = Vista::nueva(Lenguaje::Rust, fuente.to_owned());
        assert!(BlockEnAsync.analizar("a.rs", &vista).is_empty(), "el sleep va en un hilo declarado");
    }

    #[test]
    fn el_sleep_en_async_si_se_marca() {
        let fuente = "async fn tarea() {\n    std::thread::sleep(d);\n}\n";
        let vista = Vista::nueva(Lenguaje::Rust, fuente.to_owned());
        let hallazgos = BlockEnAsync.analizar("a.rs", &vista);
        assert_eq!(hallazgos.len(), 1, "{hallazgos:?}");
        assert_eq!(hallazgos[0].linea, 2);
    }
}
