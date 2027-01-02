/*! Estado local del `up`: qué túnel quedó abierto y en qué puertos, para poder cerrarlo después.

[por que en `~/.local/share`] `cm-sweep` barre `/var/tmp` y `~/.cache` sin umbral; un archivo que
`stop` necesita leer no puede vivir en una carpeta que se vacía sola. `~/.local/share` está en la
lista NUNCA del barrido.

[por que el archivo puede faltar] Perder el estado no es un fallo: `stop` cierra además los
túneles que ocupen los puertos de la ficha, así que un archivo borrado a mano deja el sistema
recuperable en un paso. Lo que no puede pasar es que un estado viejo mienta: por eso se compara el
PID con el proceso vivo antes de matarlo. */

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Lo que el `up` deja escrito para el `stop` siguiente.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Estado {
    pub host: String,
    #[serde(default)]
    pub tunel_pid: Option<u32>,
    #[serde(default)]
    pub puertos: Vec<u16>,
    pub creado_en: String,
}

/// El túnel permanente (`--solo-tunel`): pares y PID, vigilado por el supervisor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EstadoTunel {
    pub pid: u32,
    pub pares: Vec<(u16, u16)>,
    pub en: String,
    /// SG-138: ultimo intento de reparo del watchdog (epoch s) y total; 0 = nunca (backoff).
    #[serde(default)]
    pub reparo_epoch: u64,
    #[serde(default)]
    pub reparos: u32,
}

/// Carpeta de estado. `SENTINELA_ESTADO` la mueve (pruebas de integración con caja aislada).
pub fn dir_estado() -> PathBuf {
    if let Some(ruta) = std::env::var_os("SENTINELA_ESTADO") { return PathBuf::from(ruta); }
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    casa.join(".local").join("share").join("sentinela").join("estado")
}

/// Ruta del estado del `up` de un proyecto (id saneado: no puede escapar de la carpeta).
pub fn ruta(proyecto: &str) -> PathBuf {
    crate::ruta::dentro(&dir_estado(), format!("{}.json", crate::mutagen::slug(proyecto)))
}

/// Ruta del estado del túnel permanente.
pub fn ruta_tunel(proyecto: &str) -> PathBuf {
    crate::ruta::dentro(&dir_estado(), format!("{}.tunel.json", crate::mutagen::slug(proyecto)))
}

/// Escribe el estado; un fallo se devuelve, no se traga.
pub fn escribir(proyecto: &str, estado: &Estado) -> anyhow::Result<()> {
    crate::gestion::diagnostico_cache::invalidar_cache_tuneles(); // V195: el estado cambió; la caché de `tuneles` del doctor ya no vale
    escribir_en(&ruta(proyecto), estado)
}

/// Escribe el estado del túnel permanente.
pub fn escribir_tunel(proyecto: &str, estado: &EstadoTunel) -> anyhow::Result<()> {
    crate::gestion::diagnostico_cache::invalidar_cache_tuneles(); // V195: igual que `escribir`: el doctor debe volver a medir el túnel
    escribir_en(&ruta_tunel(proyecto), estado)
}

/// Escribe en una ruta concreta (las pruebas usan una caja propia: el proceso es compartido).
pub fn escribir_en<T: Serialize>(ruta: &std::path::Path, valor: &T) -> anyhow::Result<()> {
    if let Some(padre) = ruta.parent() { std::fs::create_dir_all(padre)?; }
    let texto = serde_json::to_string_pretty(valor)?;
    std::fs::write(ruta, format!("{texto}
"))
        .map_err(|e| anyhow::anyhow!("no se pudo escribir {}: {e}", ruta.display()))
}

/// Lee el estado. `None` si no existe o no se entiende: un archivo a medias no debe tumbar el `up`.
pub fn leer(proyecto: &str) -> Option<Estado> {
    leer_de(&ruta(proyecto))
}

/// Lee el estado del túnel permanente.
pub fn leer_tunel(proyecto: &str) -> Option<EstadoTunel> {
    leer_de(&ruta_tunel(proyecto))
}

/// Lee de una ruta concreta.
pub fn leer_de<T: for<'a> Deserialize<'a>>(ruta: &std::path::Path) -> Option<T> {
    let texto = std::fs::read_to_string(ruta).ok()?;
    serde_json::from_str(&texto).ok()
}

/// Borra el estado de un proyecto tras un `stop` que lo dejó parado.
pub fn borrar(proyecto: &str) {
    let _ = std::fs::remove_file(ruta(proyecto)); // borrar el estado es higiene: si el fichero no estaba, no pasa nada
    crate::gestion::diagnostico_cache::invalidar_cache_tuneles(); // V195: sin estado tampoco vale la caché de `tuneles` del doctor
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn caja(nombre: &str) -> PathBuf {
        let caja = std::env::temp_dir().join(format!("sentinela-estado-{nombre}"));
        let _ = std::fs::remove_dir_all(&caja);
        std::fs::create_dir_all(&caja).ok();
        caja
    }

    #[test]
    fn el_estado_da_la_vuelta_completo() -> anyhow::Result<()> {
        let r = caja("ida").join("x.json");
        let e = Estado { host: "dev66".into(), tunel_pid: Some(123), puertos: vec![3100], creado_en: "2026-12-03".into() };
        escribir_en(&r, &e)?;
        let leido: Estado = leer_de(&r).ok_or_else(|| anyhow::anyhow!("no se pudo leer el estado"))?;
        assert_eq!(leido.tunel_pid, Some(123));
        assert_eq!(leido.puertos, vec![3100]);
        Ok(())
    }

    #[test]
    fn el_slug_impide_salir_de_la_carpeta() {
        // Lo que importa es que el resultado sea un solo componente: sin separadores no hay
        // forma de escapar de la carpeta, aunque queden puntos en el nombre.
        for malo in ["../../evil", r"..\..\evil", "/etc/passwd"] {
            let nombre = ruta(malo);
            assert_eq!(nombre.components().count(), dir_estado().components().count() + 1, "{malo}");
        }
    }

    #[test]
    fn un_archivo_a_medias_no_tumba_nada() -> anyhow::Result<()> {
        let r = caja("roto").join("x.json");
        std::fs::write(&r, "{\"host\":")?;
        assert!(leer_de::<Estado>(&r).is_none());
        Ok(())
    }
}
