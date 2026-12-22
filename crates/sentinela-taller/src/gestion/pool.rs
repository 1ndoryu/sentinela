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
            "activo={} {} {} (guarda {} GB, libre {libre}, lld-link={})",
            lr.activo, lr.letra, if sesion { "montado" } else { "inactivo" }, lr.min_libre_gb, if lld { "si" } else { "no" }
        ),
    });

    // Estado de `[overflow]` y presencia de ficheros de clave por tipo.
    let ov = &taller.overflow;
    if ov.activo && !ov.trabajadores.is_empty() {
        let dir = ruta.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        let mut faltan = Vec::new();
        for w in &ov.trabajadores {
            let nombre = nombre_env(&w.tipo);
            let env = crate::ruta::dentro(&dir, &nombre);
            if !env.is_file() { faltan.push(format!("{}(falta {nombre})", w.id)); }
        }
        salida.push(Comprobacion {
            nombre: "overflow".into(),
            ok: faltan.is_empty(),
            detalle: if faltan.is_empty() {
                format!("activo, {} trabajadores con clave local ({})", ov.trabajadores.len(), resumen_overflow(&dir))
            } else {
                format!("faltan claves: {}", faltan.join(", "))
            },
        });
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

/// G3: `sentinela ruta [proyecto]` — foto compacta del pool y qué motor elige cada acción.
pub fn ruta(proyecto: Option<&str>) -> i32 {
    let ajustes = match crate::config::ajustes() {
        Ok(a) => a,
        Err(e) => { eprintln!("sentinela ruta: {e}"); return 2; }
    };
    let taller = match crate::taller::leer(&ajustes) {
        Ok(t) => t,
        Err(e) => { eprintln!("sentinela ruta: {e}"); return 2; }
    };
    let id = proyecto.map(str::to_owned).unwrap_or_else(|| {
        std::env::current_dir().ok()
            .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "proyecto".into())
    });
    let con_bd = taller.proyectos.get(&id).and_then(|p| p.basedatos.as_ref()).is_some();
    let lr = &taller.local_ram;
    let sesion = crate::ram::sesion_activa(lr);
    let libre = crate::ram::ram_libre_gb();
    let guarda = crate::ram::guarda_con_sesion(lr);
    let local_ok = cfg!(windows) && lr.activo && sesion && !con_bd && libre.is_none_or(|g| g >= guarda);
    let ov = &taller.overflow;
    let primero_ov = ov.trabajadores.iter().min_by_key(|w| w.prioridad).map(|w| w.id.as_str()).unwrap_or("ninguno");
    let libre_txt = libre.map(|g| format!("{g:.1} GB")).unwrap_or_else(|| "?".into());

    println!("proyecto: {id}{}", if con_bd { " (con BD)" } else { "" });
    println!("motores:");
    println!("  local {}  : activo={} | {} | libre={libre_txt} (guarda {guarda:.1} GB) | lld-link={}",
        lr.letra, lr.activo, if sesion { "montado" } else { "inactivo" }, if crate::ram::lld_link().is_some() { "si" } else { "no" });
    println!("  overflow  : activo={} | trabajadores={} (prioridad 1: {primero_ov}, umbral {} s)",
        ov.activo, ov.trabajadores.len(), ov.umbral_cola_s);
    println!("  taller 66 : host={} ({})", ajustes.host, ajustes.modo);
    println!("enrutado por intencion:");
    let motor_check = if local_ok { format!("{} local", lr.letra) } else if ov.activo && !con_bd { format!("66 -> overflow ({primero_ov})") } else { "66".into() };
    println!("  sentinela cargo check|clippy|test <filtro> -> {motor_check}");
    println!("  sentinela check | sentinela test | close   -> 66 (sello oficial)");
    println!("  test --ignored / lote DSP >5 min           -> Colab Pro CPU High-RAM (privado) / Sengi Basic 8 (sintetico)");
    println!("  sentinela app (.exe)                       -> 66 xwin (L4/C1 pendientes para acelerar)");
    println!("  coolify-manager deploy-service             -> Sengi Basic + GHCR (pull-only en 66, sin ssh -A)");
    0
}
