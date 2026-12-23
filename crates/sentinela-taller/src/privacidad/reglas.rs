/*! Reglas del detector de datos personales: qué se busca y qué no.

[por que el detector vive en el binario] El repo se publica: un dato personal que entre en un commit
no sale sin reescribir la historia. Por eso se mira antes de comitear y también el historial ya
escrito.

[por que el correo no cuenta] Es público por decisión de la usuaria (2026-10-19): marcarlo sería un
hallazgo en cada archivo de autoría y el detector dejaría de leerse.

[por que los términos privados no están aquí] Nombres de host, de máquina y de cuenta salen de
`~/.config/sentinela/privacidad.local.toml`, fuera del repo: un detector que lleva dentro la lista
de lo que hay que ocultar publica la lista.

[por que `privacidad:ignorar`] Un caso real que no es fuga necesita una salida visible y auditada;
borrar la línea del detector no lo es. */

use regex::Regex;

/// Marca que exime una línea. Explícita y en el código revisado, no una exclusión invisible.
pub const MARCA_IGNORAR: &str = "privacidad:ignorar";

/// El detector no se audita a sí mismo: sus patrones se parecen a lo que busca.
pub const RUTAS_EXCLUIDAS: [&str; 2] = [
    "crates/sentinela-taller/src/privacidad/reglas.rs",
    "crates/sentinela-taller/src/privacidad/mod.rs",
];

/// Una regla: qué texto dispara el hallazgo y qué excepciones tiene.
pub struct Regla {
    pub id: &'static str,
    pub re: Regex,
    /// `true` si captura una ruta de usuario: el último segmento decide si es un nombre de ejemplo.
    pub ruta_de_usuario: bool,
    /// `true` si la coincidencia tiene que ser una palabra suelta (sin letras, dígitos ni guion
    /// pegados). `regex` no tiene look-around, así que el borde se comprueba a mano.
    pub palabra: bool,
}

/// Un hallazgo, ya con el dato oculto: el informe nunca repite lo que encontró.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hallazgo {
    pub ruta: String,
    /// Número de línea, o `commit <abreviado>` en el historial.
    pub sitio: String,
    pub regla: &'static str,
    pub fragmento: String,
}

impl Hallazgo {
    /// Una línea: `ruta:sitio [regla] fragmento`.
    pub fn como_texto(&self) -> String {
        let pista = if self.regla == "ruta-usuario-windows" {
            " (usa %USERPROFILE% o marca la linea con privacidad:ignorar)"
        } else { "" };
        format!("{}:{} [{}] {}{}", self.ruta, self.sitio, self.regla, self.fragmento, pista)
    }
}

/// Oculta el valor: dos caracteres y la longitud, que basta para localizarlo sin divulgarlo.
pub fn ocultar(fragmento: &str) -> String {
    let n = fragmento.chars().count();
    if n <= 4 { return "****".to_owned(); }
    let inicio: String = fragmento.chars().take(2).collect();
    format!("{inicio}…[{n} car.]")
}

/// ¿El nombre no identifica a una persona?
///
/// [por que las cuentas de servicio cuentan como no personales] `/home/dev` es la cuenta del taller
/// en el taller y `ubuntu` la del sistema: no son datos de una persona. Lo que se busca es una cuenta
/// propia, y `root` o `dev` aparecen en cualquier documentación de servidor.
fn usuario_ejemplo(nombre: &str) -> bool {
    matches!(
        nombre.to_ascii_lowercase().as_str(),
        "usuario" | "user" | "usuarioejemplo" | "ejemplo" | "example"
            | "dev" | "ubuntu" | "root" | "runner" | "nobody",
    ) || (nombre.starts_with('<') && nombre.ends_with('>'))
}

/// Reglas genéricas, válidas para cualquier proyecto del área.
///
/// [por que no se compilan en cada archivo] Son cuatro patrones que no cambian: recompilarlos por
/// archivo multiplicaría el coste del escaneo del historial sin ganar nada.
pub fn genericas() -> anyhow::Result<Vec<Regla>> {
    Ok(vec![
        Regla {
            id: "ruta-usuario-windows",
            re: compilar(r#"(?i)[A-Za-z]:[\\/]+Users[\\/]+[^\\/\s"'<>`]+"#)?,
            ruta_de_usuario: true,
            palabra: false,
        },
        Regla {
            id: "ruta-home-linux",
            re: compilar(r"/home/[a-z_][a-z0-9_-]*")?,
            ruta_de_usuario: true,
            palabra: false,
        },
        Regla {
            id: "token",
            re: compilar(r"gh[pousr]_[A-Za-z0-9]{30,}|sk-[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}|-----BEGIN [A-Z ]*PRIVATE KEY-----")?,
            ruta_de_usuario: false,
            palabra: false,
        },
        // Solo un literal entre comillas es un secreto: `process.env.X_TOKEN` es código, no un valor.
        // Dos alternativas (comillas dobles o simples): `regex` no tiene retro-referencias.
        Regla {
            id: "secreto-asignado",
            re: compilar(concat!(
                r#"(?i)(token|secret|password|passwd|api[_-]?key)\s*[:=]\s*"[^"\s]{16,}""#,
                r#"|(token|secret|password|passwd|api[_-]?key)\s*[:=]\s*'[^'\s]{16,}'"#,
            ))?,
            ruta_de_usuario: false,
            palabra: false,
        },
    ])
}

/// Compila una expresión: un patrón roto es un fallo del programa, no un hallazgo.
pub fn compilar(patron: &str) -> anyhow::Result<Regex> {
    Regex::new(patron).map_err(|e| anyhow::anyhow!("patrón de privacidad inválido ({patron}): {e}"))
}

/// Regla de un término privado del área: coincidencia completa, no dentro de otra palabra.
pub fn termino(termino: &str) -> anyhow::Result<Regla> {
    let escapado = regex::escape(termino);
    Ok(Regla {
        id: "termino-privado",
        re: compilar(&format!("(?i){escapado}"))?,
        ruta_de_usuario: false,
        palabra: true,
    })
}

/// Formatos que tienen miles de versiones con forma de IP: no son hallazgos.
fn sin_ip(ruta: &str) -> bool {
    ["package-lock.json", "pnpm-lock.yaml", "Cargo.lock", "yarn.lock"]
        .iter().any(|n| ruta.ends_with(n))
}

/// IP no personal: bucle local, `0.0.0.0` y los rangos de documentación (RFC 5737).
fn ip_no_personal(ip: &str) -> bool {
    ip == "0.0.0.0"
        || ["127.", "192.0.2.", "198.51.100.", "203.0.113."].iter().any(|prefijo| ip.starts_with(prefijo))
}

/// IPs de una línea. `None` si la ruta es un lockfile.
fn ips(linea: &str) -> Vec<String> {
    let mut salida = Vec::new();
    let mut i = 0;
    let bytes = linea.as_bytes();
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() { i += 1; continue; }
        // Un número pegado a otro dígito o punto antes no empieza una IP.
        if i > 0 && (bytes[i - 1].is_ascii_digit() || bytes[i - 1] == b'.') { i += 1; continue; }
        // SG-4: una version pegada a un separador de ruta o a un prefijo (v, @) no es una IP:
        // `...\sqlserver\19.0.1234.5\coreclr`, `v203.0.113.10`, `pkg@203.0.113.10`. // privacidad:ignorar
        // Tambien si va pegada con guion a una palabra (`jdk-25.0.1.2`): es una version, no un host.
        if i > 0 && matches!(bytes[i - 1], b'\\' | b'/' | b'v' | b'V' | b'@') { i += 1; continue; }
        if i >= 2 && bytes[i - 1] == b'-' && bytes[i - 2].is_ascii_alphabetic() { i += 1; continue; }
        let Some((ip, fin)) = ip_desde(&linea[i..]) else { i += 1; continue; };
        let tras = bytes.get(i + fin).copied();
        if tras.is_some_and(|c| c.is_ascii_digit() || c == b'.') { i += 1; continue; }
        if !ip_no_personal(&ip) { salida.push(ip); }
        i += fin;
    }
    salida
}

/// Intenta leer `a.b.c.d` al principio de `texto`: `(ip, bytes consumidos)`.
fn ip_desde(texto: &str) -> Option<(String, usize)> {
    let mut partes = Vec::with_capacity(4);
    let mut resto = texto;
    for k in 0..4 {
        let digitos = resto.bytes().take_while(u8::is_ascii_digit).count();
        if digitos == 0 || digitos > 3 { return None; }
        let valor: u8 = resto.get(..digitos)?.parse().ok()?;
        partes.push(valor);
        resto = resto.get(digitos..)?;
        if k < 3 {
            resto = resto.strip_prefix('.')?;
        }
    }
    Some((partes.iter().map(u8::to_string).collect::<Vec<_>>().join("."), texto.len() - resto.len()))
}

/// Hallazgos de un texto. `reglas` son las genéricas más las de términos privados.
pub fn hallazgos_en_texto(texto: &str, ruta: &str, reglas: &[Regla]) -> Vec<Hallazgo> {
    let mut salida = Vec::new();
    for (i, linea) in texto.lines().enumerate() {
        if linea.contains(MARCA_IGNORAR) { continue; }
        for regla in reglas {
            let Some(m) = regla.re.find(linea) else { continue; };
            if regla.palabra && !es_palabra_suelta(linea, m.start(), m.end()) { continue; }
            let valor = m.as_str();
            // Las rutas de usuario llevan el nombre al final: se excluye por él, no por la ruta.
            if regla.ruta_de_usuario && usuario_ejemplo(nombre_final(valor)) { continue; }
            salida.push(Hallazgo {
                ruta: ruta.to_owned(), sitio: (i + 1).to_string(),
                regla: regla.id, fragmento: ocultar(valor),
            });
        }
        salida.extend(hallazgos_ip(linea, ruta, i + 1));
    }
    salida
}

/// IPs de una línea, salvo en rutas donde una IP es parte del nombre.
fn hallazgos_ip(linea: &str, ruta: &str, numero: usize) -> Vec<Hallazgo> {
    if sin_ip(ruta) { return Vec::new(); }
    ips(linea).into_iter().map(|ip| Hallazgo {
        ruta: ruta.to_owned(), sitio: numero.to_string(), regla: "ip", fragmento: ocultar(&ip),
    }).collect()
}

/// ¿La coincidencia está suelta: sin letras, dígitos ni guion pegados a los lados?
///
/// [por que a mano] `regex` no tiene look-around; el borde de palabra se comprueba en el texto.
fn es_palabra_suelta(linea: &str, inicio: usize, fin: usize) -> bool {
    let borde = |c: char| !(c.is_alphanumeric() || c == '-');
    let antes = linea.get(..inicio).and_then(|s| s.chars().next_back()).is_none_or(borde);
    let despues = linea.get(fin..).and_then(|s| s.chars().next()).is_none_or(borde);
    antes && despues
}

/// Último segmento de una ruta de usuario, para decidir si es un nombre de ejemplo.
fn nombre_final(valor: &str) -> &str {
    valor.rsplit(['/', '\\']).next().unwrap_or(valor).trim_end()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn todas() -> Vec<Regla> { genericas().unwrap_or_default() }

    #[test]
    fn la_ruta_con_usuario_real_es_hallazgo_y_el_ejemplo_no() {
        let h = hallazgos_en_texto(r#"ruta = "C:\Users\persona\x""#, "a.md", &todas()); // privacidad:ignorar
        assert_eq!(h.len(), 1, "{h:?}");
        assert_eq!(h[0].regla, "ruta-usuario-windows");
        assert_eq!(h[0].fragmento, "C:…[14 car.]", "el informe no repite la cuenta");
        let nada = hallazgos_en_texto("/home/usuario/proyecto", "a.md", &todas());
        assert!(nada.is_empty(), "{nada:?}");
        // La cuenta del taller en el taller no es una persona; una cuenta propia sí.
        assert!(hallazgos_en_texto("/home/dev/taller/x", "a.md", &todas()).is_empty());
        assert_eq!(hallazgos_en_texto("/home/persona/x", "a.md", &todas()).len(), 1); // privacidad:ignorar
    }

    #[test]
    fn un_secreto_es_el_literal_y_no_la_expresion() {
        assert!(hallazgos_en_texto("const token = process.env.API_TOKEN;", "a.js", &todas()).is_empty());
        let h = hallazgos_en_texto(r#"api_key = "a1b2c3d4e5f6g7h8i9j0""#, "a.toml", &todas()); // privacidad:ignorar
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].regla, "secreto-asignado");
    }

    #[test]
    fn las_ips_privadas_salen_y_las_de_bucle_y_documentacion_no() {
        let h = hallazgos_en_texto("host 1.1.1.1 y 127.0.0.1 y 192.0.2.5", "a.md", &todas()); // privacidad:ignorar
        assert_eq!(h.len(), 1, "{h:?}");
        assert_eq!(h[0].regla, "ip");
        // Un lockfile está lleno de versiones con forma de IP: no se escanea por IP.
        assert!(hallazgos_en_texto("v = \"203.0.113.10\"", "Cargo.lock", &todas()).is_empty()); // privacidad:ignorar
        // 999 no es una IP y no debe leerse como una.
        assert!(hallazgos_en_texto("v 999.1.2.3", "a.md", &todas()).is_empty());
    }

    #[test]
    fn una_version_en_ruta_no_es_ip_y_el_mensaje_nombra_la_alternativa() {
        let version = r#"ruta = "..\\powershell\\modules\\sqlserver\\19.0.1234.5\\coreclr""#;
        assert!(hallazgos_en_texto(version, "a.md", &todas()).is_empty());
        assert!(hallazgos_en_texto("v203.0.113.10", "a.md", &todas()).is_empty()); // privacidad:ignorar
        assert!(hallazgos_en_texto("pkg@203.0.113.10", "a.md", &todas()).is_empty()); // privacidad:ignorar
        assert!(hallazgos_en_texto(r#"ruta = "C:\Program Files\Java\jdk-25.0.1.2\bin\java.exe""#, "a.md", &todas()).is_empty());
        // Una IP real suelta sigue siendo hallazgo.
        assert_eq!(hallazgos_en_texto("host 1.1.1.1", "a.md", &todas()).len(), 1); // privacidad:ignorar
        let h = hallazgos_en_texto(r#"ruta = "C:\Users\persona\x""#, "a.md", &todas()); // privacidad:ignorar
        assert!(h[0].como_texto().contains("%USERPROFILE%"), "{}", h[0].como_texto());
    }

    #[test]
    fn la_marca_de_ignorar_exime_la_linea() {
        let con = format!("host 1.1.1.1 # {MARCA_IGNORAR}"); // privacidad:ignorar
        assert!(hallazgos_en_texto(&con, "a.md", &todas()).is_empty());
    }

    #[test]
    fn un_termino_privado_no_casa_dentro_de_otra_palabra() -> anyhow::Result<()> {
        let r = vec![termino("dev66")?];
        assert_eq!(hallazgos_en_texto("host dev66.", "a.md", &r).len(), 1);
        assert!(hallazgos_en_texto("xdev66y", "a.md", &r).is_empty(), "no es una palabra suelta");
        // El guion forma parte de la palabra: `dev66-backup` no es el host `dev66`.
        assert!(hallazgos_en_texto("dev66-backup", "a.md", &r).is_empty());
        Ok(())
    }
}
