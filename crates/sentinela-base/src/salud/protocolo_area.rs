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
    /// Convenciones del bucle (`[protocolo.bucle]`, SG-215): dónde está la bitácora, cómo se llama
    /// la tabla de vueltas, sus columnas y marcas. Los valores por defecto son los de la skill
    /// `bucle-mejora` y el `roadmap.md` del área; otro proyecto declara los suyos sin tocar código.
    /// El eje de una fila es el texto de su columna de eje antes del primer `separador_eje`.
    pub bucle: ConfigBucle,
}

impl Default for ConfigProtocolo {
    fn default() -> Self {
        Self {
            agents_max: AGENTS_MAX_CARACTERES,
            skill_max: SKILL_MAX_CARACTERES,
            aviso: SKILL_AVISO_CARACTERES,
            excepciones: Vec::new(),
            bucle: ConfigBucle::default(),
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
            bucle: tabla.get("bucle").map_or_else(ConfigBucle::default, ConfigBucle::desde_tabla),
        }
    }

    /// Techo individual motivado para `clave`, si existe.
    pub fn techo(&self, clave: &str) -> Option<usize> {
        self.excepciones.iter().find(|(k, _)| k == clave).map(|(_, n)| *n)
    }
}

/// Convenciones del protocolo del área (SG-216): los únicos literales de convención que pueden
/// vivir fuera de `ConfigBucle`. `crates/sentinela-core/tests/sin_hardcodeos_taller.rs` impide que
/// reaparezcan en el resto de `sentinela-base` (usa estas constantes o la config).
pub const ROADMAP: &str = "roadmap.md";
pub const CARPETA_AGENTE: &str = "Agente";
pub const CARPETA_AGENTE_BARRA: &str = "Agente/";
pub const CARPETA_DOCUMENTACION: &str = "Agente/documentacion";
pub const CARPETA_PLANES: &str = "Agente/planes";
pub const CARPETA_COMPLETADOS: &str = "Agente/completados";
pub const PREFIJO_BITACORA: &str = "bucle-";
pub const SECCION_CONTEXTO: &str = "Contexto";
pub const SECCION_SIGUIENTE: &str = "Siguiente bloque";
pub const SECCION_PENDIENTES: &str = "Pendientes";
pub const SECCION_BLOQUEOS: &str = "Bloqueos";
pub const SECCION_PLANES: &str = "Planes activos";
/// Secciones fijas del `roadmap.md` (con la variante `Siguiente bloque ejecutable`).
pub const SECCIONES_ROADMAP: &[&str] = &[SECCION_CONTEXTO, SECCION_SIGUIENTE, "Siguiente bloque ejecutable", SECCION_PENDIENTES, SECCION_BLOQUEOS, SECCION_PLANES];
/// Descripción de la regla `carpeta-agente` para `sentinela reglas`.
pub const DESCRIPCION_CARPETA_AGENTE: &str = "Carpeta `Agente/` o `roadmap.md` rastreados en git (documentación local que no se publica)";

/// Convenciones del bucle (`[protocolo.bucle]`, SG-215): qué bitácora se lee, qué tabla de vueltas
/// y qué marcas. Los valores por defecto son los de la skill `bucle-mejora` + `roadmap.md` del
/// área; otro proyecto puede declarar los suyos en `config.toml` sin tocar código. Un valor vacío
/// o ausente cae al defecto. Contrato fijo: el pendiente es `- [ ] \`ID\` — …` y el eje de una fila
/// es el texto de su columna de eje antes del primer `separador_eje`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigBucle {
    /// Carpeta de la bitácora, relativa a la raíz del proyecto (`Agente/documentacion`).
    pub carpeta: String,
    /// Prefijo y sufijo del archivo de la bitácora activa (`bucle-` y `.md`).
    pub prefijo_archivo: String,
    pub sufijo_archivo: String,
    /// Se excluye el archivo cuyo nombre (en minúsculas) contenga esta marca (`historico`).
    pub excluir: String,
    /// Título de la sección de la tabla de vueltas, sin `## ` (`Registro de vueltas`).
    pub seccion: String,
    /// Marcas de la cabecera de la tabla: columna del eje (`eje,foco`), de decisión (`decisi`) y
    /// de la vuelta (`vuelta`).
    pub columna_eje: Vec<String>,
    pub columna_decision: Vec<String>,
    pub columna_vuelta: String,
    /// Prefijos de la celda de la vuelta: vuelta corta (`V`) y Hito de Contraste (`H`).
    pub prefijo_vuelta: String,
    pub prefijo_hito: String,
    /// Palabras que marcan un Hito en el eje (`hito`), una fila de Preparación (`preparaci`) y el
    /// separador entre eje y detalle (`:`).
    pub marca_hito: String,
    pub marca_preparacion: String,
    pub separador_eje: String,
    /// Marca en la fila que salta el recordatorio de monocultivo (`monocultivo-ok`) y en la línea
    /// del pendiente que declara dependencia (`depende-de:`).
    pub marca_ok: String,
    pub marca_depende: String,
    /// Marcas (en minúsculas) de un pendiente en espera de una persona (`· espera humana`, …).
    pub marcas_espera: Vec<String>,
    /// Archivo y secciones del roadmap (`roadmap.md`, `Pendientes`, `Bloqueos`).
    pub roadmap: String,
    pub seccion_pendientes: String,
    pub seccion_bloqueos: String,
}

impl Default for ConfigBucle {
    fn default() -> Self {
        Self {
            carpeta: CARPETA_DOCUMENTACION.into(),
            prefijo_archivo: PREFIJO_BITACORA.into(),
            sufijo_archivo: ".md".into(),
            excluir: "historico".into(),
            seccion: "Registro de vueltas".into(),
            columna_eje: vec!["eje".into(), "foco".into()],
            columna_decision: vec!["decisi".into()],
            columna_vuelta: "vuelta".into(),
            prefijo_vuelta: "V".into(),
            prefijo_hito: "H".into(),
            marca_hito: "hito".into(),
            marca_preparacion: "preparaci".into(),
            separador_eje: ":".into(),
            marca_ok: "monocultivo-ok".into(),
            marca_depende: "depende-de:".into(),
            marcas_espera: [
                "· espera humana", "· decisión de la usuaria", "· decision de la usuaria", "· decisión de wan",
                "· decision de wan", "espera humana:", "decisión de la usuaria:", "decision de la usuaria:",
                "decisión de wan:", "decision de wan:", "pendiente de decisión", "pendiente de decision", "espera:",
            ].iter().map(|m| (*m).to_owned()).collect(),
            roadmap: ROADMAP.into(),
            seccion_pendientes: SECCION_PENDIENTES.into(),
            seccion_bloqueos: SECCION_BLOQUEOS.into(),
        }
    }
}

impl ConfigBucle {
    /// Lee `[protocolo.bucle]` de `config.toml`; sin config o sin la tabla, los valores por defecto.
    pub fn cargar() -> Self {
        let Ok(texto) = std::fs::read_to_string(crate::config::ruta_config()) else { return Self::default() };
        let Ok(valor) = toml::from_str::<toml::Value>(&texto) else { return Self::default() };
        valor.get("protocolo").and_then(|p| p.get("bucle")).map_or_else(Self::default, Self::desde_tabla)
    }

    /// Construye la config desde la tabla `[protocolo.bucle]` (vacío o inválido cae al defecto).
    pub fn desde_tabla(tabla: &toml::Value) -> Self {
        let d = Self::default();
        let texto = |clave: &str, def: &str| tabla.get(clave).and_then(toml::Value::as_str)
            .map(str::trim).filter(|s| !s.is_empty()).map_or_else(|| def.to_owned(), str::to_owned);
        let lista = |clave: &str, def: &[String]| {
            let mut salida: Vec<String> = Vec::new();
            match tabla.get(clave) {
                Some(toml::Value::Array(a)) => salida.extend(a.iter().filter_map(toml::Value::as_str)
                    .map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty())),
                Some(toml::Value::String(s)) => salida.extend(s.split(',').map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty())),
                _ => {}
            }
            if salida.is_empty() { def.to_vec() } else { salida }
        };
        Self {
            carpeta: texto("carpeta", &d.carpeta).replace('\\', "/"),
            prefijo_archivo: texto("prefijo_archivo", &d.prefijo_archivo),
            sufijo_archivo: texto("sufijo_archivo", &d.sufijo_archivo),
            excluir: texto("excluir", &d.excluir).to_lowercase(),
            seccion: texto("seccion", &d.seccion),
            columna_eje: lista("columna_eje", &d.columna_eje),
            columna_decision: lista("columna_decision", &d.columna_decision),
            columna_vuelta: texto("columna_vuelta", &d.columna_vuelta).to_lowercase(),
            prefijo_vuelta: texto("prefijo_vuelta", &d.prefijo_vuelta),
            prefijo_hito: texto("prefijo_hito", &d.prefijo_hito),
            marca_hito: texto("marca_hito", &d.marca_hito).to_lowercase(),
            marca_preparacion: texto("marca_preparacion", &d.marca_preparacion).to_lowercase(),
            separador_eje: texto("separador_eje", &d.separador_eje),
            marca_ok: texto("marca_ok", &d.marca_ok).to_lowercase(),
            marca_depende: texto("marca_depende", &d.marca_depende).to_lowercase(),
            marcas_espera: lista("marcas_espera", &d.marcas_espera),
            roadmap: texto("roadmap", &d.roadmap),
            seccion_pendientes: texto("seccion_pendientes", &d.seccion_pendientes),
            seccion_bloqueos: texto("seccion_bloqueos", &d.seccion_bloqueos),
        }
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
