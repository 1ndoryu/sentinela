/*! Índice global de tokens y clases de un árbol: la base de las reglas CSS.

[por que global] `var(--x)` se define en un archivo y se usa en otro; lo mismo una clase. Un índice
por archivo daría un falso positivo por cada cruce.

[por que se construye por archivo y se funde] El motor ya lee y prepara cada archivo en paralelo.
Un índice por pasada sobre el árbol volvería a leerlo entero y en serie; acumular la parte de cada
archivo y fundirla conserva el paralelismo sin releer nada.

[por que las definiciones runtime] `.style.setProperty('--x', v)` es una definición de token
legítima; el nombre literal se indexa igual que un `--x: v` de CSS. También lo es la clave de un
objeto de React (`style={{ '--corte': x }}`): el atributo es un estilo en línea, pero la clave
declara un token que el CSS consume. Un nombre calculado (`` `--${x}` ``) queda invisible, igual
que en VarSense: el tope documentado, no un olvido.

[por que los portadores] Una clase puede viajar por una constante (`const btn = "btn-primary"`) y
usarse en otro archivo. Sin seguirlas, cada clase pasada así se reportaría huérfana.

[por que el estilo en línea también se indexa] El mismo patrón decide qué es un estilo en línea y
cuál es la excepción `setProperty('--…')`. Tenerlo en un solo sitio evita que dos reglas discrepen.

[por que dos vistas] `con_cadenas` (comentarios en blanco, cadenas intactas) es la que hace falta
para lo que vive dentro de una cadena: `setProperty('--x')`, `className="x"`. `codigo` (además las
cadenas en blanco) es la que hace falta para lo que es código: `style={{` y `.style.x =`. Leer los
marcadores de código de `con_cadenas` hacía que el propio fuente de VarSense —cuyas regex llevan
`style={{` como texto— apareciera con 33 estilos en línea que no existen. Ambas vistas conservan
los saltos de línea, así que una se indexa contra la otra por número de línea.

[por que HTML no entra] `descubrir` no considera fuente al HTML, y abrirlo metería todos los `.html`
de un `dist`. El coste es que una clase usada solo en HTML estático parece huérfana. */

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::lenguaje::Lenguaje;
use crate::reglas::apoyo;
use crate::vista::Vista;

/// Una definición de token, con su valor literal si lo tiene.
#[derive(Debug, Clone)]
pub struct Definicion {
    pub ruta: String,
    pub linea: usize,
    /// Bloque de reglas donde se declara (`:root`, `.dark`, `@theme inline`…). Dos valores iguales
    /// en ámbitos distintos son el tema claro y el oscuro, no una duplicación.
    pub ambito: String,
    pub valor: Option<String>,
}

/// Una clase declarada en CSS, con su archivo y línea.
#[derive(Debug, Clone)]
pub struct ClaseCss {
    pub nombre: String,
    pub ruta: String,
    pub linea: usize,
}

/// Una declaración CSS de propiedad normal (no token), para el valor hardcodeado.
#[derive(Debug, Clone)]
pub struct Valor {
    pub ruta: String,
    pub linea: usize,
    pub propiedad: String,
    pub valor: String,
}

/// Un uso de `var(--x)`, para reportarlo si el token no está declarado.
#[derive(Debug, Clone)]
pub struct UsoVar {
    pub ruta: String,
    pub linea: usize,
    pub token: String,
    /// `var(--x, reserva)`: sin declaración el navegador usa la reserva, no rompe.
    pub con_reserva: bool,
}

/// Un estilo en línea escrito desde código, ya descontada la excepción de `setProperty`.
#[derive(Debug, Clone)]
pub struct Inline {
    pub ruta: String,
    pub linea: usize,
}

#[derive(Debug, Default, Clone)]
pub struct Indice {
    /// Tokens declarados (`--x`) y dónde.
    pub tokens: BTreeMap<String, Vec<Definicion>>,
    /// Clases con su definición.
    pub clases: Vec<ClaseCss>,
    /// Usos de `var(--x)` con su línea.
    pub usos: Vec<UsoVar>,
    /// Declaraciones de propiedad normal, para el valor hardcodeado.
    pub valores: Vec<Valor>,
    /// Estilos en línea desde TS/JS.
    pub inline: Vec<Inline>,
    /// Nombres que aparecen en un consumidor (atributo, `classList`, portador).
    pub usadas: BTreeSet<String>,
    /// `"<ruta>:<regla>"` → líneas con `sentinela-ok(<regla>):`, la propia y la siguiente.
    suprimidas: BTreeMap<String, BTreeSet<usize>>,
}

static DEFINICION: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"--([A-Za-z0-9_-]+)\s*:\s*([^;{}]+)")
});
static RUNTIME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r#"setProperty\s*\(\s*['"`](--[A-Za-z0-9_-]+)['"`]"#)
});
/// La misma llamada vista en `codigo`, donde el nombre ya está en blanco: solo queda la invocación.
static LLAMADA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r#"setProperty\s*\(\s*['"`]\s*['"`]"#)
});
/// Clave de un objeto de estilo de React: `'--corte': valor`.
static CLAVE_ESTILO: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r#"['"`](--[A-Za-z0-9_-]+)['"`]\s*:"#)
});
/// Una propiedad de estilo escrita en camelCase: `color`, `paddingTop`, `backgroundColor`.
static PROPIEDAD_ESTILO: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"[A-Za-z][A-Za-z0-9]*\s*:")
});
/// Selector de clase dentro de una línea que abre bloque: `.btn {`, `canvas.planoMesa {`.
/// Un selector puede empezar por la etiqueta (`div.caja`) o colgar de un ancestro; la clase se
/// reconoce en cualquier posición, no solo al principio.
static SELECTOR: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"\.([A-Za-z_][A-Za-z0-9_-]*)")
});
/// Línea que es una propiedad CSS y no un selector: `color: red;` no define la clase `color`.
static PROPIEDAD: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"^\s*[a-zA-Z-]+\s*:")
});
/// Regla de Tailwind v4 que genera el CSS a partir de una clase: `@utility x-*`, `@custom-variant`.
/// El selector lo escribe el compilador, no el archivo, así que aquí no hay clase definida.
static AT_REGLA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"^\s*@[a-zA-Z-]")
});
static USO_VAR: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r"var\(\s*(--[A-Za-z0-9_-]+)"));
/// Una declaración de propiedad dentro de un bloque: `font-size: 14px;`.
static DECLARACION: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"([a-zA-Z-]+)\s*:\s*([^;{}]+)")
});
/// Estilo en línea de React: `style={{ … }}`.
static INLINE_JSX: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r"style\s*=\s*\{\s*\{"));
/// Estilo sobre un nodo: `el.style.color = …`.
static INLINE_DOM: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r"\.style\s*\.\s*[a-zA-Z][A-Za-z0-9]*\s*="));
/// La única escritura del DOM permitida: declarar un token en tiempo de ejecución.
static SET_PROPERTY: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r#"\.style\s*\.\s*setProperty\s*\(\s*['"`]--[A-Za-z0-9_-]+['"`]"#)
});
static TOKEN_CLASE: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r"[A-Za-z_][A-Za-z0-9_-]*"));
static SUPRESION: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r"sentinela-ok\(([a-z0-9-]+)\)\s*:"));

impl Indice {
    /// Suma un archivo ya preparado. Solo CSS y TS/JS aportan algo; el resto se ignora.
    pub fn sumar(&mut self, ruta: &str, vista: &Vista) {
        // La supresión vive en un comentario, que `con_cadenas` tiene en blanco: se busca en el
        // original. El resto de hechos salen de `con_cadenas`, donde un comentario no declara nada.
        self.anotar_supresiones(ruta, &vista.original);
        match vista.lenguaje {
            Lenguaje::Css => self.sumar_css(ruta, &vista.con_cadenas),
            Lenguaje::Ts | Lenguaje::Js => self.sumar_fuente(ruta, &vista.con_cadenas, &vista.codigo),
            _ => {}
        }
    }

    /// Funde la parte de otro archivo, que el motor calcula en paralelo.
    pub fn absorber(&mut self, otro: Self) {
        for (token, definiciones) in otro.tokens {
            self.tokens.entry(token).or_default().extend(definiciones);
        }
        // [por que se ordena] Cada parte viene de un archivo distinto y el paralelismo no garantiza
        // el orden; las reglas de árbol informan la primera aparición y dos pasadas deben coincidir.
        self.clases.extend(otro.clases);
        self.clases.sort_by(|a, b| (&a.ruta, a.linea, &a.nombre).cmp(&(&b.ruta, b.linea, &b.nombre)));
        self.usos.extend(otro.usos);
        self.usos.sort_by(|a, b| (&a.ruta, a.linea, &a.token).cmp(&(&b.ruta, b.linea, &b.token)));
        self.valores.extend(otro.valores);
        self.valores.sort_by(|a, b| (&a.ruta, a.linea, &a.propiedad).cmp(&(&b.ruta, b.linea, &b.propiedad)));
        self.inline.extend(otro.inline);
        self.inline.sort_by(|a, b| (&a.ruta, a.linea).cmp(&(&b.ruta, b.linea)));
        self.usadas.extend(otro.usadas);
        for (clave, lineas) in otro.suprimidas {
            self.suprimidas.entry(clave).or_default().extend(lineas);
        }
    }

    fn sumar_css(&mut self, ruta: &str, texto: &str) {
        let Some(declaracion) = DECLARACION.as_ref() else { return };
        // `texto` es `con_cadenas`: los comentarios ya vienen en blanco, así que `/* .btn { */`
        // no define una clase y un `var(--x)` dentro de un comentario no se reporta.
        let mut ambito = String::new();
        for (i, linea) in texto.split('\n').enumerate() {
            let ln = i + 1;
            if let Some(nuevo) = apertura_de_bloque(linea) { ambito = nuevo; }
            self.anotar_token_css(ruta, ln, &ambito, linea);
            self.anotar_clase(ruta, ln, linea);
            self.anotar_uso_var(ruta, ln, linea);
            self.anotar_declaraciones(ruta, ln, linea, declaracion);
        }
    }

    /// Un `--x: valor` de una línea de CSS, con su valor literal normalizado.
    fn anotar_token_css(&mut self, ruta: &str, ln: usize, ambito: &str, linea: &str) {
        let Some(definicion) = DEFINICION.as_ref() else { return };
        for c in definicion.captures_iter(linea) {
            let (Some(nombre), Some(valor)) = (c.get(1), c.get(2)) else { continue };
            self.tokens.entry(format!("--{}", nombre.as_str())).or_default().push(Definicion {
                ruta: ruta.to_owned(),
                linea: ln,
                ambito: ambito.to_owned(),
                valor: Some(normalizar_valor(valor.as_str())),
            });
        }
    }

    /// Las clases de un selector que abre un bloque en esta línea.
    fn anotar_clase(&mut self, ruta: &str, ln: usize, linea: &str) {
        let Some(selector) = SELECTOR.as_ref() else { return };
        // Solo una línea que abre bloque es un selector. Una propriedad (`margin: 0.5rem`) y una
        // regla de Tailwind (`@utility`) no definen una clase que alguien escriba en `className`.
        if !linea.contains('{') { return; }
        let es_propiedad = PROPIEDAD.as_ref().is_some_and(|r| r.is_match(linea));
        let es_at = AT_REGLA.as_ref().is_some_and(|r| r.is_match(linea));
        if es_propiedad || es_at { return; }
        for c in selector.captures_iter(linea) {
            let Some(nombre) = c.get(1) else { continue };
            self.clases.push(ClaseCss { nombre: nombre.as_str().to_owned(), ruta: ruta.to_owned(), linea: ln });
        }
    }

    /// Un `var(--x)` de la línea, para comprobarlo contra el árbol entero.
    fn anotar_uso_var(&mut self, ruta: &str, ln: usize, linea: &str) {
        let Some(uso_var) = USO_VAR.as_ref() else { return };
        for c in uso_var.captures_iter(linea) {
            let Some(nombre) = c.get(1) else { continue };
            // La reserva empieza justo tras el nombre: una coma antes de cerrar el paréntesis.
            let resto = linea.get(nombre.end()..).unwrap_or("");
            self.usos.push(UsoVar {
                ruta: ruta.to_owned(),
                linea: ln,
                token: nombre.as_str().to_owned(),
                con_reserva: resto.trim_start().starts_with(','),
            });
        }
    }

    /// Tokens que el código declara en tiempo de ejecución, solo con nombre literal.
    ///
    /// El nombre va entre comillas, así que se extrae de `texto`; que sea una llamada y no una
    /// cadena que hable de una lo decide `codigo`.
    fn anotar_runtime(&mut self, ruta: &str, ln: usize, texto: &str, codigo: &str) {
        let Some(runtime) = RUNTIME.as_ref() else { return };
        // La llamada se escribe como código; el nombre, entre comillas. Basta con que la vista de
        // código vea la llamada: entonces la mención de `texto` no es una cadena que hable de una.
        let Some(llamada) = LLAMADA.as_ref() else { return };
        if !llamada.is_match(codigo) { return; }
        for nombre in runtime.captures_iter(texto).filter_map(|c| c.get(1)) {
            self.tokens.entry(nombre.as_str().to_owned()).or_default().push(Definicion {
                ruta: ruta.to_owned(),
                linea: ln,
                ambito: String::new(),
                valor: None,
            });
        }
    }

    /// Tokens declarados como clave de un objeto de estilo de React.
    fn anotar_clave_estilo(&mut self, ruta: &str, ln: usize, linea: &str) {
        let Some(clave) = CLAVE_ESTILO.as_ref() else { return };
        for nombre in clave.captures_iter(linea).filter_map(|c| c.get(1)) {
            self.tokens.entry(nombre.as_str().to_owned()).or_default().push(Definicion {
                ruta: ruta.to_owned(),
                linea: ln,
                ambito: String::new(),
                valor: None,
            });
        }
    }

    /// Guarda las declaraciones de la línea que no son un token y tienen valor.
    fn anotar_declaraciones(&mut self, ruta: &str, ln: usize, linea: &str, declaracion: &Regex) {
        for c in declaracion.captures_iter(linea) {
            let (Some(propiedad), Some(valor)) = (c.get(1), c.get(2)) else { continue };
            // `--x: v` ya es token; `a:hover {` deja el valor vacío y no es una declaración.
            let valor = valor.as_str().trim();
            if propiedad.as_str().starts_with('-') || valor.is_empty() { continue; }
            self.valores.push(Valor {
                ruta: ruta.to_owned(),
                linea: ln,
                propiedad: propiedad.as_str().to_ascii_lowercase(),
                valor: normalizar_valor(valor),
            });
        }
    }

    fn sumar_fuente(&mut self, ruta: &str, texto: &str, codigo: &str) {
        // `codigo` decide lo que es código de verdad (`style={{`, `.style.x =`): un `style={{`
        // escrito dentro de una cadena —el fuente de VarSense lo lleva en sus propias regex— no
        // es un estilo escrito. `texto` aporta lo que vive en una cadena (`setProperty('--x')` y
        // los nombres de clase de un `className="…"`).
        let lineas_codigo: Vec<&str> = codigo.split('\n').collect();
        let lineas_texto: Vec<&str> = texto.split('\n').collect();
        for (i, (linea, codigo)) in lineas_texto.iter().zip(&lineas_codigo).enumerate() {
            let ln = i + 1;
            self.anotar_runtime(ruta, ln, linea, codigo);
            let siguientes = &lineas_texto[i.saturating_add(1)..];
            let prohibido = es_inline_prohibido(codigo, linea, siguientes);
            // La clave `--x` de un objeto de estilo declara un token aunque el estilo esté
            // permitido: es la definición runtime que luego `var(--x)` consume.
            if prohibido || INLINE_JSX.as_ref().is_some_and(|r| r.is_match(codigo)) {
                self.anotar_clave_estilo(ruta, ln, linea);
            }
            if prohibido {
                self.inline.push(Inline { ruta: ruta.to_owned(), linea: ln });
            }
        }
        for clase in consumidores(texto) {
            self.usadas.insert(clase);
        }
    }

    /// Anota las líneas con una supresión, para que las reglas de árbol también la respeten.
    fn anotar_supresiones(&mut self, ruta: &str, texto: &str) {
        let Some(supresion) = SUPRESION.as_ref() else { return };
        for (i, linea) in texto.split('\n').enumerate() {
            let ln = i + 1;
            for c in supresion.captures_iter(linea) {
                let Some(regla) = c.get(1) else { continue };
                // `apoyo::suprimida` mira la línea y la anterior: se anotan ambas.
                self.suprimidas.entry(format!("{ruta}:{}", regla.as_str())).or_default().extend([ln, ln + 1]);
            }
        }
    }

    /// ¿Este hallazgo está callado por `sentinela-ok(<regla>): <motivo>`?
    pub fn suprimida(&self, ruta: &str, regla: &str, linea: usize) -> bool {
        self.suprimidas.get(&format!("{ruta}:{regla}")).is_some_and(|l| l.contains(&linea))
    }

    /// ¿Este token está declarado en algún archivo del árbol?
    pub fn declarado(&self, nombre: &str) -> bool {
        self.tokens.contains_key(nombre)
    }

    /// ¿El árbol declara algún token? Sin tokens, el valor hardcodeado no tiene contra qué comparar.
    pub fn hay_tokens(&self) -> bool { !self.tokens.is_empty() }
}

/// Normaliza un valor literal para comparar: sin espacios de más y en minúsculas.
pub fn normalizar_valor(valor: &str) -> String {
    valor.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase()
}

/// El ámbito del bloque que abre la línea (`:root {`, `.dark {`, `@theme inline {`), si abre uno.
///
/// [por que basta el último que abre] Un token vive en el bloque más interno que lo envuelve, y
/// los tokens se declaran en bloques de primer nivel. Seguir la llave de cierre para volver al
/// anterior añadiría estado sin cambiar el ámbito de ningún token real.
fn apertura_de_bloque(linea: &str) -> Option<String> {
    let t = linea.trim();
    let (cabecera, _) = t.split_once('{')?;
    let cabecera = cabecera.trim();
    // Un `{` dentro de una declaración (`--x: { }`) no abre un ámbito de tokens.
    if cabecera.is_empty() || cabecera.contains(':') { return None; }
    Some(cabecera.to_owned())
}

/// ¿La línea escribe un estilo en línea que no es la excepción de `setProperty('--…')`?
///
/// `codigo` decide si hay un estilo escrito; `texto` decide si la escritura es el token de
/// `setProperty`, cuyo nombre vive entre comillas y `codigo` tiene en blanco.
/// ¿La línea escribe un estilo en línea que no es declarar tokens?
///
/// `codigo` decide si hay un estilo escrito; `texto` decide si la escritura es el token de
/// `setProperty`, cuyo nombre vive entre comillas y `codigo` tiene en blanco. `siguientes` son las
/// líneas de código que vienen después: un `style={{` cierra en otra línea tan a menudo como en
/// la misma, y la declaración de tokens hay que leerla donde está.
fn es_inline_prohibido(codigo: &str, texto: &str, siguientes: &[&str]) -> bool {
    let jsx = INLINE_JSX.as_ref().is_some_and(|r| r.is_match(codigo));
    let dom = INLINE_DOM.as_ref().is_some_and(|r| r.is_match(codigo));
    if !jsx && !dom { return false; }
    // `setProperty('--x', v)` es la vía declarativa de un token: se permite.
    if SET_PROPERTY.as_ref().is_some_and(|r| r.is_match(texto)) { return false; }
    // Un estilo que solo declara tokens no esquiva el sistema: lo alimenta. `style={{ '--alt': h }}`
    // es la forma normal de pasarle medidas a un componente. Las claves `--x` viven en cadenas, así
    // que la declaración se lee del texto con cadenas, no de `codigo` (donde están en blanco).
    let mut declaracion = codigo_tras_jsx(texto).to_owned();
    if jsx {
        // Solo siguen las líneas mientras el objeto de estilo esté abierto: si cierra en esta
        // línea, lo de abajo es otro elemento y sus propiedades no son de este estilo.
        let mut profundidad = profundidad_tras_jsx(codigo);
        for linea in siguientes.iter().take(6) {
            if profundidad <= 0 { break; }
            declaracion.push('\n');
            declaracion.push_str(linea);
            profundidad += profundidad_de(linea);
        }
    }
    // Declarar solo tokens está permitido; cualquier propiedad normal es el estilo en línea.
    !(jsx && solo_tokens(&declaracion))
}

/// Profundidad de llaves abiertas al final de la línea, contada desde el `style`.
fn profundidad_tras_jsx(codigo: &str) -> isize {
    let desde = codigo.find("style").unwrap_or(0);
    codigo.get(desde..).map(profundidad_de).unwrap_or(0)
}

fn profundidad_de(linea: &str) -> isize {
    let mut d = 0isize;
    for c in linea.chars() {
        match c { '{' => d += 1, '}' => d -= 1, _ => {} }
    }
    d
}

/// El texto que sigue a `style` en la línea: las propiedades declaradas, no el atributo.
fn codigo_tras_jsx(codigo: &str) -> &str {
    match codigo.find("style") {
        Some(i) => codigo.get(i..).unwrap_or(""),
        None => codigo,
    }
}

/// ¿Lo declarado son solo tokens: alguna clave `--x` y ninguna propiedad normal?
fn solo_tokens(declaracion: &str) -> bool {
    let Some(clave) = CLAVE_ESTILO.as_ref() else { return false };
    if !clave.is_match(declaracion) { return false; }
    let sin_tokens = clave.replace_all(declaracion, "");
    !PROPIEDAD_ESTILO.as_ref().is_some_and(|r| r.is_match(&sin_tokens))
}

/// Nombres de clase que el archivo menciona como consumo: atributo, `classList` o portador.
///
/// Un marcador abre una región: el `className` de una línea, y el cuerpo de una constante
/// portadora (`claseVariante: Record<…> = {`), que sigue en las líneas siguientes hasta el `;`
/// que cierra la declaración. Sin la región, un mapa de variantes —la forma en que React le da
/// una clase a un botón— dejaría huérfanas todas sus clases.
fn consumidores(texto: &str) -> Vec<String> {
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

/// Suma los nombres de las cadenas de la línea.
fn anotar_literales(linea: &str, token: &Regex, salida: &mut Vec<String>) {
    for trozo in literales(linea) {
        salida.extend(token.find_iter(trozo).map(|m| m.as_str().to_owned()));
    }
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

/// Marcadores de consumo de una clase: atributo, `className`, `classList`, `setAttribute` y los
/// ayudantes que reciben nombres de clase (`clsx`, `classNames`, `cn`, `createElement` y las
/// fábricas de elementos tipo `el`). Sin ellos, la clase se reportaba huérfana aunque se usara.
static AYUDANTE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    // `\b` para que `label(` no cuente como `el(`: el nombre del ayudante va entero.
    apoyo::compilar(r"\b(clsx|classNames|createElement|el)\s*\(")
});

fn es_consumo(linea: &str) -> bool {
    ["class=", "className", "classList.", "setAttribute(\"class\"", "setAttribute('class'"]
        .iter().any(|m| linea.contains(m))
        || AYUDANTE.as_ref().is_some_and(|r| r.is_match(linea))
}

/// ¿La línea abre una constante cuyo nombre sugiere que transporta nombres de clase?
///
/// El nombre no lleva el de la clase (`claseVariante` no contiene `botonPrimario`); lo que indica
/// es que lo que se asigna son clases. Coincide por prefijo/sufijo y camel/snake, así que
/// `clasesBoton`, `claseVariante`, `CLASE_TEXTO` y `estilosPanel` entran.
fn abre_portador(linea: &str) -> bool {
    let t = linea.trim_start();
    let Some(resto) = ["const ", "let ", "var ", "export const "].iter()
        .find_map(|p| t.strip_prefix(p))
    else { return false };
    let igual = resto.find('=').unwrap_or(resto.len());
    let nombre = resto.get(..igual).unwrap_or("").to_ascii_lowercase();
    let nombre = nombre.split(':').next().unwrap_or("").trim();
    ["clase", "cls", "class", "estilo", "style"].iter().any(|m| nombre.contains(m))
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

    /// Un índice con un solo archivo, como lo sumaría el motor.
    fn con_uno(ruta: &str, lenguaje: Lenguaje, texto: &str) -> Indice {
        let mut i = Indice::default();
        i.sumar(ruta, &Vista::nueva(lenguaje, texto.to_owned()));
        i
    }

    #[test]
    fn indexa_tokens_css_y_runtime() {
        let mut i = con_uno("a.css", Lenguaje::Css, ":root {
  --color: #fff;
}
");
        i.sumar("b.tsx", &Vista::nueva(Lenguaje::Ts, "el.style.setProperty('--alto', '2px');
".to_owned()));
        assert!(i.declarado("--color"));
        assert!(i.declarado("--alto"));
        assert!(!i.declarado("--inventado"));
    }

    #[test]
    fn los_comentarios_no_declaran_tokens_ni_clases() {
        let i = con_uno("a.css", Lenguaje::Css, "/* --viejo: 1px; */
.btn { color: red; }
");
        assert!(!i.declarado("--viejo"));
        assert_eq!(i.clases.len(), 1);
    }

    #[test]
    fn la_supresion_vale_para_la_linea_siguiente() {
        let i = con_uno("a.css", Lenguaje::Css,
            "/* sentinela-ok(css-var-indefinida): heredado del tema viejo, se migra en S9 */
.a { color: var(--x); }
");
        assert!(i.suprimida("a.css", "css-var-indefinida", 2));
        assert!(!i.suprimida("a.css", "css-clase-huerfana", 2));
    }

    /// La clase pasada por un ayudante (`clsx`, `createElement`) cuenta como uso.
    #[test]
    fn los_ayudantes_de_clases_cuentan_como_consumo() {
        let i = con_uno("a.tsx", Lenguaje::Ts,
            "const c = clsx('tarjeta', activa && 'activa');\nconst e = createElement('main', 'contenidoEditor');\nconst t = el('div', 'toast-mensaje');\n");
        assert!(i.usadas.contains("tarjeta"));
        assert!(i.usadas.contains("activa"), "las cadenas del ayudante cuentan: {:?}", i.usadas);
        assert!(i.usadas.contains("contenidoEditor"));
        assert!(i.usadas.contains("toast-mensaje"), "la fábrica `el` también: {:?}", i.usadas);
        // `label(` no es el ayudante `el(`.
        let j = con_uno("b.tsx", Lenguaje::Ts, "const x = label('no-es-clase');\n");
        assert!(!j.usadas.contains("no-es-clase"));
    }

    #[test]
    fn set_property_no_es_estilo_en_linea() {
        let i = con_uno("a.ts", Lenguaje::Ts,
            "el.style.setProperty('--alto', '2px');
el.style.color = 'red';
");
        assert_eq!(i.inline.len(), 1);
    }

    #[test]
    fn un_estilo_que_solo_declara_tokens_no_es_estilo_en_linea() {
        let i = con_uno("a.tsx", Lenguaje::Ts,
            "<A style={{ '--alto': `${h}px` }} />\n<B style={{\n  color: 'red',\n}} />\n");
        assert_eq!(i.inline.len(), 1, "el primero solo declara un token; el segundo pinta un color");
        assert_eq!(i.tokens.get("--alto").map(Vec::len), Some(1));
    }
}
