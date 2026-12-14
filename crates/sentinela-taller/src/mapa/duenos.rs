/*! Dueño de cada puerto en el taller: ¿lo escucha nuestro proyecto o alguien más?

[por que existe] Un puerto ocupado por otro proceso no es «ya arriba» ni un arranque: nuestro
servidor fallaría al escuchar y la sonda respondería con la página ajena. El `up` lo pregunta antes
de tocar nada y después de arrancar, y sin datos fiables no da verde.

[por que subir por el árbol de procesos] `ss` solo nombra al oyente. Un `npm run dev` lanzado desde
`tmux` es nieto del panel; comparar solo el PID diría «ajeno» y el `up` se negaría a arrancar un
proyecto sano. Se sube hasta el PID del panel de `tmux` y se mira además el directorio de trabajo. */

use crate::comandos;
use crate::config::Ajustes;
use crate::transporte;

/// Quién escucha un puerto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quien {
    Nuestro,
    Ajeno,
    Libre,
}

/// Una línea de [`comandos::orden_duenos`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dueno {
    pub puerto: u16,
    pub quien: Quien,
    pub pid: Option<u32>,
    pub cmd: String,
}

/// Interpreta `<puerto> <nuestro|ajeno|libre> <pid|-> <cmd>`.
pub fn analizar_duenos(salida: &str) -> Vec<Dueno> {
    salida.lines().map(str::trim).filter(|l| !l.is_empty()).filter_map(|linea| {
        let mut campos = linea.splitn(4, char::is_whitespace);
        let puerto = campos.next()?.parse().ok()?;
        let quien = match campos.next()? {
            "nuestro" => Quien::Nuestro,
            "libre" => Quien::Libre,
            _ => Quien::Ajeno,
        };
        let pid = match campos.next()? {
            "-" => None,
            n => n.parse().ok(),
        };
        Some(Dueno { puerto, quien, pid, cmd: campos.next().unwrap_or("").trim().to_owned() })
    }).collect()
}

/// Pregunta al taller quién ocupa esos puertos. `Err` si la respuesta no cubre todos.
pub fn duenos(ajustes: &Ajustes, proyecto: &str, puertos: &[u16], dir_remoto: &str) -> anyhow::Result<Vec<Dueno>> {
    if puertos.is_empty() { return Ok(Vec::new()); }
    let salida = transporte::correr(&ajustes.host, &comandos::orden_duenos(proyecto, puertos, dir_remoto), &[], ajustes)?;
    if salida.codigo != 0 {
        anyhow::bail!("no se pudo leer el dueño de los puertos en {}: {}", ajustes.host, salida.stderr.trim());
    }
    let lineas = analizar_duenos(&salida.stdout);
    // Una línea que falte podría ser un puerto ajeno sin ver: se trata como fallo, no como libre.
    if lineas.len() != puertos.len() {
        anyhow::bail!("salida inesperada al leer dueños ({}/{} puertos)", lineas.len(), puertos.len());
    }
    Ok(lineas)
}

/// Los puertos ocupados por alguien que no es el proyecto.
pub fn ajenos(duenos: &[Dueno]) -> Vec<&Dueno> {
    duenos.iter().filter(|d| d.quien == Quien::Ajeno).collect()
}

/// Frase para el resumen del `up`.
pub fn resumen_ajenos(ajenos: &[&Dueno]) -> String {
    ajenos.iter().map(|a| match a.pid {
        Some(pid) => format!("puerto {} lo ocupa pid {pid} ({}), no el proyecto", a.puerto, a.cmd),
        None => format!("puerto {} lo ocupa un proceso ajeno (pid no visible)", a.puerto),
    }).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cada_linea_se_descompone() {
        let d = analizar_duenos("3100 nuestro 42 node server.js\n3101 ajeno - (pid no visible)\n3102 libre - -\n");
        assert_eq!(d.len(), 3);
        assert_eq!((d[0].quien, d[0].pid), (Quien::Nuestro, Some(42)));
        assert_eq!(d[1].quien, Quien::Ajeno);
        assert_eq!(d[2].quien, Quien::Libre);
        assert_eq!(d[0].cmd, "node server.js");
    }

    #[test]
    fn solo_lo_ajeno_cuenta() {
        let d = analizar_duenos("1 nuestro 9 x\n2 ajeno 5 y\n3 libre - -\n");
        let a = ajenos(&d);
        assert_eq!(a.len(), 1);
        assert!(resumen_ajenos(&a).contains("puerto 2 lo ocupa pid 5"));
    }
}
