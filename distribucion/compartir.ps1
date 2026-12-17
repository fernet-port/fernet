# FERNET - arma una copia de esta carpeta para pasarle a otra persona.
# Copia el launcher, el motor, las librerias, la portada y el icono, y deja
# afuera lo tuyo: partidas, configuracion del launcher, registros, cache,
# tiempo de juego y lo que solo sirve en placas RTX 40/50.
# Resultado: "..\FERNET para compartir\FERNET" y un zip al lado.

$ErrorActionPreference = 'Stop'
$root      = $PSScriptRoot
$salida    = Join-Path (Split-Path $root -Parent) 'FERNET para compartir'
$destino   = Join-Path $salida 'FERNET'

function Paso($t) { Write-Host "[FERNET] $t" -ForegroundColor Yellow }
function Aviso($t) { Write-Host "[FERNET] $t" -ForegroundColor Red }

# Version: la del motor mas nuevo que haya en la carpeta
$zipMotor = Get-ChildItem -LiteralPath "$root\motor" -Filter 'fernet-motor-*.zip' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime | Select-Object -Last 1
$version = if ($zipMotor) { $zipMotor.BaseName -replace '^fernet-motor-', '' }
           elseif (Test-Path -LiteralPath "$root\motor\instalado.txt") { ((Get-Content -LiteralPath "$root\motor\instalado.txt") -replace '^fernet-motor-|\.zip$', '') }
           else { 'prueba' }
$zipSalida = Join-Path $salida "FERNET-$version.zip"

# Empezar de cero (solo se borra una copia hecha por este mismo script)
if (Test-Path -LiteralPath $destino) {
    if (-not (Test-Path -LiteralPath "$destino\fernet-portable.txt")) {
        Aviso "Ya existe $destino y no la armo este script. Movela o borrala y volve a probar."
        exit 1
    }
    Paso 'Borrando la copia anterior...'
    Remove-Item -LiteralPath $destino -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $destino | Out-Null

function Copiar($nombre) {
    $de = Join-Path $root $nombre
    if (Test-Path -LiteralPath $de) {
        Copy-Item -LiteralPath $de -Destination (Join-Path $destino $nombre) -Recurse -Force
        return $true
    }
    Aviso "No esta $nombre (se sigue sin eso)."
    return $false
}

# 1) Launcher: el nuevo si todavia espera en "motor", si no el de la carpeta
Paso "Copiando el launcher y el motor $version..."
if (Test-Path -LiteralPath "$root\motor\FERNET.exe") {
    Copy-Item -LiteralPath "$root\motor\FERNET.exe" -Destination "$destino\FERNET.exe"
} else {
    [void](Copiar 'FERNET.exe')
}

# 2) Motor: el del zip mas nuevo si no se instalo todavia, si no el de la carpeta
$instalado = Get-Content -LiteralPath "$root\motor\instalado.txt" -ErrorAction SilentlyContinue
if ($zipMotor -and ($instalado -ne $zipMotor.Name -or -not (Test-Path -LiteralPath "$root\fernet-motor.exe"))) {
    Expand-Archive -LiteralPath $zipMotor.FullName -DestinationPath $destino -Force
} else {
    [void](Copiar 'fernet-motor.exe')
}
if (-not (Test-Path -LiteralPath "$destino\fernet-motor.exe")) { Aviso 'Falta fernet-motor.exe: no se puede armar la copia.'; exit 1 }

# 3) Scripts, textos y librerias que necesita el motor
foreach ($f in 'Jugar FERNET.cmd', 'Medir FERNET.cmd', 'fernet.ps1', 'LEEME.txt', 'LICENSE',
               'Armar carpeta para compartir.cmd', 'compartir.ps1') { [void](Copiar $f) }
foreach ($f in 'README.md', 'CHANGELOG.md', 'SDL3.dll', 'sdl3-license.txt', 'xinput1_4.dll') {
    if (Test-Path -LiteralPath (Join-Path $root $f)) { [void](Copiar $f) }
}
Paso 'Copiando librerias (DLSS, FSR, XeSS, Streamline, D3D12)...'
foreach ($d in 'shader-replace', 'licenses') { [void](Copiar $d) }
foreach ($d in 'D3D12', 'dlss', 'fsr', 'xess', 'streamline', 'scripts', 'codigo-fuente') {
    if (Test-Path -LiteralPath (Join-Path $root $d)) { [void](Copiar $d) }
}

# 4) Icono del juego (ventana y barra de tareas)
New-Item -ItemType Directory -Force -Path "$destino\iconos" | Out-Null
if (Test-Path -LiteralPath "$root\iconos\juego.ico") {
    Copy-Item -LiteralPath "$root\iconos\juego.ico" -Destination "$destino\iconos\juego.ico"
}

# 5) Portada del launcher
$portada = Get-ChildItem -LiteralPath $root -File | Where-Object { $_.BaseName -eq 'portada' -and $_.Extension -in '.jpg', '.jpeg', '.png', '.webp' } | Select-Object -First 1
if ($portada) {
    Copy-Item -LiteralPath $portada.FullName -Destination (Join-Path $destino ('portada' + $portada.Extension.ToLower()))
}

# 5b) Logo sobre la portada (logo.png de esta carpeta)
$logo = Get-ChildItem -LiteralPath $root -File | Where-Object { $_.BaseName -eq 'logo' -and $_.Extension -in '.png', '.webp', '.jpg' } | Select-Object -First 1
if ($logo) { Copy-Item -LiteralPath $logo.FullName -Destination (Join-Path $destino ('logo' + $logo.Extension.ToLower())) }

# 6) Ajustes graficos para RTX serie 20 (sin tus partidas ni tu perfil)
$perfil = "$destino\data\7952987A"
New-Item -ItemType Directory -Force -Path $perfil | Out-Null
if (Test-Path -LiteralPath "$root\data\7952987A\settings.ini") {
    Copy-Item -LiteralPath "$root\data\7952987A\settings.ini" -Destination "$perfil\settings.ini"
}

# 7) Marca de carpeta portable: el launcher guarda todo aca y la primera vez pide el juego
Set-Content -LiteralPath "$destino\fernet-portable.txt" -Value 'FERNET portable: el launcher guarda su configuracion en esta carpeta.'

# 8) Zip para mandar
Paso 'Comprimiendo (tarda unos minutos, son casi 1 GB)...'
if (Test-Path -LiteralPath $zipSalida) { Remove-Item -LiteralPath $zipSalida -Force }
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($destino, $zipSalida, [System.IO.Compression.CompressionLevel]::Optimal, $true)

$mb = [math]::Round((Get-Item -LiteralPath $zipSalida).Length / 1MB)
Write-Host ''
Paso "Listo. Carpeta: $destino"
Paso "Zip para mandar ($mb MB): $zipSalida"
Paso 'No incluye tus partidas, tu configuracion, tus registros ni la cache de shaders.'
Start-Process explorer.exe -ArgumentList "`"$salida`""
