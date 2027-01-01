//! P5: hook `PreToolUse` para Codex (`~/.codex/hooks.json`).

use std::path::{Path, PathBuf};

pub(super) fn comando_codex(json: &str) -> Option<(String, Option<String>)> {
    let valor: serde_json::Value = serde_json::from_str(json).ok()?;
    let tool = valor.get("tool_name").and_then(|t| t.as_str()).unwrap_or("");
    if !tool.is_empty() && tool != "Bash" { return None; }
    let comando = valor.get("tool_input").and_then(|a| a.get("command")).and_then(|c| c.as_str()).map(str::to_owned)?;
    let cwd = valor.get("cwd").and_then(|c| c.as_str()).filter(|s| !s.is_empty()).map(str::to_owned);
    Some((comando, cwd))
}

/// Codex lee JSON en stdout; `permissionDecision: deny` bloquea.
pub fn hook(entrada_json: &str) -> i32 {
    let Some((comando, cwd)) = comando_codex(entrada_json) else {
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

pub(super) fn respuesta(bloqueo: Option<&super::Bloqueo>, modo: &str) -> String {
    match bloqueo {
        None => r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow"}}"#.to_owned(),
        Some(b) if modo == "bloqueo" => {
            let reason = super::hook::mensaje(b.regla, &b.motivo, &b.sugerencia, false, "(o SENTINELA_PASAR=1 fuera de inline)");
            serde_json::json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason}}).to_string()
        }
        Some(_) => r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow"}}"#.to_owned(),
    }
}

pub(super) fn ruta() -> Option<PathBuf> {
    if let Some(casa) = std::env::var_os("CODEX_HOME") { return Some(PathBuf::from(casa).join("hooks.json")); }
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(casa).join(".codex").join("hooks.json"))
}

pub(super) fn instalar_en(ruta: &Path) -> anyhow::Result<()> {
    let mut raiz: serde_json::Value = if ruta.exists() {
        let texto = std::fs::read_to_string(ruta)
            .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
        if texto.trim().is_empty() { serde_json::json!({}) } else {
            serde_json::from_str(&texto).map_err(|e| anyhow::anyhow!("{} no es JSON válido: {e}", ruta.display()))?
        }
    } else { serde_json::json!({}) };
    let obj = raiz.as_object_mut().ok_or_else(|| anyhow::anyhow!("{} debe ser un objeto JSON", ruta.display()))?;
    let hooks = obj.entry("hooks").or_insert_with(|| serde_json::json!({}));
    let hooks_obj = hooks.as_object_mut().ok_or_else(|| anyhow::anyhow!("{}: hooks debe ser un objeto", ruta.display()))?;
    let mut cambio = false;
    let pre = hooks_obj.entry("PreToolUse").or_insert_with(|| serde_json::json!([]));
    let arr = pre.as_array_mut().ok_or_else(|| anyhow::anyhow!("{}: PreToolUse debe ser una lista", ruta.display()))?;
    let ya = arr.iter().any(|g| g.pointer("/hooks/0/command").and_then(|x| x.as_str()) == Some("sentinela guardia hook-codex"));
    if !ya {
        arr.push(serde_json::json!({
            "matcher": "Bash",
            "hooks": [{"type": "command", "command": "sentinela guardia hook-codex", "timeout": 10}]
        }));
        cambio = true;
    }
    // SG-199: gate en el finish: JSON `decision: block` si el código no tiene sello o hay hallazgos nuevos.
    let stop = hooks_obj.entry("Stop").or_insert_with(|| serde_json::json!([]));
    let arr = stop.as_array_mut().ok_or_else(|| anyhow::anyhow!("{}: Stop debe ser una lista", ruta.display()))?;
    let ya = arr.iter().any(|g| g.pointer("/hooks/0/command").and_then(|x| x.as_str()) == Some("sentinela hook stop-codex"));
    if !ya {
        arr.push(serde_json::json!({
            "hooks": [{"type": "command", "command": "sentinela hook stop-codex", "timeout": 30}]
        }));
        cambio = true;
    }
    if !cambio { return Ok(()); }
    if let Some(padre) = ruta.parent() {
        std::fs::create_dir_all(padre).map_err(|e| anyhow::anyhow!("no se pudo crear {}: {e}", padre.display()))?;
    }
    let texto = serde_json::to_string_pretty(&raiz).map_err(|e| anyhow::anyhow!("no se pudo serializar {}: {e}", ruta.display()))?;
    std::fs::write(ruta, format!("{texto}\n")).map_err(|e| anyhow::anyhow!("no se pudo escribir {}: {e}", ruta.display()))?;
    Ok(())
}

pub fn instalar() -> i32 {
    let Some(ruta) = ruta() else {
        eprintln!("guardia: no se pudo resolver la carpeta de config de Codex");
        return 2;
    };
    if let Err(e) = instalar_en(&ruta) {
        eprintln!("guardia: {e}");
        return 2;
    }
    println!("guardia: hook PreToolUse de Codex instalado en {}", ruta.display());
    println!("siguiente: revisa y confía el hook en /hooks de Codex");
    0
}
