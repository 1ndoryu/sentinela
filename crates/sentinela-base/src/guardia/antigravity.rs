//! SG-170: hook `PreToolUse` para Antigravity (`~/.gemini/config/hooks.json`).

use std::path::{Path, PathBuf};

pub(super) fn comando_antigravity(json: &str) -> Option<(String, Option<String>)> {
    let valor: serde_json::Value = serde_json::from_str(json).ok()?;
    let args = valor.get("toolCall").and_then(|t| t.get("args"));
    let comando = args
        .and_then(|a| a.get("CommandLine").or_else(|| a.get("command")))
        .and_then(|c| c.as_str())
        .map(str::to_owned)?;
    let cwd = valor.get("cwd").and_then(|c| c.as_str()).filter(|s| !s.is_empty()).map(str::to_owned)
        .or_else(|| args.and_then(|a| a.get("cwd")).and_then(|c| c.as_str()).map(str::to_owned));
    Some((comando, cwd))
}

/// Antigravity exige salir 0 y escribir la decisión en stdout; `deny` bloquea.
pub fn hook(entrada_json: &str) -> i32 {
    let Some((comando, cwd)) = comando_antigravity(entrada_json) else {
        println!("{}", respuesta(None, "aviso"));
        return 0;
    };
    if std::env::var_os("SENTINELA_PASAR").is_some_and(|v| v == "1") {
        if let Some(b) = super::disco::revisar_texto(&comando, cwd.as_deref().map(Path::new)) {
            let bloqueo = super::Bloqueo { regla: "guardia-disco", motivo: b.motivo, sugerencia: b.sugerencia };
            super::registrar_bloqueo(&bloqueo.motivo, &bloqueo.sugerencia);
            println!("{}", respuesta(Some(&bloqueo), "bloqueo"));
            return 0;
        }
        println!("{}", respuesta(None, "aviso"));
        return 0;
    }
    // SG-187 F2: el guard de disco es duro; no lo apaga `[guardia] activo=false` ni `modo=aviso`.
    if let Some(b) = super::disco::revisar_texto(&comando, cwd.as_deref().map(Path::new)) {
        let bloqueo = super::Bloqueo { regla: "guardia-disco", motivo: b.motivo, sugerencia: b.sugerencia };
        super::registrar_bloqueo(&bloqueo.motivo, &bloqueo.sugerencia);
        println!("{}", respuesta(Some(&bloqueo), "bloqueo"));
        return 0;
    }
    let estado = super::leer();
    if !estado.activo {
        println!("{}", respuesta(None, &estado.modo));
        return 0;
    }
    let mut bloqueos = Vec::new();
    super::hook::recolectar_bloqueos(&comando, 0, &mut bloqueos, cwd.as_deref().map(Path::new));
    let Some(b) = bloqueos.first() else {
        println!("{}", respuesta(None, &estado.modo));
        return 0;
    };
    if estado.modo == "bloqueo" {
        super::registrar_bloqueo(&b.motivo, &b.sugerencia);
        println!("{}", respuesta(Some(b), "bloqueo"));
    } else {
        eprintln!("{}", super::hook::mensaje(b.regla, &b.motivo, &b.sugerencia, true, ""));
        println!("{}", respuesta(Some(b), &estado.modo));
    }
    0
}

/// SG-177: Antigravity exige `{"decision":"allow"}` explícito; `{}` deniega.
pub(super) fn respuesta(bloqueo: Option<&super::Bloqueo>, modo: &str) -> String {
    match bloqueo {
        None => r#"{"decision":"allow"}"#.to_owned(),
        Some(b) if modo == "bloqueo" => {
            let reason = super::hook::mensaje(b.regla, &b.motivo, &b.sugerencia, false, "(o SENTINELA_PASAR=1 fuera de inline)");
            serde_json::json!({"decision": "deny", "reason": reason}).to_string()
        }
        Some(_) => r#"{"decision":"allow"}"#.to_owned(),
    }
}

pub(super) fn ruta() -> Option<PathBuf> {
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(casa).join(".gemini").join("config").join("hooks.json"))
}

pub(super) fn instalar_en(ruta: &Path) -> anyhow::Result<()> {
    let mut raiz: serde_json::Value = if ruta.exists() {
        let texto = std::fs::read_to_string(ruta)
            .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
        if texto.trim().is_empty() {
            serde_json::json!({})
        } else {
            serde_json::from_str(&texto)
                .map_err(|e| anyhow::anyhow!("{} no es JSON válido: {e}", ruta.display()))?
        }
    } else {
        serde_json::json!({})
    };
    let obj = raiz.as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("{} debe ser un objeto JSON", ruta.display()))?;
    obj.insert("sentinela-guardia".to_owned(), serde_json::json!({
        "PreToolUse": [{
            "matcher": "run_command",
            "hooks": [{
                "type": "command",
                "command": "sentinela guardia hook-antigravity",
                "timeout": 10
            }]
        }]
    }));
    if let Some(padre) = ruta.parent() {
        std::fs::create_dir_all(padre)
            .map_err(|e| anyhow::anyhow!("no se pudo crear {}: {e}", padre.display()))?;
    }
    let texto = serde_json::to_string_pretty(&raiz)
        .map_err(|e| anyhow::anyhow!("no se pudo serializar {}: {e}", ruta.display()))?;
    std::fs::write(ruta, format!("{texto}\n"))
        .map_err(|e| anyhow::anyhow!("no se pudo escribir {}: {e}", ruta.display()))?;
    Ok(())
}

pub fn instalar() -> i32 {
    let Some(ruta) = ruta() else {
        eprintln!("guardia: no se pudo resolver la carpeta de config del usuario");
        return 2;
    };
    if let Err(e) = instalar_en(&ruta) {
        eprintln!("guardia: {e}");
        return 2;
    }
    println!("guardia: hook PreToolUse de Antigravity instalado en {}", ruta.display());
    println!("siguiente: abre una sesión nueva de Antigravity o revisa /hooks");
    0
}
