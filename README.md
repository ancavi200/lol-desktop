# LoL Desktop

## Requisitos en Windows
1. rustup (https://rustup.rs). La versión de Rust la fija `rust-toolchain.toml`.
2. Visual Studio Build Tools con "Desarrollo para el escritorio con C++" y un SDK de Windows.

## Ejecutar y probar
    cargo run -p app
    cargo test -p lol-core

## Inventario del MCP de OP.GG
    cargo run -p lol-core --example inventario_mcp

Crea `mcp_lol_tools.json` en la carpeta actual.

## Respuestas de muestra del MCP
    cargo run -p lol-core --example muestra_mcp

Crea `mcp_muestras.json` en la carpeta actual.

## Tier list en la terminal
    cargo run -p lol-core --example tier_list -- mid

## Caché
Se guarda en `%LOCALAPPDATA%\LoLDesktop\cache.db`. Borrar ese archivo la vacía.

## Mi perfil (en la terminal)
En PowerShell, con tu clave (vale para esa ventana):

    $env:RIOT_API_KEY="RGAPI-..."
    cargo run -p lol-core --example perfil -- "nombre#tag" euw1

## Historial y estadísticas
    cargo run -p lol-core --example historial
    cargo run -p lol-core --example historial -- soloq   # o flex, normales

## Rangos que acepta OP.GG
    cargo run -p lol-core --example rangos
