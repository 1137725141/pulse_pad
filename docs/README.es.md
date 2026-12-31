<div align="center">

[简体中文](../README.md) · [English](README.en.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · **Español** · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md)

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

[![Latest release](https://img.shields.io/github/v/release/1137725141/pulse_pad)](https://github.com/1137725141/pulse_pad/releases/latest) [![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](../LICENSE) [![GitHub Stars](https://img.shields.io/github/stars/1137725141/pulse_pad?style=flat)](https://github.com/1137725141/pulse_pad) [![Desktop CI](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml)

**Supervisa tu equipo, toma notas y consulta tus servidores en un pequeño panel de escritorio.**

[Instalación](#descarga-y-primer-inicio) · [Ubuntu x86_64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-linux-x86_64) · [macOS Apple Silicon](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.tar.gz) · [Windows x64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-windows-x86_64.exe) · [SHA256](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

![Monitor, tareas y selector de idioma en modo claro y vista Mini en modo oscuro](images/overview.png)

<sub>Cuatro vistas de la misma ventana con datos de ejemplo.</sub>

⭐ Si PulsePad te resulta útil, dale una [estrella en GitHub](https://github.com/1137725141/pulse_pad) para que más gente lo descubra.

PulsePad se inicia en inglés. Elige uno de los ocho idiomas en **Settings → Language** (Ajustes → Idioma). El cambio es inmediato y se guarda para la próxima vez.

<sub>English · 简体中文 · 繁體中文 · 日本語 · 한국어 · Español · Français · Português (Brasil)</sub>

</div>

## Para empezar

- **[Investigar una ralentización](guide.en.md#compare-the-last-minute)** En **Monitor**, mueve el puntero sobre una gráfica para comparar CPU, memoria y red en un mismo instante de los últimos **60 segundos**. Abre CPU o Memoria para ver los 10 primeros. Pulsa un nombre y luego **+ Fijar** para fijarlo. Puedes fijar hasta tres.

- **[Revisar el disco y el tráfico](guide.en.md#follow-disk-usage)** En **Disco**, explora las cinco subcarpetas más grandes de cada nivel. En [Red](guide.en.md#network-and-traffic), consulta las cinco aplicaciones con más tráfico en tiempo real y las listas de subida y bajada de hoy o del mes.

- **[Convertir un texto en tarea](guide.en.md#clipboard-and-privacy)** En **Notas → Portapap.**, elige **+ Tarea** o **+ Nota** junto al texto. El reloj junto a la tarea permite programar un recordatorio periódico o iniciar una sesión de concentración.

- **[Ver una sola línea](guide.en.md#mini-pill)** Pulsa **−** junto al engranaje o haz doble clic en el espacio vacío de la barra de título para activar **Mini**. Pulsa la CPU, la memoria o la velocidad de red para ver los detalles. Otro doble clic restaura el panel.

- **[Comprobar un servidor](vps.en.md)** Sigue hasta tres equipos en **VPS**. Pulsa la latencia para consultar los últimos cinco minutos. El agente opcional de solo lectura añade gráficas de recursos de hasta 24 horas, procesos destacados y cuotas de tráfico.

El panel mide 320 píxeles lógicos de ancho, o 272 en modo compacto. Pulsa el sol o la luna para cambiar de tema o usa el del sistema. Cada tema recuerda su opacidad.

## Descarga y primer inicio

Descarga arriba el archivo de tu plataforma y **SHA256SUMS.txt** de la misma [versión](https://github.com/1137725141/pulse_pad/releases/latest). Abre una terminal en la carpeta de descarga. El monitor local y las notas funcionan sin cuenta ni servidor.

### Ubuntu · x86_64

El comando inicia PulsePad solo si se verifica el archivo. Para añadir un icono al menú de aplicaciones, consulta la [instalación desde el código fuente](development.en.md#ubuntu).

```sh
grep '  pulse_pad-linux-x86_64$' SHA256SUMS.txt | sha256sum -c - &&
  chmod +x ./pulse_pad-linux-x86_64 &&
  ./pulse_pad-linux-x86_64
```

### Windows 10 / 11 · x64

Descarga **`pulse_pad-windows-x86_64.exe`** y la lista de sumas de la misma versión. Abre PowerShell en la carpeta de descargas y ejecuta los comandos siguientes. Tras verificar el archivo, haz doble clic en él. No necesitas instalar Rust. Guárdalo en una carpeta con permisos de escritura para recibir actualizaciones desde la aplicación.

```powershell
$file = 'pulse_pad-windows-x86_64.exe'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
if ((Get-Content -LiteralPath SHA256SUMS.txt) -notcontains "$hash  $file") { throw 'SHA-256 mismatch' }
'SHA-256 OK'
```

El ejecutable no está firmado. Comprueba el origen y la suma de verificación y sigue las indicaciones de seguridad de Windows. Los datos se guardan en `%LOCALAPPDATA%\PulsePad`. Windows muestra la velocidad en tiempo real, el tráfico total y los últimos siete días. Las clasificaciones por aplicación solo están disponibles en Ubuntu y macOS.

### macOS · Apple Silicon

Para la primera instalación, verifica el archivo `PulsePad-macos-arm64.tar.gz`.

```sh
grep '  PulsePad-macos-arm64[.]tar[.]gz$' SHA256SUMS.txt | shasum -a 256 -c -
```

Cuando veas `OK`, descomprime el archivo, arrastra **PulsePad.app** a Aplicaciones y ábrela. La app lleva una firma ad hoc y no ha pasado la notarización de Apple. Si macOS bloquea el primer inicio, confirma que confías en el origen antes de seleccionar **Ajustes del Sistema → Privacidad y seguridad → Abrir igualmente**.

En las tres plataformas, pulsa el engranaje → **Actualizaciones** para buscar actualizaciones. Al iniciar PulsePad de nuevo, se muestra u oculta la ventana existente.

## Atajos de teclado

Con la ventana activa, pulsa `Ctrl+1`, `Ctrl+2` o `Ctrl+3` para ir a Monitor, Notas o VPS. En Mac también puedes usar `⌘` en lugar de `Ctrl` en los siguientes atajos.

- `Ctrl+T` añade una tarea, `Ctrl+N` crea una nota y `Ctrl+F` busca en tareas, notas e historial del portapapeles.
- `Ctrl+Shift+P` activa o desactiva el modo de privacidad. Al compartir pantalla, oculta las notas, los datos de los equipos y los nombres de procesos, y pausa el registro del portapapeles.

## Datos y privacidad

- **En tu equipo.** La configuración, las tareas, las notas y los favoritos se guardan en archivos locales sin cifrar. El portapapeles conserva hasta 25 textos. Las entradas temporales desaparecen al salir. Pulsa **Pausa 10 min** antes de copiar datos sensibles.
- **Conexiones.** Puedes desactivar la búsqueda de actualizaciones en GitHub al inicio. La supervisión de VPS y las pruebas de red son opcionales. Para medir la latencia basta con un puerto de un servicio que ya tengas en tu servidor. Usa una red privada cifrada como Tailscale para el agente y mantén su puerto y su credencial fuera del alcance público.

## Consumo de recursos

PulsePad usa Rust, renderizado por software con Slint y contadores nativos. Cada celda muestra el **uso medio de CPU en un núcleo / pico de memoria del proceso** en [Desktop CI para v1.9.0](development.en.md#reading-the-benchmarks).

| Modo | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| Panel oscuro | 0,197 % / 22,01 MB | 1,106 % / 24,73 MB |
| Mini | 0,115 % / 21,99 MB | 0,378 % / 19,07 MB |
| Oculto | 0,033 % / 22,38 MB | 0,133 % / 24,68 MB |

Cada prueba incluye 10 segundos de calentamiento y al menos 61 segundos de medición. Linux registra VmHWM y macOS el pico de memoria física atribuida al proceso. Los resultados varían según el equipo, el sistema y la carga.

## Más información

[Guía de escritorio](guide.en.md) · [Configuración y diagnóstico de VPS](vps.en.md) · [Compilación y rendimiento](development.en.md) (guías en inglés) · [Informar de un problema](https://github.com/1137725141/pulse_pad/issues)

Incluye la versión, el sistema operativo y los pasos para reproducir el problema. Oculta los datos privados en las capturas y evita adjuntar archivos de configuración o notas.

## Licencia

PulsePad se distribuye bajo la Licencia Pública General de GNU, solo en su versión 3 (GPL-3.0-only). Los componentes y recursos de terceros conservan sus propias licencias.

[Licencia completa](../LICENSE) · [Avisos de terceros](../THIRD_PARTY_NOTICES.md) · [Licencias y código fuente correspondiente](licensing.md)
