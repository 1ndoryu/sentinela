//! SG-210e: control de tamaño de los documentos del protocolo del área (`AGENTS*.md`) y de las
//! skills instaladas (`~/.agents/skills/<nombre>/SKILL.md` y sus `.md` internos), con techos
//! individuales motivados (`[protocolo.excepciones]`) y detección de desincronía del catálogo D9.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Topes por defecto en caracteres; la tabla `[protocolo]` de `config.toml` los cambia.
pub const AGENTS_MAX_CARACTERES: usize = 18_000;
pub const SKILL_MAX_CARACTERES: usize = 18_000;
pub const SKILL_AVISO_CARACTERES: usize = 15_000;
/// `mtime` más reciente que estos minutos cuenta como editado en la sesión del agente.
pub const MINUTOS_RECIENTE: u64 = 10;
/// Documentos del protocolo que viven en la raíz del área.
pub const DOCS_AREA: [&str; 3] = ["AGENTS.md", "AGENTS-detalle.md", "AGENTS-entornos.md"];

/// `[protocolo]` de `config.toml`: topes y techos individuales motivados (`[protocolo.excepciones]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigProtocolo {
    pub agents_max: usize,
    pub skill_max: usize,
    pub aviso: usize,
    /// `(clave, techo en caracteres)`: la clave es el archivo (`AGENTS.md`) o la skill (`iso-glow`).
    pub excepciones: Vec<(String, usize)>,
}

impl Default for ConfigProtocolo {
    fn default() -> Self {
        Self {
            agents_max: AGENTS_MAX_CARACTERES,
            skill_max: SKILL_MAX_CARACTERES,
            aviso: SKILL_AVISO_CARACTERES,
            excepciones: Vec::new(),
        }
    }
}

impl ConfigProtocolo {
    /// Lee `[protocolo]` de `config.toml`; sin config o sin la tabla, los topes por defecto.
    pub fn cargar() -> Self {
        let Ok(texto) = std::fs::read_to_string(crate::config::ruta_config()) else { return Self::default() };
        let Ok(valor) = toml::from_str::<toml::Value>(&texto) else { return Self::default() };
        valor.get("protocolo").map_or_else(Self::default, Self::desde_tabla)
    }

    /// Construye la config desde la tabla `[protocolo]` (valores inválidos caen al defecto).
    pub fn desde_tabla(tabla: &toml::Value) -> Self {
        let defecto = Self::default();
        let entero = |clave: &str, def: usize| {
            tabla.get(clave).and_then(toml::Value::as_integer).filter(|n| *n > 0).map_or(def, |n| n as usize)
        };
        let mut excepciones: Vec<(String, usize)> = tabla
            .get("excepciones")
            .and_then(toml::Value::as_table)
            .map(|mapa| {
                mapa.iter()
                    .filter_map(|(clave, valor)| valor.as_integer().filter(|n| *n > 0).map(|n| (clave.clone(), n as usize)))
                    .collect()
            })
            .unwrap_or_default();
        excepciones.sort();
        Self {
            agents_max: entero("agents_max", defecto.agents_max),
            skill_max: entero("skill_max", defecto.skill_max),
            aviso: entero("skill_aviso", defecto.aviso),
            excepciones,
        }
    }

    /// Techo individual motivado para `clave`, si existe.
    pub fn techo(&self, clave: &str) -> Option<usize> {
        self.excepciones.iter().find(|(k, _)| k == clave).map(|(_, n)| *n)
    }
}

/// Medida de un `.md` del protocolo o de una skill instalada.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Fila {
    /// Nombre visible: `AGENTS.md` o `skills/<skill>/<ruta>`.
    pub nombre: String,
    pub caracteres: usize,
    pub tope: usize,
    pub exceso: usize,
    /// `true` si el tope viene de `[protocolo.excepciones]` (techo motivado).
    pub excepcion: bool,
}

impl Fila {
    pub fn excede(&self) -> bool { self.exceso > 0 }

    /// Aviso suave: se acerca al tope sin pasarlo (no aplica a techos motivados).
    pub fn aviso(&self, aviso: usize) -> bool { !self.excede() && !self.excepcion && self.caracteres >= aviso }
}

fn fila_de(nombre: String, ruta: &Path, tope: usize, excepcion: bool) -> Option<(Fila, PathBuf)> {
    let texto = std::fs::read_to_string(ruta).ok()?;
    let caracteres = texto.chars().count();
    let fila = Fila { nombre, caracteres, tope, exceso: caracteres.saturating_sub(tope), excepcion };
    Some((fila, ruta.to_path_buf()))
}

/// Filas de `AGENTS*.md` del área y de los `.md` de las skills, con la ruta de cada archivo.
fn revisar_rutas(area: &Path, casa: &Path, cfg: &ConfigProtocolo) -> Vec<(Fila, PathBuf)> {
    let mut filas = Vec::new();
    for nombre in DOCS_AREA {
        let excepcion = cfg.techo(nombre);
        let tope = excepcion.unwrap_or(cfg.agents_max);
        if let Some(f) = fila_de(nombre.to_owned(), &crate::ruta::dentro(area, nombre), tope, excepcion.is_some()) {
            filas.push(f);
        }
    }
    let skills = casa.join(".agents").join("skills");
    let mut md = Vec::new();
    recoger_md(&skills, &skills, 0, &mut md);
    md.sort_by(|a, b| a.0.cmp(&b.0));
    for (rel, ruta) in md {
        let skill = rel.split('/').next().unwrap_or_default().to_owned();
        let nombre = format!("skills/{rel}");
        let excepcion = cfg.techo(&nombre).or_else(|| if rel.ends_with("/SKILL.md") { cfg.techo(&skill) } else { None });
        let tope = excepcion.unwrap_or(cfg.skill_max);
        if let Some(f) = fila_de(nombre, &ruta, tope, excepcion.is_some()) {
            filas.push(f);
        }
    }
    filas
}

/// Revisa `AGENTS*.md` del área y todos los `.md` de las skills instaladas en `casa`.
pub fn revisar(area: &Path, casa: &Path, cfg: &ConfigProtocolo) -> Vec<Fila> {
    revisar_rutas(area, casa, cfg).into_iter().map(|(f, _)| f).collect()
}

fn recoger_md(base: &Path, dir: &Path, nivel: u32, salida: &mut Vec<(String, PathBuf)>) {
    if nivel > 6 { return; }
    let Ok(entradas) = std::fs::read_dir(dir) else { return };
    for e in entradas.flatten() {
        let ruta = e.path();
        let nombre = e.file_name().to_string_lossy().into_owned();
        if ruta.is_dir() {
            if matches!(nombre.as_str(), ".git" | "node_modules" | "target" | "__pycache__") { continue; }
            recoger_md(base, &ruta, nivel + 1, salida);
        } else if nombre.ends_with(".md") {
            let rel = ruta.strip_prefix(base).unwrap_or(&ruta).to_string_lossy().replace('\\', "/");
            salida.push((rel, ruta));
        }
    }
}

/// Hallazgos `protocolo-area` de las filas que superan su tope.
pub fn hallazgos(filas: &[Fila]) -> Vec<(String, String)> {
    filas.iter().filter(|f| f.excede()).map(|f| {
        let nota = if f.excepcion {
            "supera su techo motivado en [protocolo.excepciones]"
        } else {
            "compacta o registra un techo motivado en [protocolo.excepciones]"
        };
        ("protocolo-area".to_owned(), format!("{}: {} caracteres (tope {}); exceso +{}: {nota}", f.nombre, f.caracteres, f.tope, f.exceso))
    }).collect()
}

/// Nombres de skill listados en `## D9. Skills` de `AGENTS-detalle.md` (líneas `- \`nombre\` — …`).
pub fn skills_d9(area: &Path) -> Vec<String> {
    let Ok(texto) = std::fs::read_to_string(area.join("AGENTS-detalle.md")) else { return Vec::new() };
    let mut dentro = false;
    let mut salida = Vec::new();
    for linea in texto.lines() {
        let t = linea.trim();
        if t.starts_with("## ") { dentro = t.starts_with("## D9"); continue; }
        if !dentro { continue; }
        if let Some(resto) = t.strip_prefix("- `") {
            if let Some(fin) = resto.find('`') { salida.push(resto[..fin].to_owned()); }
        }
    }
    salida
}

/// Skills instaladas en `~/.agents/skills`: carpetas con `SKILL.md` dentro.
pub fn skills_instaladas(casa: &Path) -> Vec<String> {
    let mut salida = Vec::new();
    let Ok(entradas) = std::fs::read_dir(casa.join(".agents").join("skills")) else { return salida };
    for e in entradas.flatten() {
        let ruta = e.path();
        if ruta.is_dir() && ruta.join("SKILL.md").is_file() {
            salida.push(e.file_name().to_string_lossy().into_owned());
        }
    }
    salida.sort();
    salida
}

/// Avisos de desincronía entre D9 y las skills instaladas; vacío si no hay `AGENTS-detalle.md`.
pub fn desincronia_d9(area: &Path, casa: &Path) -> Vec<(String, String)> {
    if !area.join("AGENTS-detalle.md").is_file() { return Vec::new(); }
    let d9 = skills_d9(area);
    let instaladas = skills_instaladas(casa);
    let mut salida = Vec::new();
    for s in &d9 {
        if !instaladas.contains(s) {
            salida.push(("protocolo-area".to_owned(), format!("D9 lista la skill `{s}` pero falta en ~/.agents/skills/")));
        }
    }
    for s in &instaladas {
        if !d9.contains(s) {
            salida.push(("protocolo-area".to_owned(), format!("skill instalada `{s}` ausente de D9 (AGENTS-detalle.md)")));
        }
    }
    salida
}

/// `AGENTS*.md` o `.md` de skills que el agente tocó hace menos de `MINUTOS_RECIENTE` y quedaron
/// sobre su tope: el `hook stop-*` pide compactar antes de cerrar.
pub fn recientes_sobre_tope(area: &Path, casa: &Path, cfg: &ConfigProtocolo, ahora: SystemTime) -> Vec<(String, String)> {
    revisar_rutas(area, casa, cfg).into_iter()
        .filter(|(f, _)| f.excede())
        .filter(|(_, ruta)| es_reciente(ruta, ahora))
        .map(|(f, _)| ("protocolo-area".to_owned(), format!("{}: {} caracteres (tope {}); exceso +{}: compacta antes de cerrar", f.nombre, f.caracteres, f.tope, f.exceso)))
        .collect()
}

fn es_reciente(ruta: &Path, ahora: SystemTime) -> bool {
    let Ok(modificado) = std::fs::metadata(ruta).and_then(|m| m.modified()) else { return false };
    ahora.duration_since(modificado).is_ok_and(|d| d.as_secs() < MINUTOS_RECIENTE * 60)
}

/// Chequeo de topes para `docs-sync` y `docs-sync --verificar`: `Ok(n)` si todo cabe, `Err` con
/// los hallazgos si algún archivo supera su tope.
pub fn verificar_topes(area: &Path, casa: &Path) -> Result<usize, Vec<(String, String)>> {
    let cfg = ConfigProtocolo::cargar();
    let filas = revisar(area, casa, &cfg);
    let excesos = hallazgos(&filas);
    if excesos.is_empty() { Ok(filas.len()) } else { Err(excesos) }
}

/// Casa del usuario (`USERPROFILE` en Windows, `HOME` en Unix) para `~/.agents/skills`.
pub fn casa_local() -> PathBuf {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// `sentinela problemas --area <carpeta>`: tabla compacta de `AGENTS*.md` y skills instaladas más
/// avisos de D9. `0` si nada supera su tope; `1` si hay excesos (los avisos no bloquean).
pub fn problemas_area(area: &Path, json: bool) -> i32 {
    if !area.is_dir() {
        eprintln!("sentinela: área no encontrada: {}", area.display());
        return 2;
    }
    let casa = casa_local();
    let cfg = ConfigProtocolo::cargar();
    let filas = revisar(area, &casa, &cfg);
    let excesos = hallazgos(&filas);
    let desync = desincronia_d9(area, &casa);
    if json {
        let valor = serde_json::json!({
            "area": area.display().to_string(),
            "filas": filas,
            "excesos": excesos,
            "desincronia_d9": desync,
        });
        println!("{}", serde_json::to_string_pretty(&valor).unwrap_or_else(|_| "{}".to_owned()));
    } else {
        imprimir_tabla(&filas, &cfg, &excesos, &desync);
    }
    if excesos.is_empty() { 0 } else { 1 }
}

fn imprimir_tabla(filas: &[Fila], cfg: &ConfigProtocolo, excesos: &[(String, String)], desync: &[(String, String)]) {
    for f in filas {
        let estado = if f.excede() {
            format!("EXCEDE +{}", f.exceso)
        } else if f.excepcion {
            format!("techo motivado ({})", f.tope)
        } else if f.aviso(cfg.aviso) {
            format!("aviso (>= {})", cfg.aviso)
        } else {
            "ok".to_owned()
        };
        println!("{:<34} {:>6}/{:<6} {estado}", f.nombre, f.caracteres, f.tope);
    }
    for (_, d) in desync { println!("[aviso] {d}"); }
    if excesos.is_empty() {
        let avisos = filas.iter().filter(|f| f.aviso(cfg.aviso)).count();
        println!("OK ({} archivos dentro de tope; {} avisos, {} de D9)", filas.len(), avisos, desync.len());
    } else {
        for (c, d) in excesos { println!("[{c}] {d}"); }
        println!("protocolo-area: {} archivos sobre tope (de {})", excesos.len(), filas.len());
    }
}
