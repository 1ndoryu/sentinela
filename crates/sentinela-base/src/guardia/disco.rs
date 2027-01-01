/*! SG-187 F2: protección de disco hardcodeada para pesados locales.

[por que hardcodeada] La cuota se ajusta en `config.toml`, pero el disco del portátil no se
negocia: un pesado local solo puede escribir target/caché en `R:` (con sesión montada, espacio y
RAM mínimos). Ni la config ni `SENTINELA_PASAR=1` desactivan esta comprobación. Los remotos
(66/Colab) no pasan por aquí. */

use std::path::{Component, Path, PathBuf};

/// Única unidad permitida para targets/cachés de un pesado local.
pub const LETRA_RAM: &str = "R:";
/// Mínimo duro de espacio libre en `R:` antes de arrancar un pesado local.
pub const MIN_ESPACIO_R_GB: f64 = 0.5;
/// Mínimo duro de RAM libre en el portátil antes de arrancar un pesado local.
pub const MIN_RAM_GB: f64 = 4.0;

/// Motivo por el que el guard de disco rechaza un pesado local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BloqueoDisco {
    pub motivo: String,
    pub sugerencia: String,
}

/// Entorno de disco; en producción se mide, en pruebas se inyecta.
#[derive(Debug, Clone)]
pub struct EntornoDisco {
    pub letra_ram: String,
    pub sesion_ram: bool,
    pub libre_ram_gb: Option<f64>,
    pub ram_libre_gb: Option<f64>,
    pub cwd: PathBuf,
}

impl EntornoDisco {
    pub fn real(cwd: Option<&Path>) -> Self {
        let letra = LETRA_RAM.to_owned();
        let sesion = Path::new(&format!("{}\\target", letra)).is_dir();
        let libre = if sesion { espacio_libre_gb(&letra) } else { None };
        let ram = ram_libre_gb();
        let cwd = cwd.map(Path::to_path_buf)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        Self { letra_ram: letra, sesion_ram: sesion, libre_ram_gb: libre, ram_libre_gb: ram, cwd }
    }
}

/// Revisa un comando pesado local con un entorno inyectado (pruebas).
pub fn revisar_con(comando: &[String], env: &EntornoDisco) -> Option<BloqueoDisco> {
    let efectivo = super::hook::desenvolver_prefijos(comando);
    if !super::cuota::es_pesado_local(efectivo) { return None; }
    let destinos = destinos_de(comando, efectivo, env);
    if destinos.is_empty() { return Some(bloqueo_sin_destino()); }
    for destino in destinos {
        if let Some(b) = revisar_destino(&destino, env) { return Some(b); }
    }
    None
}

/// Revisa un texto de shell completo (segmentos, subshells y `heavy`), saltando `sentinela run`.
pub fn revisar_texto(texto: &str, cwd: Option<&Path>) -> Option<BloqueoDisco> {
    revisar_texto_con(texto, &EntornoDisco::real(cwd))
}

/// Como `revisar_texto` con entorno inyectado.
pub fn revisar_texto_con(texto: &str, env: &EntornoDisco) -> Option<BloqueoDisco> {
    for segmento in super::hook::segmentos(texto) {
        let tokens = super::hook::tokenizar(&segmento);
        let efectivo = super::hook::desenvolver_prefijos(&tokens);
        if efectivo.is_empty() { continue; }
        // `sentinela run` (66/Colab) no toca el disco del portátil.
        if super::payload::payload_run_colab(efectivo).is_some() { continue; }
        if let Some(sub) = super::payload::payload_heavy(efectivo) {
            if let Some(b) = revisar_texto_con(&sub, env) { return Some(b); }
            continue;
        }
        if super::cuota::es_pesado_local(efectivo) {
            if let Some(b) = revisar_con(&tokens, env) { return Some(b); }
        }
        if let Some(sub) = super::hook::payload_subshell(efectivo) {
            if let Some(b) = revisar_texto_con(&sub, env) { return Some(b); }
        }
    }
    None
}

/// Evalúa un pesado local: primero disco (duro), luego cuota (configurable).
pub fn evaluar_pesado_local(comando: &[String], cwd: Option<&Path>) -> Option<super::Bloqueo> {
    let cfg = super::cuota::leer_cuota();
    evaluar_pesado_local_con(comando, &cfg, &super::cuota::ruta_estado(), super::cuota::ahora(), &EntornoDisco::real(cwd))
}

/// Como `evaluar_pesado_local` con cuota, reloj y entorno inyectados (pruebas).
pub fn evaluar_pesado_local_con(
    comando: &[String], cfg: &super::cuota::CuotaConfig, ruta: &Path, ahora: u64, env: &EntornoDisco,
) -> Option<super::Bloqueo> {
    let efectivo = super::hook::desenvolver_prefijos(comando);
    if !super::cuota::es_pesado_local(efectivo) { return None; }
    if let Some(b) = revisar_con(comando, env) {
        return Some(super::Bloqueo { regla: "guardia-disco", motivo: b.motivo, sugerencia: b.sugerencia });
    }
    match super::cuota::permitir_en(ruta, efectivo, ahora, cfg) {
        Ok(()) => None,
        Err(b) => Some(super::Bloqueo { regla: "guardia-cuota", motivo: b.motivo, sugerencia: b.sugerencia }),
    }
}

fn destinos_de(comando: &[String], efectivo: &[String], env: &EntornoDisco) -> Vec<PathBuf> {
    let Some(primero_o) = efectivo.first() else { return Vec::new(); };
    let primero = super::base(primero_o);
    let mut destinos = Vec::new();
    let asignacion = |var: &str| -> Option<String> {
        let pref = format!("{var}=");
        comando.iter().find_map(|t| t.strip_prefix(&pref).map(str::to_owned))
    };
    if matches!(primero.as_str(), "cargo" | "rustc") {
        if let Some(v) = asignacion("CARGO_TARGET_DIR") { destinos.push(PathBuf::from(v)); }
        if let Some(v) = flag_valor(efectivo, "--target-dir") { destinos.push(PathBuf::from(v)); }
        if let Some(v) = asignacion("CARGO_HOME") { destinos.push(PathBuf::from(v)); }
        if destinos.is_empty() { destinos.push(env.cwd.join("target")); }
        return destinos;
    }
    if matches!(primero.as_str(), "python" | "python3" | "py") {
        if let Some(v) = asignacion("PYTHONPYCACHEPREFIX") { destinos.push(PathBuf::from(v)); }
        else if efectivo.iter().any(|t| t == "-B") || asignacion("PYTHONDONTWRITEBYTECODE").is_some() { destinos.push(env.cwd.clone()); }
        else { destinos.push(env.cwd.join("__pycache__")); }
        return destinos;
    }
    if matches!(primero.as_str(), "pip" | "pip3" | "pytest" | "uv" | "poetry" | "conda" | "mamba") {
        for var in ["PIP_CACHE_DIR", "UV_CACHE_DIR", "POETRY_CACHE_DIR", "CONDA_PKGS_DIRS"] {
            if let Some(v) = asignacion(var) { destinos.push(PathBuf::from(v)); }
        }
        if destinos.is_empty() { destinos.push(env.cwd.clone()); }
        return destinos;
    }
    if matches!(primero.as_str(), "npm" | "npx" | "pnpm" | "yarn")
        || super::bloqueo_node_envuelto(efectivo).is_some()
        || super::en_node_bin(primero_o)
    {
        destinos.push(env.cwd.clone());
        for var in ["npm_config_cache", "YARN_CACHE_FOLDER", "PNPM_HOME"] {
            if let Some(v) = asignacion(var) { destinos.push(PathBuf::from(v)); }
        }
        return destinos;
    }
    if super::PESADOS.contains(&primero.as_str()) { destinos.push(env.cwd.clone()); }
    destinos
}

fn flag_valor(tokens: &[String], flag: &str) -> Option<String> {
    let pref = format!("{flag}=");
    let mut i = 0usize;
    while i < tokens.len() {
        if tokens[i] == flag { return tokens.get(i + 1).cloned(); }
        if let Some(v) = tokens[i].strip_prefix(&pref) {
            if !v.is_empty() { return Some(v.to_owned()); }
        }
        i += 1;
    }
    None
}

fn resolver_destino(destino: &Path, cwd: &Path) -> PathBuf {
    let mut out = cwd.to_path_buf();
    for comp in destino.components() {
        match comp {
            Component::Normal(s) => out.push(s),
            Component::CurDir => {}
            Component::ParentDir => { out.pop(); }
            _ => return out,
        }
    }
    out
}

fn revisar_destino(destino: &Path, env: &EntornoDisco) -> Option<BloqueoDisco> {
    let crudo = destino.to_string_lossy().replace('\\', "/");
    if crudo.is_empty() { return Some(bloqueo_sin_destino()); }
    let normalizado = PathBuf::from(&crudo);
    let tiene_unidad = crudo.len() >= 2 && crudo.as_bytes()[1] == b':';
    let abs = if tiene_unidad && !crudo[2..].starts_with('/') {
        PathBuf::from(format!("{}/{}", &crudo[..2], &crudo[2..]))
    } else if tiene_unidad || normalizado.is_absolute() {
        normalizado
    } else {
        resolver_destino(&normalizado, &env.cwd)
    };
    if abs.components().any(|c| matches!(c, Component::ParentDir)) {
        return Some(BloqueoDisco {
            motivo: format!("destino con '..' no permitido: {crudo}"),
            sugerencia: "usa una ruta absoluta bajo R:".to_owned(),
        });
    }
    let texto = abs.to_string_lossy().replace('\\', "/");
    let unidad = texto.get(0..2).map(|s| s.to_ascii_uppercase());
    let letra = env.letra_ram.trim_end_matches(['\\', '/']).to_ascii_uppercase();
    if unidad.as_deref() != Some(letra.as_str()) {
        return Some(BloqueoDisco {
            motivo: format!("destino {texto} fuera de {letra}: no se escriben targets/cachés pesados en C: ni en otros discos"),
            sugerencia: "usa `sentinela run --colab -- ...` o `sentinela cargo ...` (taller); si es local, apunta CARGO_TARGET_DIR/PYTHONPYCACHEPREFIX a R:".to_owned(),
        });
    }
    if !env.sesion_ram {
        return Some(BloqueoDisco {
            motivo: format!("destino {texto} en {letra} pero la sesión RAM no está montada"),
            sugerencia: "sentinela ram up (o usa `sentinela run --colab -- ...` / `sentinela cargo ...`)".to_owned(),
        });
    }
    let Some(libre) = env.libre_ram_gb else {
        return Some(BloqueoDisco {
            motivo: format!("no se pudo medir el espacio libre en {letra}"),
            sugerencia: "revisa `sentinela ram status` o usa `sentinela run --colab -- ...`".to_owned(),
        });
    };
    if libre < MIN_ESPACIO_R_GB {
        return Some(BloqueoDisco {
            motivo: format!("{letra} con {libre:.2} GB libres (< mínimo duro {MIN_ESPACIO_R_GB:.1} GB)"),
            sugerencia: "libera espacio en R: o usa `sentinela run --colab -- ...`".to_owned(),
        });
    }
    let Some(ram) = env.ram_libre_gb else {
        return Some(BloqueoDisco {
            motivo: "no se pudo medir la RAM libre del portátil".to_owned(),
            sugerencia: "usa `sentinela run --colab -- ...` o `sentinela cargo ...`".to_owned(),
        });
    };
    if ram < MIN_RAM_GB {
        return Some(BloqueoDisco {
            motivo: format!("RAM libre {ram:.2} GB (< mínimo duro {MIN_RAM_GB:.1} GB)"),
            sugerencia: "cierra procesos o usa `sentinela run --colab -- ...`".to_owned(),
        });
    }
    None
}

fn bloqueo_sin_destino() -> BloqueoDisco {
    BloqueoDisco {
        motivo: "pesado local sin destino seguro en R:".to_owned(),
        sugerencia: "usa `sentinela run --colab -- ...` o `sentinela cargo ...`; si es local, define CARGO_TARGET_DIR=R:\\target\\<proyecto>".to_owned(),
    }
}

#[cfg(windows)]
fn espacio_libre_gb(letra: &str) -> Option<f64> {
    use sysinfo::Disks;
    let prefijo = format!("{}\\", letra.trim_end_matches(['\\', '/']).to_ascii_uppercase());
    let discos = Disks::new_with_refreshed_list();
    discos.list().iter()
        .find(|d| d.mount_point().to_string_lossy().to_ascii_uppercase().starts_with(&prefijo))
        .map(|d| d.available_space() as f64 / 1_073_741_824.0)
        .or_else(|| espacio_fsutil_gb(letra))
}

#[cfg(not(windows))]
fn espacio_libre_gb(_letra: &str) -> Option<f64> { None }

#[cfg(windows)]
fn espacio_fsutil_gb(letra: &str) -> Option<f64> {
    let raiz = format!("{}\\", letra.trim_end_matches(['\\', '/']).to_ascii_uppercase());
    let salida = std::process::Command::new("fsutil").args(["volume", "diskfree", &raiz]).output().ok()?;
    if !salida.status.success() { return None; }
    parsear_fsutil_gb(&String::from_utf8_lossy(&salida.stdout))
}

#[cfg(windows)]
fn parsear_fsutil_gb(texto: &str) -> Option<f64> {
    for linea in texto.lines() {
        let Some((etiqueta, resto)) = linea.split_once(':') else { continue; };
        let baja = etiqueta.to_ascii_lowercase();
        let es_libre = (baja.contains("libres") || baja.contains("free"))
            && !baja.contains("cuota") && !baja.contains("quota");
        if !es_libre { continue; }
        let digitos: String = resto.split('(').next().unwrap_or("").chars()
            .filter(|c| c.is_ascii_digit()).collect();
        if let Ok(bytes) = digitos.parse::<u64>() {
            return Some(bytes as f64 / 1_073_741_824.0);
        }
    }
    None
}

#[cfg(windows)]
fn ram_libre_gb() -> Option<f64> {
    use sysinfo::{MemoryRefreshKind, RefreshKind, System};
    let sys = System::new_with_specifics(RefreshKind::nothing().with_memory(MemoryRefreshKind::everything()));
    let bytes = sys.available_memory();
    (bytes > 0).then_some(bytes as f64 / 1_073_741_824.0)
}

#[cfg(not(windows))]
fn ram_libre_gb() -> Option<f64> { None }

#[cfg(test)]
mod pruebas {
    use super::*;

    fn entorno() -> EntornoDisco {
        EntornoDisco {
            letra_ram: "R:".to_owned(),
            sesion_ram: true,
            libre_ram_gb: Some(10.0),
            ram_libre_gb: Some(8.0),
            cwd: PathBuf::from("C:/repo"),
        }
    }

    fn v(s: &[&str]) -> Vec<String> { s.iter().map(|x| (*x).to_owned()).collect() }

    #[test]
    fn sg187_disco_rechaza_target_en_c_y_permite_r_con_sesion() {
        let env = entorno();
        let malo = v(&["cargo", "build"]);
        let b = revisar_con(&malo, &env).unwrap_or_else(|| panic!("debió rechazar target por defecto en C:"));
        assert!(b.motivo.contains("fuera de R:") || b.motivo.contains("C:"), "{}", b.motivo);
        let bueno = v(&["CARGO_TARGET_DIR=R:\\target\\demo", "cargo", "build"]);
        assert!(revisar_con(&bueno, &env).is_none(), "R: con sesión y espacio debe permitir");
    }

    #[test]
    fn sg187_disco_exige_sesion_espacio_y_ram_minimos() {
        let cmd = v(&["CARGO_TARGET_DIR=R:\\target\\demo", "cargo", "build"]);
        let mut env = entorno();
        env.sesion_ram = false;
        assert!(revisar_con(&cmd, &env).is_some(), "sin sesión RAM no");
        env.sesion_ram = true;
        env.libre_ram_gb = Some(0.1);
        assert!(revisar_con(&cmd, &env).is_some(), "sin espacio mínimo no");
        env.libre_ram_gb = Some(10.0);
        env.ram_libre_gb = Some(2.0);
        assert!(revisar_con(&cmd, &env).is_some(), "sin RAM mínima no");
    }

    #[test]
    fn sg187_disco_python_requiere_cache_en_r_y_no_bloquea_consultas() {
        let env = entorno();
        let malo = v(&["python", "-m", "pip", "install", "x"]);
        assert!(revisar_con(&malo, &env).is_some(), "python -m pip sin cache en R: no");
        let bueno = v(&["PYTHONPYCACHEPREFIX=R:\\pycache", "python", "-m", "pip", "install", "x"]);
        assert!(revisar_con(&bueno, &env).is_none(), "python con cache en R: sí");
        assert!(revisar_con(&v(&["python", "script.py"]), &env).is_none(), "script ligero no toca disco");
        assert!(revisar_con(&v(&["python", "--version"]), &env).is_none());
        assert!(revisar_con(&v(&["cargo", "--version"]), &env).is_none());
    }

    #[test]
    fn sg187_cuota_permite_primero_y_rechaza_segundo_con_disco_ok() {
        let dir = std::env::temp_dir().join(format!("sentinela-sg187-f2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let ruta = dir.join("guardia-cuota.json");
        let cfg = super::super::cuota::CuotaConfig { activa: true, por_ventana: 1, ventana_min: 60, modo: "bloqueo".into() };
        let env = entorno();
        let cmd = v(&["CARGO_TARGET_DIR=R:\\target\\demo", "cargo", "build"]);
        assert!(evaluar_pesado_local_con(&cmd, &cfg, &ruta, 1_000, &env).is_none(), "primer pesado permitido");
        let b = evaluar_pesado_local_con(&cmd, &cfg, &ruta, 1_030, &env).unwrap_or_else(|| panic!("segundo debió rechazarse"));
        assert!(b.motivo.contains("cuota"), "{}", b.motivo);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg187_cuota_python_y_consulta_ligera_no_consumen() {
        let dir = std::env::temp_dir().join(format!("sentinela-sg187-f2-py-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let ruta = dir.join("guardia-cuota.json");
        let cfg = super::super::cuota::CuotaConfig { activa: true, por_ventana: 1, ventana_min: 60, modo: "bloqueo".into() };
        let env = entorno();
        let ligero = v(&["python", "--version"]);
        assert!(evaluar_pesado_local_con(&ligero, &cfg, &ruta, 1_000, &env).is_none());
        assert!(!ruta.exists(), "consulta ligera no debe crear estado de cuota");
        let script = v(&["python", "script.py"]);
        assert!(evaluar_pesado_local_con(&script, &cfg, &ruta, 1_000, &env).is_none());
        assert!(!ruta.exists(), "un script ligero no debe crear estado de cuota");
        let py = v(&["PYTHONPYCACHEPREFIX=R:\\pycache", "python", "-m", "pip", "install", "x"]);
        assert!(evaluar_pesado_local_con(&py, &cfg, &ruta, 1_000, &env).is_none());
        let b = evaluar_pesado_local_con(&py, &cfg, &ruta, 1_030, &env).unwrap_or_else(|| panic!("segundo python debió rechazarse"));
        assert!(b.motivo.contains("cuota"), "{}", b.motivo);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg187_disco_no_se_salta_con_texto_de_bypass() {
        let env = entorno();
        let b = revisar_texto_con("SENTINELA_PASAR=1 cargo build", &env).unwrap_or_else(|| panic!("el bypass no debe saltar el disco"));
        assert!(b.motivo.contains("fuera de R:") || b.motivo.contains("C:"), "{}", b.motivo);
        assert!(revisar_texto_con("sentinela run --colab -- cargo build", &env).is_none());
    }
}
