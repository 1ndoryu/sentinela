/*! `sentinela doctor` (salud del taller) y `sentinela problemas` (salud de un proyecto).

[por que dos niveles] `doctor` responde «¿puede el taller trabajar?» (config, ssh, cola, disco);
`problemas` responde «¿qué le falta a este proyecto para cumplir el protocolo?» (roadmap, git,
excepciones). Mezclarlos obligaría a mirar el taller para revisar un roadmap.

[por que el doctor sale con 2] Un `doctor` que no puede comprobar (sin ssh) no es lo mismo que un
taller con un fallo: `1` es «hay algo mal», `2` es «no pude mirar». */

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

/// Una comprobación con su resultado y el detalle que se imprime.
#[derive(Debug, Clone)]
pub struct Comprobacion {
    pub nombre: String,
    pub ok: bool,
    pub detalle: String,
}

/// Secciones permitidas en `roadmap.md` (protocolo §9).
// `Siguiente bloque` es el nombre del protocolo; el alias con `ejecutable` sale en roadmaps antiguos.
const SECCIONES: &[&str] = &["Contexto", "Siguiente bloque", "Siguiente bloque ejecutable", "Pendientes", "Bloqueos", "Planes activos"];

/// `sentinela doctor [--json]`: `0` todo bien, `1` algo falla, `2` no se pudo comprobar.
pub fn doctor(json: bool) -> i32 {
    let ajustes = match crate::config::ajustes() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("sentinela: BLOQUEADO(2): {e}");
            return 2;
        }
    };
    let mut lista = vec![comprobar_config()];
    lista.extend(super::pool::comprobar_aceleracion());
    match informe_remoto(&ajustes.host, &crate::config::umbrales_disco()) {
        Ok(remotas) => lista.extend(remotas),
        Err(e) => {
            eprintln!("sentinela doctor: no se pudo comprobar {host}: {e}", host = ajustes.host);
            return 2;
        }
    }
    imprimir(&lista, json);
    if lista.iter().all(|c| c.ok) { 0 } else { 1 }
}

fn comprobar_config() -> Comprobacion {
    let ruta = crate::config::ruta_config();
    // En Windows no hay `0600` que comprobar: los `mut` sobran y el compilador lo dice.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut detalle = ruta.display().to_string();
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut ok = ruta.is_file();
    #[cfg(unix)]
    if ok {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(&ruta) {
            let modo = meta.permissions().mode() & 0o777;
            ok = modo == 0o600;
            detalle = format!("{detalle} (0600: {modo:o})");
        }
    }
    Comprobacion { nombre: "config".into(), ok, detalle }
}

/// Un solo ssh que devuelve las cuatro comprobaciones del taller como líneas `clave=valor`.
fn informe_remoto(host: &str, u: &crate::config::UmbralesDisco) -> Result<Vec<Comprobacion>> {
    let orden = "echo cmheavy=$(test -x /usr/local/bin/cm-heavy && echo ok || echo falta); \
                 echo taller=$(test -d ~/taller && echo ok || echo falta); \
                 echo target=$(test -d /var/tmp/glory-target && echo ok || echo falta); \
                 echo disco=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); \
                 echo colab=$(test -f ~/.local/share/python_keyring/keyring_pass.cfg && echo ok || echo falta); \
                 echo colab_cu=$(PATH=\"$HOME/.local/bin:$PATH\" PYTHON_KEYRING_BACKEND=keyrings.alt.file.PlaintextKeyring colab usage 2>/dev/null | tr '\\n' '|' | sed 's/|$//' || echo sin-datos); \

                 echo ram_mb=$(free -m | awk '/^Mem:/ {print $7}' 2>/dev/null); \
                 echo mutagen=$(pgrep -c mutagen-agent 2>/dev/null || echo 0); \
                 echo bucles=$(pgrep -u dev -f 'bash -c ([u]ntil|[w]hile).*sleep' 2>/dev/null | wc -l); \
                 echo lentos=$(test -f ~/.local/share/cm-heavy/esperas.log && tail -n 200 ~/.local/share/cm-heavy/esperas.log | awk '/estado=fin/ { for(i=1;i<=NF;i++) if ($i ~ /^espera=[0-9]+s$/) { s=$i; gsub(/[^0-9]/,\"\",s); if (s+0 >= 300) c++ } } END { print c+0 }' || echo 0)";
    let orden = orden.replace("__VENTANA__", &u.lentos_ventana.to_string()).replace("__MIN_S__", &u.lentos_min_s.to_string());
    let salida = std::process::Command::new(crate::transporte::cliente())
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=8", host, &orden])
        .output()?;
    if !salida.status.success() {
        bail!("ssh devolvió {}", salida.status.code().unwrap_or(-1));
    }
    let txt = String::from_utf8_lossy(&salida.stdout);
    crate::overflow::creditos::guardar_colab_si_presente(&txt);
    Ok(interpretar(u, &txt))
}

/// Traduce el informe `clave=valor` a comprobaciones. Pura y probada: el ssh no.
fn interpretar(u: &crate::config::UmbralesDisco, texto: &str) -> Vec<Comprobacion> {
    let mut salida = Vec::new();
    for linea in texto.lines() {
        let Some((clave, valor)) = linea.trim().split_once('=') else { continue };
        let ok = match clave {
            "disco" => valor.parse::<u64>().is_ok_and(|gb| gb >= u.aviso_gb),
            "lentos" | "colab_cu" | "bucles" | "ram_mb" | "mutagen" => true,

            _ => valor == "ok",
        };
        let detalle = match clave {
            "disco" => match valor.parse::<u64>().unwrap_or(0) {
                n if n >= u.objetivo_gb => format!("{n} GB libres (objetivo SG-65 >={} para Coolify)", u.objetivo_gb),
                n if n >= u.aviso_gb => format!("{n} GB libres (aviso: bajo el objetivo de {} GB; recolecta cache)", u.objetivo_gb),
                n => format!("{n} GB libres (poda progresiva activa bajo {} GB)", u.aviso_gb),
            },
            "ram_mb" => match valor.parse::<u64>().unwrap_or(0) {
                n if n >= u.ram_min_mb => format!("{n} MB disponibles (cm-heavy pide {})", u.ram_min_mb),
                n => format!("{n} MB disponibles (aviso: cm-heavy pide {}; cierra sesiones --dev ociosas)", u.ram_min_mb),
            },
            "mutagen" => format!("{valor} agentes mutagen-agent en dev66 (pausa los proyectos sin actividad)"),
            "colab" => if valor == "ok" { "keyring OAuth presente en dev66".into() } else { "falta keyring en dev66 (`sentinela colab status`)".into() },
            "colab_cu" => valor.replace('|', " | "),

            "bucles" => match valor.parse::<u64>().unwrap_or(0) {
                0 => "sin bucles until/while durmiendo en dev66".to_owned(),
                n => format!("{n} bucles until/while durmiendo en dev66 (limpiar tras confirmar el pid)", ),
            },
            "lentos" => match valor.parse::<u64>().unwrap_or(0) {
                0 => format!("0 jobs >= {} min en los últimos {} de esperas.log", u.lentos_min_s / 60, u.lentos_ventana),
                n => format!("{n} jobs >= {} min en esperas.log (enrutar con `sentinela cargo`)", u.lentos_min_s / 60),
            },
            _ => valor.to_owned(),
        };
        salida.push(Comprobacion { nombre: clave.to_owned(), ok, detalle });
    }
    salida
}

fn imprimir(lista: &[Comprobacion], json: bool) {
    if json {
        let filas: Vec<serde_json::Value> = lista.iter()
            .map(|c| serde_json::json!({ "comprobacion": c.nombre, "ok": c.ok, "detalle": c.detalle }))
            .collect();
        println!("{}", serde_json::to_string_pretty(&filas).unwrap_or_else(|_| "[]".to_owned()));
        return;
    }
    for c in lista {
        println!("{} {:<10} {}", if c.ok { "OK  " } else { "FALLA" }, c.nombre, c.detalle);
    }
    let fallos = lista.iter().filter(|c| !c.ok).count();
    println!("doctor: {} comprobaciones, {} fallos", lista.len(), fallos);
}

/// `sentinela problemas [--proyecto <id>] [--json]`: `0` limpio, `1` problemas, `2` no se pudo mirar.
pub fn problemas(proyecto: Option<&str>, json: bool, area: Option<&str>) -> i32 {
    let raiz = match raiz_de(proyecto, area) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    let asuntos = revisar(&raiz);
    if json {
        println!("{}", serde_json::to_string_pretty(&asuntos).unwrap_or_else(|_| "[]".to_owned()));
    } else if asuntos.is_empty() {
        println!("OK ({} sin problemas)", raiz.display());
    } else {
        for (categoria, detalle) in &asuntos { println!("[{categoria}] {detalle}"); }
        println!("problemas: {} ({} hallazgos)", raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), asuntos.len());
    }
    if asuntos.is_empty() { 0 } else { 1 }
}

fn raiz_de(proyecto: Option<&str>, area: Option<&str>) -> Result<PathBuf> {
    let actual = std::env::current_dir()?;
    let Some(id) = proyecto else { return Ok(raiz_git(&actual).unwrap_or(actual)) };
    let area = match area {
        Some(a) => PathBuf::from(a),
        None => subir_a_area(&actual)?,
    };
    let registro = crate::ficha::Registro::leer()?;
    let ficha = registro.por_id(id).ok_or_else(|| anyhow::anyhow!("{id} no está en [[registro.proyectos]] de config.toml"))?;
    if ficha.ruta.is_empty() { bail!("la ficha de {id} no declara ruta"); }
    Ok(crate::ruta::dentro(&area, &ficha.ruta))
}

fn subir_a_area(desde: &Path) -> Result<PathBuf> {
    let mut dir = desde.to_path_buf();
    loop {
        if crate::contexto::es_area(&dir) { return Ok(dir); }
        if !dir.pop() { bail!("no se encontró el área; pasa --area <carpeta>"); }
    }
}

fn raiz_git(desde: &Path) -> Option<PathBuf> {
    let salida = std::process::Command::new("git").arg("-C").arg(desde)
        .args(["rev-parse", "--show-toplevel"]).output().ok()?;
    if !salida.status.success() { return None; }
    let ruta = PathBuf::from(String::from_utf8_lossy(&salida.stdout).trim());
    ruta.is_dir().then_some(ruta)
}

/// Revisa el proyecto y devuelve `(categoría, detalle)` por cada problema.
pub fn revisar(raiz: &Path) -> Vec<(String, String)> {
    let mut salida = Vec::new();
    salida.extend(revisar_roadmap(raiz));
    salida.extend(revisar_planes(raiz));
    salida.extend(revisar_docs(raiz));
    if let Ok(sucio) = git(raiz, &["status", "--porcelain"]) {
        let n = sucio.lines().filter(|l| !l.trim().is_empty()).count();
        if n > 0 { salida.push(("git".into(), format!("{n} archivos sin comitear"))); }
    }
    if let Ok(ramas) = git(raiz, &["branch", "--no-merged", "main"]) {
        let sueltas: Vec<&str> = ramas.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if !sueltas.is_empty() { salida.push(("git".into(), format!("ramas sin integrar: {}", sueltas.join(", ")))); }
    }
    for aviso in sentinela_core::excepciones::Excepciones::cargar(raiz).avisos {
        salida.push(("excepciones".into(), aviso));
    }
    if raiz.join("target").is_dir() {
        salida.push(("rust".into(), "`target/` dentro del árbol: usa un target fuera o ignóralo".into()));
    }
    if let Ok(cargo) = std::fs::read_to_string(raiz.join("Cargo.toml")) {
        if cargo.contains("sqlx") && !raiz.join(".sqlx").is_dir() {
            salida.push(("rendimiento".into(), "usa sqlx sin .sqlx/ (excluido del overflow); corre `cargo sqlx prepare`".into()));
        }
    }
    salida
}

/// Roadmap: secciones del protocolo, líneas pendientes bien formadas y tope de 400 líneas.
fn revisar_roadmap(raiz: &Path) -> Vec<(String, String)> {
    let ruta = raiz.join("roadmap.md");
    let Ok(texto) = std::fs::read_to_string(&ruta) else {
        return vec![("roadmap".into(), "falta roadmap.md".into())];
    };
    let mut salida = Vec::new();
    let lineas = texto.lines().count();
    if lineas > 400 { salida.push(("roadmap".into(), format!("{lineas} líneas (tope 400)"))); }
    for linea in texto.lines() {
        if let Some(titulo) = linea.strip_prefix("## ") {
            if !SECCIONES.contains(&titulo.trim()) {
                salida.push(("roadmap".into(), format!("sección fuera del protocolo: «{}»", titulo.trim())));
            }
        } else if linea.starts_with("- [ ]") && !pendiente_valida(linea) {
            salida.push(("roadmap".into(), format!("pendiente sin formato: {}", linea.trim())));
        }
    }
    salida
}

/// `` - [ ] `ID` — **Título.** `` es la única forma que ve el tablero.
fn pendiente_valida(linea: &str) -> bool {
    let resto = linea.trim_start_matches("- [ ]").trim_start();
    let Some(resto) = resto.strip_prefix('`') else { return false };
    let Some((id, resto)) = resto.split_once('`') else { return false };
    !id.is_empty() && resto.trim_start().starts_with('—')
}


/// Planes activos (SG-13): checklist, enlace en el roadmap, cierre archivado y antigüedad.
/// Sin esto, un plan sin checklist o abandonado no salía en ningún informe y el paso del
/// tiempo lo volvía invisible. Solo se reporta; el cierre decide si bloquea (solo lo tocado).
fn revisar_planes(raiz: &Path) -> Vec<(String, String)> {
    let dir = raiz.join("Agente").join("planes");
    let Ok(entradas) = std::fs::read_dir(&dir) else { return Vec::new(); };
    let roadmap = std::fs::read_to_string(raiz.join("roadmap.md")).unwrap_or_default();
    let hoy = dias_hoy();
    let mut archivos: Vec<PathBuf> = entradas.flatten().map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "md").unwrap_or(false) && p.is_file()).collect();
    archivos.sort();
    let mut salida = Vec::new();
    for ruta in archivos {
        let nombre = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let rel = format!("Agente/planes/{nombre}");
        let texto = std::fs::read_to_string(&ruta).unwrap_or_default();
        let (mut marcados, mut abiertos) = (0usize, 0usize);
        for linea in texto.lines() {
            let t = linea.trim_start();
            if t.starts_with("- [ ]") { marcados += 1; abiertos += 1; }
            else if t.starts_with("- [x]") || t.starts_with("- [X]") { marcados += 1; }
        }
        if marcados == 0 {
            salida.push(("planes".into(), format!("plan sin checklist: {rel}")));
        } else if abiertos == 0 {
            salida.push(("planes".into(), format!("plan terminado sin archivar: {rel} (muévelo a Agente/planes/completados/)")));
        }
        if !roadmap.contains(&nombre) {
            salida.push(("planes".into(), format!("plan sin enlazar en el roadmap: {rel}")));
        }
        let mtime = std::fs::metadata(&ruta).ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| (d.as_secs() / 86_400) as i64);
        if let Some(dias) = dias_sin_actualizar(&nombre, &texto, mtime, hoy) {
            if dias > 7 {
                salida.push(("planes".into(), format!("plan sin actualizar hace {dias} días: {rel} (revisar, actualizar estado y fecha, completar y archivar, o eliminar)")));
            }
        }
    }
    salida
}

/// Días desde la última revisión de un plan: cabecera Actualizado, fecha del nombre o mtime.
/// Se toma el máximo: actualizar el archivo (estado nuevo) rejuvenece el plan aunque el
/// nombre lleve la fecha de creación.
fn dias_sin_actualizar(nombre: &str, texto: &str, mtime: Option<i64>, hoy: i64) -> Option<i64> {
    let mut candidatas: Vec<i64> = Vec::new();
    if let Some(d) = fecha_de_nombre(nombre) { candidatas.push(d); }
    if let Some(d) = fecha_de_cabecera(texto) { candidatas.push(d); }
    if let Some(d) = mtime { candidatas.push(d); }
    candidatas.iter().max().map(|ultima| hoy - ultima)
}

pub(crate) fn dias_hoy() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as i64).unwrap_or(0)
}

/// Fecha AAAA-MM-DD de un nombre plan-tema-AAAA-MM-DD.md; valida ida y vuelta a civil.
fn fecha_de_nombre(nombre: &str) -> Option<i64> {
    let base = nombre.strip_suffix(".md")?;
    let mut partes = base.rsplit('-');
    let d: u32 = partes.next()?.parse().ok()?;
    let m: u32 = partes.next()?.parse().ok()?;
    let a: i64 = partes.next()?.parse().ok()?;
    parsear_fecha(a, m, d)
}

fn fecha_de_cabecera(texto: &str) -> Option<i64> {
    for linea in texto.lines() {
        if let Some(resto) = linea.trim_start().strip_prefix("Actualizado:") {
            let token = resto.split_whitespace().next()?;
            let mut p = token.split('-');
            return parsear_fecha(p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
        }
    }
    None
}

pub(crate) fn parsear_fecha(a: i64, m: u32, d: u32) -> Option<i64> {
    if !(1970..=2100).contains(&a) || !(1..=12).contains(&m) || !(1..=31).contains(&d) { return None; }
    let dias = dias_desde_civil(a, m, d);
    if civil(dias) == (a, m, d) { Some(dias) } else { None }
}

/// Días desde 1970-01-01 (algoritmo de Howard Hinnant).
fn dias_desde_civil(a: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { a - 1 } else { a };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { (m - 3) as i64 } else { (m + 9) as i64 };
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil(dias: i64) -> (i64, u32, u32) {
    let z = dias + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Tope general de .md (SG-14): 600 líneas crudas, salvo supresión motivada registrada.
/// El roadmap no pasa por aquí (su tope es 400 en revisar_roadmap); lo generado e histórico
/// (completados, backups) no cuenta: es archivo, no documento vivo.
fn revisar_docs(raiz: &Path) -> Vec<(String, String)> {
    let excepciones = sentinela_core::excepciones::Excepciones::cargar(raiz);
    let mut archivos = Vec::new();
    recoger_md(raiz, 0, &mut archivos);
    archivos.sort();
    let mut salida = Vec::new();
    for ruta in archivos {
        let rel = ruta.strip_prefix(raiz).unwrap_or(&ruta).to_string_lossy().replace('\\', "/");
        if rel == "roadmap.md" { continue; }
        let Ok(texto) = std::fs::read_to_string(&ruta) else { continue; };
        let lineas = texto.lines().count();
        if lineas > 600 {
            let hallazgo = sentinela_core::hallazgo::Hallazgo::nuevo("md-largo", &rel, 1, "");
            if !excepciones.cubre(&hallazgo) {
                salida.push(("md-largo".into(), format!("{rel}: {lineas} líneas (tope 600); parte el archivo o registra una supresión motivada")));
            }
        }
    }
    salida
}

fn recoger_md(dir: &Path, nivel: u32, salida: &mut Vec<PathBuf>) {
    if nivel > 10 { return; }
    let Ok(entradas) = std::fs::read_dir(dir) else { return; };
    for entrada in entradas.flatten() {
        let ruta = entrada.path();
        if ruta.is_dir() {
            let nombre = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if matches!(nombre.as_str(), ".git" | "node_modules" | "target" | "dist" | "glory-target" | "completados") || nombre.starts_with("backup") {
                continue;
            }
            recoger_md(&ruta, nivel + 1, salida);
        } else if ruta.extension().map(|x| x == "md").unwrap_or(false) {
            salida.push(ruta);
        }
    }
}

fn git(raiz: &Path, args: &[&str]) -> Result<String> {
    let salida = std::process::Command::new("git").arg("-C").arg(raiz).args(args).output()?;
    if !salida.status.success() { bail!("git {:?} falló", args); }
    Ok(String::from_utf8_lossy(&salida.stdout).into_owned())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn caja(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sentinela-diag-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn el_informe_remoto_se_lee_y_el_disco_bajo_60_falla() {
        let lista = interpretar(&crate::config::UmbralesDisco::default(), "cmheavy=ok\ntaller=ok\ntarget=falta\ndisco=12\n");
        assert_eq!(lista.len(), 4);
        assert!(lista.iter().find(|c| c.nombre == "cmheavy").is_some_and(|c| c.ok));
        assert!(lista.iter().find(|c| c.nombre == "target").is_some_and(|c| !c.ok));
        assert!(lista.iter().find(|c| c.nombre == "disco").is_some_and(|c| !c.ok), "12 GB no llega al suelo");
        let sano = interpretar(&crate::config::UmbralesDisco::default(), "disco=85\n"); // SG-65: sano = sobre el objetivo de 80 GB
        assert!(sano.iter().all(|c| c.ok));
    }

    #[test]
    fn el_roadmap_fuera_de_protocolo_se_reporta() {
        let dir = caja("roadmap");
        std::fs::write(dir.join("roadmap.md"),
            "# x\n\n## Contexto\n\n## Historial\n\n- [ ] sin formato\n- [ ] `S1` — **Bien.**\n").ok();
        let problemas = revisar_roadmap(&dir);
        assert!(problemas.iter().any(|(_, d)| d.contains("Historial")), "{problemas:?}");
        assert!(problemas.iter().any(|(_, d)| d.contains("sin formato")), "{problemas:?}");
        assert!(!problemas.iter().any(|(_, d)| d.contains("**Bien.**")), "{problemas:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn la_seccion_siguiente_bloque_del_protocolo_es_valida() {
        let dir = caja("roadmap-protocolo");
        std::fs::write(dir.join("roadmap.md"),
            "# x\n\n## Contexto\n\n## Siguiente bloque\n\n- [ ] `S1` — **Algo.**\n\n## Pendientes\n\n## Bloqueos\n\n## Planes activos\n").ok();
        let problemas = revisar_roadmap(&dir);
        assert!(problemas.is_empty(), "{problemas:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sin_roadmap_se_reporta_y_es_problema() {
        let dir = caja("sin-roadmap");
        assert!(revisar_roadmap(&dir).iter().any(|(_, d)| d.contains("falta roadmap")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_plan_sin_checklist_y_sin_enlazar_se_reporta() {
        let dir = caja("planes-mal");
        let planes = dir.join("Agente").join("planes");
        std::fs::create_dir_all(&planes).ok();
        std::fs::write(dir.join("roadmap.md"), "# x\n\n## Planes activos\n\n- Agente/planes/plan-sano-2999-01-01.md\n").ok();
        std::fs::write(planes.join("plan-sano-2999-01-01.md"), "# sano\n\n- [x] hecho\n- [ ] queda\n").ok();
        std::fs::write(planes.join("plan-mal-2999-01-01.md"), "# sin marcas\n").ok();
        std::fs::write(planes.join("plan-hecho-2999-01-01.md"), "# hecho\n\n- [x] todo\n").ok();
        let problemas = revisar_planes(&dir);
        assert!(problemas.iter().any(|(_, d)| d.contains("sin checklist") && d.contains("plan-mal")), "{problemas:?}");
        assert!(problemas.iter().any(|(_, d)| d.contains("sin enlazar") && d.contains("plan-mal")), "{problemas:?}");
        assert!(problemas.iter().any(|(_, d)| d.contains("terminado sin archivar") && d.contains("plan-hecho")), "{problemas:?}");
        assert!(!problemas.iter().any(|(_, d)| d.contains("plan-sano")), "{problemas:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn la_antiguedad_mira_nombre_cabecera_y_mtime() {
        let hoy = dias_desde_civil(2026, 12, 21);
        assert_eq!(dias_sin_actualizar("plan-x-2026-12-01.md", "sin fecha", Some(hoy - 20), hoy), Some(20));
        assert_eq!(dias_sin_actualizar("plan-x-2026-12-01.md", "Actualizado: 2026-12-20\n", Some(hoy - 20), hoy), Some(1));
        assert_eq!(dias_sin_actualizar("plan-x-2026-12-01.md", "sin fecha", Some(hoy), hoy), Some(0));
        assert_eq!(fecha_de_nombre("plan-tema-2026-02-30.md"), None);
        assert_eq!(fecha_de_nombre("plan-tema-2026-12-21.md"), Some(hoy));
    }

    #[test]
    fn el_tope_de_md_respeta_supresion_y_archivo() {
        let dir = caja("md-largo");
        std::fs::write(dir.join("grande.md"), "x\n".repeat(601)).ok();
        std::fs::write(dir.join("justo.md"), "x\n".repeat(600)).ok();
        let comp = dir.join("Agente").join("completados");
        std::fs::create_dir_all(&comp).ok();
        std::fs::write(comp.join("viejo.md"), "x\n".repeat(5000)).ok();
        let problemas = revisar_docs(&dir);
        assert!(problemas.iter().any(|(_, d)| d.contains("grande.md") && d.contains("601")), "{problemas:?}");
        assert!(!problemas.iter().any(|(_, d)| d.contains("justo.md")), "{problemas:?}");
        assert!(!problemas.iter().any(|(_, d)| d.contains("viejo.md")), "{problemas:?}");
        std::fs::write(dir.join("sentinela.toml"), "[[excepcion]]\nruta = \"grande.md\"\nregla = \"md-largo\"\nmotivo = \"manual largo a propósito, se parte en dos en la próxima limpieza\"\nduenio = \"equipo taller\"\nhasta = \"2999-01-01\"\n").ok();
        let con_supresion = revisar_docs(&dir);
        assert!(!con_supresion.iter().any(|(_, d)| d.contains("grande.md")), "{con_supresion:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
