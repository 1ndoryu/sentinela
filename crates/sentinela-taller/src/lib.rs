/*! Mando del taller: transporte a la 89, arranques, artefactos y cierre.
//!
//! [por que hay tres carpetas y re-exports] `sistema`, `paquete` y `mapa` separan por responsabilidad
//! (la regla `directorio-abarrotado` pide 12 archivos por carpeta como máximo). Los `pub use` de
//! abajo conservan las rutas históricas (`crate::transporte`), así que mover un archivo no obliga a
//! tocar a sus consumidores.
*/
pub mod audit;
pub mod cita;
pub mod ciclo;
pub mod config;
pub mod contexto;
pub mod escritorio;
pub mod ficha;
pub mod instalacion;
pub mod mapa;
pub mod paquete;
pub mod privacidad;
pub mod ruta;
pub mod sistema;
pub mod taller;

pub use mapa::{artefactos, duenos, puertos, sondas};
pub use paquete::{base, bd, binario, cargo, comandos};
pub use sistema::{entorno, estado, mutagen, procesos, rutas, transporte, tunel};
