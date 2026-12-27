/*! Base pública de sentinela: módulos que no dependen del taller privado.
 *
 * [por que existe] `sentinela-taller` concentra la operación del taller; esta crate conserva
 * las piezas que el perfil público necesita para que la dependencia del taller pueda ser opcional.
 */

pub mod catalogo;
pub mod cita;
pub mod config;
pub mod ficha;
pub mod guardia;
pub mod hook;
pub mod leer;
pub mod plugins;
pub mod privacidad;
pub mod ruta;
pub mod salud;
pub mod soporte;
pub mod taller;
pub mod uso;
pub mod worktree;

pub use catalogo::{explicar, hoja_para_agentes, reglas};
pub use salud::{planes, problemas};
pub use soporte::{area, proyecto, sha256, ssh};
