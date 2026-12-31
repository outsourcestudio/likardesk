# Privacy and code signing

## Privacy

LikarDesk has no accounts, analytics or telemetry. Questions, documents and case notes are processed on your computer. Conversations and case notes are kept in memory only and disappear when the app closes.

The app connects to the internet to download what you ask for. Once a day it also asks GitHub for a new version and a new list of guideline sets; this check can be turned off. The copy from the Microsoft Store is updated by the Store and asks only for the list.

| Address | Purpose |
|---|---|
| github.com | new versions, the list of guideline sets and their search indexes; local AI engine (on a Mac; on Windows and Linux only if the copy in the installer is damaged) |
| registry.ollama.ai | AI models |
| ncbi.nlm.nih.gov, ebi.ac.uk | texts of the articles in a guideline set |

These services see your IP address and what is being downloaded. They do not receive your questions, documents or notes. Links you click open in your browser.

## Code signing

Release files are built from this repository by GitHub Actions. Current signing status is stated in the notes of each release.
