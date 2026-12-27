/*! Base pública de sentinela: módulos que no dependen del taller privado.
 *
 * [por que existe] `sentinela-taller` concentra la operación del taller; esta crate conserva
 * las piezas que el perfil público necesita para que la dependencia del taller pueda ser opcional.
 */

pub mod catalogo;
pub mod cita;
pub mod ruta;

pub use catalogo::{explicar, hoja_para_agentes, reglas};
