/*! `sentinela check`: la puerta de calidad.

[por que la salida es tan corta] La lee un agente, no una persona: 20 líneas accionables en vez
de un reporte de mil. El detalle completo va por `--json`, que es lo que consume el tablero.

Modo estricto por defecto: cualquier hallazgo sale con 1. `--all` exige cero sobre el árbol
completo; sin `--all` se exige cero sobre los archivos de `--touched` (o de la entrada estándar),
que es la deuda heredada que no se toca pero tampoco crece. */

use std::io::BufRead;
use std::path::PathBuf;

use sentinela_core::descubrir;
use sentinela_core::hallazgo::Hallazgo;
use sentinela_core::motor::{self, Resultado};

/// Tope de líneas de hallazgos impresas; el resto se resume.
const MAXIMO_LINEAS: usize = 20;

pub struct Opciones {
    pub todo: bool,
    pub tocados_stdin: bool,
    pub raiz: PathBuf,
    pub json: bool,
    pub rutas: Vec<String>,
}

/// Ejecuta la pasada; devuelve el código de salida (`0` limpio, `1` con hallazgos, `2` error).
pub fn ejecutar(opciones: &Opciones) -> i32 {
    let archivos = if opciones.tocados_stdin {
        let entrada = std::io::stdin().lock().lines().map_while(Result::ok);
        descubrir::filtrar_tocados(&opciones.raiz, entrada)
    } else if opciones.rutas.is_empty() || opciones.todo {
        descubrir::descubrir(&opciones.raiz)
    } else {
        descubrir::filtrar_tocados(&opciones.raiz, opciones.rutas.iter().cloned())
    };

    if archivos.is_empty() {
        eprintln!("sentinela: no hay archivos que analizar en {}", opciones.raiz.display());
        return 2;
    }

    let resultado = motor::correr(&opciones.raiz, archivos);
    for aviso in &resultado.avisos {
        eprintln!("sentinela: {aviso}");
    }
    println!("{}", resultado.escaneados);
    if resultado.callados > 0 {
        eprintln!("sentinela: {} hallazgos callados por sentinela.toml", resultado.callados);
    }

    if opciones.json {
        imprimir_json(&resultado);
    } else {
        imprimir_compacto(&resultado);
    }
    if resultado.hallazgos.is_empty() { 0 } else { 1 }
}

fn imprimir_compacto(resultado: &Resultado) {
    for h in resultado.hallazgos.iter().take(MAXIMO_LINEAS) {
        println!("{}:{}: [{}] {}", h.ruta, h.linea, h.regla, h.mensaje);
    }
    if resultado.hallazgos.len() > MAXIMO_LINEAS {
        println!("… {} hallazgos más; usa --json para verlos todos", resultado.hallazgos.len() - MAXIMO_LINEAS);
    }
}

fn imprimir_json(resultado: &Resultado) {
    #[derive(serde::Serialize)]
    struct Salida<'a> {
        escaneados: &'a str,
        archivos: u64,
        bytes: u64,
        hallazgos: &'a [Hallazgo],
        avisos: &'a [String],
    }
    let salida = Salida {
        escaneados: &resultado.escaneados,
        archivos: resultado.archivos,
        bytes: resultado.bytes,
        hallazgos: &resultado.hallazgos,
        avisos: &resultado.avisos,
    };
    match serde_json::to_string_pretty(&salida) {
        Ok(texto) => println!("{texto}"),
        Err(e) => eprintln!("sentinela: no se pudo serializar: {e}"),
    }
}
