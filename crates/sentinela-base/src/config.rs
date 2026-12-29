//! Configuración global de sentinela (`~/.config/sentinela/config.toml`).
//!
//! [por que] Hay una sola fuente (el laptop) y el taller recibe una copia por hash. Un agente no
//! debe poder ejecutar contra un host que no sea el del taller: el archivo declara el host y el
//! mando se niega con cualquier otro.

use std::path::PathBuf;

/// Ruta de la config en el laptop. El taller usa la misma ruta bajo `$HOME` del usuario `dev`.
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

/// Error de lectura de `config.toml`: si falta, dice qué copiar y qué comandos públicos siguen disponibles.
fn error_lectura(ruta: &std::path::Path, e: &std::io::Error) -> anyhow::Error {
    if e.kind() == std::io::ErrorKind::NotFound {
        anyhow::anyhow!(
            "falta config.toml del taller en {}: copia config/config.global.ejemplo.toml o usa los comandos del perfil público (check, problemas, guardia)",
            ruta.display()
        )
    } else {
        anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display())
    }
}

/// Lo que la CLI necesita saber del taller, ya resuelto desde el TOML.
#[derive(Debug, Clone)]
pub struct Ajustes {
    pub lugar: String,
    pub host: String,
    /// `dedicado` (máquina solo para el taller) o `cohospedado` (comparte máquina con
    /// producción, p. ej. la VPS principal 66): decide cuotas y si el barrido puede tocar
    /// Docker (`§3.12` del plan). Sin la clave, `dedicado`.
    pub modo: String,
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
    let texto = std::fs::read_to_string(&ruta).map_err(|e| error_lectura(&ruta, &e))?;
    let valor: toml::Value = toml::from_str(&texto)?;
    let texto_de = |tabla: &str, clave: &str| {
        valor.get(tabla).and_then(|t| t.get(clave)).and_then(|v| v.as_str()).map(str::to_owned)
    };
    let host = texto_de("taller", "host")
        .ok_or_else(|| anyhow::anyhow!("falta [taller] host en {}", ruta.display()))?;
    Ok(Ajustes {
        lugar: texto_de("analisis", "lugar").unwrap_or_else(|| "taller".to_owned()),
        host,
        modo: texto_de("taller", "modo").unwrap_or_else(|| "dedicado".to_owned()),
        dir_remoto: texto_de("taller", "dir_remoto").unwrap_or_else(|| "~/taller".to_owned()),
        target_base: texto_de("taller", "target_base").unwrap_or_else(|| "/var/tmp/glory-target".to_owned()),
        lock: texto_de("taller", "lock").unwrap_or_else(|| "cm-heavy".to_owned()),
    })
}

/// Ruta del binario de cola: si `lock` ya es una ruta absoluta se usa tal cual; si no, vive en
/// `/usr/local/bin` (SG-71 REV-15: antes la ruta se componía a mano en tres sitios).
pub fn ruta_lock(lock: &str) -> String {
    if lock.starts_with('/') { lock.to_owned() } else { format!("/usr/local/bin/{lock}") }
}

/// Un texto de `[taller]` de la config viva, sin obligar a tocar `Ajustes` (SG-71 REV-14).
pub fn texto_taller(clave: &str) -> Option<String> {
    let texto = std::fs::read_to_string(ruta_config()).ok()?;
    let valor: toml::Value = toml::from_str(&texto).ok()?;
    valor.get("taller")?.get(clave)?.as_str().map(str::to_owned)
}

/// Repo de GitHub del que `self-install` baja los artefactos (`[taller] repo_gh`; SG-71 REV-14).
pub fn repo_gh() -> String { texto_taller("repo_gh").unwrap_or_else(|| "1ndoryu/sentinela".to_owned()) }

/// Carpeta temporal local: `[taller] dir_tmp` si está declarada; si no, `C:\tmp` en Windows cuando
/// existe (nunca `%TEMP%`, protocolo del área) y el temporal del sistema en el resto (SG-71 REV-14).
pub fn dir_temporal_local() -> std::path::PathBuf {
    if let Some(dir) = texto_taller("dir_tmp") { return std::path::PathBuf::from(dir); }
    let fija = std::path::PathBuf::from(r"C:\tmp");
    if fija.is_dir() { fija } else { std::env::temp_dir() }
}

/// Umbrales de `doctor` sobre disco y cola (`[disco]`; SG-71 REV-15). Sin claves: los valores de siempre.
#[derive(Debug, Clone, Copy)]
pub struct UmbralesDisco {
    pub aviso_gb: u64,
    pub objetivo_gb: u64,
    pub lentos_ventana: u64,
    pub lentos_min_s: u64,
    pub ram_min_mb: u64,
}

impl Default for UmbralesDisco {
    fn default() -> Self { Self { aviso_gb: 60, objetivo_gb: 80, lentos_ventana: 200, lentos_min_s: 300, ram_min_mb: 3072 } }
}

/// Lee `[disco]` con los defectos actuales cuando falta cada clave (SG-71 REV-15).
pub fn umbrales_disco() -> UmbralesDisco {
    let defecto = UmbralesDisco::default();
    let Ok(texto) = std::fs::read_to_string(ruta_config()) else { return defecto };
    let Ok(valor) = toml::from_str::<toml::Value>(&texto) else { return defecto };
    let disco = valor.get("disco");
    let entero = |clave: &str, defecto: u64| disco.and_then(|t| t.get(clave)).and_then(|v| v.as_integer()).filter(|n| *n >= 0).map(|n| n as u64).unwrap_or(defecto);
    UmbralesDisco {
        aviso_gb: entero("aviso_gb", defecto.aviso_gb),
        objetivo_gb: entero("objetivo_gb", defecto.objetivo_gb),
        lentos_ventana: entero("lentos_ventana", defecto.lentos_ventana),
        lentos_min_s: entero("lentos_min_s", defecto.lentos_min_s),
        ram_min_mb: entero("ram_min_mb", defecto.ram_min_mb),
    }
}

/// Claves de primer nivel que `sentinela` entiende en `config.toml`.
pub const CLAVES_RAIZ: &[&str] = &[
    "analisis", "taller", "disco", "guardia", "kaggle", "proyectos", "proyectos_ignorados", "plugins",
    // Lo que añade `config migrar --aplicar` con la config privada completa.
    "sync", "bd", "dev_publico", "registro", "taller_proyectos", "overflow", "local_ram", "protocolo",
    "respaldo_docs",
];

/// Valida que el TOML sea una tabla y que todas sus claves raíz sean conocidas.
pub fn validar_claves_raiz(texto: &str) -> anyhow::Result<()> {
    let valor: toml::Value = toml::from_str(texto)?;
    let raiz = valor
        .as_table()
        .ok_or_else(|| anyhow::anyhow!("el archivo no es una tabla TOML"))?;
    for clave in raiz.keys() {
        if !CLAVES_RAIZ.contains(&clave.as_str()) {
            anyhow::bail!("clave desconocida en la raíz: '{clave}' (válidas: {CLAVES_RAIZ:?})");
        }
    }
    validar_guardia(&valor)?;
    validar_kaggle(&valor)?;
    validar_protocolo(&valor)?;
    validar_respaldo_docs(&valor)?;
    Ok(())
}

/// `[respaldo_docs]` de `config.toml` (SG-210f): respaldo versionado en GitHub privado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RespaldoDocs {
    pub activo: bool,
    pub repo_protocolo: Option<String>,
    pub repo_agentes: Option<String>,
    /// Carpeta de los clones espejo; admite `~`.
    pub dir_espejo: String,
}

impl Default for RespaldoDocs {
    fn default() -> Self {
        Self {
            activo: false,
            repo_protocolo: None,
            repo_agentes: None,
            dir_espejo: "~/.local/share/sentinela/respaldos".to_owned(),
        }
    }
}

impl RespaldoDocs {
    /// Lee la tabla `[respaldo_docs]`; claves ausentes o inválidas caen al defecto.
    pub fn desde_tabla(tabla: &toml::Value) -> Self {
        let defecto = Self::default();
        let texto = |clave: &str| tabla.get(clave).and_then(toml::Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        Self {
            activo: tabla.get("activo").and_then(toml::Value::as_bool).unwrap_or(defecto.activo),
            repo_protocolo: texto("repo_protocolo"),
            repo_agentes: texto("repo_agentes"),
            dir_espejo: texto("dir_espejo").unwrap_or(defecto.dir_espejo),
        }
    }
}

/// Lee `[respaldo_docs]` de la config; `None` si la sección no existe (respaldo apagado).
pub fn respaldo_docs() -> Option<RespaldoDocs> {
    let texto = std::fs::read_to_string(ruta_config()).ok()?;
    let valor: toml::Value = toml::from_str(&texto).ok()?;
    valor.get("respaldo_docs").map(RespaldoDocs::desde_tabla)
}

/// SG-210f: valida `[respaldo_docs]` (repos privados de respaldo y espejo local).
fn validar_respaldo_docs(valor: &toml::Value) -> anyhow::Result<()> {
    let Some(tabla) = valor.get("respaldo_docs") else { return Ok(()); };
    let Some(tabla) = tabla.as_table() else { anyhow::bail!("[respaldo_docs] debe ser una tabla"); };
    let conocidas = ["activo", "repo_protocolo", "repo_agentes", "dir_espejo"];
    for clave in tabla.keys() {
        if !conocidas.contains(&clave.as_str()) {
            anyhow::bail!("clave desconocida en [respaldo_docs]: '{clave}' (válidas: {conocidas:?})");
        }
    }
    if let Some(v) = tabla.get("activo") {
        if !v.is_bool() { anyhow::bail!("[respaldo_docs] activo debe ser booleano"); }
    }
    for clave in ["repo_protocolo", "repo_agentes", "dir_espejo"] {
        if let Some(v) = tabla.get(clave) {
            let s = v.as_str().ok_or_else(|| anyhow::anyhow!("[respaldo_docs] {clave} debe ser texto"))?;
            if s.trim().is_empty() { anyhow::bail!("[respaldo_docs] {clave} no puede estar vacío"); }
        }
    }
    Ok(())
}

/// SG-210e: valida `[protocolo]` (topes de `AGENTS*.md`/skills y techos motivados).
fn validar_protocolo(valor: &toml::Value) -> anyhow::Result<()> {
    let Some(tabla) = valor.get("protocolo") else { return Ok(()); };
    let Some(tabla) = tabla.as_table() else { anyhow::bail!("[protocolo] debe ser una tabla"); };
    let conocidas = ["agents_max", "skill_max", "skill_aviso", "excepciones"];
    for clave in tabla.keys() {
        if !conocidas.contains(&clave.as_str()) {
            anyhow::bail!("clave desconocida en [protocolo]: '{clave}' (válidas: {conocidas:?})");
        }
    }
    for clave in ["agents_max", "skill_max", "skill_aviso"] {
        if let Some(v) = tabla.get(clave) {
            if !v.as_integer().is_some_and(|n| n >= 1) { anyhow::bail!("[protocolo] {clave} debe ser entero >= 1"); }
        }
    }
    if let Some(v) = tabla.get("excepciones") {
        let Some(mapa) = v.as_table() else { anyhow::bail!("[protocolo.excepciones] debe ser una tabla"); };
        for (clave, techo) in mapa {
            if !techo.as_integer().is_some_and(|n| n >= 1) { anyhow::bail!("[protocolo.excepciones] {clave} debe ser entero >= 1"); }
        }
    }
    Ok(())
}

/// SG-176 F1: valida `[kaggle]` (motor manual para entrenamientos y lotes largos).
fn validar_kaggle(valor: &toml::Value) -> anyhow::Result<()> {
    let Some(tabla) = valor.get("kaggle") else { return Ok(()); };
    let Some(tabla) = tabla.as_table() else { anyhow::bail!("[kaggle] debe ser una tabla"); };
    let conocidas = ["activo", "slug_prefijo", "gpu_por_defecto", "token_path"];
    for clave in tabla.keys() {
        if !conocidas.contains(&clave.as_str()) {
            anyhow::bail!("clave desconocida en [kaggle]: '{clave}' (válidas: {conocidas:?})");
        }
    }
    if let Some(v) = tabla.get("activo") {
        if !v.is_bool() { anyhow::bail!("[kaggle] activo debe ser booleano"); }
    }
    if let Some(v) = tabla.get("gpu_por_defecto") {
        if !v.is_bool() { anyhow::bail!("[kaggle] gpu_por_defecto debe ser booleano"); }
    }
    for clave in ["slug_prefijo", "token_path"] {
        if let Some(v) = tabla.get(clave) {
            let s = v.as_str().ok_or_else(|| anyhow::anyhow!("[kaggle] {clave} debe ser texto"))?;
            if s.trim().is_empty() { anyhow::bail!("[kaggle] {clave} no puede estar vacío"); }
        }
    }
    Ok(())
}

/// SG-187 F1: valida `[guardia]` y sus claves de cuota de pesados locales.
fn validar_guardia(valor: &toml::Value) -> anyhow::Result<()> {
    let Some(tabla) = valor.get("guardia") else { return Ok(()); };
    let Some(tabla) = tabla.as_table() else { anyhow::bail!("[guardia] debe ser una tabla"); };
    let conocidas = ["activo", "modo", "cuota_activa", "cuota_por_ventana", "cuota_ventana_min", "cuota_modo"];
    for clave in tabla.keys() {
        if !conocidas.contains(&clave.as_str()) {
            anyhow::bail!("clave desconocida en [guardia]: '{clave}' (válidas: {conocidas:?})");
        }
    }
    if let Some(v) = tabla.get("activo") {
        if !v.is_bool() { anyhow::bail!("[guardia] activo debe ser booleano"); }
    }
    if let Some(v) = tabla.get("modo") {
        let s = v.as_str().ok_or_else(|| anyhow::anyhow!("[guardia] modo debe ser texto"))?;
        if !matches!(s, "aviso" | "bloqueo") { anyhow::bail!("[guardia] modo inválido: '{s}' (aviso|bloqueo)"); }
    }
    if let Some(v) = tabla.get("cuota_activa") {
        if !v.is_bool() { anyhow::bail!("[guardia] cuota_activa debe ser booleano"); }
    }
    if let Some(v) = tabla.get("cuota_por_ventana") {
        if !v.as_integer().is_some_and(|n| n >= 1) { anyhow::bail!("[guardia] cuota_por_ventana debe ser entero >= 1"); }
    }
    if let Some(v) = tabla.get("cuota_ventana_min") {
        if !v.as_integer().is_some_and(|n| n >= 1) { anyhow::bail!("[guardia] cuota_ventana_min debe ser entero >= 1"); }
    }
    if let Some(v) = tabla.get("cuota_modo") {
        let s = v.as_str().ok_or_else(|| anyhow::anyhow!("[guardia] cuota_modo debe ser texto"))?;
        if !matches!(s, "aviso" | "bloqueo") { anyhow::bail!("[guardia] cuota_modo inválido: '{s}' (aviso|bloqueo)"); }
    }
    Ok(())
}

/// `sentinela config doctor`: existe, claves conocidas, permisos 0600 fuera de Windows.
pub fn doctor() -> anyhow::Result<()> {
    let ruta = ruta_config();
    println!("config: {}", ruta.display());
    let texto = std::fs::read_to_string(&ruta).map_err(|e| error_lectura(&ruta, &e))?;
    validar_claves_raiz(&texto)?;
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

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sg152_config_doctor_acepta_local_ram_y_rechaza_desconocida() {
        assert!(validar_claves_raiz("[local_ram]\nactivo = false\n").is_ok());
        assert!(validar_claves_raiz("[plugins.uno]\ncomando = [\"node\"]\n").is_ok());
        let err = validar_claves_raiz("[inventada]\nx = 1\n").unwrap_err().to_string();
        assert!(err.contains("inventada"), "{err}");
    }

    #[test]
    fn sg187_config_doctor_valida_cuota_de_guardia() {
        assert!(validar_claves_raiz("[guardia]\nactivo = true\nmodo = \"bloqueo\"\ncuota_activa = true\ncuota_por_ventana = 2\ncuota_ventana_min = 30\ncuota_modo = \"aviso\"\n").is_ok());
        for malo in [
            "[guardia]\ncuota_por_ventana = 0\n",
            "[guardia]\ncuota_ventana_min = 0\n",
            "[guardia]\ncuota_modo = \"raro\"\n",
            "[guardia]\ncuota_activa = \"si\"\n",
            "[guardia]\ninventada = 1\n",
        ] {
            assert!(validar_claves_raiz(malo).is_err(), "debió rechazar: {malo}");
        }
    }

    #[test]
    fn sg210e_config_doctor_valida_protocolo() {
        assert!(validar_claves_raiz("[protocolo]\nagents_max = 18000\nskill_max = 18000\nskill_aviso = 15000\n[protocolo.excepciones]\npc-control = 26000\n").is_ok());
        for malo in [
            "[protocolo]\ninventada = 1\n",
            "[protocolo]\nagents_max = 0\n",
            "[protocolo]\nskill_aviso = \"si\"\n",
            "[protocolo.excepciones]\npc-control = 0\n",
            "[protocolo.excepciones]\npc-control = \"mucho\"\n",
            "[protocolo]\nexcepciones = 3\n",
        ] {
            assert!(validar_claves_raiz(malo).is_err(), "debió rechazar: {malo}");
        }
    }

    #[test]
    fn sg210f_config_doctor_valida_respaldo_docs() {
        assert!(validar_claves_raiz("[respaldo_docs]\nactivo = true\nrepo_protocolo = \"https://github.com/x/area-trabajo-respaldo.git\"\nrepo_agentes = \"https://github.com/x/agentes-respaldo.git\"\ndir_espejo = \"~/.local/share/sentinela/respaldos\"\n").is_ok());
        for malo in [
            "[respaldo_docs]\ninventada = 1\n",
            "[respaldo_docs]\nactivo = \"si\"\n",
            "[respaldo_docs]\nrepo_protocolo = \"\"\n",
            "[respaldo_docs]\nrepo_agentes = 3\n",
            "[respaldo_docs]\ndir_espejo = \"  \"\n",
            "respaldo_docs = 3\n",
        ] {
            assert!(validar_claves_raiz(malo).is_err(), "debió rechazar: {malo}");
        }
        let Ok(doc) = toml::from_str::<toml::Value>("[respaldo_docs]\nactivo = true\nrepo_protocolo = \"r\"\n") else { return };
        let Some(tabla) = doc.get("respaldo_docs") else { return };
        let cfg = RespaldoDocs::desde_tabla(tabla);
        assert!(cfg.activo && cfg.repo_protocolo.as_deref() == Some("r") && cfg.repo_agentes.is_none());
        assert_eq!(cfg.dir_espejo, "~/.local/share/sentinela/respaldos");
    }

    #[test]
    fn sg176_config_doctor_valida_kaggle() {
        assert!(validar_claves_raiz("[kaggle]\nactivo = true\nslug_prefijo = \"sentinela\"\ngpu_por_defecto = true\ntoken_path = \"~/.kaggle/access_token\"\n").is_ok());
        for malo in [
            "[kaggle]\nactivo = \"si\"\n",
            "[kaggle]\ngpu_por_defecto = 1\n",
            "[kaggle]\nslug_prefijo = \"\"\n",
            "[kaggle]\ntoken_path = \"\"\n",
            "[kaggle]\ninventada = 1\n",
        ] {
            assert!(validar_claves_raiz(malo).is_err(), "debió rechazar: {malo}");
        }
    }
}
