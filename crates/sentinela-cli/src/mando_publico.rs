/*! Subcomandos públicos que no dependen del taller: `privacidad` y `guardia`.

Viven fuera de `mando` para que el binario sin la feature `taller` los conserve. */

use std::path::PathBuf;

/// `privacidad [--staged|--todo|--historial]`: datos personales antes de publicar.
pub fn privacidad(staged: bool, todo: bool, historial: bool, raiz: &Option<String>, config: &Option<String>) -> i32 {
    use sentinela_base::privacidad::{Modo, Opciones};
    let modo = if historial { Modo::Historial } else if todo { Modo::Todo } else { Modo::Staged };
    let _ = staged; // es el modo por defecto; la bandera existe para que la orden sea explícita
    sentinela_base::privacidad::ejecutar(&Opciones {
        modo,
        raiz: raiz.as_ref().map(PathBuf::from),
        config: config.as_ref().map(PathBuf::from),
    })
}

/// `guardia <accion>`: estado, comprobación, modo, instaladores y hooks de los adaptadores.
pub fn guardia(accion: &str, comando: &[String]) -> i32 {
    if accion == "estado" { return sentinela_base::guardia::estado(); }
    if accion == "comprobar" { return sentinela_base::guardia::comprobar(comando); }
    if accion == "explicar" { return explicar_guardia(comando); }
    if accion == "logs" { return logs_guardia(comando); }
    if accion == "modo" {
        return match sentinela_base::guardia::fijar_modo(comando.first().map(String::as_str)) {
            Ok(()) => 0,
            Err(e) => { eprintln!("sentinela: {e}"); 2 }
        };
    }
    match accion {
        "verificar" => return sentinela_base::guardia::verificar_guardianes(),
        "instalar-opencode" => return sentinela_base::guardia::instalar_opencode(),
        "instalar-antigravity" => return sentinela_base::guardia::instalar_antigravity(),
        "instalar-claude" => return sentinela_base::guardia::instalar_claude(),
        "instalar-codex" => return sentinela_base::guardia::instalar_codex(),
        _ => {}
    }
    if accion == "hook-claude" {
        use std::io::Read as _;
        let mut entrada = String::new();
        if std::io::stdin().read_to_string(&mut entrada).is_err() { return 0; }
        return sentinela_base::guardia::hook_claude(&entrada);
    }
    if accion == "hook-antigravity" {
        use std::io::Read as _;
        let mut entrada = String::new();
        if std::io::stdin().read_to_string(&mut entrada).is_err() { return 0; }
        return sentinela_base::guardia::hook_antigravity(&entrada);
    }
    if accion == "hook-codex" {
        use std::io::Read as _;
        let mut entrada = String::new();
        if std::io::stdin().read_to_string(&mut entrada).is_err() { return 0; }
        return sentinela_base::guardia::hook_codex(&entrada);
    }
    match sentinela_base::guardia::fijar(accion) {
        Ok(()) => 0,
        Err(e) => { eprintln!("sentinela: {e}"); 2 }
    }
}

/// `guardia explicar "<comando>" [--json]`: qué regla decide, con qué acción y qué usar en su lugar.
fn explicar_guardia(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let resto: Vec<&str> = args.iter().filter(|a| a.as_str() != "--json").map(String::as_str).collect();
    if resto.is_empty() {
        eprintln!("sentinela: uso: guardia explicar \"<comando>\" [--json]");
        return 2;
    }
    let comando = resto.join(" ");
    let e = sentinela_base::guardia::explicar(std::slice::from_ref(&comando));
    if json {
        println!("{}", serde_json::json!({"comando": comando, "accion": e.accion, "regla": e.regla, "intencion": e.intencion, "motivo": e.motivo, "sugerencia": e.sugerencia}));
    } else {
        println!("guardia explicar: {comando}");
        println!("accion: {}", e.accion);
        println!("regla: {}", e.regla.unwrap_or("-"));
        println!("intencion: {}", e.intencion.unwrap_or("-"));
        println!("motivo: {}", e.motivo);
        if !e.sugerencia.is_empty() { println!("sugerencia: {}", e.sugerencia); }
    }
    0
}

/// `guardia logs [--n N] [--json]`: bloqueos por motivo y escapes humanos por comando.
fn logs_guardia(args: &[String]) -> i32 {
    use sentinela_base::guardia::registro::{leer, Entrada, Resumen};
    let json = args.iter().any(|a| a == "--json");
    let n = args.iter().position(|a| a == "--n").and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(10);
    let l = leer(n);
    if json {
        let fila = |e: &Entrada| serde_json::json!({"texto": e.texto, "sugerencia": e.sugerencia, "veces": e.veces, "ultima": e.ultima});
        let resumen = |r: &Resumen| serde_json::json!({"ruta": r.ruta.display().to_string(), "total": r.total, "ultimas_24h": r.ultimas_24h, "entradas": r.entradas.iter().map(fila).collect::<Vec<_>>()});
        println!("{}", serde_json::json!({"bloqueos": resumen(&l.bloqueos), "bypasses": resumen(&l.bypasses)}));
        return 0;
    }
    println!("guardia logs: {} bloqueos ({} en 24 h) · {} bypasses ({} en 24 h)", l.bloqueos.total, l.bloqueos.ultimas_24h, l.bypasses.total, l.bypasses.ultimas_24h);
    for (titulo, r) in [("bloqueos", &l.bloqueos), ("bypasses", &l.bypasses)] {
        println!("{titulo} · {}", r.ruta.display());
        if r.entradas.is_empty() { println!("  (sin registros)"); continue; }
        for e in &r.entradas {
            let sug = if e.sugerencia.is_empty() { String::new() } else { format!(" — {}", e.sugerencia) };
            println!("  {:>4}  {}{}", e.veces, e.texto, sug);
        }
    }
    0
}

/// `plugin [<nombre>] [args...]`: lista o ejecuta un plugin personal de `config.toml`.
pub fn plugin(nombre: Option<&str>, args: &[String]) -> i32 {
    let Some(nombre) = nombre else {
        return match sentinela_base::plugins::listar() {
            Ok(()) => 0,
            Err(e) => { eprintln!("sentinela: {e}"); 2 }
        };
    };
    sentinela_base::plugins::ejecutar(nombre, args)
}
