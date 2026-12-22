/*! Infraestructura de la VPS principal: `heavy`, `sweep-dev`, `sonda` y `vigilar`.

[por que vive en Rust y no sigue siendo bash] Los scripts actuales funcionan, pero su contrato no
está probado: `cm-sweep.sh` tiene 753 líneas de `find`/`awk` y sus reglas de seguridad dependen de
que nadie edite una línea. Aquí cada protección es una función con testigo, y el orden de los
candados —la única fuente de deadlocks del taller— es el de un solo módulo (`candado`).

[por que nada de esto toca los archivos de `root`] `/usr/local/bin/cm-heavy` y
`/usr/local/sbin/cm-sweep` siguen siendo la autoridad hasta `S7`. Este crate es una segunda
implementación que se mide en sombra; el corte lo decide la usuaria. */

pub mod candado;
pub mod cola;
pub mod colab_vigia;
pub mod disco;
pub mod heavy;
pub mod heavy_cola;
pub mod poda;
pub mod proteccion;
pub mod sonda;
pub mod sweep;
pub mod vigilante;

/// Hora actual en segundos desde la época, sin traer un crate de fechas.
pub fn ahora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
