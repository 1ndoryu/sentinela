//! Estado local del overflow: ficheros .env por proveedor, log TSV, circuit breaker y slot locks.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use crate::contexto::Contexto;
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

/// Candado de estado del overflow: serializa las escrituras entre procesos (SG-67).
/// El mismo fichero cubre `overflow.log` (append), `overflow-estado.tsv` y `creditos.tsv`
/// (leer-modificar-escribir); las lecturas solas no lo toman.
pub(crate) fn con_candado_estado<R>(f: impl FnOnce() -> R) -> R {
    con_candado_en(&dir_estado(), f)
}

fn con_candado_en<R>(dir: &std::path::Path, f: impl FnOnce() -> R) -> R {
    let _guardia = std::fs::OpenOptions::new().create(true).write(true)
        .truncate(false)
                .open(dir.join("overflow-estado.lock"))
        .ok()
        .and_then(|a| { a.lock().ok()?; Some(a) });
    f()
}

pub(crate) fn epoch() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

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

/// SG-68 REV-06: glibc medida en vivo en la VM de Colab, al final de `overflow.log`.
pub(super) fn registrar_glibc(worker: &str, proyecto: &str, glibc: &str) {

    registrar_linea(&[&epoch().to_string(), worker, proyecto, glibc, "glibc-vm", "0", "0", "0", "0", "0", "0"]);
}

/// SG-87: última glibc de VM registrada en `overflow.log` (filas `glibc-vm`), ya medida en vivo.
pub(crate) fn ultima_glibc_vm() -> Option<(u32, u32)> {
    let texto = std::fs::read_to_string(dir_estado().join("overflow.log")).ok()?;
    glibc_en_lineas(&texto)
}

fn glibc_en_lineas(texto: &str) -> Option<(u32, u32)> {
    texto.lines().rev().find_map(|l| {
        let p: Vec<&str> = l.split('\t').collect();
        if p.len() < 5 || p[4] != "glibc-vm" { return None; }
        let (a, b) = p[3].split_once('.')?;
        Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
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

/// SG-229: fila propia del precompilado frío en `overflow.log` (intento, resultado u omisión con
/// motivo). El campo trabajador es `precompilar` para no pisar el `ultimo:` de los workers en
/// `ruta`; el proyecto va en su columna y el resultado en la quinta.
pub(crate) fn registrar_precompilar(proyecto: &str, resultado: &str, total_s: u64) {
    registrar_precompilar_en(&dir_estado().join("overflow.log"), proyecto, resultado, total_s);
}

fn registrar_precompilar_en(ruta: &std::path::Path, proyecto: &str, resultado: &str, total_s: u64) {
    registrar_linea_en(ruta, &[&epoch().to_string(), "precompilar", proyecto, "precompilar", resultado,
        &total_s.to_string(), "0", "0", "0", "0", "0"]);
}

/// SG-229: última fila `precompilar` del proyecto en `overflow.log` (la muestra `ruta`).
pub(crate) fn ultimo_precompilar(proyecto: &str) -> Option<(u64, String)> {
    let texto = std::fs::read_to_string(dir_estado().join("overflow.log")).ok()?;
    ultimo_precompilar_en_lineas(&texto, proyecto)
}

fn ultimo_precompilar_en_lineas(texto: &str, proyecto: &str) -> Option<(u64, String)> {
    texto.lines().rev().find_map(|l| {
        let p: Vec<&str> = l.split('\t').collect();
        if p.len() >= 5 && p[1] == "precompilar" && p[2] == proyecto { Some((p[0].parse().ok()?, p[4].to_owned())) } else { None }
    })
}

fn registrar_linea(campos: &[&str]) {
    registrar_linea_en(&dir_estado().join("overflow.log"), campos);
}

/// SG-81: un campo del log no puede llevar tabuladores ni saltos (rompería los 11 campos del TSV);
/// el detalle de clase/error va dentro del campo resultado ya saneado.
fn campo_tsv(campo: &str) -> String {
    campo.chars().map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c }).collect()
}

fn registrar_linea_en(ruta: &std::path::Path, campos: &[&str]) {
    use std::io::Write;
    let dir = ruta.parent().unwrap_or_else(|| std::path::Path::new("."));
    con_candado_en(dir, || {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(ruta) {
            let _ = writeln!(f, "{}", campos.iter().map(|c| campo_tsv(c)).collect::<Vec<_>>().join("\t")); // el tsv es telemetria: si no se puede escribir, el despacho sigue sin historial
        }
    });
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
    let ruta = dir_estado().join("overflow-estado.tsv");
    let tmp = ruta.with_extension("tsv.tmp");
    if std::fs::write(&tmp, cuerpo.join("\n")).is_ok() {
        let _ = std::fs::rename(&tmp, &ruta); // renombrado best-effort del estado: si falla, el proximo guardado reescribe el fichero
    }
}

pub(super) fn en_cooldown(id: &str) -> bool {
    cooldown_restante_s(id).is_some()
}

pub(crate) fn cooldown_restante_s(id: &str) -> Option<u64> {
    let (_, hasta) = leer_estado().get(id).copied()?;
    let ahora = epoch();
    (hasta > ahora).then_some(hasta - ahora)
}

/// SG-111: ultima fila de overflow.log de un trabajador (ts, resultado) para causa en ruta.
pub(crate) fn ultimo_resultado(id: &str) -> Option<(u64, String)> {
    let texto = std::fs::read_to_string(dir_estado().join("overflow.log")).ok()?;
    ultimo_resultado_en_lineas(&texto, id)
}

fn ultimo_resultado_en_lineas(texto: &str, id: &str) -> Option<(u64, String)> {
    texto.lines().rev().find_map(|l| {
        let p: Vec<&str> = l.split('\t').collect();
        if p.len() >= 5 && p[1] == id { Some((p[0].parse().ok()?, p[4].to_owned())) } else { None }
    })
}

pub(crate) fn estado_worker(id: &str) -> (u64, u64) {
    leer_estado().get(id).copied().unwrap_or((0, 0))
}

/// SG-33: una pausa vencida reinicia el contador; el éxito lo limpia y la tercera falla seguida
/// abre 2 h de cooldown.
fn transicion(fallos: u64, hasta_prev: u64, ahora: u64, bien: bool, fallos_max: u64, cooldown_s: u64) -> (u64, u64) {
    if bien { return (0, 0); }
    let previos = if hasta_prev > 0 && hasta_prev <= ahora { 0 } else { fallos };
    let f = previos + 1;
    (f, if f >= fallos_max { ahora + cooldown_s } else { 0 })
}

pub(super) fn anota_resultado(id: &str, bien: bool, fallos_max: u64, cooldown_s: u64) {
    con_candado_estado(|| {
        let mut mapa = leer_estado();
        let (fallos, hasta) = mapa.get(id).copied().unwrap_or((0, 0));
        mapa.insert(id.to_owned(), transicion(fallos, hasta, epoch(), bien, fallos_max, cooldown_s));
        guardar_estado(&mapa);
    });
}

/// Si el proveedor reporta cuota/créditos agotados, entra directo a pausa de 2 h sin quemar
/// intentos; al expirar la pausa reintenta solo por si ya recargaron créditos.
pub(super) fn anota_cuota_agotada(id: &str, fallos_max: u64, cooldown_s: u64) {
    con_candado_estado(|| {
        let mut mapa = leer_estado();
        mapa.insert(id.to_owned(), (fallos_max, epoch() + cooldown_s));
        guardar_estado(&mapa);
    });
}

pub(super) struct Slot { _archivo: std::fs::File, dueno_ruta: PathBuf }
impl Slot {
    /// SG-110: al tomar el slot se deja sidecar con el dueno (pid/proyecto/cmd/inicio)
    /// para que `overflow.log`, `ruta` y el aviso de salto lo muestren. El flock del
    /// sistema ya libera el slot si el proceso muere; el sidecar se borra en el Drop.
    pub(super) fn tomar_con_dueno(id: &str, proyecto: &str, cmd: &str) -> Option<Slot> {
        let ruta = dir_estado().join(sanitiza_segmento(&format!("overflow-{id}.lock")));
        let archivo = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(ruta).ok()?;
        archivo.try_lock().ok()?;
        let dueno_ruta = dir_estado().join(sanitiza_segmento(&format!("overflow-{id}.lock.owner")));
        let _ = std::fs::write(&dueno_ruta, formatear_dueno(std::process::id(), proyecto, cmd, epoch())); // sidecar de dueno best-effort: sin el, el slot queda como sin-dueno legible
        Some(Slot { _archivo: archivo, dueno_ruta })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.dueno_ruta); // al soltar el slot el sidecar ya no importa: si queda, su pid muerto lo invalida solo
    }
}

/// SG-110: dueno registrado de un slot del pool (sidecar `<lock>.owner`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DuenoSlot { pub pid: u32, pub proyecto: String, pub cmd: String, pub inicio: u64 }

impl DuenoSlot {
    pub(crate) fn resumen(&self, ahora: u64) -> String {
        let cmd_corto: String = self.cmd.chars().take(40).collect();
        format!("pid={} proy={} hace {}s cmd={}", self.pid, self.proyecto, ahora.saturating_sub(self.inicio), cmd_corto)
    }
}

pub(crate) fn formatear_dueno(pid: u32, proyecto: &str, cmd: &str, inicio: u64) -> String {
    let limpia = |s: &str| s.chars().filter(|c| *c != '\t' && *c != '\n' && *c != '\r').collect::<String>();
    format!("{pid}\t{}\t{}\t{inicio}", limpia(proyecto), limpia(cmd))
}

pub(crate) fn parsear_dueno(texto: &str) -> Option<DuenoSlot> {
    let mut it = texto.trim().splitn(4, '\t');
    Some(DuenoSlot { pid: it.next()?.parse().ok()?, proyecto: it.next()?.to_owned(), cmd: it.next()?.to_owned(), inicio: it.next()?.parse().ok()? })
}

pub(crate) fn leer_dueno_slot(id: &str) -> Option<DuenoSlot> {
    let ruta = dir_estado().join(sanitiza_segmento(&format!("overflow-{id}.lock.owner")));
    parsear_dueno(&std::fs::read_to_string(ruta).ok()?)
}

/// SG-110: dueno vivo del slot; si el pid murio, el sidecar es historico y no se muestra.
pub(crate) fn dueno_slot_vivo(id: &str) -> Option<DuenoSlot> {
    let d = leer_dueno_slot(id)?;
    if pid_vivo(d.pid) { Some(d) } else { None }
}

fn pid_vivo(pid: u32) -> bool {
    if cfg!(windows) {
        std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
    } else {
        std::path::Path::new(&format!("/proc/{pid}")).exists()
    }
}

/// Segmento de nombre de fichero seguro: fuera [A-Za-z0-9._-] pasa a `-`, y `..` se neutraliza.
pub(super) fn sanitiza_segmento(s: &str) -> String {
    let limpia: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' }).collect();
    limpia.replace("..", "-")
}

pub(crate) fn debe_reintentar_pool(transcurrido_s: u64, bound_s: u64) -> bool {
    bound_s > 0 && transcurrido_s < bound_s
}

/// SG-108/SG-109: una linea con los motivos de salto del ultimo despacho, para el aviso final.
pub(crate) fn resumen_saltados(saltados: &[String]) -> String {
    if saltados.is_empty() { "sin detalle".to_owned() } else { saltados.join("; ") }
}

/// SG-109: titular de cm-heavy en la 66 (PID/proyecto/cmd/tiempo) para nombrarlo al agotar el pool.
pub(crate) fn titular_cm_heavy(ctx: &Contexto) -> String {
    match crate::transporte::correr(&ctx.ajustes.host, "~/.local/bin/sentinela cola 2>/dev/null", &[], &ctx.ajustes) {
        Ok(s) => titular_de(&s.stdout).unwrap_or_else(|| "sin titular legible".to_owned()),
        Err(_) => "cola no consultable".to_owned(),
    }
}

pub(super) fn titular_de(texto: &str) -> Option<String> {
    texto.lines().find_map(|l| l.trim().strip_prefix("titular:").map(|t| t.trim().to_owned()))
}

/// SG-229: corre `f` con `SENTINELA_CONFIG` en `dir` (así `dir_estado()` es `dir`) y lo restaura.
/// Las variables de entorno son del proceso: el candado serializa las pruebas que lo usan.
#[cfg(test)]
pub(crate) fn con_config_en<T>(dir: &std::path::Path, f: impl FnOnce() -> T) -> T {
    static CANDADO: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guardia = match CANDADO.lock() { Ok(g) => g, Err(p) => p.into_inner() };
    let anterior = std::env::var_os("SENTINELA_CONFIG");
    std::env::set_var("SENTINELA_CONFIG", dir.join("config.toml"));
    let r = f();
    match anterior {
        Some(v) => std::env::set_var("SENTINELA_CONFIG", v),
        None => std::env::remove_var("SENTINELA_CONFIG"),
    }
    r
}

#[cfg(test)]
mod pruebas {
    use super::{registrar_linea_en, transicion, ultimo_en_lineas};

    #[test]
    fn sin_ssh_literal_en_el_workspace() {
        let raiz = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join("crates");
        let aguja = concat!("Command::new(\"", "ssh\")");
        fn recorrer(dir: &std::path::Path, aguja: &str, hallados: &mut Vec<String>) {
            let Ok(leidas) = std::fs::read_dir(dir) else { return };
            for entrada in leidas.flatten() {
                let ruta = entrada.path();
                if ruta.is_dir() { recorrer(&ruta, aguja, hallados); }
                else { revisar_fichero(&ruta, aguja, hallados); }
            }
        }
        fn revisar_fichero(ruta: &std::path::Path, aguja: &str, hallados: &mut Vec<String>) {
            if !ruta.extension().is_some_and(|x| x == "rs") { return; }
            let Ok(texto) = std::fs::read_to_string(ruta) else { return };
            if texto.contains(aguja) { hallados.push(ruta.display().to_string()); }
        }
        let mut hallados = Vec::new();
        recorrer(&raiz, aguja, &mut hallados);
        assert!(hallados.is_empty(), "queda ssh literal en: {hallados:?}");
    }

    #[test]
    fn sg110_dueno_slot_formato_y_resumen() {
        use super::{formatear_dueno, parsear_dueno, DuenoSlot};
        let texto = formatear_dueno(4242, "replica-sonido", "cargo test x", 1_000);
        assert_eq!(parsear_dueno(&texto), Some(DuenoSlot { pid: 4242, proyecto: "replica-sonido".into(), cmd: "cargo test x".into(), inicio: 1_000 }));
        assert_eq!(parsear_dueno("basura"), None);
        assert_eq!(parsear_dueno("12\tsolo"), None);
        let d = DuenoSlot { pid: 7, proyecto: "p".into(), cmd: "cargo check".into(), inicio: 100 };
        assert_eq!(d.resumen(160), "pid=7 proy=p hace 60s cmd=cargo check");
        assert_eq!(d.resumen(50), "pid=7 proy=p hace 0s cmd=cargo check");
        assert!(!formatear_dueno(1, "a\tb", "c\nd", 0).contains("a\tb"));
    }

    #[test]
    fn sg111_ultimo_resultado_lee_la_fila_del_trabajador() {
        use super::ultimo_resultado_en_lineas;
        let texto = "100\tcolab-1\tp\tcargo check\tcodigo\t3\t0\t0\t0\t0\t0\n101\tfreestyle-1\tp\tcargo test x\tinfra:freestyle no llego\t150\t0\t0\t0\t0\t0\n102\tcolab-1\tp\tcargo check\tejecutado\t4\t0\t0\t0\t0\t0";
        assert_eq!(ultimo_resultado_en_lineas(texto, "freestyle-1"), Some((101, "infra:freestyle no llego".to_owned())));
        assert_eq!(ultimo_resultado_en_lineas(texto, "colab-1"), Some((102, "ejecutado".to_owned())));
        assert_eq!(ultimo_resultado_en_lineas(texto, "instabox-1"), None);
    }

    #[test]
    fn registrar_linea_concurrente_no_pierde_ni_mezcla() {
        let dir = crate::ruta::dentro(&std::env::temp_dir(), format!("sentinela-overflow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir); // limpieza previa del resto de una corrida anterior del mismo pid
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let ruta = dir.join("overflow.log");
        let mut hilos = Vec::new();
        fn escribir_en_hilos(ruta: &std::path::Path, t: u32) {
            for n in 0..40 {
                registrar_linea_en(ruta, &["100", &format!("wkr{t}"), "proy", &format!("cmd{n}"), "ejecutado", "1", "0", "0", "0", "0", "0"]);
            }
        }
        for t in 0..8 {
            let ruta = ruta.clone();
            hilos.push(std::thread::spawn(move || escribir_en_hilos(&ruta, t)));
        }
        for h in hilos { assert!(h.join().is_ok()); }
        let texto = std::fs::read_to_string(&ruta).unwrap_or_default();
        let lineas: Vec<&str> = texto.lines().collect();
        assert_eq!(lineas.len(), 320);
        assert!(lineas.iter().all(|l| l.split('\t').count() == 11 && l.contains("\te")));
        let _ = std::fs::remove_dir_all(&dir); // limpieza del temporal de la prueba (la asercion ya paso arriba)
    }

    #[test]
    fn sg51_ultimo_worker_colab_sale_del_log() {
        let log = "1\tcolab-1\treplica-sonido\tcheck\tcodigo\t9\t0\t0\t0\t0\n2\tcolab-2\treplica-sonido\tbash x.sh\tejecutado\t9\t0\t0\t0\t0\n3\tcolab-1\totro\ttest\tcodigo\t9\t0\t0\t0\t0\n4\tcolab-1\treplica-sonido\ttest\tsaltado-ocupado\t0\t0\t0\t0\t0\n";
        assert_eq!(ultimo_en_lineas(log, "replica-sonido").as_deref(), Some("colab-2"));
        assert_eq!(ultimo_en_lineas(log, "nadie"), None);
    }

    #[test]
    fn la_pausa_vencida_reinicia_el_contador_y_el_exito_limpia() {
        assert_eq!(transicion(3, 100, 100, false, 3, 7200), (1, 0));
        assert_eq!(transicion(3, 100, 101, false, 3, 7200), (1, 0));
        assert_eq!(transicion(2, 0, 500, false, 3, 7200), (3, 7700));
        assert_eq!(transicion(2, 0, 500, true, 3, 7200), (0, 0));
        assert_eq!(transicion(3, 900, 800, false, 3, 7200), (4, 800 + 7200));
    }
    #[test]
    fn sg81_campo_tsv_sin_tabuladores_ni_saltos() {
        assert_eq!(super::campo_tsv("infra:fallo\tgrave\nsegunda"), "infra:fallo grave segunda");
        assert_eq!(super::campo_tsv("codigo"), "codigo");
    }
    #[test]
    fn sg87_glibc_sale_de_la_ultima_fila_glibc_vm() {
        let log = "1\tcolab-1\tp\tbuild\tcodigo\t9\t0\t0\t0\t0\t0\n2\tcolab-1\tp\t2.38\tglibc-vm\t0\t0\t0\t0\t0\t0\n3\tcolab-1\tp\t2.39\tglibc-vm\t0\t0\t0\t0\t0\t0\n";
        assert_eq!(super::glibc_en_lineas(log), Some((2, 39)));
        assert_eq!(super::glibc_en_lineas("sin glibc"), None);
    }

    #[test]
    fn sg229_precompilar_deja_fila_propia_en_overflow_log() {
        let dir = crate::ruta::dentro(&std::env::temp_dir(), format!("sentinela-precompilar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let texto = super::con_config_en(&dir, || {
            super::registrar_precompilar("replica-sonido", "inicio", 0);
            super::registrar_precompilar("replica-sonido", "ok", 42);
            super::registrar_precompilar("otro", "omitido:sin-candidato", 0);
            std::fs::read_to_string(dir.join("overflow.log")).unwrap_or_default()
        });
        let filas: Vec<Vec<&str>> = texto.lines().map(|l| l.split('\t').collect()).collect();
        assert_eq!(filas.len(), 3, "{texto}");
        assert!(filas.iter().all(|p| p.len() == 11 && p[1] == "precompilar" && p[3] == "precompilar" && p[8] == "0" && p[4] != "ejecutado"), "{texto}");
        assert_eq!((filas[1][2], filas[1][4], filas[1][5]), ("replica-sonido", "ok", "42"));
        let ultimo = super::ultimo_precompilar_en_lineas(&texto, "replica-sonido");
        assert_eq!(ultimo.as_ref().map(|(_, r)| r.as_str()), Some("ok"));
        assert!(ultimo.is_some_and(|(ts, _)| ts > 0), "la fila lleva epoch");
        assert_eq!(super::ultimo_precompilar_en_lineas(&texto, "otro").map(|(_, r)| r), Some("omitido:sin-candidato".to_owned()));
        assert_eq!(super::ultimo_precompilar_en_lineas(&texto, "nadie"), None);
        assert_eq!(super::ultimo_en_lineas(&texto, "replica-sonido"), None, "no cuenta como corrida de worker");
        assert_eq!(super::ultimo_resultado_en_lineas(&texto, "colab-1"), None, "no pisa el ultimo de un worker");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

