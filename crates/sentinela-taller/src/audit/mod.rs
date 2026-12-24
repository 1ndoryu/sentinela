/*! `sentinela audit`: vulnerabilidades conocidas en las dependencias, medidas en el taller.

[por que en el taller] El reparto del área manda el análisis allí (AGENTS §1); auditar el lockfile del
portátil sería medir un archivo que no es el que se compila. La réplica lleva el mismo lockfile y
`cargo audit` / `npm audit` solo necesitan el manifiesto y el lock.

[por que cachear por hash del lockfile] Es la única entrada que cambia el resultado: si el lock no
cambió desde la última vez, la respuesta es la misma aunque haya pasado un mes. La caché guarda la
salida cruda de la herramienta, no un resumen, para que un cambio de parseo no obligue a reauditar.

[por que la caché vive en `~/.local/share`] `cm-sweep` barre `/var/tmp` y `~/.cache` sin umbral; una
caché que ahí se vacíe sola no ahorra nada. */

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::cita::cita;
use crate::comandos::PATH_NODE;
use crate::contexto::Contexto;
use crate::transporte;

mod excepciones;

pub use excepciones::Excepciones;

/// Gestor de dependencias cuyo lockfile se audita.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Gestor {
    Cargo,
    Npm,
    Pnpm,
}

impl Gestor {
    /// Orden que audita ese lock en el directorio actual del taller.
    ///
    /// [por que `--package-lock-only`] Sin él, `npm audit` quiere un `node_modules` que la réplica
    /// no tiene (no viaja por Mutagen) y falla con «ENOLOCK». El lock basta para resolver el árbol.
    fn orden(self, excepciones: &Excepciones) -> String {
        match self {
            // Las excepciones vigentes del proyecto se pasan al propio `cargo audit`: si no, el
            // informe diría que hay hallazgos que el gate ya decidió aceptar.
            Gestor::Cargo => {
                let extra = excepciones.argumentos().join(" ");
                if extra.is_empty() { "cargo audit --json".to_owned() } else { format!("cargo audit --json {extra}") }
            }
            Gestor::Npm => "npm audit --json --package-lock-only".to_owned(),
            Gestor::Pnpm => "corepack pnpm audit --json".to_owned(),
        }
    }

    fn como_texto(self) -> &'static str {
        match self {
            Gestor::Cargo => "cargo",
            Gestor::Npm => "npm",
            Gestor::Pnpm => "pnpm",
        }
    }
}

/// Un aviso concreto, para poder leerlo sin abrir el JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hallazgo {
    pub gestor: Gestor,
    pub paquete: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// `critical`, `high`, `moderate`/`medium`, `low`, `info` o `sin_severidad`.
    pub severidad: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub titulo: Option<String>,
}

/// Cuántos avisos por banda. `moderate` y `medium` son la misma banda con dos nombres.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Resumen {
    pub critical: u32,
    pub high: u32,
    pub moderate: u32,
    pub low: u32,
    pub info: u32,
    /// El gestor lo reportó sin banda legible. Se cuenta aparte: un «low» por defecto es bajar
    /// la severidad de un problema real.
    pub sin_severidad: u32,
}

impl Resumen {
    fn total(&self) -> u32 {
        self.critical + self.high + self.moderate + self.low + self.info + self.sin_severidad
    }
}

/// Lo auditado de un lockfile.
#[derive(Debug, Clone, Serialize)]
pub struct Auditado {
    pub gestor: Gestor,
    /// Ruta relativa a la raíz del proyecto (`frontend/package-lock.json`).
    pub lockfile: String,
    pub resumen: Resumen,
    pub hallazgos: Vec<Hallazgo>,
    /// La respuesta salió de la caché del portátil.
    pub desde_cache: bool,
}

/// Lo que impidió auditar un lockfile.
#[derive(Debug, Clone, Serialize)]
pub struct Fallo {
    pub proyecto: String,
    pub lockfile: String,
    pub motivo: String,
}

/// Informe completo de `sentinela audit`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Informe {
    pub auditados: Vec<Auditado>,
    pub fallos: Vec<Fallo>,
    /// Excepciones que necesitan una decisión (vencidas o sin fecha).
    pub avisos: Vec<String>,
}

impl Informe {
    /// ¿Algo exige actuar? Un fallo cuenta: «no se pudo auditar» no es «está limpio».
    pub fn exige_accion(&self) -> bool {
        !self.fallos.is_empty() || self.auditados.iter().any(|a| a.resumen.total() > 0)
    }
}

/// `sentinela audit [--proyecto <id>] [--json] [--fresco]`.
#[derive(Debug, Clone, Default)]
pub struct Opciones {
    pub proyecto: Option<String>,
    pub json: bool,
    /// Ignora la caché y vuelve a preguntar al taller.
    ///
    /// [por que hace falta] La base de avisos de RUSTSEC crece sin que el lockfile cambie: una caché
    /// por hash del lock se quedaría con un «limpio» de hace semanas. `--fresco` es la salida cuando
    /// lo que se quiere es precisamente la novedad.
    pub fresco: bool,
}

/// Carpetas que no se recorren buscando lockfiles: no aportan uno propio y pesan.
const NO_ENTRAR: [&str; 6] = ["node_modules", "target", ".git", "vendor", "dist", "data"];

/// Profundidad máxima de la búsqueda. Un lockfile de un submódulo lejano no se audita aquí.
const PROFUNDIDAD: u32 = 2;

/// Lockfiles de un proyecto: `(gestor, ruta relativa)`.
pub fn lockfiles(raiz: &Path) -> Vec<(Gestor, String)> {
    let mut salida = Vec::new();
    recorrer(raiz, raiz, 0, &mut salida);
    // Orden estable: dos corridas seguidas no cambian el informe porque el sistema de archivos sí.
    salida.sort_by(|a, b| a.1.cmp(&b.1));
    salida
}

fn recorrer(raiz: &Path, dir: &Path, nivel: u32, salida: &mut Vec<(Gestor, String)>) {
    let Ok(entradas) = std::fs::read_dir(dir) else { return; };
    let mut subdirs = Vec::new();
    for entrada in entradas.flatten() {
        let nombre = entrada.file_name().to_string_lossy().into_owned();
        let ruta = entrada.path();
        if ruta.is_dir() {
            if nivel < PROFUNDIDAD && !NO_ENTRAR.contains(&nombre.as_str()) && !nombre.starts_with('.') {
                subdirs.push(ruta);
            }
            continue;
        }
        let gestor = match nombre.as_str() {
            "Cargo.lock" => Gestor::Cargo,
            "package-lock.json" => Gestor::Npm,
            "pnpm-lock.yaml" => Gestor::Pnpm,
            _ => continue,
        };
        let relativo = ruta.strip_prefix(raiz).unwrap_or(&ruta).to_string_lossy().replace('\\', "/");
        salida.push((gestor, relativo));
    }
    for sub in subdirs { recorrer(raiz, &sub, nivel + 1, salida); }
}

/// Carpeta de caché de audits. `SENTINELA_CACHE` la mueve (pruebas con caja aislada).
pub fn dir_cache() -> PathBuf {
    if let Some(ruta) = std::env::var_os("SENTINELA_CACHE") { return PathBuf::from(ruta); }
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    casa.join(".local").join("share").join("sentinela").join("audit")
}

/// Ruta de caché de un lockfile concreto, por hash de su contenido.
fn ruta_cache(proyecto: &str, gestor: Gestor, lockfile: &str, hash: u64) -> PathBuf {
    let plano: String = lockfile.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    crate::ruta::dentro(&dir_cache(), format!("{}-{}-{plano}-{hash:016x}.json", crate::mutagen::slug(proyecto), gestor.como_texto()))
}

/// Texto de un lockfile leído como bytes: el hash tiene que coincidir aunque el archivo no sea UTF-8.
fn hash_de(ruta: &Path) -> Option<u64> {
    std::fs::read(ruta).ok().map(|b| transporte::hash(&b))
}

/// Ejecuta `sentinela audit` y devuelve su código.
pub fn ejecutar(ctx: &Contexto, op: &Opciones) -> i32 {
    let informe = revisar(ctx, op);
    let codigo = if informe.exige_accion() { 1 } else { 0 };
    let texto = if op.json {
        serde_json::to_string_pretty(&informe).unwrap_or_else(|_| "{}".to_owned())
    } else {
        como_texto(&informe)
    };
    if codigo == 0 { println!("{texto}"); } else { eprintln!("{texto}"); }
    codigo
}

/// SG-128: telemetria de reglas sobre los proyectos objetivos (analisis local completo).
/// Cuenta disparos por regla y hallazgos callados por `sentinela.toml`; no firma sello.
pub fn telemetria_reglas(ctx: &Contexto, proyecto: Option<&str>, json: bool) -> i32 {
    let objetivos = match objetivos_auditables(ctx, proyecto) {
        Ok(o) => o,
        Err(fallo) => { eprintln!("sentinela: {} ({})", fallo.motivo, fallo.proyecto); return 2; }
    };
    let mut conteo: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut callados = 0usize;
    for ficha in objetivos {
        let raiz = ctx.raiz(ficha);
        let archivos = sentinela_core::descubrir::descubrir(&raiz);
        let resultado = sentinela_core::motor::correr(&raiz, archivos, true);
        callados += resultado.callados;
        for hallazgo in &resultado.hallazgos {
            *conteo.entry(hallazgo.regla.to_owned()).or_default() += 1;
        }
    }
    let mut filas: Vec<(usize, &String)> = conteo.iter().map(|(r, n)| (*n, r)).collect();
    filas.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    if json {
        let lista: Vec<serde_json::Value> = filas.iter()
            .map(|(n, r)| serde_json::json!({ "regla": r, "disparos": n })).collect();
        println!("{}", serde_json::to_string_pretty(&serde_json::json!({
            "disparos_por_regla": lista, "supresiones": callados })).unwrap_or_default());
    } else {
        for (n, regla) in &filas { println!("{n:>6}  {regla}"); }
        println!("supresiones (calladas por sentinela.toml): {callados}");
    }
    0
}

/// Audita los proyectos pedidos (o todos los activos con lockfile).
pub fn revisar(ctx: &Contexto, op: &Opciones) -> Informe {
    let mut informe = Informe::default();
    let objetivos = match objetivos_auditables(ctx, op.proyecto.as_deref()) {
        Ok(o) => o,
        Err(fallo) => {
            informe.fallos.push(fallo);
            return informe;
        }
    };
    for ficha in objetivos { auditar_ficha(ctx, op, ficha, &mut informe); }
    informe
}

/// Audita los lockfiles de una ficha y anota el resultado en el informe.
fn auditar_ficha(ctx: &Contexto, op: &Opciones, ficha: &crate::ficha::Ficha, informe: &mut Informe) {
    let raiz = ctx.raiz(ficha);
    // Las excepciones son del proyecto, no del lockfile: se leen una vez y valen para todos.
    let excepciones = excepciones_de(&raiz);
    informe.avisos.extend(excepciones.avisos().into_iter().map(|a| format!("{}: {a}", ficha.id)));
    for (gestor, relativo) in lockfiles(&raiz) {
        match auditar(ctx, op, ficha.id.as_str(), &raiz, gestor, &relativo, &excepciones) {
            Ok(a) => informe.auditados.push(a),
            Err(e) => informe.fallos.push(fallo_de(ficha, relativo, &e)),
        }
    }
}

/// Fallo de informe de un lockfile, con el proyecto y el motivo.
fn fallo_de(ficha: &crate::ficha::Ficha, lockfile: String, e: &anyhow::Error) -> Fallo {
    Fallo { proyecto: ficha.id.clone(), lockfile, motivo: e.to_string() }
}

/// Fichas a auditar: la pedida o todas las activas. Un id desconocido es un fallo del informe.
fn objetivos_auditables<'a>(ctx: &'a Contexto, id: Option<&str>) -> Result<Vec<&'a crate::ficha::Ficha>, Fallo> {
    match id {
        Some(id) => ctx.registro.por_id(id).map(|f| vec![f]).ok_or_else(|| Fallo {
            proyecto: id.to_owned(), lockfile: "-".to_owned(), motivo: "no está en el registro".to_owned(),
        }),
        None => {
            let ignorados = crate::gestion::proyectos::ids_ignorados();
            Ok(ctx.registro.proyectos.iter().filter(|f| !f.sin_servicio && !f.sin_escanear && !ignorados.contains(&f.id)).collect())
        }
    }
}

/// Excepciones del proyecto: `.cargo/audit.toml` en la raíz o en `pulse/`.
///
/// [por que las dos rutas] Los proyectos de `glorytemplate` llevan el backend Rust en `pulse/`; el
/// resto, en la raíz. Se aceptan las dos y manda la primera que exista.
pub fn excepciones_de(raiz: &Path) -> Excepciones {
    for sub in [".cargo/audit.toml", "pulse/.cargo/audit.toml"] {
        if let Ok(toml) = std::fs::read_to_string(crate::ruta::dentro(raiz, sub)) {
            return excepciones::leer(&toml, &excepciones::hoy());
        }
    }
    Excepciones::default()
}

/// Audita un lockfile: caché primero, taller después.
fn auditar(
    ctx: &Contexto, op: &Opciones, proyecto: &str, raiz: &Path, gestor: Gestor,
    relativo: &str, excepciones: &Excepciones,
) -> anyhow::Result<Auditado> {
    let local = crate::ruta::dentro(raiz, relativo);
    let hash = hash_de(&local).ok_or_else(|| anyhow::anyhow!("no se pudo leer {}", local.display()))?;
    let cache = ruta_cache(proyecto, gestor, relativo, hash);
    if !op.fresco {
        if let Ok(texto) = std::fs::read_to_string(&cache) {
            if let Ok(mut auditado) = interpretar(gestor, relativo, &texto) {
                auditado.desde_cache = true;
                return Ok(auditado);
            }
            // Una caché corrupta no es un resultado: se ignora y se vuelve a preguntar.
        }
    }
    let crudo = correr_remoto(ctx, proyecto, gestor, relativo, excepciones)?;
    let auditado = interpretar(gestor, relativo, &crudo)?;
    // Un fallo al escribir la caché no invalida el resultado: solo cuesta la próxima vez.
    if let Some(padre) = cache.parent() {
        let _ = std::fs::create_dir_all(padre); // si no se puede crear la carpeta, no se cachea y listo
        let _ = std::fs::write(&cache, &crudo); // cache best-effort: si falla, el proximo audit vuelve a preguntar
    }
    Ok(auditado)
}

/// Corre el audit en el taller sobre la réplica.
fn correr_remoto(
    ctx: &Contexto, proyecto: &str, gestor: Gestor, relativo: &str, excepciones: &Excepciones,
) -> anyhow::Result<String> {
    ctx.exigir_taller()?;
    let dir_remoto = format!("{}/{proyecto}", ctx.ajustes.dir_remoto.trim_end_matches('/'));
    let sub = Path::new(relativo).parent().map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    let dir = if sub.is_empty() { dir_remoto } else { format!("{dir_remoto}/{sub}") };
    // [por que el PATH del node] `npm` y `corepack` viven en el fnm que un ssh no interactivo no
    // activa; sin él la orden sale 127 y parecería que el proyecto no tiene lockfile.
    let interno = format!("{PATH_NODE}cd {} && {}", cita(&dir), gestor.orden(excepciones));
    let salida = transporte::correr(&ctx.ajustes.host, &format!("bash -lc {}", cita(&interno)), &[], &ctx.ajustes)?;
    if salida.stdout.trim().is_empty() {
        anyhow::bail!("{} {} no dio salida (código {}): {}", gestor.como_texto(), relativo, salida.codigo, salida.stderr.trim());
    }
    Ok(salida.stdout)
}

/// Interpreta la salida JSON de cada gestor. Formas distintas, mismo resumen.
pub fn interpretar(gestor: Gestor, relativo: &str, crudo: &str) -> anyhow::Result<Auditado> {
    let valor: serde_json::Value = serde_json::from_str(crudo)
        .map_err(|e| anyhow::anyhow!("salida de {} no es JSON ({e})", gestor.como_texto()))?;
    let mut hallazgos = Vec::new();
    for (paquete, severidad, id, titulo) in avisos(&valor) {
        hallazgos.push(Hallazgo { gestor, paquete, id, severidad, titulo });
    }
    hallazgos.sort_by(|a, b| a.paquete.cmp(&b.paquete).then_with(|| a.id.cmp(&b.id)));
    let mut resumen = Resumen::default();
    for h in &hallazgos { resumen.sumar(&h.severidad); }
    Ok(Auditado { gestor, lockfile: relativo.to_owned(), resumen, hallazgos, desde_cache: false })
}

impl Resumen {
    /// Suma una severidad declarada; cualquier otra cosa cuenta como `sin_severidad`.
    fn sumar(&mut self, severidad: &str) {
        match severidad {
            "critical" => self.critical += 1,
            "high" => self.high += 1,
            "moderate" | "medium" => self.moderate += 1,
            "low" => self.low += 1,
            "info" | "informational" => self.info += 1,
            _ => self.sin_severidad += 1,
        }
    }
}

/// Avisos de la salida, en la forma de cada gestor. `(paquete, severidad, id, título)`.
fn avisos(v: &serde_json::Value) -> Vec<(String, String, Option<String>, Option<String>)> {
    let texto = |valor: &serde_json::Value| valor.as_str().map(str::to_owned);
    let mut salida = Vec::new();
    let vulns = &v["vulnerabilities"];
    // cargo-audit: `vulnerabilities.list[]` con `advisory` dentro.
    if let Some(lista) = vulns["list"].as_array() {
        for item in lista {
            let adv = &item["advisory"];
            let paquete = texto(&adv["package"]).or_else(|| texto(&item["package"])).unwrap_or_else(|| "?".to_owned());
            salida.push((paquete, texto(&adv["severity"]).unwrap_or_else(|| "sin_severidad".to_owned()), texto(&adv["id"]), texto(&adv["title"])));
        }
        return salida;
    }
    // npm 7+: mapa `paquete -> {severity, via}`.
    if let Some(mapa) = vulns.as_object() {
        for (paquete, entrada) in mapa {
            let via = entrada["via"].as_array().and_then(|v| v.iter().find(|x| x.is_object()));
            let titulo = via.and_then(|x| texto(&x["title"]));
            let id = via.and_then(|x| texto(&x["url"]));
            salida.push((paquete.clone(), texto(&entrada["severity"]).unwrap_or_else(|| "sin_severidad".to_owned()), id, titulo));
        }
        return salida;
    }
    // pnpm (y npm 6): `advisories` indexado por id.
    if let Some(mapa) = v["advisories"].as_object() {
        for (id, adv) in mapa {
            let paquete = texto(&adv["module_name"]).or_else(|| texto(&adv["name"])).unwrap_or_else(|| "?".to_owned());
            salida.push((paquete, texto(&adv["severity"]).unwrap_or_else(|| "sin_severidad".to_owned()), Some(id.clone()), texto(&adv["title"])));
        }
    }
    salida
}

/// Texto compacto: una línea por lockfile con su conteo, y los avisos con severidad alta.
pub fn como_texto(informe: &Informe) -> String {
    let mut lineas = Vec::new();
    for a in &informe.auditados {
        let nota = if a.desde_cache { " (caché)" } else { "" };
        lineas.push(format!(
            "{} {:<24} {} crítico, {} alto, {} medio, {} bajo{}",
            a.lockfile, a.gestor.como_texto(), a.resumen.critical, a.resumen.high,
            a.resumen.moderate, a.resumen.low, nota,
        ));
        for h in a.hallazgos.iter().filter(|h| matches!(h.severidad.as_str(), "critical" | "high")) {
            lineas.push(format!("  {} {:<28} {}{}", h.severidad, h.paquete,
                h.id.as_deref().unwrap_or(""), h.titulo.as_deref().map(|t| format!(" · {t}")).unwrap_or_default()));
        }
    }
    for f in &informe.fallos {
        lineas.push(format!("fallo  {} {}: {}", f.proyecto, f.lockfile, f.motivo));
    }
    for a in &informe.avisos {
        lineas.push(format!("aviso  {a}"));
    }
    if lineas.is_empty() {
        lineas.push("audit: ningún proyecto del área tiene lockfile".to_owned());
    }
    let total: u32 = informe.auditados.iter().map(|a| a.resumen.total()).sum();
    lineas.push(format!(
        "{} lockfiles auditados, {} avisos de dependencias, {} fallos",
        informe.auditados.len(), total, informe.fallos.len(),
    ));
    lineas.join("\n")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_lockfile_se_busca_bajo_la_raiz_y_no_en_las_pesadas() {
        let raiz = std::env::temp_dir().join(format!("sentinela-audit-{}", std::process::id()));
        let _ = std::fs::create_dir_all(raiz.join("frontend"));
        let _ = std::fs::create_dir_all(raiz.join("node_modules/x"));
        let _ = std::fs::create_dir_all(raiz.join("target"));
        let _ = std::fs::write(raiz.join("Cargo.lock"), "").ok();
        let _ = std::fs::write(raiz.join("frontend/package-lock.json"), "").ok();
        let _ = std::fs::write(raiz.join("node_modules/x/package-lock.json"), "").ok();
        let _ = std::fs::write(raiz.join("target/package-lock.json"), "").ok();
        let encontrados = lockfiles(&raiz);
        let rutas: Vec<&str> = encontrados.iter().map(|(_, r)| r.as_str()).collect();
        assert_eq!(rutas, vec!["Cargo.lock", "frontend/package-lock.json"]);
        assert_eq!(encontrados[0].0, Gestor::Cargo);
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn cargo_audit_se_lee_por_list() -> anyhow::Result<()> {
        let crudo = r#"{"vulnerabilities":{"found":2,"count":2,"list":[
            {"advisory":{"id":"RUSTSEC-2021-0071","package":"time","severity":"high","title":"Segfault"}},
            {"advisory":{"id":"RUSTSEC-2020-0001","package":"otro","severity":"unknown","title":"x"}}]}}"#;
        let a = interpretar(Gestor::Cargo, "Cargo.lock", crudo)?;
        assert_eq!((a.resumen.high, a.resumen.sin_severidad, a.resumen.total()), (1, 1, 2));
        assert_eq!(a.hallazgos[0].paquete, "otro", "orden por paquete");
        Ok(())
    }

    #[test]
    fn npm_se_lee_del_mapa_de_vulnerabilidades() -> anyhow::Result<()> {
        let crudo = r#"{"auditReportVersion":2,"vulnerabilities":{
            "lodash":{"severity":"moderate","via":[{"title":"Prototype Pollution","url":"https://x/1"}]},
            "vite":{"severity":"critical","via":["lodash"]}}}"#;
        let a = interpretar(Gestor::Npm, "package-lock.json", crudo)?;
        assert_eq!((a.resumen.critical, a.resumen.moderate, a.resumen.total()), (1, 1, 2));
        Ok(())
    }

    #[test]
    fn sin_vulnerabilidades_el_resumen_queda_vacio() -> anyhow::Result<()> {
        let crudo = r#"{"vulnerabilities":{"found":0,"count":0,"list":[]}}"#;
        let a = interpretar(Gestor::Cargo, "Cargo.lock", crudo)?;
        assert_eq!(a.resumen.total(), 0);
        assert!(a.hallazgos.is_empty());
        Ok(())
    }

    #[test]
    fn una_salida_que_no_es_json_es_fallo_y_no_un_cero() {
        assert!(interpretar(Gestor::Npm, "package-lock.json", "npm error ENOLOCK").is_err());
    }

    #[test]
    fn las_excepciones_vigentes_van_a_la_orden_de_cargo() {
        let mut e = Excepciones::default();
        e.vigentes.push("RUSTSEC-2021-0071".to_owned());
        assert_eq!(Gestor::Cargo.orden(&e), "cargo audit --json --ignore RUSTSEC-2021-0071");
        assert_eq!(Gestor::Cargo.orden(&Excepciones::default()), "cargo audit --json");
        // npm no tiene excepciones declarativas: su orden no cambia.
        assert_eq!(Gestor::Npm.orden(&e), "npm audit --json --package-lock-only");
    }

    #[test]
    fn las_excepciones_se_buscan_en_la_raiz_y_en_pulse() {
        let raiz = std::env::temp_dir().join(format!("sentinela-audit-exc-{}", std::process::id()));
        let _ = std::fs::create_dir_all(raiz.join("pulse/.cargo"));
        let _ = std::fs::write(raiz.join("pulse/.cargo/audit.toml"), "ignore = [\"RUSTSEC-2020-0001\"]\n");
        assert_eq!(excepciones_de(&raiz).sin_fecha, vec!["RUSTSEC-2020-0001"]);
        // La raíz gana si existen las dos: es la del proyecto que de verdad compila.
        let _ = std::fs::create_dir_all(raiz.join(".cargo"));
        let _ = std::fs::write(raiz.join(".cargo/audit.toml"), "ignore = [\"RUSTSEC-2020-0002\"]\n");
        assert_eq!(excepciones_de(&raiz).sin_fecha, vec!["RUSTSEC-2020-0002"]);
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
