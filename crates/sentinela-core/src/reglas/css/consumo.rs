/*! Qué nombres de clase consume un archivo fuente.

[por que separado del índice] El índice acumula hechos de todo el árbol (tokens, clases, usos); esto
es una sola pasada por un archivo que decide qué cadenas son nombres de clase. Vivía junto y hacía
que `indice.rs` no cupiera en el presupuesto de tamaño del propio taller.

[por que las regiones] Un marcador abre una región: el `className` de una línea, y el cuerpo de una
constante portadora (`claseVariante: Record<…> = {`) o de una función que devuelve clases
(`claseEstado(…)`), que sigue en las líneas siguientes hasta cerrar. Sin la región, un mapa de
variantes —la forma en que React le da una clase a un botón— dejaría huérfanas todas sus clases. */

use std::sync::LazyLock;

use regex::Regex;

use crate::reglas::apoyo;

static TOKEN_CLASE: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r"[A-Za-z_][A-Za-z0-9_-]*"));

/// Marcadores de consumo de una clase: atributo, `className`, `classList`, `setAttribute` y los
/// ayudantes que reciben nombres de clase (`clsx`, `classNames`, `cn`, `createElement` y las
/// fábricas de elementos tipo `el`). Sin ellos, la clase se reportaba huérfana aunque se usara.
static AYUDANTE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    // `\b` para que `label(` no cuente como `el(`: el nombre del ayudante va entero.
    apoyo::compilar(r"\b(clsx|classNames|createElement|el)\s*\(")
});

/// Nombres de clase que el archivo menciona como consumo: atributo, `classList` o portador.
pub fn consumidores(texto: &str) -> Vec<String> {
    let Some(token) = TOKEN_CLASE.as_ref() else { return Vec::new() };
    let mut salida = Vec::new();
    // Llaves abiertas del portador en curso; 0 es «ningún portador».
    let mut portador = 0usize;
    for linea in texto.split('\n') {
        let consumo = es_consumo(linea);
        if consumo { anotar_literales(linea, token, &mut salida); }
        if abre_portador(linea) { portador = 1; anotar_literales(linea, token, &mut salida); }
        else if portador > 0 { anotar_literales(linea, token, &mut salida); }
        if portador > 0 { portador = siguiente_profundidad(linea, portador); }
    }
    salida
}

/// Prefijos de clase que se completan con una plantilla: `` `toastAccionBtn${variante}` ``.
///
/// Solo dentro de un consumidor (`className`, `clsx`…): un `${` en un texto cualquiera no dice
/// nada de una clase. El prefijo es el último trozo antes del `${`, porque la plantilla puede
/// llevar varias clases (`"a b${x}"` arma `b…`).
pub fn prefijos_de_plantilla(texto: &str) -> Vec<String> {
    let mut salida = Vec::new();
    for linea in texto.split('\n') {
        if !es_consumo(linea) || !linea.contains('$') { continue; }
        for trozo in literales(linea).into_iter().filter(|l| l.contains("${")) {
            let antes = trozo.split("${").next().unwrap_or("");
            let ultimo = antes.split_whitespace().last().unwrap_or("");
            if ultimo.len() >= 4 { salida.push(ultimo.to_owned()); }
        }
    }
    salida
}

/// Suma los nombres de las cadenas de la línea.
fn anotar_literales(linea: &str, token: &Regex, salida: &mut Vec<String>) {
    for trozo in literales(linea) {
        salida.extend(token.find_iter(trozo).map(|m| m.as_str().to_owned()));
    }
}

/// Clases que viajan como una lista en una cadena: `'desktop-menu-bar__item desktop-menu-bar__tema'`.
///
/// [por que cualquier línea] La clase se pasa a una función que no conocemos (`crearBoton('x y')`) o
/// se concatena (`'boton-icono' + extra`); exigir un marcador dejaba esas clases huérfanas. Se
/// acepta la cadena cuyas palabras son todas identificadores CSS, que es la forma de una lista de
/// clases: un mensaje con signos, espacios dobles o URL no entra.
pub fn clases_en_cadena(texto: &str) -> Vec<String> {
    let mut salida = Vec::new();
    for linea in texto.split('\n') {
        for trozo in literales(linea) {
            let partes: Vec<&str> = trozo.split_whitespace().collect();
            if partes.is_empty() || !partes.iter().all(|p| es_identificador_css(p)) { continue; }
            salida.extend(partes.into_iter().map(str::to_owned));
        }
    }
    salida
}

/// ¿La palabra puede ser el nombre de una clase: empieza por letra o `_` y no lleva signos de URL,
/// ruta ni plantilla?
fn es_identificador_css(palabra: &str) -> bool {
    let mut letras = palabra.chars();
    let Some(primera) = letras.next() else { return false };
    if !(primera.is_ascii_alphabetic() || primera == '_') { return false; }
    !palabra.chars().any(|c| matches!(c, '.' | '/' | ':' | '$' | '{' | '}' | '%' | '#' | '*' | ',' | '(' | ')' | '=' | '\'' | '"'))
}

/// Clases nombradas como selector dentro de una cadena: `teclado(lista, ".chip-cuenta")`.
///
/// Es un uso aunque el ayudante no sea de los conocidos: la cadena empieza por `.`, que en este
/// contexto solo puede ser un selector de clase. Una cadena que no empieza por `.` no cuenta.
pub fn selectores(texto: &str) -> Vec<String> {
    let mut salida = Vec::new();
    for linea in texto.split('\n') {
        for trozo in literales(linea) {
            if let Some(clase) = trozo.strip_prefix('.').filter(|c| !c.contains(' ') && !c.contains('/')) {
                salida.push(clase.to_owned());
            }
        }
    }
    salida
}

/// Profundidad de llaves tras la línea, sin bajar de cero: un `}` de más cierra el portador.
fn siguiente_profundidad(linea: &str, actual: usize) -> usize {
    let mut d = actual as isize;
    for c in linea.chars() {
        match c {
            '{' => d += 1,
            '}' => d -= 1,
            _ => {}
        }
    }
    d.max(0) as usize
}

fn es_consumo(linea: &str) -> bool {
    ["class=", "className", "classList.", "setAttribute(\"class\"", "setAttribute('class'",
        "closest(", "querySelector", "getElementsByClassName", ".matches("]
        .iter().any(|m| linea.contains(m))
        || AYUDANTE.as_ref().is_some_and(|r| r.is_match(linea))
}

/// ¿La línea abre una constante o una función cuyo nombre sugiere que transporta nombres de clase?
///
/// El nombre no lleva el de la clase (`claseVariante` no contiene `botonPrimario`); lo que indica
/// es que lo que se asigna son clases. Coincide por prefijo/sufijo y camel/snake, así que
/// `clasesBoton`, `claseVariante`, `CLASE_TEXTO` y `estilosPanel` entran.
fn abre_portador(linea: &str) -> bool {
    let t = linea.trim_start();
    let Some(resto) = ["const ", "let ", "var ", "export const "].iter()
        .find_map(|p| t.strip_prefix(p))
    else {
        // Una función llamada `claseEstado(…)` devuelve nombres de clase: su cuerpo es portador.
        let cabecera = t.strip_prefix("export ").unwrap_or(t);
        if let Some(resto) = cabecera.strip_prefix("function ") {
            let nombre = resto.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect::<String>();
            let n = nombre.to_ascii_lowercase();
            return ["clase", "cls", "class", "estilo", "variante"].iter().any(|m| n.contains(m));
        }
        return false;
    };
    let igual = resto.find('=').unwrap_or(resto.len());
    let nombre = resto.get(..igual).unwrap_or("").to_ascii_lowercase();
    let nombre = nombre.split(':').next().unwrap_or("").trim();
    // [por que también los mapas] Un tamaño o una variante viaja como mapa
    // (`mapaTamano: Record<…> = { sm: 'avatarSm' }`): el nombre no dice «clase» pero lo es.
    ["clase", "cls", "class", "estilo", "style", "mapa", "tamano", "tamaño", "size", "variante", "variant"]
        .iter().any(|m| nombre.contains(m))
}

/// Contenidos de las cadenas de una línea, sin las comillas.
fn literales(linea: &str) -> Vec<&str> {
    let mut salida = Vec::new();
    let b = linea.as_bytes();
    let mut desde = 0usize;
    while let Some(inicio) = (desde..b.len()).find(|i| matches!(b[*i], b'"' | b'\'' | b'`')) {
        let comilla = b[inicio];
        let mut j = inicio + 1;
        while j < b.len() && b[j] != comilla { j += 1; }
        if let Some(trozo) = linea.get(inicio + 1..j) { salida.push(trozo); }
        desde = j + 1;
    }
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_selector_suelto_en_una_cadena_nombra_la_clase() {
        let usadas = selectores("teclado(listaCuentas, \".chip-cuenta\");\n");
        assert!(usadas.contains(&"chip-cuenta".to_owned()), "{usadas:?}");
        assert!(selectores("el.id = 'a.b/c';\n").is_empty(), "un texto con punto no es una clase");
    }

    #[test]
    fn la_lista_de_clases_en_una_cadena_cuenta_como_uso() {
        let usadas = clases_en_cadena("const b = crearBoton('desktop-menu-bar__item desktop-menu-bar__tema');\n");
        assert!(usadas.contains(&"desktop-menu-bar__tema".to_owned()), "{usadas:?}");
        assert!(clases_en_cadena("const u = 'https://api.example.com/v1';\n").is_empty());
    }

    #[test]
    fn un_texto_cualquiera_no_nombra_clases() {
        assert!(consumidores("const motivo = \"sin clases aquí\";\n").is_empty());
    }

    /// Un mapa de tamaños o una función `claseX` transportan clases aunque el nombre no lo diga.
    #[test]
    fn el_portador_se_reconoce_por_su_nombre() {
        assert!(abre_portador("const mapaTamano = { sm: 'avatarSm' };"));
        assert!(abre_portador("const clasesBoton = 'x';"));
        assert!(abre_portador("function claseEstado(x) {"));
        assert!(!abre_portador("const total = 3;"));
    }

    /// `closest(…)` y `querySelector(…)` consumen la clase que llevan en la cadena.
    #[test]
    fn el_selector_por_closest_y_query_cuenta_como_consumo() {
        assert!(es_consumo("const fila = e.closest('.fila');"));
        assert!(es_consumo("const x = document.querySelector('.chip');"));
        assert!(!es_consumo("const y = 3;"));
    }
}
