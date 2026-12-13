/*! `sql-interpolado`: una consulta que se arma pegando datos.

[por que dos formas] En TS se concatena o se interpola en la plantilla; en Rust se usa `format!`
con la consulta. Las consultas con `?`/`$1` no cuentan: son las parametrizadas.

[por que mira `con_cadenas`] La consulta vive dentro de la cadena; en `codigo` estaría en blanco. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

/// [por que la forma completa] `update` a secas es un método (`hash.update(...)`), no una sentencia;
/// `select` pelado es un `<select>` o una variable. Solo cuenta la sentencia con su forma.
static SQL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(?i)\b(select\s+.+\s+from|insert\s+into|update\s+\w+\s+set|delete\s+from)\b")
});
static FORMATO: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(format!\s*\(|\.format\s*\(|\+\s*[a-zA-Z_$]|\$\{[^}]+\})")
});

/// ¿La línea mete un dato crudo en la consulta?
///
/// [por que una llamada no cuenta] `${sql(id)}` interpola el resultado de un ayudante que escapa;
/// `${id}` y `"… " + id` meten el valor tal cual. Sin esta distinción, todo código que usa un
/// escapador propio salía como inyección.
fn dato_crudo(linea: &str) -> bool {
    let mut resto = linea;
    while let Some(ini) = resto.find("${") {
        let tras = &resto[ini + 2..];
        let Some(fin) = tras.find('}') else { break };
        let dentro = tras[..fin].trim();
        let es_llamada = dentro.ends_with(')') && dentro.contains('(');
        if !es_llamada { return true; }
        resto = &tras[fin..];
    }
    // Concatenación con una variable: `… + id`. Un `+` con número o cadena literal no cuenta.
    let mut resto = linea;
    while let Some(pos) = resto.find('+') {
        let tras = resto[pos + 1..].trim_start();
        let primero = tras.chars().next().unwrap_or(' ');
        if primero.is_ascii_alphabetic() || primero == '_' || primero == '$' { return true; }
        resto = &resto[pos + 1..];
    }
    false
}

/// La coincidencia cae dentro de un literal de patrón: es la regla, no una consulta.
fn en_patron(linea: &str, patron: &Regex) -> bool {
    apoyo::en_literal_de_patron(linea, patron.find(linea).map_or(0, |m| m.start()))
}

pub struct SqlInterpolado;

impl Regla for SqlInterpolado {
    fn nombre(&self) -> &'static str { "sql-interpolado" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "Consulta SQL construida por concatenación o formato" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let (Some(sql), Some(formato)) = (SQL.as_ref(), FORMATO.as_ref()) else { return Vec::new() };
        let e = vista.estructura(ruta);
        vista.con_cadenas.split('\n').enumerate()
            .filter(|(i, l)| {
                let ln = i + 1;
                if apoyo::es_definicion_de_patron(l) { return false; }
                !e.en_test(ln)
                    && sql.is_match(l)
                    && !en_patron(l, sql)
                    && formato.is_match(l)
                    && dato_crudo(l)
                    && !apoyo::suprimida(ruta, vista, self.nombre(), ln)
            })
            .map(|(i, _)| Hallazgo::nuevo(self.nombre(), ruta, i + 1,
                "consulta armada con datos; usa parámetros (`?` / `$1`)"))
            .collect()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::regla::Regla;

    fn cuenta(texto: &str) -> usize {
        SqlInterpolado.analizar("a.ts", &Vista::nueva(crate::lenguaje::Lenguaje::Ts, texto.to_owned())).len()
    }

    /// El valor directo es inyección; el resultado de un escapador propio no.
    #[test]
    fn el_escapador_y_la_consulta_parametrizada_callan() {
        assert_eq!(cuenta("const q = `SELECT a FROM b WHERE id = '${id}'`;\n"), 1);
        assert_eq!(cuenta("const q = `SELECT a FROM b WHERE id = '${sql(id)}'`;\n"), 0);
        assert_eq!(cuenta("const q = `SELECT a FROM b WHERE id = ?`;\n"), 0);
        assert_eq!(cuenta("const q = 'SELECT a FROM b WHERE id = ' + id;\n"), 1);
        // Un método llamado `update` no es una sentencia.
        assert_eq!(cuenta("hash.update(`lock:${valor}`);\n"), 0);
        assert_eq!(cuenta("const q = `UPDATE b SET a = '${v}'`;\n"), 1);
    }
}
