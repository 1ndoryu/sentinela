/*! `sentinela doctor` (salud del taller) y `sentinela problemas` (salud de un proyecto).

[por que dos niveles] `doctor` responde «¿puede el taller trabajar?» (config, ssh, cola, disco);
`problemas` responde «¿qué le falta a este proyecto para cumplir el protocolo?» (roadmap, git,
excepciones). Mezclarlos obligaría a mirar el taller para revisar un roadmap.

[por que el doctor sale con 2] Un `doctor` que no puede comprobar (sin ssh) no es lo mismo que un
taller con un fallo: `1` es «hay algo mal», `2` es «no pude mirar». */

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use super::diagnostico_config::{comprobar_fichas, comprobar_ram_local, comprobar_tuneles, ficha_de, hallazgos_config, ignores_de};
use super::diagnostico_planes::{revisar_planes, revisar_roadmap};
pub(crate) use super::diagnostico_planes::{dias_hoy, parsear_fecha};

/// Una comprobación con su resultado y el detalle que se imprime.
#[derive(Debug, Clone)]
pub struct Comprobacion {
    pub nombre: String,
    pub ok: bool,
    pub detalle: String,
}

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
    lista.push(comprobar_fichas());
    lista.push(comprobar_ram_local());
    lista.push(comprobar_tuneles());
    let (remotas, sesiones) = std::thread::scope(|s| {
        let remoto = s.spawn(|| informe_remoto(&ajustes.host, &crate::config::umbrales_disco()));
        let sesiones = comprobar_colab_sesiones(&ajustes);
        let remotas = remoto.join().unwrap_or_else(|_| Err(anyhow::anyhow!("hilo de informe remoto abortado")));
        (remotas, sesiones)
    });
    match remotas {
        Ok(remotas) => lista.extend(remotas),
        Err(e) => {
            eprintln!("sentinela doctor: no se pudo comprobar {host}: {e}", host = ajustes.host);
            return 2;
        }
    }
    lista.push(sesiones);
    imprimir(&lista, json);
    if lista.iter().all(|c| c.ok) { 0 } else { 1 }
}

/// SG-132: sesiones Colab configuradas que no existen vivas (la cuenta admite 2 simultaneas;
/// el pool declara 6 y SG-131 las salta sin sesion). Aviso en el detalle; fallo solo si no hay
/// ninguna viva o no se pudo listar.
fn comprobar_colab_sesiones(ajustes: &crate::config::Ajustes) -> Comprobacion {
    let configuradas = crate::taller::leer(ajustes)
        .map(|t| crate::overflow::colab_cli::sesiones_desde(&t.overflow.trabajadores))
        .unwrap_or_default();
    let vivas = crate::overflow::colab_cli::nombres_sesiones_vivas(ajustes);
    let (ok, detalle) = match &vivas {
        None => (false, "no se pudo listar `colab sessions` en dev66".to_owned()),
        Some(lista) => {
            let n_vivas = configuradas.iter().filter(|c| lista.contains(c)).count();
            (n_vivas > 0, detalle_sesiones(&configuradas, lista))
        }
    };
    Comprobacion { nombre: "colab_sesiones".into(), ok, detalle }
}

/// SG-132: configuradas sin sesion viva (puro, para su prueba).
fn sesiones_faltantes(configuradas: &[String], vivas: &[String]) -> Vec<String> {
    configuradas.iter().filter(|c| !vivas.contains(c)).cloned().collect()
}

/// V5: el aviso dice que sesiones configuradas no estan vivas, no que falten en la config.
fn detalle_sesiones(configuradas: &[String], vivas: &[String]) -> String {
    let faltan = sesiones_faltantes(configuradas, vivas);
    let n_vivas = configuradas.iter().filter(|c| vivas.contains(c)).count();
    format!("{n_vivas}/{} sesiones vivas; sin sesión viva: {}", configuradas.len(), if faltan.is_empty() { "ninguna".to_owned() } else { faltan.join(", ") })
}

fn comprobar_config() -> Comprobacion {
    let ruta = crate::config::ruta_config();
    // En Windows no hay `0600` que comprobar: los `mut` sobran y el compilador lo dice.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut detalle = ruta.display().to_string();
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut ok = ruta.is_file();
    if ok {
        match std::fs::read_to_string(&ruta)
            .map_err(|e| e.to_string())
            .and_then(|texto| crate::config::validar_claves_raiz(&texto).map_err(|e| e.to_string()))
        {
            Ok(()) => {}
            Err(e) => {
                ok = false;
                detalle = format!("{detalle}: {e}");
            }
        }
    }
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
                 echo mutagen=$(pgrep mutagen-agent 2>/dev/null | wc -l); \
                 echo bucles=$(pgrep -u dev -f '[-]c ([u]ntil|[w]hile).*sleep' 2>/dev/null | wc -l); \
                 echo cron_precalentar=$(crontab -l 2>/dev/null | grep -c 'sentinela precalentar'); \
                 echo precalentar_ultima=$(stat -c %y ~/.local/share/sentinela/precalentar.log 2>/dev/null | cut -d' ' -f1 || echo sin-corrida); \
                 echo lentos=$(test -f ~/.local/share/cm-heavy/esperas.log && tail -n __VENTANA__ ~/.local/share/cm-heavy/esperas.log | awk '/estado=fin/ { for(i=1;i<=NF;i++) if ($i ~ /^espera=[0-9]+s$/) { s=$i; gsub(/[^0-9]/,\"\",s); if (s+0 >= __MIN_S__) c++ } } END { print c+0 }' || echo 0)";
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
            "lentos" | "colab_cu" | "bucles" | "ram_mb" | "mutagen" | "precalentar_ultima" => true,
            // SG-137: exactamente una linea de cron (0 = falta instalarlo; mas de 1 = duplicada).
            "cron_precalentar" => valor.parse::<u64>().is_ok_and(|n| n == 1),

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
            "cron_precalentar" => match valor.trim() { "1" => "cron nocturno de precalentar instalado (03:17, una sola linea)".to_owned(), otro => format!("{otro} lineas de cron de precalentar (debe ser 1: reinstala con sentinela precalentar --instalar-cron)"), },
            "precalentar_ultima" => format!("ultima corrida del precalentado: {valor}"),

            "bucles" => match valor.parse::<u64>().unwrap_or(0) {
                0 => "sin bucles until/while durmiendo en dev66".to_owned(),
                n => format!("{n} bucles until/while durmiendo en dev66 (limpiar tras confirmar el pid)", ),
            },
            "lentos" => match valor.parse::<u64>().unwrap_or(0) {
                0 => format!("0 jobs >= {} min en los últimos {} de esperas.log", u.lentos_min_s / 60, u.lentos_ventana),
                n => format!("{n} jobs >= {} min en los últimos {} de esperas.log (revisar causa; enrutar con `sentinela cargo`)", u.lentos_min_s / 60, u.lentos_ventana),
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
/// SG-127 (informativo): duplicados pesados en Cargo.lock y falta de [lints.clippy].
/// Categoria `cargo-lock`: se lista en `problemas` sin contar como hallazgo bloqueante.
fn revisar_cargo_lock(raiz: &Path) -> Vec<(String, String)> {
    let mut salida = Vec::new();
    if let Ok(lock) = std::fs::read_to_string(raiz.join("Cargo.lock")) {
        for detalle in duplicados_pesados(&lock) { salida.push(("cargo-lock".into(), detalle)); }
    }
    if let Ok(manifiesto) = std::fs::read_to_string(raiz.join("Cargo.toml")) {
        if !manifiesto.contains("unwrap_used") && !manifiesto.contains("expect_used") {
            salida.push(("cargo-lock".into(),
                "sin [lints.clippy] con unwrap_used/expect_used: los panic no se vetan al compilar".into()));
        }
    }
    salida
}

/// Nombres pesados con mas de una version en el lock (duplicar el grafo cuesta minutos).
fn duplicados_pesados(lock: &str) -> Vec<String> {
    const PESADOS: &[&str] = &["syn", "windows-sys", "reqwest", "toml", "getrandom"];
    let mut paquetes: Vec<(String, String)> = Vec::new();
    let mut nombre: Option<String> = None;
    for linea in lock.lines() {
        let texto = linea.trim();
        if texto == "[[package]]" { nombre = None; continue; }
        if let Some(v) = texto.strip_prefix("name = ") {
            nombre = Some(v.trim_matches('"').to_owned());
        } else if let Some(v) = texto.strip_prefix("version = ") {
            if let Some(n) = &nombre { paquetes.push((n.clone(), v.trim_matches('"').to_owned())); }
        }
    }
    let mut salida = Vec::new();
    for pesado in PESADOS {
        let mut versiones: Vec<&str> = paquetes.iter()
            .filter(|(n, _)| n == pesado).map(|(_, v)| v.as_str()).collect();
        versiones.sort();
        versiones.dedup();
        if versiones.len() > 1 {
            salida.push(format!("{pesado} x{} versiones en Cargo.lock ({}): unifica para reducir el grafo",
                versiones.len(), versiones.join(", ")));
        }
    }
    salida
}

pub fn problemas(proyecto: Option<&str>, json: bool, area: Option<&str>) -> i32 {
    let raiz = match raiz_de(proyecto, area) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    let asuntos = revisar(&raiz);
    // SG-127: lo de Cargo.lock se lista como informativo: no cuenta ni bloquea la salida.
    let bloqueantes: Vec<&(String, String)> = asuntos.iter().filter(|(c, _)| c != "cargo-lock").collect();
    let informativos: Vec<&(String, String)> = asuntos.iter().filter(|(c, _)| c == "cargo-lock").collect();
    if json {
        println!("{}", serde_json::to_string_pretty(&asuntos).unwrap_or_else(|_| "[]".to_owned()));
    } else if bloqueantes.is_empty() && informativos.is_empty() {
        println!("OK ({} sin problemas)", raiz.display());
    } else {
        for (categoria, detalle) in &bloqueantes { println!("[{categoria}] {detalle}"); }
        for (_, detalle) in &informativos { println!("[cargo-lock] {detalle}"); }
        let nombre = raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if bloqueantes.is_empty() {
            println!("OK ({nombre} sin problemas bloqueantes; {} informativos de Cargo.lock)", informativos.len());
        } else {
            println!("problemas: {nombre} ({} hallazgos)", bloqueantes.len());
        }
    }
    if bloqueantes.is_empty() { 0 } else { 1 }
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
    { let f = ficha_de(raiz); let id = f.as_ref().map(|x| x.id.clone()).unwrap_or_default(); salida.extend(hallazgos_config(f.as_ref(), raiz, &ignores_de(&id))); }
    salida.extend(revisar_cargo_lock(raiz));
    salida
}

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

    /// SG-127: duplicados pesados se nombran; el lock limpio calla.
    /// SG-132: faltan las configuradas que no estan vivas; ninguna si estan todas.
    #[test]
    fn sg132_sesiones_faltantes() {
        let cfg = vec!["taller-cpu".to_owned(), "taller-cpu-2".to_owned(), "taller-cpu-3".to_owned()];
        let vivas = vec!["taller-cpu".to_owned(), "taller-cpu-2".to_owned()];
        assert_eq!(super::sesiones_faltantes(&cfg, &vivas), vec!["taller-cpu-3".to_owned()]);
        assert!(super::sesiones_faltantes(&cfg, &cfg).is_empty());
        let detalle = super::detalle_sesiones(&cfg, &vivas);
        assert!(detalle.contains("2/3 sesiones vivas"), "{detalle}");
        assert!(detalle.contains("sin sesión viva: taller-cpu-3"), "{detalle}");
        assert!(!detalle.contains("faltan en config"), "{detalle}");
    }


    #[test]
    fn sg127_duplicados_pesados_del_lock() {
        let lock = "[[package]]\nname = \"syn\"\nversion = \"1.0.0\"\n[[package]]\nname = \"syn\"\nversion = \"2.0.0\"\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n[[package]]\nname = \"serde\"\nversion = \"1.0.1\"\n";
        let d = duplicados_pesados(lock);
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(d[0].starts_with("syn x2"));
        assert!(duplicados_pesados("[[package]]\nname = \"syn\"\nversion = \"2.0.0\"\n").is_empty());
    }

    #[test]
    fn el_informe_remoto_se_lee_y_el_disco_bajo_60_falla() {
        // SG-137: el cron debe ser exactamente una linea; la ultima corrida solo informa.
        let cron = interpretar(&crate::config::UmbralesDisco::default(), "cron_precalentar=1\nprecalentar_ultima=2026-12-24\n");
        assert!(cron.iter().find(|c| c.nombre == "cron_precalentar").is_some_and(|c| c.ok));
        assert!(cron.iter().find(|c| c.nombre == "precalentar_ultima").is_some_and(|c| c.ok));
        let sin_cron = interpretar(&crate::config::UmbralesDisco::default(), "cron_precalentar=0\n");
        assert!(sin_cron.iter().find(|c| c.nombre == "cron_precalentar").is_some_and(|c| !c.ok));
        let dup = interpretar(&crate::config::UmbralesDisco::default(), "cron_precalentar=2\n");
        assert!(dup.iter().find(|c| c.nombre == "cron_precalentar").is_some_and(|c| !c.ok));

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
        let hoy = crate::gestion::diagnostico_planes::dias_desde_civil(2026, 12, 21);
        assert_eq!(crate::gestion::diagnostico_planes::dias_sin_actualizar("plan-x-2026-12-01.md", "sin fecha", Some(hoy - 20), hoy), Some(20));
        assert_eq!(crate::gestion::diagnostico_planes::dias_sin_actualizar("plan-x-2026-12-01.md", "Actualizado: 2026-12-20\n", Some(hoy - 20), hoy), Some(1));
        assert_eq!(crate::gestion::diagnostico_planes::dias_sin_actualizar("plan-x-2026-12-01.md", "sin fecha", Some(hoy), hoy), Some(0));
        assert_eq!(crate::gestion::diagnostico_planes::fecha_de_nombre("plan-tema-2026-02-30.md"), None);
        assert_eq!(crate::gestion::diagnostico_planes::fecha_de_nombre("plan-tema-2026-12-21.md"), Some(hoy));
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
    #[test]
    fn sg77_hallazgos_config_separa_falla_de_aviso() {
        let dir = std::env::temp_dir().join(format!("sentinela-sg77-{}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join("grande"));
        // SG-97: el AVISO de .sqlx/ solo salta con postgres; el fixture lo declara.
        let _ = std::fs::write(dir.join("Cargo.toml"), "[package]\nname=\"x\"\n[dependencies]\nsqlx = { version = \"0\", features = [\"postgres\"] }\n");
        let f = std::fs::File::create(dir.join("grande/blob.bin"));
        if let Ok(fh) = &f { let _ = fh.set_len(21 * 1024 * 1024); }
        let ficha = crate::ficha::Ficha { id: "x".into(), ruta: String::new(), estado: None, host: None, boton: vec![], boton_remoto: None, puertos: vec![8080], puertos_remotos: None, puertos_locales: None, healths: vec![], modo: Some(crate::ficha::Modo::Dev), build: Some(crate::ficha::BloqueBuild { puertos: vec![], puertos_locales: None, boton: None, healths: None, construir_front: vec![], dist_front: None, front: None, autologin_dev: false }), tunel_ssh: None, tuneles_extra: vec![], tunel_portatil: vec![], tunel_inverso: vec![], env: Default::default(), env_remoto: None, precompilar: vec![], dependencias: vec![], arranque_ms: None, permanente: true, supervisar: false, sin_servicio: false, bd_desde_local: None, bd_sqlite: None, consume_artefacto: None, app_escritorio: None, app_cli: None, app_gui: None, sin_escanear: false, comandos: Default::default() };
        let hs = super::hallazgos_config(Some(&ficha), &dir, &[]);
        let fallos = hs.iter().filter(|(c, _)| c.ends_with("FALLA")).count();
        let avisos = hs.iter().filter(|(c, _)| c.ends_with("AVISO")).count();
        assert!(fallos >= 2, "permanente+dev, build en dev: {hs:?}");
        assert!(avisos >= 4, "puerto 8080 heredado (SG-93), sqlx, profile.dev, carpeta grande: {hs:?}");
        let hs2 = super::hallazgos_config(Some(&ficha), &dir, &["grande".into()]);
        assert!(!hs2.iter().any(|(_, d)| d.contains("grande")), "excluida ya no avisa: {hs2:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

}
