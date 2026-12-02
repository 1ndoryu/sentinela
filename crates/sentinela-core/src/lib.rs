/*! Motor léxico y reglas de `sentinela`.

Una regla = un archivo en `reglas/` (< 150 líneas) con su carpeta de fixtures. El motor recorre
el repo respetando `.gitignore`, pre-procesa cada archivo una sola vez y corre las reglas en
paralelo. */
pub mod reglas;
