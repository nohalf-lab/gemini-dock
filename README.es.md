<div align="center">

<img src="docs/assets/logo.png" alt="Logo de gemini-dock" width="84" />

# gemini-dock

**La barra lateral nativa de IA independiente del editor, escrita en Rust puro (~12 MB, cero Electron) — Gemini Web integrado en una sola ventana con sesión persistente e inyección en 1 clic de Habilidades/Reglas/`@file` en Windows, modo `--app` emparejado limpio en Linux y Modo Directo (API / IA local / CLI) en cualquier momento.**

**[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md) · [Español](README.es.md)**

[![CI](https://github.com/nohalf-lab/gemini-dock/actions/workflows/ci.yml/badge.svg)](https://github.com/nohalf-lab/gemini-dock/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/nohalf-lab/gemini-dock?display_name=tag)](https://github.com/nohalf-lab/gemini-dock/releases/latest)
[![Pure Rust](https://img.shields.io/badge/Built%20with-Pure%20Rust-orange.svg)](#compilar-desde-el-código-fuente)
[![License: GPL-3.0-only](https://img.shields.io/badge/License-GPL--3.0--only-blue.svg)](LICENSE)
[![Zero Telemetry](https://img.shields.io/badge/Telemetry-Zero-brightgreen.svg)](#privacidad-términos-de-google-y-aviso-de-marcas)

</div>

---

> **Estado del lanzamiento (nota honesta):** la Release de GitHub `v0.1.0` sigue actualmente como **borrador** (sin publicar), así que `/releases/latest` y las URL de descarga directa devuelven **404** por ahora. Mientras tanto usa [Compilar desde el Código Fuente](#compilar-desde-el-código-fuente) o el artefacto de CI de Windows (**Actions → CI → `gemini-dock-windows-x86_64`**); los instaladores de 1 línea funcionarán en cuanto se publique la release. Consulta también [Límites y Limitaciones Conocidas](#límites-y-limitaciones-conocidas).

## Míralo en Acción

<div align="center">
  <img src="docs/screenshots/demo.gif" alt="Demostración de gemini-dock" width="880" />
</div>

<details open>
<summary><strong>Vista previa en los 5 idiomas incluidos</strong></summary>

| Español | English | 한국어 | 日本語 | 简体中文 |
| :---: | :---: | :---: | :---: | :---: |
| [Ver Español](docs/screenshots/preview-es.png) | [Ver English](docs/screenshots/preview-en.png) | [Ver 한국어](docs/screenshots/preview-ko.png) | [Ver 日本語](docs/screenshots/preview-ja.png) | [Ver 简体中文](docs/screenshots/preview-zh-CN.png) |

![Espacio de trabajo en español de gemini-dock](docs/screenshots/preview-es.png)

</details>

<details>
<summary><strong>Ver Tema Claro, Barra Lateral Compacta, Ajustes en 2 Columnas y Cuenta y Backends</strong></summary>

| Tema Claro | Barra Lateral Compacta |
| :---: | :---: |
| <img src="docs/screenshots/preview-light.png" alt="Tema claro" width="440" /> | <img src="docs/screenshots/preview-sidebar.png" alt="Barra lateral compacta" width="260" /> |

| Diálogo de Ajustes en 2 Columnas | Configuración de Cuenta y Backends |
| :---: | :---: |
| <img src="docs/screenshots/preview-settings.png" alt="Diálogo de Ajustes en 2 Columnas" width="440" /> | <img src="docs/screenshots/preview-login.png" alt="Configuración de Cuenta y Backends" width="440" /> |

</details>

---

## ¿Por qué `gemini-dock` Supera a los Envoltorios Simples de Escritorio de Gemini?

La mayoría de los envoltorios de escritorio para Gemini empaquetan un pesado paquete Electron de ~300 MB solo para abrir una pestaña web sin integración con tu proyecto local, o te atan a un único IDE. **`gemini-dock`** es un ejecutable portátil en Rust puro de ~12 MB que reúne **Gemini Web en una sola ventana** con tus habilidades locales, reglas, código `@file` multi-unidad, `git diff`, Escudo de Secretos y Modo Directo — acoplado junto a **cualquier editor o terminal**.

| Capacidad | `gemini-dock` | Envoltorios Simples de Gemini (Electron) | Gemini en el Navegador | CLI en Terminal |
| :--- | :--- | :--- | :--- | :--- |
| **Gemini Web en Una Ventana** | **Edge WebView2 integrado en Windows** (sesión de Google persistente + ventana externa en 1 clic) y **modo `--app` emparejado limpio en Linux** | Solo envuelve una pestaña web; sin Modo Directo | Pestaña separada del navegador | Sin interfaz Gemini Web |
| **Tamaño y Arranque** | **~12 MB en Rust puro**, binario portátil único (cero Electron; cero carga GTK/WebKitGTK en Linux) | Paquete Electron de ~300 MB y alto consumo de RAM | Carga adicional de pestañas | Ligero, pero solo texto |
| **Habilidades, Reglas y `@file`** | **Inyección directa en 1 clic** de `AGENTS.md`, carpetas `SKILL.md`, 7 flujos (`/goal`..`/fix`), `@file` multi-unidad y `git diff` en la caja de entrada de Gemini (Windows; flujo emparejado de 1 pegado en Linux) | Ninguna — copiar y pegar manualmente cada archivo e instrucción | Ninguna — copiar/pegar y subidas manuales | Sin entorno visual Gemini Web ni gestor de habilidades |
| **Modo Directo y Resiliencia** | Cambia cuando quieras a **Modo Directo** (`GEMINI_API_KEY`, Ollama/LM Studio, Antigravity `agy`, Gemini CLI) con respaldo automático | Limitado solo al plan web | Cambio manual de modelo | Requiere clave API o cuenta empresarial y Node.js |
| **Compatible con Todo** | Se acopla junto a JetBrains, Neovim, VS Code, Unity, terminales — nunca atado a un solo IDE | Ventana aislada sin flujo acoplado al editor | Ventana aparte con cambio constante | Solo dentro de la terminal |
| **Capturas y Errores** | `Ctrl+V` para capturas y `Ctrl+Shift+E` (error + `git diff` en 1 seg) | Solo subida manual | Subida manual y copiar/pegar | Flujo basado solo en texto |
| **Código, Traspaso y Gems** | Tarjetas con resaltado, Copiar en 1 clic, **Copy Handoff** y **Copiar como Instrucciones Gem** | Solo la interfaz web básica | Copiado manual sin contexto local | Texto plano en terminal |
| **Seguridad y Deshacer** | Enmascarado del **Escudo de Secretos** previo al envío + Diff visual + **Deshacer en 1 clic** | Riesgo de filtrar claves; sin deshacer local | Riesgo de filtrar claves; sin deshacer local | Revisión manual |
| **Privacidad y Términos de Google** | WebView2 estándar del sistema / navegador `--app` genuino, búsqueda SQLite 100% local (`Ctrl+K`), tú siempre pulsas Enviar, cero telemetría | Solo historial en la nube | Solo historial en la nube | Según configuración |

---

## Características Destacadas

- **Gemini Web Integrado en Una Sola Ventana (Predeterminado · Sin Clave API · Sin CLI · Sin Node.js)**:
  - **Windows**: Integra `gemini.google.com` directamente dentro de la ventana única de `gemini-dock` mediante **Edge WebView2** nativo del sistema con un **perfil persistente de inicio de sesión de Google** (~12 MB en Rust puro — ¡NO un paquete Electron de 300 MB!). Incluye además un botón de **Ventana Externa en 1 clic** (navegador genuino Chrome/Edge/Brave en modo `--app`) siempre que prefieras una ventana aparte.
  - **Inyección Directa en 1 Clic (Sin Copiar ni Pegar en Windows)**: Combina reglas `AGENTS.md` / `GEMINI.md` / `CLAUDE.md`, carpetas `SKILL.md`, 7 flujos combinables (`/goal`..`/fix`), código local `@file` en varias unidades, `git diff` y enmascarado del **Escudo de Secretos** — un clic inserta tu prompt sanitizado directamente en el cuadro de entrada de Gemini (con copia de respaldo al portapapeles) para que solo lo revises y pulses **Enter**.
  - **Linux**: Abre tu navegador genuino **Chrome, Edge, Brave o Chromium** en modo emparejado sin marcos `--app=https://gemini.google.com/app` con **cero carga de GTK / WebKitGTK** (`glibc >= 2.35`), manteniendo el binario diminuto y portátil en cualquier distribución.
  - Todas las utilidades de `gemini-dock` funcionan a la perfección con Gemini Web, incluidas **Copiar como Instrucciones Gem en 1 clic** e **Historial Local Buscable (`Ctrl+K`)** con archivado de respuestas en 1 clic desde el portapapeles.
- **Modo Directo (Usuarios Avanzados) y Cambio Instantáneo entre 2 Modos**: Alterna entre **Gemini Web** y **Modo Directo** en cualquier momento tanto en Windows como en Linux para respuestas en streaming directo mediante **`GEMINI_API_KEY` Oficial** (plan gratuito en [Google AI Studio](https://aistudio.google.com/apikey), sin terminal ni Node.js), **IA Local** (Ollama, LM Studio, llama.cpp — 100% sin conexión), **[Antigravity CLI (`agy`)](https://antigravity.google)** o **Gemini CLI Oficial** (cuentas Vertex AI / empresariales; Google finalizó el inicio de sesión OAuth individual de Google para Gemini Code Assist), con respaldo automático ante límites.
- **Ajustes en 2 Columnas, Sesiones Agrupadas por Carpeta y Temas Claro/Oscuro**: Cambia entre tema Claro y Oscuro, organiza tus conversaciones en **sesiones agrupadas por carpeta**, personaliza o activa/desactiva el atajo global, gestiona Carpetas Permitidas multi-unidad, abre tu carpeta de perfil persistente de Gemini Web y alterna modos o prueba motores desde un limpio **diálogo de Ajustes en 2 columnas**, con bloques de código resaltados y botón **Copiar** instantáneo.
- **Panel con Pestañas de Habilidades / Reglas / Flujos, Instrucciones Gem y Selector Nativo**: Abre tu panel dedicado de **Habilidades / Reglas / Flujos** para crear habilidades o reglas en línea (con **Cancelar**, **Eliminar** seguro para elementos propios y **Deseleccionar todo**), exportar reglas y habilidades en 1 clic con **Copiar como Instrucciones Gem**, abrir la carpeta en 1 clic, detectar automáticamente `AGENTS.md` / `GEMINI.md` / `CLAUDE.md` y gestionar carpetas permitidas multi-unidad con el selector nativo del sistema.
- **7 Flujos Combinables con `/` y Comandos Rápidos**: Escribe `/` tanto en Gemini Web como en Modo Directo para combinar chips de flujo — `/goal` (ejecución profunda de principio a fin), `/swarm` (divide tareas complejas en subtareas paralelas o análisis estructurado multi-perspectiva), `/boost` (razonamiento profundo), `/plan` (plan paso a paso), `/grill-me` (entrevista interactiva de diseño), `/review` (revisión automática de cambios) y `/fix` (diagnóstico de errores + diff) — junto con comandos útiles como `/compact`, `/find`, `/undo`, `/model`, `/lang` y `/clear`.
- **Modo Opcional Auto-Edit + Escudo de Secretos**: Funciona en modo seguro **Lectura / Sugerencia** por defecto, o activa **Auto-Edit** en Modo Directo para permitir que la CLI oficial de Gemini edite archivos locales directamente con punto de control Git automático, vista Diff y **Deshacer en 1 clic**. El Escudo de Secretos analiza el mensaje y los archivos de texto adjuntos en ambos modos para detectar y enmascarar claves API en un clic antes de que nada llegue a Gemini.
- **Contexto `@`, Capturas `Ctrl+V` y Búsqueda `Ctrl+K` por Pestañas**: Usa `@` para adjuntar archivos multi-unidad, habilidades, `@clipboard`, `@git_diff` o `@recent_errors`; pega capturas con `Ctrl+V` o usa `Ctrl+Shift+E` para adjuntar error + `git diff` en 1 segundo; busca localmente al instante con `Ctrl+K` en pestañas (**`Chats`** / **`Nombres de archivo`** / **`Contenido de archivos`**).
- **Amigable con tu Enfoque y Pantalla Completa + 5 Idiomas**: Las tareas en segundo plano nunca roban el foco, "Siempre visible" se aparta automáticamente durante juegos o vídeos a pantalla completa y soporta **Español, English, 한국어, 日本語 y 简体中文**.

---

## Funciona Junto a Antigravity y Claude Code

¿Ya utilizas **Antigravity** o **Claude Code**? `gemini-dock` se integra con tu entorno actual sin configuraciones duplicadas:

1. **Detección Automática de Reglas (`AGENTS.md` / `GEMINI.md` / `CLAUDE.md`), Habilidades y Carpetas Dedicadas**: Descubre automáticamente los archivos de instrucciones del proyecto (`AGENTS.md`, `GEMINI.md`, `CLAUDE.md`), tus habilidades (`SKILL.md`) de Gemini, Antigravity y Claude Code, y tus carpetas dedicadas de Habilidades y Reglas de `gemini-dock` (con **Abrir carpeta** en 1 clic), mostrándolas en el autocompletado de `@` y `/` con etiquetas claras de origen.
2. **Traspaso Estructurado en 1 Clic (`Copy Handoff`)**: Cada respuesta y diff incluye un botón **Copy Handoff** que copia un bloque Markdown limpio y autocontenido listo para pegar en **Antigravity, Claude Code, Cursor o un PR de GitHub**.
3. **CLI Compañero y Habilidades Listas para Usar**: Permite que Antigravity o Claude Code invoquen `gemini-dock` desde la terminal para segundas opiniones (con Escudo de Secretos y respaldo automático) o búsqueda local:
   ```bash
   gemini-dock ask "Revisa este manejo de errores en Rust en busca de casos límite"
   gemini-dock search "rate limit fallback"
   ```
   Copia nuestras habilidades listas para usar y conformes con los términos en la carpeta de habilidades de tu agente:
   - **Antigravity**: [`integrations/antigravity-skill/SKILL.md`](integrations/antigravity-skill/SKILL.md)
   - **Claude Code**: [`integrations/claude-skill/SKILL.md`](integrations/claude-skill/SKILL.md)

---

## Inicio Rápido (3 Pasos)

1. **Instala (en 1 Línea con Verificación SHA256 o Versión Portátil)**:
   - **Windows x86_64 (PowerShell, sin permisos de administrador — crea accesos directos en Menú Inicio y Escritorio)**:
     ```powershell
     irm https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.ps1 | iex
     ```
     *(Utiliza el entorno de ejecución Microsoft Edge WebView2 preinstalado en Windows 11 y Windows 10 moderno, con respaldo automático al modo `--app` de Chrome/Edge/Brave genuino si WebView2 no está disponible. Opcional: define `$env:GEMINI_DOCK_NO_DESKTOP_SHORTCUT = "1"` antes para omitir el acceso directo del Escritorio. En Windows 10 antiguo con PowerShell 5.1 donde TLS 1.2 no está activado por defecto, antepón `[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12;`. El instalador verifica `SHA256SUMS.txt` y cancela la instalación si falta o no coincide la suma.)*
     > **Nota sobre Windows SmartScreen**: Los ejecutables de lanzamiento son binarios de código abierto sin firma compilados directamente en GitHub Actions, por lo que SmartScreen puede mostrar una advertencia la primera vez. Verifica el hash con `SHA256SUMS.txt` y haz clic en **Más información → Ejecutar de todas formas**.
   - **Linux x86_64 (`glibc >= 2.35`, Ubuntu 22.04+ / Debian 12+ — cero carga GTK/WebKitGTK, crea entrada de lanzador `.desktop`)**:
     ```bash
     curl -fsSL https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
     # O con wget (preinstalado en Ubuntu/Debian):
     wget -qO- https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
     ```
     *(Asegúrate de que `~/.local/bin` esté en tu `$PATH` o ejecuta `~/.local/bin/gemini-dock` directamente. Los binarios precompilados cubren Windows x86_64 y Linux x86_64 con `glibc >= 2.35`; en macOS u otras arquitecturas consulta [Compilar desde el Código Fuente](#compilar-desde-el-código-fuente).)*
   - **O Descarga Portátil**: Obtén **`gemini-dock-windows-x86_64.exe`** o **`gemini-dock-linux-x86_64`** (con `SHA256SUMS.txt`) desde el [Último Lanzamiento](https://github.com/nohalf-lab/gemini-dock/releases/latest) *(actualmente 404 mientras `v0.1.0` siga siendo un borrador sin publicar — ver la nota de estado arriba)*.
2. **Inicia y Elige tu Modo**: Abre `gemini-dock` desde Menú Inicio / Escritorio (o ejecuta `gemini-dock`):
   - **Modo 1 — Gemini Web (Predeterminado · Sin Clave API · Sin CLI · Sin Node.js)**:
     - **Windows (Integrado en Una Sola Ventana)**: Haz clic en **Iniciar Gemini Web** para iniciar sesión en `gemini.google.com` directamente dentro de la ventana única de `gemini-dock` con perfil persistente de Google. Adjunta **Habilidades (`SKILL.md`)**, **Reglas (`AGENTS.md`)**, **7 Flujos combinables (`/goal`..`/fix`)**, **código local `@file` multi-unidad** y **`git diff`** — el **Escudo de Secretos** revisa y enmascara claves sensibles y 1 clic **inyecta tu prompt directamente en la caja de entrada de Gemini** (sin copiar ni pegar; solo revísalo y pulsa **Enter**). También tienes un botón de **Ventana Externa** en la barra superior si prefieres abrir un navegador Chrome/Edge/Brave `--app` independiente. **Si Google bloquea el inicio de sesión dentro del WebView2 integrado, usa ese botón** (inicio de sesión normal del navegador, riesgo cero de bloqueo de cuenta) o cambia a Modo Directo.
     - **Linux (Modo `--app` Emparejado con Navegador Genuino)**: Haz clic en **Abrir Gemini Web y comenzar** para lanzar tu navegador genuino **Chrome, Edge o Brave** en modo sin marcos `--app=https://gemini.google.com/app` acoplado lado a lado (cero carga GTK/WebKitGTK); al enviar, copia de forma segura tu prompt al portapapeles y enfoca Gemini Web para que pulses `Ctrl+V` y revises antes de enviar.
     - En ambos sistemas, usa **Copiar como Instrucciones Gem en 1 clic** para Gemini Gems y archiva respuestas en tu **Historial Local Buscable (`Ctrl+K`)**.
   - **Modo 2 — Modo Directo (Usuarios Avanzados)**:
     Cambia a **Directo** en el compositor (o entra en **Ajustes → Cuenta y Backends**) en cualquier momento en Windows o Linux para streaming directo dentro de `gemini-dock`:
     - **`GEMINI_API_KEY` Oficial (Google AI Studio — Plan Gratuito, Sin Terminal, Sin Node.js)**: Obtén una clave API gratuita en [Google AI Studio](https://aistudio.google.com/apikey), pégala y pulsa **Conectar y guardar**.
     - **IA Local (Ollama / LM Studio / llama.cpp — 100% Sin Conexión, Sin Node.js)**: Introduce la URL de tu servidor local (p. ej. `http://127.0.0.1:11434/v1` para Ollama o `http://127.0.0.1:1234/v1` para LM Studio) y pulsa **Probar conexión**.
     - **Antigravity CLI (`agy`)**: Instala [Antigravity](https://antigravity.google) (`agy`) — `gemini-dock` la detecta automáticamente para chatear y como respaldo ante límites de uso.
     - **Gemini CLI Oficial (`@google/gemini-cli` — Vertex AI / Empresas)**: Compatible con cuentas Vertex AI / empresariales o con tu propia `GEMINI_API_KEY` (requiere Node.js / `npm`). *Nota: Google finalizó el inicio de sesión OAuth individual de Google ("Iniciar sesión con Google") para Gemini Code Assist — los usuarios individuales pueden usar **Modo Gemini Web**, **`GEMINI_API_KEY` Oficial**, **Antigravity (`agy`)** o **IA Local** arriba.*
3. **Invoca en Cualquier Momento**: Pulsa **`Alt + Shift + Space`** cuando quieras para mostrar u ocultar `gemini-dock` junto a tu ventana activa *(personalizable o desactivable en Ajustes)*.
   > *Nota para Linux Wayland*: Los atajos globales dependen del soporte del compositor; si tu compositor Wayland restringe atajos globales, asigna un atajo de escritorio para abrir o enfocar `gemini-dock`.

### Compilar desde el Código Fuente

Requiere la [cadena de herramientas de Rust](https://rustup.rs/) (estable):

```bash
git clone https://github.com/nohalf-lab/gemini-dock.git
cd gemini-dock
cargo build --release --bin gemini-dock
```

En Linux, instala primero los paquetes de desarrollo de Wayland/X11 (consulta la lista exacta de `apt` en [`.github/workflows/ci.yml`](.github/workflows/ci.yml) — no requiere paquetes de GTK ni WebKitGTK).

### Desinstalar

> **Aviso sobre Datos (Windows)**: `%LOCALAPPDATA%\gemini-dock` almacena `gemini-dock.exe` junto con tu historial de chats (`sessions.db`), ajustes (`settings.conf`) y tu perfil persistente de inicio de sesión de Gemini Web integrado. Elimina solo el ejecutable y los accesos directos para conservar tus datos, o borra toda la carpeta para eliminar todo.

- **Windows (PowerShell)** *(cierra `gemini-dock` primero)*:
  ```powershell
  # 1. Eliminar solo el binario y accesos directos (conserva chats, ajustes y perfil de sesión):
  $dir = Join-Path $env:LOCALAPPDATA "gemini-dock"
  Remove-Item (Join-Path $dir "gemini-dock.exe") -Force -ErrorAction SilentlyContinue
  Remove-Item (Join-Path ([Environment]::GetFolderPath("Programs")) "gemini-dock.lnk") -Force -ErrorAction SilentlyContinue
  Remove-Item (Join-Path ([Environment]::GetFolderPath("Desktop")) "gemini-dock.lnk") -Force -ErrorAction SilentlyContinue

  # Opcional — Eliminación completa (TAMBIÉN borra chats, ajustes y perfil de sesión en %LOCALAPPDATA%\gemini-dock):
  # Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue

  # Limpiar PATH de usuario de forma segura sin alterar otras variables %VAR%:
  $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
  $raw = $k.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
  $kept = $raw -split ';' | Where-Object { $_ -and [Environment]::ExpandEnvironmentVariables($_.Trim()).TrimEnd('\').ToLowerInvariant() -ne $dir.TrimEnd('\').ToLowerInvariant() }
  $k.SetValue("Path", ($kept -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString)
  $k.Dispose()
  ```
- **Linux**:
  ```bash
  # Solo binario y lanzador de escritorio (conserva chats y ajustes guardados):
  rm -f ~/.local/bin/gemini-dock ~/.local/share/applications/gemini-dock.desktop ~/.local/share/icons/hicolor/256x256/apps/gemini-dock.png

  # Eliminación completa (también borra chats y ajustes guardados):
  rm -rf ~/.local/bin/gemini-dock ~/.local/share/applications/gemini-dock.desktop ~/.local/share/icons/hicolor/256x256/apps/gemini-dock.png ~/.config/gemini-dock ~/.local/share/gemini-dock
  ```

---

## Atajos Útiles

| Atajo | Acción |
| :--- | :--- |
| **`Alt + Shift + Space`** | Mostrar u ocultar `gemini-dock` desde cualquier lugar *(personalizable o activable/desactivable en Ajustes; depende del compositor en Linux Wayland)* |
| **`@`** | Adjuntar archivos del proyecto en varias unidades, habilidades, `@clipboard`, `@git_diff` o `@recent_errors` |
| **`/`** | Flujos combinables (`/goal`, `/swarm`, `/boost`, `/plan`, `/grill-me`, `/review`, `/fix`), comandos (`/compact`, `/find`, `/undo`, `/model`, `/lang`, `/clear`) y habilidades |
| **`Ctrl + K`** | Búsqueda local con pestañas en **`Chats`**, **`Nombres de archivo`** y **`Contenido de archivos`** |
| **`Ctrl + V`** | Pegar una captura de pantalla directamente desde el portapapeles |
| **`Ctrl + Shift + E`** | Captura de error en 1 segundo (adjunta el error del portapapeles + `git diff` actual) |
| **`Esc`** | Detener inmediatamente una tarea en curso o cerrar el panel abierto |

---

## Límites y Limitaciones Conocidas

- **Inicio de sesión de Google dentro del WebView2 integrado (Windows)** usa el tiempo de ejecución estándar Microsoft Edge WebView2. Google puede rechazar el inicio de sesión dentro de webviews integrados, y `gemini-dock` deliberadamente **no** falsifica el User-Agent, no desactiva banderas de automatización ni engancha endpoints privados (para proteger tu cuenta de Google). Si se bloquea, pulsa **Abrir ventana dividida del navegador oficial** (modo `--app` de Chrome/Edge/Brave genuino, el mismo inicio de sesión de tu navegador) o cambia a **Modo Directo**.
- **Gemini Web integrado es solo para Windows.** Linux y macOS emparejan tu navegador Chromium instalado en modo `--app`. La inyección en 1 clic en la caja de Gemini es solo para Windows; en otros sistemas el prompt se copia al portapapeles para `Ctrl+V`.
- **El Modo Directo aún no ejecuta bucles autónomos de herramientas.** Transmite respuestas y adjunta `@file`, Reglas, Habilidades, flujos, `git diff` y capturas de error como contexto. La edición de archivos o ejecución de shell dirigida por el modelo aún no está conectada al bucle de streaming; Auto-Edit de Gemini CLI sigue siendo opcional y lo ejecuta la CLI oficial.
- **Backend compatible con OpenAI y respaldo.** Los servidores locales sin clave funcionan directamente (Ollama `http://127.0.0.1:11434/v1`, LM Studio `http://127.0.0.1:1234/v1`, llama.cpp, `http://127.0.0.1:8090/v1`, …). Los endpoints externos compatibles con OpenAI que requieren clave la leen de `settings.conf`, `GEMINI_DOCK_LOCAL_API_KEY` u `OPENAI_API_KEY`; la API oficial de Gemini lee `GEMINI_API_KEY` / `GOOGLE_API_KEY`. Las claves aportadas por variables de entorno no se escriben de vuelta en `settings.conf`. Un 401/403 se muestra como error de autenticación con indicación sobre la clave (valor enmascarado) y **no** cambia de proveedor en silencio; 429/timeout dispara la cadena de respaldo (Gemini Pro → Flash → Antigravity → Local) con aviso `[fallback]`. Estas rutas se prueban automáticamente contra un servidor HTTP compatible con OpenAI simulado en el proceso (solo bucle local).
- **Alcance de verificación.** CI ejecuta `cargo fmt --check`, `cargo clippy -D warnings` y toda la suite en `ubuntu-latest`, y compila el binario de Windows en `windows-latest`. El comportamiento exclusivo de Windows (marco DWM, inicio de sesión WebView2, atajos globales, acople de ventanas `--app`) se compila pero CI no lo verifica de forma interactiva. Los binarios de release no están firmados; verifica `SHA256SUMS.txt`.
- **Sin tabla de benchmarks ni telemetría.** `gemini-dock` no recopila nada; chats, ajustes y perfil de WebView2 se quedan en tu equipo.

---

## Privacidad, Términos de Google y Aviso de Marcas

- **Aviso de No Afiliación y Marcas Registradas**: **Proyecto de código abierto no oficial; no está afiliado, respaldado ni patrocinado por Google LLC. Gemini es una marca comercial de Google LLC.** *(Unofficial open-source project; not affiliated with, endorsed by, or sponsored by Google LLC. Gemini is a trademark of Google LLC.)* Todos los demás nombres de productos y marcas pertenecen a sus respectivos propietarios y se mencionan únicamente para describir la interoperabilidad.
- **100% Local y Cero Telemetría**: `gemini-dock` nunca rastrea tu uso, nunca envía datos a terceros y almacena todo el historial, índices de búsqueda y perfil de sesión persistente localmente en tu dispositivo.
- **100% Conforme con los Términos de Google: WebView2 Estándar del Sistema / Navegador `--app` Genuino y Solo API / CLI Oficial**: En el **Modo Gemini Web**, `gemini-dock` muestra `https://gemini.google.com/app` utilizando únicamente el componente estándar del sistema **Edge WebView2** (Windows, con un perfil de usuario local aislado) o tu propio navegador instalado en modo `--app` (Linux y respaldo externo en Windows). En Windows, la inserción en 1 clic simplemente coloca el texto elegido y verificado por el Escudo de Secretos en la caja de entrada visible de Gemini (con copia de seguridad en el portapapeles) para que **tú siempre revises el mensaje y pulses Enviar** — con **cero** extracción de cookies o tokens OAuth/sesión, **cero** ingeniería inversa de APIs privadas, **cero** envíos automatizados por bot, **cero** marcas de depuración remota y **cero** telemetría. En **Modo Directo**, `gemini-dock` usa únicamente la API oficial de Google Gemini, tu endpoint local configurado o las CLIs oficiales [`@google/gemini-cli`](https://github.com/google-gemini/gemini-cli) (Vertex AI / empresarial) / [Antigravity](https://antigravity.google) (`agy`) instaladas por ti, sin ganchos (hooks) sobre editores; cualquier `GEMINI_API_KEY` (o clave de IA local) se guarda localmente en `settings.conf` de uso exclusivo para tu usuario (`0600` en Unix).
  > *Nota: Diseñado para cumplir con los Términos de Servicio de Google según revisión del 8 de diciembre de 2026. Dado que las políticas de terceros pueden cambiar sin previo aviso, no se puede garantizar el cumplimiento perpetuo y corresponde al usuario revisar los términos vigentes.*

---

## Licencia

Publicado bajo la **GNU General Public License v3.0 (GPL-3.0-only)** — consulta [LICENSE](LICENSE) y [NOTICE](NOTICE) para atribuciones de código abierto y avisos de marcas.

<div align="center">

### ⭐ ¿Te gustan las herramientas rápidas y limpias? ¡Dale una estrella a `gemini-dock`!

</div>
