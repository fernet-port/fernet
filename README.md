<p align="center">
  <img src="branding/icono-1024.png" width="128" alt="FERNET">
</p>

<h1 align="center">FERNET</h1>

<p align="center">
  <b>GTA VI de Xbox Series en tu PC, pensado para placas RTX serie 20.</b><br>
  Fork de <a href="https://github.com/skuza-oss/vodka">VODKA</a> · GPL-3.0-or-later · Windows 10/11 x64
</p>

<p align="center">
  <a href="../../releases/latest"><b>Descargar la última versión</b></a> ·
  <a href="CHANGELOG.md">Novedades</a> ·
  <a href="#instalación">Instalación</a> ·
  <a href="#problemas-comunes">Problemas comunes</a>
</p>

---

FERNET corre la versión de Xbox Series del juego en Windows a partir de **tu propia copia**. Parte de VODKA y apunta a una sola cosa: que una **RTX 2060, 2070 o 2080** llegue a **30 fps estables en 1080p** con DLSS, sin que la imagen se vea peor de lo necesario.

> **Este repositorio y sus descargas no contienen archivos, código, arte ni partidas del juego.** Necesitás tu propia copia de la versión de Xbox Series. FERNET es un proyecto independiente: no está afiliado al desarrollador ni a la editora del juego, ni a VODKA ni a LARP.

## Qué cambia respecto de VODKA

### Rendimiento en RTX serie 20
- **DLSS con el preset E por defecto en Turing.** En las RTX 20 el modelo K (transformer) cuesta más de lo que devuelve; el E (CNN) da casi la misma imagen con más fps. En RTX 30 o más nuevas sigue el K.
- **Perfil de gráficos para RTX 20** (`settings.ini`): relieve (POM), partículas y dispersión en piel en bajo, distancia de dibujado al 70 % y las opciones que no aportaban nada en estas placas, apagadas.
- **Prueba automática de rendimiento (F12).** Con el personaje quieto, cambia una opción por vez, mide el tiempo de cada cuadro contra la configuración de antes y de después, y vuelve todo a como estaba. Al terminar muestra las opciones que ganaron fps de forma clara y **aplica las que marques** (se guardan como si las cambiaras desde F10). Solo propone mejoras más grandes que el margen de error y medidas con la placa como límite.
- **Panel F9 con el uso real de la placa** (`placa N % ocupada`), para saber si el límite es la GPU, el procesador o la carga de texturas.

### Overlay del juego
- **Paneles de vidrio esmerilado** (F9, F10, avisos, "Compiling pipelines" y F12): el juego se ve desenfocado detrás, con esquinas redondeadas y los colores del launcher. Se dibuja solo en el área de cada panel. Para volver a paneles opacos: archivo vacío `overlay-sin-glass.txt` al lado de `fernet-motor.exe`.
- **Letra nueva** (JetBrains Mono, suavizada) en lugar de la letra pixelada.

### Launcher
- **Estilo biblioteca:** portada a lo ancho (podés poner la tuya), última sesión, **tiempo de juego**, **fps promedio** y **uso de RAM y VRAM** de cada partida.
- **Acceso directo con ícono** para abrir el juego desde el escritorio o el menú Inicio como si estuviera instalado.
- **Carpeta portable:** se puede mover o copiar a otra PC; la primera vez pide la carpeta del juego. `Armar carpeta para compartir.cmd` arma una copia limpia (sin tus partidas, tu configuración ni tus registros) y un ZIP.
- **Logo propio opcional:** un `logo.png` al lado de `FERNET.exe` se muestra arriba a la izquierda.
- **Actualizaciones automáticas** desde las versiones de este repositorio, con el SHA-256 verificado antes de instalar.
- Ventana del juego con el título `Grand Theft Auto VI | N fps` y el ícono de `iconos\juego.ico` si lo ponés.
- Sin enlaces a comunidades ni donaciones de terceros.

## Rendimiento

Medido por el autor con el panel F9 (no es un benchmark formal): **RTX 2060 12 GB, Ryzen 7 5800X, 32 GB DDR4-2666, 1920×1080, perfil Series S, DLSS.**

| | Caminando | Manejando |
|---|---|---|
| Perfil RTX 20, antes de usar F12 | ~25 fps | ~25 fps |
| Con los ajustes que propuso F12 | **~35 fps** | **25–27 fps** |

Manejando por la ciudad todavía no llega a 30: es el próximo objetivo. Cada placa es distinta, así que lo mejor es correr **F12** una vez en tu PC.

## Requisitos

- **Windows 10 u 11 de 64 bits.**
- **Placa NVIDIA GeForce RTX** (serie 20 o más nueva) con el driver actualizado. Con 6–8 GB de VRAM usá el perfil Series S. AMD e Intel no están probadas en FERNET.
- Procesador x86-64 con **AVX2** (casi cualquiera de 2015 en adelante).
- **16 GB de RAM** (32 GB recomendados) y el juego en un **SSD**.
- [Microsoft Visual C++ Redistributable x64](https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist) y WebView2 (ya viene en Windows 11).

## Instalación

1. Descargá `FERNET-<versión>-win64.zip` y `SHA256SUMS.txt` de la [última versión](../../releases/latest).
2. *(Opcional)* Comprobá que el ZIP llegó entero: `Get-FileHash -Algorithm SHA256 .\FERNET-<versión>-win64.zip` tiene que dar lo mismo que `SHA256SUMS.txt`.
3. Descomprimilo donde quieras, **fuera de la carpeta del juego** (mejor en un SSD).
4. Abrí **`FERNET.exe`** y elegí la carpeta de tu copia del juego (la que tiene `game_scarlett_master.exe`).
5. Marcá las ediciones del juego que tengas. Vienen desmarcadas.
6. En **Sistema → Componentes**, descargá los que falten (DLSS, Agility SDK, etc.).
7. **Jugar.** La primera vez Windows pide permiso de administrador una sola vez (perfil del driver de NVIDIA para el motor) y el juego prepara los shaders: tarda unos minutos y las primeras partidas pueden tener tirones.

`Jugar FERNET.cmd` hace lo mismo sin abrir el launcher, y `Medir FERNET.cmd` además anota en el registro cuánto tarda cada parte del cuadro.

## En el juego

| Tecla | Qué hace |
|---|---|
| **F9** | Panel de rendimiento (fps, tiempo de cuadro, uso de placa y procesador, memoria). |
| **F10** | Menú de ajustes; los cambios se ven al instante y se guardan en `settings.ini`. |
| **F11** | Oculta el aviso de rendimiento que esté en pantalla. |
| **F12** | Prueba automática de rendimiento (~6 minutos, quedate quieto). Al terminar: flechas y **Espacio** para marcar, **Enter** aplica, **Esc** deja todo como estaba. Con mando: A, X, B. |

## Actualizaciones

Al abrirse, el launcher busca versiones nuevas en este repositorio. Si hay una, la descarga (solo desde github.com), **comprueba el SHA-256** y reemplaza el launcher, el motor y los scripts. **No toca tus partidas, tu configuración ni la portada.** Después de cada motor nuevo el juego vuelve a preparar los shaders una vez.

## Problemas comunes

- **Error de `VCRUNTIME140.dll` o `MSVCP140.dll`:** instalá el Visual C++ Redistributable x64 (ver Requisitos).
- **Tirones y el cartel "Compiling pipelines" las primeras veces:** es normal después de instalar o actualizar; se van cuando termina.
- **Los paneles del juego se ven negros, con rayas o parpadean:** creá `overlay-sin-glass.txt` (vacío) al lado de `fernet-motor.exe`.
- **No encuentra el juego:** abrí `FERNET.exe` y volvé a elegir la carpeta del juego.
- **Para reportar algo,** abrí un *issue* y adjuntá el último archivo de la carpeta `logs`.

## Compilar desde el código

Igual que VODKA: Rust (rustup, con el toolchain de `rust-toolchain.toml`), Visual Studio Build Tools con C++ x64 y el SDK de Windows, el DirectX Shader Compiler, Node.js 24 y pnpm 11.

```powershell
.\scripts\check.ps1          # pruebas del motor y del launcher (no necesitan el juego)
.\scripts\build-release.ps1  # carpeta portable, ZIP y SHA256SUMS en dist\
```

Las versiones se compilan y publican solas en GitHub Actions cuando cambia el número de versión del launcher en `main` (ver `.github/workflows/release.yml`).

## Licencia y créditos

FERNET se distribuye bajo **GPL-3.0-or-later** (ver [LICENSE](LICENSE)). Cada versión publicada incluye el código fuente completo de esa misma versión. El código de terceros conserva sus avisos originales.

- **[VODKA](https://github.com/skuza-oss/vodka)**, de **skuza**, es la base directa de FERNET: motor, launcher, traductor de shaders y casi todo lo que hace andar el juego. Los créditos completos de VODKA y de los proyectos en los que se basa (VIctory, XCL, larp, LarpCity, Darner, OceanDrive, VI-Ultrawide y muchos colaboradores) están en [docs/VODKA-README.md](docs/VODKA-README.md#license-and-credits) y se mantienen tal cual.
- **Tipografías** (SIL Open Font License 1.1): Inter, Fraunces y JetBrains Mono (overlay). Ver `launcher/src/fonts/` y `licenses/`.
- Las bibliotecas de NVIDIA, AMD, Intel y Microsoft que se descargan como componentes tienen sus propias licencias (carpeta `licenses`).
