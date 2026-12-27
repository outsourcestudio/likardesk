# Microsoft Store package

`store.yml` builds `LikarDesk_<version>_x64.msix`: the app, the guideline lists and the AI engine in one file. The package is unsigned. Microsoft signs it after certification, so it installs without the SmartScreen warning.

GitHub installs a temporarily signed copy, starts the app and checks that the engine inside the package runs a model. The package appears in "Artifacts" only if this check passes.

## Before the first upload

1. Reserve the name `LikarDesk` in [Partner Center](https://partner.microsoft.com/dashboard/apps-and-games/overview).
2. Copy the three values from **Product management → Product identity** into `identity.json`. They are not secret. Until then the package has a test identity and the Store rejects it.
3. Set the version in `src-tauri/tauri.conf.json` to `1.0.0` or higher. The Store does not accept versions that start with 0.

## Differences from the .msi

- The engine is inside the package and is updated together with the app. The NVIDIA add-on is not offered: the packaged engine is read-only and uses graphics cards through Vulkan.
- Uninstalling the app also removes the library and the models, unless the user chose another models folder.
