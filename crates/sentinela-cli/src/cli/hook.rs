//! Subcomandos de `sentinela hook` (SG-199: gate en el finish).

use clap::Subcommand;

#[derive(Subcommand)]
pub enum HookComando {
    /// Instala `.git/hooks/pre-push` (idempotente), o los hooks globales con `--global`.
    Install {
        /// Repo; por defecto, el directorio actual.
        #[arg(long)]
        raiz: Option<String>,
        /// Instala `pre-commit` y `pre-push` en `~/.config/sentinela/git-hooks` y fija `core.hooksPath`.
        #[arg(long)]
        global: bool,
    },
    /// Comprueba el sello del estado actual (lo llama el hook), o valida los hooks globales.
    Verificar {
        #[arg(long)]
        raiz: Option<String>,
        /// Comprueba que `core.hooksPath` apunta a los hooks globales y que ambos existen.
        #[arg(long)]
        global: bool,
    },
    /// Gate del `pre-commit` global: bloquea `Agente/`/`roadmap.md` sin excepción, `.md` sobre tope y `- [x]`; avisa `git push` con `ahead >= 8`.
    PreCommit {
        /// Repo; por defecto, el directorio actual.
        #[arg(long)]
        raiz: Option<String>,
    },
    /// Gate en el `Stop` de Claude Code: exit 2 con el motivo si falta sello o `check --solo-nuevo` falla.
    StopClaude,
    /// Gate en el `Stop` de Codex: JSON `decision: block` con el motivo si falta sello o hay hallazgos nuevos.
    StopCodex,
    /// Gate al cerrar sesión en OpenCode: JSON `decision: block` o `allow` por stdout.
    StopOpencode,
    /// Hechos de runtime tras un `Edit`/`Write` fallido (PostToolUse de Claude Code): líneas actuales numeradas alrededor del objetivo, o entradas cercanas si falta la ruta.
    PostClaude,
}
