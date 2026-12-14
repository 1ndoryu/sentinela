/*! Guard global de comandos pesados (§3.13): un solo interruptor, en la config.

[por que global y no un shim por repo] Los bloqueos por proyecto (`guard-plantillas`) se
desincronizaban entre repos y nadie sabía cuál estaba activo. Aquí hay un único estado,
`~/.config/sentinela/config.toml`, y una marca legible por cualquier wrapper.

[por que la marca además del TOML] Un `node` que solo quiere preguntar «¿puedo lanzar esto?»
no debería parsear TOML: lee un archivo de una línea. */

use std::path::PathBuf;

use crate::config;

/// Lo que dice la config sobre el guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estado {
    pub activo: bool,
    pub modo: String,
}

impl Estado {
    /// Texto para la marca y para la pantalla.
    pub fn etiqueta(&self) -> String {
        if self.activo { self.modo.clone() } else { "off".to_owned() }
    }
}

/// `~/.local/share/sentinela/guardia.estado`: una línea (`aviso`, `bloqueo` u `off`).
pub fn marca() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").map_or_else(
        || match std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            Some(casa) => PathBuf::from(casa).join(".local").join("share"),
            None => PathBuf::from(".local/share"),
        },
        PathBuf::from,
    );
    base.join("sentinela").join("guardia.estado")
}

/// Lee el estado de la config; sin `[guardia]`, el guard está encendido en `aviso`.
pub fn leer() -> Estado {
    let Ok(texto) = std::fs::read_to_string(config::ruta_config()) else {
        return Estado { activo: true, modo: "aviso".to_owned() };
    };
    let Ok(valor) = toml::from_str::<toml::Value>(&texto) else {
        return Estado { activo: true, modo: "aviso".to_owned() };
    };
    let tabla = valor.get("guardia");
    Estado {
        activo: tabla.and_then(|t| t.get("activo")).and_then(toml::Value::as_bool).unwrap_or(true),
        modo: tabla
            .and_then(|t| t.get("modo"))
            .and_then(toml::Value::as_str)
            .unwrap_or("aviso")
            .to_owned(),
    }
}

/// Quita la sección `[guardia]` de un TOML escrito a mano, sin tocar el resto del archivo.
fn sin_seccion(texto: &str) -> String {
    let mut fuera = Vec::new();
    let mut dentro = false;
    for linea in texto.lines() {
        let recortada = linea.trim();
        // Una cabecera `[...]` distinta cierra la sección; los comentarios y las claves no.
        if recortada.starts_with('[') && recortada.ends_with(']') {
            dentro = recortada == "[guardia]";
        }
        if !dentro { fuera.push(linea); }
    }
    // Se conserva el salto final: un archivo sin él cambia de hash en cada escritura.
    let mut salida = fuera.join("\n");
    if !salida.ends_with('\n') { salida.push('\n'); }
    salida
}

/// `sentinela guardia on | off | estado`. `msg` es el modo que se fija al encender.
pub fn fijar(accion: &str) -> anyhow::Result<()> {
    let ruta = config::ruta_config();
    let texto = std::fs::read_to_string(&ruta)
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    let actual = leer();
    let (activo, modo) = match accion {
        "on" => (true, actual.modo.clone()),
        "off" => (false, actual.modo),
        otra => anyhow::bail!("acción '{otra}': usa on, off o estado"),
    };
    let mut nuevo = sin_seccion(&texto);
    nuevo.push_str(&format!("\n[guardia]\nactivo = {activo}\nmodo = \"{modo}\"\n"));
    std::fs::write(&ruta, nuevo.as_bytes())
        .map_err(|e| anyhow::anyhow!("no se pudo escribir {}: {e}", ruta.display()))?;
    dejar_marca(&Estado { activo, modo });
    println!("guardia: {}", if activo { "on".to_owned() } else { "off".to_owned() });
    println!("siguiente: sentinela run -- <comando> sigue siendo el único canal pesado");
    Ok(())
}

/// Escribe la marca de una línea para los wrappers; si falla, no se rompe el comando.
fn dejar_marca(estado: &Estado) {
    let ruta = marca();
    if let Some(padre) = ruta.parent() { let _ = std::fs::create_dir_all(padre); }
    let _ = std::fs::write(&ruta, format!("{}\n", estado.etiqueta()));
}

/// Estado legible y el comando siguiente exacto.
pub fn estado() -> i32 {
    let estado = leer();
    dejar_marca(&estado);
    println!("guardia: {} ({})", if estado.activo { "on" } else { "off" }, estado.modo);
    println!("marca: {}", marca().display());
    if !estado.activo {
        println!("siguiente: sentinela guardia on");
    } else if estado.modo == "bloqueo" {
        println!("siguiente: sentinela run -- <comando> (un comando pesado fuera de `run` se rechaza)");
    }
    0
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_seccion_se_quita_sin_tocar_el_resto() {
        let texto = "[taller]\nhost = \"dev89\"\n\n[guardia]\nactivo = true\nmodo = \"aviso\"\n\n[disco]\ntecho_gb = 16\n";
        let limpio = sin_seccion(texto);
        assert!(!limpio.contains("guardia"), "{limpio}");
        assert!(limpio.contains("host = \"dev89\""));
        assert!(limpio.contains("techo_gb = 16"));
        assert!(limpio.ends_with('\n'));
    }

    #[test]
    fn un_archivo_sin_guardia_queda_igual() {
        let texto = "[taller]\nhost = \"dev89\"\n";
        assert_eq!(sin_seccion(texto), texto);
    }

    #[test]
    fn la_marca_lleva_el_modo() {
        assert_eq!(Estado { activo: true, modo: "bloqueo".into() }.etiqueta(), "bloqueo");
        assert_eq!(Estado { activo: false, modo: "aviso".into() }.etiqueta(), "off");
    }
}
