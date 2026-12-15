# Guard de sentinela para PowerShell: silencioso al cargar y sin sobrecoste en git de lectura.
# Se carga una sola vez desde el perfil (dot-source). Desinstalar: quitar esa linea.
# Con SENTINELA_PASAR=1 pasa siempre.

if (-not (Get-Command sentinela -CommandType Application -ErrorAction SilentlyContinue)) { return }

$global:_sentinelaBin = (Get-Command sentinela -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source
if (-not $global:_sentinelaBin) { return }

$global:_sentinelaReales = @{}
foreach ($_sntNombre in @('cargo','rustc','npm','npx','pnpm','yarn','vitest','tsc','eslint','vite','ssh','scp','sftp')) {
  $real = Get-Command $_sntNombre -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($real) { $global:_sentinelaReales[$_sntNombre] = $real.Source }
}
$global:_sentinelaGit = (Get-Command git -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source

function global:_Sentinela-Despachar {
  param([string]$Nombre, [Parameter(ValueFromRemainingArguments=$true)]$Resto)
  & $global:_sentinelaBin guardia comprobar -- $Nombre @Resto
  if ($LASTEXITCODE -ne 0) { $global:LASTEXITCODE = 75; return }
  $exe = $global:_sentinelaReales[$Nombre]
  if ($exe) { & $exe @Resto }
}

foreach ($_sntNombre in @($global:_sentinelaReales.Keys)) {
  Set-Item -Path "function:global:$_sntNombre" -Value ([scriptblock]::Create(
    "param([Parameter(ValueFromRemainingArguments=`$true)]`$Resto) _Sentinela-Despachar '$_sntNombre' @Resto"
  ))
}

foreach ($_sntNombre in @('workspace-manager','glory-sentinel','varsense','Arranque')) {
  Set-Item -Path "function:global:$_sntNombre" -Value ([scriptblock]::Create(
    "param([Parameter(ValueFromRemainingArguments=`$true)]`$Resto) & `$global:_sentinelaBin guardia comprobar -- '$_sntNombre' @Resto; if (`$LASTEXITCODE -ne 0) { `$global:LASTEXITCODE = 75 }"
  ))
}

if ($global:_sentinelaGit) {
  Set-Item -Path 'function:global:git' -Value {
    param([Parameter(ValueFromRemainingArguments=$true)]$Resto)
    $primero = if ($Resto.Count -gt 0) { [string]$Resto[0] } else { '' }
    if (@('push','reset','clean','add') -contains $primero) {
      & $global:_sentinelaBin guardia comprobar -- git @Resto
      if ($LASTEXITCODE -ne 0) { $global:LASTEXITCODE = 75; return }
    }
    & $global:_sentinelaGit @Resto
  }
}

Remove-Variable _sntNombre -ErrorAction SilentlyContinue
