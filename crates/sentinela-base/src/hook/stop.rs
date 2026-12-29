/*! `sentinela hook stop-claude | stop-codex | stop-opencode`: gate en el finish del agente.

[por que existe] El `pre-push` mide lo que sale del portátil, pero el agente puede terminar su
turno con código sin sello o con hallazgos nuevos en el diff. Este gate corre en el evento `Stop`
(Claude Code, Codex) o al cerrar la sesión (OpenCode) y devuelve el rechazo con el motivo y el
comando exacto antes de que el agente dé la tarea por terminada.

[por que reutiliza `check --solo-nuevo`] No reimplementa reglas: corre el mismo motor sobre los
archivos tocados y filtra por las líneas añadidas del diff, igual que `sentinela check --solo-nuevo`.

[por que falla abierto] Fuera de un proyecto sentinela (sin `sentinela.toml` y sin el área del
protocolo) o si git no responde, sale `0`: un gate que bloquea cualquier repo del portátil sería
inusable. `SENTINELA_PASAR=1` es el escape humano, igual que en `pre-push`.
*/

use std::path::{Path, PathBuf};

use sentinela_alcance::{cache, clasificador, git, huella::Huella, nivel::Nivel, stack::Stack};
use sentinela_core::{descubrir, motor};

/// Harness que invoca el gate: cambia el contrato de respuesta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Harness {
    /// Claude Code: exit `2` y el motivo por stderr (lo documentado para `Stop`).
    Claude,
    /// Codex: JSON `{"decision":"block","reason":…}` por stdout y exit `0`.
    Codex,
    /// OpenCode: JSON `{"decision":"block","reason":…}` o `{"decision":"allow"}` por stdout.
    Opencode,
}

/// Respuesta del gate: `(código de salida, stdout, stderr)`.
pub fn respuesta(harness: Harness, motivo: Option<&str>) -> (i32, String, String) {
    match (harness, motivo) {
        (Harness::Opencode, None) => (0, r#"{"decision":"allow"}"#.to_owned(), String::new()),
        (_, None) => (0, String::new(), String::new()),
        (Harness::Claude, Some(m)) => (2, String::new(), format!("{m}\n")),
        (_, Some(m)) => (0, serde_json::json!({ "decision": "block", "reason": m }).to_string(), String::new()),
    }
}

/// `sentinela hook stop-<harness>`: lee el JSON del harness por stdin y responde.
pub fn stop(entrada_json: &str, harness: Harness) -> i32 {
    let (codigo, salida, error) = respuesta(harness, motivo_de_entrada(entrada_json).as_deref());
    if !salida.is_empty() {
        println!("{salida}");
    }
    if !error.is_empty() {
        eprint!("{error}");
    }
    codigo
}

/// Motivo de rechazo a partir del JSON del harness (`cwd`, `stop_hook_active`), o `None` si pasa.
pub fn motivo_de_entrada(entrada_json: &str) -> Option<String> {
    if std::env::var("SENTINELA_PASAR").is_ok_and(|v| v == "1") {
        return None;
    }
    let valor: serde_json::Value = serde_json::from_str(entrada_json).unwrap_or(serde_json::Value::Null);
    // Claude y Codex avisan con `stop_hook_active` cuando el hook ya rechazó una vez: no se hace bucle.
    if valor.get("stop_hook_active").and_then(serde_json::Value::as_bool) == Some(true) {
        return None;
    }
    let cwd = valor
        .get("cwd")
        .or_else(|| valor.get("workdir"))
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let raiz = PathBuf::from(git::linea(&cwd, &["rev-parse", "--show-toplevel"])?);
    motivo(&raiz)
}

/// Motivo de rechazo para el repo en `raiz`, o `None` si el estado actual pasa el gate.
pub fn motivo(raiz: &Path) -> Option<String> {
    if !es_proyecto_sentinela(raiz) {
        return None;
    }
    let version = env!("CARGO_PKG_VERSION");
    let huella = Huella::calcular(raiz, version).ok()?;
    let stack = Stack::detectar(raiz);
    if huella.rutas.is_empty() || matches!(clasificador::clasificar(&huella.rutas, &stack, false), Nivel::Docs | Nivel::Scripts) {
        return None;
    }
    let proyecto = crate::hook::proyecto_de(raiz);
    if let Some(motivo) = hallazgos_nuevos(raiz, &huella.rutas) {
        return Some(motivo);
    }
    match cache::leer(&proyecto, &huella.valor) {
        Some(sello) if sello.cubre(sentinela_alcance::nivel::Etapa::Analisis, version) => None,
        _ => Some(format!(
            "sentinela: el código actual no tiene sello ({} {}): corre `sentinela check` y `sentinela test` antes de terminar, o `SENTINELA_PASAR=1` como humano",
            huella.corta(),
            proyecto,
        )),
    }
}

/// ¿El repo está bajo el protocolo? `sentinela.toml` propio o un ancestro con `AGENTS.md` y
/// `AGENTS-detalle.md` (el área de trabajo).
///
/// [por que excluye la carpeta temporal] El taller tiene copias del protocolo en `/tmp`: sin esta
/// salida, un repo de prueba ahí quedaría bajo el gate como si fuera del área.
fn es_proyecto_sentinela(raiz: &Path) -> bool {
    if raiz.join("sentinela.toml").is_file() {
        return true;
    }
    let resuelta = raiz.canonicalize().unwrap_or_else(|_| raiz.to_path_buf());
    if std::env::temp_dir().canonicalize().is_ok_and(|t| resuelta.starts_with(&t)) {
        return false;
    }
    area_en_ancestros(raiz).is_some()
}

/// El ancestro más cercano (o la propia raíz) con los dos documentos del protocolo.
fn area_en_ancestros(raiz: &Path) -> Option<PathBuf> {
    let mut actual = Some(raiz);
    while let Some(dir) = actual {
        if dir.join("AGENTS.md").is_file() && dir.join("AGENTS-detalle.md").is_file() {
            return Some(dir.to_path_buf());
        }
        actual = dir.parent();
    }
    None
}

/// Corre el motor sobre los archivos tocados y deja solo los hallazgos de líneas añadidas.
fn hallazgos_nuevos(raiz: &Path, rutas: &[String]) -> Option<String> {
    let archivos = descubrir::filtrar_tocados(raiz, rutas.iter().cloned());
    if archivos.is_empty() {
        return None;
    }
    let mut resultado = motor::correr(raiz, archivos, false);
    let rangos = git::lineas_anadidas(raiz, rutas);
    if rangos.is_empty() {
        return None;
    }
    let normaliza = |r: &str| r.replace('\\', "/");
    resultado.hallazgos.retain(|h| {
        rangos
            .iter()
            .any(|(ruta, rs)| normaliza(ruta) == normaliza(&h.ruta) && rs.iter().any(|(a, b)| (*a..=*b).contains(&h.linea)))
    });
    if resultado.hallazgos.is_empty() {
        return None;
    }
    let mut lineas: Vec<String> = resultado
        .hallazgos
        .iter()
        .take(5)
        .map(|h| format!("  {}:{}: [{}] {}", h.ruta, h.linea, h.regla, h.mensaje))
        .collect();
    if resultado.hallazgos.len() > 5 {
        lineas.push(format!("  … {} hallazgos más", resultado.hallazgos.len() - 5));
    }
    Some(format!(
        "sentinela: `check --solo-nuevo` falla en la revisión actual ({} hallazgos):\n{}\ncorre `sentinela check` para verlos y arreglarlos",
        resultado.hallazgos.len(),
        lineas.join("\n"),
    ))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::process::Command;

    fn repo(nombre: &str) -> Option<PathBuf> {
        let base = std::env::temp_dir().join(format!("sentinela-stop-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).ok()?;
        let estado = Command::new("git")
            .arg("-C")
            .arg(&base)
            .args(["-c", "user.email=t@t", "-c", "user.name=t", "init", "-q"])
            .status()
            .ok()?;
        estado.success().then_some(base)
    }

    fn commit(base: &Path, mensaje: &str) {
        let _ = Command::new("git").arg("-C").arg(base).args(["-c", "user.email=t@t", "-c", "user.name=t", "add", "-A"]).status();
        let _ = Command::new("git")
            .arg("-C")
            .arg(base)
            .args(["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-qm", mensaje])
            .status();
    }

    #[test]
    fn fuera_de_proyecto_sentinela_pasa() {
        let Some(base) = repo("fuera") else { return };
        std::fs::write(base.join("a.rs"), "pub fn a() {}\n").ok();
        commit(&base, "base");
        std::fs::write(base.join("a.rs"), "pub fn b() {}\n").ok();
        assert!(motivo(&base).is_none(), "sin sentinela.toml ni área no hay gate");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn area_del_protocolo_se_detecta_en_ancestros() {
        let Some(base) = repo("area") else { return };
        let area = base.join("area");
        let hijo = area.join("repo");
        if std::fs::create_dir_all(&hijo).is_err() {
            return;
        }
        std::fs::write(area.join("AGENTS.md"), "protocolo\n").ok();
        std::fs::write(area.join("AGENTS-detalle.md"), "detalle\n").ok();
        assert_eq!(area_en_ancestros(&hijo).as_deref(), Some(area.as_path()), "el área más cercana gana");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn codigo_sin_sello_bloquea_y_con_sello_pasa() {
        use sentinela_alcance::nivel::Etapa;
        let Some(base) = repo("sello") else { return };
        std::fs::write(base.join("sentinela.toml"), "[proyecto]\nnombre = \"prueba\"\n").ok();
        std::fs::write(base.join("a.rs"), "pub fn a() {}\n").ok();
        commit(&base, "base");
        assert!(motivo(&base).is_none(), "sin cambios no hay nada que sellar");
        std::fs::write(base.join("a.rs"), "pub fn b() {}\n").ok();
        let texto = motivo(&base).unwrap_or_default();
        assert!(texto.contains("no tiene sello"), "sin sello debe rechazar: {texto}");
        assert!(texto.contains("sentinela check"), "el motivo nombra el comando exacto: {texto}");
        let version = env!("CARGO_PKG_VERSION");
        if let Ok(h) = Huella::calcular(&base, version) {
            let proyecto = crate::hook::proyecto_de(&base);
            let _ = cache::anotar(&proyecto, &h.valor, &h.commit, &h.rama, Nivel::Completo, &[Etapa::Analisis], version);
            assert!(motivo(&base).is_none(), "con sello vigente el finish pasa");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn hallazgo_en_lo_nuevo_bloquea_con_el_comando() {
        let Some(base) = repo("hallazgo") else { return };
        std::fs::write(base.join("sentinela.toml"), "[proyecto]\nnombre = \"prueba\"\n").ok();
        std::fs::write(base.join("a.rs"), "pub fn a() {}\n").ok();
        commit(&base, "base");
        std::fs::write(
            base.join("a.rs"),
            "pub fn b() {\n    let _ = std::process::Command::new(\"sh\").arg(\"-c\").arg(format!(\"echo {}\", 1)).status();\n}\n",
        )
        .ok();
        let texto = motivo(&base).unwrap_or_default();
        assert!(texto.contains("check --solo-nuevo"), "el motivo nombra el comando exacto: {texto}");
        assert!(texto.contains("a.rs:"), "el motivo trae la línea del hallazgo: {texto}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn stop_claude_sale_2_y_codex_responde_json() {
        let (codigo, salida, error) = respuesta(Harness::Claude, Some("falta sello"));
        assert_eq!(codigo, 2, "Claude bloquea con exit 2");
        assert!(salida.is_empty() && error.contains("falta sello"));
        let (codigo, salida, error) = respuesta(Harness::Codex, Some("falta sello"));
        assert_eq!(codigo, 0, "Codex bloquea con exit 0 y JSON");
        assert!(error.is_empty());
        let valor: serde_json::Value = serde_json::from_str(&salida).unwrap_or(serde_json::Value::Null);
        assert_eq!(valor.get("decision").and_then(serde_json::Value::as_str), Some("block"));
        assert!(valor.get("reason").and_then(serde_json::Value::as_str).is_some_and(|r| r.contains("falta sello")));
        let (codigo, salida, _) = respuesta(Harness::Opencode, None);
        assert_eq!(codigo, 0);
        assert!(salida.contains("allow"), "OpenCode permite con JSON: {salida}");
    }

    #[test]
    fn stop_hook_active_no_hace_bucle() {
        let Some(base) = repo("bucle") else { return };
        std::fs::write(base.join("sentinela.toml"), "[proyecto]\nnombre = \"prueba\"\n").ok();
        std::fs::write(base.join("a.rs"), "pub fn a() {}\n").ok();
        commit(&base, "base");
        std::fs::write(base.join("a.rs"), "pub fn b() {}\n").ok();
        let cwd = base.to_string_lossy().replace('\\', "/");
        let entrada = format!("{{\"cwd\":\"{cwd}\",\"stop_hook_active\":true}}");
        assert!(motivo_de_entrada(&entrada).is_none(), "el segundo Stop no vuelve a bloquear");
        let entrada = format!("{{\"cwd\":\"{cwd}\"}}");
        assert!(motivo_de_entrada(&entrada).is_some_and(|m| m.contains("no tiene sello")));
        let _ = std::fs::remove_dir_all(&base);
    }
}
