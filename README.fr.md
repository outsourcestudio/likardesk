# LikarDesk

[English](README.md) · [Українська](README.uk.md) · **Français** · [Español](README.es.md) · [Português](README.pt.md) · [简体中文](README.zh-CN.md)

Application de référence gratuite pour les médecins, sur ordinateur. Choisissez votre spécialité et posez une question : l'application trouve la réponse dans les recommandations cliniques et affiche une citation textuelle avec sa source. Sans publicité, sans compte, sans fonctions payantes.

- **Confidentielle.** La recherche et l'IA fonctionnent en local. Les données des patients ne quittent jamais l'ordinateur.
- **Vérifiable.** Chaque résultat de recherche est une citation textuelle avec sa source, son année et sa licence.
- **Fonctionne hors ligne** une fois les modèles et les recommandations téléchargés.
- **Vos documents aussi.** Ajoutez des fichiers PDF, TXT ou MD à côté des recueils prêts à l'emploi.
- **Questions de suivi.** Demandez « et chez l'enfant ? » : l'application affiche la question complète qu'elle a comprise, puis relance la recherche. La conversation n'est jamais enregistrée sur le disque.
- **Interface en 22 langues**, et vous pouvez poser vos questions dans votre langue. L'IA répond dans la langue de l'interface, pas dans celle de la question : changez-la en haut à droite.
- **Mises à jour en un clic.** Une fois par jour, l'application demande à GitHub s'il existe de nouvelles versions et de nouveaux articles. Les questions, les documents et les données des patients ne sont jamais envoyés, et cette vérification peut être désactivée.

> **Ce n'est pas un dispositif médical.** LikarDesk est un outil de référence. Il ne pose pas de diagnostic, ne prescrit pas et ne calcule pas de doses de médicaments. Le médecin prend chaque décision et la vérifie dans la source.

## Doses de médicaments

Un petit modèle d'IA local peut donner un chiffre faux avec assurance : il n'est donc jamais la source d'une dose. Aux questions sur les doses, l'application répond uniquement par des citations textuelles. Si le modèle écrit une dose dans une autre réponse, l'application la masque et renvoie aux citations. Ce filtre reconnaît des formes de texte et peut laisser passer une formulation inhabituelle : vérifiez toujours la dose dans les informations officielles en vigueur du médicament.

## Recueils de recommandations

| Recueil | Nom dans l'application | Articles |
|---|---|---|
| Onco-hématologie et greffe de CSH | Hematology-Oncology & HSCT | 31 |
| Soins palliatifs pédiatriques et nutrition clinique | Pediatric Palliative Care & Clinical Nutrition | 31 |
| Endocrinologie et diabétologie | Endocrinology & Diabetology | 30 |
| Pharmacothérapie pédiatrique | Pediatric Pharmacotherapy | 32 |
| Cardiologie | Cardiology | 30 |
| Médecine générale | Family Medicine | 30 |
| Gynécologie-obstétrique | Obstetrics & Gynecology | 30 |
| Ophtalmologie | Ophthalmology | 30 |
| Oto-rhino-laryngologie (ORL) | Otolaryngology (ENT) | 30 |
| Maladies infectieuses | Infectious Diseases | 30 |
| Dermatologie | Dermatology | 30 |
| Rhumatologie | Rheumatology | 30 |
| Néphrologie | Nephrology | 31 |
| Urologie | Urology | 28 |
| Neurologie | Neurology | 29 |
| Psychiatrie | Psychiatry | 31 |
| Gastro-entérologie et hépatologie | Gastroenterology & Hepatology | 30 |
| Pneumologie | Pulmonology | 32 |
| Médecine dentaire | Dentistry | 30 |
| Anesthésiologie | Anesthesiology | 30 |
| Orthopédie et traumatologie | Orthopedics & Traumatology | 31 |
| Urgences et soins intensifs | Emergency & Intensive Care | 32 |
| Chirurgie générale | General Surgery | 29 |
| Pédiatrie | Pediatrics | 31 |
| Oncologie | Oncology | 33 |

Le dépôt ne contient que la liste des articles. L'application télécharge chaque texte depuis NCBI / Europe PMC sur votre ordinateur, sous la licence Creative Commons propre à l'article. Les recueils ont été composés par un programmeur à partir de publications ouvertes et **n'ont pas encore été relus par un médecin**. Si vous pouvez en relire un, [écrivez-nous](mailto:stetris@gmail.com).

## Installation

Téléchargez le programme d'installation pour macOS (Apple Silicon), Windows ou Linux sur la page [Releases](https://github.com/outsourcestudio/likardesk/releases).

La version macOS est signée et notariée par Apple.

| | Minimum | Pour les réponses de l'IA |
|---|---|---|
| Mémoire | 8 Go | 16 Go |
| Disque | 2 Go | 10 Go |

Le moteur d'IA local ([Ollama](https://github.com/ollama/ollama)) est inclus dans les installateurs Windows et Linux ; sur Mac, l'application le télécharge au premier lancement. Elle vérifie son empreinte SHA-256 avant de le démarrer, puis propose de télécharger deux modèles de Google : `embeddinggemma-biomed` (recherche, ~1,4 Go) et `medgemma2` (réponses, ~7,5 Go).

### Windows : pourquoi un avertissement s'affiche et que faire

À l'ouverture du fichier, Windows affiche une fenêtre bleue, « Windows a protégé votre ordinateur ». Elle apparaît pour tout nouveau programme dont Windows ne connaît pas encore l'éditeur. Cela ne signifie pas qu'un virus a été trouvé. LikarDesk n'a pas encore de certificat de signature payant.

1. Téléchargez le fichier `.exe` uniquement depuis la page [Releases](https://github.com/outsourcestudio/likardesk/releases). Si le navigateur indique que ce fichier est rarement téléchargé, choisissez de le conserver.
2. Ouvrez le fichier. Dans la fenêtre bleue, cliquez sur **Informations complémentaires** (More info).
3. Cliquez sur **Exécuter quand même** (Run anyway), qui apparaît en bas.

<img src="desktop/windows/warning-1-more-info.png" width="360" alt="Fenêtre bleue de Windows avec le lien More info"> <img src="desktop/windows/warning-2-run-anyway.png" width="360" alt="La même fenêtre avec le bouton Run anyway">

Le programme est installé pour vous seul : Windows ne demande donc pas de mot de passe administrateur. Sur un ordinateur de l'hôpital, le service informatique peut bloquer les nouveaux programmes : demandez-lui de l'installer.

## Soutenir le projet

LikarDesk est gratuit et le restera. Les dons financent le développement et la relecture par des médecins : **[comment faire un don](DONATE.fr.md)**.

Vous pouvez aussi aider sans argent : relire un recueil, corriger une traduction ou tester l'application sous Windows ou Linux. Voir [CONTRIBUTING.md](CONTRIBUTING.md) (en anglais).

## Contact

Questions, erreurs dans le contenu médical, bogues : écrivez à **[stetris@gmail.com](mailto:stetris@gmail.com)** ou [ouvrez une demande](https://github.com/outsourcestudio/likardesk/issues/new/choose). N'y mettez jamais de données de patients.

## Compiler depuis les sources

Il faut [Rust](https://rustup.rs), Node.js 22 et les [dépendances système de Tauri](https://v2.tauri.app/start/prerequisites/).

```bash
cd desktop
npm install
npm run tauri dev
```

Tests : `cd desktop/src-tauri && cargo test`

## Finalité

LikarDesk est conçu pour la médecine et la formation médicale : aider les médecins à trouver et à vérifier plus vite les données probantes. L'auteur est opposé à toute utilisation visant à nuire à des personnes. C'est la position de l'auteur, et non une condition supplémentaire de la licence.

## Licence

LikarDesk est créé par [Sergiy Kurash](https://www.linkedin.com/in/sergiy-k-38a8a237/). Le code est sous [licence Apache 2.0](LICENSE) : vous pouvez l'utiliser, le modifier et le distribuer, y compris à des fins commerciales, à condition de conserver la licence et les mentions de droit d'auteur.

Les autres éléments ont leurs propres conditions (détails dans [NOTICE](NOTICE)) :

- **Le nom LikarDesk et le logo** ne sont pas couverts par la licence du code. Une version modifiée doit porter un autre nom et une autre icône : voir les [règles d'utilisation du nom](TRADEMARK.md) (en anglais).
- **Les modèles de Google** ne sont pas inclus et sont soumis aux [conditions Health AI Developer Foundations](https://developers.google.com/health-ai-developer-foundations/terms).
- **Les articles** ont chacun leur licence Creative Commons. Certaines (NC) interdisent l'usage commercial, d'autres (ND) la diffusion de versions modifiées.
- **Ollama** est sous licence MIT.
