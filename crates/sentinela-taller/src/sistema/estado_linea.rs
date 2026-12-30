/*! La primera línea de todo comando: `OK`, `FAIL` o `BLOQUEADO(75)`.

[por que una línea y no el código de salida solo] Un agente que lee la salida de una herramienta
no ve el `exit`; ve texto. La primera línea le dice en una palabra si el paso sirvió, y el código
sigue viajando intacto para los scripts. Sin prefijo variable ni adornos: el texto es estable para
poder grepearlo.

[por que aquí y no en cada verbo] Treinta subcomandos repitiendo la misma decisión terminan en
treinta formatos. La regla vive en una función y el envoltorio de `main` la aplica a todos. */

/// `OK` si el paso salió bien, `BLOQUEADO(75)` si la cola no dejó pasar, `FAIL` en cualquier otro
/// fallo (uso, hallazgos, contrato).
pub fn linea(codigo: i32) -> &'static str {
    match codigo {
        0 => "OK",
        75 => "BLOQUEADO(75)",
        _ => "FAIL",
    }
}

/// Comandos que no llevan la línea: los que transmiten salida en vivo, los que emiten JSON puro y
/// los que corre Git en cada `push` con un presupuesto de milisegundos.
fn excluido(args: &[String]) -> bool {
    if args.iter().any(|a| a == "--json" || a == "--sarif") { return true; }
    matches!(
        args.first().map(String::as_str),
        // `guardia` lee el JSON de `PreToolUse` por stdin: el envoltorio lo tapaba con /dev/null.
        Some("run" | "heavy" | "sweep-dev" | "hook" | "vigilar" | "sonda" | "help" | "guardia")
            | Some("--help" | "-h" | "--version" | "-V")
            | None
    )
}

/// Marca del proceso hijo del envoltorio. No se reutiliza `SENTINELA_ESTADO`: esa variable mueve
/// la carpeta de estado (`estado::dir_estado`) y con el valor "1" la dejaba en una ruta relativa
/// `./1` (estado y logs escritos en el directorio actual).
pub const MARCA_ENVOLTORIO: &str = "SENTINELA_ENVOLTORIO";

/// Base temporal del envoltorio (SG-70 REV-19): `C:\\tmp` si existe en Windows (no `%TEMP%`);
/// en el resto, el temporal del sistema.
fn dir_temporal() -> std::path::PathBuf { crate::config::dir_temporal_local() }

/// Borra envoltorios huérfanos de más de una hora (un hijo muerto a mitad los deja atrás).
fn limpiar_huerfanos(base: &std::path::Path) {
    let Ok(entradas) = std::fs::read_dir(base) else { return };
    for entrada in entradas.flatten() {
        let nombre = entrada.file_name().to_string_lossy().into_owned();
        if !nombre.starts_with("sentinela-envoltorio-") { continue; }
        let vieja = entrada.metadata().and_then(|m| m.modified())
            .map(|m| m.elapsed().is_ok_and(|d| d.as_secs() > 3600)).unwrap_or(false);
        if vieja { let _ = std::fs::remove_file(entrada.path()); } // limpieza best-effort de restos viejos: si no se puede borrar, se reintenta luego
    }
}

/// Envoltorio: corre el comando real en un hijo, imprime la línea y su salida, y devuelve el código.
///
/// Devuelve `None` cuando el comando no lleva línea (se ejecuta en el proceso actual).
///
/// [por que archivos y no `Command::output()`] `output()` espera a que se cierren las tuberías;
/// en Windows un nieto desligado (el ssh del túnel, que hereda los descriptores) las mantiene
/// abiertas y el envoltorio se quedaba colgado aunque el comando ya había terminado. Con archivos
/// temporales solo se espera al hijo directo.
pub fn envolver() -> Option<i32> {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<String> = raw.iter().filter(|a| *a != "--reportando-estado").cloned().collect();
    if std::env::var_os(MARCA_ENVOLTORIO).is_some()
        || raw.iter().any(|a| a == "--reportando-estado")
        || excluido(&args)
    {
        return None;
    }
    let Ok(ejecutable) = std::env::current_exe() else { return None };
    let base = dir_temporal();
    limpiar_huerfanos(&base);
    // sentinela-ok(path-join-sin-canonicalize): el segmento solo lleva el pid propio, no entrada externa
    let out_path = base.join(format!("sentinela-envoltorio-{}.out", std::process::id()));
    // sentinela-ok(path-join-sin-canonicalize): el segmento solo lleva el pid propio, no entrada externa
    let err_path = base.join(format!("sentinela-envoltorio-{}.err", std::process::id()));
    let Ok(out_f) = std::fs::File::create(&out_path) else { return None };
    let Ok(err_f) = std::fs::File::create(&err_path) else {
        let _ = std::fs::remove_file(&out_path); // limpieza best-effort: el error de crear err ya se devuelve como None
        return None;
    };
    let estado = std::process::Command::new(ejecutable)
        .arg("--reportando-estado")
        .args(&args)
        .env(MARCA_ENVOLTORIO, "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(out_f))
        .stderr(std::process::Stdio::from(err_f))
        .status();
    let codigo = estado.ok().and_then(|s| s.code()).unwrap_or(1).clamp(0, 254);
    println!("{}", linea(codigo));
    use std::io::Write as _;
    let _ = std::io::stdout().write_all(&std::fs::read(&out_path).unwrap_or_default()); // la salida del hijo se reenvía tal cual: si stdout está cerrado, no hay nada que hacer
    let _ = std::io::stderr().write_all(&std::fs::read(&err_path).unwrap_or_default()); // la salida del hijo se reenvía tal cual: si stderr está cerrado, no hay nada que hacer
    let _ = std::fs::remove_file(&out_path); // limpieza best-effort de los temporales del hijo: si falla, se limpian luego
    let _ = std::fs::remove_file(&err_path); // limpieza best-effort de los temporales del hijo: si falla, se limpian luego
    Some(codigo)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_tres_estados_son_los_del_contrato() {
        assert_eq!(linea(0), "OK");
        assert_eq!(linea(1), "FAIL");
        assert_eq!(linea(2), "FAIL");
        assert_eq!(linea(75), "BLOQUEADO(75)");
        assert_eq!(linea(101), "FAIL");
    }

    #[test]
    fn la_marca_del_envoltorio_no_pisa_la_carpeta_de_estado() {
        // Regresión: el hijo llevaba `SENTINELA_ESTADO=1` y `dir_estado()` devolvía `./1`.
        assert_ne!(MARCA_ENVOLTORIO, "SENTINELA_ESTADO");
        let caja = std::env::temp_dir().join(format!("sentinela-env-{}", std::process::id()));
        std::fs::create_dir_all(&caja).ok();
        let original = std::env::var_os("SENTINELA_ESTADO");
        std::env::set_var("SENTINELA_ESTADO", "1");
        let dir = crate::estado::dir_estado();
        match original {
            Some(v) => std::env::set_var("SENTINELA_ESTADO", v),
            None => std::env::remove_var("SENTINELA_ESTADO"),
        }
        assert_eq!(dir, std::path::PathBuf::from("1"), "la variable sí mueve la carpeta");
        let _ = std::fs::remove_dir_all(&caja);
    }

    #[test]
    fn json_y_passthrough_quedan_fuera() {
        assert!(excluido(&["check".into(), "--all".into(), "--json".into()]));
        assert!(excluido(&["check".into(), "--all".into(), "--sarif".into()]), "SG-219: SARIF es JSON puro");
        assert!(excluido(&["run".into(), "--".into(), "npm".into()]));
        assert!(excluido(&["--version".into()]));
        assert!(!excluido(&["check".into(), "--all".into()]));
        assert!(!excluido(&["close".into(), "--tarea".into(), "S9".into()]));
    }

    #[test]
    fn guardia_no_pasa_por_el_envoltorio() {
        // `hook-claude` necesita el stdin del `PreToolUse` y devolver 2 tal cual, sin línea `OK`.
        assert!(excluido(&["guardia".into(), "hook-claude".into()]));
        assert!(excluido(&["guardia".into(), "comprobar".into(), "--".into(), "ssh".into()]));
    }
}
