# LikarDesk

**English** · [Українська](README.uk.md) · [Français](README.fr.md) · [Español](README.es.md) · [Português](README.pt.md) · [简体中文](README.zh-CN.md)

Free desktop reference app for physicians. Choose your specialty and ask a question: the app finds the answer in clinical guidelines and shows a verbatim quote with its source. No ads, no accounts, no paid features.

- **Private.** Search and AI run locally. Patient data never leaves the computer.
- **Verifiable.** Every search result is a verbatim quote with its source, year and licence.
- **Works offline** once the models and the guidelines are downloaded.
- **Your documents too.** Add PDF, TXT or MD files next to the ready-made guideline sets.
- **Follow-up questions.** Ask "and in children?" and the app shows the complete question it understood, then searches again. The conversation is never saved to disk.
- **22 interface languages**, and you can ask questions in your own language. The AI answers in the interface language, not in the language of the question: change it at the top right.
- **Updates in one click.** Once a day the app asks GitHub for new versions and new articles. Questions, documents and patient data are never sent, and the check can be turned off.

> **Not a medical device.** LikarDesk is a reference tool. It does not diagnose, prescribe or calculate drug doses. The physician makes every decision and checks it against the source.

## Drug doses

A small local AI model can state a wrong number convincingly, so it is never the source of a dose. Questions about doses are answered with verbatim quotes only. If the model writes a dose in another answer, the app hides it and points to the quotes. This filter works by recognising text patterns and can miss an unusual wording, so always check doses against the current official product information.

## Guideline sets

| Set | Articles |
|---|---|
| Hematology-Oncology & HSCT | 31 |
| Pediatric Palliative Care & Clinical Nutrition | 31 |
| Endocrinology & Diabetology | 30 |
| Pediatric Pharmacotherapy | 32 |
| Cardiology | 30 |
| Family Medicine | 30 |
| Obstetrics & Gynecology | 30 |
| Ophthalmology | 30 |
| Otolaryngology (ENT) | 30 |
| Infectious Diseases | 30 |
| Dermatology | 30 |
| Rheumatology | 30 |
| Nephrology | 31 |
| Urology | 28 |
| Neurology | 29 |
| Psychiatry | 31 |
| Gastroenterology & Hepatology | 30 |
| Pulmonology | 32 |
| Dentistry | 30 |
| Anesthesiology | 30 |
| Orthopedics & Traumatology | 31 |
| Emergency & Intensive Care | 32 |
| General Surgery | 29 |
| Pediatrics | 31 |
| Oncology | 33 |

The repository holds only the list of articles. The app downloads each text from NCBI / Europe PMC to your computer under that article's own Creative Commons licence. The sets were selected by a programmer from open publications and **have not yet been reviewed by a physician**. If you can review one, please [write to us](mailto:stetris@gmail.com).

## Install

Download the installer for macOS (Apple Silicon), Windows or Linux from the [Releases](https://github.com/outsourcestudio/likardesk/releases) page.

The macOS version is signed and notarized by Apple.

| | Minimum | For AI answers |
|---|---|---|
| Memory | 8 GB | 16 GB |
| Disk | 2 GB | 10 GB |

The local AI engine ([Ollama](https://github.com/ollama/ollama)) is inside the Windows and Linux installers; on a Mac the app downloads it on first launch. The app checks its SHA-256 before starting it, then offers to download two Google models: `embeddinggemma-biomed` (search, ~1.4 GB) and `medgemma2` (answers, ~7.5 GB).

### Windows: why there is a warning and what to do

When you open the file, Windows shows a blue window, "Windows protected your PC". It appears for every new program whose publisher Windows does not know yet. It does not mean that a virus was found. LikarDesk has no paid signing certificate yet.

1. Download the `.exe` file only from the [Releases](https://github.com/outsourcestudio/likardesk/releases) page. If the browser says that the file is not commonly downloaded, choose to keep it.
2. Open the file. In the blue window click **More info**.
3. Click **Run anyway**, which appears at the bottom.

<img src="desktop/windows/warning-1-more-info.png" width="360" alt="Blue Windows window with the More info link"> <img src="desktop/windows/warning-2-run-anyway.png" width="360" alt="The same window with the Run anyway button">

The program is installed for you only, so Windows does not ask for an administrator password. On a hospital computer the IT department may block new programs: ask them to install it.

## Support the project

LikarDesk is free and will stay free. Donations pay for development and for review by physicians: **[how to donate](DONATE.md)**.

You can also help without money: review a guideline set, fix a translation, or test the app on Windows or Linux. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Contact

Questions, errors in medical content, bugs: write to **[stetris@gmail.com](mailto:stetris@gmail.com)** or [open a request](https://github.com/outsourcestudio/likardesk/issues/new/choose). Never include patient data.

## Build from source

You need [Rust](https://rustup.rs), Node.js 22 and the [Tauri system dependencies](https://v2.tauri.app/start/prerequisites/).

```bash
cd desktop
npm install
npm run tauri dev
```

Tests: `cd desktop/src-tauri && cargo test`

| Folder | Contents |
|---|---|
| `desktop/ui` | interface (plain JavaScript) |
| `desktop/src-tauri` | app core (Rust) |
| `desktop/engine` | pinned AI engine version and its checksums |
| `packs` | guideline sets |
| `app.py`, `static`, `scripts` | an earlier web demo, see [DEMO.md](DEMO.md) |

## Purpose

LikarDesk is made for medicine and medical education: to help physicians find and check evidence faster. The author is against using it to harm people. This is the author's position, not an additional condition of the licence.

## Licence

LikarDesk is created by [Sergiy Kurash](https://www.linkedin.com/in/sergiy-k-38a8a237/). The code is under [Apache License 2.0](LICENSE): you may use, change and distribute it, including commercially, if you keep the licence and copyright notices.

Other parts have their own terms (details in [NOTICE](NOTICE)):

- **The name LikarDesk and the logo** are not covered by the code licence. A modified version needs another name and icon: see the [name rules](TRADEMARK.md).
- **Google models** are not included and are subject to the [Health AI Developer Foundations terms](https://developers.google.com/health-ai-developer-foundations/terms).
- **Articles** are under their own Creative Commons licences. Some (NC) forbid commercial use, some (ND) forbid distributing modified versions.
- **Ollama** is under the MIT licence.
