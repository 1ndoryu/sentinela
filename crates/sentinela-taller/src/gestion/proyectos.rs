/*! Lista de proyectos ignorados y alta de proyectos nuevos.

[por que un archivo aparte de `config.toml`] El TOML global lo lee cada comando y lleva comentarios
que se perderían al reescribirlo. Los ignorados cambian con cada alta, así que viven en
`~/.config/sentinela/ignorados.json`, que `sentinela` reescribe sin tocar la config.

[por que el alta escribe en `config.toml`] Desde `S7` la config es la única fuente de qué proyectos
existen (`[[registro.proyectos]]`); `sentinela` no lee nada de `workspace-manager/config/`.

[por que el alta pide `--aplicar`] Escribir en la config desde un comando es una acción con efecto
duradero: por defecto solo se enseña el plan. */

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

/// Motivo mínimo para ignorar un proyecto: «x» no explica nada.
pub const MOTIVO_MINIMO: usize = 10;

/// Ruta del archivo de ignorados (`SENTINELA_CONFIG` manda, como en la config global).
pub fn ruta_ignorados() -> PathBuf {
    match std::env::var_os("SENTINELA_CONFIG") {
        Some(ruta) => PathBuf::from(ruta).with_file_name("ignorados.json"),
        None => crate::config::ruta_config().with_file_name("ignorados.json"),
    }
}

/// `id` → motivo. Ordenado para que dos altas den el mismo archivo.
pub fn leer_ignorados(ruta: &Path) -> std::collections::BTreeMap<String, String> {
    let Ok(texto) = std::fs::read_to_string(ruta) else { return Default::default() };
    serde_json::from_str(&texto).unwrap_or_default()
}

fn escribir(ruta: &Path, mapa: &std::collections::BTreeMap<String, String>) -> Result<()> {
    if let Some(padre) = ruta.parent() { std::fs::create_dir_all(padre)?; }
    let temporal = ruta.with_extension("json.tmp");
    std::fs::write(&temporal, serde_json::to_string_pretty(mapa)?)?;
    std::fs::rename(&temporal, ruta)?;
    Ok(())
}

/// `sentinela ignore <id> --motivo "…"`: añade o reemplaza el motivo.
pub fn ignorar(id: &str, motivo: &str) -> Result<()> {
    let id = id.trim();
    if id.is_empty() { bail!("falta el id del proyecto"); }
    if motivo.trim().chars().count() < MOTIVO_MINIMO {
        bail!("el motivo necesita {MOTIVO_MINIMO} caracteres o más: «{}» no explica por qué", motivo.trim());
    }
    let ruta = ruta_ignorados();
    let mut mapa = leer_ignorados(&ruta);
    mapa.insert(id.to_owned(), motivo.trim().to_owned());
    escribir(&ruta, &mapa)?;
    println!("OK ({id} ignorado: {})", motivo.trim());
    Ok(())
}

/// `sentinela unignore <id>`: lo saca de la lista. Falla si no estaba.
pub fn designorar(id: &str) -> Result<()> {
    let ruta = ruta_ignorados();
    let mut mapa = leer_ignorados(&ruta);
    if mapa.remove(id.trim()).is_none() {
        bail!("{} no estaba ignorado", id.trim());
    }
    escribir(&ruta, &mapa)?;
    println!("OK ({} vuelve a la lista de proyectos)", id.trim());
    Ok(())
}

/// ¿El proyecto está ignorado? Lo usan los comandos que recorren todos.
pub fn ignorado(id: &str) -> bool {
    leer_ignorados(&ruta_ignorados()).contains_key(id)
}

/// Ids ignorados en una sola lectura: un comando que recorre todos filtra una vez, no por ficha.
pub fn ids_ignorados() -> std::collections::BTreeSet<String> {
    leer_ignorados(&ruta_ignorados()).into_keys().collect()
}

/// Comprobaciones del alta, todas observables.
pub struct PlanAlta {
    pub id: String,
    pub ruta: PathBuf,
    pub avisos: Vec<String>,
}

/// Valida la carpeta para darla de alta. `Err` = no se puede.
pub fn plan_de_alta(entrada: &Path, area: &Path) -> Result<PlanAlta> {
    let ruta = entrada.canonicalize().with_context(|| format!("no existe {}", entrada.display()))?;
    if !ruta.is_dir() { bail!("{} no es una carpeta", ruta.display()); }
    if !ruta.starts_with(area) {
        bail!("{} está fuera del área {}", ruta.display(), area.display());
    }
    let id = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if id.is_empty() { bail!("la carpeta no tiene nombre: no hay id"); }
    let id = id.replace(' ', "-");
    let mut avisos = Vec::new();
    if !es_repo(&ruta) {
        bail!("{id} no es un repositorio git: el taller necesita historia para la huella");
    }
    let roadmap = ruta.join("roadmap.md");
    if !roadmap.is_file() {
        avisos.push("sin roadmap.md: añádelo antes del primer cierre (el protocolo lo exige)".to_owned());
    }
    if let Ok(registro) = crate::ficha::Registro::leer() {
        if registro.por_id(&id).is_some() { bail!("{id} ya está en [[registro.proyectos]] de config.toml"); }
    }
    let _ = area;
    Ok(PlanAlta { id, ruta, avisos })
}

/// `sentinela alta <id|carpeta>`: enseña el plan y, con `--aplicar`, añade la ficha a
/// `[[registro.proyectos]]` de `config.toml`.
pub fn alta(entrada: Option<&str>, area: Option<&str>, aplicar: bool) -> Result<()> {
    let area = match area {
        Some(a) => PathBuf::from(a),
        None => crate::contexto::area_por_defecto()?,
    };
    let entrada = match entrada {
        Some(e) => PathBuf::from(e),
        None => std::env::current_dir()?,
    };
    let plan = plan_de_alta(&entrada, &area)?;
    for aviso in &plan.avisos { eprintln!("sentinela: {aviso}"); }
    let config = crate::config::ruta_config();
    // `ruta` es relativa a la raíz del área (la carpeta con AGENTS.md).
    let relativa = plan.ruta.strip_prefix(&area).unwrap_or(&plan.ruta).to_string_lossy().replace('\\', "/");
    let ficha_txt = format!("id = {:?}\nruta = {:?}\nboton = []\npuertos = []\nhealths = []", plan.id, relativa);
    if !aplicar {
        println!("plan: añadir a {} →\n[[registro.proyectos]]\n{ficha_txt}", config.display());
        println!("OK (alta {id} lista; repite con --aplicar para escribir)", id = plan.id);
        return Ok(());
    }
    let texto = std::fs::read_to_string(&config)
        .with_context(|| format!("no se pudo leer {}", config.display()))?;
    let mut doc: toml_edit::DocumentMut = texto.parse()
        .map_err(|e| anyhow::anyhow!("{} no es TOML válido: {e}", config.display()))?;
    let tabla = doc["registro"]["proyectos"].as_array_of_tables_mut()
        .ok_or_else(|| anyhow::anyhow!("config.toml no tiene [[registro.proyectos]]"))?;
    let mut nueva = toml_edit::Table::new();
    nueva["id"] = toml_edit::value(plan.id.as_str());
    nueva["ruta"] = toml_edit::value(relativa.as_str());
    nueva["boton"] = toml_edit::value(toml_edit::Array::new());
    nueva["puertos"] = toml_edit::value(toml_edit::Array::new());
    nueva["healths"] = toml_edit::value(toml_edit::Array::new());
    tabla.push(nueva);
    let respaldo = config.with_extension("toml.pre-alta.bak");
    std::fs::copy(&config, &respaldo)?;
    let tmp = config.with_extension("toml.tmp");
    std::fs::write(&tmp, doc.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &config)?;
    println!("OK (alta {} en {}, respaldo {})", plan.id, config.display(), respaldo.display());
    Ok(())
}

fn es_repo(ruta: &Path) -> bool {
    std::process::Command::new("git").arg("-C").arg(ruta)
        .args(["rev-parse", "--is-inside-work-tree"]).output()
        .is_ok_and(|s| s.status.success() && String::from_utf8_lossy(&s.stdout).trim() == "true")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_motivo_corto_se_rechaza_y_el_largo_entra() {
        let dir = std::env::temp_dir().join(format!("sentinela-ign-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let ruta = dir.join("ignorados.json");
        let anterior = std::env::var_os("SENTINELA_CONFIG");
        std::env::set_var("SENTINELA_CONFIG", dir.join("config.toml"));
        assert!(ignorar("MN-X", "x").is_err(), "un motivo de una letra no vale");
        assert!(ignorar("MN-X", "espera el rediseño de la ficha").is_ok());
        assert_eq!(leer_ignorados(&ruta).get("MN-X").map(String::as_str), Some("espera el rediseño de la ficha"));
        assert!(designorar("MN-X").is_ok());
        assert!(designorar("MN-X").is_err(), "designorar dos veces debe fallar");
        match anterior {
            Some(v) => std::env::set_var("SENTINELA_CONFIG", v),
            None => std::env::remove_var("SENTINELA_CONFIG"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn el_alta_rechaza_lo_que_no_es_repo() {
        let area = std::env::temp_dir().join(format!("sentinela-alta-{}", std::process::id()));
        let dentro = area.join("proyecto-x");
        let _ = std::fs::create_dir_all(&dentro);
        assert!(plan_de_alta(&dentro, &area).is_err(), "sin git no hay alta");
        let _ = std::fs::remove_dir_all(&area);
    }
}
