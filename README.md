# tauri-self-install

Lets Tauri v2 apps without an installer install themselves into the desktop on macOS, Linux and
Windows, and undo that.

## How it works

An app that ships as a bare executable, an `AppImage` or an `.app` shows up in no menu and opens
no links. This plugin gives its settings page a few buttons for that. Nothing is ever written at
startup, only when the user clicks:

- **Install** adds the app to the app menu with its icon and registers the links and file types
  it opens. **Uninstall** removes exactly that. If the app was moved, the UI says which program
  the entry starts and offers to update it.
- **Set as default** makes the app the user's default for a link scheme such as `mailto:`.
- **Move to Applications** (macOS) moves the running bundle and starts it from there.

Everything is for the current user only and needs no administrator rights.

## Platforms

| | Linux | Windows | macOS |
|---|---|---|---|
| menu entry | `<identifier>.desktop` and its icons below `$XDG_DATA_HOME` | `<Product name>.lnk` in the Start menu | none needed |
| links and file types | the entry's `MimeType` | a registration below `HKEY_CURRENT_USER` | the bundle's `Info.plist` |
| set as default | in `mimeapps.list`, as `xdg-mime` does | opens the Windows settings for the app: only the user may choose | asks macOS (12 or later), which may ask the user |
| move to Applications | – | – | yes |
| offered for | the `AppImage` or the downloaded program, not for packages (`/usr`, Flatpak, Snap) | the executable | bundles outside `/Applications` and `~/Applications` |

Debug builds and builds in a Cargo target folder offer nothing on any platform.

## Crates

| crate | use it for |
|---|---|
| `tauri-plugin-self-install` | **A Tauri v2 app's backend.** The only backend dependency needed. |
| `tauri-self-install-leptos` | A Leptos 0.8 (csr, wasm) UI: a ready-made settings section. |
| `tauri-self-install-protocol` | Another Rust/wasm UI: the serde types and command names. |
| `tauri-self-install` | The installer itself, without Tauri. |
| `examples/minimal-app` | The smallest Tauri app using the plugin, with a plain HTML UI. |

## Quick start

### 1. Dependencies

```toml
# src-tauri/Cargo.toml
[dependencies]
tauri-plugin-self-install = { git = "https://github.com/dfuchss/tauri-self-install", tag = "v0.1.0" }

# the Leptos UI, if you use Leptos
[dependencies]
tauri-self-install-leptos = { git = "https://github.com/dfuchss/tauri-self-install", tag = "v0.1.0" }
```

### 2. Register the plugin

```rust
use tauri_plugin_self_install::{Builder, set_app_id};

fn main() {
    let context = tauri::generate_context!();
    // Before the first window exists.
    set_app_id(&context.config().identifier);

    let self_install = Builder::new()
        .comment("A small mail client")
        .categories(["Network", "Email"])
        .entry_key("GenericName", "Mail Client")
        .icon(include_bytes!("../icons/32x32.png"))
        .icon(include_bytes!("../icons/128x128.png"))
        .scheme("mailto")
        .file_type("eml", "message/rfc822")
        .build();

    tauri::Builder::default()
        .plugin(self_install)
        .run(context)
        .expect("run the app");
}
```

The identifier and the product name come from `tauri.conf.json`. If `tauri.linux.conf.json` has
another product name, for the file name of the `AppImage`, give the one for the menu with
`.name("Demo")`. `set_app_id` names the process
after the identifier, so the desktop matches the windows to the menu entry and shows its icon.

### 3. Capability

```json
{
  "identifier": "default",
  "windows": ["main"],
  "permissions": ["self-install:default"]
}
```

`self-install:default` allows all commands; `self-install:allow-get-state`, `allow-install`,
`allow-uninstall`, `allow-make-default` and `allow-move-to-applications` allow them one by one.
No command takes a path: the web view can only ask for what the app declared in the builder.

### 4. UI

With Leptos (the app sets `withGlobalTauri: true`):

```rust
use leptos::prelude::*;
use tauri_self_install_leptos::{Labels, SelfInstallSection};

#[component]
fn Settings() -> impl IntoView {
    view! { <SelfInstallSection labels=Labels::english("Demo") /> }
}
```

The section renders nothing where there is nothing to offer. It brings no styles; its class names
are `install-title`, `form`, `frow`, `flabel`, `fctl`, `install-state`, `ready`,
`install-actions`, `btn`, `primary`, `note` and `error`. `Labels` holds every text. For an own UI
use `provide_self_install()` and `use_self_install()`; a demo page calls
`provide_offline_self_install(state)` and never reaches the backend.

Without Leptos, through `window.__TAURI__`:

```js
const { invoke } = window.__TAURI__.core;
const state = await invoke("plugin:self-install|get_state");
await invoke("plugin:self-install|install");
await invoke("plugin:self-install|uninstall");
await invoke("plugin:self-install|make_default", { target: { type: "scheme", name: "mailto" } });
await invoke("plugin:self-install|move_to_applications");
```

All but the last return the new state; errors are messages for the user. Ask for the state again
when the window gets the focus, as the user may have changed a default elsewhere.

```json
{
  "system": "linux",
  "menu_entry": { "type": "other_program", "program": "/home/u/old/Demo.AppImage" },
  "links": [{ "target": { "type": "scheme", "name": "mailto" }, "status": "not_registered" }],
  "can_move_to_applications": false
}
```

`menu_entry` is `null` where none is offered, else its `type` is `not_installed`, `installed` or
`other_program` (whose `program` is `null` if unknown). A link's `status` is `not_registered`,
`registered`, `default` or `unknown` (registered, but the system does not tell the default).

## Builder reference

| method | effect | default |
|---|---|---|
| `.name(text)` | the name in menus, settings and messages | the product name |
| `.comment(text)` | tooltip on Linux, description in the Windows default apps | none |
| `.categories([..])` | app menu categories on Linux | none |
| `.entry_key(key, value)` | another key of the Linux entry, such as `GenericName` or `Name[de]` | none |
| `.icon(png)` | an icon for Linux, one call per size; an `AppImage` uses its own icons first | no icon |
| `.scheme(name)` | a link scheme the app opens | none |
| `.file_type(extension, mime_type)` | a file type the app opens | none |
| `.log(sink)` | receives log lines | discarded |
| `.on_quit(\|app\| ..)` | quits the app after the move to Applications | `app.exit(0)` |

A value that cannot safely go into a file name, registry key or entry line stops the app at
startup, so you notice it in development.

## Links and `tauri-plugin-deep-link`

This plugin registers the app; receiving the links stays the job of
[`tauri-plugin-deep-link`](https://v2.tauri.app/plugin/deep-linking/). Use both:

1. Declare the scheme in `tauri.conf.json` too. The deep-link plugin accepts only these schemes,
   and on macOS the bundler writes them into the `Info.plist`:

   ```json
   "plugins": { "deep-link": { "desktop": { "schemes": ["mailto"] } } }
   ```

2. Receive links with `on_open_url` and `get_current` as usual, with
   `tauri-plugin-single-instance` and its `deep-link` feature for links that arrive while the app
   runs.
3. Do not call its `register`, `register_all` or `unregister`. On Linux they manage a second
   desktop entry. On Windows they write and delete the scheme's shared key, which may belong to
   another app; this plugin only adds the app to the choices.

Files are opened with their path (Linux: or a `file:` address) as the only argument, which the
deep-link plugin does not report; read it from the arguments. On macOS declare the types in
`bundle.fileAssociations` and handle `RunEvent::Opened`.

## Moving to Applications

The app goes to `/Applications` if the user may write there, else to `~/Applications`, as
`<Product name>.app`. The bundle is copied beside its destination and compared with the original,
then renamed into place, and only then the original is removed. If any step fails, the original
and an older installed copy are still there.

- An installed copy of the same app (the same bundle identifier) is replaced, unless it is running
  or has a newer version. Another app of that name is never replaced.
- The original stays if it lies on a read-only volume, such as a disk image.
- The app starts again once the old process has ended. If your `on_quit` lets the user keep the
  app open for more than a minute, they have to start it themselves.

**Quarantine.** macOS marks downloads with the attribute `com.apple.quarantine` and runs a marked
app from a random read-only path (App Translocation) until the user moves it in Finder. A move by
a program does not count, so the attribute is removed from the installed copy; otherwise the app
would never really run from Applications. This skips no check: the user has already opened this
very bundle past Gatekeeper, and the copy is identical to it. Nothing else loses the attribute.

**Translocated apps.** The plugin asks macOS for the original path with a system function that is
not in the public headers. If a macOS version does not have it, the app is copied from the
translocated path and the user removes the download by hand.

## Limits

- Windows does not let an app make itself the default. The settings page of the app opens
  directly on Windows 11; older versions show the general page for default apps.
- Linux: a file type needs a MIME type that the desktop knows; the plugin installs no new types.
- Linux: uninstalling leaves the user's choice in `mimeapps.list`. Desktops ignore it while the
  entry is missing, and it counts again after a new install.
- Windows: a program at a path with `%` cannot be registered for links.
- Do not combine it with a Tauri installer on Windows, which writes a shortcut of the same name.
- macOS: replacing an older copy that is signed differently can need the permission "App
  Management" in the system settings.
- macOS: links are offered only once the app no longer runs translocated.

## Use without Tauri (core crate)

```rust
use std::sync::Arc;
use tauri_self_install::{AppDescription, SelfInstaller, set_app_id};

set_app_id("org.example.demo");
let app = AppDescription::new("org.example.demo", "Demo").scheme("mailto");
let installer = SelfInstaller::new(app, cfg!(debug_assertions), Arc::new(|_line| {}))?;
let state = installer.state()?;
```

The methods block, so call them off the main thread. After `move_to_applications` the app has to
quit.

## Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p tauri-self-install-leptos --target wasm32-unknown-unknown -- -D warnings
cargo test
```

The tests use temporary folders and, on Windows, a registry key of their own. To try the example,
make a release build and copy it out of the target folder. Building it on Linux needs the
WebKitGTK packages (see the CI workflow).

## License

MIT, see [LICENSE](LICENSE).
