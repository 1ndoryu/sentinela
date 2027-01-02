# sentinela

[![CI](https://github.com/1ndoryu/sentinela/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1ndoryu/sentinela/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/1ndoryu/sentinela)](https://github.com/1ndoryu/sentinela/releases/latest)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

**Quality gate, command guard and build-workshop control in a single Rust binary.** · [Español](README.md)

`sentinela` analyzes code with lexical rules, protects the agent from destructive commands and
operates a build-and-test workshop: a warm machine with the project replica, an optional local
RAM session on the laptop and a pool of ephemeral machines used when more CPU or GPU is needed.
One binary, no external services for the public profile, `MIT OR Apache-2.0`.

- **Anti-slop gate:** rules with examples (`sentinela explicar`), motivated exceptions with an
  owner and an expiry date, and a green seal per change fingerprint.
- **Guard:** intercepts `git reset --hard`, direct `ssh`, heavy local builds and legacy tools
  before they run; the human escape hatch is audited.
- **Workshop:** `sentinela cargo` routes every Rust build to the fastest available engine —
  local RAM, warm workshop machine, ephemeral pool — without the agent choosing a machine.
- **Zero-config public profile:** `check`, `reglas`, `explicar`, `problemas`, `alcance`,
  `guardia`, `hook`, `leer`, `privacidad` and `plugin` work with only the binary and a Git repo.

## Why it exists

An AI agent writes a lot of code very fast. Without a gate the repo fills with duplicates, dead
code, magic values, `unwrap` on hot paths and empty tests; without a guard one shell command can
delete work; and without a workshop every Rust build pins the laptop for minutes and burns disk.
`sentinela` covers all three with the same tool:

1. **Gate:** lexical rules with examples and fixtures, seal per change fingerprint and task close
   that requires a clean tree and a current seal.
2. **Guard:** evaluates a command before running it (`0` allowed, `75` blocked) and installs as a
   `PreToolUse` hook in the harnesses.
3. **Workshop:** project replica on a warm machine, serialized heavy queue, hot fleet and
   compile cascade with automatic overflow to the pool.

## Download

Public-profile binaries (without the `taller` feature) for Linux x86_64 and Windows x86_64 in
[Releases](https://github.com/1ndoryu/sentinela/releases/latest):

| Platform | File | Verification |
|---|---|---|
| Linux x86_64 | `sentinela-linux-x86_64.tar.gz` | `sha256sum -c sentinela-linux-x86_64.tar.gz.sha256` |
| Windows x86_64 | `sentinela-windows-x86_64.zip` | `Get-FileHash -Algorithm SHA256 sentinela-windows-x86_64.zip` |

```bash
curl -LO https://github.com/1ndoryu/sentinela/releases/latest/download/sentinela-linux-x86_64.tar.gz
curl -LO https://github.com/1ndoryu/sentinela/releases/latest/download/sentinela-linux-x86_64.tar.gz.sha256
sha256sum -c sentinela-linux-x86_64.tar.gz.sha256
tar -xzf sentinela-linux-x86_64.tar.gz
./sentinela --version
```

Each archive contains the binary, `README.md`, `LICENSE-MIT` and `LICENSE-APACHE`. To build from
source, see [Quick start](#quick-start).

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
| `sentinela check --fix` / `--fix-inseguro` | Applies safe fixes (single-recipe rules) and re-analyzes; `--fix-inseguro` also applies recipes that may change behavior (warns and asks to review the diff) |
| `sentinela reglas` / `sentinela explicar <rule>` | Lists the rules and explains one with examples |
| `sentinela reglas --para-agentes` | Compact sheet (≤3k tokens) with every rule for an agent's context |
| `sentinela problemas [--proyecto <id>] [--area <dir>] [--todos]` | Checks roadmap, Git, exceptions and debt; `--area` without a project audits the area's `AGENTS*.md` and installed skills; `--todos` adds work in progress and old branches/worktrees |
| `sentinela alcance` | Computes the scope of a change from `git diff` and its fingerprint |
| `sentinela guardia comprobar -- <cmd>` | Evaluates a command before running it (`0` allowed, `75` blocked) |
| `sentinela guardia explicar "<cmd>"` / `guardia logs` | Traces which rule decides (action, intention, reason, suggestion) and summarizes blocks and bypasses by reason |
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
commented. Full guide: [docs/taller.md](docs/taller.md). Three pieces:

- **The warm machine (the workshop):** a remote machine with each project's replica, the build
  cache and a heavy queue that serializes work (one heavy build at a time). The seal is signed
  there.
- **The local RAM session (optional):** a RAM disk on the laptop, with free-RAM and space guards,
  for fast `check`/`clippy`/`test` without touching the SSD.
- **The ephemeral pool:** CPU and GPU machines brought up on demand for what the warm machine
  cannot or should not do: `--release`, `--ignored`, cold target, cross-compilation and long
  batches.

```mermaid
flowchart LR
    A[Laptop: editing] --> B[Scope from git diff + fingerprint]
    B --> C{What does it touch?}
    C -->|pure read| D[Workshop without queue]
    C -->|check/test| E[Heavy workshop queue]
    C -->|cold or release| F[Ephemeral pool]
    F -->|validated binary| E
    E --> G[Green seal]
    G --> H[sentinela close]
```

### The compile cascade

`sentinela cargo <args>` never asks which machine to build on: it decides on its own, in this
order:

1. **Local RAM** — if the session is active and there is free RAM; for fast `check`/`clippy`/`test`.
2. **Warm workshop machine** — under the heavy queue; no quota; the seal is signed there.
3. **Ephemeral CPU pool** — `--release`, `--ignored`, cold target and cross-compilation.
4. **Backup pool** — if the workshop and the main pool are unavailable.
5. **Workshop queue** — if everything is busy, `exit 76` overflows to the next engine; `exit 75`
   is a deliberate block (re-queue as is, do not look for a parallel route).

| Engine | When it runs | Why |
|---|---|---|
| Local RAM | Fast `check`/`clippy`/`test` | RAM, no SSD, lowest latency |
| Workshop (warm machine) | Everything else by default | Warm cache, no quota, signs the seal |
| CPU pool | `--release`, `--ignored`, cold target, cross-compilation | More cores and memory; outside the workshop queue |
| GPU pool | Explicit GPU channel | GPU for long batches |
| Backup pool | Overflow when the workshop and the main pool are down | Extra capacity |
| Manual GPU | `sentinela kaggle` | Training and long batches; never in the automatic cascade |

### What makes it fast

- **One heavy build at a time in the workshop:** the heavy queue serializes work; `sentinela cola`
  says who holds the turn and for how long. If the client of a `sentinela run` is cut off,
  `sentinela cola --liberar <PID>` releases the orphaned turn; a server is bounded with `timeout`.
- **A truly warm cache:** `target` on the workshop, build cache shared across projects and the
  local RAM session. `sentinela precalentar` brings binaries, `target` and the front end up to
  date without starting services (hot fleet, optional nightly cron).
- **`sentinela test` by scope:** compiles and tests only what the `git diff` requires and does not
  repeat what is already green; `--completa --motivo` only when the whole suite is due; with a
  filter (`sentinela test <filtro>`) it runs the scoped `rust-rapido` stages (`cargo check --tests`
  + `cargo test -p <crates> <filtro>`), without clippy or the full suite even when the scope is
  `completo` (V200).
- **`sentinela run --out <file> -- <cmd>`:** a one-off heavy command on the workshop with the
  replica up to date; the full output goes to the file and stdout keeps only the summary (fewer
  tokens for the agent); `--stall-s` cuts a silent run.
- **`sentinela up <id>`:** starts or repairs a project and leaves it visible from the laptop; with
  the fingerprint up to date it skips precompilation; `--sin-bd`, `--sin-compilar`,
  `--forzar-build`, `--dev`, `--build`, `--permanente`.
- **`permanente` in `dev` and `build`:** `sentinela up <id> --dev` or `--build` with
  `permanente = true` (or `--permanente`) wraps each session in the restart loop, records it in
  `supervisar/` so `vigilar` recreates it, `stop --ociosos` leaves it on and the tunnel uses the
  short keepalive. `modo` picks the default mode and the `[build]` block stays available with
  `--build` even when `modo = "dev"`.
- **`sentinela close <id> --tarea <ID>`:** closes a task only with a clean tree, the task out of
  the roadmap and a current seal for the same fingerprint.
- **The laptop does not compile:** the disk guard is hard (not bypassed by `SENTINELA_PASAR=1`): a
  local heavy command can only write target/cache to the RAM session; on any other disk it is
  rejected with `75` and suggests `sentinela cargo` or `sentinela run`.
- **`sentinela leer <file> --tail N`:** last lines truncated per line instead of dumping huge
  files into the context; `--resumen` gives size, lines, sha256 and ends.
- **`--en-head`:** runs in a clean worktree of `HEAD` without touching the dirty tree.
- **Cache pruning by budget:** the workshop prunes old caches without touching active targets.

### Hot fleet and project operations

| Command | What it does |
|---|---|
| `sentinela precalentar [proyecto\|--todos] [--instalar-cron]` | Brings binaries, `target` and front end up to date without starting services |
| `sentinela up <id> [--bd\|--sin-bd] [--dev\|--build] [--permanente]` | Starts or repairs the project and leaves it visible from the laptop |
| `sentinela stop <id>` / `sentinela stop --ociosos` | Stops sessions and tunnels; `--ociosos` stops idle `--dev` sessions |
| `sentinela status [id]` | Sessions, owners, probes and tunnel for one or every project |
| `sentinela logs <id>` | Last lines of each port's logs |
| `sentinela open <id>` | URLs the laptop browser can reach |
| `sentinela vigilar` | Recreates down sessions of supervised projects |
| `sentinela permanente <id>` | Reads or sets the project's `permanente` flag |
| `sentinela publicar-host <id>` | Publishes a workshop dev under a subdomain through a tunnel |
| `sentinela artefactos` | Artifacts a project consumes from another and whether they are up to date |
| `sentinela puertos` | Port map of the area: collisions, `.env` drift and who holds each one |
| `sentinela sonda` | State snapshot in the panel JSON (contract v1) |
| `sentinela app <id>` | Builds the Windows `.exe` of a desktop app and installs it on the laptop |
| `sentinela bloqueo <id>` | Takes a project's local lock: who holds it and who is waiting |
| `sentinela alta <id>` | Registers a project in `[[registro.proyectos]]` (plan; writes with `--aplicar`) |
| `sentinela ignore <id>` / `unignore <id>` | Removes a project from or returns it to the ignored list |

### Workshop observability

| Command | What it shows |
|---|---|
| `sentinela ruta` | Live pool snapshot, balance and engine per action (`--vivo` queries the APIs) |
| `sentinela cola` | Heavy queue holder, waits and expirations (`--liberar <PID>` releases an orphaned holder) |
| `sentinela doctor` | Workshop health: config, ssh, queue, replicas and disk |
| `sentinela uso --motores` | Runs, errors, median and p95 per engine; top slow commands |
| `sentinela audit [--fresco] [--reglas]` | Known vulnerabilities in dependencies (RUSTSEC) and rule telemetry |
| `sentinela colab up\|status\|stop\|limpiar` | Ephemeral pool sessions, state and balance |
| `sentinela ram up\|down\|status\|limpiar` | Local RAM session on the laptop: state, free RAM and disk |

### Disk guard and local heavy quota

The guard limits local heavy commands (`cargo`/`rustc`, heavy `npm`, `pip`/`pytest`/`python -m`/
`python -c`…; `python script.py` is light, like `node script.js`) with a quota configured in
`[guardia]` of `config.toml`:

- `cuota_activa`, `cuota_por_ventana`, `cuota_ventana_min` and `cuota_modo` (`aviso` or `bloqueo`).
- The disk guard is hard and is not disabled by configuration or by `SENTINELA_PASAR=1`: a local
  heavy command can only write target/cache to the RAM session (mounted, with enough space and
  free RAM); on any other disk it is rejected with `75` and suggests `sentinela cargo` or
  `sentinela run`.
- Remote engines do not go through this local guard.

## Guard: the agent's seat belt

`sentinela guardia` intercepts on the laptop direct `ssh`, heavy local builds, destructive `git`,
secret-file reads (`.env` except `.env.example`/`.env.sample`/`.env.template`, `~/.ssh/id_*`,
credentials such as `~/.aws/credentials`, `.npmrc`, `.netrc` or `.docker/config.json`; the block
hands the user the exact path to open, read or change it) and legacy tools. The human escape
hatch is `SENTINELA_PASAR=1`, logged in `guardia-bypass.log`; blocks are logged in
`guardia-bloqueos.log`.

**Project policy (`sentinela.policy.json`):** a repo can tighten the guard with a
`sentinela.policy.json` at its root (or in a parent folder up to the repo root):
`{"bloquear": [{"patron": "docker rm", "motivo": "do not delete host containers", "sugerencia": "coolify-manager deploy-service"}]}`.
The `patron` is a case-insensitive substring of the command; the file only admits `bloquear`
(any other key, such as `permitir`, is an error and is reported) and the agent does not edit it:
any command naming it that is not a pure read (`cat`, `git diff`…) is blocked with
`guardia-politica-protegida`.

**Guard diagnostics:** `sentinela guardia explicar "<command>" [--json]` says which rule decides,
with which action, intention (`hard_stop`, `use_alternative`, `scope_down` or `manual_only`),
reason and suggestion; `sentinela guardia logs [--n N] [--json]` summarizes blocks by reason and
human bypasses (`SENTINELA_PASAR=1`) with their last date.

| Harness | Installation | Hook it runs |
|---|---|---|
| Claude Code | `sentinela guardia instalar-claude` | `sentinela guardia hook-claude` in `PreToolUse` (matcher `Bash`) |
| Codex | `sentinela guardia instalar-codex` | `sentinela guardia hook-codex` in `PreToolUse` (matcher `Bash`) |
| OpenCode | `sentinela guardia instalar-opencode` | Local plugin that invokes `sentinela guardia hook-claude` |
| Antigravity | `sentinela guardia instalar-antigravity` | `sentinela guardia hook-antigravity` in `PreToolUse` |
| Capy | `capy-plugin/` (hook plugin; saved with `tools.plugin.save`) | `beforeTool` (matcher `bash`) → `sentinela guardia hook-claude` |

The Claude Code and Codex installers also add the finish gate (`hooks.Stop` →
`sentinela hook stop-claude` / `stop-codex`), and the OpenCode plugin hooks it on
`experimental.idle`: when the code has no seal or `check --solo-nuevo` fails, the agent gets the
reason and the exact command before finishing. The Claude Code installer also adds
`hooks.PostToolUse` and `hooks.PostToolUseFailure` with `sentinela hook post-claude`: when an
edit fails, the agent gets the current lines numbered around the target (≤2 KiB) or the nearby
directory entries when the path is missing.

The Claude Code, Codex, OpenCode and Antigravity adapters are idempotent and need no
`config.toml`; the Capy plugin is added from the review page returned by `tools.plugin.save`
(`/settings/mcp/add/<id>`) and does not depend on the binary to install. `sentinela guardia
verificar` checks installed pieces against what the binary would write and `sentinela self-install`
refreshes the ones already present. The full guide — input/output contract, config paths,
verification and uninstall — is in [docs/integracion-harnesses-externos.md](docs/integracion-harnesses-externos.md).

### Login shells

Login shells (`bash -lc`) do not read `~/.bashrc`. So the guard also acts there:

```bash
scripts/guardia-capy.sh instalar    # adds the block to ~/.bash_profile and ~/bin/git
scripts/guardia-capy.sh verificar   # tests blocks (75), harmless commands (0) and SENTINELA_PASAR=1
scripts/guardia-capy.sh desinstalar # removes the block and the wrapper; keeps a backup
```

The `~/bin/git` wrapper is needed when the harness defines its own `git()` after the profile (for
co-authorship); the wrapper applies the guard through `PATH` without overriding that `git()`. In
PowerShell, `scripts/guardia.ps1` does the same interception.

## Rules: the anti-slop gate

- `sentinela reglas` lists the rules with their family and what they detect; `sentinela explicar
  <rule>` explains one with examples and how to fix it.
- **One rule = one file** in `crates/sentinela-core/src/reglas/` plus `bueno.<ext>` (no finding)
  and `malo.<ext>` (finding) fixtures in `crates/sentinela-core/tests/fixtures/<rule>/`.
- **Motivated exceptions:** `[[excepcion]]` in the repo's `sentinela.toml`, with `ruta`, `regla`,
  `motivo`, `duenio` and `hasta` (`YYYY-MM-DD`); without a rule, owner or expiry it is rejected,
  and security rules admit no exception. **`.sentinelaignore`** (`.gitignore` syntax) excludes
  foreign or legacy folders; a subfolder with an empty `.sentinelaignore` is ignored entirely.
- **Shared UI bases:** `css-clase-huerfana` does not flag as orphan a class used by sibling
  projects that point to the base in their own config (`tsconfig.json`, `vite.config.*`,
  `package.json` with `"file:…"`). Those manifests are read in the direct parent of the root.
- **UI primitives by self-discovery:** `ui-primitiva-cruda` and `ui-primitiva-duplicada` always
  require the 8 standard primitives (`boton`, `dialogo`, `selector`, `entrada`, `area-texto`,
  `casilla`, `tabla`, `menu`) outside their centralized component; no inline bypass. `selector`
  covers `<select>` in JSX and `createEl('select')`/`createElement('select')` in TS.
- **Native numeric inputs:** `ui-input-numerico-crudo` flags `<input type="number">` and `<input type="range">` in TS/JS/HTML outside the primitives folders (`primitivas/`, `primitives/`, `components/ui/`, `componentes/ui/`, `sistema-os/`) and points to the project's primitive (`primitivas/campo-numero.ts` or `primitivas/slider.ts`).
- **Truncated files:** `archivo-truncado` flags JSON that ends early and unclosed braces, strings, or comments in Rust, TS/JS, Python, and Go (skips `.tsx`, `.jsx`, `.css`, `.yaml`, `.yml`, `.toml` and files over 256 KiB); the recipe asks to rewrite the whole file or restore its last version.
- **Python:** `sentinela-core` also analyzes `.py` files (`#` comments, triple-quoted strings,
  `def`/`class` by indentation): `error-enmascarado` (`except` returning `True`/`[]`/`None`/`0`
  without logging or re-raising), `error-silenciado` (`except: pass` or `…`), `except-desnudo`
  (bare `except:`), `subprocess-shell` (`subprocess` with `shell=True`), `comparacion-none`
  (`== None` / `!= None`), `codigo-incompleto` (`# TODO`), `anidacion-excesiva` (more than 4 indentation
  levels), `funcion-larga` (limit 70) and `parametros-excesivos` (9 or more); `escaneados`
  reports `py=`.
- **Seal and close:** `sentinela check` and `sentinela test` emit a seal per change fingerprint;
  `sentinela close <id> --tarea <ID>` requires a clean tree, the task out of the roadmap and a
  current seal for the same fingerprint; the `pre-push` hook blocks a push without a green seal.
- **`.md` limits:** `md-largo` measures characters, not lines: roadmap ≤ 22,000 and
  plans/documentation ≤ 18,000; a historical document that exceeds them needs a motivated
  exception in `sentinela.toml`. `check` does not evaluate them: `check --all` warns (and the
  `pre-commit` hook blocks) when the roadmap or a live `.md` exceeds its limit; `sentinela
  problemas` lists them.
- **`Agente/` out of public repos:** `carpeta-agente` warns if `Agente/` is tracked in Git (local
  protocol documentation is not published); ignored locally it does not fire, a private repo that
  tracks it registers a motivated exception, and `sentinela close` blocks if the diff touches it.
- **`check` modes:** `--all` (zero findings in the whole tree), `--todos` (global sweep in one
  remote session), `--solo-nuevo` (only findings on added or modified lines), `--alcance
  <manifest>`, `--json`, `--sarif` (SARIF 2.1.0 for CI), `--en-taller`, `--fix` (applies only
  safe fixes, single-recipe rules, and re-analyzes) and `--fix-inseguro` (also applies recipes
  that may change behavior; warns and asks to review the diff). `--json` adds `reemplazo` (the
  corrected line) when the rule can compute it and `seguridad` (`"seguro"`/`"inseguro"`) when the
  rule declares it (`comparacion-none` today).

## Comparison with other tools

Measured on 2027-01-02 (H203; 5 runs on an 8-CPU Windows laptop, machine 87–100 % busy; median and
range). Methodology, versions and every measurement (`H118`..`H203`) in
[docs/comparativa.md](docs/comparativa.md) (in Spanish). Where `sentinela` wins:

- **Guard (`C4`):** 55.0 ms (40.6–78.4) vs 488.6 ms for `CC Safety Net` and 455.0 ms for
  `agent-damage-control`; the fastest of the three, with no overlap between ranges.
- **Latency (`C1`):** 183.2 ms (80.3–238.0) vs 673.2 ms for `biome`, 4.8 s for `opengrep` and
  17.6 s for `semgrep`; in H203 it is behind `ast-grep` (100.7 ms), `oxlint` (133.3 ms) and `ruff`
  (141.4 ms), with the laptop busier than in H198 (76.3 ms; CPU 72–95 %).
- **Output (`C3`):** 3,301 bytes of JSON vs 8,029 for `ast-grep`, 4,990–5,001 for `semgrep` and
  4,775 for `opengrep`; `ruff` (794), `oxlint` (694–695) and `biome` (1,083–1,086) are smaller.
- **Agent A/B (`C5`, `glory-harness`, 6 tasks, 1 run each):** with `deepseek-v4-flash` it goes
  from 3/6 to 5/6, with −35 % prompt tokens (1,197,546 vs 1,848,977), 139 calls vs 229 and
  206.6 s vs 294.8 s. With `hy4-flash` the same binary gets worse (3/6 → 2/6): the effect depends
  on the model and is published too.
- **Findings (`C2`):** 11 in H203 (9 in H147; 11 since the rules added in V148/V150) vs 1–5 for
  the alternatives on the same corpus; it counts findings, not correct ones, so it is not
  presented as accuracy.

What is not won: `C1` against `ast-grep`, `oxlint` and `ruff`, and `C3` against `ruff`, `oxlint`
and `biome`. The corpus is small and frozen and these are laptop numbers, not server numbers.

## Command reference

### Gate and close

| Command | What it is for |
|---|---|
| `sentinela check [rutas] [--all] [--todos] [--solo-nuevo] [--json] [--sarif] [--fix] [--fix-inseguro]` | Analyzes the tree and fails on findings; `--all` demands zero everywhere; `--sarif` emits SARIF 2.1.0 for CI; `--fix` applies only safe fixes and `--fix-inseguro` also those that may change behavior |
| `sentinela test [filtro] [--completa --motivo <m>] [--en-head]` | Compiles and tests in the workshop only what the scope requires, without repeating what is green; a filter without `--completa` runs the scoped stages, without clippy or the full suite |
| `sentinela close <id> --tarea <ID>` | Closes the task: clean tree, task out of the roadmap and current seal |
| `sentinela alcance` | Computes the change scope and writes the scope manifest (laptop only) |
| `sentinela reglas` / `sentinela explicar <rule>` | Lists the rules and explains one with examples |
| `sentinela problemas [--proyecto <id>] [--area <dir>] [--todos] [--json]` | Protocol problems: roadmap, git, exceptions, target, debt; `--area` without a project audits `AGENTS*.md` and installed skills |
| `sentinela hook install [--global]` / `verificar` | `pre-commit` (protocol limits and `Agente/`/`roadmap.md`) and `pre-push` (blocks without a green seal) hooks |
| `sentinela hook stop-claude\|stop-codex\|stop-opencode` | Finish gate in the harness: rejects with the reason and the exact command when the seal is missing or protocol invariants remain |
| `sentinela hook post-claude` | Claude Code PostToolUse: when an edit fails, current lines numbered around the target or nearby entries when the path is missing (≤2 KiB) |

### Workshop and build

| Command | What it is for |
|---|---|
| `sentinela cargo <args> [--env N=v] [--prepath DIR] [--proyecto ID] [--en-head]` | Runs cargo with automatic routing (local RAM → workshop → pool → queue) |
| `sentinela run [--out <file>] [--stall-s N] -- <cmd>` | One-off heavy command in the workshop, under the heavy queue, with the replica up to date; pool flags run it on an ephemeral machine |
| `sentinela heavy -- <cmd>` | Runs a command under the workshop queue (lock, memory ceiling and preflight) |
| `sentinela up <id> [--bd\|--sin-bd] [--dev\|--build] [--permanente]` | Starts or repairs a project and leaves it visible from the laptop |
| `sentinela precalentar [proyecto\|--todos] [--instalar-cron]` | Brings binaries, `target` and front end up to date without starting services |
| `sentinela stop <id>` / `stop --ociosos` | Stops sessions and tunnels; `--ociosos` stops idle `--dev` sessions |
| `sentinela self-install` | Installs the binary in the workshop from the replica (keeps `.prev` to roll back) |
| `sentinela docs-sync [--verificar]` | Copies the area's `AGENTS*.md` and the installed skills to the workshop, verifying sha256; blocks if any exceeds its limit (`--verificar` only checks) and chains `respaldo-docs` if `[respaldo_docs] activo` |
| `sentinela respaldo-docs [--solo-protocolo] [--proyecto <id>] [--sin-push] [--dry-run]` | Versions `AGENTS*.md`/skills and each project's live docs in private GitHub repos (`[respaldo_docs]`): local mirror, character-delta diff, privacy filter and fast-forward push |
| `sentinela colab up\|status\|stop\|limpiar` | Ephemeral pool sessions, state and balance |
| `sentinela ram up\|down\|status\|limpiar` | Local RAM session on the laptop |
| `sentinela kaggle doctor\|push\|status\|output` | Manual GPU for training and long batches (never in the cascade); `push` accepts `--cpu`, `--sin-internet` and `--esperar-gpu` (at most 5 min) |
| `sentinela sweep-dev` | Workshop cleanup sweep (always as `dev`, never as `root`) |

### Projects and operation

| Command | What it is for |
|---|---|
| `sentinela status [id]` / `sentinela doctor` / `sentinela cola` | Real state, workshop health and heavy queue holder (`cola --liberar <PID>` releases an orphaned holder) |
| `sentinela ruta [--vivo]` | Live pool snapshot and engine per action |
| `sentinela uso [--motores] [--horas N]` | Full suites requested and unified telemetry per engine |
| `sentinela logs <id>` / `sentinela open <id>` | Last lines of the logs and URLs reachable from the laptop |
| `sentinela vigilar` / `sentinela permanente <id>` / `sentinela sonda` | Recreates down sessions, `permanente` flag and panel JSON |
| `sentinela publicar-host <id>` | Publishes a workshop dev through a tunnel |
| `sentinela artefactos` / `sentinela puertos` | Cross-project artifacts and port map of the area |
| `sentinela app <id>` | Builds the Windows `.exe` of a desktop app and installs it on the laptop |
| `sentinela bloqueo <id>` / `sentinela alta <id>` / `sentinela ignore <id>` | Local lock, registration and ignored projects |
| `sentinela audit [--fresco] [--reglas] [--json]` | Known vulnerabilities in dependencies and rule telemetry |
| `sentinela config doctor\|migrar` / `sentinela taller cambiar-host` | Validates or generates `config.toml`; changes the workshop host and its sync sessions |

### Guard, privacy and utilities

| Command | What it is for |
|---|---|
| `sentinela guardia on\|off\|estado\|modo <aviso\|bloqueo>` | Enables, disables or queries the global guard of heavy commands |
| `sentinela guardia comprobar -- <cmd>` | Evaluates a command before running it (`0` allowed, `75` blocked) |
| `sentinela guardia explicar "<cmd>" [--json]` / `guardia logs [--n N] [--json]` | Traces the rule that decides (action, intention, reason, suggestion) and summarizes blocks and bypasses by reason |
| `sentinela guardia verificar` | Compares the global hooks, the OpenCode plugin and the Claude/Codex/Antigravity hooks against what this binary would write (`1` if any is outdated) |
| `sentinela guardia instalar-claude\|codex\|opencode\|antigravity` | Installs the `PreToolUse` hook in the harness (and the `Stop` gate in Claude Code and Codex) |
| `sentinela privacidad [--staged\|--todo\|--historial]` | Looks for personal data in what is about to be committed, in the tree or in the history |
| `sentinela leer <file> [--tail N] [--resumen] [--completo] [--max-linea N]` | Safe reader for large files: last N lines truncated per line |
| `sentinela plugin [<name>] [args...]` | Lists or runs personal plugins declared in `[plugins.<name>]` |

## Personal plugins

Declare your own tools in `[plugins.<name>]` of `~/.config/sentinela/config.toml`. Each plugin
declares `comando` (argv list, no shell), optional `directorio` and optional `descripcion`:

```toml
[plugins.mi-plugin]
comando = ["node", "herramientas/plugin.mjs"]
directorio = "/ruta/a/mi-plugin"
descripcion = "Personal validator"
```

`sentinela plugin` lists the configured plugins; `sentinela plugin <name> [args...]` runs the
command with those arguments and returns its exit code. The core knows no specific plugin.

## Configuration and environment

No `config.toml` is needed for the public profile. The workshop uses
`~/.config/sentinela/config.toml` (permissions `0600`, never in the repo); the versioned example
is `config/config.global.ejemplo.toml`, `sentinela config migrar` generates it from the workshop
and `sentinela config doctor` validates the keys. Main sections:

- `[analisis]` — where analysis runs (`taller` or `local`).
- `[taller]` — workshop host, mode and remote paths.
- `[disco]` — workshop cache ceiling and floor.
- `[guardia]` — guard mode (`aviso`/`bloqueo`), whether it is active and the local heavy quota.
- `[local_ram]` — local RAM session: active, guards and size.
- `[overflow]` and `[[overflow.trabajadores]]` — ephemeral pool: sessions, timeouts, discovery and workers (CPU/GPU).
- `[sync]` — sync binary and per-project exclusions (`.sentinelaignore`).
- `[bd]` — workshop database connection (optional).
- `[registro]` and `[proyectos.<id>]` — active/ignored/legacy projects, ports, `permanente`.
- `[dev_publico]` — tunnel to see the UI without SSH.
- `[kaggle]` — manual GPU engine: `activo`, `slug_prefijo`, `gpu_por_defecto` and `token_path` (`~/.kaggle/access_token`).
- `[plugins.<nombre>]` — personal plugins.
- `[protocolo]` and `[protocolo.excepciones]` — limits of the area's `AGENTS*.md` and installed skills (`agents_max`, `skill_max`, `skill_aviso`) and motivated ceilings per file or skill.
- `[protocolo.bucle]` — conventions of the `bucle-*` rules: folder and prefix/suffix of the log, section and columns of the rounds table, `V`/`H` prefixes, marks (`monocultivo-ok`, `depende-de:`, …), `roadmap` and its sections; by default, those of the `bucle-mejora` skill.
- `[respaldo_docs]` — versioned backup in private GitHub: `activo`, `repo_protocolo`, `repo_agentes`, `dir_espejo`.

Environment variables: `SENTINELA_CONFIG` (alternative config path), `SENTINELA_AREA` (workspace
root), `SENTINELA_PASAR=1` (audited human escape hatch of the guard), `SENTINELA_ESTADO` (state
directory), `SENTINELA_USO_LOG` (usage/engine log) and `SENTINELA_BIN` (binary on reinstalls).

## Logs and telemetry

- `motores.log` — duration and engine of every heavy stage (the truth about timings lives here, not in the agent's shell).
- `uso.log` — command usage; `esperas.log` — waits in the heavy queue (holder, window, expirations).
- `overflow.log` / `overflow-estado.tsv` / `creditos.tsv` — pool overflows, state and credits.
- `guardia-bloqueos.log` — every guard block (date and reason, without the command); `guardia-bypass.log` — every use of `SENTINELA_PASAR=1`.
- `taller-vigilante.log` — watcher passes and idle sessions shut down.
- Read with: `sentinela uso --motores`, `sentinela cola`, `sentinela ruta`, `sentinela doctor`.

## Architecture

A single Rust binary (`sentinela`) in a workspace of six crates:

| Crate | Role |
|---|---|
| `sentinela-core` | Lexical rules, exceptions, findings and portable guard. **No workshop dependencies** (only crates.io crates), `MIT OR Apache-2.0`, embeddable in other harnesses |
| `sentinela-alcance` | Scope from `git diff`, fingerprint and manifest of the change |
| `sentinela-base` | Configuration, health, protocol problems and shared utilities |
| `sentinela-infra` | Transport, sync, pool and disk protection |
| `sentinela-taller` | Workshop command: routed `cargo`, heavy queue, `up`/`stop`, hot fleet, close and seal |
| `sentinela-cli` | The `sentinela` binary: subcommands, hooks and guard |

The `taller` feature (on by default) adds the command layer; `--no-default-features` builds the
public profile, which keeps `check`, `reglas`, `explicar`, `problemas`, `alcance`, `guardia`,
`hook`, `leer`, `privacidad` and `plugin`. `sentinela-core` and `sentinela-alcance` have no
machine or project hardcoding: workshop defaults and configuration live in `sentinela-base`
(`config.rs`, `taller.rs`), and workshop operation in `sentinela-taller`, `sentinela-infra` and
`sentinela-cli`.

## As a library

`sentinela-core` is an `MIT OR Apache-2.0` Rust crate with no workshop dependencies (only
crates.io crates: `ignore`, `rayon`, `regex`, `serde`, `serde_json`, `toml`). You can vendor it
into your repo to use the rules and the portable guard from your own harness: [consuming
`sentinela-core`](docs/consumo-sentinela-core.md).

## Skill for agents

The repository ships a generic skill in [`skills/sentinela/SKILL.md`](skills/sentinela/SKILL.md)
(Spanish) and [`skills/sentinela/SKILL.en.md`](skills/sentinela/SKILL.en.md) (English): it covers
the public profile, the guard, the optional workshop and the close flow without paths or hosts.
Copy it to `~/.agents/skills/sentinela/SKILL.md` or pass it as context to your harness.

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
  `scripts/build-release.mjs` builds Linux and `sentinela.exe` (with `cargo xwin`), and
  `scripts/run-cargo.mjs` is only a shim that delegates to `sentinela cargo`.
- `unwrap`, `expect`, `panic!`, `todo!()` and `dbg!` are denied by the workspace: return an error
  in production; in tests use `assert!` or a local `#[allow]` with a reason.
- Status and roadmap: `roadmap.md`; public guides in `docs/`; the internal record (`Agente/`) is
  not public.

## License

`MIT OR Apache-2.0`.
