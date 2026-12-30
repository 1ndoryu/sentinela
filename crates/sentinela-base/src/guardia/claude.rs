//! P5: instalador del hook `PreToolUse` para Claude Code (`~/.claude/settings.json`).

use std::path::{Path, PathBuf};

pub(super) fn ruta() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir).join("settings.json"));
    }
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(casa).join(".claude").join("settings.json"))
}

fn es_hook_claude(comando: &str) -> bool {
    let partes: Vec<&str> = comando.split_whitespace().collect();
    partes.windows(2).any(|w| w == ["guardia", "hook-claude"])
}

/// SG-199: el gate del finish (`sentinela hook stop-claude`).
fn es_hook_stop(comando: &str) -> bool {
    let partes: Vec<&str> = comando.split_whitespace().collect();
    partes.windows(2).any(|w| w == ["hook", "stop-claude"])
}

/// SG-200 P2: hechos de runtime tras un edit fallido (`sentinela hook post-claude`).
fn es_hook_post(comando: &str) -> bool {
    let partes: Vec<&str> = comando.split_whitespace().collect();
    partes.windows(2).any(|w| w == ["hook", "post-claude"])
}

/// Añade un evento de hook con un grupo si no existe ya uno con ese comando; `true` si cambió.
fn asegurar_evento(
    hooks_obj: &mut serde_json::Map<String, serde_json::Value>,
    evento: &str,
    ruta: &Path,
    es: fn(&str) -> bool,
    grupo: serde_json::Value,
) -> anyhow::Result<bool> {
    let lista = hooks_obj.entry(evento).or_insert_with(|| serde_json::json!([]));
    let arr = lista
        .as_array_mut()
        .ok_or_else(|| anyhow::anyhow!("{}: {evento} debe ser una lista", ruta.display()))?;
    if arr.iter().any(|g| grupo_tiene(g, es)) {
        return Ok(false);
    }
    arr.push(grupo);
    Ok(true)
}

fn grupo_tiene(grupo: &serde_json::Value, es: fn(&str) -> bool) -> bool {
    grupo
        .get("hooks")
        .and_then(|h| h.as_array())
        .is_some_and(|hs| {
            hs.iter()
                .any(|h| h.get("command").and_then(|c| c.as_str()).is_some_and(es))
        })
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
    let obj = raiz
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("{} debe ser un objeto JSON", ruta.display()))?;
    let hooks = obj.entry("hooks").or_insert_with(|| serde_json::json!({}));
    let hooks_obj = hooks
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("{}: hooks debe ser un objeto", ruta.display()))?;
    let mut cambio = false;
    let pre = hooks_obj.entry("PreToolUse").or_insert_with(|| serde_json::json!([]));
    let arr = pre
        .as_array_mut()
        .ok_or_else(|| anyhow::anyhow!("{}: PreToolUse debe ser una lista", ruta.display()))?;
    if !arr.iter().any(|g| grupo_tiene(g, es_hook_claude)) {
        arr.push(serde_json::json!({
            "matcher": "Bash",
            "hooks": [{"type": "command", "command": "sentinela guardia hook-claude", "timeout": 10}]
        }));
        cambio = true;
    }
    // SG-199: gate en el finish: rechaza el Stop si el código no tiene sello o hay hallazgos nuevos.
    let stop = hooks_obj.entry("Stop").or_insert_with(|| serde_json::json!([]));
    let arr = stop
        .as_array_mut()
        .ok_or_else(|| anyhow::anyhow!("{}: Stop debe ser una lista", ruta.display()))?;
    if !arr.iter().any(|g| grupo_tiene(g, es_hook_stop)) {
        arr.push(serde_json::json!({
            "hooks": [{"type": "command", "command": "sentinela hook stop-claude", "timeout": 30}]
        }));
        cambio = true;
    }
    // SG-200 P2: hechos de runtime si un edit falla (PostToolUse y PostToolUseFailure).
    for evento in ["PostToolUse", "PostToolUseFailure"] {
        let grupo = serde_json::json!({
            "matcher": "Edit|MultiEdit|Write|NotebookEdit",
            "hooks": [{"type": "command", "command": "sentinela hook post-claude", "timeout": 10}]
        });
        if asegurar_evento(hooks_obj, evento, ruta, es_hook_post, grupo)? {
            cambio = true;
        }
    }
    if !cambio {
        return Ok(());
    }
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
        eprintln!("guardia: no se pudo resolver la carpeta de config de Claude Code");
        return 2;
    };
    if let Err(e) = instalar_en(&ruta) {
        eprintln!("guardia: {e}");
        return 2;
    }
    println!("guardia: hook PreToolUse de Claude Code instalado en {}", ruta.display());
    println!("siguiente: abre una sesión nueva de Claude Code o revisa /hooks");
    0
}
