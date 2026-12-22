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
        otro => anyhow::bail!("accion ram desconocida: {otro} (up|down|status)"),
    }
}

/// Pregunta a WMI por la RAM libre (KB -> GB). Sin FFI: el workspace prohibe `unsafe_code`;
/// una llamada por invocacion es suficiente (`ram up`/`status` no son caminos calientes).
#[cfg(windows)]
fn consulta_ram_wmi() -> Option<f64> {
    for exe in ["pwsh", "powershell"] {
        let Ok(s) = Command::new(exe)
            .args(["-NoProfile", "-Command", "(Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory"])
            .stdout(Stdio::piped()).stderr(Stdio::null()).output() else { continue };
        if !s.status.success() { continue; }
        if let Ok(kb) = String::from_utf8_lossy(&s.stdout).trim().parse::<f64>() {
            return Some(kb / 1_048_576.0);
        }
    }
    None
}

/// RAM fisica libre en GB (Windows, via WMI); `None` fuera de Windows o si WMI falla.
pub fn ram_libre_gb() -> Option<f64> {
    #[cfg(windows)]
    {
        consulta_ram_wmi()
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
        format!("sesion RAM activa en {} (RAM libre {libre} GB)", cfg.letra)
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

/// Ruta a `rust-lld.exe` del toolchain MSVC (en `bin/`), si existe (L6). Solo Windows.
///
/// [por que `rust-lld.exe` y no `gcc-ld/lld-link.exe`] Al fijar un linker con `lld` en el
/// nombre, `rustc` invoca con `-flavor link`; `rust-lld.exe` lo acepta, mientras que
/// `gcc-ld/lld-link.exe` ya fijó el sabor por `argv[0]` y rechaza `link` como fichero.
pub fn lld_link() -> Option<PathBuf> {
    if !cfg!(windows) { return None; }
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

/// Espacio libre de una letra en GB (via WMI); `None` fuera de Windows o si WMI falla.
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn espacio_libre_gb(letra: &str) -> Option<f64> {
    #[cfg(windows)]
    {
        for exe in ["pwsh", "powershell"] {
            let orden = format!("(Get-CimInstance Win32_LogicalDisk -Filter \"DeviceID='{letra}'\").FreeSpace");
            let Ok(s) = Command::new(exe).args(["-NoProfile", "-Command", &orden]).stdout(Stdio::piped()).stderr(Stdio::null()).output() else { continue };
            if s.status.success() {
                if let Ok(b) = String::from_utf8_lossy(&s.stdout).trim().parse::<f64>() { return Some(b / 1_073_741_824.0); }
            }
        }
        None
    }
    #[cfg(not(windows))]
    { None }
}

/// Preflight de espacio en `R:` (L6): si falta, poda LRU (carpetas de otros proyectos mas
/// viejas por mtime en `R:\target`) hasta alcanzar el minimo. `false` = no cabe ni podando.
/// Sin medicion disponible no bloquea: el build falla visible si de verdad no cabe.
pub fn asegurar_espacio(cfg: &LocalRamCfg, proyecto: &str) -> bool {
    let libre = match espacio_libre_gb(&cfg.letra) { Some(g) => g, None => return true };
    if libre >= MIN_ESPACIO_R_GB { return true; }
    let base = Path::new(&cfg.letra).join("target");
    let actual = segmento_seguro(proyecto);
    let mut viejas: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    if let Ok(leidas) = std::fs::read_dir(&base) {
        for e in leidas.flatten() {
            let nombre = e.file_name().to_string_lossy().into_owned();
            if nombre == actual || !e.path().is_dir() { continue; }
            let mtime = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            viejas.push((mtime, e.path()));
        }
    }
    viejas.sort_by_key(|(m, _)| *m);
    for (_, ruta) in viejas {
        if espacio_libre_gb(&cfg.letra).is_some_and(|g| g >= MIN_ESPACIO_R_GB) { break; }
        let _ = std::fs::remove_dir_all(&ruta);
    }
    espacio_libre_gb(&cfg.letra).is_none_or(|g| g >= MIN_ESPACIO_R_GB)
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
    let lista = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", &ruta_txt]
        .iter().map(|a| crate::cita::cita(a)).collect::<Vec<_>>().join(", ");
    // Ventana oculta: sin consola visible no hay modo seleccion que pause el script (visto en L3); el transcript deja el detalle.
    let orden = format!("Start-Process pwsh -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList {lista}");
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
