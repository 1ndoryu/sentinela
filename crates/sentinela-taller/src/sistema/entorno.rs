/*! Entorno del proceso remoto: `.env` filtrado, `DATABASE_URL` de la rama y base por rama.

[por que el `.env` viaja por stdin y no por Mutagen] `sync.ignorar` excluye `.env*` a propósito:
una clave que no debe salir del portátil no debe estar en la réplica. Lo que el proyecto declara en
`envRemoto` sí viaja, y solo eso, escrito con `0600`.

[por que fallar cerrado] Si la ficha pide `DATABASE_URL` y el `.env` no la tiene, el proceso
arrancaría con la base que hubiera y el verde sería de otro. Un `faltan` no vacío aborta el `up`.

[por que la base por rama lleva prefijo del paquete] Dos proyectos del mismo template comparten
`[package].name`; sin el nombre del paquete colisionarían en la misma base del taller. */

use std::collections::BTreeMap;
use std::path::Path;

use crate::ficha::EnvRemoto;

/// Nombre de base de datos válido: minúsculas, dígitos y `_`, hasta 63 caracteres (límite de PG).
pub fn nombre_base(cargo_toml: &str, rama: &str, base: Option<&str>) -> anyhow::Result<Option<String>> {
    let paquete = match base {
        Some(b) => b.to_owned(),
        None => {
            // Solo la sección `[package]`: un `name` de `[[bin]]`, `[lib]` o una dependencia no
            // es el paquete. Un workspace virtual no tiene ninguna: proyecto sin BD, no un fallo.
            let Some(nombre) = nombre_de_paquete(cargo_toml) else { return Ok(None); };
            nombre.replace('-', "_")
        }
    };
    let por_defecto = rama == "main" || rama == "master";
    let nombre = if por_defecto { paquete } else {
        format!("{}_{}", paquete, rama.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>())
    }.to_lowercase();
    if nombre.len() > 63 || !nombre.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        anyhow::bail!("nombre de base de datos no válido o demasiado largo: {nombre}");
    }
    Ok(Some(nombre))
}

/// `name` de la sección `[package]` del `Cargo.toml`, sea el primero o no del archivo.
fn nombre_de_paquete(cargo_toml: &str) -> Option<String> {
    let mut en_paquete = false;
    for linea in cargo_toml.lines() {
        let limpia = linea.trim();
        if limpia.starts_with('[') {
            // Cualquier otra cabecera (`[dependencies]`, `[workspace]`, `[[bin]]`) cierra la sección.
            en_paquete = limpia == "[package]";
            continue;
        }
        if !en_paquete { continue; }
        let Some((clave, valor)) = limpia.split_once('=') else { continue; };
        if clave.trim() != "name" { continue; }
        let valor = valor.trim().trim_matches('"');
        return (!valor.is_empty()).then(|| valor.to_owned());
    }
    None
}

/// `postgres://usuario@socket/nombre`: el rol entra por el socket Unix (peer), sin contraseña.
pub fn url_base(usuario: &str, socket: &str, nombre: &str) -> String {
    format!("postgres://{usuario}@{}/{}", codificar(socket), nombre)
}

/// Codificación mínima de una ruta para una URL: `/` → `%2F`, que es lo único que aparece en el
/// socket de PostgreSQL.
fn codificar(texto: &str) -> String {
    texto.chars().map(|c| match c {
        '/' => "%2F".to_owned(),
        ' ' => "%20".to_owned(),
        otro => otro.to_string(),
    }).collect()
}

/// Clave de una línea `.env` (`export CLAVE=...` incluido), si la tiene.
pub fn clave_de(linea: &str) -> Option<&str> {
    let limpia = linea.trim_start();
    let limpia = limpia.strip_prefix("export ").unwrap_or(limpia).trim_start();
    let (clave, _) = limpia.split_once('=')?;
    let clave = clave.trim();
    let valida = !clave.is_empty()
        && clave.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && clave.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valida.then_some(clave)
}

/// Lo que hay que escribir en el `.env` del taller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvRemotoListo {
    pub contenido: String,
    pub faltan: Vec<String>,
}

/// Filtra el `.env` local según `envRemoto`, sustituyendo `DATABASE_URL` por la del taller.
pub fn filtrar_env(texto: &str, pedido: &EnvRemoto, url_base_datos: Option<&str>) -> EnvRemotoListo {
    let reemplazar = |linea: &str| match (url_base_datos, clave_de(linea)) {
        (Some(url), Some("DATABASE_URL")) => format!("DATABASE_URL={url}"),
        _ => linea.to_owned(),
    };
    let lineas: Vec<&str> = texto.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    match pedido {
        EnvRemoto::Todo(t) if t == "todo" => EnvRemotoListo {
            contenido: lineas.iter().map(|l| reemplazar(l)).collect::<Vec<_>>().join("\n"),
            faltan: Vec::new(),
        },
        EnvRemoto::Todo(otro) => EnvRemotoListo {
            contenido: String::new(),
            faltan: vec![format!("envRemoto desconocido: '{otro}' (solo \"todo\" o una lista)")],
        },
        EnvRemoto::Claves(claves) => {
            let presentes: Vec<&str> = lineas.iter().filter_map(|l| clave_de(l)).collect();
            let faltan: Vec<String> = claves.iter().filter(|c| !presentes.contains(&c.as_str())).cloned().collect();
            let elegidas: Vec<String> = lineas.iter()
                .filter(|l| clave_de(l).is_some_and(|c| claves.iter().any(|k| k == c)))
                .map(|l| reemplazar(l))
                .collect();
            EnvRemotoListo { contenido: format!("{}\n", elegidas.join("\n")), faltan }
        }
    }
}

/// Solo las claves `VITE_*`: es lo que Vite lee desde `frontend/.env.local`.
///
/// [por que se copian aparte] El `envDir` de Vite es la raíz del front, no la del proyecto: las
/// `VITE_*` del `.env` del taller nunca llegarían a `import.meta.env`.
/// [por que `autologinDev`] En modo build no existe `import.meta.env.DEV`; la bandera es lo que
/// enciende la auto-entrada del dev público. La pone este archivo, así que se descarta si ya venía.
pub fn filtrar_env_front(contenido: &str, autologin_dev: bool) -> Option<String> {
    let mut claves: Vec<String> = contenido.split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned())
        .filter(|l| clave_de(l).is_some_and(|c| c.starts_with("VITE_")))
        .filter(|l| !autologin_dev || clave_de(l) != Some("VITE_DEV_AUTOLOGIN"))
        .collect();
    if autologin_dev { claves.push("VITE_DEV_AUTOLOGIN=1".to_owned()); }
    if claves.is_empty() { None } else { Some(format!("{}\n", claves.join("\n"))) }
}

/// Variables del proceso: las de la ficha más `DATABASE_URL` cuando hay base.
pub fn entorno(cargo_toml: Option<&str>, rama: &str, base_forzada: Option<&str>, env: &BTreeMap<String, String>,
    bd: Option<(&str, &str)>) -> anyhow::Result<(BTreeMap<String, String>, Option<String>)> {
    let mut salida = env.clone();
    let Some(toml) = cargo_toml else { return Ok((salida, None)); };
    let Some(nombre) = nombre_base(toml, rama, base_forzada)? else { return Ok((salida, None)); };
    let Some((usuario, socket)) = bd else { return Ok((salida, None)); };
    let url = url_base(usuario, socket, &nombre);
    salida.insert("DATABASE_URL".to_owned(), url.clone());
    // SG-65 Fase 5: pool acotado del taller si el backend lo lee; una clave de la ficha manda.
    salida.entry("DATABASE_MAX_CONNECTIONS".to_owned()).or_insert_with(|| "5".to_owned());
    Ok((salida, Some(nombre)))
}

/// Lee el `Cargo.toml` de la raíz local si existe (la réplica es idéntica).
pub fn cargo_toml(raiz: &Path) -> Option<String> {
    std::fs::read_to_string(raiz.join("Cargo.toml")).ok()
}

/// La `DATABASE_URL` del `.env` local, solo si apunta a loopback.
///
/// [por que solo loopback] Copiar desde una base que no sea la del portátil sería copiar la de
/// producción sin decirlo. El formato se rechaza explícitamente con su motivo.
pub fn url_local(texto_env: &str) -> anyhow::Result<String> {
    let linea = texto_env.lines()
        .find(|l| clave_de(l) == Some("DATABASE_URL"))
        .ok_or_else(|| anyhow::anyhow!("DATABASE_URL no está en el .env local"))?;
    let url = linea.split_once('=').map(|(_, v)| v.trim().trim_matches('"').trim_matches('\'')).unwrap_or("");
    let resto = url.strip_prefix("postgres://").or_else(|| url.strip_prefix("postgresql://"))
        .ok_or_else(|| anyhow::anyhow!("DATABASE_URL del .env local no empieza por postgres://"))?;
    let (usuario, resto) = resto.split_once(':')
        .ok_or_else(|| anyhow::anyhow!("DATABASE_URL sin usuario:clave"))?;
    // El último `@` separa credenciales de host: la clave puede llevar `@` sin codificar.
    let pos = resto.rfind('@').ok_or_else(|| anyhow::anyhow!("DATABASE_URL sin host"))?;
    let (_, host_puerto) = resto.split_at(pos + 1);
    let (host, _) = host_puerto.split_once(':').unwrap_or((host_puerto, ""));
    let host = host.trim_matches(|c| c == '[' || c == ']');
    if !matches!(host, "localhost" | "127.0.0.1" | "::1") {
        anyhow::bail!("DATABASE_URL del .env local apunta a '{host}', no a loopback: no se sincroniza desde otra base");
    }
    let _ = usuario;
    Ok(url.to_owned())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_nombre_de_base_sale_del_paquete_y_la_rama() {
        let toml = "[package]\nname = \"giro-api\"\nversion = \"0.1.0\"\n";
        assert_eq!(nombre_base(toml, "main", None).unwrap_or_default(), Some("giro_api".to_owned()));
        assert_eq!(nombre_base(toml, "feat/x", None).unwrap_or_default(), Some("giro_api_feat_x".to_owned()));
        assert_eq!(nombre_base(toml, "main", Some("propia")).unwrap_or_default(), Some("propia".to_owned()));
        // Un workspace virtual no tiene `[package]`: no es un error.
        assert_eq!(nombre_base("[workspace]\nmembers = []\n", "main", None).unwrap_or_default(), None);
        // Un `name` de `[[bin]]` no cuenta.
        assert_eq!(nombre_base("[[bin]]\nname = \"x\"\n", "main", None).unwrap_or_default(), None);
    }

    #[test]
    fn la_url_usa_el_socket_sin_contrasena() {
        assert_eq!(url_base("dev", "/var/run/postgresql", "giro_api"), "postgres://dev@%2Fvar%2Frun%2Fpostgresql/giro_api");
    }

    #[test]
    fn el_env_filtrado_falla_cerrado() {
        let env = "PORT=3100\nDATABASE_URL=postgres://l:p@localhost:5432/x\nSECRETO=1\n";
        let r = filtrar_env(env, &EnvRemoto::Claves(vec!["PORT".into(), "FALTA".into()]), Some("postgres://dev@s/n"));
        assert_eq!(r.faltan, vec!["FALTA".to_owned()]);
        assert_eq!(r.contenido, "PORT=3100\n");
        let todo = filtrar_env(env, &EnvRemoto::Todo("todo".into()), Some("postgres://dev@s/n"));
        assert!(todo.contenido.contains("DATABASE_URL=postgres://dev@s/n"));
        assert!(todo.contenido.contains("SECRETO=1"));
        assert!(todo.faltan.is_empty());
    }

    #[test]
    fn el_env_sin_url_del_taller_conserva_la_sqlite_local() {
        // SG-93: proyecto SQLite (bdSqlite): filtrar_env sin URL no toca su DATABASE_URL.
        let env = "DATABASE_URL=sqlite://./cap.db?mode=rwc\nPORT=3108\n";
        let r = filtrar_env(env, &EnvRemoto::Claves(vec!["DATABASE_URL".into(), "PORT".into()]), None);
        assert!(r.faltan.is_empty());
        assert!(r.contenido.contains("DATABASE_URL=sqlite://./cap.db?mode=rwc"));
    }

    #[test]
    fn al_front_solo_van_las_vite() {
        let env = "PORT=1\nVITE_API=http://x\nVITE_DEV_AUTOLOGIN=1\n";
        assert_eq!(filtrar_env_front(env, false).unwrap_or_default(), "VITE_API=http://x\nVITE_DEV_AUTOLOGIN=1\n");
        assert_eq!(filtrar_env_front(env, true).unwrap_or_default(), "VITE_API=http://x\nVITE_DEV_AUTOLOGIN=1\n");
        assert!(filtrar_env_front("PORT=1\n", false).is_none());
    }

    #[test]
    fn solo_se_lee_una_url_local() {
        assert!(url_local("DATABASE_URL=postgres://u:c@localhost:5432/x\n").is_ok());
        assert!(url_local("DATABASE_URL=postgres://u:c@db.prod:5432/x\n").is_err());
        assert!(url_local("PORT=1\n").is_err());
    }

    #[test]
    fn export_y_espacios_no_rompen_la_clave() {
        assert_eq!(clave_de("  export PORT=3100"), Some("PORT"));
        assert_eq!(clave_de("# PORT=3100"), None);
        assert_eq!(clave_de("PORT"), None);
    }
}
