/*! Excepciones de `.cargo/audit.toml`, con vencimiento.

[por que existen] `cargo audit` no caduca excepciones: sin esto, lo aceptado a propósito en el
proyecto se reporta como hallazgo nuevo para siempre, y el gate deja de significar algo.

[por que el vencimiento vive en un comentario] Es la única forma de declararlo sin que `cargo`
rechace la clave; lo fija el proyecto en `VENCE AAAA-MM-DD` encima de los ids que cubre. Igual que
el tablero: vencida o sin fecha sigue contando (fallo cerrado: obliga a decidir al vencer). */

/// Ids de `ignore` separados por lo que hoy obliga a actuar y lo que no.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Excepciones {
    /// Aún no vencieron: se pasan a `--ignore`.
    pub vigentes: Vec<String>,
    /// Vencieron: vuelven a contar.
    pub vencidas: Vec<String>,
    /// Sin fecha: se tratan como vencidas.
    pub sin_fecha: Vec<String>,
}

impl Excepciones {
    /// Argumentos `--ignore <id>` para `cargo audit`.
    pub fn argumentos(&self) -> Vec<String> {
        self.vigentes.iter().flat_map(|id| ["--ignore".to_owned(), id.clone()]).collect()
    }

    /// ¿Alguna necesita una decisión? Se dice aunque no bloquee.
    pub fn avisos(&self) -> Vec<String> {
        let mut salida = Vec::new();
        for id in &self.vencidas { salida.push(format!("excepción {id} vencida: vuelve a contar")); }
        for id in &self.sin_fecha { salida.push(format!("excepción {id} sin VENCE: se trata como vencida")); }
        salida
    }
}

/// Fecha local `AAAA-MM-DD`.
///
/// [por que local y no UTC] Una excepción vence «el día 30» para quien la escribió; con UTC se
/// adelantaría o atrasaría según la hora y el día del juicio cambiaría dos veces al año.
pub fn hoy() -> String {
    let segundos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let dias = i64::try_from(segundos / 86_400).unwrap_or(0);
    // Algoritmo de Howard Hinnant: días desde la época a fecha civil, sin dependencias.
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let aoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096).div_euclid(365);
    let yoe = aoe - era * 400;
    let doy = doe - (365 * aoe + aoe / 4 - aoe / 100);
    let mp = (5 * doy + 2).div_euclid(153);
    let dia = doy - (153 * mp + 2).div_euclid(5) + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let anio = yoe + era * 400 + i64::from(mes <= 2);
    format!("{anio:04}-{mes:02}-{dia:02}")
}

/// Lee el TOML de excepciones. `hoy` en `AAAA-MM-DD`; la comparación es lexicográfica.
pub fn leer(toml: &str, hoy: &str) -> Excepciones {
    let mut r = Excepciones::default();
    let mut comentarios: Vec<&str> = Vec::new();
    let mut tras_id = false;
    for linea in toml.lines() {
        let t = linea.trim();
        // Una línea en blanco cierra el grupo: ningún comentario anterior presta su VENCE.
        if t.is_empty() { comentarios.clear(); tras_id = false; continue; }
        if let Some(_c) = t.strip_prefix('#') {
            // Un comentario tras un id abre otro grupo, para que el VENCE del primero no se pierda.
            if tras_id { comentarios.clear(); tras_id = false; }
            comentarios.push(t);
            continue;
        }
        let ids = ids_de(t);
        if ids.is_empty() { continue; }
        tras_id = true;
        let vence = comentarios.iter().find_map(|c| fecha_vence(c));
        for id in ids {
            match vence {
                Some(fecha) if hoy < fecha => r.vigentes.push(id),
                Some(_) => r.vencidas.push(id),
                None => r.sin_fecha.push(id),
            }
        }
    }
    r
}

/// Ids RUSTSEC entre comillas de una línea. Solo esa forma pasa a la línea de `cargo audit`.
fn ids_de(linea: &str) -> Vec<String> {
    let mut salida = Vec::new();
    let mut resto = linea;
    while let Some(i) = resto.find("\"RUSTSEC-") {
        let tras = &resto[i + 1..];
        let Some(fin) = tras.find('"') else { break; };
        let candidato = &tras[..fin];
        if es_rustsec(candidato) { salida.push(candidato.to_owned()); }
        resto = &tras[fin..];
    }
    salida
}

/// `RUSTSEC-AAAA-NNNN`, con diez dígitos en total: lo que `cargo audit --ignore` acepta.
fn es_rustsec(id: &str) -> bool {
    let Some(resto) = id.strip_prefix("RUSTSEC-") else { return false; };
    let partes: Vec<&str> = resto.split('-').collect();
    partes.len() == 2
        && partes[0].len() == 4 && partes[0].chars().all(|c| c.is_ascii_digit())
        && partes[1].len() == 4 && partes[1].chars().all(|c| c.is_ascii_digit())
}

/// `AAAA-MM-DD` de un comentario `... VENCE AAAA-MM-DD ...`.
fn fecha_vence(comentario: &str) -> Option<&str> {
    let i = comentario.find("VENCE ")?;
    let resto = comentario[i + 6..].trim_start();
    let fecha = resto.get(..10)?;
    let bien = fecha.len() == 10
        && fecha.as_bytes()[4] == b'-' && fecha.as_bytes()[7] == b'-'
        && fecha.chars().enumerate().all(|(k, c)| k == 4 || k == 7 || c.is_ascii_digit());
    bien.then_some(fecha)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_vencimiento_separa_vigentes_de_vencidas() {
        let toml = r#"
[advisories]
# Aceptado hasta arreglar la migración. VENCE 2027-01-15
ignore = [
    "RUSTSEC-2021-0071",
]
# VENCE 2025-01-01
ignore = ["RUSTSEC-2020-0001"]
"#;
        let e = leer(toml, "2026-12-03");
        assert_eq!(e.vigentes, vec!["RUSTSEC-2021-0071"]);
        assert_eq!(e.vencidas, vec!["RUSTSEC-2020-0001"]);
        assert!(e.sin_fecha.is_empty());
        assert_eq!(e.argumentos(), vec!["--ignore".to_owned(), "RUSTSEC-2021-0071".to_owned()]);
        assert_eq!(e.avisos().len(), 1);
    }

    #[test]
    fn un_id_sin_fecha_cuenta_como_vencido() {
        // Fallo cerrado: una excepción sin caducidad no deja el gate abierto para siempre.
        let e = leer("ignore = [\"RUSTSEC-2019-0002\"]\n", "2026-12-03");
        assert_eq!(e.sin_fecha, vec!["RUSTSEC-2019-0002"]);
        assert!(e.argumentos().is_empty());
    }

    #[test]
    fn el_comentario_cubre_solo_los_ids_de_su_grupo() {
        let toml = "# VENCE 2030-01-01\nignore = [\"RUSTSEC-2021-0001\"]\n\nignore = [\"RUSTSEC-2021-0002\"]\n";
        let e = leer(toml, "2026-12-03");
        assert_eq!(e.vigentes, vec!["RUSTSEC-2021-0001"]);
        assert_eq!(e.sin_fecha, vec!["RUSTSEC-2021-0002"], "la línea en blanco corta el grupo");
    }

    #[test]
    fn solo_pasan_los_ids_con_forma_valida() {
        // Lo que acaba en la línea de órdenes tiene que ser un id, no cualquier cadena.
        let e = leer("ignore = [\"RUSTSEC-2021-0001\"; \"rm -rf /\"]\n", "2026-12-03");
        assert_eq!(e.sin_fecha, vec!["RUSTSEC-2021-0001"]);
        assert!(es_rustsec("RUSTSEC-2021-0071"));
        assert!(!es_rustsec("RUSTSEC-2021-71"));
        assert!(!es_rustsec("rm -rf /"));
    }

    #[test]
    fn la_fecha_de_hoy_tiene_forma_de_fecha() {
        let h = hoy();
        assert_eq!(h.len(), 10, "{h}");
        assert!(h.as_bytes()[4] == b'-' && h.as_bytes()[7] == b'-', "{h}");
    }
}
