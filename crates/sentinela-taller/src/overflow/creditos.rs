//! Vista rápida de créditos, consumo mensual, cooldowns y orden del pool (`K5`).
//!
//! La lectura habitual usa caché local (`creditos.tsv` + `motores.log` + `overflow-estado.tsv`)
//! para costar ~0 ms al lanzar `sentinela cargo`; `sentinela ruta --vivo` y cada corrida/estado de
//! `colab` refrescan el saldo real en la caché.

use std::collections::BTreeMap;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::Ajustes;
use crate::overflow::colab::CU_POR_HORA;
use crate::overflow::estado::{con_candado_estado, cooldown_restante_s, dir_estado, estado_worker, leer_env};
use crate::sistema::transporte;
use crate::taller::{Taller, TrabajadorOverflow};

const SEGUNDOS_30_DIAS: i64 = 30 * 86_400;
const TOPE_FREESTYLE_H: f64 = 50.0;

#[derive(Debug, Clone, PartialEq)]
pub struct SaldoColab {
    pub unidades: f64,
    pub tasa_hr: String,
    pub sesiones: u64,
}

fn ahora_ep() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn ruta_cache() -> std::path::PathBuf {
    dir_estado().join("creditos.tsv")
}

/// Extrae balance, tasa/h y sesiones activas desde la salida estándar de `colab usage`.
pub fn parsear_colab_usage(texto: &str) -> Option<SaldoColab> {
    let mut unidades = None;
    let mut tasa = String::from("0.00");
    let mut sesiones = 0u64;
    for l in texto.lines().flat_map(|line| line.split('|')) {
        let t = l.trim().trim_start_matches("__SENTINELA_COLAB_USAGE__=").trim();
        if let Some(rest) = t.strip_prefix("Current balance:") {
            unidades = rest.split_whitespace().next().and_then(|s| s.parse::<f64>().ok());
        } else if let Some(rest) = t.strip_prefix("Usage rate:") {
            tasa = rest.split('/').next().unwrap_or("0.00").trim().to_owned();
        } else if let Some(rest) = t.strip_prefix("Active assignments:") {
            sesiones = rest.split_whitespace().next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        }
    }
    unidades.map(|u| SaldoColab { unidades: u, tasa_hr: tasa, sesiones })
}

pub fn guardar_colab_si_presente(texto: &str) {
    let Some(s) = parsear_colab_usage(texto) else { return };
    let horas = (s.unidades / CU_POR_HORA).round() as u64;
    let resumen = format!("{:.2} CU (~{}h, {}/hr, {} ses activas)", s.unidades, horas, s.tasa_hr, s.sesiones);
    guardar_entrada("colab-1", &resumen);
}

/// SG-81: `true` si el resumen en caché dice que el trabajador está suspendido (p. ej. instabox).
pub(crate) fn resumen_suspended(resumen: &str) -> bool {
    resumen.to_ascii_lowercase().contains("suspended")
}

/// SG-81: `true` si la caché de créditos marca a este trabajador como suspendido.
pub(crate) fn trabajador_suspended(id: &str) -> bool {
    leer_cache().get(id).is_some_and(|(_, r)| resumen_suspended(r))
}

/// SG-87: sesiones ACTIVAS (asignadas ahora) desde el resumen en caché; no las configuradas del pool.
pub(crate) fn sesiones_activas_resumen(resumen: &str) -> Option<u64> {
    let pos = resumen.find(" ses activas")?;
    resumen[..pos].rsplit(|c: char| !c.is_ascii_digit()).next().and_then(|n| if n.is_empty() { None } else { n.parse().ok() })
}

pub(crate) fn guardar_entrada(id: &str, resumen: &str) {
    con_candado_estado(|| {
        let mut mapa = leer_cache();
        let limpio: String = resumen.chars().map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c }).collect();
        mapa.insert(id.to_owned(), (ahora_ep(), limpio));
        let lineas: Vec<String> = mapa.iter().map(|(k, (ep, v))| format!("{k}\t{ep}\t{v}")).collect();
        let ruta = ruta_cache();
        if let Some(p) = ruta.parent() { let _ = std::fs::create_dir_all(p); } // si no se puede crear, el guardado de abajo falla y listo
        let tmp = ruta.with_extension("tsv.tmp");
        if std::fs::write(&tmp, lineas.join("\n")).is_ok() {
            let _ = std::fs::rename(&tmp, &ruta); // cache best-effort: si el renombrado falla, el proximo refresco reescribe
        }
    });
}

pub(crate) fn leer_cache() -> BTreeMap<String, (u64, String)> {
    let mut mapa = BTreeMap::new();
    let Ok(texto) = std::fs::read_to_string(ruta_cache()) else { return mapa };
    for l in texto.lines() {
        let p: Vec<&str> = l.splitn(3, '\t').collect();
        if p.len() == 3 {
            if let Ok(ep) = p[1].parse::<u64>() { mapa.insert(p[0].to_owned(), (ep, p[2].to_owned())); }
        }
    }
    mapa
}

/// Suma segundos ejecutados por motor en los últimos 30 días desde `motores.log`.
pub fn consumo_30d_segundos() -> BTreeMap<String, u64> {
    let Ok(texto) = std::fs::read_to_string(crate::uso::ruta_motores_log()) else { return BTreeMap::new() };
    let desde = (ahora_ep() as i64).saturating_sub(SEGUNDOS_30_DIAS);
    resumir_segundos_30d(&texto, desde)
}

fn resumir_segundos_30d(texto: &str, desde: i64) -> BTreeMap<String, u64> {
    let mut mapa = BTreeMap::new();
    for l in texto.lines() {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() < 9 { continue; }
        let Ok(ep) = c[0].parse::<i64>() else { continue };
        if ep < desde { continue; }
        let dur = c[5].parse::<u64>().unwrap_or(0);
        *mapa.entry(c[1].to_owned()).or_insert(0) += dur;
    }
    mapa
}

/// Refresca en vivo Colab (`colab usage` en `dev66`) e Instabox (`GET /v1/machines/<id>`).
pub fn refrescar_vivo(ajustes: &Ajustes, trabajadores: &[TrabajadorOverflow]) {
    if trabajadores.iter().any(|w| w.tipo == "colab" || w.tipo == "colab-gpu") && transporte::host_permitido(&ajustes.host, &ajustes.host) {
        let orden = "PATH=\"$HOME/.local/bin:$PATH\" PYTHON_KEYRING_BACKEND=keyrings.alt.file.PlaintextKeyring colab usage 2>/dev/null";
        if let Ok(out) = Command::new(transporte::cliente())
            .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=8", &ajustes.host, orden]).output()
        {
            guardar_colab_si_presente(&String::from_utf8_lossy(&out.stdout));
        }
    }
    for w in trabajadores.iter().filter(|w| w.tipo == "instabox") {
        if let Some(detalle) = consultar_instabox(w) { guardar_entrada(&w.id, &detalle); }
    }
}

fn consultar_instabox(w: &TrabajadorOverflow) -> Option<String> {
    use std::io::Write;
    let env = leer_env("instabox");
    let clave = env.get("INSTABOX_API_KEY")?;
    let id = env.get("INSTABOX_MACHINE_ID").map(String::as_str).filter(|s| !s.is_empty()).unwrap_or(&w.maquina);
    let url = format!("https://api.instabox.sh/v1/machines/{id}");
    let mut hijo = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" })
        .args(["-s", "--max-time", "5", "-K", "-", &url])
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null())
        .spawn().ok()?;
    if let Some(mut stdin) = hijo.stdin.take() {
        let _ = writeln!(stdin, "header = \"X-API-Key: {clave}\""); // si la tuberia se cerro, la llamada de abajo devuelve su error real
    }
    let out = hijo.wait_with_output().ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let estado = v.get("state").and_then(|x| x.as_str()).unwrap_or("?");
    let free = if v.get("free").and_then(|x| x.as_bool()).unwrap_or(true) { "free" } else { "pago" };
    let max_m = v.get("maxRunMinutes").and_then(|x| x.as_u64()).unwrap_or(480);
    Some(format!("{free} | {estado} | max {max_m}m"))
}

pub fn resumen_trabajador(w: &TrabajadorOverflow, cache: &BTreeMap<String, (u64, String)>, seg_30d: &BTreeMap<String, u64>) -> String {
    let base = match w.tipo.as_str() {
        // SG-132: el resumen de cuenta (CU/sesiones) es de la cuenta, no de cada worker: solo
        // colab-1 lo muestra; el resto nombra su sesion y remite a `colab status`.
        "colab" if w.id == "colab-1" => cache.get(&w.id).or_else(|| cache.get("colab-1"))
            .map(|(ep, s)| format!("{s}{}", sufijo_edad(*ep)))
            .unwrap_or_else(|| "sin cache (`sentinela ruta --vivo`)".to_owned()),
        "colab" => format!("sesion {} (saldo de cuenta en colab-1)", w.maquina),
        "freestyle" => {
            let mins = seg_30d.get(&w.id).copied().unwrap_or(0) / 60;
            let snap = dias_snapshot().map(|d| format!(", snap {d}d")).unwrap_or_default();
            format!("~{mins}m/{:.0}h mes{snap} (sin API saldo)", TOPE_FREESTYLE_H)
        }
        "instabox" => {
            let mins = seg_30d.get(&w.id).copied().unwrap_or(0) / 60;
            let est = cache.get(&w.id).map(|(_, s)| s.as_str()).unwrap_or("free, sin API saldo");
            format!("{est}, ~{mins}m mes")
        }
        _ => cache.get(&w.id).map(|(_, s)| s.clone()).unwrap_or_else(|| "ok".to_owned()),
    };
    let estado = etiqueta_disponibilidad(&w.id);
    if estado == "disponible" { base } else { format!("{base} [{estado}]") }
}

/// SG-33: `aviso Nf` solo si hubo fallos sin pausa; una pausa vencida ya no deja aviso.
pub fn etiqueta_disponibilidad(id: &str) -> String {
    let (fallos, hasta) = estado_worker(id);
    etiqueta_de_estado(fallos, hasta, ahora_ep())
}

fn etiqueta_de_estado(fallos: u64, hasta: u64, ahora: u64) -> String {
    if hasta > ahora { return format!("cooldown {}m", (hasta - ahora).div_ceil(60)); }
    if fallos > 0 && hasta == 0 { format!("aviso {fallos}f") } else { "disponible".to_owned() }
}

fn sufijo_edad(ep: u64) -> String {
    let min = ahora_ep().saturating_sub(ep) / 60;
    if min < 15 { String::new() } else if min < 120 { format!(" (hace {min}m)") } else { format!(" (hace {}h)", min / 60) }
}

fn dias_snapshot() -> Option<i64> {
    let txt = std::fs::read_to_string(dir_estado().join("freestyle-snapshot.fecha")).ok()?;
    let mut p = txt.trim().split('-');
    let dia = crate::diagnostico::parsear_fecha(p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?)?;
    Some(30 - (crate::diagnostico::dias_hoy() - dia))
}

/// Variante tolerante para `sentinela uso --motores`.
pub fn linea_pool_desde_config() -> String {
    let Ok(ajustes) = crate::config::ajustes() else { return String::new() };
    let Ok(taller) = crate::taller::leer(&ajustes) else { return String::new() };
    linea_pool(&taller)
}

/// 1 línea compacta leída solo desde caché/estado local (~0 ms) al lanzar `sentinela cargo`.
pub fn linea_pool(taller: &Taller) -> String {
    linea_pool_con_ram(taller, crate::ram::ram_libre_gb())
}

/// Igual que [`linea_pool`], reutilizando la RAM ya medida para evitar lecturas duplicadas.
pub fn linea_pool_con_ram(taller: &Taller, libre: Option<f64>) -> String {
    let cache = leer_cache();
    let seg = consumo_30d_segundos();
    let mut partes = Vec::new();
    let lr = &taller.local_ram;
    if cfg!(windows) && lr.activo {
        let ok = crate::ram::sesion_activa(lr);
        let gb = libre.map(|g| format!("{g:.1}GB")).unwrap_or_else(|| "?".into());
        partes.push(format!("{}({}{gb})", lr.letra, if ok { "" } else { "off/" }));
    }
    partes.push("66(taller)".to_owned());
    let mut lista: Vec<&TrabajadorOverflow> = taller.overflow.trabajadores.iter().collect();
    lista.sort_by_key(|w| (w.tipo == "colab-gpu", w.prioridad));
    // SG-207: los `colab` fuera del tope `max_activas` no entran al enrutado automático.
    let en_tope = super::colab_cli::colab_en_tope(&taller.overflow.trabajadores, taller.overflow.max_activas);
    for w in lista {
        let fuera_tope = w.tipo == "colab" && !en_tope.iter().any(|id| id == &w.id);
        let corta = match w.tipo.as_str() {
            "colab" => cache.get(&w.id).or_else(|| cache.get("colab-1"))
                .map(|(_, s)| { let cu = s.split(" (~").next().unwrap_or("? CU"); match sesiones_activas_resumen(s) { Some(n) => format!("{cu}, cuenta {n} activas"), None => cu.to_owned() } })
                .unwrap_or_else(|| "? CU".to_owned()),
            "freestyle" => {
                let m = seg.get(&w.id).copied().unwrap_or(0) / 60;
                let sn = dias_snapshot().map(|d| format!(", snap {d}d")).unwrap_or_default();
                format!("~{m}m/50h{sn}")
            }
            "instabox" => format!("~{}m/mes", seg.get(&w.id).copied().unwrap_or(0) / 60),
            _ => "ok".to_owned(),
        };
        let corta = if fuera_tope { format!("{corta}, no-auto") } else { corta };
        let disp = if let Some(s) = cooldown_restante_s(&w.id) { format!(", cd {}m", s.div_ceil(60)) } else { String::new() };
        partes.push(format!("{}({corta}{disp})", w.id));
    }
    format!("[pool] orden: {}", partes.join(" -> "))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn parsea_salida_colab_usage() {
        let muestra = "Current balance: 570.61 compute units\nUsage rate: 0.26/hr\nActive assignments: 1 (taller-cpu)\n";
        let s = parsear_colab_usage(muestra);
        assert!(s.as_ref().is_some_and(|v| (v.unidades - 570.61).abs() < 0.01 && v.tasa_hr == "0.26" && v.sesiones == 1));
    }

    #[test]
    fn suma_consumo_mensual_por_motor() {
        let log = "1000\tfreestyle-1\tsentinela\tbuild\tok\t120\t5\t10\t0.0\n2000\tfreestyle-1\tpulso\tcheck\tok\t60\t4\t10\t0.0\n";
        let map = resumir_segundos_30d(log, 0);
        assert_eq!(map.get("freestyle-1"), Some(&180));
        assert!(resumir_segundos_30d(log, 1500).get("freestyle-1") == Some(&60));
    }

    #[test]
    fn sg158_linea_pool_deja_colab_gpu_al_final() {
        let taller = crate::taller::Taller {
            overflow: crate::taller::OverflowCfg {
                activo: true,
                trabajadores: vec![
                    TrabajadorOverflow { id: "colab-gpu".into(), tipo: "colab-gpu".into(), prioridad: 0, ..Default::default() },
                    TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), prioridad: 0, ..Default::default() },
                    TrabajadorOverflow { id: "freestyle-1".into(), tipo: "freestyle".into(), prioridad: 1, ..Default::default() },
                ],
                ..Default::default()
            },
            ..Default::default()
        };
        let linea = super::linea_pool_con_ram(&taller, Some(8.0));
        let pos = |id: &str| linea.find(id).unwrap_or(usize::MAX);
        assert!(pos("colab-1") < pos("freestyle-1"), "{linea}");
        assert!(pos("freestyle-1") < pos("colab-gpu"), "{linea}");
    }

    /// SG-207: los `colab` fuera del tope `max_activas` salen marcados `no-auto` en la línea del pool.
    #[test]
    fn sg207_linea_pool_marca_fuera_de_tope() {
        let mut ws: Vec<TrabajadorOverflow> = (1..=3)
            .map(|i| TrabajadorOverflow { id: format!("colab-{i}"), tipo: "colab".into(), prioridad: i - 1, ..Default::default() })
            .collect();
        ws.push(TrabajadorOverflow { id: "freestyle-1".into(), tipo: "freestyle".into(), prioridad: 9, ..Default::default() });
        let taller = crate::taller::Taller {
            overflow: crate::taller::OverflowCfg { activo: true, max_activas: 2, trabajadores: ws, ..Default::default() },
            ..Default::default()
        };
        let linea = super::linea_pool_con_ram(&taller, Some(8.0));
        let seg = |id: &str| linea.split(" -> ").find(|s| s.starts_with(&format!("{id}("))).unwrap_or("").to_owned();
        assert!(!seg("colab-1").contains("no-auto"), "{linea}");
        assert!(!seg("colab-2").contains("no-auto"), "{linea}");
        assert!(seg("colab-3").contains("no-auto"), "{linea}");
        assert!(!seg("freestyle-1").contains("no-auto"), "{linea}");
    }

    #[test]
    fn sg87_sesiones_activas_del_resumen() {
        assert_eq!(super::sesiones_activas_resumen("564.62 CU (~2169h, 0.26/hr, 1 ses activas)"), Some(1));
        assert_eq!(super::sesiones_activas_resumen("sin sesiones"), None);
    }

    #[test]
    fn sg81_resumen_suspended_detecta_el_estado() {
        assert!(resumen_suspended("pago | suspended | max 480m"));
        assert!(resumen_suspended("SUSPENDED"));
        assert!(!resumen_suspended("free | running | max 480m"));
    }

    #[test]
    fn el_aviso_caducado_deja_de_mostrarse() {
        assert_eq!(etiqueta_de_estado(3, 200, 100), "cooldown 2m");
        assert_eq!(etiqueta_de_estado(3, 100, 200), "disponible");
        assert_eq!(etiqueta_de_estado(2, 0, 200), "aviso 2f");
        assert_eq!(etiqueta_de_estado(0, 0, 200), "disponible");
    }
}
