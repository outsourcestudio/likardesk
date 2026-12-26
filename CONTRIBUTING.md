# Contributing

Thank you for helping. You can write in English or Ukrainian.

**Never post patient data**, even partly anonymised, in requests, screenshots or files.

## Physicians

- **Review a guideline set.** Files are in [`packs`](packs). Tell us which articles are outdated, misleading or missing.
- **Report an error in medical content.** Include the article, the quote and what is wrong. These reports come first.

A new article must be a guideline, consensus or review, have full text in PubMed Central under a Creative Commons licence, and have no later correction or retraction that changes its recommendations.

## Everyone

- Fix a translation in `desktop/ui/i18n.js`.
- Test the app on Windows or Linux and report what happened.

## Code

1. Run `cd desktop/src-tauri && cargo test`.
2. Open a pull request that solves one problem.

Changes that let the AI model state drug doses, or that add dose calculators, are not accepted without review by physicians. No telemetry, no ads, no paid features.

Contributions are accepted under the [Apache License 2.0](LICENSE).
