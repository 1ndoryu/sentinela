/*! Alcance por `git diff` (calculado en el laptop) y caché BLAKE3 de resultados.

Dos piezas que solo tienen sentido juntas: el **clasificador** decide cuánto hay que verificar
(`docs` / `front-rapido` / `rust-rapido` / `completo`) mirando las rutas tocadas, y el **sello**
recuerda qué etapas quedaron verdes para una huella concreta, para no repetirlas.

[por que esto vive en el portátil] `.git` nunca llega al taller (Mutagen lo ignora): la réplica no
sabe qué rama ni qué commit está viendo. Aquí se calcula la huella y se envía la lista de rutas a
el taller, que analiza lo que le digan y nunca asume un repo. */

pub mod cache;
pub mod clasificador;
pub mod git;
pub mod huella;
pub mod manifiesto;
pub mod nivel;
pub mod plan;
pub mod stack;

pub use manifiesto::Manifiesto;
pub use nivel::{Etapa, Nivel};
pub use plan::Plan;
