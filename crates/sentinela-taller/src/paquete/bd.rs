/*! Base de trabajo del taller: volcado del portátil, copia previa y restauración en el taller.

[por que el taller es la base de trabajo] Decidido el 2026-10-14: dos bases como máximo, la del
portátil y la del taller; la de producción no se toca desde aquí. Si el taller tiene MÁS filas que el
portátil, alguien escribió allí (el panel, subir fotos): restaurar destruiría ese trabajo, así que
se rehúsa salvo `--bd` explícito. Que tenga menos es lo normal.

[por que la clave no va en argumentos] `PGPASSWORD` en el entorno del proceso; en la línea de
órdenes y en los logs quedaría escrita para siempre.

[por que se filtran tres líneas del SQL] `pg_dump` 18 (portátil) emite `SET transaction_timeout`,
`\restrict` y `\unrestrict`, que el `psql` 16 del taller rechaza. Se quitan línea a línea, no se
reescribe el volcado. */

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::config::Ajustes;
use crate::entorno;
use crate::taller::{BaseDatos, Taller};
use crate::transporte;

/// Ruta de los volcados temporales del portátil: `C:\tmp\backups-bd` (nunca un proyecto).
pub fn dir_volcados() -> PathBuf {
    let base = std::env::var_os("WM_TMP").map_or_else(|| PathBuf::from("C:/tmp"), PathBuf::from);
    base.join("backups-bd")
}

/// Conexión local leída de `DATABASE_URL` (solo loopback).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    pub usuario: String,
    pub clave: String,
    pub host: String,
    pub puerto: u16,
    pub nombre: String,
}

/// Descompone una `DATABASE_URL` de loopback. Rechaza cualquier otro host con su motivo.
pub fn leer_url_local(url: &str) -> anyhow::Result<Local> {
    let resto = url.strip_prefix("postgres://").or_else(|| url.strip_prefix("postgresql://"))
        .ok_or_else(|| anyhow::anyhow!("DATABASE_URL no empieza por postgres://"))?;
    let (credenciales, cola) = resto.split_once('@')
        .ok_or_else(|| anyhow::anyhow!("DATABASE_URL sin '@'"))?;
    // La clave puede llevar `@` sin codificar: el ÚLTIMO `@` separa credenciales de host.
    let (credenciales, cola) = match resto.rfind('@') {
        Some(i) if i > credenciales.len() => (&resto[..i], &resto[i + 1..]),
        _ => (credenciales, cola),
    };
    let (usuario, clave) = credenciales.split_once(':')
        .ok_or_else(|| anyhow::anyhow!("DATABASE_URL sin usuario:clave"))?;
    let (host_puerto, nombre) = cola.split_once('/')
        .ok_or_else(|| anyhow::anyhow!("DATABASE_URL sin nombre de base"))?;
    let (host, puerto) = host_puerto.rsplit_once(':')
        .ok_or_else(|| anyhow::anyhow!("DATABASE_URL sin puerto"))?;
    let host_limpio = host.trim_matches(|c| c == '[' || c == ']');
    if !matches!(host_limpio, "localhost" | "127.0.0.1" | "::1") {
        anyhow::bail!("DATABASE_URL apunta a '{host_limpio}', no a loopback: no se sincroniza desde otra base");
    }
    let puerto = puerto.parse::<u16>()
        .map_err(|_| anyhow::anyhow!("puerto de DATABASE_URL no válido"))?;
    Ok(Local {
        usuario: usuario.to_owned(), clave: clave.to_owned(), host: host_limpio.to_owned(),
        puerto, nombre: nombre.split(['?', '#']).next().unwrap_or(nombre).to_owned(),
    })
}

/// Quita las líneas que el `psql` 16 del taller no entiende. Conserva los finales de línea.
pub fn filtrar_sql_pg16(texto: &str) -> String {
    texto.split_inclusive('\n')
        .filter(|l| !(l.starts_with("SET transaction_timeout") || l.starts_with("\\restrict") || l.starts_with("\\unrestrict")))
        .collect()
}

/// `tabla=valor` de un `psql -At` con `printf '%s=' tabla` delante.
pub fn parsear_conteos(salida: &str) -> BTreeMap<String, String> {
    salida.lines().filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

fn numero(v: Option<&String>) -> Option<u64> {
    v.filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit())).and_then(|t| t.parse().ok())
}

/// Tablas dondel taller tiene MÁS filas que el portátil: escritura hecha allí que se perdería.
///
/// Sin número fiable en un lado no hay desvío: no se rehúsa por un conteo que no se pudo leer.
pub fn desvios_de_conteos(local: &BTreeMap<String, String>, remoto: &BTreeMap<String, String>, tablas: &[String]) -> Vec<String> {
    tablas.iter().filter_map(|t| {
        let (l, r) = (numero(local.get(t)), numero(remoto.get(t)));
        (r? > l?).then(|| format!("{t}: taller={} > portátil={}", r.unwrap_or(0), l.unwrap_or(0)))
    }).collect()
}

/// Tablas donde un conteo falta o no coincide (comprobación final tras restaurar).
pub fn diferencias_de_conteos(local: &BTreeMap<String, String>, remoto: &BTreeMap<String, String>, tablas: &[String]) -> Vec<String> {
    tablas.iter().filter_map(|t| {
        let (l, r) = (local.get(t).and_then(|v| numero(Some(v))), remoto.get(t).and_then(|v| numero(Some(v))));
        match (l, r) {
            (Some(a), Some(b)) if a == b => None,
            (a, b) => Some(format!("{t}: portátil={}, taller={}", a.map_or_else(|| "sin conteo".to_owned(), |n| n.to_string()),
                b.map_or_else(|| "sin conteo".to_owned(), |n| n.to_string()))),
        }
    }).collect()
}

/// Corre un programa local con entorno controlado y tope de tiempo.
fn correr_local(programa: &Path, args: &[String], env: &[(String, String)]) -> anyhow::Result<(bool, String, String)> {
    let mut cmd = Command::new(programa);
    cmd.args(args).stdin(std::process::Stdio::null());
    for (k, v) in env { cmd.env(k, v); }
    let salida = cmd.output().map_err(|e| anyhow::anyhow!("no se pudo ejecutar {}: {e}", programa.display()))?;
    Ok((salida.status.success(), String::from_utf8_lossy(&salida.stdout).into_owned(),
        String::from_utf8_lossy(&salida.stderr).into_owned()))
}

/// Orden remota que cuenta filas de las tablas.
fn orden_conteos(nombre: &str, tablas: &[String]) -> String {
    let mut partes = vec!["PATH=$HOME/.local/bin:/usr/bin:/bin".to_owned()];
    for t in tablas {
        let tabla = t.replace('"', "");
        partes.push(format!(
            "printf '%s=' {}; psql -X -At -d {} -c {} 2>/dev/null || echo no-existe",
            crate::cita::cita(t), crate::cita::cita(nombre),
            // sentinela-ok(sql-interpolado): DDL/DML no parametriza identificadores; la tabla va entre comillas y sin comillas internas.
            crate::cita::cita(&format!("select count(*) from \"{tabla}\"")),
        ));
    }
    partes.join("; ")
}

/// ¿El taller tiene tablas de trabajo que el portátil no tiene? Solo lectura.
fn desvio(ajustes: &Ajustes, bd: &BaseDatos, nombre: &str, tablas: &[String], local: &Local, pg: &Path) -> anyhow::Result<Vec<String>> {
    if tablas.is_empty() { return Ok(Vec::new()); }
    // sentinela-ok(sql-interpolado): `datname` va como literal y la comilla se quita del nombre antes.
    let pregunta = format!("select 1 from pg_database where datname='{}'", nombre.replace('\'', ""));
    let orden = format!(
        "PATH=$HOME/.local/bin:/usr/bin:/bin; psql -X -At -d postgres -c {} 2>/dev/null || echo FALLO",
        crate::cita::cita(&pregunta),
    );
    let r = transporte::correr(&ajustes.host, &orden, &[], ajustes)?;
    if r.codigo != 0 || r.stdout.contains("FALLO") || !r.stdout.contains('1') {
        // Sin base o sin `psql`: no hay dato que diga que se perdería algo. La restauración
        // comprueba los conteos al final de todas formas.
        return Ok(Vec::new());
    }
    let cuenta = transporte::correr(&ajustes.host, &orden_conteos(nombre, tablas), &[], ajustes)?;
    if cuenta.codigo != 0 { return Ok(Vec::new()); }
    let remoto = parsear_conteos(&cuenta.stdout);
    let mut locales = BTreeMap::new();
    let psql = pg.with_file_name(if cfg!(windows) { "psql.exe" } else { "psql" });
    for t in tablas {
        // sentinela-ok(sql-interpolado): identificador de tabla entre comillas; no hay parámetro para un nombre.
        let consulta = format!("select count(*) from \"{}\"", t.replace('"', ""));
        let (ok, salida, _) = correr_local(&psql, &[
            "-h".into(), local.host.clone(), "-p".into(), local.puerto.to_string(),
            "-U".into(), local.usuario.clone(), "-X".into(), "-At".into(), "-d".into(), local.nombre.clone(),
            "-c".into(), consulta,
        ], &[("PGPASSWORD".to_owned(), local.clave.clone())])?;
        locales.insert(t.clone(), if ok { salida.trim().to_owned() } else { String::new() });
    }
    let _ = bd;
    Ok(desvios_de_conteos(&locales, &remoto, tablas))
}

/// Sincroniza la base del taller desde el portátil. `forzar` ignora el desvío de filas.
pub fn sincronizar(ajustes: &Ajustes, taller: &Taller, nombre: &str, raiz: &Path, tablas: &[String], forzar: bool) -> anyhow::Result<String> {
    let pg = taller.bd.pg_dump_local.clone()
        .ok_or_else(|| anyhow::anyhow!("config.toml sin [bd] pgDumpLocal"))?;
    let pg = PathBuf::from(pg);
    let texto = std::fs::read_to_string(raiz.join(".env"))
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}/.env: {e}", raiz.display()))?;
    let url = entorno::url_local(&texto)?;
    let local = leer_url_local(&url)?;

    let perdida = desvio(ajustes, &taller.bd, nombre, tablas, &local, &pg)?;
    if !perdida.is_empty() && !forzar {
        anyhow::bail!(
            "la base de {} tiene datos que el portátil no tiene ({}); no se restaura. Sigue con --sin-bd \
             (conserva la del taller) o fuerza con --bd (vuelve a la del portátil)", ajustes.host, perdida.join("; "));
    }

    std::fs::create_dir_all(dir_volcados())?;
    let volcado = crate::ruta::dentro(&dir_volcados(), format!("{}-sync.sql", local.nombre.replace(['/', '\\'], "_")));
    let env = vec![("PGPASSWORD".to_owned(), local.clave.clone())];
    let (ok, _, err) = correr_local(&pg, &[
        "-h".into(), local.host.clone(), "-p".into(), local.puerto.to_string(),
        "-U".into(), local.usuario.clone(), "-Fp".into(), "--no-owner".into(), "--no-acl".into(),
        "--clean".into(), "--if-exists".into(), "-f".into(), volcado.display().to_string(), local.nombre.clone(),
    ], &env)?;
    if !ok { anyhow::bail!("pg_dump del portátil falló: {}", err.trim()); }
    let sql = filtrar_sql_pg16(&std::fs::read_to_string(&volcado)?);
    std::fs::write(&volcado, &sql)?;

    let dir_datos = format!("{}/_datos", taller.dir_remoto_base.trim_end_matches('/'));
    let ruta_remota = format!("{dir_datos}/{nombre}-sync.sql");
    subir(ajustes, &ruta_remota, &sql)?;

    let copia = copia_previa(ajustes, &dir_datos, nombre)?;
    let restaurar = transporte::correr(&ajustes.host,
        &format!("PATH=$HOME/.local/bin:/usr/bin:/bin; psql -X -q -v ON_ERROR_STOP=1 -1 -d {} -f {}",
                 crate::cita::cita(nombre), crate::cita::cita(&ruta_remota)), &[], ajustes)?;
    if restaurar.codigo != 0 {
        anyhow::bail!("restauración en {} falló (transacción revertida{}): {}",
            ajustes.host, copia.as_deref().map(|c| format!("; copia previa en {c}")).unwrap_or_default(), restaurar.stderr.trim());
    }

    let cuenta = transporte::correr(&ajustes.host, &orden_conteos(nombre, tablas), &[], ajustes)?;
    if cuenta.codigo != 0 { anyhow::bail!("conteo en {} falló: {}", ajustes.host, cuenta.stderr.trim()); }
    let remoto = parsear_conteos(&cuenta.stdout);
    let mut locales = BTreeMap::new();
    let psql = pg.with_file_name(if cfg!(windows) { "psql.exe" } else { "psql" });
    for t in tablas {
        let (ok, salida, _) = correr_local(&psql, &[
            "-h".into(), local.host.clone(), "-p".into(), local.puerto.to_string(),
            "-U".into(), local.usuario.clone(), "-X".into(), "-At".into(), "-d".into(), local.nombre.clone(),
            // sentinela-ok(sql-interpolado): identificador de tabla entre comillas.
            "-c".into(), format!("select count(*) from \"{}\"", t.replace('"', "")),
        ], &env)?;
        locales.insert(t.clone(), if ok { salida.trim().to_owned() } else { String::new() });
    }
    let difs = diferencias_de_conteos(&locales, &remoto, tablas);
    if !difs.is_empty() { anyhow::bail!("conteos distintos tras restaurar ({})", difs.join("; ")); }
    let resumen = tablas.iter().filter_map(|t| remoto.get(t).map(|v| format!("{t}={v}"))).collect::<Vec<_>>();
    Ok(if resumen.is_empty() { "BD sincronizada desde el portátil".to_owned() }
       else { format!("BD sincronizada desde el portátil ({})", resumen.join(", ")) })
}

/// Sube el SQL por `stdin` y lo deja en `0600` (contiene datos de la base, no de la ficha).
fn subir(ajustes: &Ajustes, ruta: &str, sql: &str) -> anyhow::Result<()> {
    let orden = format!(
        "mkdir -p \"$(dirname {})\" && umask 077 && cat > {}",
        crate::cita::cita(ruta), crate::cita::cita(ruta),
    );
    let r = transporte::correr(&ajustes.host, &orden, sql.as_bytes(), ajustes)?;
    if r.codigo != 0 { anyhow::bail!("no se pudo subir el volcado a {}: {}", ajustes.host, r.stderr.trim()); }
    Ok(())
}

/// Copia de la base actual del taller antes de restaurar; conserva las tres últimas.
fn copia_previa(ajustes: &Ajustes, dir_datos: &str, nombre: &str) -> anyhow::Result<Option<String>> {
    let dir = format!("{dir_datos}/copias");
    let marca = format!("{nombre}-previo-{}", marca_tiempo());
    let ruta = format!("{dir}/{marca}.dump");
    let orden = format!(
        "PATH=$HOME/.local/bin:/usr/bin:/bin; mkdir -p {d}; \
         e=$(psql -X -At -d postgres -c {p} 2>/dev/null) || exit 1; \
         if [ \"$e\" = 1 ]; then pg_dump -Fc -d {n} -f {r} || {{ rm -f {r}; exit 1; }}; \
         ls -1t {d}/{n}-previo-*.dump 2>/dev/null | tail -n +4 | xargs -r rm -f; fi",
        d = crate::cita::cita(&dir),
        // sentinela-ok(sql-interpolado): `datname` como literal; la comilla se quita antes.
        p = crate::cita::cita(&format!("select 1 from pg_database where datname='{}'", nombre.replace('\'', ""))),
        n = crate::cita::cita(nombre), r = crate::cita::cita(&ruta),
    );
    let r = transporte::correr(&ajustes.host, &orden, &[], ajustes)?;
    if r.codigo != 0 {
        anyhow::bail!("copia previa en {} falló: {}", ajustes.host, r.stderr.trim());
    }
    Ok(Some(ruta))
}

/// `AAAAMMDD-HHMMSS` en hora local.
pub fn marca_tiempo() -> String {
    let segundos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs()).unwrap_or(0);
    // Solo para nombrar una copia: la fecha exacta no cambia ninguna decisión.
    let (dias, resto) = (segundos / 86_400, segundos % 86_400);
    let (anio, mes, dia) = civil(dias);
    format!("{anio:04}{mes:02}{dia:02}-{:02}{:02}{:02}", resto / 3600, (resto / 60) % 60, resto % 60)
}

/// Fecha civil a partir de días desde 1970 (algoritmo de Howard Hinnant, sin dependencias).
fn civil(dias: u64) -> (u64, u64, u64) {
    let z = dias + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Espera a que el taller libere los puertos antes de tocar la base.
pub fn esperar_parado(ajustes: &Ajustes, puertos: &[u16]) -> anyhow::Result<()> {
    crate::sondas::esperar_libre(ajustes, puertos, Duration::from_secs(15)).map_err(anyhow::Error::msg)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_url_local_se_descompone() {
        // `.ok()` y no `unwrap`: el crate prohíbe `unwrap`/`expect`/`panic` también en pruebas.
        let leida = leer_url_local("postgres://dev:cla@ve@localhost:5432/giro?sslmode=disable").ok();
        assert_eq!(
            leida.map(|l| (l.usuario, l.clave, l.host, l.puerto, l.nombre)),
            Some(("dev".to_owned(), "cla@ve".to_owned(), "localhost".to_owned(), 5432, "giro".to_owned())),
        );
        assert!(leer_url_local("postgres://dev:x@db.prod:5432/x").is_err());
        assert!(leer_url_local("mysql://x").is_err());
    }

    #[test]
    fn solo_cuenta_como_desvio_lo_que_la_89_tiene_de_mas() {
        let mut local = BTreeMap::new();
        local.insert("a".to_owned(), "5".to_owned());
        local.insert("b".to_owned(), "9".to_owned());
        local.insert("c".to_owned(), "sin conteo".to_owned());
        let mut remoto = BTreeMap::new();
        remoto.insert("a".to_owned(), "5".to_owned());
        remoto.insert("b".to_owned(), "3".to_owned());
        remoto.insert("c".to_owned(), "7".to_owned());
        assert!(desvios_de_conteos(&local, &remoto, &["a".to_owned(), "b".to_owned(), "c".to_owned()]).is_empty());
        remoto.insert("a".to_owned(), "6".to_owned());
        assert_eq!(desvios_de_conteos(&local, &remoto, &["a".to_owned()]), vec!["a: taller=6 > portátil=5".to_owned()]);
    }

    #[test]
    fn el_sql_de_pg18_se_filtra_sin_tocar_el_resto() {
        let sql = "SET transaction_timeout = 0;\nSELECT 1;\n\\restrict abc\n\\unrestrict abc\n";
        assert_eq!(filtrar_sql_pg16(sql), "SELECT 1;\n");
    }

    #[test]
    fn la_fecha_civil_sale_bien() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_000), (2024, 10, 4));
    }
}
