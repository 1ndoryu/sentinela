//! Sesion de RAM-disk local en Windows (SG-22/L1): guarda anti-swap, montaje `R:` con ImDisk
//! elevado una vez por sesion (`ram up`) y borrado completo de la unidad al cerrar (`ram down`).
//! Los builds reutilizan la sesion via [`entorno_para`] (sin UAC por compilacion).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::taller::LocalRamCfg;

/// Ejecuta `ram up|down|status` con la `[local_ram]` de la config del usuario.
pub fn ejecutar(accion: &str) -> anyhow::Result<()> {
    let ajustes = crate::config::ajustes()?;
    let taller = crate::taller::leer(&ajustes)?;
    let cfg = &taller.local_ram;
    match accion {
        "up" => montar(cfg),
        "down" => desmontar(cfg),
        "status" => { println!("{}", estado(cfg)); Ok(()) }
        "limpiar" => limpiar(cfg),
        otro => anyhow::bail!("accion ram desconocida: {otro} (up|down|status|limpiar)"),
    }
}

/// RAM fisica libre en GB (sin spawns de pwsh/WMI, usando `sysinfo`).
pub fn ram_libre_gb() -> Option<f64> {
    #[cfg(windows)]
    {
        use sysinfo::{MemoryRefreshKind, RefreshKind, System};
        let sys = System::new_with_specifics(RefreshKind::nothing().with_memory(MemoryRefreshKind::everything()));
        let bytes = sys.available_memory();
        (bytes > 0).then_some(bytes as f64 / 1_073_741_824.0)
    }
    #[cfg(not(windows))]
    { None }
}

/// Guarda `[A-Z]:` (la letra sale de la config y acaba en un script elevado: nada mas pasa).
fn letra_valida(letra: &str) -> anyhow::Result<()> {
    let b = letra.as_bytes();
    if b.len() == 2 && b[0].is_ascii_uppercase() && b[1] == b':' { Ok(()) 
    } else { anyhow::bail!("local_ram.letra debe ser tipo `R:`, no `{letra}`") }
}

fn tamano_valido(gb: u64) -> anyhow::Result<()> {
    if (1..=16).contains(&gb) { Ok(()) } else { anyhow::bail!("local_ram.tamano_gb fuera de rango (1..16): {gb}") }
}

/// La sesion esta activa si `R:\target` existe (lo crea el montaje).
pub fn sesion_activa(cfg: &LocalRamCfg) -> bool {
    Path::new(&format!("{}\\target", cfg.letra)).is_dir()
}

/// Una linea de estado para `ram status` y para L2.
pub fn estado(cfg: &LocalRamCfg) -> String {
    let libre = ram_libre_gb().map(|g| format!("{g:.2}")).unwrap_or_else(|| "?".to_owned());
    if sesion_activa(cfg) {
        let disco = espacio_libre_gb(&cfg.letra)
            .map(|g| format!("{g:.2} GB libres, umbral {:.1} GB", guarda_disco_gb(cfg)))
            .unwrap_or_else(|| "sin medicion".to_owned());
        format!("sesion RAM activa en {} (RAM libre {libre} GB; disco {} {disco})", cfg.letra, cfg.letra)
    } else {
        format!("sesion RAM inactiva (RAM libre {libre} GB; guarda >= {} GB para `ram up`)", cfg.min_libre_gb)
    }
}

/// Guarda de RAM para compilar con la sesion YA montada (L6): los `tamano_gb` reservados en
/// `R:` no deben disparar falsos fallbacks, asi que basta `4 GB` libres para `rustc`
/// (o la guarda de montaje si el usuario puso menos). Montar sigue exigiendo `min_libre_gb`.
pub fn guarda_con_sesion(cfg: &LocalRamCfg) -> f64 {
    (cfg.min_libre_gb as f64).min(4.0)
}

/// Umbral de disco libre en `R:` para podar targets y avisar en `doctor`/`ram status` (SG-30).
/// Nunca baja del minimo duro [`MIN_ESPACIO_R_GB`] para no romper un build en curso.
pub fn guarda_disco_gb(cfg: &LocalRamCfg) -> f64 {
    (cfg.min_disco_gb as f64).max(MIN_ESPACIO_R_GB)
}

/// Jobs de rustc segun RAM libre (L6): nunca los 8 hilos a la vez (swap a pagefile).
pub fn jobs_para(libre: Option<f64>) -> u64 {
    match libre {
        Some(g) if g >= 7.0 => 4,
        Some(g) if g >= 5.0 => 3,
        Some(g) if g >= 4.0 => 2,
        Some(_) => 1,
        None => 2,
    }
}

/// Segmento seguro para el subdirectorio del proyecto en `R:`.
fn segmento_seguro(proyecto: &str) -> String {
    proyecto.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect()
}

/// Variables para compilar dentro de la sesion; consulta la RAM libre para acotar los jobs.
pub fn entorno_para(cfg: &LocalRamCfg, proyecto: &str) -> Vec<(String, String)> {
    entorno_para_con(cfg, proyecto, ram_libre_gb(), None)
}

/// Como [`entorno_para`] con la RAM ya medida y el enlazador rapido ya resuelto (L6).
/// Incremental activo: la sesion `R:` es permanente y reutilizable (en efimeros sigue `0`).
pub fn entorno_para_con(cfg: &LocalRamCfg, proyecto: &str, libre: Option<f64>, lld: Option<&Path>) -> Vec<(String, String)> {
    let seguro = segmento_seguro(proyecto);
    let mut env = vec![
        ("CARGO_TARGET_DIR".to_owned(), format!("{}\\target\\{seguro}", cfg.letra)),
        ("TEMP".to_owned(), format!("{}\\tmp", cfg.letra)),
        ("TMP".to_owned(), format!("{}\\tmp", cfg.letra)),
        ("CARGO_INCREMENTAL".to_owned(), "1".to_owned()),
        ("CARGO_BUILD_JOBS".to_owned(), jobs_para(libre).to_string()),
    ];
    if let Some(p) = lld {
        env.push(("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER".to_owned(), p.to_string_lossy().into_owned()));
    }
    env
}

/// Ruta a `rust-lld.exe` del toolchain MSVC (`~/.rustup` directo primero; fallback `rustc`). Solo Windows.
pub fn lld_link() -> Option<PathBuf> {
    if !cfg!(windows) { return None; }
    if let Some(casa) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let toolchains = PathBuf::from(&casa).join(".rustup").join("toolchains");
        if let Ok(leidas) = std::fs::read_dir(&toolchains) {
            let mut dirs: Vec<PathBuf> = leidas.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs.sort_by_key(|p| {
                let n = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                (!n.starts_with("stable-"), n.to_owned())
            });
            for d in dirs {
                let cand = d.join("lib").join("rustlib").join("x86_64-pc-windows-msvc").join("bin").join("rust-lld.exe");
                if cand.is_file() { return Some(cand); }
            }
        }
    }
    let rustc = std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".cargo").join("bin").join("rustc.exe"))
        .filter(|p| p.is_file()).unwrap_or_else(|| PathBuf::from("rustc"));
    let salida = Command::new(rustc).args(["--print", "sysroot"]).output().ok()?;
    if !salida.status.success() { return None; }
    let sysroot = String::from_utf8_lossy(&salida.stdout).trim().to_owned();
    let candidato = PathBuf::from(sysroot).join("lib").join("rustlib").join("x86_64-pc-windows-msvc").join("bin").join("rust-lld.exe");
    candidato.is_file().then_some(candidato)
}

/// Espacio libre minimo en `R:` para compilar sin quedarse sin disco a mitad (L6).
pub const MIN_ESPACIO_R_GB: f64 = 0.5;

/// Antigüedad minima de un target de otro proyecto para podarlo (SG-30): no toca un proyecto
/// que otra sesión acaba de usar.
const EDAD_MIN_PODA_S: u64 = 3600;

/// Espacio libre de una letra en GB (`sysinfo::Disks` y respaldo `fsutil` para unidades RAM);
/// `None` fuera de Windows o si no monta.
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn espacio_libre_gb(letra: &str) -> Option<f64> {
    #[cfg(windows)]
    {
        use sysinfo::Disks;
        let prefijo = format!("{}\\", letra.trim_end_matches(['\\', '/']).to_ascii_uppercase());
        let discos = Disks::new_with_refreshed_list();
        let por_sysinfo = discos.list().iter().find(|d| {
            d.mount_point().to_string_lossy().to_ascii_uppercase().starts_with(&prefijo)
        }).map(|d| d.available_space() as f64 / 1_073_741_824.0);
        por_sysinfo.or_else(|| espacio_fsutil_gb(letra))
    }
    #[cfg(not(windows))]
    { None }
}

/// Respaldo para unidades que `sysinfo` no lista (ImDisk `R:`): `fsutil volume diskfree`.
#[cfg(windows)]
fn espacio_fsutil_gb(letra: &str) -> Option<f64> {
    let raiz = format!("{}\\", letra.trim_end_matches(['\\', '/']).to_ascii_uppercase());
    let salida = Command::new("fsutil").args(["volume", "diskfree", &raiz]).output().ok()?;
    if !salida.status.success() { return None; }
    parsear_fsutil_gb(&String::from_utf8_lossy(&salida.stdout))
}

/// Primer importe "libres/free" de `fsutil` (es/en), sin la línea de cuota.
#[cfg_attr(not(windows), allow(dead_code))]
fn parsear_fsutil_gb(texto: &str) -> Option<f64> {
    for linea in texto.lines() {
        let Some((etiqueta, resto)) = linea.split_once(':') else { continue; };
        let baja = etiqueta.to_ascii_lowercase();
        let es_libre = (baja.contains("libres") || baja.contains("free"))
            && !baja.contains("cuota") && !baja.contains("quota");
        if !es_libre { continue; }
        let digitos: String = resto.split('(').next().unwrap_or("").chars()
            .filter(|c| c.is_ascii_digit()).collect();
        if let Ok(bytes) = digitos.parse::<u64>() {
            return Some(bytes as f64 / 1_073_741_824.0);
        }
    }
    None
}

/// Preflight de espacio en `R:` (L6/SG-30): poda LRU (`R:\target`) de otros proyectos hasta
/// alcanzar `[local_ram] min_disco_gb` (nunca por debajo de `MIN_ESPACIO_R_GB`). `false` = no cabe
/// ni podando por debajo del minimo duro. Sin medicion disponible no bloquea.
pub fn asegurar_espacio(cfg: &LocalRamCfg, proyecto: &str) -> bool {
    let Some(libre) = espacio_libre_gb(&cfg.letra) else { return true };
    let umbral = guarda_disco_gb(cfg);
    let actual = segmento_seguro(proyecto);
    let base = Path::new(&cfg.letra).join("target");
    if libre < umbral {
        let _ = podar_targets(&base, &actual, umbral, Duration::from_secs(EDAD_MIN_PODA_S), || {
            espacio_libre_gb(&cfg.letra)
        });
    }
    espacio_libre_gb(&cfg.letra).is_none_or(|g| g >= MIN_ESPACIO_R_GB)
}

/// Poda LRU de `base` saltando el proyecto activo y los targets mas recientes que `edad_min`;
/// para al alcanzar `umbral` GB libres.
fn podar_targets(
    base: &Path,
    actual: &str,
    umbral: f64,
    edad_min: Duration,
    mut libre: impl FnMut() -> Option<f64>,
) -> Vec<PathBuf> {
    let ahora = std::time::SystemTime::now();
    let mut viejas: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    if let Ok(leidas) = std::fs::read_dir(base) {
        for e in leidas.flatten() {
            let nombre = e.file_name().to_string_lossy().into_owned();
            if nombre == actual || !e.path().is_dir() { continue; }
            let mtime = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            if !poda_permitida(mtime, ahora, edad_min) { continue; }
            viejas.push((mtime, e.path()));
        }
    }
    viejas.sort_by_key(|(m, _)| *m);
    let mut quitadas = Vec::new();
    for (_, ruta) in viejas {
        if libre().is_some_and(|g| g >= umbral) { break; }
        if std::fs::remove_dir_all(&ruta).is_ok() { quitadas.push(ruta); }
    }
    quitadas
}

/// `true` si `mtime` tiene al menos `edad_min` respecto a `ahora`.
fn poda_permitida(mtime: std::time::SystemTime, ahora: std::time::SystemTime, edad_min: Duration) -> bool {
    ahora.duration_since(mtime).is_ok_and(|edad| edad >= edad_min)
}

/// `sentinela ram limpiar`: poda targets viejos de otros proyectos en `R:` sin tocar el actual.
fn limpiar(cfg: &LocalRamCfg) -> anyhow::Result<()> {
    if !cfg!(windows) { anyhow::bail!("la sesion RAM solo existe en Windows (portatil)"); }
    if !sesion_activa(cfg) { println!("{}", estado(cfg)); return Ok(()); }
    let actual = std::env::current_dir().ok()
        .and_then(|d| d.file_name().map(|n| segmento_seguro(&n.to_string_lossy())))
        .unwrap_or_default();
    let umbral = guarda_disco_gb(cfg);
    let antes = espacio_libre_gb(&cfg.letra);
    let base = Path::new(&cfg.letra).join("target");
    let quitadas = podar_targets(&base, &actual, umbral, Duration::from_secs(EDAD_MIN_PODA_S), || {
        espacio_libre_gb(&cfg.letra)
    });
    let despues = espacio_libre_gb(&cfg.letra);
    let cuantas = quitadas.len();
    let activo = if actual.is_empty() { "-".to_owned() } else { actual.clone() };
    println!("ram limpiar: {cuantas} target(s) de otros proyectos podados en {} (activo: {activo})", cfg.letra);
    if let Some(d) = despues {
        let a = antes.map(|g| format!("{g:.2} GB")).unwrap_or_else(|| "?".to_owned());
        println!("disco {}: {a} -> {d:.2} GB libres (umbral {umbral:.1} GB)", cfg.letra);
    }
    Ok(())
}

/// Monta la sesion: guarda de RAM, script elevado de ImDisk y verificacion posterior.
pub fn montar(cfg: &LocalRamCfg) -> anyhow::Result<()> {
    if !cfg!(windows) { anyhow::bail!("la sesion RAM solo existe en Windows (portatil)"); }
    letra_valida(&cfg.letra)?;
    tamano_valido(cfg.tamano_gb)?;
    if sesion_activa(cfg) { println!("{}", estado(cfg)); return Ok(()); }
    let libre = ram_libre_gb().ok_or_else(|| anyhow::anyhow!("no se pudo leer la RAM libre"))?;
    if libre < cfg.min_libre_gb as f64 {
        anyhow::bail!("RAM libre {libre:.2} GB < guarda de {} GB: sesion RAM no montada (anti-swap)", cfg.min_libre_gb);
    }
    let log_txt = dir_config().join("ram-montar.log").to_string_lossy().into_owned();
    let script = format!(concat!(
        "$ErrorActionPreference='Continue'\n",
        "Start-Transcript -Path '__LOG_MONTAR__' -Force | Out-Null\n",
        "imdisk -a -t vm -s {}G -m \"{}\" -p \"/fs:ntfs /q /y\" 2>&1 | Out-Host\n",
        "Start-Sleep 2\n",
        "if (Test-Path \"{}\") {{ New-Item -ItemType Directory -Force '{}\\target', '{}\\tmp' | Out-Null }}\n",
        "Stop-Transcript | Out-Null\n"),
        cfg.tamano_gb, cfg.letra, cfg.letra, cfg.letra, cfg.letra).replace("__LOG_MONTAR__", &log_txt);
    elevar(&script, "ram-montar.ps1")?;
    for _ in 0..10 {
        if sesion_activa(cfg) { break; }
        std::thread::sleep(Duration::from_millis(500));
    }
    if !sesion_activa(cfg) {
        anyhow::bail!("{} no quedo montado (UAC cancelado, imdisk ausente o fallo de formato; detalle en ram-montar.log del dir de config)", cfg.letra);
    }
    // Crear el target del proyecto actual si se invoca desde un repo: el nombre manda en L2.
    println!("sesion RAM montada en {} ({} GB, RAM libre {:.2} GB)", cfg.letra, cfg.tamano_gb, ram_libre_gb().unwrap_or(0.0));
    Ok(())
}

/// Cierra la sesion: desmonta la letra Y borra la unidad (sin borrarla, retiene la RAM: ver L0).
pub fn desmontar(cfg: &LocalRamCfg) -> anyhow::Result<()> {
    if !cfg!(windows) { anyhow::bail!("la sesion RAM solo existe en Windows (portatil)"); }
    letra_valida(&cfg.letra)?;
    if !sesion_activa(cfg) { println!("{}", estado(cfg)); return Ok(()); }
    let log_txt = dir_config().join("ram-desmontar.log").to_string_lossy().into_owned();
    let script = format!(concat!(
        "$ErrorActionPreference='Continue'\n",
        "Start-Transcript -Path '__LOG_DESMONTAR__' -Force | Out-Null\n",
        "$unidad = $null\n",
        "foreach ($linea in (imdisk -l -m \"{}\" 2>&1)) {{ if ($linea -match 'ImDisk(\\d+)') {{ $unidad = $Matches[1]; break }} }}\n",
        "imdisk -d -m \"{}\" 2>&1 | Out-Host\n",
        "if ($null -ne $unidad) {{ imdisk -D -u $unidad 2>&1 | Out-Host }}\n",
        "Stop-Transcript | Out-Null\n"),
        cfg.letra, cfg.letra).replace("__LOG_DESMONTAR__", &log_txt);
    elevar(&script, "ram-desmontar.ps1")?;
    if sesion_activa(cfg) { anyhow::bail!("{} sigue montado tras `ram down`", cfg.letra); }
    println!("sesion RAM cerrada; RAM libre {:.2} GB", ram_libre_gb().unwrap_or(0.0));
    Ok(())
}

/// Unidad que `imdisk -l` asigna a un listado (primera linea `\Device\ImDisk<n>`). Solo pruebas:
/// el script elevado de `desmontar` hace el mismo parseo en PowerShell.
#[cfg(test)]
fn unidad_de(listado: &str) -> Option<u64> {
    listado.lines().find_map(|l| {
        let i = l.find("ImDisk")?;
        let digitos: String = l[i + 6..].chars().take_while(|c| c.is_ascii_digit()).collect();
        digitos.parse().ok()
    })
}

fn dir_config() -> PathBuf {
    crate::config::ruta_config().parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// Escribe el script en el dir de config y lo lanza elevado (`-Verb RunAs`); el usuario ve el UAC.
fn elevar(contenido: &str, nombre: &str) -> anyhow::Result<()> {
    let base = dir_config().canonicalize().unwrap_or_else(|_| dir_config());
    let ruta = base.join(nombre);
    let dentro = ruta.parent().and_then(|p| p.canonicalize().ok()).is_some_and(|c| c.starts_with(&base));
    if !dentro { anyhow::bail!("ruta de script fuera del dir de config: {}", ruta.display()); }
    std::fs::write(&ruta, contenido)?;
    // `canonicalize` en Windows deja el prefijo verbatim `\\?\`, que `pwsh -File` puede no abrir.
    let ruta_txt = ruta.to_string_lossy().strip_prefix(r"\\?\").unwrap_or(&ruta.to_string_lossy()).to_owned();
    // sentinela-ok(shell-interpolado): -ExecutionPolicy Bypass es para el .ps1 propio; los argumentos van citados con cita()
    let lista = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", &ruta_txt]
        .iter().map(|a| crate::cita::cita(a)).collect::<Vec<_>>().join(", ");
    // Ventana oculta: sin consola visible no hay modo seleccion que pause el script (visto en L3); el transcript deja el detalle.
    // sentinela-ok(shell-interpolado): la lista ya va citada con cita() y la ruta se validó dentro del dir de config
    let orden = format!("Start-Process pwsh -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList {lista}");
    // sentinela-ok(shell-interpolado): pwsh recibe la orden ya citada; -Command es el verbo de PowerShell
    let estado = Command::new("pwsh").args(["-NoProfile", "-Command", &orden])
        .stdin(Stdio::null()).status();
    match estado {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => anyhow::bail!("elevacion cancelada o el script elevado fallo (pwsh exit {})", s.code().unwrap_or(-1)),
        Err(e) => anyhow::bail!("no se pudo lanzar la sesion elevada: {e}"),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_unidad_sale_del_listado_de_imdisk() {
        assert_eq!(unidad_de("\\Device\\ImDisk0\nRAM libre"), Some(0));
        assert_eq!(unidad_de("\\Device\\ImDisk12"), Some(12));
        assert_eq!(unidad_de("No virtual disks."), None);
    }

    #[test]
    fn la_poda_salta_el_proyecto_actual_y_para_en_el_umbral() {
        let base = std::env::temp_dir().join(format!("sentinela-ram-poda-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        if std::fs::create_dir_all(base.join("actual")).is_err() { return; }
        let _ = std::fs::create_dir_all(base.join("viejo-a"));
        let _ = std::fs::create_dir_all(base.join("viejo-b"));
        let llamadas = std::cell::Cell::new(0u32);
        let quitadas = podar_targets(&base, "actual", 1.0, Duration::ZERO, || {
            llamadas.set(llamadas.get() + 1);
            if llamadas.get() == 1 { Some(0.2) } else { Some(2.0) }
        });
        assert_eq!(quitadas.len(), 1);
        assert!(base.join("actual").is_dir());
        let quedan = [base.join("viejo-a"), base.join("viejo-b")].iter().filter(|p| p.exists()).count();
        assert_eq!(quedan, 1);
        let ahora = std::time::SystemTime::now();
        assert!(poda_permitida(ahora - Duration::from_secs(7200), ahora, Duration::from_secs(EDAD_MIN_PODA_S)));
        assert!(!poda_permitida(ahora - Duration::from_secs(60), ahora, Duration::from_secs(EDAD_MIN_PODA_S)));
        let recientes = podar_targets(&base, "actual", 1.0, Duration::from_secs(EDAD_MIN_PODA_S), || Some(0.2));
        assert!(recientes.is_empty(), "no debe podar targets recientes de otro proyecto");
        let cfg2 = LocalRamCfg { min_disco_gb: 2, ..Default::default() };
        assert_eq!(guarda_disco_gb(&cfg2), 2.0);
        let cfg0 = LocalRamCfg { min_disco_gb: 0, ..Default::default() };
        assert_eq!(guarda_disco_gb(&cfg0), MIN_ESPACIO_R_GB);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn fsutil_parsea_bytes_libres_en_es_y_en() {
        let es = "Error 1: Función incorrecta.\nTotal de bytes libres:   837,607,424 (798.8 MB)\nTotal de bytes: 3,221,221,376 (  3.0 GB)\nCuota total de bytes libres:   837,607,424 (798.8 MB)\n";
        assert!((parsear_fsutil_gb(es).unwrap_or(0.0) - 837_607_424.0 / 1_073_741_824.0).abs() < 1e-9);
        let en = "Total free bytes:   1,073,741,824 (1.0 GB)\nTotal bytes: 3,221,221,376 (3.0 GB)\nTotal quota free bytes: 0\n";
        assert!((parsear_fsutil_gb(en).unwrap_or(0.0) - 1.0).abs() < 1e-9);
        assert!(parsear_fsutil_gb("sin datos").is_none());
    }

    #[test]
    fn la_letra_y_el_tamano_se_validan() {
        assert!(letra_valida("R:").is_ok());
        assert!(letra_valida("R").is_err());
        assert!(letra_valida("r:").is_err());
        assert!(letra_valida("C:\\tmp").is_err());
        assert!(tamano_valido(3).is_ok());
        assert!(tamano_valido(0).is_err());
        assert!(tamano_valido(99).is_err());
    }

    #[test]
    fn el_entorno_apunta_a_r_y_lleva_jobs() {
        let cfg = LocalRamCfg { letra: "R:".to_owned(), ..Default::default() };
        let env = entorno_para(&cfg, "pulso-vst");
        let busca = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(busca("CARGO_TARGET_DIR"), Some("R:\\target\\pulso-vst"));
        assert_eq!(busca("TEMP"), Some("R:\\tmp"));
        assert!(busca("CARGO_BUILD_JOBS").is_some_and(|j| j.parse::<u64>().is_ok_and(|n| (1..=4).contains(&n))));
        assert_eq!(busca("CARGO_INCREMENTAL"), Some("1"));
    }

    #[test]
    fn la_guarda_con_sesion_baja_a_4_gb_y_los_jobs_se_acotan() {
        let cfg5 = LocalRamCfg { min_libre_gb: 5, ..Default::default() };
        assert_eq!(guarda_con_sesion(&cfg5), 4.0);
        let cfg3 = LocalRamCfg { min_libre_gb: 3, ..Default::default() };
        assert_eq!(guarda_con_sesion(&cfg3), 3.0);
        assert_eq!(jobs_para(Some(7.5)), 4);
        assert_eq!(jobs_para(Some(6.0)), 3);
        assert_eq!(jobs_para(Some(4.5)), 2);
        assert_eq!(jobs_para(Some(2.0)), 1);
        assert_eq!(jobs_para(None), 2);
        let env = entorno_para_con(&cfg5, "pulso-vst", Some(7.5), Some(Path::new("C:\\lld-link.exe")));
        let busca = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(busca("CARGO_BUILD_JOBS"), Some("4"));
        assert_eq!(busca("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER"), Some("C:\\lld-link.exe"));
    }
}
