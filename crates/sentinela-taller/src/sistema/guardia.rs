/*! Guard global de comandos pesados (§3.13): un solo interruptor, en la config.

[por que global y no un shim por repo] Los bloqueos por proyecto (`guard-plantillas`) se
desincronizaban entre repos y nadie sabía cuál estaba activo. Aquí hay un único estado,
`~/.config/sentinela/config.toml`, y una marca legible por cualquier wrapper.

[por que la marca además del TOML] Un `node` que solo quiere preguntar «¿puedo lanzar esto?»
no debería parsear TOML: lee un archivo de una línea.

[por que `comprobar` no ejecuta nada] El intercepto vive en el shell del portátil (ver
`scripts/guardia.bash`): cada comando escrito pasa por aquí antes de lanzarse. Este verbo solo
clasifica y responde en una línea con el comando exacto a usar; quien lanza sigue siendo la
shell, y con `SENTINELA_PASAR=1` el humano pasa sin tocar el guard. */

use std::path::PathBuf;

use crate::config;

/// Lo que dice la config sobre el guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estado {
    pub activo: bool,
    pub modo: String,
}

impl Estado {
    /// Texto para la marca y para la pantalla.
    pub fn etiqueta(&self) -> String {
        if self.activo { self.modo.clone() } else { "off".to_owned() }
    }
}

/// `~/.local/share/sentinela/guardia.estado`: una línea (`aviso`, `bloqueo` u `off`).
pub fn marca() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").map_or_else(
        || match std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            Some(casa) => PathBuf::from(casa).join(".local").join("share"),
            None => PathBuf::from(".local/share"),
        },
        PathBuf::from,
    );
    base.join("sentinela").join("guardia.estado")
}

/// Lee el estado de la config; sin `[guardia]`, el guard está encendido en `aviso`.
pub fn leer() -> Estado {
    let Ok(texto) = std::fs::read_to_string(config::ruta_config()) else {
        return Estado { activo: true, modo: "aviso".to_owned() };
    };
    let Ok(valor) = toml::from_str::<toml::Value>(&texto) else {
        return Estado { activo: true, modo: "aviso".to_owned() };
    };
    let tabla = valor.get("guardia");
    Estado {
        activo: tabla.and_then(|t| t.get("activo")).and_then(toml::Value::as_bool).unwrap_or(true),
        modo: tabla
            .and_then(|t| t.get("modo"))
            .and_then(toml::Value::as_str)
            .unwrap_or("aviso")
            .to_owned(),
    }
}

/// Quita la sección `[guardia]` de un TOML escrito a mano, sin tocar el resto del archivo.
fn sin_seccion(texto: &str) -> String {
    let mut fuera = Vec::new();
    let mut dentro = false;
    for linea in texto.lines() {
        let recortada = linea.trim();
        // Una cabecera `[...]` distinta cierra la sección; los comentarios y las claves no.
        if recortada.starts_with('[') && recortada.ends_with(']') {
            dentro = recortada == "[guardia]";
        }
        if !dentro { fuera.push(linea); }
    }
    // Se conserva el salto final: un archivo sin él cambia de hash en cada escritura.
    let mut salida = fuera.join("\n");
    if !salida.ends_with('\n') { salida.push('\n'); }
    salida
}

/// `sentinela guardia on | off | estado`. `msg` es el modo que se fija al encender.
pub fn fijar(accion: &str) -> anyhow::Result<()> {
    let ruta = config::ruta_config();
    let texto = std::fs::read_to_string(&ruta)
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    let actual = leer();
    let (activo, modo) = match accion {
        "on" => (true, actual.modo.clone()),
        "off" => (false, actual.modo),
        otra => anyhow::bail!("acción '{otra}': usa on, off o estado"),
    };
    let mut nuevo = sin_seccion(&texto);
    nuevo.push_str(&format!("\n[guardia]\nactivo = {activo}\nmodo = \"{modo}\"\n"));
    std::fs::write(&ruta, nuevo.as_bytes())
        .map_err(|e| anyhow::anyhow!("no se pudo escribir {}: {e}", ruta.display()))?;
    dejar_marca(&Estado { activo, modo });
    println!("guardia: {}", if activo { "on".to_owned() } else { "off".to_owned() });
    println!("siguiente: sentinela run -- <comando> sigue siendo el único canal pesado");
    Ok(())
}

/// Escribe la marca de una línea para los wrappers; si falla, no se rompe el comando.
fn dejar_marca(estado: &Estado) {
    let ruta = marca();
    if let Some(padre) = ruta.parent() { let _ = std::fs::create_dir_all(padre); }
    let _ = std::fs::write(&ruta, format!("{}\n", estado.etiqueta()));
}

/// Estado legible y el comando siguiente exacto.
pub fn estado() -> i32 {
    let estado = leer();
    dejar_marca(&estado);
    println!("guardia: {} ({})", if estado.activo { "on" } else { "off" }, estado.modo);
    println!("marca: {}", marca().display());
    if !estado.activo {
        println!("siguiente: sentinela guardia on");
    } else if estado.modo == "bloqueo" {
        println!("siguiente: sentinela run -- <comando> (un comando pesado fuera de `run` se rechaza)");
    }
    0
}

/// Binarios pesados en el portátil: compilan o prueban, y por contrato van al taller (§3.13).
/// Solo el nombre (sin ruta); un `cargo` de `~/.cargo/bin` también entra.
const PESADOS: &[&str] = &["cargo", "rustc", "vitest", "tsc", "eslint", "clippy-driver", "nextest"];

/// Subcomandos de `npm`/`npx` que compilan o prueban aunque el binario ejecutado sea ligero
/// (`npx vitest run`, `npm exec tsc`): mandan el segundo y el tercer token, no solo el primero.
const NPM_EJECUTA: &[&str] = &["vitest", "tsc", "eslint", "jest", "playwright"];

/// ¿Un token intermedio es un ejecutable pesado tras `npm exec`/`npx`? Mira los dos primeros
/// tokens tras el lanzador: `npx vitest run` es pesado por `vitest`, no por `run`.
fn npm_es_pesado(comando: &[String]) -> bool {
    let segundo = comando.get(1).map(|s| base(s)).unwrap_or_default();
    if NPM_PESADOS.contains(&segundo.as_str()) || segundo == "run" { return true; }
    // `npx vitest run`: el ejecutable pesado va en el segundo token, no en el tercero.
    if PESADOS.contains(&segundo.as_str()) || NPM_EJECUTA.contains(&segundo.as_str()) { return true; }
    let tercero = comando.get(2).map(|s| base(s)).unwrap_or_default();
    NPM_EJECUTA.contains(&tercero.as_str())
}

/// `npm`/`npx` con subcomando pesado (`test`, `run build`, `ci`, `exec`, `dlx`).
const NPM_PESADOS: &[&str] = &["test", "ci", "exec", "dlx"];

/// ¿Es un comando pesado que debe pasar por `sentinela run`/`test`/`check`?
///
/// Acepta la orden pelada (`cargo test`) y la línea entera que escribe la shell
/// (`npm test -- --run`): el primer token manda, y en `npm run` manda el segundo.
/// Un `ssh ... cargo` sin `cm-heavy` también entra: es el mismo bypass con otro nombre.
pub fn es_pesado(comando: &[String]) -> bool {
    let Some(primero_o) = comando.iter().map(|s| s.trim()).find(|s| !s.is_empty()) else { return false };
    let primero = base(primero_o);
    if primero == "ssh" {
        return comando.iter().any(|t| base(t) == "cargo" || t.contains("cm-heavy")) && !comando.iter().any(|t| t.contains("cm-heavy"));
    }
    if PESADOS.contains(&primero.as_str()) { return true; }
    if primero == "npm" || primero == "npx" || primero == "pnpm" || primero == "yarn" {
        return npm_es_pesado(comando);
    }
    false
}

/// Nombre del binario sin ruta ni extensión: `C:/x/cargo.exe` → `cargo`.
fn base(token: &str) -> String {
    let nombre = token.rsplit(['/', '\\']).next().unwrap_or(token);
    let nombre = nombre.strip_suffix(".exe").unwrap_or(nombre);
    nombre.to_lowercase()
}

/// El comando exacto de `sentinela` que sustituye a `comando` (una línea, sin ejecutar).
///
/// `cargo` va a `sentinela cargo`, que ya pone réplica, candado y target; el resto va a `run`,
/// que es el canal universal. Los tests de Rust prefieren `test` porque firma el sello.
pub fn sugerencia(comando: &[String]) -> String {
    let tokens: Vec<String> = comando.iter().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
    if tokens.is_empty() { return "sentinela guardia estado".to_owned(); }
    let primero = base(&tokens[0]);
    let linea = tokens.join(" ");
    if primero == "cargo" {
        let sub = tokens.get(1).map(|s| base(s)).unwrap_or_default();
        if sub == "test" {
            let filtro = tokens.get(2).filter(|s| !s.starts_with('-'));
            return match filtro {
                Some(f) => format!("sentinela test {f}"),
                None => "sentinela test".to_owned(),
            };
        }
        return format!("sentinela cargo {}", tokens[1..].join(" "));
    }
    if primero == "npm" || primero == "npx" {
        let segundo = tokens.get(1).map(|s| base(s)).unwrap_or_default();
        if segundo == "test" { return "sentinela test".to_owned(); }
    }
    format!("sentinela run -- {linea}")
}

/// Decisión del guard para un comando: `0` pasa, `75` se rechaza en modo bloqueo.
///
/// En `aviso` deja pasar y avisa por stderr; en `bloqueo` no deja pasar y dice el comando
/// exacto. `SENTINELA_PASAR=1` es el escape humano (§3.13): pasa siempre, y queda en el
/// historial de la shell quién lo usó.
pub fn comprobar(comando: &[String]) -> i32 {
    if std::env::var_os("SENTINELA_PASAR").is_some_and(|v| v == "1") { return 0; }
    if comando.is_empty() || !es_pesado(comando) { return 0; }
    let estado = leer();
    if !estado.activo { return 0; }
    let sugerido = sugerencia(comando);
    if estado.modo == "bloqueo" {
        eprintln!("guardia: comando pesado en el portatil. Usa: {sugerido} (o SENTINELA_PASAR=1)");
        return 75;
    }
    eprintln!("guardia: aviso. Usa: {sugerido}");
    0
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_seccion_se_quita_sin_tocar_el_resto() {
        let texto = "[taller]\nhost = \"dev66\"\n\n[guardia]\nactivo = true\nmodo = \"aviso\"\n\n[disco]\ntecho_gb = 16\n";
        let limpio = sin_seccion(texto);
        assert!(!limpio.contains("guardia"), "{limpio}");
        assert!(limpio.contains("host = \"dev66\""));
        assert!(limpio.contains("techo_gb = 16"));
        assert!(limpio.ends_with('\n'));
    }

    #[test]
    fn un_archivo_sin_guardia_queda_igual() {
        let texto = "[taller]\nhost = \"dev66\"\n";
        assert_eq!(sin_seccion(texto), texto);
    }

    #[test]
    fn la_marca_lleva_el_modo() {
        assert_eq!(Estado { activo: true, modo: "bloqueo".into() }.etiqueta(), "bloqueo");
        assert_eq!(Estado { activo: false, modo: "aviso".into() }.etiqueta(), "off");
    }

    #[test]
    fn un_pesado_fuera_de_run_se_reconoce() {
        let c = |v: &[&str]| es_pesado(&v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert!(c(&["cargo", "test"]));
        assert!(c(&["C:/Users/persona/.cargo/bin/cargo.exe", "build"])); // privacidad:ignorar
        assert!(c(&["npm", "test"]));
        assert!(c(&["npm", "run", "build"]));
        assert!(c(&["npx", "vitest", "run"]));
        assert!(c(&["ssh", "dev66", "cargo", "check"]));
        assert!(!c(&["ssh", "dev66", "cm-heavy", "cargo", "check"]));
        assert!(!c(&["git", "status"]));
        assert!(!c(&["ls", "-la"]));
        assert!(!c(&[]));
    }

    #[test]
    fn la_sugerencia_es_el_comando_exacto() {
        let s = |v: &[&str]| sugerencia(&v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>());
        assert_eq!(s(&["cargo", "test", "foo"]), "sentinela test foo");
        assert_eq!(s(&["cargo", "check"]), "sentinela cargo check");
        assert_eq!(s(&["npm", "run", "build"]), "sentinela run -- npm run build");
        assert_eq!(s(&["npm", "test"]), "sentinela test");
    }
}
