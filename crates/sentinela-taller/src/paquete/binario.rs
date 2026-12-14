/*! Botón remoto que esconde un `cargo run`: qué binario lanza y cómo lanzarlo fuera del target.

[por que se reescribe el botón] Un servidor que corre desde `/var/tmp/glory-target/<id>_<rama>/debug/<bin>`
mantiene vivo ese directorio y `cm-sweep` no puede podar. Copiado a `~/taller/_bin/<id>/` (fuera de
la réplica de Mutagen y en la lista NUNCA del barrido), el target queda libre en cuanto compila.

[por que todo esto es puro] Cada función de aquí se puede probar sin el taller y sin procesos: quien
quiere el `Cargo.toml` se lo pasa. Un fallo de lectura devuelve `None`/error, nunca un botón distinto. */

use std::path::Path;

/// Un botón es la línea de órdenes en lista (`["cargo","run","--bin","x"]`), no una cadena.
pub type Argv = Vec<String>;

/// Tokens de un `sh -c '<cadena>'`, respetando comillas simples y dobles.
pub fn dividir(texto: &str) -> Vec<String> {
    let mut piezas = Vec::new();
    let mut actual = String::new();
    let mut comilla: Option<char> = None;
    for c in texto.chars() {
        match comilla {
            Some(q) if c == q => comilla = None,
            Some(_) => actual.push(c),
            None if c == '\'' || c == '"' => comilla = Some(c),
            None if c.is_whitespace() => {
                if !actual.is_empty() { piezas.push(std::mem::take(&mut actual)); }
            }
            None => actual.push(c),
        }
    }
    if !actual.is_empty() { piezas.push(actual); }
    piezas
}

/// Pares `K=V` delante del comando (con `env` delante o sin él).
fn separar_env(argv: &[String]) -> (Vec<String>, &[String]) {
    let inicio = usize::from(argv.first().is_some_and(|a| a == "env"));
    let mut i = inicio;
    while i < argv.len() && es_asignacion(&argv[i]) { i += 1; }
    (argv[inicio..i].to_vec(), &argv[i..])
}

/// ¿`K=V` con nombre de variable válido?
pub fn es_asignacion(token: &str) -> bool {
    let Some((clave, _)) = token.split_once('=') else { return false; };
    !clave.is_empty()
        && clave.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && clave.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// ¿El botón es un `cargo run` (suelto o con `env` delante)?
pub fn es_cargo_run(argv: &[String]) -> bool {
    let (_, resto) = separar_env(argv);
    resto.len() >= 2 && resto[0] == "cargo" && resto[1] == "run"
}

/// El `cargo run …` que hay dentro del botón: el comando entero o el tramo de un `sh -c`.
///
/// [por que se busca dentro de `sh -c`] El botón de unos proyectos carga `.env` con
/// `set -a; . ./.env; exec cargo run …`; sin esto, ese servidor seguiría corriendo en el target.
pub fn cargo_interno(argv: &[String]) -> Option<Vec<String>> {
    if es_cargo_run(argv) {
        let (_, resto) = separar_env(argv);
        return Some(resto.to_vec());
    }
    let cadena = match argv {
        [shell, bandera, cadena, ..] if (shell == "sh" || shell == "bash") && bandera == "-c" => cadena,
        _ => return None,
    };
    tramo_cargo(cadena)
}

/// Primer `cargo run` de una cadena de `sh -c` que empieza una orden de verdad.
fn tramo_cargo(cadena: &str) -> Option<Vec<String>> {
    let mut resto = cadena;
    while let Some(desde) = resto.find("cargo run") {
        let valor = &resto[desde..];
        let fin = valor.find([';', '&', '|']).unwrap_or(valor.len());
        if empieza_orden(&resto[..desde]) {
            return Some(dividir(&valor[..fin]));
        }
        resto = &valor[fin..];
        if resto.is_empty() { break; }
    }
    None
}

/// ¿Lo que hay antes del tramo termina una orden? Solo entonces `cargo run` se ejecuta.
fn empieza_orden(antes: &str) -> bool {
    antes.is_empty()
        || matches!(antes.chars().last(), Some(';' | '&' | '|'))
        || antes.ends_with(char::is_whitespace)
        || antes.trim_end().ends_with("exec")
}

/// Lo que se puede sacar de la cola de un `cargo run`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cola {
    pub bin: Option<String>,
    pub paquete: Option<String>,
    pub manifiesto: Option<String>,
    pub args: Vec<String>,
    pub ok: bool,
}

const CON_VALOR: [&str; 9] = ["--bin", "--manifest-path", "--package", "-p", "--features", "-F", "--example", "--profile", "--target"];
const SUELTOS: [&str; 5] = ["--release", "-q", "--quiet", "-r", "--"];

/// Analiza lo que va tras `cargo run`. Un token que no se entiende deja `ok = false`: el botón se
/// queda como estaba en vez de lanzar algo distinto.
pub fn cola_cargo_run(tokens: &[String]) -> Cola {
    let mut datos = Cola { ok: true, ..Cola::default() };
    let mut i = 0;
    while i < tokens.len() {
        let t = &tokens[i];
        if t == "--" {
            datos.args = tokens[i + 1..].to_vec();
            return datos;
        }
        let (clave, valor_pegado) = match t.split_once('=') {
            Some((k, v)) if k.starts_with('-') => (k, Some(v.to_owned())),
            _ => (t.as_str(), None),
        };
        if SUELTOS.contains(&clave) { i += 1; continue; }
        if !CON_VALOR.contains(&clave) {
            datos.ok = false;
            return datos;
        }
        // El valor puede venir pegado (`--bin=x`) o en el token siguiente.
        let valor = valor_pegado.or_else(|| { i += 1; tokens.get(i).cloned() });
        let Some(valor) = valor else {
            datos.ok = false;
            return datos;
        };
        match clave {
            "--bin" => datos.bin = Some(valor),
            "--manifest-path" => datos.manifiesto = Some(valor),
            "--package" | "-p" => datos.paquete = Some(valor),
            _ => {}
        }
        i += 1;
    }
    datos
}

/// `Cargo.toml` → nombre del paquete y binarios declarados (solo cabeceras de sección).
pub fn parsear_cargo_toml(texto: &str) -> (Option<String>, Vec<String>) {
    let mut seccion = "";
    let mut paquete = None;
    let mut bins = Vec::new();
    let mut bin_actual: Option<String> = None;
    for linea in texto.lines() {
        let limpia = linea.trim();
        if limpia.starts_with('[') {
            if let Some(b) = bin_actual.take() { if !b.is_empty() { bins.push(b); } }
            seccion = if limpia == "[package]" { "package" } else if limpia == "[[bin]]" { "bin" } else { "otra" };
            continue;
        }
        let Some((clave, valor)) = limpia.split_once('=') else { continue; };
        if clave.trim() != "name" { continue; }
        let valor = valor.trim().trim_matches('"').to_owned();
        match seccion {
            "package" => paquete = Some(valor),
            "bin" => bin_actual = Some(valor),
            _ => {}
        }
    }
    if let Some(b) = bin_actual { if !b.is_empty() { bins.push(b); } }
    (paquete, bins)
}

/// Nombre del binario que lanza el botón. `dir_proyecto` es la raíz local; `leer` lee un archivo.
///
/// `Err` si el botón es un `cargo run` y no se puede saber el binario: lanzar el paquete
/// equivocado da un servicio muerto y un log que no lo explica.
pub fn nombre_binario(argv: &[String], dir_proyecto: &Path, leer: &dyn Fn(&Path) -> Option<String>) -> anyhow::Result<Option<(String, Option<String>)>> {
    let Some(interno) = cargo_interno(argv) else { return Ok(None); };
    let cola = cola_cargo_run(interno.get(2..).unwrap_or(&[]));
    if !cola.ok { return Ok(None); }
    if let Some(bin) = cola.bin { return Ok(Some((bin, cola.manifiesto))); }
    let dir_manifiesto = match &cola.manifiesto {
        Some(m) => crate::ruta::dentro(dir_proyecto, m.trim_end_matches("Cargo.toml").trim_end_matches('/')),
        None => dir_proyecto.to_path_buf(),
    };
    let toml = leer(&dir_manifiesto.join("Cargo.toml")).unwrap_or_default();
    let (paquete, bins) = parsear_cargo_toml(&toml);
    // Un `[[bin]]` con nombre propio gana: `cargo run` lanza ese binario, no el del paquete.
    let bin = cola.paquete.or_else(|| bins.first().cloned()).or(paquete);
    match bin {
        Some(b) => Ok(Some((b, cola.manifiesto))),
        None => anyhow::bail!(
            "botón '{}': sin --bin, [package].name ni [[bin]] en {}/Cargo.toml",
            argv.join(" "), dir_manifiesto.display(),
        ),
    }
}

/// Sustituye `cargo run …` por `<ruta_bin> …` conservando `env K=V` y el resto de la cadena.
///
/// `None` si el botón no es un `cargo run` reescribible: quien llama lo deja tal cual.
pub fn reescribir_lanzamiento(argv: &[String], ruta_bin: &str) -> Option<Argv> {
    if !es_cargo_run(argv) {
        let [shell, bandera, cadena, resto @ ..] = argv else { return None; };
        if !((shell == "sh" || shell == "bash") && bandera == "-c") { return None; }
        let dentro = reescribir_cadena(cadena, ruta_bin)?;
        let mut salida = vec![shell.clone(), bandera.clone(), dentro];
        salida.extend_from_slice(resto);
        return Some(salida);
    }
    let (pares, resto) = separar_env(argv);
    let cola = cola_cargo_run(resto.get(2..).unwrap_or(&[]));
    if !cola.ok { return None; }
    // [por que `env` delante] `'K=V'` suelto no es una asignación para bash (responde «No such file
    // or directory» y el servicio arranca sin esa variable); `env 'K=V' bin` sí la aplica.
    let mut salida: Argv = Vec::with_capacity(pares.len() + 2 + cola.args.len());
    if !pares.is_empty() { salida.push("env".to_owned()); }
    salida.extend(pares);
    salida.push(ruta_bin.to_owned());
    salida.extend(cola.args);
    Some(salida)
}

/// Reescribe el tramo `cargo run` dentro de una cadena de `sh -c`; `None` si no cambia nada.
fn reescribir_cadena(cadena: &str, ruta_bin: &str) -> Option<String> {
    let mut salida = String::with_capacity(cadena.len());
    let mut resto = cadena;
    let mut cambiado = false;
    while let Some(pos) = resto.find("cargo run") {
        let (antes, desde) = resto.split_at(pos);
        salida.push_str(antes);
        let fin = desde.find([';', '|', '&']).unwrap_or(desde.len());
        let tramo = &desde[..fin];
        // `cargo run` empieza una orden si solo le precede un separador, `exec` o nada.
        let previo = salida.trim_end();
        let ultima = previo.rsplit([';', '|', '&', ' ']).find(|t| !t.is_empty());
        let empieza = previo.is_empty()
            || matches!(previo.chars().last(), Some(';' | '|' | '&'))
            || ultima == Some("exec");
        let cola = cola_cargo_run(dividir(tramo).get(2..).unwrap_or(&[]));
        if empieza && cola.ok {
            // Si ya venía un `exec`, se reemplaza: dejarlo daría `exec exec …`.
            if ultima == Some("exec") {
                let sin = salida.trim_end();
                salida = sin[..sin.len() - 4].trim_end().to_owned();
                if !salida.is_empty() { salida.push(' '); }
            }
            salida.push_str("exec ");
            salida.push_str(ruta_bin);
            for a in &cola.args {
                salida.push(' ');
                salida.push_str(&crate::cita::cita_si_hace_falta(a));
            }
            cambiado = true;
        } else {
            salida.push_str(tramo);
        }
        resto = &desde[fin..];
    }
    salida.push_str(resto);
    cambiado.then_some(salida)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn argv(xs: &[&str]) -> Argv { xs.iter().map(|s| (*s).to_owned()).collect() }

    #[test]
    fn un_cargo_run_directo_se_detecta_con_y_sin_env() {
        assert!(es_cargo_run(&argv(&["cargo", "run", "--bin", "x"])));
        assert!(es_cargo_run(&argv(&["env", "A=1", "cargo", "run"])));
        assert!(!es_cargo_run(&argv(&["npm", "run", "dev"])));
    }

    #[test]
    fn la_cola_saca_bin_y_argumentos() {
        let c = cola_cargo_run(&argv(&["--release", "--bin", "pulse", "--", "--port", "3000"]));
        assert!(c.ok);
        assert_eq!(c.bin.as_deref(), Some("pulse"));
        assert_eq!(c.args, vec!["--port".to_owned(), "3000".to_owned()]);
        // Un token suelto no se adivina.
        assert!(!cola_cargo_run(&argv(&["--bin", "x", "suelto"])).ok);
        let con_igual = cola_cargo_run(&argv(&["--bin=x"]));
        assert_eq!(con_igual.bin.as_deref(), Some("x"));
    }

    #[test]
    fn el_toml_solo_cuenta_la_cabecera_de_paquete() {
        let (p, b) = parsear_cargo_toml("[dependencies]\nname = \"falsa\"\n[package]\nname = \"pulse\"\n[[bin]]\nname = \"pulse-server\"\n");
        assert_eq!(p.as_deref(), Some("pulse"));
        assert_eq!(b, vec!["pulse-server".to_owned()]);
    }

    #[test]
    fn reescribir_conserva_el_env_y_los_argumentos() {
        let r = reescribir_lanzamiento(&argv(&["env", "A=1", "cargo", "run", "--bin", "x", "--", "--p", "1"]), "$HOME/taller/_bin/x");
        assert_eq!(r, Some(argv(&["env", "A=1", "$HOME/taller/_bin/x", "--p", "1"])));
        // npm no se toca.
        assert_eq!(reescribir_lanzamiento(&argv(&["npm", "run", "dev"]), "/x"), None);
    }

    #[test]
    fn el_sh_menos_c_reescribe_solo_su_tramo() {
        let r = reescribir_lanzamiento(&argv(&["sh", "-c", "set -a; . ./.env; exec cargo run --bin x"]), "$HOME/b");
        assert_eq!(r, Some(argv(&["sh", "-c", "set -a; . ./.env; exec $HOME/b"])));
    }

    #[test]
    fn un_divisor_respeta_las_comillas() {
        assert_eq!(dividir("sh -c 'a b' c"), vec!["sh".to_owned(), "-c".to_owned(), "a b".to_owned(), "c".to_owned()]);
    }
}
