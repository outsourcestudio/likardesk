# LikarDesk

[English](README.md) · [Українська](README.uk.md) · [Français](README.fr.md) · **Español** · [Português](README.pt.md) · [简体中文](README.zh-CN.md)

Aplicación de consulta gratuita para médicos, para ordenador. Elija su especialidad y haga una pregunta: la aplicación encuentra la respuesta en guías clínicas y muestra una cita textual con su fuente. Sin publicidad, sin cuentas y sin funciones de pago.

- **Privada.** La búsqueda y la IA funcionan en local. Los datos de los pacientes nunca salen del ordenador.
- **Verificable.** Cada resultado de búsqueda es una cita textual con su fuente, año y licencia.
- **Funciona sin conexión** una vez descargados los modelos y las guías.
- **También sus documentos.** Añada archivos PDF, TXT o MD junto a las colecciones ya preparadas.
- **Preguntas de seguimiento.** Pregunte «¿y en niños?»: la aplicación muestra la pregunta completa que ha entendido y busca de nuevo. La conversación nunca se guarda en el disco.
- **Interfaz en 22 idiomas**, y puede preguntar en su propio idioma. La IA responde en el idioma de la interfaz, no en el de la pregunta: cámbielo arriba a la derecha.
- **Actualizaciones con un clic.** Una vez al día la aplicación consulta en GitHub si hay versiones y artículos nuevos. Las preguntas, los documentos y los datos de pacientes nunca se envían, y la comprobación se puede desactivar.

> **No es un producto sanitario.** LikarDesk es una herramienta de consulta. No diagnostica, no prescribe ni calcula dosis de medicamentos. El médico toma cada decisión y la comprueba en la fuente.

## Dosis de medicamentos

Un modelo de IA local y pequeño puede dar una cifra errónea de forma convincente, por eso nunca es la fuente de una dosis. Las preguntas sobre dosis se responden solo con citas textuales. Si el modelo escribe una dosis en otra respuesta, la aplicación la oculta y remite a las citas. Este filtro reconoce patrones de texto y puede pasar por alto una redacción poco habitual, así que compruebe siempre la dosis en la ficha técnica oficial vigente del medicamento.

## Colecciones de guías

| Colección | Nombre en la aplicación | Artículos |
|---|---|---|
| Oncohematología y TPH | Hematology-Oncology & HSCT | 31 |
| Cuidados paliativos pediátricos y nutrición clínica | Pediatric Palliative Care & Clinical Nutrition | 31 |
| Endocrinología y diabetología | Endocrinology & Diabetology | 30 |
| Farmacoterapia pediátrica | Pediatric Pharmacotherapy | 32 |
| Cardiología | Cardiology | 30 |
| Medicina de familia | Family Medicine | 30 |
| Obstetricia y ginecología | Obstetrics & Gynecology | 30 |
| Oftalmología | Ophthalmology | 30 |
| Otorrinolaringología | Otolaryngology (ENT) | 30 |
| Enfermedades infecciosas | Infectious Diseases | 30 |
| Dermatología | Dermatology | 30 |
| Reumatología | Rheumatology | 30 |
| Nefrología | Nephrology | 31 |
| Urología | Urology | 28 |
| Neurología | Neurology | 29 |
| Psiquiatría | Psychiatry | 31 |
| Gastroenterología y hepatología | Gastroenterology & Hepatology | 30 |
| Neumología | Pulmonology | 32 |
| Odontología | Dentistry | 30 |
| Anestesiología | Anesthesiology | 30 |
| Ortopedia y traumatología | Orthopedics & Traumatology | 31 |
| Urgencias y cuidados intensivos | Emergency & Intensive Care | 32 |
| Cirugía general | General Surgery | 29 |
| Pediatría | Pediatrics | 31 |
| Oncología | Oncology | 33 |

El repositorio contiene solo la lista de artículos. La aplicación descarga cada texto de NCBI / Europe PMC a su ordenador con la licencia Creative Commons propia del artículo. Las colecciones las seleccionó un programador a partir de publicaciones abiertas y **todavía no las ha revisado ningún médico**. Si puede revisar una, [escríbanos](mailto:stetris@gmail.com).

## Instalación

Descargue el instalador para macOS (Apple Silicon), Windows o Linux en la página [Releases](https://github.com/outsourcestudio/likardesk/releases).

La versión para macOS está firmada y notarizada por Apple.

| | Mínimo | Para respuestas de la IA |
|---|---|---|
| Memoria | 8 GB | 16 GB |
| Disco | 2 GB | 10 GB |

El motor de IA local ([Ollama](https://github.com/ollama/ollama)) va incluido en los instaladores de Windows y Linux; en un Mac, la aplicación lo descarga en el primer inicio. La aplicación comprueba su SHA-256 antes de arrancarlo y después ofrece descargar dos modelos de Google: `embeddinggemma-biomed` (búsqueda, ~1,4 GB) y `medgemma2` (respuestas, ~7,5 GB).

### Windows: por qué aparece una advertencia y qué hacer

Al abrir el archivo, Windows muestra una ventana azul, «Windows protegió su PC». Aparece con cada programa nuevo cuyo editor Windows todavía no conoce. No significa que se haya encontrado un virus. LikarDesk aún no tiene un certificado de firma de pago.

1. Descargue el archivo `.exe` solo desde la página [Releases](https://github.com/outsourcestudio/likardesk/releases). Si el navegador dice que el archivo no se descarga con frecuencia, elija conservarlo.
2. Abra el archivo. En la ventana azul, haga clic en **Más información** (More info).
3. Haga clic en **Ejecutar de todas formas** (Run anyway), que aparece abajo.

<img src="desktop/windows/warning-1-more-info.png" width="360" alt="Ventana azul de Windows con el enlace More info"> <img src="desktop/windows/warning-2-run-anyway.png" width="360" alt="La misma ventana con el botón Run anyway">

El programa se instala solo para usted, por lo que Windows no pide la contraseña de administrador. En un ordenador del hospital, el departamento de informática puede bloquear programas nuevos: pídale que lo instale.

## Apoyar el proyecto

LikarDesk es gratuito y lo seguirá siendo. Las donaciones pagan el desarrollo y la revisión por médicos: **[cómo donar](DONATE.es.md)**.

También puede ayudar sin dinero: revise una colección de guías, corrija una traducción o pruebe la aplicación en Windows o Linux. Consulte [CONTRIBUTING.md](CONTRIBUTING.md) (en inglés).

## Contacto

Preguntas, errores en el contenido médico, fallos: escriba a **[stetris@gmail.com](mailto:stetris@gmail.com)** o [abra una solicitud](https://github.com/outsourcestudio/likardesk/issues/new/choose). No incluya nunca datos de pacientes.

## Compilar desde el código

Necesita [Rust](https://rustup.rs), Node.js 22 y las [dependencias del sistema de Tauri](https://v2.tauri.app/start/prerequisites/).

```bash
cd desktop
npm install
npm run tauri dev
```

Pruebas: `cd desktop/src-tauri && cargo test`

## Finalidad

LikarDesk está hecho para la medicina y la formación médica: para ayudar a los médicos a encontrar y comprobar la evidencia con más rapidez. El autor está en contra de que se use para dañar a las personas. Es la postura del autor, no una condición adicional de la licencia.

## Licencia

LikarDesk es una creación de [Sergiy Kurash](https://www.linkedin.com/in/sergiy-k-38a8a237/). El código está bajo la [licencia Apache 2.0](LICENSE): puede usarlo, modificarlo y distribuirlo, también con fines comerciales, si conserva la licencia y los avisos de derechos de autor.

Las demás partes tienen sus propias condiciones (detalles en [NOTICE](NOTICE)):

- **El nombre LikarDesk y el logotipo** no están cubiertos por la licencia del código. Una versión modificada necesita otro nombre y otro icono: consulte las [reglas de uso del nombre](TRADEMARK.md) (en inglés).
- **Los modelos de Google** no están incluidos y se rigen por los [términos de Health AI Developer Foundations](https://developers.google.com/health-ai-developer-foundations/terms).
- **Los artículos** tienen cada uno su licencia Creative Commons. Algunas (NC) prohíben el uso comercial y otras (ND) la distribución de versiones modificadas.
- **Ollama** tiene licencia MIT.
