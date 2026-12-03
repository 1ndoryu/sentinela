/*! `shell-interpolado`: un comando de shell armado con datos.

[por que exige las dos cosas] Lanzar `git status` con argumentos literales es normal; lanzar
`sh -c` con una cadena que trae una variable es una inyección de comandos. Solo cuenta cuando hay
shell del sistema **y** interpolación en la misma línea. */

use std::sync::LazyLock;

use regex::Regex;

use crate::hallazgo::Hallazgo;
use crate::regla::{Familia, Regla};
use crate::reglas::apoyo;
use crate::vista::Vista;

/// El binario de shell aparece en la línea, con o sin ruta (`"sh"`, `/bin/bash`, `cmd.exe`).
static SHELL_SISTEMA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r#"(?i)["'/(]?(sh|bash|dash|zsh|cmd(\.exe)?|powershell|pwsh)["')]?$|["'](sh|bash|cmd)"#)
});
/// El flag `-c`: la cadena que se interpreta como programa.
static FLAG_C: LazyLock<Option<Regex>> = LazyLock::new(|| apoyo::compilar(r#"(?i)["']?-c["']?"#));
static INTERPOLACION: LazyLock<Option<Regex>> = LazyLock::new(|| {
    apoyo::compilar(r"(\$\{|\+\s*[a-zA-Z_$]|format!|\.arg\([^)]*[a-zA-Z_])")
});

pub struct ShellInterpolado;

impl Regla for ShellInterpolado {
    fn nombre(&self) -> &'static str { "shell-interpolado" }
    fn familia(&self) -> Familia { Familia::Universal }
    fn descripcion(&self) -> &'static str { "Comando de shell con datos interpolados" }

    fn analizar(&self, ruta: &str, vista: &Vista) -> Vec<Hallazgo> {
        let (Some(shell), Some(flag_c), Some(interp)) =
            (SHELL_SISTEMA.as_ref(), FLAG_C.as_ref(), INTERPOLACION.as_ref())
        else {
            return Vec::new();
        };
        let e = vista.estructura(ruta);
        vista.con_cadenas.split('\n').enumerate()
            .filter(|(i, l)| {
                let ln = i + 1;
                if apoyo::es_definicion_de_patron(l) { return false; }
                !e.en_test(ln)
                    && shell.is_match(l)
                    && flag_c.is_match(l)
                    && interp.is_match(l)
                    && !apoyo::suprimida(ruta, vista, self.nombre(), ln)
            })
            .map(|(i, _)| Hallazgo::nuevo(self.nombre(), ruta, i + 1,
                "shell con datos interpolados; pasa argumentos separados o usa una allowlist"))
            .collect()
    }
}
