/*! Plugins personales declarados en `[plugins.<nombre>]` de `config.toml`.

[por que fuera del catálogo de reglas] Un plugin ejecuta una herramienta local de la usuaria
sin meter dominios concretos en `sentinela`: el core sigue agnóstico y solo aporta el cargador.
Cada entrada declara `comando` (argv sin shell), `directorio` opcional y `descripcion` opcional. */

use std::path::{Path, PathBuf};
use std::process::Command;

/// Un plugin personal listo para ejecutar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    pub id: String,
    pub descripcion: Option<String>,
    pub comando: Vec<String>,
    pub directorio: Option<String>,
}

/// Lee la tabla `[plugins]` de un texto TOML. Los plugins salen ordenados por id.
pub fn leer(texto: &str) -> anyhow::Result<Vec<Plugin>> {
    let valor: toml::Value = toml::from_str(texto)?;
    let Some(plugins) = valor.get("plugins") else { return Ok(Vec::new()); };
    let tabla = plugins
        .as_table()
        .ok_or_else(|| anyhow::anyhow!("[plugins] debe ser una tabla con [plugins.<nombre>]"))?;
    let mut salida = Vec::new();
    for (id, valor_plugin) in tabla {
        if !id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
            anyhow::bail!("id de plugin inválido '{id}': usa letras, números, '-' o '_'");
        }
        let entrada = valor_plugin
            .as_table()
            .ok_or_else(|| anyhow::anyhow!("[plugins.{id}] debe ser una tabla"))?;
        for clave in entrada.keys() {
            if !matches!(clave.as_str(), "comando" | "directorio" | "descripcion") {
                anyhow::bail!("clave desconocida en [plugins.{id}]: '{clave}'");
            }
        }
        let comando: Vec<String> = entrada
            .get("comando")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        if comando.is_empty() || comando.iter().any(|a| a.is_empty()) {
            anyhow::bail!("[plugins.{id}] necesita comando = [\"programa\", \"arg\", ...] no vacío");
        }
        let descripcion = entrada
            .get("descripcion")
            .and_then(|v| v.as_str())
            .map(str::to_owned);
        let directorio = entrada
            .get("directorio")
            .and_then(|v| v.as_str())
            .map(str::to_owned)
            .filter(|d| !d.trim().is_empty());
        salida.push(Plugin { id: id.clone(), descripcion, comando, directorio });
    }
    Ok(salida)
}

fn leer_archivo(ruta: &Path) -> anyhow::Result<Vec<Plugin>> {
    let texto = std::fs::read_to_string(ruta).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            anyhow::anyhow!("falta config.toml en {} para leer [plugins]", ruta.display())
        } else {
            anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display())
        }
    })?;
    leer(&texto)
}

/// Lista los plugins configurados en la config viva.
pub fn listar() -> anyhow::Result<()> {
    listar_en(&crate::config::ruta_config())
}

fn listar_en(ruta: &Path) -> anyhow::Result<()> {
    let plugins = leer_archivo(ruta)?;
    if plugins.is_empty() {
        println!("sin plugins configurados en {}", ruta.display());
        return Ok(());
    }
    for plugin in plugins {
        match plugin.descripcion {
            Some(d) => println!("{} — {}", plugin.id, d),
            None => println!("{}", plugin.id),
        }
    }
    Ok(())
}

/// Ejecuta un plugin local y devuelve su código de salida (2 si falta o no arranca).
pub fn ejecutar(id: &str, extra: &[String]) -> i32 {
    match ejecutar_en(&crate::config::ruta_config(), id, extra) {
        Ok(codigo) => codigo,
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

fn ejecutar_en(ruta: &Path, id: &str, extra: &[String]) -> anyhow::Result<i32> {
    let plugins = leer_archivo(ruta)?;
    let plugin = plugins.into_iter().find(|p| p.id == id).ok_or_else(|| {
        anyhow::anyhow!("plugin '{id}' no declarado en [plugins] de {}", ruta.display())
    })?;
    let mut cmd = Command::new(&plugin.comando[0]);
    cmd.args(&plugin.comando[1..]).args(extra);
    if let Some(dir) = plugin.directorio.as_deref() {
        let ruta_dir = PathBuf::from(dir);
        if !ruta_dir.is_dir() {
            anyhow::bail!("directorio del plugin '{id}' no existe: {}", ruta_dir.display());
        }
        cmd.current_dir(ruta_dir);
    }
    let estado = cmd.status().map_err(|e| anyhow::anyhow!("no se pudo lanzar el plugin '{id}': {e}"))?;
    Ok(estado.code().unwrap_or(1))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn escribir_config(nombre: &str, texto: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sentinela-plugins-{nombre}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let ruta = dir.join("config.toml");
        std::fs::write(&ruta, texto).unwrap();
        ruta
    }

    #[test]
    fn lee_plugins_ordenados_y_rechaza_entradas_invalidas() {
        let plugins = leer(
            "[plugins.zeta]\ncomando = [\"node\", \"z.js\"]\ndescripcion = \"zeta\"\n\n[plugins.alfa]\ncomando = [\"node\", \"a.js\"]\ndirectorio = \"C:/tmp\"\n",
        )
        .unwrap();
        assert_eq!(plugins.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["alfa", "zeta"]);
        assert_eq!(plugins[0].directorio.as_deref(), Some("C:/tmp"));
        assert!(leer("[plugins.roto]\ncomando = []\n").is_err());
        assert!(leer("[plugins.roto]\ncomando = [\"node\"]\notra = 1\n").is_err());
        assert!(leer("sin = \"plugins\"\n").unwrap().is_empty());
    }

    #[test]
    fn lista_y_ejecuta_un_plugin_con_argumentos() {
        let ruta = escribir_config("lista", "[plugins.uno]\ncomando = [\"node\", \"x.js\"]\ndescripcion = \"prueba\"\n");
        assert!(listar_en(&ruta).is_ok());
        #[cfg(unix)]
        {
            let ruta = escribir_config(
                "ejecuta",
                "[plugins.eco]\ncomando = [\"sh\", \"-c\", \"test \\\"$1\\\" = hola\", \"sh\"]\n",
            );
            assert_eq!(ejecutar_en(&ruta, "eco", &["hola".to_owned()]).unwrap(), 0);
            assert_eq!(ejecutar_en(&ruta, "eco", &["otro".to_owned()]).unwrap(), 1);
            assert!(ejecutar_en(&ruta, "falta", &[]).is_err());
        }
        #[cfg(not(unix))]
        {
            let ruta = escribir_config("ejecuta", "[plugins.eco]\ncomando = [\"cmd\", \"/C\", \"exit 7\"]\n");
            assert_eq!(ejecutar_en(&ruta, "eco", &[]).unwrap(), 7);
            assert!(ejecutar_en(&ruta, "falta", &[]).is_err());
        }
    }
}
