/*! Mando del taller: transporte al taller, arranques, artefactos y cierre.
//!
//! [por que hay tres carpetas y re-exports] `sistema`, `paquete` y `mapa` separan por responsabilidad
//! (la regla `directorio-abarrotado` pide 12 archivos por carpeta como máximo). Los `pub use` de
//! abajo conservan las rutas históricas (`crate::transporte`), así que mover un archivo no obliga a
//! tocar a sus consumidores.
*/
pub mod audit;
pub mod cierre;
pub mod ciclo;
pub mod config;
pub mod contexto;
pub mod escritorio;
pub mod gestion;
pub mod instalacion;
pub mod mapa;
pub mod overflow;
pub mod paquete;
pub mod ram;
pub mod respaldo_docs;
pub mod sistema;
pub mod uso;

// Rutas históricas de los módulos que viven en `gestion/`.
pub use gestion::{bloqueo, diagnostico, proyectos};
pub use sentinela_base::{cita, explicar, ficha, guardia, hoja_para_agentes, hook, leer, privacidad, reglas, ruta, taller};


pub use mapa::{artefactos, duenos, puertos, sondas};
pub use paquete::{base, bd, binario, cargo, cli_exe, comandos};
pub use sistema::{config_migrar, entorno, estado, estado_linea, host, mutagen, procesos, rutas, transporte, tunel};

