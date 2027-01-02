/*! `sentinela doctor` (salud del taller) y `sentinela problemas` (salud de un proyecto).

[por que dos niveles] `doctor` responde «¿puede el taller trabajar?» (config, ssh, cola, disco);
`problemas` responde «¿qué le falta a este proyecto para cumplir el protocolo?» (roadmap, git,
excepciones). Mezclarlos obligaría a mirar el taller para revisar un roadmap.

[por que el doctor sale con 2] Un `doctor` que no puede comprobar (sin ssh) no es lo mismo que un
taller con un fallo: `1` es «hay algo mal», `2` es «no pude mirar». */

use anyhow::{bail, Result};
use super::diagnostico_cache::{comprobar_fichas_con_cache, comprobar_guardianes_con_cache, comprobar_mutagen_con_cache, comprobar_tuneles_con_cache, guardar_cache_doctor, guardar_cache_huerfanos, leer_cache_doctor, leer_cache_huerfanos};
use super::diagnostico_colab::comprobar_colab_sesiones;
use super::diagnostico_config::{comprobar_config, comprobar_huerfanos, comprobar_ram_local};
pub use sentinela_base::salud::problemas::revisar;
#[cfg(test)]
pub(crate) use sentinela_base::salud::problemas::{hallazgos_config, raiz_local, revisar_carpeta_agente, revisar_docs, revisar_docs_protocolo};
pub(crate) use sentinela_base::salud::planes::{dias_hoy, parsear_fecha};

/// Una comprobación con su resultado y el detalle que se imprime.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Comprobacion {
    pub nombre: String,
    pub ok: bool,
    pub detalle: String,
}

/// `sentinela doctor [--json] [--vivo]`: `0` todo bien, `1` algo falla, `2` no se pudo comprobar.
pub fn doctor(json: bool, vivo: bool) -> i32 {
    let ajustes = if crate::config::ruta_config().is_file() {
        match crate::config::ajustes() {
            Ok(a) => Some(a),
            Err(e) => {
                eprintln!("sentinela: BLOQUEADO(2): {e}");
                return 2;
            }
        }
    } else {
        None
    };
    // V145: los checks locales son E/S independientes y en serie suman ~10 s en el portátil;
    // `locales_en_paralelo` los corre en hilos y los devuelve en el mismo orden de siempre.
    let kaggle = ajustes.as_ref().and_then(|a| crate::taller::leer(a).ok()).map(|t| t.kaggle);
    let host = ajustes.as_ref().map(|a| a.host.clone()).unwrap_or_default();
    // V195: el ssh remoto (~4,8 s) se lanzaba después de los locales (~3–4 s) y el doctor frío
    // sumaba ~10 s; ahora corre en su hilo a la vez que ellos y manda el más lento.
    let (locales, remotas) = std::thread::scope(|s| {
        let remoto = s.spawn(|| match ajustes.as_ref() {
            Some(a) => remotas_o_cache(a, vivo).map(Some),
            None => Ok(None),
        });
        let locales = locales_en_paralelo(&host, kaggle.as_ref(), vivo);
        let remotas = remoto.join().unwrap_or_else(|_| Err(anyhow::anyhow!("hilo de comprobación remota abortado")));
        (locales, remotas)
    });
    let mut lista = vec![comprobar_config()];
    lista.extend(locales);
    match remotas {
        Ok(Some(remotas)) => lista.extend(remotas),
        Ok(None) => lista.push(Comprobacion { nombre: "remoto".into(), ok: false, detalle: "sin config.toml: no hay taller remoto que consultar".into() }),
        Err(e) => {
            eprintln!("sentinela doctor: no se pudo comprobar {host}: {e}");
            return 2;
        }
    }
    imprimir(&lista, json);
    if lista.iter().all(|c| c.ok) { 0 } else { 1 }
}

/// V145: comprobaciones locales de `doctor` en hilos. Son E/S independientes (git por proyecto
/// del área, recorridos de carpetas de las fichas, powershell de ssh y mutagen): en serie suman
/// ~10 s en el portátil y en paralelo manda la más lenta. El orden de salida no cambia.
fn locales_en_paralelo(host: &str, kaggle: Option<&crate::taller::KaggleCfg>, vivo: bool) -> Vec<Comprobacion> {
    let caida = |nombre: &str| Comprobacion {
        nombre: nombre.to_owned(),
        ok: false,
        detalle: "hilo de comprobación abortado".to_owned(),
    };
    std::thread::scope(|s| {
        let acel = s.spawn(super::pool::comprobar_aceleracion);
        let fichas = s.spawn(move || comprobar_fichas_con_cache(vivo));
        let huerfanos = s.spawn(move || comprobar_huerfanos_con_cache(vivo));
        let ram = s.spawn(comprobar_ram_local);
        let tuneles = s.spawn(move || comprobar_tuneles_con_cache(host, vivo));
        let mutagen = s.spawn(move || comprobar_mutagen_con_cache(vivo));
        let guardianes = s.spawn(move || comprobar_guardianes_con_cache(vivo));
        let mut lista = Vec::new();
        lista.extend(acel.join().unwrap_or_default());
        lista.push(fichas.join().unwrap_or_else(|_| caida("fichas")));
        lista.push(huerfanos.join().unwrap_or_else(|_| caida("huerfanos")));
        lista.push(ram.join().unwrap_or_else(|_| caida("ram-r")));
        if let Some(k) = kaggle { lista.push(super::kaggle::comprobar(k)); }
        lista.push(tuneles.join().unwrap_or_else(|_| caida("tuneles")));
        lista.push(mutagen.join().unwrap_or_else(|_| caida("mutagen_sesiones")));
        lista.push(guardianes.join().unwrap_or_else(|_| caida("guardianes")));
        lista
    })
}

/// V183: `comprobar_huerfanos` recorre 21 proyectos con ~80 `git` (~5–9 s en el portátil) y sus
/// umbrales son de 2 h y 12 h: `doctor` reutiliza el resultado hasta 10 min; `--vivo` lo recalcula.
fn comprobar_huerfanos_con_cache(vivo: bool) -> Comprobacion {
    if !vivo {
        if let Some(cache) = leer_cache_huerfanos() { return cache; }
    }
    let comprobacion = comprobar_huerfanos();
    guardar_cache_huerfanos(&comprobacion);
    comprobacion
}

/// V8: usa la caché remota si está vigente; si no, consulta el taller y la renueva.
fn remotas_o_cache(ajustes: &crate::config::Ajustes, vivo: bool) -> Result<Vec<Comprobacion>> {
    if !vivo {
        if let Some(cache) = leer_cache_doctor() { return Ok(cache); }
    }
    let (remotas, sesiones) = std::thread::scope(|s| {
        let remoto = s.spawn(|| informe_remoto(&ajustes.host, &crate::config::umbrales_disco()));
        let sesiones = comprobar_colab_sesiones(ajustes);
        let remotas = remoto.join().unwrap_or_else(|_| Err(anyhow::anyhow!("hilo de informe remoto abortado")));
        (remotas, sesiones)
    });
    let mut remotas = remotas?;
    remotas.push(sesiones);
    guardar_cache_doctor(&remotas);
    Ok(remotas)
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
                 echo bucles=$(pgrep -u dev -f '[-][a-z]*c .*([u]ntil|[w]hile).*sleep' 2>/dev/null | wc -l); \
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

/// V56: acorta el bloque de `colab usage` para `doctor` sin perder saldo, tarifa ni asignaciones.
fn compactar_colab_cu(valor: &str) -> String {
    let limpio = valor
        .replace("Current balance: ", "")
        .replace(" compute units", " CU")
        .replace("Usage rate: ", "")
        .replace("Active assignments: ", "");
    limpio.split('|').map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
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
                n if n >= u.objetivo_gb => format!("{n} GB libres (objetivo >={} GB)", u.objetivo_gb),
                n if n >= u.aviso_gb => format!("{n} GB libres (aviso: bajo objetivo {} GB; recolecta cache)", u.objetivo_gb),
                n => format!("{n} GB libres (poda activa bajo {} GB)", u.aviso_gb),
            },
            "ram_mb" => match valor.parse::<u64>().unwrap_or(0) {
                n if n >= u.ram_min_mb => format!("{n} MB libres (cm-heavy pide {})", u.ram_min_mb),
                n => format!("{n} MB libres (aviso: cm-heavy pide {}; cierra sesiones --dev ociosas)", u.ram_min_mb),
            },
            "mutagen" => format!("{valor} agentes en dev66 (pausa inactivos)"),
            "colab" => if valor == "ok" { "keyring OAuth ok".into() } else { "falta keyring en dev66 (`sentinela colab status`)".into() },
            "colab_cu" => compactar_colab_cu(valor),
            "cron_precalentar" => match valor.trim() { "1" => "cron precalentar instalado (03:17, 1 línea)".to_owned(), otro => format!("{otro} líneas de cron de precalentar (debe ser 1: reinstala con sentinela precalentar --instalar-cron)"), },
            "precalentar_ultima" => format!("último precalentado: {valor}"),

            "bucles" => match valor.parse::<u64>().unwrap_or(0) {
                0 => "sin bucles until/while en dev66".to_owned(),
                n => format!("{n} bucles until/while en dev66 (revisar pid; pueden ser supervisores legítimos)"),
            },
            "lentos" => match valor.parse::<u64>().unwrap_or(0) {
                0 => format!("0 jobs >= {} min (últimas {} líneas)", u.lentos_min_s / 60, u.lentos_ventana),
                n => format!("{n} jobs >= {} min (últimas {} líneas; revisar causa, usar sentinela cargo)", u.lentos_min_s / 60, u.lentos_ventana),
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
    println!("doctor: {} ok, {} fallos", lista.len(), fallos);
}

/// `sentinela problemas [--proyecto <id>] [--json]`: `0` limpio, `1` problemas, `2` no se pudo mirar.
#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::PathBuf;
    use sentinela_base::salud::planes::{revisar_planes, revisar_roadmap};
    use sentinela_base::salud::problemas::duplicados_pesados;

    fn caja(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sentinela-diag-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    /// SG-127: duplicados pesados se nombran; el lock limpio calla.
    #[test]
    fn sg127_duplicados_pesados_del_lock() {
        let lock = "[[package]]\nname = \"syn\"\nversion = \"1.0.0\"\n[[package]]\nname = \"syn\"\nversion = \"2.0.0\"\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n[[package]]\nname = \"serde\"\nversion = \"1.0.1\"\n";
        let d = duplicados_pesados(lock);
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(d[0].starts_with("syn x2"));
        assert!(duplicados_pesados("[[package]]\nname = \"syn\"\nversion = \"2.0.0\"\n").is_empty());
    }

    /// V53: el Cargo.lock del workspace no debe reintroducir duplicados pesados.
    #[test]
    fn sg183_cargo_lock_sin_duplicados_pesados() {
        let ruta = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
        let Ok(lock) = std::fs::read_to_string(&ruta) else { return; };
        let d = duplicados_pesados(&lock);
        assert!(d.is_empty(), "Cargo.lock con duplicados pesados: {d:?}");
    }

    #[test]
    fn v56_colab_cu_compacto() {
        let lista = interpretar(
            &crate::config::UmbralesDisco::default(),
            "colab_cu=Current balance: 188.76 compute units|Usage rate: 0.26/hr|Active assignments: 1\n",
        );
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].detalle, "188.76 CU, 0.26/hr, 1");
    }

    #[test]
    fn sg188_doctor_lentos_ventana_en_lineas() {
        let lista = interpretar(&crate::config::UmbralesDisco::default(), "lentos=1\n");
        assert_eq!(lista.len(), 1);
        assert!(lista[0].ok);
        assert!(lista[0].detalle.contains("1 jobs >= 5 min"));
        assert!(lista[0].detalle.contains("últimas 200 líneas"));
        assert!(!lista[0].detalle.contains("200 esperas"));
        let cero = interpretar(&crate::config::UmbralesDisco::default(), "lentos=0\n");
        assert!(cero[0].detalle.contains("últimas 200 líneas"));
    }

    #[test]
    fn sg186_bucles_reconoce_supervisores() {
        let lista = interpretar(&crate::config::UmbralesDisco::default(), "bucles=1\n");
        assert_eq!(lista.len(), 1);
        assert!(lista[0].ok);
        assert!(lista[0].detalle.contains("revisar pid"));
        assert!(lista[0].detalle.contains("supervisores legítimos"));
        let cero = interpretar(&crate::config::UmbralesDisco::default(), "bucles=0\n");
        assert_eq!(cero[0].detalle, "sin bucles until/while en dev66");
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
    fn problemas_sin_config_usa_carpeta_local() {
        let dir = caja("publico");
        let proyecto = dir.join("sentinela");
        std::fs::create_dir_all(&proyecto).ok();
        assert_eq!(raiz_local(&proyecto, "sentinela", None), Some(proyecto.clone()));
        assert_eq!(raiz_local(&dir, "sentinela", Some(&dir)), Some(proyecto.clone()));
        assert_eq!(raiz_local(&dir, "otro", Some(&dir)), None);
        let _ = std::fs::remove_dir_all(&dir);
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
        let hoy = sentinela_base::salud::planes::dias_desde_civil(2026, 12, 21);
        assert_eq!(sentinela_base::salud::planes::dias_sin_actualizar("plan-x-2026-12-01.md", "sin fecha", Some(hoy - 20), hoy), Some(20));
        assert_eq!(sentinela_base::salud::planes::dias_sin_actualizar("plan-x-2026-12-01.md", "Actualizado: 2026-12-20\n", Some(hoy - 20), hoy), Some(1));
        assert_eq!(sentinela_base::salud::planes::dias_sin_actualizar("plan-x-2026-12-01.md", "sin fecha", Some(hoy), hoy), Some(0));
        assert_eq!(sentinela_base::salud::planes::fecha_de_nombre("plan-tema-2026-02-30.md"), None);
        assert_eq!(sentinela_base::salud::planes::fecha_de_nombre("plan-tema-2026-12-21.md"), Some(hoy));
    }

    #[test]
    fn el_tope_de_md_respeta_supresion_y_archivo() {
        let dir = caja("md-largo");
        std::fs::write(dir.join("grande.md"), "x".repeat(18_001)).ok();
        std::fs::write(dir.join("justo.md"), "x".repeat(18_000)).ok();
        std::fs::write(dir.join("muchas_lineas.md"), "x\n".repeat(700)).ok();
        let comp = dir.join("Agente").join("completados");
        std::fs::create_dir_all(&comp).ok();
        std::fs::write(comp.join("viejo.md"), "x".repeat(50_000)).ok();
        let aud = dir.join("Agente").join("documentacion").join("auditorias");
        std::fs::create_dir_all(&aud).ok();
        std::fs::write(aud.join("largo.md"), "x".repeat(50_000)).ok();
        let problemas = revisar_docs(&dir);
        assert!(problemas.iter().any(|(_, d)| d.contains("grande.md") && d.contains("18001")), "{problemas:?}");
        assert!(!problemas.iter().any(|(_, d)| d.contains("justo.md")), "{problemas:?}");
        assert!(!problemas.iter().any(|(_, d)| d.contains("muchas_lineas.md")), "{problemas:?}");
        assert!(!problemas.iter().any(|(_, d)| d.contains("viejo.md")), "{problemas:?}");
        assert!(!problemas.iter().any(|(_, d)| d.contains("largo.md")), "{problemas:?}");
        std::fs::write(dir.join("sentinela.toml"), "[[excepcion]]\nruta = \"grande.md\"\nregla = \"md-largo\"\nmotivo = \"manual largo a propósito, se parte en dos en la próxima limpieza\"\nduenio = \"equipo taller\"\nhasta = \"2999-01-01\"\n").ok();
        let con_supresion = revisar_docs(&dir);
        assert!(!con_supresion.iter().any(|(_, d)| d.contains("grande.md")), "{con_supresion:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg193_carpeta_agente_solo_si_esta_rastreada() {
        let dir = caja("carpeta-agente");
        let git = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(&dir).args(args).output().map(|o| o.status.success()).unwrap_or(false);
        assert!(git(&["init", "-q"]), "git init");
        std::fs::create_dir_all(dir.join("Agente")).ok();
        std::fs::write(dir.join("Agente").join("x.md"), "nota local").ok();
        assert!(revisar_carpeta_agente(&dir).is_empty(), "sin rastrear no marca");
        assert!(git(&["add", "Agente/x.md"]), "git add");
        let problemas = revisar_carpeta_agente(&dir);
        assert!(problemas.iter().any(|(c, d)| c == "carpeta-agente" && d.contains("1 archivos rastreados")), "{problemas:?}");
        std::fs::write(dir.join("sentinela.toml"), "[[excepcion]]\nruta = \"Agente/\"\nregla = \"carpeta-agente\"\nmotivo = \"repo privado con documentación local del protocolo\"\nduenio = \"equipo taller\"\nhasta = \"2999-01-01\"\n").ok();
        assert!(revisar_carpeta_agente(&dir).is_empty(), "con excepción motivada no marca");
        let _ = std::fs::remove_file(dir.join("sentinela.toml"));
        assert!(git(&["rm", "-r", "--cached", "Agente"]), "git rm --cached");
        std::fs::write(dir.join(".gitignore"), "Agente/\n").ok();
        assert!(revisar_carpeta_agente(&dir).is_empty(), "ignorado localmente no marca");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg210a_roadmap_rastreado_dispara_carpeta_agente() {
        let dir = caja("carpeta-agente-roadmap");
        let git = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(&dir).args(args).output().map(|o| o.status.success()).unwrap_or(false);
        assert!(git(&["init", "-q"]), "git init");
        std::fs::write(dir.join("roadmap.md"), "# x\n").ok();
        assert!(revisar_carpeta_agente(&dir).is_empty(), "sin rastrear no marca");
        assert!(git(&["add", "roadmap.md"]), "git add");
        let problemas = revisar_carpeta_agente(&dir);
        assert!(problemas.iter().any(|(c, d)| c == "carpeta-agente" && d.contains("roadmap.md")), "{problemas:?}");
        std::fs::write(dir.join("sentinela.toml"), "[[excepcion]]\nruta = \"roadmap.md\"\nregla = \"carpeta-agente\"\nmotivo = \"roadmap rastreado hasta que se autorice el retiro con force-push\"\nduenio = \"equipo taller\"\nhasta = \"2999-01-01\"\n").ok();
        assert!(revisar_carpeta_agente(&dir).is_empty(), "con excepción motivada no marca");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg210a_docs_vivos_del_protocolo_se_miden_en_disco() {
        let dir = caja("docs-protocolo");
        let doc = dir.join("Agente").join("documentacion");
        let planes = dir.join("Agente").join("planes");
        let aud = doc.join("auditorias");
        std::fs::create_dir_all(&aud).ok();
        std::fs::create_dir_all(&planes).ok();
        std::fs::write(doc.join("bucle-x-2026-12-25.md"), "x".repeat(18_001)).ok();
        std::fs::write(planes.join("plan-largo-2999-01-01.md"), "x".repeat(18_001)).ok();
        std::fs::write(aud.join("vieja.md"), "x".repeat(50_000)).ok();
        std::fs::write(doc.join("otra.md"), "x".repeat(50_000)).ok();
        let problemas = revisar_docs_protocolo(&dir);
        assert!(problemas.iter().any(|(c, d)| c == "md-largo" && d.contains("bucle-x-2026-12-25.md")), "{problemas:?}");
        assert!(problemas.iter().any(|(c, d)| c == "md-largo" && d.contains("plan-largo-2999-01-01.md")), "{problemas:?}");
        assert!(!problemas.iter().any(|(_, d)| d.contains("vieja.md")), "auditoría vieja no se escanea: {problemas:?}");
        assert!(!problemas.iter().any(|(_, d)| d.contains("otra.md")), "solo bucle-*.md y planes: {problemas:?}");
        std::fs::write(dir.join("sentinela.toml"), "[[excepcion]]\nruta = \"Agente/documentacion/bucle-x-2026-12-25.md\"\nregla = \"md-largo\"\nmotivo = \"bitácora histórica larga a propósito hasta compactar\"\nduenio = \"equipo taller\"\nhasta = \"2999-01-01\"\n").ok();
        let con_excepcion = revisar_docs_protocolo(&dir);
        assert!(!con_excepcion.iter().any(|(_, d)| d.contains("bucle-x-2026-12-25.md")), "{con_excepcion:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg210b_revisar_incluye_bucle_hito_y_monocultivo() {
        let dir = caja("bucle-reglas");
        std::fs::write(dir.join("roadmap.md"), "# x\n\n## Contexto\n\n## Pendientes\n\n- [ ] `SG-1` — **Algo.**\n\n## Bloqueos\n").ok();
        let doc = dir.join("Agente").join("documentacion");
        std::fs::create_dir_all(&doc).ok();
        let mut bit = String::from("# Bitácora\n\n## 5. Registro de vueltas\n\n| Vuelta | Fecha | Commit | Foco y cambio | Decisión |\n|---|---|---|---|---|\n");
        for i in 1..=8 { bit.push_str(&format!("| `V{i}` | 2026-01-0{i} | `abc` | guardia-y-anti-slop: x | Cerrada |\n")); }
        std::fs::write(doc.join("bucle-x-2026-01-01.md"), bit).ok();
        let problemas = revisar(&dir);
        assert!(problemas.iter().any(|(c, _)| c == "bucle-hito"), "{problemas:?}");
        assert!(problemas.iter().any(|(c, _)| c == "bucle-monocultivo"), "{problemas:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn el_tope_del_roadmap_es_por_caracteres() {
        let dir = caja("roadmap-caracteres");
        std::fs::write(dir.join("roadmap.md"), "x".repeat(22_000)).ok();
        assert!(revisar_roadmap(&dir).is_empty(), "{:?}", revisar_roadmap(&dir));
        std::fs::write(dir.join("roadmap.md"), "x".repeat(22_001)).ok();
        let problemas = revisar_roadmap(&dir);
        assert!(problemas.iter().any(|(_, d)| d.contains("22001") && d.contains("22000")), "{problemas:?}");
        std::fs::write(dir.join("roadmap.md"), "x\n".repeat(500)).ok();
        assert!(revisar_roadmap(&dir).is_empty(), "muchas líneas y pocos caracteres no deben marcar: {:?}", revisar_roadmap(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg210a_tarea_cerrada_en_el_roadmap_se_reporta() {
        let dir = caja("roadmap-cerrada");
        std::fs::write(dir.join("roadmap.md"),
            "# x\n\n## Contexto\n\n- [x] viejo en contexto no cuenta\n\n## Siguiente bloque\n\n- [x] `S1` — **Hecha.**\n\n## Pendientes\n\n- [ ] `S2` — **Abierta.**\n- [X] `S3` — **Hecha.**\n").ok();
        let problemas = revisar_roadmap(&dir);
        let cerradas: Vec<_> = problemas.iter().filter(|(_, d)| d.contains("tarea cerrada")).collect();
        assert_eq!(cerradas.len(), 2, "{problemas:?}");
        assert!(!problemas.iter().any(|(_, d)| d.contains("viejo en contexto")), "{problemas:?}");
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
        assert_eq!(fallos, 0, "modo dev con permanente y [build] es válido: {hs:?}");
        assert!(avisos >= 4, "puerto 8080 heredado (SG-93), sqlx, profile.dev, carpeta grande: {hs:?}");
        let hs2 = super::hallazgos_config(Some(&ficha), &dir, &["grande".into()]);
        assert!(!hs2.iter().any(|(_, d)| d.contains("grande")), "excluida ya no avisa: {hs2:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

}
