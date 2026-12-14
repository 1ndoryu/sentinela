//! Configuración global de sentinela (`~/.config/sentinela/config.toml`).
//!
//! [por que] Hay una sola fuente (el laptop) y la 89 recibe una copia por hash. Un agente no
//! debe poder ejecutar contra un host que no sea el del taller: el archivo declara el host y el
//! mando se niega con cualquier otro.

use std::path::PathBuf;

/// Ruta de la config en el laptop. La 89 usa la misma ruta bajo `$HOME` del usuario `dev`.
pub fn ruta_config() -> PathBuf {
    match std::env::var_os("SENTINELA_CONFIG") {
        Some(ruta) => PathBuf::from(ruta),
        None => base_config().join("sentinela").join("config.toml"),
    }
}

fn base_config() -> PathBuf {
    match std::env::var_os("XDG_CONFIG_HOME") {
        Some(ruta) => PathBuf::from(ruta),
        None => match std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            Some(casa) => PathBuf::from(casa).join(".config"),
            None => PathBuf::from(".config"),
        },
    }
}

/// Lo que la CLI necesita saber del taller, ya resuelto desde el TOML.
#[derive(Debug, Clone)]
pub struct Ajustes {
    pub lugar: String,
    pub host: String,
    pub dir_remoto: String,
    pub target_base: String,
    pub lock: String,
}

/// Lee los ajustes con valores por defecto para lo que falte.
///
/// [por que hay defaults] Un `config.toml` de la versión anterior no tiene `target_base` ni `lock`:
/// negarse por eso obligaría a editar a mano un archivo en cada máquina. Los defaults son los del
/// taller real (`/var/tmp/glory-target`, `cm-heavy`), no invenciones.
pub fn ajustes() -> anyhow::Result<Ajustes> {
    let ruta = ruta_config();
    let texto = std::fs::read_to_string(&ruta)
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    let valor: toml::Value = toml::from_str(&texto)?;
    let texto_de = |tabla: &str, clave: &str| {
        valor.get(tabla).and_then(|t| t.get(clave)).and_then(|v| v.as_str()).map(str::to_owned)
    };
    let host = texto_de("taller", "host")
        .ok_or_else(|| anyhow::anyhow!("falta [taller] host en {}", ruta.display()))?;
    Ok(Ajustes {
        lugar: texto_de("analisis", "lugar").unwrap_or_else(|| "taller".to_owned()),
        host,
        dir_remoto: texto_de("taller", "dir_remoto").unwrap_or_else(|| "~/taller".to_owned()),
        target_base: texto_de("taller", "target_base").unwrap_or_else(|| "/var/tmp/glory-target".to_owned()),
        lock: texto_de("taller", "lock").unwrap_or_else(|| "cm-heavy".to_owned()),
    })
}

/// `sentinela config doctor`: existe, claves conocidas, permisos 0600 fuera de Windows.
pub fn doctor() -> anyhow::Result<()> {
    let ruta = ruta_config();
    println!("config: {}", ruta.display());
    let texto = std::fs::read_to_string(&ruta).map_err(|e| {
        anyhow::anyhow!(
            "no se pudo leer {}: {e}\nCópiala desde config/config.global.ejemplo.toml",
            ruta.display()
        )
    })?;
    let valor: toml::Value = toml::from_str(&texto)?;
    let raiz = valor
        .as_table()
        .ok_or_else(|| anyhow::anyhow!("el archivo no es una tabla TOML"))?;
    let conocidas = ["analisis", "taller", "disco", "guardia", "proyectos", "proyectos_ignorados"];
    for clave in raiz.keys() {
        if !conocidas.contains(&clave.as_str()) {
            anyhow::bail!("clave desconocida en la raíz: '{clave}' (válidas: {conocidas:?})");
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let modo = std::fs::metadata(&ruta)?.permissions().mode() & 0o777;
        if modo != 0o600 {
            anyhow::bail!("permisos {modo:o}: la config debe ser 0600 (contiene el host y túneles)");
        }
    }
    println!("config doctor: OK");
    Ok(())
}

/// Genera el TOML a partir de la config privada del taller, en la salida estándar.
///
/// Solo lectura: no escribe nada ni toca `workspace-manager`. Es el paso manual de `S0`; el
/// auto-sync por hash llega con el transporte.
pub fn migrar(area: Option<&str>) -> anyhow::Result<()> {
    let raiz = match area {
        Some(a) => PathBuf::from(a),
        None => std::env::current_dir()?,
    };
    let taller = raiz.join("workspace-manager").join("config").join("taller.json");
    let texto = std::fs::read_to_string(&taller)
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", taller.display()))?;
    let json: serde_json::Value = serde_json::from_str(&texto)?;
    let host = json
        .get("host")
        .and_then(|h| h.as_str())
        .ok_or_else(|| anyhow::anyhow!("taller.json sin 'host'"))?;
    let dir = json
        .get("dirRemotoBase")
        .and_then(|d| d.as_str())
        .unwrap_or("~/taller");
    println!("# Generado desde workspace-manager/config/taller.json (solo lectura).");
    println!("[taller]");
    println!("host = \"{host}\"");
    println!("dir_remoto = \"{dir}\"");
    println!();
    println!("[analisis]");
    println!("# Lugar donde corre el análisis: el taller (VPS 89).");
    println!("lugar = \"taller\"");
    println!();
    println!("[disco]");
    println!("techo_gb = 16");
    println!("suelo_gb = 15");
    println!("tenedor_min_mb = 4096");
    println!();
    println!("proyectos_ignorados = [\"Agente\", \"data\", \"respaldos\", \"TRABAJOS CLIENTES\", \"opencode-propio*\", \".archivado\"]");
    Ok(())
}
