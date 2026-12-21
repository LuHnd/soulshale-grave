//! Death gravestones: when a player dies, the items that would drop stay in a gravestone at the
//! place of death. Clicking the gravestone opens a chest menu to take the stacks back (each
//! stack or everything at once); a HUD line points to it while it exists.
//!
//! - `store`: `graves.json` and the data of one gravestone.
//! - `visual`: pack assets (the gravestone item model, HUD arrows), display entity SNBT, arrow
//!   math.
//! - `ui`: the chest menu and the HUD widget built for a gravestone.
//! - `messages`: what players read, in English and Russian.
//!
//! How a death becomes a gravestone:
//! 1. `EntityDrops` fires for the dying player with the stacks about to drop. They are exported
//!    to SNBT and saved to `graves.json`; only when the save succeeded are the drops cleared
//!    (`set_drops(&[])`), so a failure never destroys items.
//! 2. A task on the death world spawns three vanilla entities: an `item_display` with the pack's
//!    gravestone model, a `text_display` with the owner's name and an `interaction` hitbox.
//!    They are real entities with UUIDs saved in the gravestone, so they survive restarts.
//! 3. Clicking (`PlayerInteractEntity`) or hitting (`PlayerAttackEntity`) the hitbox is
//!    cancelled; the owner gets the `soulshale-ui` menu, whose `menu_click` custom events carry
//!    "take:<index>", "take_all" and "close" buttons. Without `soulshale-ui` one click gives
//!    everything back directly.
//! 4. Taking happens in a task on the player's owner: the chosen stacks are claimed from the
//!    store first, then given with `raw::inventories::give`; what cannot be given is put back.
//!    When the gravestone is empty its entities are removed and the menu is closed.
//! 5. A periodic task removes expired gravestones; another one updates the HUD waypoint line
//!    (arrow + distance in the player's world, or the world name otherwise).

mod messages;
mod snbt;
mod store;
mod ui;
mod visual;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use soulshale_plugin::abi::DataValue;
use soulshale_plugin::abi::entities::SpawnSpec;
use soulshale_plugin::abi::worlds::world_flag;
use soulshale_plugin::prelude::*;
use soulshale_plugin::scheduler::TaskId;
use soulshale_plugin::{Concurrent, Config, Invocation, Sender, SuggestRequest};
use soulshale_ui_sdk::{MenuClick, Session, SoulUi, Toast, UiText, Widget};

use crate::messages::{Messages, fill};
use crate::store::{Grave, Store};

/// This plugin's id: the owner of the `soulshale-ui` calls and the pack namespace.
pub const OWNER: &str = "soulshale-grave";
/// The icon font registered with `soulshale-ui-icons` (`<owner>:icons`).
pub const ICON_FONT: &str = "soulshale-grave:icons";
/// The menu id echoed in `soulshale-ui:menu_click`.
pub const MENU_ID: &str = "grave";
/// The HUD widget key of the waypoint line.
pub const HUD_KEY: &str = "waypoint";
const PERM_USE: &str = "soulshale-grave.use";
const PERM_ADMIN: &str = "soulshale-grave.admin";
/// The persistent-data key on the three gravestone entities: the gravestone id.
const TAG_KEY: &str = "soulshale-grave:grave";
/// How far around a death spot its entities may be when they are tagged, checked or cleaned.
const NEAR_RADIUS: f64 = 2.5;

type Id = u128;

fn id(uuid: Uuid) -> Id {
    uuid.to_u128()
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

static NEXT_GRAVE: AtomicU64 = AtomicU64::new(1);

/// A new gravestone id, unique across restarts and fast enough for a death moment.
fn new_grave_id(now: u64) -> String {
    let seq = NEXT_GRAVE.fetch_add(1, Ordering::Relaxed);
    format!("g{now:x}-{:x}-{seq:x}", std::process::id())
}

/// The 10 px glyphs registered from the pack: the 16 compass arrows (22.5° steps) and the grave
/// icon.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Icons {
    pub(crate) arrows: [char; 16],
    pub(crate) grave: char,
}

#[derive(Debug)]
struct Settings {
    max_graves_per_player: usize,
    expire_hours: u64,
    hud: bool,
    store_experience: bool,
    public_loot: bool,
    msg: &'static Messages,
    player_key: Key,
}

impl Settings {
    fn read(config: &Config, player_key: Key) -> Settings {
        let max_graves_per_player = match config.int("max-graves-per-player") {
            Ok(v) if v >= 1 => usize::try_from(v).unwrap_or(3),
            Ok(v) => {
                soulshale_plugin::warn!("max-graves-per-player = {v} is out of range, using 3");
                3
            }
            Err(_) => 3,
        };
        let expire_hours = match config.int("expire-hours") {
            Ok(v) if v >= 0 => u64::try_from(v).unwrap_or(24),
            Ok(v) => {
                soulshale_plugin::warn!("expire-hours = {v} is out of range, using 24");
                24
            }
            Err(_) => 24,
        };
        let hud = config.bool_or("hud", true);
        let store_experience = config.bool_or("store-experience", true);
        let public_loot = config.bool_or("public", true);
        let language = config.string_or("language", "en");
        let msg = messages::by_language(&language).unwrap_or_else(|| {
            soulshale_plugin::warn!("language = {language:?} is unknown, using en");
            &messages::EN
        });
        Settings {
            max_graves_per_player,
            expire_hours,
            hud,
            store_experience,
            public_loot,
            msg,
            player_key,
        }
    }
}

struct Runtime {
    ui: SoulUi,
    icons: Option<Icons>,
}

#[derive(Debug)]
struct State {
    store: Store,
    /// The last HUD widget JSON sent to each online player (to skip identical updates).
    hud: HashMap<Id, String>,
    /// Gravestones whose entities are being spawned right now (reconcile leaves them alone).
    spawning: HashSet<String>,
}

struct Shared {
    settings: Settings,
    file: PathBuf,
    state: Mutex<State>,
    runtime: OnceLock<Runtime>,
    tasks: Mutex<Vec<TaskId>>,
}

#[derive(Clone, Copy, Debug)]
enum Take {
    All,
    /// The stack at `index`, only if its token still matches (a quick double click sends the
    /// previous button after the list has shifted).
    Item {
        index: usize,
        token: u64,
    },
}

struct Claimed {
    items: Vec<String>,
    /// Set when the gravestone became empty and left the store.
    emptied: Option<Grave>,
}

struct TakeResult {
    claimed: Option<Claimed>,
    /// Some taken stacks could not be given and went back into the gravestone.
    restored: bool,
}

struct GravePlugin {
    shared: Arc<Shared>,
}

/// The stable key of a world to save and find it by (the same rule as `soulshale-sethome`):
/// the dimension key for the default world's dimensions and custom-dimension worlds, the folder
/// name for extra worlds with one of the vanilla dimension keys (whose key would collide with
/// the default world's).
fn world_key(world: WorldHandle) -> Result<String> {
    let mut key = None;
    World(world).info(|info| {
        // SAFETY: the host's strings are valid during the callback.
        let dimension = unsafe { info.dimension.to_str() }.unwrap_or_default();
        let folder = unsafe { info.folder.to_str() }.unwrap_or_default();
        let extra = info.flags & world_flag::EXTRA != 0;
        let vanilla = matches!(
            dimension,
            "minecraft:overworld" | "minecraft:the_nether" | "minecraft:the_end"
        );
        key = Some(if extra && vanilla { folder } else { dimension }.to_owned());
    })?;
    key.filter(|key| !key.is_empty())
        .ok_or_else(|| Error::msg("the world has no name"))
}

/// Whether a player may open and loot a gravestone: anyone when `public = true`, otherwise only
/// the player whose UUID owns it.
fn may_loot(grave_owner: &str, player_owner: &str, public_loot: bool) -> bool {
    public_loot || grave_owner == player_owner
}

fn distance(pos: &Vec3, grave: &Grave) -> f64 {
    let dx = grave.x - pos.x;
    let dy = grave.y - pos.y;
    let dz = grave.z - pos.z;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// The loaded world whose [`world_key`] is `key`.
fn loaded_world(key: &str) -> Option<WorldHandle> {
    World::all()
        .ok()?
        .into_iter()
        .find(|world| world_key(world.0).ok().as_deref() == Some(key))
        .map(|world| world.0)
}

/// Removes entities with a context on their world's owner; ones already gone are logged.
fn remove_entities_now(ctx: &Ctx<'_>, uuids: &[Uuid]) {
    for &uuid in uuids {
        if let Err(err) = soulshale_plugin::raw::entities::remove(ctx, uuid) {
            soulshale_plugin::debug!(
                "grave: cannot remove entity {}: {err}",
                store::format_uuid(uuid)
            );
        }
    }
}

/// Spawns one vanilla entity as `/summon` does with `nbt` (the caller's context must own the
/// world).
fn spawn_entity(
    ctx: &Ctx<'_>,
    world: WorldHandle,
    kind: &str,
    pos: Vec3,
    nbt: &str,
) -> Result<Uuid> {
    let key = Key::of(kind)?;
    let spec = SpawnSpec {
        size: soulshale_plugin::abi::size_of::<SpawnSpec>(),
        kind: key.raw(),
        pos,
        yaw: 0.0,
        pitch: 0.0,
        nbt: soulshale_plugin::abi::Str::new(nbt),
    };
    soulshale_plugin::raw::entities::spawn(ctx, world, &spec)
}

fn grave_pos(grave: &Grave) -> Vec3 {
    Vec3 {
        x: grave.x,
        y: grave.y,
        z: grave.z,
    }
}

/// The saved UUIDs of a gravestone's entities that parse; normally exactly three
/// (display, label, hitbox).
fn grave_entity_uuids(grave: &Grave) -> Vec<Uuid> {
    [&grave.display, &grave.label, &grave.hitbox]
        .into_iter()
        .filter_map(|text| store::parse_uuid(text))
        .collect()
}

/// Marks one of a gravestone's entities with the gravestone id in its persistent data, so a
/// later reconcile or removal finds it even if its saved UUID was lost.
fn tag_entity(ctx: &Ctx<'_>, entity: Uuid, grave_id: &str) {
    let value = DataValue {
        kind: soulshale_plugin::abi::data_type::STRING,
        bytes: soulshale_plugin::abi::Bytes::new(grave_id.as_bytes()),
    };
    if let Err(err) = soulshale_plugin::raw::entities::set_data(ctx, entity, TAG_KEY, &value) {
        soulshale_plugin::debug!("grave: cannot tag entity: {err}");
    }
}

/// The gravestone id stored on an entity by [`tag_entity`], when it has one.
fn entity_grave_tag(ctx: &Ctx<'_>, entity: Uuid) -> Option<String> {
    let mut found = None;
    let _ =
        soulshale_plugin::raw::entities::data(ctx, entity, TAG_KEY, &mut |value: &DataValue| {
            if value.kind == soulshale_plugin::abi::data_type::STRING {
                // SAFETY: the host's bytes are valid during the callback.
                let bytes = unsafe { value.bytes.as_slice() };
                if let Ok(text) = std::str::from_utf8(bytes) {
                    found = Some(text.to_owned());
                }
            }
        });
    found
}

fn entity_exists(ctx: &Ctx<'_>, entity: Uuid) -> bool {
    soulshale_plugin::raw::entities::location(ctx, entity).is_ok()
}

/// Spawns the three entities of a gravestone (display, label, hitbox) and tags them; on any
/// failure the already spawned ones are removed again.
fn spawn_grave_entities(ctx: &Ctx<'_>, world: WorldHandle, grave: &Grave) -> Result<[Uuid; 3]> {
    let pos = grave_pos(grave);
    let label_pos = Vec3 {
        x: pos.x,
        y: pos.y + 1.1,
        z: pos.z,
    };
    let item = visual::item_display_nbt(OWNER);
    let label = visual::text_display_nbt(&visual::label_nbt(&grave.owner_name));
    let interaction = visual::interaction_nbt();
    let display = spawn_entity(ctx, world, "minecraft:item_display", pos, &item)?;
    let label_id = match spawn_entity(ctx, world, "minecraft:text_display", label_pos, &label) {
        Ok(id) => id,
        Err(err) => {
            remove_entities_now(ctx, &[display]);
            return Err(err);
        }
    };
    let hitbox = match spawn_entity(ctx, world, "minecraft:interaction", pos, interaction) {
        Ok(id) => id,
        Err(err) => {
            remove_entities_now(ctx, &[display, label_id]);
            return Err(err);
        }
    };
    let spawned = [display, label_id, hitbox];
    for uuid in spawned {
        tag_entity(ctx, uuid, &grave.id);
    }
    Ok(spawned)
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn runtime(&self) -> Option<&Runtime> {
        self.runtime.get()
    }

    /// Writes the store (called with the state lock held, so a later change is never lost).
    fn save_locked(&self, state: &State) {
        if let Err(err) = state.store.save(&self.file) {
            soulshale_plugin::warn!("grave: cannot save {}: {err}", self.file.display());
        }
    }

    /// Schedules removal of a gravestone's entities on the owner of their world: the saved
    /// UUIDs plus any entity near the spot still tagged with this gravestone id.
    ///
    /// A world owns its entities (`soulshale-plugin-bridge/src/owners.rs`), while an entity
    /// owner names no world for anything but a player: `Owner::of_entity(uuid)` and
    /// `scheduler::owner_of_entity(uuid)` both fail for a mob or a display entity in beta.34
    /// with "the owner names no world". So the task runs on the world owner instead.
    fn remove_visual(&self, grave: &Grave) {
        let Some(world) = loaded_world(&grave.world) else {
            soulshale_plugin::debug!(
                "grave: world {:?} is not loaded; cannot remove its gravestone entities",
                grave.world
            );
            return;
        };
        let grave = grave.clone();
        if let Err(err) = scheduler::run_on(Owner::World(world), 0, move |ctx| {
            let mut uuids = grave_entity_uuids(&grave);
            let w = ctx.world(world);
            if let Ok(near) = w.entities_near(grave_pos(&grave), NEAR_RADIUS, Key::NONE) {
                for entity in near {
                    if entity_grave_tag(ctx, entity).as_deref() == Some(grave.id.as_str())
                        && !uuids.iter().any(|uuid| id(*uuid) == id(entity))
                    {
                        uuids.push(entity);
                    }
                }
            }
            remove_entities_now(ctx, &uuids);
            Ok(())
        }) {
            soulshale_plugin::warn!("grave: cannot schedule entity removal: {err}");
        }
    }

    /// Schedules a reconcile pass for every loaded world (on enable and once a minute with the
    /// expiry check).
    fn schedule_reconcile_all(self: &Arc<Self>) {
        let Ok(worlds) = World::all() else {
            return;
        };
        for world in worlds {
            let Ok(key) = world_key(world.0) else {
                continue;
            };
            let shared = Arc::clone(self);
            if let Err(err) = scheduler::run_on(Owner::World(world.0), 0, move |ctx| {
                shared.reconcile_world(ctx, world.0, &key);
                Ok(())
            }) {
                soulshale_plugin::debug!("grave: cannot schedule world reconcile: {err}");
            }
        }
    }

    /// Checks the gravestone entities of one world in its loaded chunks. Existing entities get
    /// the persistent tag; when any of the three is missing (removed with `/kill @e`, lost with
    /// a chunk reset) the remaining ones and stale duplicates are removed and three fresh
    /// entities are spawned and saved. Graves in unloaded chunks are left alone until loaded.
    fn reconcile_world(self: &Arc<Self>, ctx: &Ctx<'_>, world: WorldHandle, world_key: &str) {
        let graves: Vec<Grave> = {
            let state = self.state();
            state
                .store
                .graves
                .iter()
                .filter(|grave| grave.world == world_key && !state.spawning.contains(&grave.id))
                .cloned()
                .collect()
        };
        if graves.is_empty() {
            return;
        }
        let w = ctx.world(world);
        let mut rebuilt = 0usize;
        for grave in graves {
            let pos = grave_pos(&grave);
            let cx = (pos.x.floor() as i32).div_euclid(16);
            let cz = (pos.z.floor() as i32).div_euclid(16);
            if !w.is_chunk_loaded(cx, cz).unwrap_or(false) {
                continue;
            }
            let stored = grave_entity_uuids(&grave);
            let stored_ok =
                stored.len() == 3 && stored.iter().all(|&uuid| entity_exists(ctx, uuid));
            let mut tagged: Vec<Uuid> = Vec::new();
            if let Ok(near) = w.entities_near(pos, NEAR_RADIUS, Key::NONE) {
                for entity in near {
                    if entity_grave_tag(ctx, entity).as_deref() == Some(grave.id.as_str())
                        && !tagged.iter().any(|uuid| id(*uuid) == id(entity))
                    {
                        tagged.push(entity);
                    }
                }
            }
            let stale_tagged = tagged
                .iter()
                .any(|uuid| !stored.iter().any(|other| id(*other) == id(*uuid)));
            if stored_ok && !stale_tagged {
                // Present and ours (old graves may predate the tag): make sure each is tagged.
                for &uuid in &stored {
                    if entity_grave_tag(ctx, uuid).as_deref() != Some(grave.id.as_str()) {
                        tag_entity(ctx, uuid, &grave.id);
                    }
                }
                continue;
            }
            for uuid in stored.iter().chain(tagged.iter()) {
                let _ = soulshale_plugin::raw::entities::remove(ctx, *uuid);
            }
            let spawned = match spawn_grave_entities(ctx, world, &grave) {
                Ok(spawned) => spawned,
                Err(err) => {
                    soulshale_plugin::warn!(
                        "grave: cannot restore entities of {}: {err}",
                        grave.id
                    );
                    continue;
                }
            };
            let updated = {
                let mut state = self.state();
                let same = state.store.get(&grave.id).is_some_and(|current| {
                    current.world == grave.world
                        && current.display == grave.display
                        && current.label == grave.label
                        && current.hitbox == grave.hitbox
                });
                if same {
                    let mut next = state.store.clone();
                    if let Some(saved) = next.get_mut(&grave.id) {
                        saved.display = store::format_uuid(spawned[0]);
                        saved.label = store::format_uuid(spawned[1]);
                        saved.hitbox = store::format_uuid(spawned[2]);
                        match next.save(&self.file) {
                            Ok(()) => {
                                state.store = next;
                                true
                            }
                            Err(err) => {
                                soulshale_plugin::warn!(
                                    "grave: cannot save {}: {err}",
                                    self.file.display()
                                );
                                false
                            }
                        }
                    } else {
                        false
                    }
                } else {
                    false
                }
            };
            if updated {
                rebuilt += 1;
            } else {
                remove_entities_now(ctx, &spawned);
            }
        }
        if rebuilt > 0 {
            soulshale_plugin::info!(
                "grave: restored the entities of {rebuilt} gravestone(s) in {world_key}"
            );
        }
    }

    /// Gives the experience kept in a gravestone back to its owner with the vanilla `xp`
    /// command (run as the console; the command is queued for the next global phase).
    fn award_experience(&self, player: Uuid, grave: &Grave) {
        if grave.experience == 0 {
            return;
        }
        let name = Player::new(player)
            .name()
            .unwrap_or_else(|_| grave.owner_name.clone());
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            soulshale_plugin::warn!(
                "grave: cannot give {} experience to player {}: unusable name {:?}",
                grave.experience,
                store::format_uuid(player),
                name
            );
            return;
        }
        let points = grave.experience.min(i32::MAX as u64);
        let line = format!("xp add {name} {points} points");
        if let Err(err) = soulshale_plugin::run_console(&line) {
            soulshale_plugin::warn!("grave: cannot give {points} experience to {name}: {err}");
        }
    }

    // ---------------------------------------------------------------------------------------
    // Death capture

    fn on_drops(
        self: &Arc<Self>,
        ctx: &Ctx<'_>,
        e: &mut event::EntityDropsEvent<'_>,
    ) -> Result<()> {
        if e.kind() != self.settings.player_key.raw() {
            return Ok(());
        }
        let player = e.entity();
        // Collect every stack as SNBT first: if one cannot be exported, leave the drops alone.
        let mut items = Vec::new();
        for item in e.drops() {
            if item.is_empty() {
                continue;
            }
            let owned = item.to_owned()?;
            items.push(owned.to_snbt()?);
        }
        if items.is_empty() {
            // Nothing to keep (empty inventory or keepInventory): leave drops and experience be.
            return Ok(());
        }
        let at = soulshale_plugin::raw::entities::location(ctx, player).or_else(|_| {
            let pos = soulshale_plugin::raw::players::position(player)?;
            Ok::<Location, Error>(Location {
                world: pos.world,
                pos: pos.pos,
                yaw: pos.yaw,
                pitch: pos.pitch,
            })
        })?;
        let world = at.world;
        let world_key = match world_key(world) {
            Ok(key) => key,
            Err(err) => {
                soulshale_plugin::warn!("grave: cannot name the world of a death: {err}");
                return Ok(());
            }
        };
        let name = soulshale_plugin::raw::players::name(player).unwrap_or_else(|_| "?".to_owned());
        let owner = store::format_uuid(player);
        let now = now_unix();
        let expires = if self.settings.expire_hours == 0 {
            0
        } else {
            now.saturating_add(self.settings.expire_hours.saturating_mul(3600))
        };
        let experience = if self.settings.store_experience {
            u64::try_from(e.experience().max(0)).unwrap_or(0)
        } else {
            0
        };
        let grave = Grave {
            id: new_grave_id(now),
            owner: owner.clone(),
            owner_name: name,
            world: world_key,
            x: at.pos.x,
            y: at.pos.y,
            z: at.pos.z,
            created: now,
            expires,
            items,
            experience,
            display: String::new(),
            label: String::new(),
            hitbox: String::new(),
        };
        // Persist before touching the drops: if saving fails the items still drop normally.
        let (removed, saved) = {
            let mut state = self.state();
            let mut next = state.store.clone();
            next.graves.push(grave.clone());
            let mut others: Vec<(u64, String)> = next
                .graves
                .iter()
                .filter(|g| g.owner == owner && g.id != grave.id)
                .map(|g| (g.created, g.id.clone()))
                .collect();
            others.sort();
            let mut removed = Vec::new();
            while others.len() + 1 > self.settings.max_graves_per_player {
                let (_, oldest) = others.remove(0);
                if let Some(old) = next.remove(&oldest) {
                    removed.push(old);
                }
            }
            match next.save(&self.file) {
                Ok(()) => {
                    state.store = next;
                    (removed, true)
                }
                Err(err) => {
                    soulshale_plugin::warn!(
                        "grave: cannot save {}: {err}; items drop normally",
                        self.file.display()
                    );
                    (Vec::new(), false)
                }
            }
        };
        if !saved {
            return Ok(());
        }
        // From here the items belong to the gravestone: keep them (and their experience, when
        // stored) from dropping.
        e.set_drops(&[]);
        if experience > 0 {
            e.set_experience(0);
        }
        for old in &removed {
            self.remove_visual(old);
        }
        let note = fill(
            self.settings.msg.death_note,
            &[
                ("x", &format!("{:.0}", at.pos.x)),
                ("y", &format!("{:.0}", at.pos.y)),
                ("z", &format!("{:.0}", at.pos.z)),
            ],
        );
        let _ = Player::new(player).send(Text::plain(note));
        self.spawn_visual(grave, world);
        Ok(())
    }

    /// Spawns the three entities that draw a gravestone on the death world's owner and stores
    /// their UUIDs in the gravestone.
    fn spawn_visual(self: &Arc<Self>, grave: Grave, world: WorldHandle) {
        let shared = Arc::clone(self);
        let pending_id = grave.id.clone();
        let grave_id = grave.id.clone();
        self.state().spawning.insert(pending_id.clone());
        let finish_id = pending_id.clone();
        if let Err(err) = scheduler::run_on(Owner::World(world), 0, move |ctx| {
            let result = (|| -> Result<()> {
                let still_there = {
                    let state = shared.state();
                    state.store.get(&grave_id).is_some()
                };
                if !still_there {
                    return Ok(());
                }
                let spawned = spawn_grave_entities(ctx, world, &grave)?;
                let mut state = shared.state();
                if let Some(saved) = state.store.get_mut(&grave_id) {
                    saved.display = store::format_uuid(spawned[0]);
                    saved.label = store::format_uuid(spawned[1]);
                    saved.hitbox = store::format_uuid(spawned[2]);
                    shared.save_locked(&state);
                } else {
                    // The gravestone was taken or expired before the task ran.
                    drop(state);
                    remove_entities_now(ctx, &spawned);
                }
                Ok(())
            })();
            shared.state().spawning.remove(&finish_id);
            result
        }) {
            soulshale_plugin::warn!("grave: cannot spawn a gravestone: {err}");
            self.state().spawning.remove(&pending_id);
        }
    }

    // ---------------------------------------------------------------------------------------
    // Interaction and the loot menu

    fn on_interact(
        self: &Arc<Self>,
        e: &mut event::InteractEntityEvent<'_>,
        attack: bool,
    ) -> Result<()> {
        let entity_text = store::format_uuid(e.entity());
        let grave = {
            let state = self.state();
            state.store.by_hitbox(&entity_text).cloned()
        };
        let Some(grave) = grave else {
            return Ok(());
        };
        // Never hit, break or "use" the interaction hitbox; clicks open our menu instead.
        e.cancel();
        if attack {
            return Ok(());
        }
        let player = e.player();
        let m = self.settings.msg;
        let player_owner = store::format_uuid(player);
        if !may_loot(&grave.owner, &player_owner, self.settings.public_loot) {
            let _ = Player::new(player).action_bar(Text::plain(fill(
                m.not_owner,
                &[("owner", &grave.owner_name)],
            )));
            return Ok(());
        }
        let shared = Arc::clone(self);
        let grave_id = grave.id.clone();
        let menus = self.runtime().and_then(|rt| rt.ui.menu);
        if let Err(err) = scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
            match menus {
                Some(menus) => {
                    let fresh = {
                        let state = shared.state();
                        state.store.get(&grave_id).cloned()
                    };
                    if let Some(grave) = fresh {
                        let menu = ui::grave_menu(&grave, shared.settings.msg);
                        if let Err(err) = menus.open(player, OWNER, &menu) {
                            soulshale_plugin::debug!("grave: cannot open menu: {err}");
                        }
                    }
                }
                None => {
                    // Without soulshale-ui: one click gives everything back.
                    let result = shared.give_and_commit(ctx, player, &grave_id, Take::All);
                    if let Some(claimed) = result.claimed
                        && !result.restored
                        && let Some(emptied) = claimed.emptied
                    {
                        shared.remove_visual(&emptied);
                        shared.award_experience(player, &emptied);
                    }
                }
            }
            Ok(())
        }) {
            soulshale_plugin::debug!("grave: cannot schedule menu open: {err}");
        }
        Ok(())
    }

    fn on_menu_click(self: &Arc<Self>, payload: &str) -> Result<()> {
        let Some(click) = MenuClick::parse(payload) else {
            return Ok(());
        };
        if click.owner != OWNER || click.menu != MENU_ID {
            return Ok(());
        }
        let Some(button) = click.button else {
            return Ok(());
        };
        let player = click.player;
        let session = click.session;
        let grave_id = click.context;
        match button.as_str() {
            "take_all" => self.schedule_take(player, session, grave_id, Take::All),
            "close" => {
                let shared = Arc::clone(self);
                if let Err(err) = scheduler::run_on(Owner::of_entity(player), 0, move |_ctx| {
                    if let Some(rt) = shared.runtime()
                        && let Some(menus) = rt.ui.menu
                    {
                        let _ = menus.close(player, OWNER, session);
                    }
                    Ok(())
                }) {
                    soulshale_plugin::debug!("grave: cannot schedule menu close: {err}");
                }
            }
            other => {
                if let Some((index, token)) = ui::parse_take_button(other) {
                    self.schedule_take(player, session, grave_id, Take::Item { index, token });
                }
            }
        }
        Ok(())
    }

    fn schedule_take(
        self: &Arc<Self>,
        player: Uuid,
        session: Session,
        grave_id: String,
        take: Take,
    ) {
        let shared = Arc::clone(self);
        if let Err(err) = scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
            shared.run_take(ctx, player, session, &grave_id, take);
            Ok(())
        }) {
            soulshale_plugin::warn!("grave: cannot schedule taking items: {err}");
        }
    }

    /// Takes `take` out of the gravestone in the store (saving it) and gives it to the player on
    /// their owner. Stacks that cannot be given are put back into the gravestone.
    fn give_and_commit(
        &self,
        ctx: &Ctx<'_>,
        player: Uuid,
        grave_id: &str,
        take: Take,
    ) -> TakeResult {
        let owner = store::format_uuid(player);
        let Some(claimed) = self.claim(grave_id, &owner, take) else {
            return TakeResult {
                claimed: None,
                restored: false,
            };
        };
        let mut failed = Vec::new();
        for snbt in &claimed.items {
            match ItemStack::from_snbt(snbt) {
                Ok(stack) => {
                    if let Err(err) =
                        soulshale_plugin::raw::inventories::give(ctx, player, stack.handle())
                    {
                        soulshale_plugin::warn!("grave: cannot give an item: {err}");
                        failed.push(snbt.clone());
                    }
                }
                Err(err) => soulshale_plugin::warn!("grave: unreadable stored item: {err}"),
            }
        }
        let restored = !failed.is_empty();
        if restored {
            self.put_back(grave_id, claimed.emptied.as_ref(), failed);
        }
        TakeResult {
            claimed: Some(claimed),
            restored,
        }
    }

    /// Removes the chosen stacks from the gravestone (and the gravestone itself when empty) and
    /// saves the store. `None` when the gravestone is gone, someone else's or has nothing to take.
    fn claim(&self, grave_id: &str, owner: &str, take: Take) -> Option<Claimed> {
        let mut state = self.state();
        let mut next = state.store.clone();
        {
            let grave = next.get_mut(grave_id)?;
            if !may_loot(&grave.owner, owner, self.settings.public_loot) {
                return None;
            }
            let taken: Vec<String> = match take {
                Take::All => std::mem::take(&mut grave.items),
                Take::Item { index, token } => {
                    if index >= grave.items.len() || ui::item_token(&grave.items[index]) != token {
                        return None;
                    }
                    vec![grave.items.remove(index)]
                }
            };
            if taken.is_empty() {
                return None;
            }
            let empty = grave.items.is_empty();
            let emptied = if empty { next.remove(grave_id) } else { None };
            if let Err(err) = next.save(&self.file) {
                soulshale_plugin::warn!(
                    "grave: cannot save {}: {err}; nothing taken",
                    self.file.display()
                );
                return None;
            }
            state.store = next;
            return Some(Claimed {
                items: taken,
                emptied,
            });
        }
    }

    /// Puts stacks that could not be given back into their gravestone, recreating it when it was
    /// already removed from the store.
    fn put_back(&self, grave_id: &str, emptied: Option<&Grave>, items: Vec<String>) {
        let mut state = self.state();
        let mut next = state.store.clone();
        if let Some(grave) = next.get_mut(grave_id) {
            grave.items.extend(items);
        } else if let Some(old) = emptied {
            let mut grave = old.clone();
            grave.items = items;
            next.graves.push(grave);
        } else {
            return;
        }
        match next.save(&self.file) {
            Ok(()) => state.store = next,
            Err(err) => {
                soulshale_plugin::warn!("grave: cannot save {}: {err}", self.file.display());
            }
        }
    }

    /// Runs on the player's owner: takes the items, gives them and refreshes or closes the menu.
    fn run_take(&self, ctx: &Ctx<'_>, player: Uuid, session: Session, grave_id: &str, take: Take) {
        let Some(rt) = self.runtime() else {
            return;
        };
        let Some(menus) = rt.ui.menu else {
            return;
        };
        let m = self.settings.msg;
        let result = self.give_and_commit(ctx, player, grave_id, take);
        let Some(claimed) = result.claimed else {
            // The click was stale (a quick double click) or the gravestone is gone: show the
            // fresh list or close the menu.
            let fresh = {
                let state = self.state();
                state.store.get(grave_id).cloned()
            };
            if let Some(grave) = fresh {
                let _ = menus.update(player, OWNER, session, &ui::grave_menu(&grave, m));
            } else {
                let _ = menus.close(player, OWNER, session);
            }
            return;
        };
        if result.restored {
            // Stacks went back in: show the gravestone as it is now.
            let fresh = {
                let state = self.state();
                state.store.get(grave_id).cloned()
            };
            if let Some(grave) = fresh {
                let _ = menus.update(player, OWNER, session, &ui::grave_menu(&grave, m));
            } else {
                let _ = menus.close(player, OWNER, session);
            }
            return;
        }
        if let Some(emptied) = claimed.emptied {
            self.remove_visual(&emptied);
            self.award_experience(player, &emptied);
            let _ = menus.close(player, OWNER, session);
            if let Some(fx) = rt.ui.fx {
                let subtitle = if emptied.experience > 0 {
                    let xp = fill(m.xp_label, &[("points", &emptied.experience.to_string())]);
                    fill(m.looted_subtitle_xp, &[("xp", &xp)])
                } else {
                    m.looted_subtitle.to_owned()
                };
                let toast = Toast::new(UiText::color(m.looted_title, "gold").bold())
                    .subtitle(UiText::plain(subtitle))
                    .sound("minecraft:entity.item.pickup");
                let _ = fx.toast(player, OWNER, &toast);
            }
            return;
        }
        let fresh = {
            let state = self.state();
            state.store.get(grave_id).cloned()
        };
        if let Some(grave) = fresh {
            let _ = menus.update(player, OWNER, session, &ui::grave_menu(&grave, m));
        } else {
            let _ = menus.close(player, OWNER, session);
        }
    }

    // ---------------------------------------------------------------------------------------
    // Periodic work: expiry and the HUD waypoint

    fn expire(&self) {
        let now = now_unix();
        let removed = {
            let mut state = self.state();
            let mut next = state.store.clone();
            let mut removed = Vec::new();
            next.graves.retain(|grave| {
                let expired = grave.expires != 0 && grave.expires <= now;
                if expired {
                    removed.push(grave.clone());
                }
                !expired
            });
            if removed.is_empty() {
                return;
            }
            if let Err(err) = next.save(&self.file) {
                soulshale_plugin::warn!("grave: cannot save {}: {err}", self.file.display());
                return;
            }
            state.store = next;
            removed
        };
        for grave in &removed {
            self.remove_visual(grave);
        }
        soulshale_plugin::info!("grave: {} expired gravestone(s) removed", removed.len());
    }

    fn tick_hud(&self) {
        let Some(rt) = self.runtime() else {
            return;
        };
        let Some(hud) = rt.ui.hud else {
            return;
        };
        if !self.settings.hud {
            return;
        }
        let Ok(players) = Player::online() else {
            return;
        };
        let mut online: HashSet<Id> = HashSet::with_capacity(players.len());
        for player in players {
            let uuid = player.uuid();
            let key = id(uuid);
            online.insert(key);
            let widget = self.hud_widget(&player, rt.icons);
            let shown = { self.state().hud.get(&key).cloned() };
            match widget {
                Some(widget) => {
                    let json = widget.to_json();
                    if shown.as_deref() == Some(json.as_str()) {
                        continue;
                    }
                    match hud.set_widget(uuid, OWNER, HUD_KEY, &widget) {
                        Ok(_) => {
                            self.state().hud.insert(key, json);
                        }
                        Err(err) => {
                            soulshale_plugin::debug!("grave: HUD widget failed: {err}");
                            self.state().hud.remove(&key);
                        }
                    }
                }
                None => {
                    if shown.is_some() {
                        let _ = hud.remove_widget(uuid, OWNER, HUD_KEY);
                        self.state().hud.remove(&key);
                    }
                }
            }
        }
        // Players that left: their widgets went with them, so forget the last lines.
        self.state().hud.retain(|key, _| online.contains(key));
    }

    fn hud_widget(&self, player: &Player, icons: Option<Icons>) -> Option<Widget> {
        let owner = store::format_uuid(player.uuid());
        let m = self.settings.msg;
        let pos = player.position().ok()?;
        let here = world_key(pos.world).ok()?;
        let graves: Vec<Grave> = {
            let state = self.state();
            state
                .store
                .graves
                .iter()
                .filter(|grave| grave.owner == owner)
                .cloned()
                .collect()
        };
        if graves.is_empty() {
            return None;
        }
        let mut nearest: Option<(f64, &Grave)> = None;
        for grave in &graves {
            if grave.world != here {
                continue;
            }
            let dist = distance(&pos.pos, grave);
            if nearest.is_none_or(|(best, _)| dist < best) {
                nearest = Some((dist, grave));
            }
        }
        if let Some((dist, grave)) = nearest {
            let dx = grave.x - pos.pos.x;
            let dz = grave.z - pos.pos.z;
            let arrow = visual::arrow_index(pos.yaw, dx, dz);
            let (degrees, point) = visual::bearing(dx, dz);
            let text = fill(
                m.hud_distance,
                &[("distance", &format!("{}", dist.round() as i64))],
            );
            let bearing = fill(
                m.hud_bearing,
                &[
                    ("degrees", &degrees.to_string()),
                    ("cardinal", m.cardinals[point]),
                ],
            );
            Some(ui::hud_widget(icons, Some(arrow), text, Some(bearing)))
        } else {
            let grave = graves.iter().max_by_key(|grave| grave.created)?;
            let world = messages::world_label(&grave.world, m);
            let text = fill(m.hud_other_world, &[("world", &world)]);
            Some(ui::hud_widget(icons, None, text, None))
        }
    }

    // ---------------------------------------------------------------------------------------
    // /grave

    fn time_left(&self, expires: u64, now: u64) -> Option<String> {
        if expires == 0 {
            return None;
        }
        let m = self.settings.msg;
        let secs = expires.saturating_sub(now);
        let hours = (secs / 3600).to_string();
        let minutes = ((secs % 3600) / 60).to_string();
        Some(fill(
            m.time_format,
            &[("hours", &hours), ("minutes", &minutes)],
        ))
    }

    fn cmd_grave(&self, inv: &Invocation<'_>) -> Result<i32> {
        let m = self.settings.msg;
        let uuid = match inv.sender() {
            Sender::Player(uuid) | Sender::Entity(uuid) => uuid,
            _ => return Err(Error::msg(m.players_only)),
        };
        let owner = store::format_uuid(uuid);
        let graves: Vec<Grave> = {
            let state = self.state();
            let mut graves: Vec<Grave> = state
                .store
                .graves
                .iter()
                .filter(|grave| grave.owner == owner)
                .cloned()
                .collect();
            graves.sort_by_key(|grave| (grave.created, grave.id.clone()));
            graves
        };
        if graves.is_empty() {
            inv.reply(&Text::plain(m.no_graves))?;
            return Ok(1);
        }
        inv.reply(&Text::plain(m.grave_list_header))?;
        let now = now_unix();
        let pos = Player::new(uuid).position().ok();
        let pos_world = pos.as_ref().and_then(|p| world_key(p.world).ok());
        for grave in &graves {
            let x = format!("{:.0}", grave.x);
            let y = format!("{:.0}", grave.y);
            let z = format!("{:.0}", grave.z);
            let items = messages::items_with_xp(
                &messages::items(grave.items.len(), m),
                grave.experience,
                m,
            );
            let world = match (&pos, &pos_world) {
                (Some(p), Some(w)) if w == &grave.world => fill(
                    m.hud_distance,
                    &[(
                        "distance",
                        &format!("{}", distance(&p.pos, grave).round() as i64),
                    )],
                ),
                _ => messages::world_label(&grave.world, m),
            };
            let line = if let Some(time) = self.time_left(grave.expires, now) {
                fill(
                    m.grave_list_entry,
                    &[
                        ("x", &x),
                        ("y", &y),
                        ("z", &z),
                        ("world", &world),
                        ("items", &items),
                        ("time", &time),
                    ],
                )
            } else {
                fill(
                    m.grave_list_entry_forever,
                    &[
                        ("x", &x),
                        ("y", &y),
                        ("z", &z),
                        ("world", &world),
                        ("items", &items),
                    ],
                )
            };
            inv.reply(&Text::plain(line))?;
        }
        Ok(1)
    }

    // ---------------------------------------------------------------------------------------
    // /graveadmin

    fn filtered_graves(&self, owner: Option<&str>) -> Vec<Grave> {
        let want = owner
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_lowercase);
        let mut graves: Vec<Grave> = {
            let state = self.state();
            state
                .store
                .graves
                .iter()
                .filter(|grave| match &want {
                    Some(want) => {
                        grave.owner_name.to_lowercase() == *want
                            || grave.owner.to_lowercase() == *want
                    }
                    None => true,
                })
                .cloned()
                .collect()
        };
        graves.sort_by(|a, b| {
            a.owner_name
                .to_lowercase()
                .cmp(&b.owner_name.to_lowercase())
                .then(a.created.cmp(&b.created))
                .then_with(|| a.id.cmp(&b.id))
        });
        graves
    }

    fn cmd_admin_list(&self, inv: &Invocation<'_>, owner: Option<&str>) -> Result<i32> {
        let m = self.settings.msg;
        let graves = self.filtered_graves(owner);
        if graves.is_empty() {
            inv.reply(&Text::plain(m.admin_no_graves))?;
            return Ok(1);
        }
        inv.reply(&Text::plain(fill(
            m.admin_list_header,
            &[("count", &graves.len().to_string())],
        )))?;
        let now = now_unix();
        for grave in &graves {
            let x = format!("{:.0}", grave.x);
            let y = format!("{:.0}", grave.y);
            let z = format!("{:.0}", grave.z);
            let world = messages::world_label(&grave.world, m);
            let items = messages::items_with_xp(
                &messages::items(grave.items.len(), m),
                grave.experience,
                m,
            );
            let line = if let Some(time) = self.time_left(grave.expires, now) {
                fill(
                    m.admin_list_entry,
                    &[
                        ("id", &grave.id),
                        ("owner", &grave.owner_name),
                        ("x", &x),
                        ("y", &y),
                        ("z", &z),
                        ("world", &world),
                        ("items", &items),
                        ("time", &time),
                    ],
                )
            } else {
                fill(
                    m.admin_list_entry_forever,
                    &[
                        ("id", &grave.id),
                        ("owner", &grave.owner_name),
                        ("x", &x),
                        ("y", &y),
                        ("z", &z),
                        ("world", &world),
                        ("items", &items),
                    ],
                )
            };
            inv.reply(&Text::plain(line))?;
        }
        Ok(1)
    }

    fn resolve_grave(&self, query: &str) -> std::result::Result<Grave, String> {
        let m = self.settings.msg;
        let query = query.trim();
        let state = self.state();
        if let Some(grave) = state.store.get(query) {
            return Ok(grave.clone());
        }
        let matches: Vec<&Grave> = if query.is_empty() {
            Vec::new()
        } else {
            state
                .store
                .graves
                .iter()
                .filter(|grave| grave.id.starts_with(query))
                .collect()
        };
        match matches.as_slice() {
            [] => Err(fill(m.admin_grave_not_found, &[("id", query)])),
            [grave] => Ok((*grave).clone()),
            many => {
                let ids = many
                    .iter()
                    .map(|grave| grave.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                Err(fill(m.admin_ambiguous, &[("id", query), ("ids", &ids)]))
            }
        }
    }

    /// Removes the gravestones matching `predicate` from the store, saving first; returns what
    /// was removed (empty when nothing matched or the save failed).
    fn take_graves(&self, mut predicate: impl FnMut(&Grave) -> bool) -> Vec<Grave> {
        let mut state = self.state();
        let mut next = state.store.clone();
        let mut removed = Vec::new();
        next.graves.retain(|grave| {
            if predicate(grave) {
                removed.push(grave.clone());
                false
            } else {
                true
            }
        });
        if removed.is_empty() {
            return removed;
        }
        if let Err(err) = next.save(&self.file) {
            soulshale_plugin::warn!(
                "grave: cannot save {}: {err}; nothing removed",
                self.file.display()
            );
            return Vec::new();
        }
        state.store = next;
        removed
    }

    fn cmd_admin_tp(&self, inv: &Invocation<'_>, query: &str) -> Result<i32> {
        let m = self.settings.msg;
        let uuid = match inv.sender() {
            Sender::Player(uuid) | Sender::Entity(uuid) => uuid,
            _ => return Err(Error::msg(m.players_only)),
        };
        let grave = self.resolve_grave(query).map_err(Error::msg)?;
        let world = loaded_world(&grave.world).ok_or_else(|| {
            Error::msg(fill(
                m.admin_world_not_loaded,
                &[
                    ("world", &messages::world_label(&grave.world, m)),
                    ("id", &grave.id),
                ],
            ))
        })?;
        let to = Location {
            world,
            pos: grave_pos(&grave),
            yaw: 0.0,
            pitch: 0.0,
        };
        Player::new(uuid)
            .move_to(&to)
            .map_err(|_| Error::msg(m.admin_tp_failed))?;
        inv.reply(&Text::plain(fill(
            m.admin_teleported,
            &[("id", &grave.id), ("owner", &grave.owner_name)],
        )))?;
        Ok(1)
    }

    fn cmd_admin_remove(&self, inv: &Invocation<'_>, query: &str) -> Result<i32> {
        let m = self.settings.msg;
        let grave = self.resolve_grave(query).map_err(Error::msg)?;
        let removed = self.take_graves(|g| g.id == grave.id);
        let Some(removed) = removed.into_iter().next() else {
            return Err(Error::msg(fill(
                m.admin_grave_not_found,
                &[("id", query.trim())],
            )));
        };
        self.remove_visual(&removed);
        let items = messages::items_with_xp(
            &messages::items(removed.items.len(), m),
            removed.experience,
            m,
        );
        inv.reply(&Text::plain(fill(
            m.admin_removed,
            &[
                ("id", &removed.id),
                ("owner", &removed.owner_name),
                ("items", &items),
            ],
        )))?;
        Ok(1)
    }

    fn cmd_admin_purge(&self, inv: &Invocation<'_>, target: &str) -> Result<i32> {
        let m = self.settings.msg;
        let target = target.trim();
        let removed = if target.eq_ignore_ascii_case("all") {
            self.take_graves(|_| true)
        } else {
            let want = target.to_lowercase();
            self.take_graves(|grave| {
                grave.owner_name.to_lowercase() == want || grave.owner.to_lowercase() == want
            })
        };
        if removed.is_empty() {
            inv.reply(&Text::plain(m.admin_no_graves))?;
            return Ok(1);
        }
        for grave in &removed {
            self.remove_visual(grave);
        }
        inv.reply(&Text::plain(fill(
            m.admin_purged,
            &[("count", &removed.len().to_string())],
        )))?;
        Ok(1)
    }
}

type Cmd = Command<GravePlugin, Concurrent>;

fn usage_admin(this: &GravePlugin, _ctx: &Ctx<'_>, _inv: &Invocation<'_>) -> Result<i32> {
    Err(Error::msg(this.shared.settings.msg.admin_usage))
}

fn suggest_grave_ids(
    this: &GravePlugin,
    _ctx: &Ctx<'_>,
    req: &SuggestRequest<'_>,
) -> Result<Vec<String>> {
    let prefix = req.remaining().to_lowercase();
    let mut ids: Vec<String> = {
        let state = this.shared.state();
        state
            .store
            .graves
            .iter()
            .map(|grave| grave.id.clone())
            .filter(|id| id.to_lowercase().starts_with(&prefix))
            .collect()
    };
    ids.sort();
    ids.dedup();
    Ok(ids)
}

fn suggest_owners(
    this: &GravePlugin,
    _ctx: &Ctx<'_>,
    req: &SuggestRequest<'_>,
) -> Result<Vec<String>> {
    let prefix = req.remaining().to_lowercase();
    let mut names = BTreeSet::new();
    if let Ok(players) = Player::online() {
        for player in players {
            if let Ok(name) = player.name()
                && name.to_lowercase().starts_with(&prefix)
            {
                names.insert(name);
            }
        }
    }
    {
        let state = this.shared.state();
        for grave in &state.store.graves {
            if !grave.owner_name.is_empty() && grave.owner_name.to_lowercase().starts_with(&prefix)
            {
                names.insert(grave.owner_name.clone());
            }
        }
    }
    Ok(names.into_iter().collect())
}

impl ConcurrentPlugin for GravePlugin {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let player_key = load.key("minecraft:player")?;
        let settings = Settings::read(&config, player_key);
        let file = soulshale_plugin::data_dir()?.join("graves.json");
        let store = Store::load(&file).map_err(Error::msg)?;
        soulshale_plugin::info!("{} gravestone(s) loaded", store.graves.len());
        let shared = Arc::new(Shared {
            settings,
            file,
            state: Mutex::new(State {
                store,
                hud: HashMap::new(),
                spawning: HashSet::new(),
            }),
            runtime: OnceLock::new(),
            tasks: Mutex::new(Vec::new()),
        });

        load.on::<event::EntityDrops>().handle(|this, ctx, e| {
            if let Err(err) = this.shared.on_drops(ctx, e) {
                soulshale_plugin::warn!("grave: could not keep drops: {err}");
            }
            Ok(())
        })?;
        load.on::<event::PlayerInteractEntity>()
            .handle(|this, _ctx, e| {
                this.shared.on_interact(e, false)?;
                Ok(())
            })?;
        load.on::<event::PlayerAttackEntity>()
            .handle(|this, _ctx, e| {
                this.shared.on_interact(e, true)?;
                Ok(())
            })?;
        load.on_custom("soulshale-ui:menu_click")?
            .handle(|this, _ctx, e| {
                if let Ok(payload) = std::str::from_utf8(e.data()) {
                    this.shared.on_menu_click(payload)?;
                }
                Ok(())
            })?;

        load.permission(PERM_USE, PermissionDefault::True)?;
        load.permission(PERM_ADMIN, PermissionDefault::Op)?;
        load.command(
            Cmd::literal("grave")
                .requires(PERM_USE)
                .executes(|this, _ctx, inv| this.shared.cmd_grave(inv)),
        )?;
        load.command(
            Cmd::literal("graveadmin")
                .requires(PERM_ADMIN)
                .executes(usage_admin)
                .then(
                    Cmd::literal("list")
                        .executes(|this, _ctx, inv| this.shared.cmd_admin_list(inv, None))
                        .then(
                            Cmd::argument("player", ArgType::Word)
                                .suggests(suggest_owners)
                                .executes(|this, _ctx, inv| {
                                    let filter = inv.string("player").unwrap_or_default();
                                    this.shared.cmd_admin_list(inv, Some(filter))
                                }),
                        ),
                )
                .then(
                    Cmd::literal("tp").executes(usage_admin).then(
                        Cmd::argument("id", ArgType::Word)
                            .suggests(suggest_grave_ids)
                            .executes(|this, _ctx, inv| {
                                let query = inv.string("id").unwrap_or_default();
                                this.shared.cmd_admin_tp(inv, query)
                            }),
                    ),
                )
                .then(
                    Cmd::literal("remove").executes(usage_admin).then(
                        Cmd::argument("id", ArgType::Word)
                            .suggests(suggest_grave_ids)
                            .executes(|this, _ctx, inv| {
                                let query = inv.string("id").unwrap_or_default();
                                this.shared.cmd_admin_remove(inv, query)
                            }),
                    ),
                )
                .then(
                    Cmd::literal("purge")
                        .executes(usage_admin)
                        .then(
                            Cmd::literal("all").executes(|this, _ctx, inv| {
                                this.shared.cmd_admin_purge(inv, "all")
                            }),
                        )
                        .then(
                            Cmd::argument("player", ArgType::Word)
                                .suggests(suggest_owners)
                                .executes(|this, _ctx, inv| {
                                    let target = inv.string("player").unwrap_or_default();
                                    this.shared.cmd_admin_purge(inv, target)
                                }),
                        ),
                ),
        )?;

        Ok(GravePlugin { shared })
    }

    fn enable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        let shared = &self.shared;
        let ui = SoulUi::find();
        let icons = match ui.icons {
            Some(service) => match visual::register_icons(service, OWNER) {
                Ok(icons) => Some(icons),
                Err(err) => {
                    soulshale_plugin::warn!("grave: cannot register icons: {err}");
                    None
                }
            },
            None => None,
        };
        if let Some(pack) = ui.pack {
            match visual::put_pack(pack, OWNER) {
                Ok(changed) => soulshale_plugin::info!(
                    "grave: pack assets {}",
                    if changed { "updated" } else { "unchanged" }
                ),
                Err(err) => soulshale_plugin::warn!("grave: cannot put pack assets: {err}"),
            }
        }
        let _ = shared.runtime.set(Runtime { ui, icons });
        let mut tasks = Vec::new();
        if shared.settings.hud {
            let s = Arc::clone(shared);
            tasks.push(scheduler::every(Owner::Global, 20, 20, move |_ctx| {
                s.tick_hud();
                Ok(())
            })?);
        }
        let s = Arc::clone(shared);
        tasks.push(scheduler::every(
            Owner::Global,
            20 * 60,
            20 * 60,
            move |_ctx| {
                s.expire();
                Shared::schedule_reconcile_all(&s);
                Ok(())
            },
        )?);
        *shared.tasks.lock().unwrap_or_else(PoisonError::into_inner) = tasks;
        Shared::schedule_reconcile_all(shared);
        Ok(())
    }

    fn disable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        let shared = &self.shared;
        {
            let mut tasks = shared.tasks.lock().unwrap_or_else(PoisonError::into_inner);
            for task in tasks.drain(..) {
                let _ = task.cancel();
            }
        }
        if let Some(rt) = shared.runtime()
            && let Ok(players) = Player::online()
        {
            for player in players {
                let uuid = player.uuid();
                if let Some(hud) = rt.ui.hud {
                    let _ = hud.remove_widget(uuid, OWNER, HUD_KEY);
                }
                if let Some(menus) = rt.ui.menu {
                    let _ = menus.close_owner(uuid, OWNER);
                }
            }
        }
        shared.state().hud.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::may_loot;

    #[test]
    fn public_graves_can_be_opened_by_anyone() {
        assert!(may_loot("owner", "stranger", true));
        assert!(may_loot("owner", "owner", true));
        assert!(may_loot("owner", "owner", false));
        assert!(!may_loot("owner", "stranger", false));
    }
}

soulshale_plugin::export_plugin!(concurrent GravePlugin);
