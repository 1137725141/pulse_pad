<div align="center">

[English](../README.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · **Español** · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md)

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

[![Latest release](https://img.shields.io/github/v/release/1137725141/pulse_pad)](https://github.com/1137725141/pulse_pad/releases/latest) [![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](../LICENSE) [![GitHub Stars](https://img.shields.io/github/stars/1137725141/pulse_pad?style=flat)](https://github.com/1137725141/pulse_pad) [![Desktop CI](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml)

**Consulta el uso de CPU y GPU, organiza tus tareas y supervisa tres servidores desde un solo panel.**

**Descargar PulsePad**

[**Windows 10/11 x64 (.exe)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-windows-x64-setup.exe) · [**Ubuntu x86_64 (.deb)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-linux-amd64.deb) · [**macOS Apple Silicon (.dmg)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.dmg)

![PulsePad con CPU, memoria, GPU, almacenamiento, red, tareas, tres VPS y modo Mini](images/overview-es.png)

<sub>Lecturas reales del equipo y datos de ejemplo para las tareas y los tres VPS. Abajo, el modo Mini con tema oscuro.</sub>

⭐ Si PulsePad te resulta útil, dale una [estrella en GitHub](https://github.com/1137725141/pulse_pad) para que más gente lo descubra.

PulsePad se inicia en inglés. Elige uno de los ocho idiomas en **Settings → Language** (Ajustes → Idioma). El cambio es inmediato y se guarda para la próxima vez.

</div>

## Para empezar

- **[Investigar una ralentización](guide.en.md#compare-the-last-minute)** En **Monitor**, mueve el puntero sobre una gráfica para comparar CPU, memoria y red en un mismo instante de los últimos **60 segundos**. Abre CPU o Memoria para ver los 10 primeros. Pulsa un nombre y luego **+ Fijar** para fijarlo. Puedes fijar hasta tres.

- **Averigua qué procesos usan la GPU** Si PulsePad detecta una GPU dedicada en Ubuntu o Windows, activa **Ajustes → Monitoreo → GPU dedicada**. La tarjeta muestra el uso de GPU y VRAM, la temperatura y el consumo eléctrico. Ábrela para ver los procesos ordenados por uso de memoria de vídeo.

- **[Revisar el disco y el tráfico](guide.en.md#follow-disk-usage)** En **Disco**, explora las cinco subcarpetas más grandes de cada nivel. En [Red](guide.en.md#network-and-traffic), consulta las cinco aplicaciones con más tráfico en tiempo real y las listas de subida y bajada de hoy o del mes.

- **[Convertir un texto en tarea](guide.en.md#clipboard-and-privacy)** En **Notas → Portapap.**, elige **+ Tarea** o **+ Nota** junto al texto. El reloj junto a la tarea permite programar un recordatorio periódico o iniciar una sesión de concentración.

- **[Ver una sola línea](guide.en.md#mini-pill)** Pulsa **−** junto al engranaje o haz doble clic en el espacio vacío de la barra de título para activar **Mini**. Pulsa la CPU, la memoria o la velocidad de red para ver los detalles. Otro doble clic restaura el panel.

- **[Comprobar un servidor](vps.en.md)** Sigue hasta tres equipos en **VPS**. Pulsa la latencia para consultar los últimos cinco minutos. El agente opcional de solo lectura añade gráficas de recursos de hasta 24 horas, procesos destacados y cuotas de tráfico.

El panel mide 320 píxeles lógicos de ancho, o 272 en modo compacto. Pulsa el sol o la luna para cambiar de tema o usa el del sistema. Cada tema recuerda su opacidad.

## Descarga y primer inicio

- **Windows** Ejecuta el instalador y abre PulsePad desde Inicio.
- **Ubuntu** Haz doble clic en el DEB, elige Instalar y abre PulsePad desde Aplicaciones.
- **macOS** Abre el DMG, arrastra PulsePad a Aplicaciones y ábrelo desde allí.

Si usas v1.12.0 o anterior, cierra la aplicación e instala manualmente una vez. Conservarás tus ajustes y notas. Después podrás actualizar desde los ajustes. La desinstalación conserva tus datos.

El instalador de Windows no está firmado. La aplicación para Mac tiene firma ad hoc y no está notarizada. Verifica el origen y sigue las indicaciones del sistema. [Verificar SHA-256 y migrar accesos directos](install.md) · [SHA256SUMS.txt](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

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
