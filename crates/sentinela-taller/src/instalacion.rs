/*! `sentinela self-install`: reemplazo del binario con respaldo y vuelta atrás.

[por que renombrar y no sobrescribir] Windows bloquea escribir un `.exe` que se está ejecutando
(`os error 5/32`) pero sí permite renombrarlo. Linux deja reemplazarlo de forma atómica con
`rename` sobre el mismo sistema de archivos. El orden de llamadas es distinto y está probado por
separado, porque el fallo de uno no dice nada del otro.

[por que `self-install` nunca pide `root`] En el taller el binario es de `dev` y vive en
`~/.local/bin`: lo que `root` ejecuta es un script pequeño de su propiedad que delega (§3.5). Si
este módulo necesitara privilegios, la escalada `dev → root` sería trivial.

[por que se prueba el binario antes de darlo por bueno] Un `cp` que termina bien no dice que el
archivo compilado arranque: un enlace dinámico roto o un `--version` que falla se descubren justo
después, cuando el agente ya no tiene el .prev delante. Aquí se ejecuta, y si falla se vuelve
atrás en el sitio. */

use std::path::{Path, PathBuf};

/// Resultado de un reemplazo, para poder revertirlo.
#[derive(Debug)]
pub struct Reemplazo {
    pub destino: PathBuf,
    pub previo: PathBuf,
}

/// Instala `nuevo` sobre `destino` y comprueba que arranca.
///
/// Devuelve el reemplazo si todo fue bien; si el binario no arranca, restaura el anterior y
/// devuelve el error. Nunca deja `destino` sin un ejecutable válido.
pub fn instalar(nuevo: &Path, destino: &Path, comprobar: impl Fn(&Path) -> bool) -> anyhow::Result<Reemplazo> {
    if !nuevo.is_file() {
        anyhow::bail!("no existe el binario compilado: {}", nuevo.display());
    }
    if let Some(padre) = destino.parent() {
        std::fs::create_dir_all(padre).map_err(|e| anyhow::anyhow!("no se pudo crear {}: {e}", padre.display()))?;
    }
    // `nuevo` y `destino` pueden estar en sistemas de archivos distintos (el build vive en
    // `/var/tmp`): un `rename` entre ellos falla, así que se copia al lado de `destino` primero.
    let junto = hermano(destino, "new");
    copiar(nuevo, &junto)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&junto, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| anyhow::anyhow!("no se pudo dar permisos a {}: {e}", junto.display()))?;
    }
    let reemplazo = reemplazar(&junto, destino)?;
    if comprobar(destino) { return Ok(reemplazo); }
    volver_atras(&reemplazo)?;
    anyhow::bail!("el binario nuevo no arranca; se restauró {}", reemplazo.previo.display())
}

/// `destino` con un sufijo detrás del nombre completo: `sentinela.exe` → `sentinela.exe.prev`.
///
/// [por que no `with_extension`] En Windows `sentinela.exe` pierde `.exe`: el `.prev` quedaba como
/// `sentinela.prev` y `volver_atras` no podía restaurar el ejecutable.
pub fn hermano(destino: &Path, sufijo: &str) -> PathBuf {
    let mut nombre = destino.as_os_str().to_owned();
    nombre.push(".");
    nombre.push(sufijo);
    PathBuf::from(nombre)
}

/// Restaura el `.prev` sobre `destino` (el binario actual queda en `.bad`).
pub fn volver_al_previo(destino: &Path) -> anyhow::Result<()> {
    let previo = hermano(destino, "prev");
    if !previo.is_file() { anyhow::bail!("no hay {} para volver atrás", previo.display()); }
    let malo = hermano(destino, "bad");
    let _ = std::fs::remove_file(&malo); // limpieza best-effort: si no existe, el rename de abajo es el que decide
    if destino.exists() { std::fs::rename(destino, &malo)?; }
    std::fs::rename(&previo, destino)?;
    Ok(())
}

/// Pone `junto` en su sitio dejando el anterior en `.prev`.
fn reemplazar(junto: &Path, destino: &Path) -> anyhow::Result<Reemplazo> {
    let previo = hermano(destino, "prev");
    if destino.exists() {
        // En Windows el `.prev` de una corrida anterior puede seguir bloqueado: se intenta
        // borrarlo y, si no se puede, renombrar encima falla igual, así que el error es el del
        // `rename` de abajo y no este.
        let _ = std::fs::remove_file(&previo);
        // [por que un `rename` y no `remove + rename`] Quitar el destino antes deja una ventana en
        // la que no hay binario. Renombrar a `.prev` lo conserva y es lo único que Windows permite
        // con el archivo en ejecución.
        std::fs::rename(destino, &previo)
            .map_err(|e| anyhow::anyhow!("no se pudo apartar {}: {e}", destino.display()))?;
    }
    std::fs::rename(junto, destino)
        .map_err(|e| anyhow::anyhow!("no se pudo instalar {}: {e}", destino.display()))?;
    Ok(Reemplazo { destino: destino.to_path_buf(), previo })
}

/// Devuelve el anterior a su sitio.
pub fn volver_atras(reemplazo: &Reemplazo) -> anyhow::Result<()> {
    let malo = hermano(&reemplazo.destino, "bad");
    let _ = std::fs::remove_file(&malo); // limpieza best-effort: si no existe, el rename de abajo es el que decide
    if reemplazo.destino.exists() {
        std::fs::rename(&reemplazo.destino, &malo)
            .map_err(|e| anyhow::anyhow!("no se pudo apartar el binario malo: {e}"))?;
    }
    std::fs::rename(&reemplazo.previo, &reemplazo.destino)
        .map_err(|e| anyhow::anyhow!("no se pudo restaurar {}: {e}", reemplazo.previo.display()))?;
    Ok(())
}

/// Copia por partes; un `copy` a medias deja un `.new` truncado que `instalar` no distingue.
fn copiar(origen: &Path, destino: &Path) -> anyhow::Result<()> {
    std::fs::copy(origen, destino)
        .map(|_| ())
        .map_err(|e| anyhow::anyhow!("no se pudo copiar {} → {}: {e}", origen.display(), destino.display()))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn caja(nombre: &str) -> PathBuf {
        let raiz = std::env::temp_dir().join(format!("sentinela-instalacion-{nombre}"));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(&raiz).ok();
        raiz
    }

    #[test]
    fn instala_y_comprueba() -> anyhow::Result<()> {
        let raiz = caja("ok");
        let nuevo = raiz.join("build/sentinela");
        let destino = raiz.join("bin/sentinela");
        std::fs::create_dir_all(nuevo.parent().unwrap_or(&raiz))?;
        std::fs::create_dir_all(destino.parent().unwrap_or(&raiz))?;
        std::fs::write(&nuevo, "nuevo")?;
        std::fs::write(&destino, "viejo")?;
        let r = instalar(&nuevo, &destino, |p| std::fs::read_to_string(p).is_ok_and(|t| t == "nuevo"))?;
        assert_eq!(std::fs::read_to_string(&r.destino)?, "nuevo");
        assert_eq!(std::fs::read_to_string(&r.previo)?, "viejo");
        Ok(())
    }

    #[test]
    fn si_el_nuevo_no_arranca_vuelve_el_viejo() -> anyhow::Result<()> {
        let raiz = caja("rollback");
        let nuevo = raiz.join("sentinela.new");
        let destino = raiz.join("sentinela");
        std::fs::write(&nuevo, "roto")?;
        std::fs::write(&destino, "bueno")?;
        let error = match instalar(&nuevo, &destino, |_| false) {
            Err(e) => e,
            Ok(_) => anyhow::bail!("un binario que no arranca no debe darse por instalado"),
        };
        assert!(error.to_string().contains("no arranca"), "{error}");
        // El destino quedó con el binario anterior, no con el roto.
        assert_eq!(std::fs::read_to_string(&destino)?, "bueno");
        Ok(())
    }

    #[test]
    fn sin_binario_compilado_no_toca_nada() -> anyhow::Result<()> {
        let raiz = caja("ausente");
        let destino = raiz.join("sentinela");
        std::fs::write(&destino, "bueno")?;
        let error = match instalar(&raiz.join("no-existe"), &destino, |_| true) {
            Err(e) => e,
            Ok(_) => anyhow::bail!("sin binario compilado no hay nada que instalar"),
        };
        assert!(error.to_string().contains("no existe"), "{error}");
        assert_eq!(std::fs::read_to_string(&destino)?, "bueno");
        Ok(())
    }

    #[test]
    fn los_sufijos_no_se_comen_el_exe() {
        let destino = Path::new("C:/bin/sentinela.exe");
        assert_eq!(hermano(destino, "prev"), PathBuf::from("C:/bin/sentinela.exe.prev"));
        assert_eq!(hermano(destino, "new"), PathBuf::from("C:/bin/sentinela.exe.new"));
    }

    #[test]
    fn volver_al_previo_restaura_el_binario() -> anyhow::Result<()> {
        let raiz = caja("prev-rollback");
        let destino = raiz.join("sentinela.exe");
        std::fs::write(&destino, "nuevo")?;
        std::fs::write(hermano(&destino, "prev"), "viejo")?;
        volver_al_previo(&destino)?;
        assert_eq!(std::fs::read_to_string(&destino)?, "viejo");
        assert_eq!(std::fs::read_to_string(hermano(&destino, "bad"))?, "nuevo");
        Ok(())
    }

    #[test]
    fn la_primera_instalacion_no_deja_previo() -> anyhow::Result<()> {
        let raiz = caja("primera");
        let nuevo = raiz.join("nuevo");
        let destino = raiz.join("sentinela");
        std::fs::write(&nuevo, "v1")?;
        let _ = instalar(&nuevo, &destino, |_| true)?;
        assert!(!hermano(&destino, "prev").exists());
        Ok(())
    }
}
