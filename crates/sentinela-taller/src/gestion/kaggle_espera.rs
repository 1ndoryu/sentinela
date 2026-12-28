/*! SG-188: espera máxima de GPU en Kaggle (5 minutos) y salida accionable.

[por que 5 min] Kaggle puede dejar un kernel en cola sin asignar GPU; pasado ese
límite hay que intentar otra cosa u otro medio (Colab GPU, CPU, reintentar más tarde)
en vez de esperar indefinidamente. */

use std::time::Instant;

use anyhow::{bail, Result};

/// Tiempo máximo de espera a que Kaggle asigne GPU.
pub const ESPERA_GPU_MAX_S: u64 = 300;
/// Intervalo entre consultas de estado.
pub const ESPERA_GPU_PASO_S: u64 = 5;

/// Estados en los que la GPU ya está asignada o el kernel terminó.
pub fn estado_gpu_listo(estado: &str) -> bool {
    matches!(estado, "RUNNING" | "COMPLETE")
}

/// Estados terminales sin GPU asignada.
pub fn estado_terminal(estado: &str) -> bool {
    matches!(estado, "ERROR" | "CANCEL_REQUESTED" | "CANCEL_ACKNOWLEDGED")
}

/// Mensaje accionable al agotar la espera.
pub fn mensaje_sin_gpu(max_s: u64) -> String {
    format!(
        "Kaggle no asignó GPU en {} min; intenta otra cosa u otro medio (p. ej. Colab GPU, CPU o reintentar más tarde)",
        max_s / 60
    )
}

/// Espera a que `consultar` devuelva un estado con GPU lista, con tope `max_s`.
pub fn esperar_gpu_con<F, D>(mut consultar: F, max_s: u64, mut dormir: D) -> Result<String>
where
    F: FnMut() -> Result<String>,
    D: FnMut(u64),
{
    let inicio = Instant::now();
    loop {
        let estado = consultar()?;
        if estado_gpu_listo(&estado) {
            return Ok(estado);
        }
        if estado_terminal(&estado) {
            bail!("Kaggle terminó el kernel con estado {estado} antes de asignar GPU");
        }
        if inicio.elapsed().as_secs() >= max_s {
            bail!("{}", mensaje_sin_gpu(max_s));
        }
        dormir(ESPERA_GPU_PASO_S);
    }
}

#[cfg(test)]
#[path = "kaggle_espera_pruebas.rs"]
mod pruebas;
