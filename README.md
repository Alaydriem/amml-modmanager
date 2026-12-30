<div align="center">

<img src="./assets/readme.png" alt="Mod Manager" width="256">

# Alaydriem's Mod Manager

[![Release](https://img.shields.io/github/v/release/alaydriem/amml-modmanager?include_prereleases)](https://github.com/alaydriem/amml-modmanager/releases)
[![Build](https://img.shields.io/github/actions/workflow/status/alaydriem/amml-modmanager/build.yml?branch=master&label=build)](https://github.com/alaydriem/amml-modmanager/actions/workflows/build.yml)
[![License](https://img.shields.io/github/license/alaydriem/amml-modmanager)](./LICENSE)
![Minecraft Bedrock](https://img.shields.io/badge/Minecraft_Bedrock-1.26.51%2C%201.26.60-62B47A)
[![AMML](https://img.shields.io/badge/AMML-mod-4A90D9)](https://github.com/alaydriem/amml)

</div>

A mod manager for [AMML](https://github.com/alaydriem/amml) client mods on Minecraft Bedrock (Windows) that provides a shared interface for setting keybinds, managing compatibility, and enabling and disabling mods

<table>
  <tr>
    <td width="50%"><img src="./assets/mod-list.jpg" alt="Mod list"></td>
    <td width="50%"><img src="./assets/mod-settings.jpg" alt="Mod settings"></td>
  </tr>
  <tr>
    <td width="50%"><img src="./assets/keybinds.jpg" alt="Keybinds"></td>
    <td width="50%"><img src="./assets/conflicts.jpg" alt="Conflicts"></td>
  </tr>
</table>

## Installation

The [AMML launcher](https://github.com/alaydriem/amml/releases/latest) installs the manager into every instance.

## Usage

Open the panel with <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>F10</kbd>, or the **Mods** button on the start and pause screens. The key can be changed on the Keybinds page. The search field on the page of a mod finds its settings and keybinds as you type; Ctrl + F moves the cursor to it.

Config lives in `mods/amml/@amml/modmanager/config/config.hcl`.

## Agents and the local API

The manager runs a local API on `127.0.0.1`. The MCP endpoint is `http://127.0.0.1:28250/mcp`. Add this to the MCP
client configuration of any tool that speaks MCP over HTTP:

```json
{"mcpServers":{"amml":{"type":"http","url":"http://127.0.0.1:28250/mcp"}}}
```

The panel shows the address on the Manager settings page, with a button that copies this snippet.

- `http://127.0.0.1:28250/openapi.json` describes the HTTP routes.
- `http://127.0.0.1:28250/docs` shows them as a web page.
- The port is the `hub.port` setting in `config.hcl`. It must be from 1024 to 65535. The default is 28250.
- Tools appear as `<mod>_<tool>`. Each tool takes an optional `instance` argument that picks a running game
  instance.
- HTTP routes take the `AMML-Instance` header to pick a game instance.

## For mod authors

Rust mods use the `amm-client` crate (`ManagerLink`) and describe their settings, keybinds and claims in a
`descriptor.hcl`. The C interface is in [`include/alaydriem_mod_manager.h`](./include/alaydriem_mod_manager.h).

A keybind also fires when the player holds Ctrl, Shift or Alt that it does not name, if no bind matches the exact
keys. The most specific bind wins; two equally specific binds fire nothing. F3 is never added or dropped: an F3 chord
falls back only to another F3 bind. So a bind on a plain key that types a character (`M`, `` ` ``, `=`) also fires on
its Shift character in game chat: such a mod must ignore its keybind while the game does not have the mouse captured.

A mod shows its own icon in the panel with `ManagerLink::set_icon_file` (a PNG, 1 to 256 px on each side). Without
one, the panel shows the first letter of the mod name.

The Stream Deck keys of a mod show that icon too. A mod that sets none needs no code: the manager reads `icon.png`
(at most 256 KiB) from the mod's folder, beside its `config` folder, when the mod registers. The panel does not use
this file. A `Global` keybind is also a Stream Deck button, but only when its name is 1 to 32 characters of `a-z`,
`0-9` and `_`; another name gets no button and one warning in the manager log.

## Building

Requires Windows x64, [mise](https://mise.jdx.dev), rustup and [cargo-nextest](https://nexte.st). The manager is a Rust AMML mod: `mise run package` writes `dist/@amml/modmanager/` (the DLL, its PDB and `amml.hcl`). `mise run install [--instance <name>]` runs `package`, then copies it into `%LOCALAPPDATA%\amml\instances\<name>\mods\amml\@amml\modmanager\` (default instance `1.26.60.05`; close the game first). It builds against the AMML SDK from the `amml` git tag named in `Cargo.toml`; cargo fetches it.

```powershell
mise trust
mise run preflight
mise run package
mise run test
```

## License

BSD 3-Clause. Copyright (c) 2026 Charles R. Portwood II. See [LICENSE](./LICENSE).
