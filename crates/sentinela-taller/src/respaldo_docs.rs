/*! SG-210f: respaldo versionado en GitHub privado de los documentos del protocolo (`AGENTS*.md` +
skills instaladas) y de los documentos vivos de cada proyecto (`roadmap.md` + `Agente/...`).

[por que el commit es legible] El repo de respaldo se audita en GitHub: el asunto dice qué archivos
cambiaron y cuántos caracteres ganó o perdió cada uno (`chore(respaldo): protocolo/AGENTS.md
(+120 chars)`), y el cuerpo lista todos con el antes y el después.
[por que el filtro de privacidad no bloquea rutas ni IPs] El repo es privado y los documentos del
protocolo llevan por diseño las rutas del área y el mapa de máquinas; lo que no puede entrar es un
secreto (`token`, `secreto-asignado`) ni un término privado de `privacidad.local.toml`.
[por que el espejo local] Se compara por SHA-256 contra el clon en `dir_espejo`: sin cambios sale
sin red, y si el push falla el commit queda en el espejo y se empuja en la siguiente pasada. */

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use sentinela_base::config::RespaldoDocs;
use sentinela_base::privacidad::Hallazgo;

/// Reglas de privacidad que bloquean el respaldo: secretos y términos privados.
const REGLAS_QUE_BLOQUEAN: [&str; 3] = ["token", "secreto-asignado", "termino-privado"];
/// Segundos máximos para clonar o empujar: si la red no responde, el commit local se conserva.
const TIMEOUT_RED_S: u64 = 20;
/// Archivos listados en el asunto del commit; el cuerpo lleva la lista completa con deltas.
const MAX_ASUNTO: usize = 8;
/// Contador para no compartir el temporal de salida entre hilos del mismo proceso.
static CONTADOR_GIT: AtomicU64 = AtomicU64::new(0);

/// Opciones de `sentinela respaldo-docs`.
#[derive(Debug, Clone, Default)]
pub struct Opciones {
    /// Solo protocolo y skills instaladas (`repo_protocolo`).
    pub solo_protocolo: bool,
    /// Solo los docs vivos de este proyecto (`repo_agentes`).
    pub proyecto: Option<String>,
    /// Comita en el espejo local sin empujar.
    pub sin_push: bool,
    /// Enseña qué cambiaría sin escribir, commitear ni empujar.
    pub dry_run: bool,
    /// Config de términos privados; `None` usa `privacidad.local.toml` del usuario.
    pub privacidad: Option<PathBuf>,
    /// Tope en segundos para el push; `None` usa `TIMEOUT_RED_S`.
    pub timeout_push_s: Option<u64>,
}

/// `AGENTS*.md` del área y todos los archivos de las skills instaladas en `casa`, con la ruta
/// relativa del repo de respaldo (`protocolo/...` y `skills/...`).
pub fn archivos_protocolo(area: &Path, casa: &Path) -> Vec<(PathBuf, String)> {
    let area = area.canonicalize().unwrap_or_else(|_| area.to_path_buf());
    let casa = casa.canonicalize().unwrap_or_else(|_| casa.to_path_buf());
    let mut archivos = Vec::new();
    for nombre in sentinela_base::salud::protocolo_area::DOCS_AREA {
        let ruta = crate::ruta::dentro(&area, nombre);
        if ruta.is_file() {
            archivos.push((ruta, format!("protocolo/{nombre}")));
        }
    }
    let skills = casa.join(".agents").join("skills");
    let mut de_skills = Vec::new();
    if skills.is_dir() {
        archivos_skill(&skills, &skills, &mut de_skills);
    }
    de_skills.sort_by(|a, b| a.1.cmp(&b.1));
    archivos.extend(de_skills);
    archivos
}

fn archivos_skill(base: &Path, dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entradas: Vec<_> = rd.flatten().collect();
    entradas.sort_by_key(|e| e.file_name());
    for e in entradas {
        let ruta = e.path();
        let nombre = e.file_name().to_string_lossy().into_owned();
        if matches!(nombre.as_str(), "__pycache__" | ".git" | "node_modules" | "target") || nombre.ends_with(".pyc") { continue; }
        if ruta.is_dir() {
            archivos_skill(base, &ruta, out);
        } else if ruta.is_file() {
            let rel = ruta.strip_prefix(base).unwrap_or(&ruta).to_string_lossy().replace('\\', "/");
            out.push((ruta, format!("skills/{rel}")));
        }
    }
}

/// Documentos vivos de un proyecto del área: `roadmap.md` y `Agente/{documentacion/bucle-*.md,
/// planes/*.md, lecciones/*.md, prevencion/*.md}`, solo `.md` y sin `backup*`.
pub fn archivos_proyecto(area: &Path, id: &str) -> anyhow::Result<Vec<(PathBuf, String)>> {
    if id.is_empty() || id == "." || id == ".." || id.contains(['/', '\\']) {
        anyhow::bail!("id de proyecto inválido: '{id}'");
    }
    let dir = crate::ruta::dentro(area, id);
    if !dir.is_dir() {
        anyhow::bail!("proyecto '{id}' no encontrado en {}", area.display());
    }
    let mut archivos = Vec::new();
    let roadmap = dir.join("roadmap.md");
    if roadmap.is_file() {
        archivos.push((roadmap, format!("proyectos/{id}/roadmap.md")));
    }
    let agente = dir.join("Agente");
    for (sub, prefijo) in [("documentacion", Some("bucle-")), ("planes", None), ("lecciones", None), ("prevencion", None)] {
        md_vivos(&crate::ruta::dentro(&agente, sub), id, sub, prefijo, &mut archivos);
    }
    Ok(archivos)
}

fn md_vivos(dir: &Path, id: &str, sub: &str, prefijo: Option<&str>, out: &mut Vec<(PathBuf, String)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entradas: Vec<_> = rd.flatten().collect();
    entradas.sort_by_key(|e| e.file_name());
    for e in entradas {
        let ruta = e.path();
        if !ruta.is_file() { continue; }
        let nombre = e.file_name().to_string_lossy().into_owned();
        let clave = nombre.to_ascii_lowercase();
        if clave.starts_with("backup") || !clave.ends_with(".md") { continue; }
        if prefijo.is_some_and(|p| !clave.starts_with(p)) { continue; }
        out.push((ruta, format!("proyectos/{id}/Agente/{sub}/{nombre}")));
    }
}

/// `sentinela respaldo-docs`: respalda protocolo/skills y/o proyectos según `op` y la config.
pub fn ejecutar(cfg: &RespaldoDocs, area: &Path, casa: &Path, op: &Opciones) -> i32 {
    if op.solo_protocolo && op.proyecto.is_some() {
        eprintln!("sentinela: respaldo-docs: elige --solo-protocolo o --proyecto, no los dos");
        return 2;
    }
    if !cfg.activo && !op.dry_run {
        println!("respaldo-docs desactivado ([respaldo_docs] activo = false); usa --dry-run para revisar sin activar");
        return 0;
    }
    let espejo = expandir_espejo(&cfg.dir_espejo, casa);
    if op.solo_protocolo {
        return respaldar_protocolo(cfg, area, casa, &espejo, op);
    }
    if let Some(id) = &op.proyecto {
        return respaldar_proyecto(cfg, area, &espejo, id, op);
    }
    let mut codigo = 0;
    if cfg.repo_protocolo.is_some() {
        codigo = respaldar_protocolo(cfg, area, casa, &espejo, op);
    }
    if cfg.repo_agentes.is_some() {
        for id in proyectos_del_area(area) {
            let rc = respaldar_proyecto(cfg, area, &espejo, &id, op);
            if rc > codigo { codigo = rc; }
        }
    }
    codigo
}

/// Enganche de `sentinela close` (SG-210f): con `[respaldo_docs]` activo y `repo_agentes`
/// configurado, respalda los docs vivos del proyecto cerrado. Nunca cambia el resultado del cierre.
pub fn tras_cerrar(proyecto: &str) {
    let Some(cfg) = sentinela_base::config::respaldo_docs() else { return; };
    if !cfg.activo || cfg.repo_agentes.is_none() { return; }
    let Ok(area) = sentinela_base::area::area_por_defecto() else {
        eprintln!("aviso: respaldo-docs: no encuentro el área de trabajo; respaldo del cierre omitido");
        return;
    };
    let casa = sentinela_base::salud::protocolo_area::casa_local();
    let espejo = expandir_espejo(&cfg.dir_espejo, &casa);
    let Some(url) = cfg.repo_agentes.as_deref() else { return };
    if !crate::ruta::dentro(&espejo, nombre_clon(url)).join(".git").is_dir() {
        eprintln!("aviso: respaldo-docs: sin espejo local de {url}; corre `sentinela respaldo-docs --proyecto {proyecto}`");
        return;
    }
    let op = Opciones { proyecto: Some(proyecto.to_owned()), timeout_push_s: Some(2), ..Default::default() };
    let codigo = ejecutar(&cfg, &area, &casa, &op);
    if codigo == 1 {
        eprintln!("aviso: respaldo-docs bloqueó el respaldo del cierre (ver arriba)");
    }
}

fn respaldar_protocolo(cfg: &RespaldoDocs, area: &Path, casa: &Path, espejo: &Path, op: &Opciones) -> i32 {
    let Some(url) = cfg.repo_protocolo.as_deref() else {
        eprintln!("sentinela: respaldo-docs: falta repo_protocolo en [respaldo_docs]");
        return 2;
    };
    let archivos = archivos_protocolo(area, casa);
    respaldar_repo(url, espejo, &archivos, &["protocolo/", "skills/"], op)
}

fn respaldar_proyecto(cfg: &RespaldoDocs, area: &Path, espejo: &Path, id: &str, op: &Opciones) -> i32 {
    let Some(url) = cfg.repo_agentes.as_deref() else {
        eprintln!("sentinela: respaldo-docs: falta repo_agentes en [respaldo_docs]");
        return 2;
    };
    let archivos = match archivos_proyecto(area, id) {
        Ok(a) => a,
        Err(e) => { eprintln!("sentinela: respaldo-docs: {e}"); return 2; }
    };
    let prefijo = format!("proyectos/{id}/");
    respaldar_repo(url, espejo, &archivos, &[prefijo.as_str()], op)
}

/// Proyectos del área con docs vivos: carpetas con `roadmap.md` o `Agente/` (sin ignorados).
fn proyectos_del_area(area: &Path) -> Vec<String> {
    let ignorados = crate::proyectos::ids_ignorados();
    let Ok(rd) = std::fs::read_dir(area) else { return Vec::new() };
    let mut ids: Vec<String> = rd.flatten().filter_map(|e| {
        let ruta = e.path();
        if !ruta.is_dir() { return None; }
        let id = e.file_name().to_string_lossy().into_owned();
        if ignorados.contains(&id) || id.starts_with('.') { return None; }
        (ruta.join("roadmap.md").is_file() || ruta.join("Agente").is_dir()).then_some(id)
    }).collect();
    ids.sort();
    ids
}

fn respaldar_repo(url: &str, dir_espejo: &Path, archivos: &[(PathBuf, String)], prefijos: &[&str], op: &Opciones) -> i32 {
    let nombre = nombre_clon(url);
    let espejo = crate::ruta::dentro(dir_espejo, &nombre);
    if !espejo.join(".git").is_dir() {
        if let Err(e) = clonar(url, &espejo, TIMEOUT_RED_S) {
            eprintln!("aviso: respaldo-docs: no se pudo clonar {url} en {}: {}", espejo.display(), una_linea(&e));
            return 0;
        }
    }
    let cambios = calcular_cambios(&espejo, archivos, prefijos);
    if cambios.is_empty() {
        return sin_cambios(&espejo, &nombre, op);
    }
    let hallazgos = match hallazgos_privacidad(&cambios, &op.privacidad) {
        Ok(h) => h,
        Err(e) => { eprintln!("sentinela: respaldo-docs: no se pudo revisar privacidad: {e}"); return 2; }
    };
    if !hallazgos.is_empty() {
        for h in &hallazgos { eprintln!("{}", h.como_texto()); }
        eprintln!("sentinela: respaldo-docs bloqueado: {} hallazgo(s) de privacidad en {nombre}; no se comitea ni se sube nada", hallazgos.len());
        return 1;
    }
    let (asunto, cuerpo) = asunto_y_cuerpo(&cambios);
    if op.dry_run {
        println!("respaldo-docs (dry-run): {} archivo(s) cambiarían en {nombre}: {asunto}", cambios.len());
        return 0;
    }
    let sha = match aplicar_cambios(&espejo, &cambios, &asunto, &cuerpo) {
        Ok(s) => s,
        Err(e) => { eprintln!("sentinela: respaldo-docs: {e}"); return 2; }
    };
    empujar(&espejo, &nombre, &sha, &asunto, cambios.len(), op)
}

/// Sin cambios en la fuente: sale sin red salvo que el espejo tenga commits pendientes de empujar.
fn sin_cambios(espejo: &Path, nombre: &str, op: &Opciones) -> i32 {
    if op.dry_run || op.sin_push {
        println!("OK sin cambios: {nombre}");
        return 0;
    }
    let pendientes = commits_sin_empujar(espejo);
    if pendientes == 0 {
        println!("OK sin cambios: {nombre}");
        return 0;
    }
    let timeout = op.timeout_push_s.unwrap_or(TIMEOUT_RED_S);
    match git_red(espejo, &["push", "--quiet", "origin", "HEAD"], timeout) {
        Ok(_) => println!("OK sin cambios: {nombre} ({pendientes} commit(s) pendiente(s) empujado(s))"),
        Err(e) => eprintln!("aviso: respaldo-docs: {nombre} tiene {pendientes} commit(s) locales sin empujar; push falló: {}", una_linea(&e)),
    }
    0
}

fn empujar(espejo: &Path, nombre: &str, sha: &str, asunto: &str, n: usize, op: &Opciones) -> i32 {
    if op.sin_push {
        println!("OK (respaldo-docs: {n} archivos, commit {sha}, sin push: {nombre}: {asunto})");
        return 0;
    }
    let timeout = op.timeout_push_s.unwrap_or(TIMEOUT_RED_S);
    match git_red(espejo, &["push", "--quiet", "origin", "HEAD"], timeout) {
        Ok(_) => println!("OK (respaldo-docs: {n} archivos, commit {sha}, push OK: {nombre}: {asunto})"),
        Err(e) => {
            eprintln!("aviso: respaldo-docs: commit {sha} guardado en el espejo local ({nombre}); push falló: {}", una_linea(&e));
            println!("OK (respaldo-docs: {n} archivos, commit {sha}, commit local: {nombre}: {asunto})");
        }
    }
    0
}

/// Clona el repo de respaldo en el espejo local (crea la carpeta padre si falta).
fn clonar(url: &str, espejo: &Path, timeout_s: u64) -> Result<(), String> {
    let Some(padre) = espejo.parent() else { return Err("el espejo no tiene carpeta padre".to_owned()); };
    let Some(nombre) = espejo.file_name() else { return Err("el espejo no tiene nombre de carpeta".to_owned()); };
    std::fs::create_dir_all(padre).map_err(|e| format!("no se pudo crear {}: {e}", padre.display()))?;
    git_red(padre, &["clone", "--quiet", url, &nombre.to_string_lossy()], timeout_s).map(|_| ())
}

/// Cambios entre los archivos fuente y el espejo para las carpetas indicadas (`prefijos`).
fn calcular_cambios(espejo: &Path, archivos: &[(PathBuf, String)], prefijos: &[&str]) -> Vec<Cambio> {
    let mut cambios = Vec::new();
    let mut vistos: Vec<String> = Vec::new();
    for (local, rel) in archivos {
        let Ok(bytes) = std::fs::read(local) else { continue };
        let sha = sentinela_base::sha256::bytes_a_hex(&sentinela_base::sha256::sha256(&bytes));
        let viejo = std::fs::read(crate::ruta::dentro(espejo, rel)).ok();
        let igual = viejo.as_deref().is_some_and(|v| sentinela_base::sha256::bytes_a_hex(&sentinela_base::sha256::sha256(v)) == sha);
        vistos.push(rel.clone());
        if !igual {
            cambios.push(Cambio { rel: rel.clone(), nuevo: Some(bytes), viejo });
        }
    }
    for rel in rastreados(espejo, prefijos) {
        if vistos.contains(&rel) { continue; }
        let viejo = std::fs::read(crate::ruta::dentro(espejo, &rel)).ok();
        cambios.push(Cambio { rel, nuevo: None, viejo });
    }
    cambios.sort_by(|a, b| a.rel.cmp(&b.rel));
    cambios
}

/// Archivos rastreados por el espejo bajo los prefijos dados (`git ls-files -z -- <prefijos>`).
fn rastreados(espejo: &Path, prefijos: &[&str]) -> Vec<String> {
    if !espejo.join(".git").is_dir() { return Vec::new(); }
    let mut args = vec!["ls-files", "-z", "--"];
    args.extend_from_slice(prefijos);
    let Ok(salida) = git(espejo, &args) else { return Vec::new() };
    salida.split('\0').filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

/// Hallazgos de privacidad que bloquean el respaldo en lo que se subiría (archivos con contenido).
fn hallazgos_privacidad(cambios: &[Cambio], cfg: &Option<PathBuf>) -> anyhow::Result<Vec<Hallazgo>> {
    let mut salida = Vec::new();
    for c in cambios {
        let Some(bytes) = c.nuevo.as_deref() else { continue };
        let texto = String::from_utf8_lossy(bytes);
        let hallazgos = crate::privacidad::revisar_texto(&texto, &c.rel, cfg)?;
        salida.extend(hallazgos.into_iter().filter(|h| REGLAS_QUE_BLOQUEAN.contains(&h.regla)));
    }
    Ok(salida)
}

fn caracteres(bytes: &[u8]) -> usize {
    String::from_utf8_lossy(bytes).chars().count()
}

/// Asunto legible con el delta de caracteres por archivo y cuerpo con el antes → después completo.
fn asunto_y_cuerpo(cambios: &[Cambio]) -> (String, String) {
    let mut partes = Vec::new();
    let mut cuerpo = String::new();
    for c in cambios {
        let viejo = c.viejo.as_deref().map_or(0, caracteres);
        let nuevo = c.nuevo.as_deref().map_or(0, caracteres);
        let delta = nuevo as i64 - viejo as i64;
        partes.push(format!("{} ({delta:+} chars)", c.rel));
        cuerpo.push_str(&format!("- {}: {viejo} → {nuevo} chars ({delta:+})\n", c.rel));
    }
    let mut asunto = partes.iter().take(MAX_ASUNTO).cloned().collect::<Vec<_>>().join(", ");
    if partes.len() > MAX_ASUNTO {
        asunto.push_str(&format!(", … y {} más", partes.len() - MAX_ASUNTO));
    }
    (format!("chore(respaldo): {asunto}"), cuerpo)
}

/// Aplica un cambio al árbol del espejo: escribe el contenido nuevo o borra el archivo.
fn aplicar_uno(espejo: &Path, c: &Cambio) -> Result<(), String> {
    let destino = crate::ruta::dentro(espejo, &c.rel);
    let Some(bytes) = &c.nuevo else {
        if destino.exists() {
            std::fs::remove_file(&destino).map_err(|e| format!("no se pudo borrar {}: {e}", destino.display()))?;
        }
        return Ok(());
    };
    if let Some(padre) = destino.parent() {
        std::fs::create_dir_all(padre).map_err(|e| format!("no se pudo crear {}: {e}", padre.display()))?;
    }
    std::fs::write(&destino, bytes).map_err(|e| format!("no se pudo escribir {}: {e}", destino.display()))?;
    Ok(())
}

/// Escribe/borra los archivos en el espejo, los prepara uno a uno y comitea; devuelve el sha corto.
fn aplicar_cambios(espejo: &Path, cambios: &[Cambio], asunto: &str, cuerpo: &str) -> Result<String, String> {
    for c in cambios {
        aplicar_uno(espejo, c)?;
        git(espejo, &["add", "--", &c.rel])?;
    }
    git(espejo, &["-c", "user.name=sentinela", "-c", "user.email=sentinela@localhost", "commit", "-q", "-m", asunto, "-m", cuerpo])?;
    let sha = git(espejo, &["rev-parse", "--short", "HEAD"])?;
    Ok(sha.trim().to_owned())
}

/// Commits locales que el remoto no tiene (`rev-list --count HEAD --not --remotes`).
fn commits_sin_empujar(espejo: &Path) -> usize {
    git(espejo, &["rev-list", "--count", "HEAD", "--not", "--remotes"]).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

fn expandir_espejo(dir: &str, casa: &Path) -> PathBuf {
    if let Some(resto) = dir.strip_prefix("~/") { return crate::ruta::dentro(casa, resto); }
    if dir == "~" { return casa.to_path_buf(); }
    PathBuf::from(dir)
}

/// Nombre de la carpeta del espejo: último tramo de la URL sin `.git`, solo caracteres seguros.
fn nombre_clon(url: &str) -> String {
    let limpio = url.trim_end_matches('/').trim_end_matches(".git");
    let ultimo = limpio.rsplit(['/', '\\', ':']).next().unwrap_or("");
    let nombre: String = ultimo.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')).collect();
    if nombre.is_empty() || nombre == "." || nombre == ".." { "respaldo".to_owned() } else { nombre }
}

/// Une un error de varias líneas en una sola, corta, para el aviso de una línea.
fn una_linea(texto: &str) -> String {
    let junto = texto.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" | ");
    junto.chars().take(200).collect()
}

/// Ejecuta git en `dir` y devuelve stdout; `Err` con el stderr en una línea si falla.
fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let salida = Command::new("git").arg("-C").arg(dir).args(args).output().map_err(|e| format!("no se pudo abrir git: {e}"))?;
    if salida.status.success() { return Ok(String::from_utf8_lossy(&salida.stdout).into_owned()); }
    Err(una_linea(&String::from_utf8_lossy(&salida.stderr)))
}

/// Ejecuta git con un tope de tiempo (clonar o empujar): si vence, mata el proceso y avisa.
fn git_red(dir: &Path, args: &[&str], timeout_s: u64) -> Result<String, String> {
    let n = CONTADOR_GIT.fetch_add(1, Ordering::Relaxed);
    let nombre_tmp = format!("sentinela-git-{}-{n}.out", std::process::id());
    let tmp = crate::ruta::dentro(&sentinela_base::config::dir_temporal_local(), &nombre_tmp);
    let archivo = std::fs::File::create(&tmp).map_err(|e| format!("no se pudo crear {}: {e}", tmp.display()))?;
    let errores = archivo.try_clone().map_err(|e| format!("no se pudo duplicar el descriptor: {e}"))?;
    let mut hijo = Command::new("git").arg("-C").arg(dir).args(args)
        .stdout(Stdio::from(archivo)).stderr(Stdio::from(errores))
        .spawn().map_err(|e| format!("no se pudo abrir git: {e}"))?;
    let inicio = Instant::now();
    let estado = loop {
        match hijo.try_wait() {
            Ok(Some(estado)) => break estado,
            Ok(None) if inicio.elapsed() >= Duration::from_secs(timeout_s) => {
                let _ = hijo.kill(); // el proceso venció: se corta y se conserva el commit local
                let _ = hijo.wait(); // recoger el hijo muerto evita dejarlo colgado
                let _ = std::fs::remove_file(&tmp); // limpieza del temporal de salida
                return Err(format!("git {} venció a los {timeout_s} s", args.first().copied().unwrap_or("git")));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(format!("git: {e}")),
        }
    };
    let texto = std::fs::read_to_string(&tmp).unwrap_or_default();
    let _ = std::fs::remove_file(&tmp); // limpieza del temporal de salida
    if estado.success() { Ok(texto) } else { Err(una_linea(&texto)) }
}

/// Un archivo que cambia entre la fuente y el espejo.
#[derive(Debug, Clone)]
struct Cambio {
    rel: String,
    nuevo: Option<Vec<u8>>,
    viejo: Option<Vec<u8>>,
}

#[cfg(test)]
mod pruebas;
