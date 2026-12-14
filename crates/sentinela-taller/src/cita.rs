/*! Comillas de shell para las órdenes que viajan al taller.

[por que un módulo propio] Una orden remota se arma concatenando textos, y ahí un nombre con
espacio (`PROYECTO TASKS`), una comilla o un `$` deja de ser un dato y pasa a ser sintaxis. Todo
argumento que venga de fuera se cita aquí y en ningún otro sitio: si cada módulo inventara su
escapado, dos de ellos acabarían discrepando y solo uno tendría razón.

[por que comillas simples] Dentro de `'…'` bash no interpreta nada; el único caso es la comilla
simple misma, que se cierra, se escapa y se vuelve a abrir (`'\''`). Es la regla del taller y la
misma que usa `shQuote` de `workspace-manager/scripts/remoto/proceso.mjs`. */

/// Cita un argumento para `bash -c`/`sh -c`. Cadena vacía → `''` (no desaparece).
pub fn cita(valor: &str) -> String {
    let mut salida = String::with_capacity(valor.len() + 2);
    salida.push('\'');
    for c in valor.chars() {
        if c == '\'' { salida.push_str(r"'\''"); } else { salida.push(c); }
    }
    salida.push('\'');
    salida
}

/// Cita solo si hace falta, para que las órdenes se lean como se escribirían a mano.
pub fn cita_si_hace_falta(valor: &str) -> String {
    let simple = !valor.is_empty()
        && valor.chars().all(|c| c.is_ascii_alphanumeric() || "._-/:=@%+,".contains(c));
    if simple { valor.to_owned() } else { cita(valor) }
}

/// Cita una lista de argumentos y los une con espacios.
pub fn unir(argumentos: &[String]) -> String {
    argumentos.iter().map(|a| cita_si_hace_falta(a)).collect::<Vec<_>>().join(" ")
}

/// Cita una ruta remota permitiendo que `$HOME` lo expandal taller.
///
/// [por que] `'$HOME/taller/_bin'` llegaría literal y el binario se publicaría en `./$HOME/...`.
/// Solo se acepta ese prefijo: cualquier otro `$` sería una inyección y se rechaza en vez de
/// adivinar qué quiso decir.
pub fn cita_remota(ruta: &str) -> anyhow::Result<String> {
    let Some(resto) = ruta.strip_prefix("$HOME/") else { return Ok(cita(ruta)); };
    // Dentro de comillas dobles bash expande `$`, `` ` `` y `\`: los tres se rechazan en vez de
    // escaparlos, porque una ruta del taller nunca los necesita y escaparlos invita a olvidarse.
    if resto.contains(['$', '`', '\\', '"']) {
        anyhow::bail!("ruta remota con variable o escape no admitido: {ruta}");
    }
    Ok(format!("\"$HOME/{resto}\""))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_comilla_simple_se_cierra_y_se_escapa() {
        assert_eq!(cita("a'b"), r"'a'\''b'");
        assert_eq!(cita(""), "''");
        assert_eq!(cita("normal"), "'normal'");
    }

    #[test]
    fn solo_se_cita_lo_que_hace_falta() {
        assert_eq!(cita_si_hace_falta("src/main.rs"), "src/main.rs");
        assert_eq!(cita_si_hace_falta("PROYECTO TASKS"), "'PROYECTO TASKS'");
        assert_eq!(cita_si_hace_falta(""), "''");
        // `$` y `;` no son simples: si se colaran, bash los interpretaría.
        assert_eq!(cita_si_hace_falta("a$b"), "'a$b'");
        assert_eq!(cita_si_hace_falta("a;rm -rf"), "'a;rm -rf'");
    }

    #[test]
    fn home_se_expande_en_la_89_y_nada_mas() {
        assert_eq!(cita_remota("$HOME/taller/_bin/x").unwrap_or_default(), "\"$HOME/taller/_bin/x\"");
        assert_eq!(cita_remota("/var/tmp/x").unwrap_or_default(), "'/var/tmp/x'");
        assert!(cita_remota("$HOME/a$b").is_err());
        assert!(cita_remota("$HOME/a`id`").is_err());
        assert!(cita_remota("$HOME/a\"b").is_err());
    }
}
