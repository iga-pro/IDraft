# End-to-end tests

Drive the real desktop app (`target/debug/idraft`) through
[tauri-driver](https://v2.tauri.app/develop/tests/webdriver/) and WebdriverIO.
Linux only for now (WebKitWebDriver); Windows needs `msedgedriver` and is planned.

```sh
sudo apt install webkit2gtk-driver xvfb
cargo install tauri-driver --locked
pnpm -C apps/desktop tauri build --debug --no-bundle
xvfb-run -a pnpm e2e
```

Each run uses a fresh `XDG_CONFIG_HOME`/`XDG_DATA_HOME`, so the first-run
notice always appears and no recent projects leak between runs. File dialogs
are bypassed by running `project_save`/`project_open` through the command
palette with an explicit path.

WebKitWebDriver quirks the spec works around:
- `getText()` returns `""` for `text-overflow: ellipsis` elements → compare `textContent`.
- `clearValue()` blurs the field → type with `browser.keys`.
