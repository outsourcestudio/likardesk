# Privacy and code signing

## Privacy

LikarDesk has no accounts, analytics or telemetry. Questions, documents and case notes are processed on your computer. Conversations and case notes are kept in memory only and disappear when the app closes.

The app connects to the internet only to download what you ask for:

| Address | Purpose |
|---|---|
| github.com | local AI engine (on a Mac; on Windows and Linux only if the copy in the installer is damaged) |
| registry.ollama.ai | AI models |
| ncbi.nlm.nih.gov, ebi.ac.uk | texts of the articles in a guideline set |

These services see your IP address and what is being downloaded. They do not receive your questions, documents or notes. Links you click open in your browser.

## Code signing

Release files are built from this repository by GitHub Actions. Current signing status is stated in the notes of each release.
