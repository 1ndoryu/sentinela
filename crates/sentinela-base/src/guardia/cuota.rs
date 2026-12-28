/*! SG-187 F1: cuota configurable de comandos pesados locales.

[por que aquí y no en la guardia del taller] La cuota es política del portátil: se lee de
`[guardia]` en `config.toml`, se registra en `~/.local/share/sentinela/guardia-cuota.json` y se
prueba con reloj inyectable. La integración con `comprobar`/hooks/Capy llega en F2; este módulo
deja el contrato y el registro listos sin cambiar el bloqueo actual. */

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Cuota leída de `[guardia]`; sin claves o con valores inválidos usa los defaults seguros.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CuotaConfig {
    pub activa: bool,
    pub por_ventana: u32,
    pub ventana_min: u64,
    pub modo: String,
}

impl Default for CuotaConfig {
    fn default() -> Self {
        Self { activa: true, por_ventana: 1, ventana_min: 60, modo: "bloqueo".to_owned() }
    }
}

/// Motivo por el que la cuota rechaza un pesado local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BloqueoCuota {
    pub motivo: String,
    pub espera_s: u64,
    pub sugerencia: String,
}

/// Ruta del estado de la cuota, junto a la marca de la guardia.
pub fn ruta_estado() -> PathBuf {
    super::marca().with_file_name("guardia-cuota.json")
}

/// Lee `[guardia]` y devuelve la cuota; valores inválidos caen a los defaults seguros.
pub fn leer_cuota() -> CuotaConfig {
    let Ok(texto) = std::fs::read_to_string(crate::config::ruta_config()) else { return CuotaConfig::default(); };
    let Ok(valor) = toml::from_str::<toml::Value>(&texto) else { return CuotaConfig::default(); };
    let Some(tabla) = valor.get("guardia") else { return CuotaConfig::default(); };
    let defecto = CuotaConfig::default();
    let activa = tabla.get("cuota_activa").and_then(toml::Value::as_bool).unwrap_or(defecto.activa);
    let por_ventana = tabla.get("cuota_por_ventana").and_then(toml::Value::as_integer).filter(|n| *n >= 1).map(|n| n as u32).unwrap_or(defecto.por_ventana);
    let ventana_min = tabla.get("cuota_ventana_min").and_then(toml::Value::as_integer).filter(|n| *n >= 1).map(|n| n as u64).unwrap_or(defecto.ventana_min);
    let modo = tabla.get("cuota_modo").and_then(toml::Value::as_str).filter(|m| matches!(*m, "aviso" | "bloqueo")).unwrap_or(&defecto.modo).to_owned();
    CuotaConfig { activa, por_ventana, ventana_min, modo }
}

/// ¿Es un comando pesado local para la cuota? Las consultas ligeras (`--version`, `--help`) no.
pub fn es_pesado_local(comando: &[String]) -> bool {
    let limpios: Vec<String> = comando.iter().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
    let tokens = super::hook::desenvolver_prefijos(&limpios);
    let Some(primero_o) = tokens.first() else { return false; };
    let primero = super::base(primero_o);
    if matches!(primero.as_str(), "cargo" | "rustc") {
        if primero == "cargo" && tokens.get(1).is_some_and(|t| super::base(t) == "fmt") { return false; }
        return !super::es_consulta(tokens);
    }
    if super::PESADOS.contains(&primero.as_str()) { return true; }
    if matches!(primero.as_str(), "npm" | "npx" | "pnpm" | "yarn") { return super::npm_es_pesado(tokens); }
    if super::bloqueo_node_envuelto(tokens).is_some() { return true; }
    if super::en_node_bin(primero_o) { return true; }
    if matches!(primero.as_str(), "pip" | "pip3" | "pytest" | "uv" | "poetry" | "conda" | "mamba") {
        return true;
    }
    if matches!(primero.as_str(), "python" | "python3" | "py") {
        return !es_consulta_python(tokens) && !es_script_python(tokens);
    }
    false
}

fn es_consulta_python(tokens: &[String]) -> bool {
    tokens.iter().skip(1).any(|t| matches!(t.as_str(), "--version" | "-V" | "--help" | "-h"))
}

/// `python script.py` (sin `-m` ni `-c`) es un script ligero, como `node script.js`: no compila
/// ni instala. `pip`, `pytest`, `python -m pip` y `python -c` siguen siendo pesados.
fn es_script_python(tokens: &[String]) -> bool {
    let mut i = 1usize;
    while i < tokens.len() {
        let t = tokens[i].as_str();
        if matches!(t, "-B" | "-u" | "-O" | "-OO" | "-E" | "-s" | "-S" | "-I" | "-3" | "-2") { i += 1; continue; }
        if matches!(t, "-X" | "-W") { i += 2; continue; }
        if t.starts_with('-') { return false; }
        return t.ends_with(".py") || t.ends_with(".pyw");
    }
    false
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct EstadoCuota {
    eventos: Vec<u64>,
}

fn leer_eventos(ruta: &Path) -> Vec<u64> {
    let Ok(texto) = std::fs::read_to_string(ruta) else { return Vec::new(); };
    let Ok(estado) = serde_json::from_str::<EstadoCuota>(&texto) else { return Vec::new(); };
    estado.eventos
}

fn guardar_eventos(ruta: &Path, eventos: &[u64]) -> anyhow::Result<()> {
    if let Some(p) = ruta.parent() { std::fs::create_dir_all(p)?; }
    let tmp = ruta.with_extension(format!("tmp-{}", std::process::id()));
    let cuerpo = serde_json::to_vec(&EstadoCuota { eventos: eventos.to_vec() })?;
    std::fs::write(&tmp, cuerpo)?;
    if std::fs::rename(&tmp, ruta).is_err() {
        let _ = std::fs::remove_file(ruta); // en Windows rename no reemplaza: borrar el destino es parte del fallback
        std::fs::rename(&tmp, ruta)?;
    }
    Ok(())
}

fn registrar_auditoria(ruta_log: &Path, ahora: u64, resultado: &str, comando: &str) {
    let proyecto = std::env::current_dir().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "-".to_owned());
    use std::io::Write;
    if let Some(p) = ruta_log.parent() { let _ = std::fs::create_dir_all(p); } // auditoria best-effort: sin carpeta no se registra, pero no bloquea
    let limpio: String = comando.chars().map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c }).collect();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(ruta_log) {
        let _ = writeln!(f, "{ahora}\t{resultado}\t{proyecto}\t{limpio}"); // log best-effort: un fallo de escritura no cambia la decision
    }
}

/// Intenta consumir cuota para un comando pesado local en el instante `ahora` (epoch s).
pub fn permitir_en(ruta: &Path, comando: &[String], ahora: u64, cfg: &CuotaConfig) -> Result<(), BloqueoCuota> {
    if !cfg.activa { return Ok(()); }
    let ventana_s = cfg.ventana_min.saturating_mul(60);
    let por_ventana = cfg.por_ventana.max(1) as usize;
    let mut eventos = leer_eventos(ruta);
    eventos.retain(|t| ahora.saturating_sub(*t) < ventana_s);
    if eventos.len() >= por_ventana {
        let mas_viejo = eventos.iter().copied().min().unwrap_or(ahora);
        let espera_s = ventana_s.saturating_sub(ahora.saturating_sub(mas_viejo)).max(1);
        let motivo = format!("cuota de pesados locales agotada ({por_ventana} por {} min); espera {espera_s} s", cfg.ventana_min);
        let sugerencia = "sentinela run --colab -- <comando> (o espera a la próxima ventana)".to_owned();
        registrar_auditoria(&ruta.with_file_name("guardia-cuota.log"), ahora, "rechazado", &comando.join(" "));
        return Err(BloqueoCuota { motivo, espera_s, sugerencia });
    }
    eventos.push(ahora);
    let _ = guardar_eventos(ruta, &eventos); // estado best-effort: si no persiste, la cuota sigue siendo segura en memoria
    registrar_auditoria(&ruta.with_file_name("guardia-cuota.log"), ahora, "permitido", &comando.join(" "));
    Ok(())
}

/// Reloj real en segundos epoch, inyectable en pruebas vía `permitir_en`.
pub fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Como `permitir_en` con el reloj del sistema y la config viva.
pub fn permitir(comando: &[String]) -> Result<(), BloqueoCuota> {
    permitir_en(&ruta_estado(), comando, ahora(), &leer_cuota())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn caja(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sentinela-sg187-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn sg187_cuota_permite_uno_y_rechaza_el_segundo_en_la_ventana() {
        let dir = caja("cuota");
        let ruta = dir.join("guardia-cuota.json");
        let cfg = CuotaConfig { activa: true, por_ventana: 1, ventana_min: 1, modo: "bloqueo".into() };
        let cmd = vec!["cargo".to_owned(), "build".to_owned()];
        assert!(permitir_en(&ruta, &cmd, 1_000, &cfg).is_ok());
        let err = permitir_en(&ruta, &cmd, 1_030, &cfg).unwrap_err();
        assert_eq!(err.espera_s, 30);
        assert!(err.motivo.contains("cuota"));
        assert!(permitir_en(&ruta, &cmd, 1_060, &cfg).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg187_cuota_persiste_tras_reinicio() {
        let dir = caja("persiste");
        let ruta = dir.join("guardia-cuota.json");
        let cfg = CuotaConfig { activa: true, por_ventana: 1, ventana_min: 1, modo: "bloqueo".into() };
        let cmd = vec!["pip".to_owned(), "install".to_owned(), "x".to_owned()];
        assert!(permitir_en(&ruta, &cmd, 1_000, &cfg).is_ok());
        assert!(permitir_en(&ruta, &cmd, 1_001, &cfg).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg187_clasifica_pesados_locales_sin_consultas() {
        let c = |v: &[&str]| es_pesado_local(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(c(&["cargo", "build"]));
        assert!(!c(&["cargo", "--version"]));
        assert!(!c(&["python", "script.py"]));
        assert!(!c(&["python", "--version"]));
        assert!(c(&["npm", "test"]));
        assert!(!c(&["echo", "hola"]));
    }

    #[test]
    fn python_script_es_ligero_y_pip_o_modulo_siguen_pesados() {
        let c = |v: &[&str]| es_pesado_local(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(!c(&["python", "scripts/bench/bench_competidores.py"]));
        assert!(!c(&["python3", "-B", "scripts/bench/pruebas_bench_competidores.py"]));
        assert!(!c(&["py", "-3", "scripts/bench/bench_v1.py"]));
        assert!(c(&["python", "-m", "pip", "install", "x"]));
        assert!(c(&["python", "-m", "pytest"]));
        assert!(c(&["python", "-c", "print(1)"]));
        assert!(c(&["pip", "install", "x"]));
        assert!(c(&["pytest"]));
    }
}
