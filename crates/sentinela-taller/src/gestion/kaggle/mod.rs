/*! SG-176 F1: Kaggle GPU como motor manual para entrenamientos y lotes largos.

[por que manual] Kaggle arranca en batch (30–60 s) y tiene cuota semanal: nunca entra en la
cascada automática de `sentinela cargo`/`test`. Solo se usa cuando un agente o la usuaria
elige `sentinela kaggle …`.

[por que aquí] La capa pública no debe conocer Kaggle; todo vive en `sentinela-taller` y la
config se lee de `[kaggle]`. El token se lee de `~/.kaggle/access_token` y nunca se imprime. */

pub mod api;
pub mod espera;

use std::path::{Path, PathBuf};

use super::diagnostico::Comprobacion;
use crate::taller::KaggleCfg;

/// Ruta del token: expande `~` y `~\` con el home del usuario.
pub fn ruta_token(cfg: &KaggleCfg) -> PathBuf {
    let crudo = cfg.token_path.trim();
    if crudo == "~" {
        return casa().unwrap_or_else(|| PathBuf::from("~"));
    }
    if let Some(resto) = crudo.strip_prefix("~/").or_else(|| crudo.strip_prefix("~\\")) {
        if let Some(casa) = casa() {
            return expandir_bajo_casa(casa, resto);
        }
    }
    PathBuf::from(crudo)
}

fn expandir_bajo_casa(mut casa: PathBuf, resto: &str) -> PathBuf {
    for comp in Path::new(resto).components() {
        match comp {
            std::path::Component::Normal(s) => casa.push(s),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => { casa.pop(); }
            _ => return PathBuf::from(resto),
        }
    }
    casa
}

fn casa() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

/// Lee y valida el token `KGAT_<32 hex>`; el mensaje de error nunca incluye el valor.
pub fn leer_token(ruta: &Path) -> anyhow::Result<String> {
    let texto = std::fs::read_to_string(ruta).map_err(|e| {
        anyhow::anyhow!("no se pudo leer el token de Kaggle en {}: {e}", ruta.display())
    })?;
    let token = texto.trim().to_owned();
    if token.is_empty() {
        anyhow::bail!("el token de Kaggle en {} está vacío", ruta.display());
    }
    let formato_ok = token.starts_with("KGAT_")
        && token.len() == 37
        && token[5..].chars().all(|c| c.is_ascii_hexdigit());
    if !formato_ok {
        anyhow::bail!("el token de Kaggle en {} no tiene el formato KGAT_<32 hex>", ruta.display());
    }
    Ok(token)
}

/// Usuario de Kaggle: `KAGGLE_USERNAME` o `access_token_cache.json` junto al token.
pub fn usuario(ruta_token: &Path) -> anyhow::Result<String> {
    if let Ok(u) = std::env::var("KAGGLE_USERNAME") {
        let u = u.trim();
        if !u.is_empty() {
            return Ok(u.to_owned());
        }
    }
    let cache = ruta_token
        .parent()
        .map(|p| p.join("access_token_cache.json"))
        .unwrap_or_else(|| PathBuf::from("access_token_cache.json"));
    let texto = std::fs::read_to_string(&cache).map_err(|_| {
        anyhow::anyhow!("no se pudo leer {} para detectar el usuario; define KAGGLE_USERNAME", cache.display())
    })?;
    let valor: serde_json::Value = serde_json::from_str(&texto)
        .map_err(|e| anyhow::anyhow!("{} no es JSON válido: {e}", cache.display()))?;
    for clave in ["username", "userName", "user_name"] {
        if let Some(u) = valor.get(clave).and_then(|v| v.as_str()) {
            let u = u.trim();
            if !u.is_empty() {
                return Ok(u.to_owned());
            }
        }
    }
    anyhow::bail!("no se encontró usuario en {}; define KAGGLE_USERNAME", cache.display())
}

#[cfg(unix)]
fn permisos_token(ruta: &Path) -> anyhow::Result<String> {
    use std::os::unix::fs::PermissionsExt;
    let modo = std::fs::metadata(ruta)?.permissions().mode() & 0o777;
    if modo != 0o600 {
        anyhow::bail!("permisos {modo:o} en {}: el token de Kaggle debe ser 0600", ruta.display());
    }
    Ok("0600".to_owned())
}

#[cfg(not(unix))]
fn permisos_token(_ruta: &Path) -> anyhow::Result<String> {
    Ok("no verificables en Windows".to_owned())
}

/// Valida token, permisos y usuario; devuelve una línea sin el token.
pub fn diagnosticar(cfg: &KaggleCfg) -> anyhow::Result<String> {
    let ruta = ruta_token(cfg);
    leer_token(&ruta)?;
    let usuario = usuario(&ruta)?;
    let permisos = permisos_token(&ruta)?;
    Ok(format!(
        "token OK (usuario={usuario}, permisos={permisos}) | config: {} | manual: entrenamientos/lotes largos",
        if cfg.activo { "activo" } else { "inactivo (sin [kaggle])" }
    ))
}

/// `sentinela kaggle doctor`: valida credenciales y usuario; `0` OK, `1` fallo, `2` sin config.
pub fn doctor() -> i32 {
    let ajustes = match crate::config::ajustes() {
        Ok(a) => a,
        Err(e) => { eprintln!("sentinela kaggle doctor: {e}"); return 2; }
    };
    let taller = match crate::taller::leer(&ajustes) {
        Ok(t) => t,
        Err(e) => { eprintln!("sentinela kaggle doctor: {e}"); return 2; }
    };
    match diagnosticar(&taller.kaggle) {
        Ok(detalle) => { println!("kaggle: {detalle}"); 0 }
        Err(e) => { eprintln!("kaggle: {e}"); 1 }
    }
}

/// Comprobación para `sentinela doctor`: inactivo no falla; activo exige credenciales sanas.
pub fn comprobar(cfg: &KaggleCfg) -> Comprobacion {
    if !cfg.activo {
        return Comprobacion { nombre: "kaggle".into(), ok: true, detalle: "inactivo (sin [kaggle])".into() };
    }
    match diagnosticar(cfg) {
        Ok(detalle) => Comprobacion { nombre: "kaggle".into(), ok: true, detalle },
        Err(e) => Comprobacion { nombre: "kaggle".into(), ok: false, detalle: e.to_string() },
    }
}

/// Línea de `sentinela ruta`: Kaggle siempre aparece como manual, nunca en la cascada.
pub fn linea_ruta(cfg: &KaggleCfg) -> String {
    format!(
        "kaggle-gpu (manual: entrenamientos/lotes largos) | {} | nunca en cascada automática",
        if cfg.activo { "activo" } else { "inactivo (sin [kaggle])" }
    )
}

/// Nota fija de `sentinela uso --motores`.
pub fn linea_uso() -> &'static str {
    "kaggle-gpu: manual (solo entrenamientos y lotes largos; nunca en cascada automática)"
}

/// Nota para `sentinela reglas --para-agentes` (solo perfil taller).
pub fn nota_para_agentes() -> &'static str {
    "\n# Kaggle GPU manual (SG-176)\n- `sentinela kaggle doctor|push|status|output`: solo entrenamientos ML/IA largos o procesos GPU que requieran estabilidad hasta 9–12 h sin cortes; nunca para `cargo` ni tests cortos; requiere `[kaggle]` activo y token `~/.kaggle/access_token` (nunca se imprime).\n- `push --esperar-gpu`: espera como máximo 5 min a que Kaggle asigne GPU; si no, intenta otra cosa u otro medio (Colab GPU, CPU, reintentar más tarde).\n"
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn cfg_con(ruta: &Path) -> KaggleCfg {
        KaggleCfg { activo: true, token_path: ruta.display().to_string(), ..KaggleCfg::default() }
    }

    fn preparar_dir(nombre: &str, token: &str, usuario: &str) -> Option<PathBuf> {
        let dir = std::env::temp_dir().join(format!("sentinela-kaggle-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        if std::fs::create_dir_all(&dir).is_err() { return None; }
        let ruta = dir.join("access_token");
        if std::fs::write(&ruta, token).is_err() { return None; }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&ruta, std::fs::Permissions::from_mode(0o600));
        }
        let cache = serde_json::json!({ "username": usuario });
        if std::fs::write(dir.join("access_token_cache.json"), cache.to_string()).is_err() { return None; }
        Some(dir)
    }

    #[test]
    fn sg176_token_valido_y_usuario_desde_cache() {
        let token = format!("KGAT_{}", "a".repeat(32));
        let Some(dir) = preparar_dir("ok", &token, "andrwnaw") else { return };
        let ruta = dir.join("access_token");
        assert!(leer_token(&ruta).is_ok());
        assert_eq!(usuario(&ruta).ok().as_deref(), Some("andrwnaw"));
        let cfg = cfg_con(&ruta);
        let detalle = diagnosticar(&cfg).unwrap_or_default();
        assert!(detalle.contains("usuario=andrwnaw"), "{detalle}");
        assert!(!detalle.contains(&token), "el detalle no debe incluir el token");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg176_token_invalido_se_rechaza_sin_volcarlo() {
        let Some(dir) = preparar_dir("malo", "no-es-un-token", "andrwnaw") else { return };
        let ruta = dir.join("access_token");
        let err = leer_token(&ruta).err().map(|e| e.to_string()).unwrap_or_default();
        assert!(err.contains("KGAT_<32 hex>"), "{err}");
        assert!(!err.contains("no-es-un-token"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg176_kaggle_inactivo_no_falla_doctor() {
        let cfg = KaggleCfg::default();
        let c = comprobar(&cfg);
        assert!(c.ok);
        assert!(c.detalle.contains("inactivo"));
        assert!(linea_ruta(&cfg).contains("manual"));
        assert!(linea_uso().contains("nunca en cascada"));
    }
}
