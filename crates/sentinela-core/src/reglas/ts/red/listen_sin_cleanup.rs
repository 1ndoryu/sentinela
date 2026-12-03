/*! `listen-sin-cleanup`: un servidor o un emisor que escucha para siempre.

[por que no lo cubre `useeffect-sin-cleanup`] Aquel es de React; este es de Node y de cualquier
objeto emisor: `app.listen`, `server.on('error')`, `emitter.on(...)`, `process.on(...)`. En un
archivo de arranque una suscripción sin retirar es correcta (vive lo que el proceso), por eso se
exime el punto de entrada.

Se marca cuando el archivo escucha y **nunca** retira (`off`/`removeListener`/`removeAllListeners`
en cualquier parte), y solo si el archivo no es el arranque del proceso. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

static ESCUCHA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r#"\.(on|addListener|once)\s*\(\s*['"`]"#)
});
static RETIRA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"\.(off|removeListener|removeAllListeners|removeEventListener)\s*\(")
});

/// Archivos que son la vida del proceso: allí escuchar sin retirar es lo correcto.
fn es_arranque(ruta: &str) -> bool {
    let archivo = ruta.replace('\\', "/").rsplit('/').next().unwrap_or("").to_ascii_lowercase();
    ["main.ts", "main.js", "index.ts", "index.js", "server.ts", "server.js", "app.ts", "app.js"]
        .contains(&archivo.as_str())
}

pub struct ListenSinCleanup;

impl Regla for ListenSinCleanup {
    fn nombre(&self) -> &'static str { "listen-sin-cleanup" }
    fn familia(&self) -> Familia { Familia::Ts }
    fn descripcion(&self) -> &'static str { "Suscripción a eventos que nunca se retira" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        if es_arranque(ruta) { return Vec::new(); }
        let (Some(escucha), Some(retira)) = (ESCUCHA.as_ref(), RETIRA.as_ref()) else { return Vec::new() };
        let e = vista.estructura(ruta);
        let lineas = apoyo::lineas_codigo(vista);
        // Si el archivo retira en algún sitio, se da por manejado: contar pares exigiría flujo real.
        if apoyo::alguna(&lineas, 0, lineas.len().saturating_sub(1), retira) { return Vec::new(); }
        lineas.iter().enumerate()
            .filter(|(i, l)| {
                let ln = i + 1;
                !e.en_test(ln) && !apoyo::es_definicion_de_patron(l) && escucha.is_match(l)
                    && !apoyo::suprimida(ruta, vista, self.nombre(), ln)
            })
            .map(|(i, _)| Hallazgo::nuevo(self.nombre(), ruta, i + 1,
                "suscripción sin retirada; guarda el retorno y llama a `off`"))
            .collect()
    }
}
