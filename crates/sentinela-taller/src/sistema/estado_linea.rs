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
    if args.iter().any(|a| a == "--json") { return true; }
    matches!(
        args.first().map(String::as_str),
        Some("run" | "heavy" | "sweep-dev" | "hook" | "vigilar" | "sonda" | "help")
            | Some("--help" | "-h" | "--version" | "-V")
            | None
    )
}

/// Envoltorio: corre el comando real en un hijo, imprime la línea y su salida, y devuelve el código.
///
/// Devuelve `None` cuando el comando no lleva línea (se ejecuta en el proceso actual).
pub fn envolver() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if std::env::var_os("SENTINELA_ESTADO").is_some() || excluido(&args) { return None; }
    let Ok(ejecutable) = std::env::current_exe() else { return None };
    let salida = match std::process::Command::new(ejecutable)
        .arg("--reportando-estado")
        .args(&args)
        .env("SENTINELA_ESTADO", "1")
        .output()
    {
        Ok(s) => s,
        Err(_) => return None, // si no se puede relanzar, se ejecuta aquí y punto
    };
    let codigo = salida.status.code().unwrap_or(1).clamp(0, 254);
    println!("{}", linea(codigo));
    use std::io::Write as _;
    let _ = std::io::stdout().write_all(&salida.stdout);
    let _ = std::io::stderr().write_all(&salida.stderr);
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
    fn json_y_passthrough_quedan_fuera() {
        assert!(excluido(&["check".into(), "--all".into(), "--json".into()]));
        assert!(excluido(&["run".into(), "--".into(), "npm".into()]));
        assert!(excluido(&["--version".into()]));
        assert!(!excluido(&["check".into(), "--all".into()]));
        assert!(!excluido(&["close".into(), "--tarea".into(), "S9".into()]));
    }
}
