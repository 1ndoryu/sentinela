//! Estado local del overflow: ficheros .env por proveedor, log TSV, circuit breaker y slot locks.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use crate::taller::TrabajadorOverflow;

use crate::paquete::cargo::Plan;

pub(crate) fn dir_estado() -> PathBuf {
    crate::config::ruta_config().parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

pub(crate) fn leer_env(tipo: &str) -> BTreeMap<String, String> {
    let nombre = sanitiza_segmento(&format!("overflow-{tipo}.env"));
    let ruta = dir_estado().join(nombre);
    let mut mapa = BTreeMap::new();
    if let Ok(texto) = std::fs::read_to_string(&ruta) {
        for linea in texto.lines() {
            if let Some((k, v)) = linea.split_once('=') { mapa.insert(k.trim().to_owned(), v.trim().to_owned()); }
        }
    }
    mapa
}

fn epoch() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

pub(super) fn registrar(w: &TrabajadorOverflow, plan: &Plan, resultado: &str, t: TelemetriaColab) {
    registrar_linea(&[&epoch().to_string(), &w.id, &plan.id, &plan.args.join(" "), resultado,
        &t.total_s.to_string(), &t.boot_s.to_string(), &t.bytes.to_string(), "0", &t.upload_s.to_string(), &t.cache_s.to_string()]);
}

/// SG-52: tiempos de una corrida Colab (total, boot, subida de src y de cache).
#[derive(Clone, Copy)]
pub(super) struct TelemetriaColab { pub total_s: u64, pub boot_s: u64, pub bytes: u64, pub upload_s: u64, pub cache_s: u64 }
impl TelemetriaColab { pub(super) const fn de(total_s: u64) -> Self { Self { total_s, boot_s: 0, bytes: 0, upload_s: 0, cache_s: 0 } } }

/// SG-51: misma linea que `registrar` pero para `run --colab` (sin `Plan` de cargo).
pub(super) fn registrar_run(w: &TrabajadorOverflow, proyecto: &str, comando: &[String], resultado: &str, t: TelemetriaColab) {
    registrar_linea(&[&epoch().to_string(), &w.id, proyecto, &comando.join(" "), resultado,
        &t.total_s.to_string(), &t.boot_s.to_string(), &t.bytes.to_string(), "0", &t.upload_s.to_string(), &t.cache_s.to_string()]);
}

/// SG-51: ultimo trabajador Colab que ejecuto algo de este proyecto (para afinidad de sesion
/// y su target caliente); `None` si nunca desbordo.
pub(super) fn ultimo_worker_colab_de(proyecto: &str) -> Option<String> {
    let texto = std::fs::read_to_string(dir_estado().join("overflow.log")).ok()?;
    ultimo_en_lineas(&texto, proyecto)
}

fn ultimo_en_lineas(texto: &str, proyecto: &str) -> Option<String> {
    texto.lines().rev().find_map(|l| {
        let p: Vec<&str> = l.split('\t').collect();
        if p.len() >= 5 && p[2] == proyecto && p[1].starts_with("colab") && matches!(p[4], "ejecutado" | "codigo") { Some(p[1].to_owned()) } else { None }
    })
}

pub(super) fn registrar_suelto(plan: &Plan, resultado: &str, total_s: u64) {
    registrar_linea(&[&epoch().to_string(), "-", &plan.id, &plan.args.join(" "), resultado,
        &total_s.to_string(), "0", "0", "1", "0", "0"]);
}

/// SG-57: fila de una corrida que la sonda atómica ejecutó en la 66 (sin pasar por el pool).
pub(super) fn registrar_probe_66(plan: &Plan, resultado: &str, total_s: u64) {
    registrar_linea(&[&epoch().to_string(), "66", &plan.id, &plan.args.join(" "), resultado,
        &total_s.to_string(), "0", "0", "0", "0", "0"]);
}

fn registrar_linea(campos: &[&str]) {
    use std::io::Write;
    let ruta = dir_estado().join("overflow.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&ruta) {
        let _ = writeln!(f, "{}", campos.join("\t"));
    }
}

fn leer_estado() -> BTreeMap<String, (u64, u64)> {
    let mut mapa = BTreeMap::new();
    if let Ok(texto) = std::fs::read_to_string(dir_estado().join("overflow-estado.tsv")) {
        for linea in texto.lines() {
            let p: Vec<&str> = linea.split('\t').collect();
            if p.len() == 3 {
                if let (Ok(f), Ok(c)) = (p[1].parse(), p[2].parse()) { mapa.insert(p[0].to_owned(), (f, c)); }
            }
        }
    }
    mapa
}

fn guardar_estado(mapa: &BTreeMap<String, (u64, u64)>) {
    let cuerpo: Vec<String> = mapa.iter().map(|(id, (f, c))| format!("{id}\t{f}\t{c}")).collect();
    let _ = std::fs::write(dir_estado().join("overflow-estado.tsv"), cuerpo.join("\n"));
}

pub(super) fn en_cooldown(id: &str) -> bool {
    cooldown_restante_s(id).is_some()
}

pub(crate) fn cooldown_restante_s(id: &str) -> Option<u64> {
    let (_, hasta) = leer_estado().get(id).copied()?;
    let ahora = epoch();
    (hasta > ahora).then_some(hasta - ahora)
}

pub(crate) fn estado_worker(id: &str) -> (u64, u64) {
    leer_estado().get(id).copied().unwrap_or((0, 0))
}

/// SG-33: una pausa vencida reinicia el contador; el éxito lo limpia y la tercera falla seguida
/// abre 2 h de cooldown.
fn transicion(fallos: u64, hasta_prev: u64, ahora: u64, bien: bool) -> (u64, u64) {
    if bien { return (0, 0); }
    let previos = if hasta_prev > 0 && hasta_prev <= ahora { 0 } else { fallos };
    let f = previos + 1;
    (f, if f >= 3 { ahora + 7200 } else { 0 })
}

pub(super) fn anota_resultado(id: &str, bien: bool) {
    let mut mapa = leer_estado();
    let (fallos, hasta) = mapa.get(id).copied().unwrap_or((0, 0));
    mapa.insert(id.to_owned(), transicion(fallos, hasta, epoch(), bien));
    guardar_estado(&mapa);
}

/// Si el proveedor reporta cuota/créditos agotados, entra directo a pausa de 2 h sin quemar
/// intentos; al expirar la pausa reintenta solo por si ya recargaron créditos.
pub(super) fn anota_cuota_agotada(id: &str) {
    let mut mapa = leer_estado();
    mapa.insert(id.to_owned(), (3, epoch() + 7200));
    guardar_estado(&mapa);
}

pub(super) struct Slot { _archivo: std::fs::File }
impl Slot {
    pub(super) fn tomar(id: &str) -> Option<Slot> {
        let nombre = sanitiza_segmento(&format!("overflow-{id}.lock"));
        let ruta = dir_estado().join(nombre);
        let archivo = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(ruta).ok()?;
        archivo.try_lock().ok()?;
        Some(Slot { _archivo: archivo })
    }
}

/// Segmento de nombre de fichero seguro: fuera [A-Za-z0-9._-] pasa a `-`, y `..` se neutraliza.
pub(super) fn sanitiza_segmento(s: &str) -> String {
    let limpia: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' }).collect();
    limpia.replace("..", "-")
}

#[cfg(test)]
mod pruebas {
    use super::{transicion, ultimo_en_lineas};

    #[test]
    fn sg51_ultimo_worker_colab_sale_del_log() {
        let log = "1\tcolab-1\treplica-sonido\tcheck\tcodigo\t9\t0\t0\t0\t0\n2\tcolab-2\treplica-sonido\tbash x.sh\tejecutado\t9\t0\t0\t0\t0\n3\tcolab-1\totro\ttest\tcodigo\t9\t0\t0\t0\t0\n4\tcolab-1\treplica-sonido\ttest\tsaltado-ocupado\t0\t0\t0\t0\t0\n";
        assert_eq!(ultimo_en_lineas(log, "replica-sonido").as_deref(), Some("colab-2"));
        assert_eq!(ultimo_en_lineas(log, "nadie"), None);
    }

    #[test]
    fn la_pausa_vencida_reinicia_el_contador_y_el_exito_limpia() {
        assert_eq!(transicion(3, 100, 100, false), (1, 0));
        assert_eq!(transicion(3, 100, 101, false), (1, 0));
        assert_eq!(transicion(2, 0, 500, false), (3, 7700));
        assert_eq!(transicion(2, 0, 500, true), (0, 0));
        assert_eq!(transicion(3, 900, 800, false), (4, 800 + 7200));
    }
}
