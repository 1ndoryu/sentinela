/*! Lee `terminos = [...]` de `privacidad.local.toml` sin cargar un TOML entero.

[por que a mano] El archivo es una sola lista de cadenas y lo escribe la usuaria, que no necesita
cumplir el formato completo; además solo lo lee este módulo, en el portátil. Un lector de un solo
caso evita que un TOML incompleto deje el detector sin reglas privadas sin avisar.

Formato aceptado:
```toml
terminos = [
  "dev66",
  "productora-x",  # comentario
]
```
y también `terminos = ["a", "b"]` en una línea. Los comentarios `#` se cortan; un `#` dentro de una
cadena no, porque se respeta el entrecomillado. */

use std::path::Path;

/// Términos privados del archivo. Sin archivo, vacío: el detector sigue con las genéricas.
pub fn terminos(ruta: &Path) -> anyhow::Result<Vec<String>> {
    let Ok(texto) = std::fs::read_to_string(ruta) else { return Ok(Vec::new()); };
    Ok(terminos_de_texto(&texto))
}

/// Términos de un texto en ese formato.
pub fn terminos_de_texto(texto: &str) -> Vec<String> {
    let mut salida = Vec::new();
    let mut dentro = false;
    for linea in texto.lines() {
        let limpia = sin_comentario(linea);
        let t = limpia.trim();
        if !dentro {
            let Some(resto) = t.strip_prefix("terminos") else { continue; };
            let Some(resto) = resto.trim_start().strip_prefix('=') else { continue; };
            dentro = true;
            salida.extend(cadenas(resto));
            if resto.contains(']') { dentro = false; }
            continue;
        }
        salida.extend(cadenas(t));
        if t.contains(']') { dentro = false; }
    }
    salida.into_iter().filter(|s| !s.trim().is_empty()).collect()
}

/// Corta un comentario `#` que no esté dentro de una cadena.
fn sin_comentario(linea: &str) -> &str {
    let mut comillas: Option<char> = None;
    for (i, c) in linea.char_indices() {
        match c {
            '"' | '\'' if comillas == Some(c) => comillas = None,
            '"' | '\'' if comillas.is_none() => comillas = Some(c),
            '#' if comillas.is_none() => return &linea[..i],
            _ => {}
        }
    }
    linea
}

/// Cadenas entre comillas de un fragmento.
fn cadenas(texto: &str) -> Vec<String> {
    let mut salida = Vec::new();
    let mut resto = texto;
    while let Some(i) = resto.find(['"', '\'']) {
        let comilla = resto.as_bytes()[i] as char;
        let tras = &resto[i + 1..];
        let Some(fin) = tras.find(comilla) else { break; };
        salida.push(tras[..fin].to_owned());
        resto = &tras[fin + 1..];
    }
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn una_lista_en_varias_lineas_con_comentarios() {
        let texto = "# hosts del área\nterminos = [\n  \"dev66\",  # el taller\n  'productora-x',\n]\n";
        assert_eq!(terminos_de_texto(texto), vec!["dev66", "productora-x"]);
    }

    #[test]
    fn una_lista_en_una_linea() {
        assert_eq!(terminos_de_texto("terminos = [\"a\", \"b\"]"), vec!["a", "b"]);
    }

    #[test]
    fn el_almohadilla_dentro_de_una_cadena_no_es_comentario() {
        assert_eq!(terminos_de_texto("terminos = [\"c#d\"]"), vec!["c#d"]);
    }

    #[test]
    fn sin_la_clave_no_hay_terminos() {
        // Otras claves no aportan términos; lo que no es la lista se ignora.
        assert!(terminos_de_texto("otra = [\"x\"]\n").is_empty());
    }
}
