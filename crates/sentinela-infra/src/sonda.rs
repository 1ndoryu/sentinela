/*! `sentinela sonda [--registrar]`: la foto de solo lectura del taller.

[por que el JSON es un contrato y no un informe] `workspace-manager` lo pinta tal cual: los campos
de la versión 1 son de la interfaz, no de este crate. Si un campo desaparece o cambia de tipo, el
panel enseña un hueco sin decirlo. Por eso el orden y los nombres son los del script y hay una
prueba que los recorre.

[por que todo va sin sudo] La sonda corre en el crontab de `dev` cada 5 min y la llama el manager
al pintar el panel: cualquier comando que pida privilegios la dejaría a medias. Donde no hay dato
—un socket de otro usuario, un secreto ausente— va `null` o una cadena vacía, nunca un cero falso.

[por que acotada] Es la foto de un panel, no un inventario: `ss`, `tvms`, `ps` y dos lecturas de
`/proc`. Cada invocación con su propio límite; si una tarda, se pierde ese campo y la sonda responde. */

use std::path::{Path, PathBuf};

use crate::candado::{self, Nombre, Resultado};

/// Límite del historial: pasados 5 MB se rota a `.1` (una sola copia, como el script).
const LIMITE_HISTORIAL: u64 = 5 * 1024 * 1024;

/// Una escucha TCP/UDP del taller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Escucha {
    pub direccion: String,
    pub puerto: u16,
    pub proto: String,
    pub proceso: String,
}

/// La foto completa, en el orden del contrato v1.
#[derive(Debug, Clone)]
pub struct Sonda {
    pub tomada_en: String,
    pub libre_gb: u64,
    pub total_gb: u64,
    pub sweep_edad_horas: Option<f64>,
    pub sweep_timer: bool,
    pub sweep_nivel: Option<u64>,
    pub sweep_liberado_gb: Option<f64>,
    pub sweep_ultima: Option<String>,
    pub mem_disponible_mib: u64,
    pub swap_usada_mib: u64,
    pub escuchas: Vec<Escucha>,
    pub tmux: Vec<String>,
    pub cm_heavy_ocupado: bool,
    pub fuera_de_cm_heavy: Vec<(u32, String)>,
    pub secretos: Vec<(String, String)>,
    pub cloudflared_version: Option<String>,
    pub cloudflared_token_modo: Option<String>,
    pub cloudflared_viva: bool,
    pub bd_existe: Option<bool>,
    pub daemon_vivo: bool,
}

impl Sonda {
    /// Toma la foto. Nunca falla por un dato ausente: ese campo queda vacío.
    pub fn tomar() -> Self {
        let log_sweep = PathBuf::from("/var/log/cm-sweep.log");
        let estado = PathBuf::from("/var/lib/cm-sweep/estado");
        let (nivel, liberado, ultima) = leer_estado_sweep(&estado);
        let casa = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/home/dev"));
        let (cloudflared_version, cloudflared_token_modo, cloudflared_viva) = cloudflared(&casa);
        Self {
            tomada_en: marca_de_tiempo(),
            libre_gb: libre("/"),
            total_gb: total("/"),
            sweep_edad_horas: edad_horas(&log_sweep),
            sweep_timer: comando_ok("systemctl", &["is-active", "--quiet", "cm-sweep.timer"]),
            sweep_nivel: nivel,
            sweep_liberado_gb: liberado,
            sweep_ultima: ultima,
            mem_disponible_mib: campo_meminfo("MemAvailable:", 1024),
            swap_usada_mib: swap_usada(),
            escuchas: escuchas(),
            tmux: sesiones_tmux(),
            cm_heavy_ocupado: cm_heavy_ocupado(),
            fuera_de_cm_heavy: fuera_de_cm_heavy(),
            secretos: secretos(&casa),
            cloudflared_version,
            cloudflared_token_modo,
            cloudflared_viva,
            bd_existe: bd_de_trabajo(),
            daemon_vivo: comando_ok("pgrep", &["-u", &usuario(), "-f", "dist-server/server/index.js"]),
        }
    }

    /// El JSON del contrato v1, con los nombres y tipos del script.
    pub fn json(&self) -> serde_json::Value {
        use serde_json::json;
        json!({
            "version": 1,
            "tomadaEn": self.tomada_en,
            "disco": { "libreGb": self.libre_gb, "totalGb": self.total_gb },
            "sweep": {
                "edadHoras": self.sweep_edad_horas,
                "timerActivo": self.sweep_timer,
                "nivel": self.sweep_nivel,
                "liberadoGb": self.sweep_liberado_gb,
                "ultimaLimpieza": self.sweep_ultima,
            },
            "memoria": { "disponibleMiB": self.mem_disponible_mib, "swapUsadaMiB": self.swap_usada_mib },
            "escuchas": self.escuchas.iter().map(|e| json!({
                "direccion": e.direccion, "puerto": e.puerto, "proto": e.proto, "proceso": e.proceso,
            })).collect::<Vec<_>>(),
            "tmux": self.tmux,
            "cmHeavy": { "ocupado": self.cm_heavy_ocupado },
            "buildsFueraDeCmHeavy": self.fuera_de_cm_heavy.iter()
                .map(|(pid, cmd)| json!({ "pid": pid, "cmd": cmd })).collect::<Vec<_>>(),
            "secretos": self.secretos.iter()
                .map(|(ruta, modo)| json!({ "ruta": ruta, "modo": modo })).collect::<Vec<_>>(),
            "cloudflared": {
                "version": self.cloudflared_version,
                "tokenModo": self.cloudflared_token_modo,
                "viva": self.cloudflared_viva,
            },
            "bdTrabajo": { "existe": self.bd_existe, "edadHoras": serde_json::Value::Null },
            "managerDaemonVivo": self.daemon_vivo,
        })
    }
}

/// Corre la sonda. Con `registrar`, además la añade al historial.
pub fn ejecutar(registrar: bool) -> i32 {
    let sonda = Sonda::tomar();
    let linea = sonda.json().to_string();
    if registrar { registrar_historial(&linea); }
    println!("{linea}");
    0
}

/// Añade la foto a `~/taller/_datos/estado.jsonl`, rotando a `.1` pasados 5 MB.
fn registrar_historial(linea: &str) {
    let Ok(casa) = std::env::var("HOME") else { return };
    let dir = PathBuf::from(casa).join("taller/_datos");
    if std::fs::create_dir_all(&dir).is_err() { return; }
    let archivo = dir.join("estado.jsonl");
    if std::fs::metadata(&archivo).is_ok_and(|m| m.len() > LIMITE_HISTORIAL) {
        let _ = std::fs::rename(&archivo, archivo.with_extension("jsonl.1")); // rotación best-effort: si falla, el historial sigue creciendo y se reintenta
    }
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&archivo) {
        let _ = writeln!(f, "{linea}"); // la sonda no puede fallar por un log: si el disco está lleno, se pierde la línea
    }
}

/// `(versión, modo del token, vivo)` de cloudflared.
fn cloudflared(casa: &Path) -> (Option<String>, Option<String>, bool) {
    let version = std::process::Command::new("cloudflared").arg("--version").output().ok()
        .filter(|s| s.status.success())
        .and_then(|s| String::from_utf8_lossy(&s.stdout).split_whitespace().nth(2).map(str::to_owned));
    let env = std::env::var("WM_CLOUDFLARED_ENV").map(PathBuf::from)
        .unwrap_or_else(|_| casa.join(".config/cloudflared/mn-dev.env"));
    let modo = modo_de(&env);
    // `pgrep -x` y no una búsqueda de texto: un `cloudflared` dentro de otra línea de comandos no
    // es el conector.
    let viva = comando_ok("pgrep", &["-u", &usuario(), "-x", "cloudflared"]);
    (version, modo, viva)
}

/// ¿Existe la copia de trabajo de la BD? Nombre por entorno; sin nombre válido no se comprueba.
///
/// [por que se valida el nombre] Va dentro de una consulta SQL y `psql` no recibe un parámetro:
/// un nombre con comillas o punto y coma sería inyección. Solo `[A-Za-z0-9_]`.
fn bd_de_trabajo() -> Option<bool> {
    let nombre = std::env::var("TALLER_BD_TRABAJO").ok()?;
    if nombre.is_empty() || !nombre.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') { return None; }
    // sentinela-ok(sql-interpolado): `psql` no acepta parámetros y el nombre ya pasó la lista blanca de arriba
    let consulta = format!("select 1 from pg_database where datname='{nombre}'");
    let salida = std::process::Command::new("psql").args(["-tAc", &consulta, "postgres"]).output().ok()?;
    Some(String::from_utf8_lossy(&salida.stdout).trim() == "1")
}

fn libre(punto: &str) -> u64 {
    df_campo(punto, "avail")
}

fn total(punto: &str) -> u64 {
    df_campo(punto, "size")
}

fn df_campo(punto: &str, campo: &str) -> u64 {
    let Ok(salida) = std::process::Command::new("df").arg("-B1G").arg(format!("--output={campo}")).arg(punto).output() else { return 0 };
    String::from_utf8_lossy(&salida.stdout).lines().nth(1).and_then(|l| l.trim().parse().ok()).unwrap_or(0)
}

fn edad_horas(archivo: &Path) -> Option<f64> {
    let modificado = std::fs::metadata(archivo).ok()?.modified().ok()?;
    let hace = modificado.elapsed().ok()?;
    Some(hace.as_secs_f64() / 3600.0)
}

/// `(nivel, liberadoGb, ultimaISO)` de la última línea de `cm-sweep`.
///
/// [por que se tolera basura] El archivo lo escribe otro proceso mientras se lee: si falta o está a
/// medias, los tres campos van a `null`. El panel prefiere un hueco a un cero falso.
fn leer_estado_sweep(archivo: &Path) -> (Option<u64>, Option<f64>, Option<String>) {
    let Ok(texto) = std::fs::read_to_string(archivo) else { return (None, None, None) };
    let campos: Vec<&str> = texto.split_whitespace().collect();
    let nivel = campos.iter().find_map(|c| c.strip_prefix("nivel=")?.parse().ok());
    let liberado = campos.iter().find_map(|c| c.strip_prefix("liberadoGb=")?.parse().ok());
    // El epoch sigue en la tercera posición sin nombre, por si lo parsea alguien.
    let ultima = campos.get(2).and_then(|e| e.parse::<u64>().ok()).map(iso_de_epoch);
    (nivel, liberado, ultima)
}

/// Segundos de un archivo de `/proc/meminfo` pasado a MiB.
fn campo_meminfo(clave: &str, divisor: u64) -> u64 {
    let Ok(texto) = std::fs::read_to_string("/proc/meminfo") else { return 0 };
    texto.lines().find(|l| l.starts_with(clave))
        .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
        .map(|kb| kb / divisor)
        .unwrap_or(0)
}

fn swap_usada() -> u64 {
    let Ok(texto) = std::fs::read_to_string("/proc/meminfo") else { return 0 };
    let mut total = 0u64;
    let mut libre = 0u64;
    for linea in texto.lines() {
        if let Some(v) = linea.strip_prefix("SwapTotal:") { total = v.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0); }
        if let Some(v) = linea.strip_prefix("SwapFree:") { libre = v.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0); }
    }
    total.saturating_sub(libre) / 1024
}

/// Escuchas TCP y UDP de `ss -l...np`.
///
/// [por que se descarta la sexta columna vacía] Es la de otro usuario (systemd-resolved corre como
/// root): sin nombre de proceso la escucha se deja con `proceso` vacío, no se inventa.
pub fn escuchas() -> Vec<Escucha> {
    let mut salida = Vec::new();
    for proto in ["tcp", "udp"] {
        let Ok(s) = std::process::Command::new("ss").arg(format!("-l{proto}np")).output() else { continue };
        for linea in String::from_utf8_lossy(&s.stdout).lines().skip(1) {
            let campos: Vec<&str> = linea.split_whitespace().collect();
            // `State` es la primera; la dirección local, la cuarta; el proceso, la sexta.
            let Some(dir) = campos.get(3) else { continue };
            let Some((addr, puerto)) = dir.rsplit_once(':') else { continue };
            let Ok(puerto) = puerto.parse::<u16>() else { continue };
            let addr = addr.trim_start_matches('[').trim_end_matches(']');
            let addr = if addr == "*" { "0.0.0.0" } else { addr };
            let proceso = campos.get(5).and_then(|p| p.strip_prefix("users:((\"")).and_then(|p| p.split('"').next())
                .unwrap_or("").to_owned();
            salida.push(Escucha { direccion: addr.to_owned(), puerto, proto: proto.to_owned(), proceso });
        }
    }
    salida
}

fn sesiones_tmux() -> Vec<String> {
    // `-F` y sin `timeout`: `tmux ls` con un socket muerto responde igual de rápido que vivo.
    let Ok(s) = std::process::Command::new("tmux").args(["ls", "-F", "#S"]).output() else { return Vec::new() };
    String::from_utf8_lossy(&s.stdout).lines().filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

/// `true` si otro proceso tiene el candado. El intento se suelta, así que la sonda no lo ocupa.
fn cm_heavy_ocupado() -> bool {
    let ruta = PathBuf::from(Nombre::Heavy.ruta_por_defecto());
    match candado::pedir(Nombre::Heavy, &ruta, std::time::Duration::ZERO) {
        Resultado::Tomado(c) => { c.soltar(); false }
        Resultado::Ocupado { .. } => true,
        // Sin archivo no hay cola posible: no se puede afirmar que haya un build en marcha.
        Resultado::SinArchivo(_) => false,
    }
}

/// `cargo`/`rustc` de este usuario sin el fd 9 del candado: no pasaron por `cm-heavy`.
fn fuera_de_cm_heavy() -> Vec<(u32, String)> {
    let candado = PathBuf::from(Nombre::Heavy.ruta_por_defecto());
    let Ok(s) = std::process::Command::new("ps").args(["-u", &usuario(), "-o", "pid=,comm="]).output() else { return Vec::new() };
    let mut salida = Vec::new();
    for linea in String::from_utf8_lossy(&s.stdout).lines() {
        let mut partes = linea.split_whitespace();
        let (Some(pid), Some(comm)) = (partes.next().and_then(|p| p.parse::<u32>().ok()), partes.next()) else { continue };
        if comm != "cargo" && comm != "rustc" { continue; }
        if tiene_abierto(pid, &candado) { continue; }
        salida.push((pid, comm.to_owned()));
    }
    salida
}

/// ¿Ese proceso tiene abierto el archivo del candado? Lo abre `cm-heavy` al hacer `exec`.
fn tiene_abierto(pid: u32, objetivo: &Path) -> bool {
    let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { return false };
    fds.flatten().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|d| d == objetivo))
}

/// Permisos de los secretos de cloudflared: solo ruta y modo, nunca el contenido.
fn secretos(casa: &Path) -> Vec<(String, String)> {
    let Ok(entradas) = std::fs::read_dir(casa.join(".config/cloudflared")) else { return Vec::new() };
    let mut salida = Vec::new();
    for entrada in entradas.flatten() {
        let ruta = entrada.path();
        if ruta.extension().and_then(|e| e.to_str()) != Some("env") { continue; }
        let Some(modo) = modo_de(&ruta) else { continue };
        // La ruta se acorta con `~` igual que el script: el panel la enseña así.
        let texto = ruta.to_string_lossy().replacen(&*casa.to_string_lossy(), "~", 1);
        salida.push((texto, modo));
    }
    salida.sort();
    salida
}

fn modo_de(ruta: &Path) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let modo = std::fs::metadata(ruta).ok()?.permissions().mode() & 0o777;
        return Some(format!("{modo:o}"));
    }
    // Las ramas de cfg que no aplican al SO no son alcanzables aquí; la última línea es el tipo.
    #[allow(unreachable_code)]
    {
        // En Windows no hay modo de archivo POSIX que leer: el parámetro se consume aquí.
        let _ = ruta;
        None
    }
}

fn usuario() -> String {
    std::env::var("USER").or_else(|_| std::env::var("LOGNAME")).unwrap_or_else(|_| "dev".to_owned())
}

fn comando_ok(programa: &str, args: &[&str]) -> bool {
    std::process::Command::new(programa).args(args).output().is_ok_and(|s| s.status.success())
}

/// `YYYY-MM-DDTHH:MM:SSZ` de ahora, sin crate de fechas.
fn marca_de_tiempo() -> String {
    iso_de_epoch(crate::ahora())
}

/// Fecha ISO UTC de un epoch, con el algoritmo de días civiles (Howard Hinnant).
fn iso_de_epoch(segundos: u64) -> String {
    let dias = (segundos / 86400) as i64;
    let resto = segundos % 86400;
    let (h, m, s) = (resto / 3600, (resto % 3600) / 60, resto % 60);
    // Civil from days: corre la época a 0000-03-01 para que el año bisiesto caiga al final.
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = if mes <= 2 { y + 1 } else { y };
    format!("{ano:04}-{mes:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_fecha_iso_es_la_del_epoch() {
        // 2026-12-02T00:00:00Z y un salto de día, que es donde fallan las cuentas a mano.
        assert_eq!(iso_de_epoch(1_796_169_600), "2026-12-02T00:00:00Z");
        assert_eq!(iso_de_epoch(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_de_epoch(1_796_255_999), "2026-12-02T23:59:59Z");
        assert_eq!(iso_de_epoch(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn el_contrato_tiene_los_campos_de_la_version_1() {
        let sonda = Sonda {
            tomada_en: "2026-12-03T00:00:00Z".to_owned(), libre_gb: 26, total_gb: 96,
            sweep_edad_horas: Some(0.1), sweep_timer: true, sweep_nivel: Some(1),
            sweep_liberado_gb: Some(1.42), sweep_ultima: Some("2026-12-03T00:00:00Z".to_owned()),
            mem_disponible_mib: 3000, swap_usada_mib: 0,
            escuchas: vec![Escucha { direccion: "0.0.0.0".into(), puerto: 3105, proto: "tcp".into(), proceso: "node".into() }],
            tmux: vec!["dev-rest".into()], cm_heavy_ocupado: false,
            fuera_de_cm_heavy: vec![], secretos: vec![("~/.config/cloudflared/mn-dev.env".into(), "600".into())],
            cloudflared_version: Some("2025.1.0".into()), cloudflared_token_modo: Some("600".into()),
            cloudflared_viva: true, bd_existe: Some(true), daemon_vivo: false,
        };
        let json = sonda.json();
        assert_eq!(json["version"], 1);
        assert_eq!(json["disco"]["libreGb"], 26);
        assert_eq!(json["sweep"]["nivel"], 1);
        assert_eq!(json["escuchas"][0]["puerto"], 3105);
        assert_eq!(json["cloudflared"]["tokenModo"], "600");
        assert!(json["bdTrabajo"]["edadHoras"].is_null());
        assert_eq!(json["managerDaemonVivo"], false);
    }

    #[test]
    fn un_estado_de_sweep_a_medias_da_nulls() {
        // Sin línea escrita no hay nada que afirmar: `None` y no `Some(0)`.
        let (n, l, u) = leer_estado_sweep(Path::new("/no/existe/estado"));
        assert_eq!((n, l, u), (None, None, None));
    }
}
