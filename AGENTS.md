# AGENTS.md

App de escritorio de League of Legends, de uso personal, que replica los
apartados de op.gg para SoloQ, Flex y normales de la Grieta del Invocador.
Fuera de alcance: ARAM, Arena, modos temporales y TFT.

## Reglas de trabajo
- Explicar en español y proponer un plan breve antes de cambios grandes.
- Avanzar en pasos pequeños que compilen y decir cómo probarlos.
- Entregar completos los archivos que cambien, con su ruta.
- Los zip se llaman `lol-desktop.zip`.
- Fijar las versiones de las dependencias (`=x.y.z`).
- No inventar APIs (sobre todo de GPUI y del MCP): si hay dudas, decirlo y
  pedir el ejemplo o la respuesta real.
- La clave de Riot se lee de `RIOT_API_KEY`. Nunca en el código ni en el chat.
- Políticas de Riot: nada de leer memoria ni inyectar código.

## Stack y estructura
Rust 1.100.1, GPUI 0.3.0, tokio, reqwest, rmcp, serde y SQLite (rusqlite).
Sin renderizadores web. El usuario usa Windows y juega en EUW.

- `core/` (paquete `lol-core`): fuentes de datos, límites, caché y cálculos.
  - `data.rs`: única puerta de entrada de la interfaz (`DataService`).
  - `opgg/`: cliente MCP y lector de su formato de texto (`compact.rs`).
  - `riot/`: cuenta, perfil, historial, partida en directo, ligas y limitador.
  - `cache.rs`, `ddragon.rs`, `images.rs`: SQLite, Data Dragon e imágenes.
  - `champions.rs`, `matches.rs`, `profile.rs`, `trends.rs`, `runes.rs`,
    `live.rs`, `ladder.rs`, `queues.rs`: tipos y cálculos.
- `app/` (GPUI), solo usa `core`:
  - `root.rs` (barra lateral), `theme.rs` (colores y piezas comunes).
  - `tier_list.rs`, `champion.rs`, `profile.rs`, `live.rs`, `ladder.rs`.
  - `overlay.rs`, `noactivate.rs` (solo Windows), `images.rs`.

## Comandos
    cargo run -p app
    cargo test -p lol-core
    cargo clippy --workspace --all-targets
    cargo run -p lol-core --example perfil -- "nombre#tag" euw1
    cargo run -p lol-core --example historial -- soloq
    cargo run -p lol-core --example tier_list -- mid
    cargo run -p lol-core --example rangos
    cargo run -p lol-core --example inventario_mcp   # esquemas del MCP
    cargo run -p lol-core --example muestra_mcp      # respuestas reales

Datos locales: `%LOCALAPPDATA%\LoLDesktop\` (`cache.db` e `images\`). Borrar
`cache.db` elimina también el historial de LP y las partidas guardadas.

## Lo aprendido de las fuentes

### OP.GG MCP (`https://mcp-api.op.gg/mcp`)
- Responde texto propio (`class ...` + expresión), no JSON.
- `desired_output_fields: []` devuelve la respuesta completa.
- Los campos que no existen se ignoran con un aviso `_field_diagnostics`.
- La tier list solo admite línea (`position`) e idioma: ni cola, ni rango, ni
  región, ni parche. Se pide en `en_US` para usar los nombres al consultar fichas.
- La ficha admite `game_mode` `ranked` o `flex` (no hay normales) y `tier`.
  Sin `tier` equivale a `emerald_plus`.
- Rangos comprobados: iron, bronze, silver, gold, gold_plus, platinum,
  platinum_plus, emerald, emerald_plus, diamond_plus, master, grandmaster,
  challenger. No hay filtro por región.
- Solo da **una** página de runas por campeón, línea y rango.
- En counters, usar `my_win_rate`; `win_rate` cambia de bando según la lista.
- Con poca muestra llega `CountersMeta` y no hay enfrentamientos.
- Las cifras de la tier list no coinciden con las de la ficha: no mezclarlas.

### Riot
- Límites: 20 peticiones/s y 100 cada 2 min.
- El PUUID cambia con la clave: la caché local se indexa por `nombre#tag@server`.
- La clave de desarrollo caduca cada 24 h.

## Decisiones
- Orden de habilidades: solo el más común, sin variantes.
- Las normales muestran datos de SoloQ, indicándolo.
- Filtro de rango en la lista: se pide campeón a campeón (32 a la vez, valor
  elegido por el usuario), caducan a las 24 h, se recuerda el rango y se
  precargan las otras líneas.
- "Tres mejores runas": se toma la favorita de siete tramos sin solaparse, se
  suman las iguales y se ordenan por partidas. No es un ranking global.
- En partida: solo campeón, hechizos, runa principal y árbol secundario; sin
  nombres, rangos ni historial de los demás.
- Overlay: sin enfriamientos enemigos ni órdenes sobre qué hacer.
- Estética inspirada en la organización de op.gg, con identidad propia.

## Hecho
- [x] Inventario del MCP.
- [x] Tier list con buscador, orden por columnas, línea y rango.
- [x] Ficha: resumen, hechizos, habilidades, objetos (incluidos 4.º a 6.º),
      runas, counters, cola, otras líneas y botón atrás.
- [x] Ficha: sinergias.
- [x] Caché SQLite e imágenes de Data Dragon bajo demanda.
- [x] Mi perfil: rangos, maestrías, historial, detalle, filtro por modo,
      estadísticas por campeón y posición, tendencias y evolución del LP.
- [x] Búsqueda de otros jugadores.
- [x] Partida en directo.
- [x] Clasificaciones (el usuario pidió no seguir con ellas por ahora).
- [x] Overlay siempre encima, translúcido, arrastrable y sin robar el foco,
      con la build del campeón propio.

## Sin confirmar con datos reales
- Las pestañas de combinaciones de runas (ni vistas en pantalla).
- Build del overlay en una partida real.
- Partida en directo y búsqueda de jugadores.
- Objetos 4.º a 6.º y reparto de líneas en la ficha.
- Sinergias en pantalla y con el filtro de campos.
- Botón lateral "atrás" del ratón.

## Pendiente
- [ ] Consejo contra un rival concreto (herramienta de guía de enfrentamiento;
      pedir antes una respuesta real).
- [ ] Vídeos de combos (`data.skill_combos`: `name`, `video_url`): vienen en
      la respuesta completa de la ficha y no se muestran.
- [ ] Iconos y descripciones de las habilidades.
- [ ] Recuperar el historial de LP anterior (`lp_histories` de OP.GG, sin probar).
- [ ] Pulir clasificación, partida en directo y overlay.
- [ ] Ejecutable `.exe` con icono.
- [ ] Solicitar la clave personal de Riot y registrar el producto.
- [ ] Fase 5, recomendaciones por IA: aplazada hasta pulir lo anterior.

## Avisos
- Riot anunció cambios en 2027 en los endpoints para claves personales y de
  desarrollo.
- El aviso legal de Riot de la barra lateral debe mantenerse.
