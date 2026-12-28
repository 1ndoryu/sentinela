/*! Gestión de proyectos y del taller: altas, ignorados, salud, hook y locks.

[por que una carpeta] `sentinela-taller/src` llegó a 15 archivos y la regla
`directorio-abarrotado` pide 12 como máximo. Los re-exports de `lib.rs` conservan las rutas
(`sentinela_taller::hook`), así que mover un archivo no obliga a tocar a sus consumidores. */

pub mod bloqueo;
pub mod diagnostico;
pub(crate) mod diagnostico_cache;
pub(crate) mod diagnostico_colab;
pub(crate) mod diagnostico_config;
pub mod kaggle;
pub mod kaggle_api;
pub mod kaggle_espera;
pub mod pool;
pub mod proyectos;
