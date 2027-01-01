//! G0 y G3 (Pista 5): salud local del pool de aceleración (`[local_ram]`, `[overflow]`) y foto
//! compacta `sentinela ruta [proyecto]` con el enrutado por intención.

use std::path::{Path, PathBuf};

use super::diagnostico::Comprobacion;

/// G0: salud local del pool (`[local_ram]`, `[overflow]` y ausencia de secretos en `config.toml`).
pub(super) fn comprobar_aceleracion() -> Vec<Comprobacion> {
    let mut salida = Vec::new();
    let ruta = crate::config::ruta_config();
    let texto = std::fs::read_to_string(&ruta).unwrap_or_default();
    let Ok(ajustes) = crate::config::ajustes() else { return salida };
    let Ok(taller) = crate::taller::leer(&ajustes) else { return salida };

    // Ninguna API key debe vivir dentro de config.toml (se sincroniza automáticamente a la 66).
    let fuga_clave = texto.lines().any(|l| {
        let t = l.trim().to_ascii_lowercase();
        !t.starts_with('#')
            && (t.starts_with("api_key") || t.starts_with("apikey") || t.starts_with("token") || t.starts_with("secret"))
    });
    salida.push(Comprobacion {
        nombre: "secretos".into(),
        ok: !fuga_clave,
        detalle: if fuga_clave {
            "posible clave/token dentro de config.toml (muévela a overflow-<tipo>.env)".into()
        } else {
            "sin claves en config.toml".into()
        },
    });

    // Estado de `[local_ram]`.
    let lr = &taller.local_ram;
    let lld = crate::ram::lld_link().is_some();
    let sesion = crate::ram::sesion_activa(lr);
    let libre = crate::ram::ram_libre_gb().map(|g| format!("{g:.1} GB")).unwrap_or_else(|| "?".into());
    salida.push(Comprobacion {
        nombre: "local_ram".into(),
        ok: !lr.activo || sesion,
        detalle: format!(
            "activo={} {} {} (guarda {} GB, libre {libre}, lld={})",
            lr.activo, lr.letra, if sesion { "montado" } else { "inactivo" }, lr.min_libre_gb, if lld { "si" } else { "no" }
        ),
    });
    if lr.activo && sesion {
        if let Some(libre_d) = crate::ram::espacio_libre_gb(&lr.letra) {
            let umbral = crate::ram::guarda_disco_gb(lr);
            salida.push(Comprobacion {
                nombre: "ram_disco".into(),
                ok: libre_d >= umbral,
                detalle: format!(
                    "{} {:.2} GB libres (umbral {:.1} GB, minimo duro {:.1} GB)",
                    lr.letra, libre_d, umbral, crate::ram::MIN_ESPACIO_R_GB
                ),
            });
        }
    }

    // Estado de `[overflow]` y presencia de ficheros de clave por tipo.
    let ov = &taller.overflow;
    if ov.activo && !ov.trabajadores.is_empty() {
        let dir = ruta.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        let mut faltan = Vec::new();
        for w in &ov.trabajadores {
            // `colab` autentica via OAuth keyring en `dev66` (comprobado en `informe_remoto`), nunca en laptop.
            if w.tipo == "colab" || w.tipo == "colab-gpu" { continue; }
            let nombre = nombre_env(&w.tipo);
            let env = crate::ruta::dentro(&dir, &nombre);
            if !env.is_file() { faltan.push(format!("{}(falta {nombre})", w.id)); }
        }
        salida.push(Comprobacion {
            nombre: "overflow".into(),
            ok: faltan.is_empty(),
            detalle: if faltan.is_empty() {
                format!("activo, {} trabajadores ({})", ov.trabajadores.len(), resumen_overflow(&dir))
            } else {
                format!("faltan claves: {}", faltan.join(", "))
            },
        });
        if let Some(snap) = comprobar_snapshot(&dir, super::diagnostico::dias_hoy()) {
            salida.push(snap);
        }
    } else {
        salida.push(Comprobacion {
            nombre: "overflow".into(),
            ok: true,
            detalle: format!("activo={}, trabajadores={}", ov.activo, ov.trabajadores.len()),
        });
    }
    salida
}

/// C3: resumen compacto de `overflow.log` y cooldowns activos en `overflow-estado.tsv`.
fn resumen_overflow(dir: &Path) -> String {
    let log = crate::ruta::dentro(dir, "overflow.log");
    let (mut ejecutados, mut reencolados, mut bytes) = (0usize, 0usize, 0u64);
    if let Ok(texto) = std::fs::read_to_string(&log) {
        for linea in texto.lines() {
            let p: Vec<&str> = linea.split('\t').collect();
            if p.len() < 9 { continue; }
            if p[4] == "ejecutado" {
                ejecutados += 1;
                bytes = bytes.saturating_add(p[7].parse::<u64>().unwrap_or(0));
            }
            if p[8] == "1" { reencolados += 1; }
        }
    }
    let mb = bytes as f64 / 1_048_576.0;
    format!("{ejecutados} runs, {reencolados} reencolados, {mb:.1} MB subidos")
}

fn nombre_env(tipo: &str) -> String {
    let limpio: String = tipo.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    format!("overflow-{limpio}.env")
}

/// C3: avisa si la snapshot dorada de Freestyle (30 días) está a < 5 días de caducar.
fn comprobar_snapshot(dir: &Path, hoy: i64) -> Option<Comprobacion> {
    let fecha_txt = std::fs::read_to_string(crate::ruta::dentro(dir, "freestyle-snapshot.fecha")).ok()?;
    let token = fecha_txt.trim();
    let mut p = token.split('-');
    let dia = super::diagnostico::parsear_fecha(
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
    )?;
    let restantes = 30 - (hoy - dia);
    let ok = restantes >= 5;
    let estado = if ok { "vigente" } else { "renovar ya" };
    Some(Comprobacion {
        nombre: "snapshot".into(),
        ok,
        detalle: format!("freestyle-1 {estado} ({restantes}d, ciclo 30d desde {token})"),
    })
}

/// G3/K5: `sentinela ruta [proyecto] [--vivo]` — orden de motores, saldo/capacidad y enrutado.
pub fn ruta(proyecto: Option<&str>, vivo: bool) -> i32 {
    let id = proyecto.map(str::to_owned).unwrap_or_else(|| {
        std::env::current_dir().ok()
            .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "proyecto".into())
    });
    if !crate::config::ruta_config().is_file() {
        println!("proyecto: {id}");
        println!("motores: sin config.toml (perfil público): solo análisis local; sin taller 66 ni pool");
        println!("enrutado: check|clippy|test -> local | check|test|close -> local | release/--ignored -> local | xwin -> local | app/build-exe -> local | deploy -> local | saldos -> uso --motores|ruta --vivo");
        return 0;
    }
    let ajustes = match crate::config::ajustes() {
        Ok(a) => a,
        Err(e) => { eprintln!("sentinela ruta: {e}"); return 2; }
    };
    let taller = match crate::taller::leer(&ajustes) {
        Ok(t) => t,
        Err(e) => { eprintln!("sentinela ruta: {e}"); return 2; }
    };
    let ov = &taller.overflow;
    if vivo { crate::overflow::creditos::refrescar_vivo(&ajustes, &ov.trabajadores); }
    let con_bd = taller.proyectos.get(&id).and_then(|p| p.basedatos.as_ref()).is_some();
    let lr = &taller.local_ram;
    let sesion = crate::ram::sesion_activa(lr);
    let libre = crate::ram::ram_libre_gb();
    let guarda = crate::ram::guarda_con_sesion(lr);
    let local_ok = cfg!(windows) && lr.activo && sesion && !con_bd && libre.is_none_or(|g| g >= guarda);
    let libre_txt = libre.map(|g| format!("{g:.1} GB")).unwrap_or_else(|| "?".into());
    let cache = crate::overflow::creditos::leer_cache();
    let seg_30d = crate::overflow::creditos::consumo_30d_segundos();
    let mut workers: Vec<&crate::taller::TrabajadorOverflow> = ov.trabajadores.iter().collect();
    ordenar_trabajadores_ruta(&mut workers);
    let primero_ov = primero_overflow_normal(&workers).map(|w| w.id.as_str()).unwrap_or("ninguno");
    let en_tope = crate::overflow::colab_cli::colab_en_tope(&ov.trabajadores, ov.max_activas);

    println!("proyecto: {id}{}", if con_bd { " (con BD)" } else { "" });
    println!("motores (orden recomendado, saldo/capacidad y uso):");
    // SG-132: montado (sesion viva) no es lo mismo que `local_ram.activo` (lo usara el pool):
    // la guarda con sesion (4 GB) mantiene la sesion; montar de nuevo exige `min_libre_gb` (5 GB).
    let estado_ram = if sesion && lr.activo { "montado" } else if sesion { "montado (local_ram inactivo: no se usara)" } else { "no montado" };
    println!("  1. {} local  : {} | libre={libre_txt} (guarda con sesion {guarda:.1} GB; montar exige {} GB) | para check/clippy/test rapido",
        lr.letra, estado_ram, lr.min_libre_gb);
    println!("  2. taller 66 : {} ({}) | sin limite de cuota | para sello (firmado aqui), BD y fallback; etapas sin BD pueden venir del pool",
        ajustes.host, ajustes.modo);
    for (idx, w) in workers.iter().enumerate() {
        let res = crate::overflow::creditos::resumen_trabajador(w, &cache, &seg_30d);
        let tope_txt = marca_no_auto(w, &en_tope, ov.max_activas);
        // SG-110: dueno vivo del slot del pool, si lo hay.
        let slot_txt = crate::overflow::estado::dueno_slot_vivo(&w.id).map(|d| format!(" | slot: {}", d.resumen(crate::overflow::estado::epoch()))).unwrap_or_default();
        // SG-111: ultimo resultado con causa/antiguedad y cooldown restante, si los hay.
        let ultimo_txt = crate::overflow::estado::ultimo_resultado(&w.id).map(|(ts, r)| format!(" | ultimo: {r} hace {}s", crate::overflow::estado::epoch().saturating_sub(ts))).unwrap_or_default();
        let cd_txt = crate::overflow::estado::cooldown_restante_s(&w.id).map(|r| format!(" | cooldown {r}s")).unwrap_or_default();
        println!("  {}. {:<10}: {res}{tope_txt}{slot_txt}{ultimo_txt}{cd_txt} | para {}", idx + 3, w.id, rol_de(&w.tipo));
    }
    // SG-229: última fila del precompilado frío en `overflow.log` (intento/resultado u omisión).
    if let Some((ts, r)) = crate::overflow::estado::ultimo_precompilar(&id) {
        println!("  +. precompilar: ultimo: {r} hace {}s", crate::overflow::estado::epoch().saturating_sub(ts));
    }
    println!("  +. {}", super::kaggle::linea_ruta(&taller.kaggle));
    println!("  +. Sengi CI  : runner GitHub Actions | para .exe (`build-exe.yml`) y deploy (`coolify-manager`)");
    let motor_check = if local_ok { format!("{} local", lr.letra) } else if ov.activo && !con_bd { format!("66 -> overflow ({primero_ov})") } else { "66".into() };
    println!("enrutado: cargo check|clippy|test -> {motor_check} | check|test|close -> 66 | release/--ignored -> {primero_ov}->Freestyle->Instabox->66 | xwin -> {primero_ov}->66 | app/build-exe -> Sengi | deploy -> Sengi+GHCR | saldos -> uso --motores|ruta --vivo");
    0
}

fn ordenar_trabajadores_ruta(workers: &mut Vec<&crate::taller::TrabajadorOverflow>) {
    workers.sort_by_key(|w| (w.tipo == "colab-gpu", w.prioridad));
}

fn primero_overflow_normal<'a>(workers: &[&'a crate::taller::TrabajadorOverflow]) -> Option<&'a crate::taller::TrabajadorOverflow> {
    workers.iter().copied().find(|w| w.tipo != "colab-gpu")
}

/// SG-207: marca en `ruta` los `colab` fuera del tope `max_activas` (no entran al enrutado automático).
fn marca_no_auto(w: &crate::taller::TrabajadorOverflow, en_tope: &[String], max_activas: u64) -> String {
    if w.tipo == "colab" && !en_tope.iter().any(|id| id == &w.id) {
        format!(" | no-auto (tope {max_activas})")
    } else {
        String::new()
    }
}

fn rol_de(tipo: &str) -> &'static str {
    match tipo {
        "colab" => "--release, --ignored (8 vCPU/50 GiB), target frio y xwin",
        "colab-gpu" => "run --colab-gpu (T4), canal explicito (fuera del enrutado normal)",
        "freestyle" => "overflow rapido si 66/colab no estan disponibles",
        "instabox" => "respaldo overflow gratuito (4 vCPU/8 GiB)",
        _ => "overflow",
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sg158_ruta_no_mete_colab_gpu_en_overflow_normal() {
        let gpu = crate::taller::TrabajadorOverflow { id: "colab-gpu".into(), tipo: "colab-gpu".into(), prioridad: 0, ..Default::default() };
        let cpu = crate::taller::TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), prioridad: 0, ..Default::default() };
        let fs = crate::taller::TrabajadorOverflow { id: "freestyle-1".into(), tipo: "freestyle".into(), prioridad: 1, ..Default::default() };
        let mut workers = vec![&gpu, &cpu, &fs];
        ordenar_trabajadores_ruta(&mut workers);
        assert_eq!(workers.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), vec!["colab-1", "freestyle-1", "colab-gpu"]);
        assert_eq!(primero_overflow_normal(&workers).map(|w| w.id.as_str()), Some("colab-1"));
        assert!(rol_de("colab-gpu").contains("run --colab-gpu"));
        assert!(!rol_de("colab-gpu").contains("overflow"));
    }

    #[test]
    fn snapshot_avisa_cuando_quedan_menos_de_5_dias() {
        let dir = std::env::temp_dir().join(format!("sentinela-snap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        if std::fs::create_dir_all(&dir).is_err() { return; }
        std::fs::write(dir.join("freestyle-snapshot.fecha"), "2026-12-01\n").ok();
        let dia_creada = super::super::diagnostico::parsear_fecha(2026, 12, 1);
        assert!(dia_creada.is_some());
        if let Some(dia) = dia_creada {
            let sana = comprobar_snapshot(&dir, dia + 10);
            assert!(sana.as_ref().is_some_and(|c| c.ok));
            let por_vencer = comprobar_snapshot(&dir, dia + 26);
            assert!(por_vencer.as_ref().is_some_and(|c| !c.ok));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// SG-207: `ruta` marca `no-auto (tope N)` solo en los `colab` fuera del tope.
    #[test]
    fn sg207_ruta_marca_fuera_de_tope() {
        let mk = |id: &str, tipo: &str, prioridad: u64| crate::taller::TrabajadorOverflow { id: id.into(), tipo: tipo.into(), prioridad, ..Default::default() };
        let ws = vec![mk("colab-1", "colab", 0), mk("colab-2", "colab", 1), mk("colab-3", "colab", 2), mk("freestyle-1", "freestyle", 6)];
        let en_tope = crate::overflow::colab_cli::colab_en_tope(&ws, 2);
        assert_eq!(marca_no_auto(&ws[0], &en_tope, 2), "");
        assert_eq!(marca_no_auto(&ws[1], &en_tope, 2), "");
        assert_eq!(marca_no_auto(&ws[2], &en_tope, 2), " | no-auto (tope 2)");
        assert_eq!(marca_no_auto(&ws[3], &en_tope, 2), "");
    }
}
