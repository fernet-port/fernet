# FERNET - lanzador (basado en VODKA 0.7.6, GPL-3.0-or-later)
# Arranca el juego con el motor de FERNET (fernet-motor.exe). Todo lo que usa
# esta en esta carpeta, asi que la carpeta se puede mover o pasar a otra PC.
# La carpeta del juego y las opciones salen de launcher-config.json, que
# escribe FERNET.exe: la primera vez en una PC, abri FERNET.exe y elegi el juego.
param([switch]$PrepararShaders, [switch]$Medir)

$root = $PSScriptRoot
$exe  = Join-Path $root 'fernet-motor.exe'

function Paso($t) { Write-Host "[FERNET] $t" -ForegroundColor Yellow }

# 0a) Launcher nuevo (motor\FERNET.exe): reemplaza al de la carpeta si FERNET esta cerrado
if (Test-Path "$root\motor\FERNET.exe") {
    try {
        Move-Item "$root\motor\FERNET.exe" "$root\FERNET.exe" -Force -ErrorAction Stop
        Paso 'Launcher actualizado.'
    } catch {
        Paso 'Cerra FERNET.exe para actualizar el launcher (se actualiza la proxima vez).'
    }
}

# 0b) Instalar el motor de FERNET si llego uno nuevo (motor\*.zip -> fernet-motor.exe)
$zip = Get-ChildItem "$root\motor\fernet-motor-*.zip" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime | Select-Object -Last 1
$instalado = "$root\motor\instalado.txt"
if ($zip -and ((Get-Content $instalado -ErrorAction SilentlyContinue) -ne $zip.Name -or -not (Test-Path $exe))) {
    Paso "Instalando motor $($zip.Name)..."
    Expand-Archive -LiteralPath $zip.FullName -DestinationPath $root -Force
    Set-Content $instalado $zip.Name
    # Borrar lo viejo: el motor con el nombre anterior y los zips de versiones anteriores
    if ((Test-Path $exe) -and (Test-Path "$root\vodka.exe")) { Remove-Item "$root\vodka.exe" -Force -ErrorAction SilentlyContinue }
    Get-ChildItem "$root\motor\fernet-motor-*.zip" | Where-Object { $_.Name -ne $zip.Name } | Remove-Item -Force -ErrorAction SilentlyContinue
    $fuentes = Get-ChildItem "$root\codigo-fuente\fernet-*-src.zip" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime
    if ($fuentes.Count -gt 1) { $fuentes | Select-Object -First ($fuentes.Count - 1) | Remove-Item -Force -ErrorAction SilentlyContinue }
}
if (-not (Test-Path $exe)) { Write-Host "Falta $exe" -ForegroundColor Red; exit 1 }

# 1) La carpeta del juego y las opciones, de la configuracion del launcher
$config = $null
if (Test-Path "$root\launcher-config.json") {
    try { $config = Get-Content "$root\launcher-config.json" -Raw -Encoding UTF8 | ConvertFrom-Json } catch { $config = $null }
}
$gameDir = if ($config -and $config.paths.gameDir) { [string]$config.paths.gameDir } else { '' }
$game    = if ($gameDir) { Join-Path $gameDir 'game_scarlett_master.exe' } else { '' }
if (-not $game -or -not (Test-Path $game)) {
    Write-Host ''
    Write-Host 'No se encontro el juego.' -ForegroundColor Red
    Write-Host 'Abri FERNET.exe, elegi la carpeta del juego (la que tiene game_scarlett_master.exe) y volve a probar.' -ForegroundColor Red
    exit 1
}
$launch = if ($config) { $config.launch } else { $null }
New-Item -ItemType Directory -Force -Path "$root\cache\shaders", "$root\data", "$root\logs" | Out-Null

# 2) Perfil del driver de NVIDIA para el motor (heap de shaders): una vez por PC y por motor.
#    La primera vez Windows pide permiso de administrador.
$sello = (Get-Item $exe).LastWriteTimeUtc.Ticks
$marcaNv = "$root\cache\fernet-nvprofile.txt"
if ((Get-Content $marcaNv -ErrorAction SilentlyContinue) -ne "$env:COMPUTERNAME $sello") {
    & $exe nvprofile | Out-Null
    $nv = $LASTEXITCODE
    if ($nv -eq 2) {
        Paso 'Windows te va a pedir permiso de administrador una vez (perfil de NVIDIA para el motor).'
        try {
            $p = Start-Process -FilePath $exe -ArgumentList 'nvprofile' -Verb RunAs -Wait -WindowStyle Hidden -PassThru
            $nv = $p.ExitCode
        } catch { Paso 'No se aplico el perfil de NVIDIA (permiso rechazado).' }
    }
    if ($nv -eq 0) { Set-Content $marcaNv "$env:COMPUTERNAME $sello" }
}

# Variables (las mismas que pone el launcher con tu configuracion)
Get-ChildItem Env: | Where-Object { $_.Name -like 'LARP_*' } | ForEach-Object { Remove-Item "Env:$($_.Name)" }
$env:LARP_LOG            = 'info'
$env:NO_COLOR            = '1'
$env:LARP_GAME_DIR       = $gameDir
$env:LARP_CACHE_DIR      = "$root\cache"
$env:LARP_DATA_DIR       = "$root\data"
$env:LARP_SHADER_REPLACE = "$root\shader-replace"
$env:LARP_DLSS_PATH      = "$root\dlss"
$env:LARP_FSR_PATH       = "$root\fsr"
$env:LARP_XESS_PATH      = "$root\xess"
$env:LARP_STREAMLINE_DIR = "$root\streamline"
$env:LARP_RT             = 'hardware'
$env:LARP_ULTRAWIDE      = '0'

$marca = "$root\cache\fernet-preparado.txt"
$hayQuePreparar = $PrepararShaders -or -not (Test-Path $marca) -or ((Get-Content $marca -ErrorAction SilentlyContinue) -ne "$sello")

function Correr($nombre, [string[]]$argumentos) {
    $log = Join-Path "$root\logs" ("{0}-{1:yyyy-MM-dd_HH-mm-ss}.log" -f $nombre, (Get-Date))
    Paso "Log: $log"
    $sw = New-Object System.IO.StreamWriter($log, $false, (New-Object System.Text.UTF8Encoding($false)))
    $sw.AutoFlush = $true
    $ErrorActionPreference = 'Continue'
    Set-Location $root
    & $exe @argumentos 2>&1 | ForEach-Object { $l = "$_"; $sw.WriteLine($l); Write-Host $l }
    $codigo = $LASTEXITCODE
    $sw.Close()
    return $codigo
}

if ($hayQuePreparar) {
    Paso 'Preparando shaders (la primera vez y despues de cada motor nuevo tarda unos minutos)...'
    $c = Correr 'preparar' @('prepare-shaders', $gameDir, '--pipelines')
    if ($c -ne 0) { Paso "La preparacion termino con codigo $c. Mandame el log de la carpeta logs."; exit $c }
    Set-Content $marca "$sello"
}

$bindings = if ($config -and $config.paths.bindings) { [string]$config.paths.bindings } else { "$gameDir\bindings.ini" }
if (Test-Path $bindings) { $env:LARP_MNK_BINDINGS = $bindings }
$env:LARP_OVERLAY_THEME = 'ember'
$consola = 'series-s'
if ($launch) {
    if ($launch.console -in 'series-s', 'series-x') { $consola = $launch.console }
    if ([string]$launch.resolution -match '^\d+x\d+$') { $env:LARP_RESOLUTION = $launch.resolution }
    if ($launch.gameLanguage -and $launch.gameLanguage -ne 'auto') { $env:LARP_GAME_LANGUAGE = $launch.gameLanguage }
    if ($launch.dlssPreset -and $launch.dlssPreset -ne 'default') { $env:LARP_DLSS_PRESET = $launch.dlssPreset }
    $w = [int]$launch.subrenderWorkers
    if ($w -ge 5 -and $w -le 8) { $env:LARP_SUBRENDER_WORKERS = "$w" }
    $env:LARP_LAZY_PIPELINES = if ($launch.lazyPipelines) { '1' } else { '0' }
    $env:LARP_PERF_OVERLAY   = if ($launch.perfOverlay) { '1' } elseif ($launch.fpsCounter) { 'mini' } else { '0' }
    # FERNET: sostener 30 fps y paneles de vidrio (vienen prendidos si no estan en la configuracion)
    $env:FERNET_FPS_GUARD     = if ($launch.fpsGuard -eq $false) { '0' } else { '30' }
    $env:FERNET_OVERLAY_GLASS = if ($launch.overlayGlass -eq $false) { '0' } else { '1' }
    # FERNET: clips (View + RB), 30 fps fijos
    $env:FERNET_CLIPS = if ($launch.clips -eq $false) { '0' } else { '1' }
    $env:FERNET_CLIP_SECONDS = if ($launch.clipSeconds) { "$($launch.clipSeconds)" } else { '30' }
    $env:FERNET_CLIP_MBPS = switch ("$($launch.clipQuality)") { 'liviana' { '10' } 'alta' { '24' } default { '16' } }
    $env:FERNET_CLIPS_AUDIO = if ($launch.clipsAudio) { "$($launch.clipsAudio)" } else { 'juego' }
    if ($launch.clipsDir) { $env:FERNET_CLIPS_DIR = "$($launch.clipsDir)" }
    if ($launch.lock30) { $env:LARP_FRAME_RATE = '30' }
    # Ediciones que cada uno marca en el launcher segun las que tiene
    $tiene = @()
    if ($launch.ultimateEdition) { $tiene += '9PN4LLBR8RCH' }
    if ($launch.viceCityPack)    { $tiene += '9PLVSSH8849X' }
    if ($tiene.Count) { $env:LARP_OWNED = $tiene -join ',' }
    if ($launch.dsTriggerStrength) { $env:LARP_DS_TRIGGER_STRENGTH = $launch.dsTriggerStrength }
}
# FERNET: otro jugador juega su propia partida (data\7952987A\jugadores\<id>\saves).
# Si el jugador elegido ya no esta, no arranca: nunca la partida de otro por error.
Remove-Item Env:FERNET_JUGADOR, Env:FERNET_JUGADOR_NOMBRE -ErrorAction SilentlyContinue
$jugador = if ($launch -and $launch.player) { [string]$launch.player } else { '' }
if ($jugador) {
    $carpetaJugador = "$root\data\7952987A\jugadores\$jugador"
    if ($jugador -cnotmatch '^[a-z0-9][a-z0-9-]{0,31}$' -or -not (Test-Path -LiteralPath $carpetaJugador -PathType Container)) {
        Write-Host ''
        Write-Host "El jugador elegido ($jugador) ya no esta." -ForegroundColor Red
        Write-Host 'Abri FERNET.exe y elegi quien juega en la pagina Jugar.' -ForegroundColor Red
        exit 1
    }
    $nombreJugador = $jugador
    try {
        $lista = Get-Content "$root\data\7952987A\jugadores\jugadores.json" -Raw -Encoding UTF8 | ConvertFrom-Json
        $esta = $lista.jugadores | Where-Object { $_.id -ceq $jugador } | Select-Object -First 1
        if ($esta -and $esta.nombre) { $nombreJugador = [string]$esta.nombre }
    } catch { }
    $env:FERNET_JUGADOR = $jugador
    $env:FERNET_JUGADOR_NOMBRE = $nombreJugador
    Paso "Partida de $nombreJugador"
}
$env:LARP_NO_MODS = '1'   # FERNET arranca sin mods para probar limpio
$nombreLog = 'jugar'
if ($Medir) {
    # Modo medicion: anota en el log donde se va el tiempo de cada frame (placa y procesador)
    $env:LARP_CARD_TIMES = '1'
    $nombreLog = 'medir'
    Paso 'MODO MEDICION activado'
}

$extra = @('--')
if (-not $launch -or $launch.skipIntro) { $extra += '-skipToIIS' }
Paso 'Arrancando GTA VI con FERNET...'
$c = Correr $nombreLog (@('run', $game, '--execute', '--console', $consola) + $extra)
Paso "FERNET termino (codigo $c). Si algo fallo, mandame el ultimo log de la carpeta logs."
