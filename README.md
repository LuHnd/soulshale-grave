# soulshale-grave

Death gravestones for [Soulshale](https://github.com/hthoene/soulshale) servers. Items and experience that would drop on death stay in a gravestone at the place of death instead of scattering on the ground. Clicking the gravestone opens a chest menu where stacks can be taken one by one or all at once. By default anyone can open it; set `public = false` to make gravestones owner-only. The owner sees a HUD waypoint line to their nearest gravestone.

Download `soulshale-grave-<version>.soul` from [Releases](https://github.com/LuHnd/soulshale-grave/releases), put it in `plugins/` and restart the server. Requires Soulshale 0.1.0-beta.34 or newer (built against `soulshale-plugin` v0.1.0-beta.34+mc26.4). With [soulshale-ui](https://github.com/LuHnd/soulshale-ui) 0.6.0 or newer the gravestone has its own model, the loot menu opens on click and the HUD shows the waypoint line; without it a click returns everything at once and no model is drawn.

## Screenshots

Taken on Minecraft 26.4 with the server's resource pack (1920×991, GUI scale 3):

| | |
|---|---|
| ![Gravestone](screenshots/gravestone.png) Gravestone model and owner label in the world | ![Loot menu](screenshots/menu.png) Loot menu: stored stacks, Take all, info paper and Close; hovering a stack shows its name and wear |

## How it works

- On death the stacks that would drop are written to `graves.json` first, and only then are the normal drops cleared, so a failed save cannot lose items. With `store-experience = true` (default) the dropped experience points are stored too and cleared from the drops. With `keepInventory` on nothing is captured and the player keeps their items and experience.
- The gravestone is drawn by an `item_display` with the pack's 3D model, a `text_display` with the owner's name and an `interaction` hitbox. They are real entities with saved UUIDs and a persistent gravestone tag. On enable and once a minute for loaded chunks the plugin checks them: if any is missing or extra copies exist, the leftovers are removed and three fresh entities are spawned.
- Clicking the hitbox opens a read-only 9×6 chest menu: one slot per stored stack, **Take all**, an info paper with item count and stored experience, and **Close**. Slots show the vanilla item name, a custom name if present, enchantments with Roman levels and wear (`Damage: 5`). Taking a slot returns the exact stored stack with all components; a quick double click cannot take the stack that shifted into the slot.
- Taking a stack removes it from the gravestone before giving it (like `/give`, overflow drops at the player's feet); if giving fails it goes back. An emptied gravestone closes, removes its entities, gives back the stored experience and shows a toast.
- The HUD line shows the compass arrow, distance and bearing to the nearest gravestone in the current world (e.g. `218 m · 31° NNE`), or the grave icon and world name for one in another world.
- All player-facing text is localized in English and Russian (`language = "en"` or `"ru"`). Vanilla item and enchantment names in the menu follow the client's language.

## Commands

| Command | What it does |
|---|---|
| `/grave` | List your gravestones: coordinates, distance or world, item count (with experience) and time left |
| `/graveadmin list [player]` | List all gravestones or one player's, with id, owner, coordinates, items and time left |
| `/graveadmin tp <id>` | Teleport yourself to a gravestone (players only; the world must be loaded) |
| `/graveadmin remove <id>` | Remove one gravestone and its entities; its contents are lost |
| `/graveadmin purge <player>` | Remove all gravestones of a player (by name or UUID) |
| `/graveadmin purge all` | Remove every gravestone |

`<id>` is the gravestone id shown by `list`; an exact id or any unique prefix works.

## Permissions

| Node | Default | Allows |
|---|---|---|
| `soulshale-grave.use` | everyone | `/grave` |
| `soulshale-grave.admin` | operators | `/graveadmin` |

## Configuration

`plugins/soulshale-grave/config.toml`, applied on restart:

| Key | Default | Meaning |
|---|---|---|
| `max-graves-per-player` | `3` | Most gravestones per player; dying again beyond this removes the oldest and what is left in it |
| `expire-hours` | `24` | Hours before a gravestone and its items disappear; `0` keeps them forever |
| `hud` | `true` | Show the waypoint line in the top-left HUD (needs soulshale-ui and its resource pack) |
| `store-experience` | `true` | Keep the experience a dead player would drop in the gravestone and give it back when the gravestone is emptied |
| `public` | `true` | Anyone may open a gravestone and take its contents; `false` allows only its owner |
| `language` | `en` | `en` or `ru` |

## Storage

`plugins/soulshale-grave/graves.json` stores `{ "version": 1, "graves": [...] }`. Each gravestone keeps its id, owner UUID and name, world, coordinates, creation and expiry times, item stacks as SNBT, optional `experience` in points (missing in old files means 0) and the UUIDs of its three entities. Saves go through a temporary file. Empty gravestones are dropped on load; a broken file stops the plugin instead of being overwritten.

## Limitations

- There is no protection timer, insurance or map marker. Gravestones are public by default; set `public = false` to make them owner-only.
- Menu slots are built from a base item plus name and lore, so arbitrary components (banner patterns, potion effects, book pages) are not drawn specially; taking the stack still returns it intact.
- A gravestone spawns at the exact death spot, even in lava or the void.
- The model and icons are placeholder pixel art (a four-cuboid 3D gravestone with 16×16 textures and 10×10 HUD glyphs). Replace the files in `assets/` with real art if wanted.
- Entity checks only cover loaded chunks; a gravestone in an unloaded chunk is restored on the next check after the chunk loads.
- Tested live on a local Soulshale 0.1.0-beta.34 server (Minecraft 26.4) with protocol clients and the real client: death with armor, offhand and experience, menu and tooltips, limits, expiry, public and owner-only access, no-`soulshale-ui` mode, `keepInventory`, restart, entity restore and `/graveadmin`.

## Building

The crate depends on `soulshale-ui-sdk` from the [soulshale-ui](https://github.com/LuHnd/soulshale-ui) repository (tag `v0.7.0`).

```sh
docker run --rm -v "$PWD:/src" -v ss-cargo:/usr/local/cargo/registry -v ss-cargo-git:/usr/local/cargo/git \
  -v ss-target:/target -v ss-tools:/opt/tools -e CARGO_TARGET_DIR=/target -w /src rust:1.99 sh build.sh
```

Writes `dist/soulshale-grave-<version>.soul` for Linux x86_64 (glibc 2.28+). A pushed `v*` tag builds a GitHub release.

## License

Apache-2.0
