# Guard de sentinela para PowerShell: silencioso, sin colision de flags (-o/-v/-d) y con .exe.
# Se carga una sola vez desde el perfil (dot-source). Con SENTINELA_PASAR=1 pasa siempre.

if (-not (Get-Command sentinela -CommandType Application -ErrorAction SilentlyContinue)) { return }

$global:_sentinelaBin = (Get-Command sentinela -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source
if (-not $global:_sentinelaBin) { return }

$global:_sentinelaReales = @{}
$global:_sentinelaLista = @(
  'cargo','rustc','python','python3','py','pip','pip3','uv','poetry','conda','mamba',
  'npm','npx','pnpm','yarn','bun','deno','vitest','tsc','eslint','vite',
  'ssh','scp','sftp','colab','freestyle','docker','docker-compose','podman','pkill','taskkill','pytest','cmake','msbuild'
)
foreach ($_sntNombre in $global:_sentinelaLista) {
  $real = Get-Command $_sntNombre -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($real) { $global:_sentinelaReales[$_sntNombre] = $real.Source }
}
$global:_sentinelaGit = (Get-Command git -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source

function global:_Sentinela-Despachar {
  $Nombre = $args[0]
  [string[]]$Resto = @()
  if ($args.Count -gt 1) { $Resto = [string[]]$args[1..($args.Count - 1)] }
  & $global:_sentinelaBin guardia comprobar -- $Nombre @Resto
  if ($LASTEXITCODE -ne 0) { $global:LASTEXITCODE = 75; return }
  $exe = $global:_sentinelaReales[$Nombre]
  if ($exe) { & $exe @Resto }
}

foreach ($_sntNombre in @($global:_sentinelaReales.Keys)) {
  $sb = [scriptblock]::Create("_Sentinela-Despachar '$_sntNombre' @args")
  Set-Item -Path "function:global:$_sntNombre" -Value $sb
  Set-Item -Path "function:global:${_sntNombre}.exe" -Value $sb
}

foreach ($_sntNombre in @('workspace-manager','glory-sentinel','varsense','Arranque')) {
  $sb = [scriptblock]::Create("& `$global:_sentinelaBin guardia comprobar -- '$_sntNombre' @args; if (`$LASTEXITCODE -ne 0) { `$global:LASTEXITCODE = 75 }")
  Set-Item -Path "function:global:$_sntNombre" -Value $sb
}

if ($global:_sentinelaGit) {
  $sbGit = {
    $primero = if ($args.Count -gt 0) { [string]$args[0] } else { '' }
    if (@('push','commit','reset','clean','add','restore','checkout','stash','branch','rebase') -contains $primero) {
      & $global:_sentinelaBin guardia comprobar -- git @args
      if ($LASTEXITCODE -ne 0) { $global:LASTEXITCODE = 75; return }
    }
    & $global:_sentinelaGit @args
  }
  Set-Item -Path 'function:global:git' -Value $sbGit
  Set-Item -Path 'function:global:git.exe' -Value $sbGit
}

Remove-Variable _sntNombre, sb, sbGit -ErrorAction SilentlyContinue
