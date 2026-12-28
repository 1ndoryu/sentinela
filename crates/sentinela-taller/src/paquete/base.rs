/*! Base de datos por rama en el taller: crearla si falta y clonarle el esquema.

[por que por rama] Dos ramas del mismo paquete comparten nombre y se pisarían las tablas; el
sufijo de rama las separa sin tocar la base de trabajo de `main` (decisión 2026-10-14).

[por que clonar el esquema en vez de migrar] Los tests de base viva fallaban con «no existe la
relación» porque la base de rama nacía vacía. Se copia el esquema de la base de trabajo, ya
migrada y sincronizada por el `up`, y se aplica la semilla que declare el proyecto. Solo si la
base está vacía: si ya tiene tablas, manda lo que hay.

[por que `psql` por el socket] El rol `dev` entra por socket Unix con autenticación peer: no hay
contraseña que escribir ni que pueda acabar en un log. */

use crate::cita::cita;
use crate::taller::BaseDatos;

/// Orden que crea la base si no existe. Idempotente y entre paréntesis: si el `psql` falla, no
/// se crea nada y el `&&` posterior corta el arranque.
///
/// [por que el nombre no entra en un `WHERE datname='…'`] Iba dentro de una cadena SQL citada para
/// bash, y ahí se cruzan dos niveles de comillas: el escapado de shell convertía la consulta en
/// texto distinto del esperado. La lista de bases se pide sin parámetros y se compara con `grep -x`,
/// que trata el nombre como dato literal. Solo `CREATE DATABASE` lo interpola, y como identificador
/// entre comillas dobles, con las comillas internas quitadas.
pub fn orden_crear(bd: &BaseDatos, nombre: &str) -> String {
    let nombre = nombre.trim();
    let psql = |db: &str, sql: &str| format!(
        "psql -h {} -U {} -d {db} -v ON_ERROR_STOP=1 -qtAc {}",
        cita(&bd.socket), cita(&bd.usuario), cita(sql),
    );
    // sentinela-ok(sql-interpolado): el `SELECT` es literal; el nombre se compara con `grep -qF` como dato.
    let existe = format!("{} | grep -qxF -- {}", psql("postgres", "SELECT datname FROM pg_database"), cita(nombre));
    // sentinela-ok(sql-interpolado): `CREATE DATABASE` no admite parámetros; el nombre va entre comillas.
    let crear = psql("postgres", &format!("CREATE DATABASE \"{}\"", nombre.replace('"', "")));
    format!("( {existe} || {crear} )")
}

/// Orden que, solo si la base de rama está vacía, copia el esquema de `base` y aplica `semilla`.
pub fn orden_preparar(bd: &BaseDatos, nombre: &str, base: &str, semilla: Option<&str>) -> String {
    let psql = |db: &str, extra: &str| format!(
        "psql -h {} -U {} -d {} -v ON_ERROR_STOP=1 -q {extra}",
        cita(&bd.socket), cita(&bd.usuario), cita(db),
    );
    // sentinela-ok(sql-interpolado): la consulta es literal; el format! de al lado arma el comando psql
    let tablas = "SELECT count(*) FROM information_schema.tables WHERE table_schema='public'";
    let vacia = format!("[ \"$({})\" = 0 ]", psql(nombre, &format!("-qtAc {}", cita(tablas))));
    let clon = format!(
        "pg_dump -h {} -U {} --schema-only --no-owner --no-acl {} | {}",
        cita(&bd.socket), cita(&bd.usuario), cita(base), psql(nombre, "-f -"),
    );
    let pasos = match semilla {
        Some(s) => format!("{clon} && {}", psql(nombre, &format!("-f {}", cita(s)))),
        None => clon,
    };
    format!("if {vacia}; then {pasos}; fi")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn bd() -> BaseDatos {
        BaseDatos { usuario: "dev".into(), socket: "/var/run/postgresql".into(), pg_dump_local: None }
    }

    #[test]
    fn la_creacion_es_idempotente_y_citada() {
        let o = orden_crear(&bd(), "giro_api_feat_x");
        assert!(o.contains("SELECT datname FROM pg_database"), "{o}");
        assert!(o.contains("grep -qxF -- 'giro_api_feat_x'"), "{o}");
        assert!(o.contains("CREATE DATABASE \"giro_api_feat_x\""), "{o}");
        assert!(o.starts_with("( "), "{o}");
    }

    #[test]
    fn la_comilla_del_nombre_no_rompe_la_orden() {
        // El nombre viene validado (`[a-z0-9_]`), pero la defensa no depende de eso: las comillas
        // dobles salen de `CREATE DATABASE` y el nombre nunca llega a un `WHERE`.
        let o = orden_crear(&bd(), "x'; DROP DATABASE y; --");
        assert!(!o.contains("datname='"), "{o}");
        // El nombre vive dentro de un token de bash: su comilla simple se cierra y se escapa, así que
        // no puede terminar la cadena SQL ni abrir una segunda orden.
        assert!(o.contains(r"'\''"), "{o}");
        assert_eq!(o.matches("CREATE DATABASE").count(), 1, "{o}");
    }

    #[test]
    fn preparar_solo_si_esta_vacia() {
        let o = orden_preparar(&bd(), "rama", "trabajo", Some("/tmp/semilla.sql"));
        assert!(o.starts_with("if [ \"$("), "{o}");
        assert!(o.contains("--schema-only"), "{o}");
        assert!(o.contains("-f /tmp/semilla.sql") || o.contains("-f '/tmp/semilla.sql'"), "{o}");
    }
}
