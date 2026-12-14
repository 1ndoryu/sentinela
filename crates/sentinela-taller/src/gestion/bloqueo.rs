/*! Lock local por proyecto en el portátil: dos agentes sobre el mismo repo se esperan.

[por que hace falta] `cm-heavy` serializa los builds del taller, pero `cargo`, `up` y `app` pausan
Mutagen y mueven el mismo `Cargo.lock` antes de llegar allí: dos agentes en el mismo proyecto pueden
dejar la réplica a medias aunque la compilación esté en cola.

[por que 75] Es el código de «bloqueado, no es un fallo» del protocolo: un agente que lo recibe sabe
que debe esperar, no arreglar nada. */

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

/// Espera por defecto antes de rendirse: un `up` tarda minutos, no horas.
pub const ESPERA: Duration = Duration::from_secs(120);

/// Un lock tomado. Se suelta al caer.
#[derive(Debug)]
pub struct Bloqueo {
    archivo: File,
    pub ruta: PathBuf,
}

/// Ruta del lock de un proyecto bajo `$XDG_DATA_HOME`/`~/.local/share`.
pub fn ruta(proyecto: &str) -> PathBuf {
    let base = match std::env::var_os("XDG_DATA_HOME") {
        Some(d) => PathBuf::from(d),
        None => match std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            Some(casa) => PathBuf::from(casa).join(".local").join("share"),
            None => std::env::temp_dir(),
        },
    };
    let nombre = format!("{}.lock", sentinela_alcance::cache::sanear(proyecto));
    crate::ruta::dentro(&base.join("sentinela").join("locks"), nombre)
}

/// Toma el lock esperando como mucho `espera`. `Err` si otro agente lo tiene.
pub fn tomar(proyecto: &str, espera: Duration) -> Result<Bloqueo> {
    let ruta = ruta(proyecto);
    if let Some(padre) = ruta.parent() { std::fs::create_dir_all(padre)?; }
    let archivo = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&ruta)
        .with_context(|| format!("no se pudo abrir el lock {}", ruta.display()))?;
    let inicio = Instant::now();
    loop {
        if archivo.try_lock().is_ok() {
            return Ok(Bloqueo { archivo, ruta });
        }
        if inicio.elapsed() >= espera {
            anyhow::bail!("{proyecto} está ocupado por otro agente ({}); espera o cambia de proyecto", ruta.display());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Toma el lock o devuelve el código `75` con el motivo, para los comandos del mando.
pub fn tomar_o_bloquear(proyecto: &str) -> Result<Bloqueo, i32> {
    tomar(proyecto, ESPERA).map_err(|e| {
        eprintln!("sentinela: BLOQUEADO(75): {e}");
        75
    })
}

impl Bloqueo {
    /// Suelta el lock ahora, sin esperar al final del ámbito.
    pub fn soltar(self) {
        let _ = self.archivo.unlock();
    }

    /// Ruta del lock, para el mensaje de error.
    pub fn camino(&self) -> &Path { &self.ruta }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_segundo_agente_no_entra() {
        let proyecto = format!("prueba-lock-{}", std::process::id());
        let primero = tomar(&proyecto, Duration::ZERO);
        let Some(primero) = primero.ok() else { return };
        // El mismo proceso con otro descriptor también choca: `flock` es por descriptor.
        assert!(tomar(&proyecto, Duration::from_millis(50)).is_err());
        primero.soltar();
        assert!(tomar(&proyecto, Duration::ZERO).is_ok(), "al soltar, el siguiente entra");
        let _ = std::fs::remove_file(ruta(&proyecto));
    }
}
