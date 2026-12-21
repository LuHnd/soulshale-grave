# soulshale-grave

Death gravestones for [Soulshale](https://github.com/hthoene/soulshale) servers. When a player dies, the item stacks and experience that would drop stay in a gravestone at the place of death instead of scattering on the ground. Anyone can click a gravestone to open a chest menu and take stacks back one by one or all at once; with `public = false` only its owner can open it. A HUD line points the owner to their nearest gravestone while it exists.

Download `soulshale-grave-<version>.soul` from Releases, put it in `plugins/` and restart the server. Requires Soulshale 0.1.0-beta.34 or newer (built against `soulshale-plugin` v0.1.0-beta.34+mc26.4). With [soulshale-ui](https://github.com/LuHnd/soulshale-ui) 0.6.0 or newer installed the gravestone has its own model, the loot menu opens on click and the HUD shows the waypoint line; without it a click hands everything back at once and no model is drawn.

## Screenshots

From a local Soulshale 0.1.0-beta.34 server on Minecraft 26.4 with the server's resource pack (1920×991, GUI scale 3):

| | |
|---|---|
| ![Gravestone](screenshots/gravestone.png) Gravestone model and owner label in the world | ![Loot menu](screenshots/menu.png) Loot menu: stored stacks, Take all, info paper and Close; hovering a stack shows its custom name and wear |

## What a death does

- The stacks that would drop are saved to `graves.json` first; only then are the normal item drops cleared, so a failed save never destroys items. With `store-experience = true` (the default) the experience points that would drop are stored in the gravestone and cleared from the drops as well; when `keepInventory` is on, nothing is captured and the player keeps their items and experience as usual. A death with nothing to store leaves the drops and experience alone.
- Three vanilla entities are spawned at the death spot: an `item_display` with the gravestone model (from soulshale-ui's shared resource pack), a `text_display` with the owner's name and an `interaction` hitbox. They are real entities with UUIDs saved in the gravestone and marked with the gravestone id in their persistent data.
- On enable and once a minute (for gravestones in loaded chunks) the entities are checked: existing ones keep their tag, and if any of the three is missing (removed with `/kill @e`, lost with a chunk reset) the remaining ones and stale duplicates near the spot are removed and three fresh entities are spawned and saved. A gravestone in an unloaded chunk is left alone until that chunk is loaded.
- Clicking the hitbox opens a read-only chest menu: by default anyone may open and loot it, or with `public = false` only its owner (other players get a message that the gravestone is not theirs). Each stored stack has its own slot, plus **Take all** and **Close** buttons. Attacking the hitbox does nothing.
- Menu slots show the base item with the client's own localized name, a custom name if the stack has one, the enchanted glint and enchantment names with Roman levels (via the client's `enchantment.minecraft.*` translations), and wear (`Damage: 5`). The info paper shows the item count and stored experience (`Inside: 2 items · 70 XP`). Taking a slot gives back the exact stored stack with all components. A quick double click on a slot cannot take the next stack that shifts into it.
- Taking a stack removes it from the gravestone before it is given (like `/give`, overflow drops at the player's feet); a stack that cannot be given goes back into the gravestone. An emptied gravestone closes, its entities are removed, the stored experience is given back and a toast shows (mentioning the returned experience when there is some).
- While the player has a gravestone, a HUD line shows a compass arrow (16 directions, 22.5° steps), the distance and the compass bearing to the nearest one in the current world (for example `218 m · 31° NNE`), or the grave icon and the world name when it is in another world.
- All player-facing text is localized in English and Russian (`language = "en"` or `"ru"` in `config.toml`): chat messages, `/grave`, `/graveadmin`, the loot menu, toasts, the HUD line and compass points, world names, time formats, experience labels and item-count plurals. Vanilla item and enchantment names in the loot menu follow the client's own language.

## Commands

| Command | |
|---|---|
| `/grave` | List your gravestones: coordinates, distance or world, item count (with experience), time left |
| `/graveadmin list [player]` | List all gravestones or those of one player, with id, owner, coordinates/world, items/experience and time left |
| `/graveadmin tp <id>` | Teleport yourself to a gravestone (players only; the world must be loaded) |
| `/graveadmin remove <id>` | Remove one gravestone and its entities (its contents are lost) |
| `/graveadmin purge <player>` | Remove all gravestones of a player (by name or UUID) |
| `/graveadmin purge all` | Remove every gravestone |

`<id>` is the gravestone id shown by `list`; an exact id or any unique prefix works.

## Permissions

| Node | Default | |
|---|---|---|
| `soulshale-grave.use` | everyone | `/grave` |
| `soulshale-grave.admin` | operators | `/graveadmin` |

## Configuration

`plugins/soulshale-grave/config.toml`, applied on restart:

| Key | Default | |
|---|---|---|
| `max-graves-per-player` | `3` | Most gravestones per player; dying again beyond this removes the oldest (and what is left in it) |
| `expire-hours` | `24` | Hours before a gravestone and its items disappear; `0` keeps them forever |
| `hud` | `true` | Show the waypoint line in the top-left HUD (needs soulshale-ui and its resource pack) |
| `store-experience` | `true` | Keep the experience a dead player would drop in the gravestone and give it back when the gravestone is emptied |
| `public` | `true` | Anyone may open a gravestone and take its contents; `false` allows only its owner to open it |
| `language` | `en` | `en` or `ru` |

## Storage

`plugins/soulshale-grave/graves.json` keeps `{ "version": 1, "graves": [ ... ] }`. Each gravestone has `id`, `owner` UUID and `owner_name`, `world`, coordinates `x`/`y`/`z`, `created` and `expires` Unix seconds, `items` as SNBT (as `ItemStack::to_snbt` gives them), an optional `experience` (points; older files without it load as 0), and the UUIDs of the entities `display`, `label` and `hitbox`. The file is written through a temporary file, so a crash never leaves it half-written. Empty gravestones are dropped on load; a broken file stops the plugin instead of being overwritten.

## Limitations

- Gravestones are public by default and there is no protection timer, insurance or map marker yet; set `public = false` to make them owner-only.
- The menu slot is a `soulshale-ui` button built from a base item plus name and lore: custom names, enchantments and wear are shown, but arbitrary components (banner patterns, potion effects, written-book pages and so on) are not drawn specially. Taking the stack still returns the exact stored stack.
- A gravestone is spawned at the death spot, even in lava or the void; there is no clamping to a safe block yet.
- A gravestone's look is a placeholder 3D item model (four cuboids: mossy plinth, inscribed slab, upper tier and cap) with four 16×16 textures, drawn by an `item_display` that stands in place (fixed orientation, inscription on both wide sides); the HUD uses 10×10 icon glyphs: the grave icon and 16 bold outlined compass arrows (`assets/`). Replace them with real art; the same files are registered at runtime.
- Reconciling entities only looks at loaded chunks; if the entities are removed while their chunk is unloaded, they are restored on the next minute check after the chunk loads (the gravestone itself stays in the file the whole time).
- Everything in `../docs/grave-mvp.md` §9 was exercised live on a local Soulshale 0.1.0-beta.34 server with protocol clients: death capture including armor, offhand and experience; menu slots with custom names, enchantments and wear; take / Take all / stale double click; the per-player limit, expiry, public looting by another player (default `public = true`) and owner-only mode (`public = false`); the no-`soulshale-ui` mode; `keepInventory` and an empty death; server restart; missing entities restored by reconcile; and `/graveadmin list|tp|remove|purge`. The look was checked in a Minecraft 26.4 client. The demo server was left with an empty `graves.json`.

## Building

The crate depends on `soulshale-ui-sdk` from the [soulshale-ui](https://github.com/LuHnd/soulshale-ui) repository (tag `v0.7.0`).

```sh
docker run --rm -v "$PWD:/src" -v ss-cargo:/usr/local/cargo/registry -v ss-cargo-git:/usr/local/cargo/git \
  -v ss-target:/target -v ss-tools:/opt/tools -e CARGO_TARGET_DIR=/target -w /src rust:1.99 sh build.sh
```

Writes `dist/soulshale-grave-<version>.soul` for Linux x86_64 (glibc 2.28+). A pushed `v*` tag builds a GitHub release.

## License

Apache-2.0
