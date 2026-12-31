# sentinela

[![CI](https://github.com/1ndoryu/sentinela/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1ndoryu/sentinela/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/1ndoryu/sentinela)](https://github.com/1ndoryu/sentinela/releases/latest)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

**Quality gate, command guard and build-workshop control in a single Rust binary.** · [Español](README.md)

`sentinela` analyzes code with lexical rules, protects the agent from destructive commands and
operates a build-and-test workshop: a warm machine with the project replica, an optional local
RAM session on the laptop and a pool of ephemeral machines used when more CPU or GPU is needed.
One binary, no external services for the public profile, `MIT OR Apache-2.0`.

An AI agent writes a lot of code very fast: without a gate the repo fills with duplicates, dead
code and empty tests; without a guard one shell command can delete work; and without a workshop
every Rust build pins the laptop for minutes. `sentinela` covers all three with the same tool:

- **Anti-slop gate:** rules with examples (`sentinela explicar`), motivated exceptions with an
  owner and an expiry date, and a green seal per change fingerprint.
- **Guard:** intercepts `git reset --hard`, direct `ssh`, heavy local builds and legacy tools
  before they run; the human escape hatch is audited.
- **Workshop:** `sentinela cargo` routes every Rust build to the fastest available engine —
  local RAM, warm workshop machine, ephemeral pool — without the agent choosing a machine.
- **Zero-config public profile:** `check`, `reglas`, `explicar`, `problemas`, `alcance`,
  `guardia`, `hook`, `leer`, `privacidad` and `plugin` work with only the binary and a Git repo.

## Download

Public-profile binaries (without the `taller` feature) for Linux x86_64 and Windows x86_64 in
[Releases](https://github.com/1ndoryu/sentinela/releases/latest):

| Platform | File | Verification |
|---|---|---|
| Linux x86_64 | `sentinela-linux-x86_64.tar.gz` | `sha256sum -c sentinela-linux-x86_64.tar.gz.sha256` |
| Windows x86_64 | `sentinela-windows-x86_64.zip` | `Get-FileHash -Algorithm SHA256 sentinela-windows-x86_64.zip` |

Each archive contains the binary, `README.md`, `LICENSE-MIT` and `LICENSE-APACHE`.

## Quick start

Requirements: Rust ≥ 1.89 if you build from source, and Git.

```bash
cargo build --release -p sentinela-cli --no-default-features
./target/release/sentinela --version
./target/release/sentinela check
./target/release/sentinela reglas
./target/release/sentinela explicar archivo-enorme
./target/release/sentinela problemas
./target/release/sentinela guardia comprobar -- git reset --hard
```

That build compiles the public profile without the `taller` feature (on by default); with
`sentinela` on your `PATH`, use it instead of `./target/release/sentinela`. Commands that need
the workshop answer with a clear message and exit code `2`.

## What you can do without configuration

| Command | What it is for |
|---|---|
| `sentinela check [--all]` | Analyzes the repo (or every active project); `0` if clean, `1` if there are findings |
| `sentinela reglas` / `sentinela explicar <rule>` | Lists the rules and explains one with examples |
| `sentinela reglas --para-agentes` | Compact sheet (≤3k tokens) with every rule for an agent's context |
| `sentinela problemas [--proyecto <id>] [--area <dir>] [--todos]` | Checks roadmap, Git, exceptions and debt; `--area` without a project audits the area's `AGENTS*.md` and installed skills; `--todos` adds work in progress and old branches/worktrees |
| `sentinela alcance` | Computes the scope of a change from `git diff` and its fingerprint |
| `sentinela guardia comprobar -- <cmd>` | Evaluates a command before running it (`0` allowed, `75` blocked) |
| `sentinela guardia verificar` | Checks the global hooks, the OpenCode plugin and the Claude/Codex/Antigravity hooks against what this binary would write (`1` if any is outdated) |
| `sentinela guardia on\|off\|estado\|modo <aviso\|bloqueo>` | Enables, disables or queries the local guard |
| `sentinela guardia instalar-<harness>` | Installs the `PreToolUse` hook in Claude Code, Codex, OpenCode or Antigravity |
| `sentinela hook install` / `--global` | Installs the `pre-commit` (protocol limits, `Agente/`/`roadmap.md`) and `pre-push` (seal) hooks |
| `sentinela hook stop-claude\|stop-codex\|stop-opencode` | Finish gate: rejects with the reason and the exact command when the seal is missing, `check --solo-nuevo` fails or protocol invariants remain (roadmap/log/plan limits, `bucle-hito`, `git-sin-push`, `AGENTS*.md`/skill over its limit) |
| `sentinela hook post-claude` | Runtime facts after a failed `Edit`/`Write` (Claude Code PostToolUse): current lines numbered around the target, or nearby directory entries when the path is missing (≤2 KiB) |
| `sentinela leer <file> --tail N` | Reads the last lines without dumping large files into the context |
| `sentinela privacidad --staged` | Checks that what is staged for commit carries no personal data |
| `sentinela plugin [<name>]` | Lists or runs personal plugins declared in `[plugins.<name>]` of `config.toml` |

Exit codes: `0` success, `1` findings or failure, `2` invalid usage or configuration, `75`
deliberate block by the guard or the queue, `76` overflow (routing already moved to the next
engine).

## The workshop: Rust at the speed of the fastest engine

The workshop is the optional layer of `sentinela` (feature `taller`, on by default) that turns
the binary into a build and test accelerator. It is configured in
`~/.config/sentinela/config.toml`; `config/config.global.ejemplo.toml` carries every key,
commented. Full guide: [docs/taller.md](docs/taller.md). Three pieces: the **warm machine** (the
workshop: project replica, build cache and a heavy queue that serializes work; the seal is signed
there), the **local RAM session** (optional RAM disk on the laptop for fast `check`/`clippy`/`test`)
and the **ephemeral pool** (CPU and GPU machines for `--release`, `--ignored`, cold target,
cross-compilation and long batches).

`sentinela cargo <args>` never asks which machine to build on: it decides on its own, in this
order:

1. **Local RAM** — if the session is active and there is free RAM; for fast `check`/`clippy`/`test`.
2. **Warm workshop machine** — under the heavy queue; no quota; the seal is signed there.
3. **Ephemeral CPU pool** — `--release`, `--ignored`, cold target and cross-compilation.
4. **Backup pool** — if the workshop and the main pool are unavailable.
5. **Workshop queue** — if everything is busy, `exit 76` overflows to the next engine; `exit 75`
   is a deliberate block (re-queue as is, do not look for a parallel route).

One heavy build at a time (`sentinela cola` says who holds the turn); a warm cache (`sentinela
precalentar`); `sentinela test` by scope (only what the `git diff` requires; `--completa --motivo`
for the whole suite); `sentinela run --out <file> -- <cmd>` for a one-off heavy command with the
replica up to date; `sentinela close <id> --tarea <ID>` closes a task only with a clean tree, the
task out of the roadmap and a current seal; and the laptop does not compile: the disk guard is
hard (not bypassed by `SENTINELA_PASAR=1`) and rejects a local heavy command with `75` unless
target/cache go to the RAM session.

Observability: `sentinela ruta` (pool snapshot, balance and engine per action; `--vivo` queries
the APIs), `sentinela cola` (heavy queue holder, waits and expirations), `sentinela doctor`
(workshop health), `sentinela uso --motores` (runs, errors, median and p95 per engine),
`sentinela audit` (known vulnerabilities and rule telemetry), `sentinela colab up|status|stop|limpiar`
(ephemeral pool sessions and balance) and `sentinela ram up|down|status|limpiar` (local RAM).

`sentinela docs-sync [--verificar]` copies the area's `AGENTS*.md` and the installed skills to the
workshop (and blocks if any exceeds its size limit); `sentinela respaldo-docs` versions the
protocol and each project's live docs in private GitHub repos (`[respaldo_docs]`) with a local
mirror, character-delta commits, a privacy filter and a fast-forward push.

## Guard: the agent's seat belt

`sentinela guardia` intercepts direct `ssh`, heavy local builds, destructive `git` and legacy
tools on the laptop. The human escape hatch is `SENTINELA_PASAR=1` and is logged in
`guardia-bypass.log`; blocks are logged in `guardia-bloqueos.log`.

- **Hooks:** `sentinela guardia instalar-claude|instalar-codex|instalar-opencode|instalar-antigravity`
  installs the `PreToolUse` hook for that harness (Claude Code, Codex, OpenCode, Antigravity); the
  adapters are idempotent and need no `config.toml`. Claude Code and Codex also get the finish gate
  (`hooks.Stop` → `sentinela hook stop-claude` / `stop-codex`) and the OpenCode plugin hooks it on
  `experimental.idle`: when the code has no seal or `check --solo-nuevo` fails, the agent gets the
  reason and the exact command before finishing. The Claude Code installer also adds
  `hooks.PostToolUse` and `hooks.PostToolUseFailure` with `sentinela hook post-claude` (see the
  command table). Contract, paths, verification and uninstall:
  [docs/integracion-harnesses-externos.md](docs/integracion-harnesses-externos.md). Capy's hook
  plugin lives in [`capy-plugin/`](capy-plugin/): a `beforeTool` hook (matcher `bash`) that sends
  the command to `sentinela guardia hook-claude` and blocks with its reason when it exits `2`;
  save it from a Capy thread with `tools.plugin.save` and add it from the review page.
- **Outdated pieces:** `sentinela guardia verificar` reports which installed pieces differ from what
  this binary would write, and `sentinela self-install` refreshes the ones already installed.
- **Login shells:** `bash -lc` does not read `~/.bashrc`; `scripts/guardia-capy.sh
  instalar|verificar|desinstalar` adds the block to `~/.bash_profile` and the `~/bin/git` wrapper;
  `scripts/guardia.ps1` does the same interception in PowerShell.

## Rules: the anti-slop gate

- `sentinela reglas` lists the rules with their family and what they detect; `sentinela explicar
  <rule>` explains one with examples and how to fix it.
- **One rule = one file** in `crates/sentinela-core/src/reglas/` plus `bueno.<ext>` (no finding)
  and `malo.<ext>` (finding) fixtures in `crates/sentinela-core/tests/fixtures/<rule>/`.
- **Motivated exceptions:** `[[excepcion]]` in the repo's `sentinela.toml`, with `ruta`, `regla`,
  `motivo`, `duenio` and `hasta` (`YYYY-MM-DD`); without a rule, owner or expiry it is rejected,
  and security rules admit no exception. **`.sentinelaignore`** (`.gitignore` syntax) excludes
  foreign or legacy folders.
- **Seal and close:** `sentinela check` and `sentinela test` emit a seal per change fingerprint;
  `sentinela close <id> --tarea <ID>` requires a clean tree, the task out of the roadmap and a
  current seal for the same fingerprint; the `pre-push` hook blocks a push without a green seal.
- **`.md` limits:** `md-largo` measures characters, not lines: roadmap ≤ 22,000 and
  plans/documentation ≤ 18,000; a historical document that exceeds them needs a motivated
  exception in `sentinela.toml`. `check` does not evaluate them: `check --all` warns (and the
  `pre-commit` hook blocks) when the roadmap or a live `.md` exceeds its limit; `sentinela
  problemas` lists them.
- **Native numeric inputs:** `ui-input-numerico-crudo` flags `<input type="number">` and `<input type="range">` in TS/JS/HTML outside the primitives folders (`primitivas/`, `primitives/`, `components/ui/`, `componentes/ui/`, `sistema-os/`) and points to the project's primitive (`primitivas/campo-numero.ts` or `primitivas/slider.ts`).
- **Truncated files:** `archivo-truncado` flags JSON that ends early and unclosed braces, strings, or comments in Rust, TS/JS, Python, and Go (skips `.tsx`, `.jsx`, `.css`, `.yaml`, `.yml`, `.toml` and files over 256 KiB); the recipe asks to rewrite the whole file or restore its last version.
- **Python:** `sentinela-core` also analyzes `.py` files (`#` comments, triple-quoted strings,
  `def`/`class` by indentation): `error-enmascarado` (`except` returning `True`/`[]`/`None`/`0`
  without logging or re-raising), `error-silenciado` (`except: pass` or `…`), `except-desnudo`
  (bare `except:`), `subprocess-shell` (`subprocess` with `shell=True`), `comparacion-none`
  (`== None` / `!= None`), `codigo-incompleto` (`# TODO`), `anidacion-excesiva` (more than 4 indentation
  levels), `funcion-larga` (limit 70) and `parametros-excesivos` (9 or more); `escaneados`
  reports `py=`.
- **`Agente/` out of public repos:** `carpeta-agente` warns if `Agente/` is tracked in Git (local
  protocol documentation is not published); ignored locally it does not fire, a private repo that
  tracks it registers a motivated exception, and `sentinela close` blocks if the diff touches it.
- **`check` modes:** `--all` (zero findings in the whole tree), `--todos` (global sweep in one
  remote session), `--solo-nuevo` (only findings on added or modified lines), `--alcance
  <manifest>`, `--json`, `--sarif` (SARIF 2.1.0 for CI), `--en-taller`. `--json` adds `reemplazo` (the corrected line) when the rule can compute it (`comparacion-none` today).

## Comparison with other tools

Measured on 2026-12-30 (H147; 5 runs on an 8-CPU Windows laptop, machine 60–92 % busy; median and range). Methodology, versions and limits in [docs/comparativa.md](docs/comparativa.md) (in Spanish). Where `sentinela` wins:

- **Guard (`C4`):** 29.9 ms (27.6–77.8) vs 243.7 ms for `CC Safety Net` and 352.3 ms for `agent-damage-control`; the fastest of the three in all five runs.
- **Latency (`C1`):** 119.8 ms (105.4–151.0) vs 215.2 ms for `oxlint`, 625.4 ms for `biome`, 26.5 s for `opengrep` and 15.8 s for `semgrep`; ~2.3–2.6× behind `ast-grep` (45.6 ms) and `ruff` (52.1 ms), ahead of the rest.
- **Output (`C3`):** 2,699 bytes of JSON vs 8,029 for `ast-grep`, 4,928–4,997 for `semgrep` and 4,766 for `opengrep`; `ruff` (794), `oxlint` (695) and `biome` (1,084–1,085) are smaller.
- **Agent A/B (`C5`, `glory-harness`, 6 tasks, 1 run each):** with `deepseek-v4-flash` it goes from 3/6 to 5/6, with −35 % prompt tokens (1,197,546 vs 1,848,977), 139 calls vs 229 and 206.6 s vs 294.8 s. With `hy4-flash` the same binary gets worse (3/6 → 2/6): the effect depends on the model and is published too.
- **Findings (`C2`):** 9 in H147 (11 with the rules added in V148/V150) vs 1–5 for the alternatives on the same corpus; it counts findings, not correct ones, so it is not presented as accuracy.

What is not won: `C1` against `ast-grep` and `ruff` (~2.3–2.6× slower in the median) and `C3` against `ruff`, `oxlint` and `biome`. The corpus is small and frozen and these are laptop numbers, not server numbers.

## Configuration and environment

No `config.toml` is needed for the public profile. The workshop uses
`~/.config/sentinela/config.toml` (permissions `0600`, never in the repo); the versioned example
is `config/config.global.ejemplo.toml`, `sentinela config migrar` generates it from the workshop
and `sentinela config doctor` validates the keys. Main sections: `[analisis]`, `[taller]`,
`[disco]`, `[guardia]`, `[local_ram]`, `[overflow]` and `[[overflow.trabajadores]]`, `[sync]`,
`[bd]`, `[registro]` and `[proyectos.<id>]`, `[dev_publico]`, `[kaggle]` (manual GPU engine:
`activo`, `slug_prefijo`, `gpu_por_defecto`, `token_path`), `[plugins.<nombre>]`, `[protocolo]`
(limits of `AGENTS*.md`/skills, `[protocolo.excepciones]` and `[protocolo.bucle]` with the
`bucle-*` rules' conventions) and `[respaldo_docs]` (versioned backup).

Environment variables: `SENTINELA_CONFIG` (alternative config path), `SENTINELA_AREA` (workspace
root), `SENTINELA_PASAR=1` (audited human escape hatch of the guard), `SENTINELA_ESTADO` (state
directory), `SENTINELA_USO_LOG` (usage/engine log) and `SENTINELA_BIN` (binary on reinstalls).

## Skill for agents

The repository ships a generic skill in [`skills/sentinela/SKILL.md`](skills/sentinela/SKILL.md)
(Spanish) and [`skills/sentinela/SKILL.en.md`](skills/sentinela/SKILL.en.md) (English): it covers
the public profile, the guard, the optional workshop and the close flow without paths or hosts of
any particular workshop. Copy it to your skills folder (for example
`~/.agents/skills/sentinela/SKILL.md`) or pass it as context to your harness.

## Documentation

- [docs/taller.md](docs/taller.md) — the workshop: install, cascade, projects, pool and GPU.
- [docs/integracion-harnesses-externos.md](docs/integracion-harnesses-externos.md) — `PreToolUse`
  hook contract and finish (`Stop`) gate for external harnesses.
- [docs/consumo-sentinela-core.md](docs/consumo-sentinela-core.md) — using `sentinela-core` as a
  library from another repository.
- [docs/comparativa.md](docs/comparativa.md) — comparison with other tools: what is measured,
  how, and what cannot be concluded (in Spanish).

## Development

- See `CONTRIBUTING-AGENTES.md`: one rule per file with `bueno.*`/`malo.*` fixtures, `sentinela
  check --all` at 0 before every commit, small commits per block on `main` (no `git add .`).
- Never `cargo` directly: **building** is `sentinela cargo check|clippy|test`;
  `scripts/build-release.mjs` builds Linux and `sentinela.exe` (with `cargo xwin`).
- `unwrap`, `expect`, `panic!`, `todo!()` and `dbg!` are denied by the workspace: return an error
  in production; in tests use `assert!` or a local `#[allow]` with a reason.
- Status and roadmap: `roadmap.md`; public guides in `docs/`; the internal development record
  (`Agente/`) is not part of the public documentation.

## License

`MIT OR Apache-2.0`.
