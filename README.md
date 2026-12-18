<p align="center">
  <img src="docs/img/icono.png" width="96" alt="Icono de Amatla">
</p>

<h1 align="center">Amatla · Estudio de LinkedIn</h1>

<p align="center">
  Organiza, ilustra y publica tu contenido de LinkedIn sin perder la cuenta de qué ya salió.<br>
  Aplicación de escritorio para Windows, macOS y Linux · English / Español
</p>

<p align="center">
  <img src="docs/img/publicaciones.png" width="860" alt="Pantalla de publicaciones de Amatla">
</p>

---

## El problema

Las herramientas de IA (Claude, ChatGPT, Gemini…) son excelentes para redactar publicaciones y mejorar el perfil de LinkedIn. Pero, después de unas cuantas conversaciones:

- ya no sabes **qué mensajes publicaste y cuáles no**;
- el orden que te sugiere la IA **no es el que tú quieres**;
- cada publicación necesita **una imagen** que hay que hacer aparte;
- las mejoras del perfil quedan **dispersas en chats** y nunca terminan en LinkedIn.

**Amatla** reúne todo eso en un solo lugar.

## Qué hace

### 📝 Publicaciones por hacer
- **Pega varios mensajes a la vez**, tal como te los entregó la IA, y Amatla los separa en publicaciones individuales. También puedes importar un archivo Markdown.
- **Ordénalos a tu gusto**: muévelos con las flechas, asígnales una fecha o márcalos como *Publicar ahora*.
- Busca, edita el texto con contador de caracteres (límite de LinkedIn: 3,000) y anota de dónde salió cada idea.
- Selecciona los que vas a publicar hoy y publícalos juntos.

### 🎨 Imágenes automáticas
- Cada mensaje nuevo puede recibir **su propia imagen generada por IA**, basada en el texto.
- Elige quién la crea:
  - **Cloudflare Workers AI (gratis):** FLUX, unas 100 imágenes al día, sin tarjeta.
  - **OpenRouter (de pago):** una sola clave para Nano Banana 2, GPT Image, Seedream o FLUX 3; unos US$0.03–0.07 por imagen.
  - **Google Gemini (de pago):** Nano Banana 2 directo con tu clave de AI Studio (requiere activar la facturación).
- Define una sola vez **el estilo visual** de tus imágenes y su formato: cuadrado (1:1), vertical (4:5) u horizontal (16:9).
- ¿No te convence? Genera otra, agrega una pista ("una oficina con vista al mar, tonos cálidos") o **arrastra una imagen propia** a la ventana.

### 📚 Registro
<img src="docs/img/registro.png" width="860" alt="Registro de publicaciones">

- Lo que publicas **sale de tu lista de pendientes** y pasa al registro, con su fecha y la forma en que se publicó.
- Consulta lo publicado y lo que falta por publicar, copia el texto de nuevo o regresa un mensaje a pendientes.

### 👤 Mi perfil
- Guarda las versiones nuevas de tu **titular, "Acerca de" y experiencia** que preparaste con la IA.
- Cada sección indica si ya está **igual que en LinkedIn** o si **falta pasarla**, y conserva el historial de cambios.
- Copia, abre tu perfil en el navegador, pega y marca *Ya lo actualicé*.

> LinkedIn no permite que aplicaciones externas editen el perfil (esa función está reservada a sus socios), por eso este paso se completa en el navegador, con todo listo para copiar y pegar.

### 🚀 Publicar en LinkedIn
- **Sin configurar nada:** copia el texto y la imagen con un clic y pégalos en LinkedIn.
- **Conectado (opcional):** con un token de LinkedIn, Amatla publica directamente, con imagen incluida, mediante la API oficial (`w_member_social`).

### ⚙️ Ajustes
<img src="docs/img/ajustes.png" width="860" alt="Ajustes de Amatla">

- Idioma de la interfaz: **inglés o español**, con cambio inmediato.
- Servicio de imágenes (Cloudflare, OpenRouter o Gemini), sus claves, modelo y estilo.
- Token y versión de la API de LinkedIn.
- Carpeta de datos a tu elección; por ejemplo, una carpeta sincronizada con la nube.

## Tus datos son tuyos

- Todo se guarda **en tu computadora**, en archivos JSON legibles. No hay cuentas ni servidores intermedios.
- La aplicación solo se comunica con el servicio de imágenes que elijas (**Cloudflare**, **OpenRouter** o **Google Gemini**) y con **LinkedIn** (para publicar), y solo si tú configuras esas conexiones.
- La **versión portable** guarda todo en una carpeta `AmatlaData` junto al programa: puedes llevarla en una memoria USB.

> Las claves de los servicios de imágenes y de LinkedIn se guardan sin cifrar en esa carpeta. No la compartas ni la subas a repositorios públicos.

## Descarga e instalación

[![Última versión](https://img.shields.io/github/v/release/vgarcias/amatla?label=versi%C3%B3n)](https://github.com/vgarcias/amatla/releases/latest)
[![Build Amatla](https://github.com/vgarcias/amatla/actions/workflows/release.yml/badge.svg)](https://github.com/vgarcias/amatla/actions/workflows/release.yml)

Descarga la versión más reciente para tu sistema:

| Sistema | Descarga | Cómo usarla |
|---|---|---|
| **Windows** (instalador) | [⬇️ Amatla-windows-setup.exe](https://github.com/vgarcias/amatla/releases/latest/download/Amatla-windows-setup.exe) | Ejecuta el instalador. No pide permisos de administrador; crea un acceso en el menú Inicio. Los datos se guardan en tu carpeta de usuario. |
| **Windows** (portable) | [⬇️ Amatla-windows-portable.zip](https://github.com/vgarcias/amatla/releases/latest/download/Amatla-windows-portable.zip) | Descomprime y abre `Amatla.exe`. No requiere instalación; los datos viajan con el programa en `AmatlaData`. |
| **macOS** (Apple Silicon e Intel) | [⬇️ Amatla-macos.zip](https://github.com/vgarcias/amatla/releases/latest/download/Amatla-macos.zip) | Descomprime y abre `Amatla.app`. La primera vez: clic derecho → **Abrir** (la app no está firmada por Apple). |
| **Linux** (x86_64) | [⬇️ Amatla-linux-x86_64.tar.gz](https://github.com/vgarcias/amatla/releases/latest/download/Amatla-linux-x86_64.tar.gz) | Extrae y ejecuta `./amatla`, o `./install.sh` para agregarla al menú. |

Todas las versiones anteriores están en [Releases](https://github.com/vgarcias/amatla/releases).

<details>
<summary>Cómo se generan los paquetes</summary>

El flujo [`.github/workflows/release.yml`](.github/workflows/release.yml) compila las cuatro versiones con GitHub Actions:

- **Al publicar una etiqueta `v*`** (por ejemplo `git tag v0.2.0 && git push origin v0.2.0`), compila todo y crea un *Release* con los cuatro archivos; los enlaces de arriba apuntan siempre al más reciente.
- **Manualmente** desde **Actions → Build Amatla → Run workflow**: los archivos quedan como *artifacts* de esa ejecución, sin crear un Release.

El instalador de Windows se arma con [Inno Setup](https://jrsoftware.org/isinfo.php) a partir de [`app/packaging/amatla.iss`](app/packaging/amatla.iss).
</details>

## Primeros pasos

1. Abre Amatla y elige tu idioma (arriba a la derecha).
2. **Para imágenes automáticas:** en *Ajustes → Imágenes automáticas* elige un servicio:
   - **Gratis:** crea una cuenta en [Cloudflare](https://dash.cloudflare.com/sign-up), copia tu *Account ID* (página de Workers AI) y crea un [token de API](https://dash.cloudflare.com/profile/api-tokens) con la plantilla *Workers AI*.
   - **De pago, varios modelos:** crea una clave en [OpenRouter](https://openrouter.ai/settings/keys) y agrega saldo.
   - **De pago, Google:** crea una clave en [Google AI Studio](https://aistudio.google.com/apikey) y activa la facturación (el nivel gratuito no incluye imágenes).
3. **Para publicar desde la app (opcional):** en [LinkedIn Developers](https://www.linkedin.com/developers/apps) crea una app con los productos *Share on LinkedIn* y *Sign In with LinkedIn using OpenID Connect*, genera un token con `openid`, `profile` y `w_member_social`, y pégalo en *Ajustes*. El token dura unos 60 días.
4. Pide a tu IA varias publicaciones, cópialas y usa **Pegar varios mensajes**.

## Compilar desde el código

Requiere [Rust](https://rustup.rs) estable.

```sh
git clone https://github.com/vgarcias/amatla.git
cd amatla/app
cargo run --release
```

Scripts de empaquetado en [`app/packaging/`](app/packaging):
- `amatla.iss` arma el instalador de Windows (Inno Setup).
- `build-linux.sh` arma la versión de Linux.
- `build-macos.sh` arma la de macOS; debe correr en una Mac.

### Tecnología
- **Rust** + [egui / eframe](https://github.com/emilk/egui): interfaz nativa, un solo ejecutable, sin dependencias de ejecución.
- [ureq](https://github.com/algesten/ureq) para las llamadas HTTP a los servicios de imágenes y a LinkedIn.
- Esquema de los datos: [`app/schema/amatla-data.schema.json`](app/schema/amatla-data.schema.json).

```
app/
├── build.rs       # commit, licencias de terceros e icono del .exe (al compilar)
├── assets/        # logo que va dentro de la app
├── src/
│   ├── main.rs    # arranque y ventana
│   ├── app.rs     # interfaz: publicaciones, registro, perfil, ajustes, acerca de
│   ├── store.rs   # datos locales, carpeta portable, guardado
│   ├── api.rs     # imágenes (Cloudflare, OpenRouter, Gemini), LinkedIn y actualizaciones
│   └── i18n.rs    # textos en inglés y español
└── packaging/     # instalador de Windows, scripts para macOS y Linux,
                   # y make_brand_images.py (genera los logos desde branding/)
```

## Estado del proyecto

Versión **0.3.1**, en desarrollo activo.

- ✅ Windows (portable): probada.
- 🟡 Windows (instalador): se genera con GitHub Actions; falta probarlo.
- 🟡 Linux: compila; falta probarla en un equipo Linux.
- 🟡 macOS: se compila con GitHub Actions; falta la primera compilación y probarla.
- 🟡 Las conexiones con Cloudflare, OpenRouter, Gemini y LinkedIn están implementadas; falta validarlas con claves reales.

## Solicitar cambios

Este repositorio no acepta pull requests. Cualquier cambio, corrección o mejora debe solicitarse mediante un *issue*: [Abrir un issue](https://github.com/vgarcias/amatla/issues/new).

## Licencia

[MIT](LICENSE): puedes usar, modificar y distribuir el código libremente, siempre que conserves el aviso de copyright.

---

<p align="center"><sub>Hecho para quienes escriben con IA, pero publican con criterio propio.</sub></p>
