//! Persistent gravestones: `graves.json` in the plugin's data directory.
//!
//! Every gravestone keeps its owner, place, item stacks as SNBT (what `ItemStack::to_snbt`
//! gives) and the UUIDs of the entities that draw it and take the clicks.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use soulshale_plugin::abi::Uuid;

/// The format of the file; a file of another version is refused rather than misread.
const FORMAT_VERSION: u32 = 1;

/// One gravestone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grave {
    /// The plugin's own id of the gravestone, echoed in the menu context.
    pub id: String,
    /// The owner's UUID as text.
    pub owner: String,
    pub owner_name: String,
    /// The stable key of the world ([`crate::world_key`]).
    pub world: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Unix seconds when it was made.
    pub created: u64,
    /// Unix seconds when it disappears; 0 for never.
    pub expires: u64,
    /// Item stacks as SNBT, one per inventory stack.
    pub items: Vec<String>,
    /// Experience points kept with the items (0 when none or not stored).
    #[serde(default)]
    pub experience: u64,
    /// `minecraft:item_display` that shows the gravestone model.
    #[serde(default)]
    pub display: String,
    /// `minecraft:text_display` with the owner's name.
    #[serde(default)]
    pub label: String,
    /// `minecraft:interaction` that receives the clicks.
    #[serde(default)]
    pub hitbox: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct File {
    version: u32,
    graves: Vec<Grave>,
}

/// Everything `graves.json` keeps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Store {
    pub graves: Vec<Grave>,
}

impl Store {
    /// Reads the file; a missing file is an empty store, a broken one an error (starting empty
    /// would let the next save drop every gravestone).
    pub fn load(file: &Path) -> Result<Store, String> {
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Store::default()),
            Err(e) => return Err(e.to_string()),
        };
        if text.trim().is_empty() {
            return Ok(Store::default());
        }
        let parsed: File = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if parsed.version != FORMAT_VERSION {
            return Err(format!("unsupported version {}", parsed.version));
        }
        let graves = parsed
            .graves
            .into_iter()
            .filter(|g| {
                !g.id.is_empty()
                    && !g.owner.is_empty()
                    && !g.items.is_empty()
                    && g.x.is_finite()
                    && g.y.is_finite()
                    && g.z.is_finite()
            })
            .collect();
        Ok(Store { graves })
    }

    /// Writes through a temporary file, so a crash never leaves half a file.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        let doc = File {
            version: FORMAT_VERSION,
            graves: self.graves.clone(),
        };
        let text = serde_json::to_string_pretty(&doc).map_err(io::Error::other)?;
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = file.with_extension("tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, file)
    }

    pub fn get(&self, id: &str) -> Option<&Grave> {
        self.graves.iter().find(|g| g.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Grave> {
        self.graves.iter_mut().find(|g| g.id == id)
    }

    /// The gravestone whose click hitbox is `hitbox`.
    pub fn by_hitbox(&self, hitbox: &str) -> Option<&Grave> {
        if hitbox.is_empty() {
            return None;
        }
        self.graves.iter().find(|g| g.hitbox == hitbox)
    }

    /// Removes and returns the gravestone with `id`.
    pub fn remove(&mut self, id: &str) -> Option<Grave> {
        let at = self.graves.iter().position(|g| g.id == id)?;
        Some(self.graves.remove(at))
    }
}

/// A UUID as `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`.
pub fn format_uuid(uuid: Uuid) -> String {
    let hex = format!("{:032x}", uuid.to_u128());
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// Parses a UUID with or without hyphens.
pub fn parse_uuid(text: &str) -> Option<Uuid> {
    let hex: String = text.chars().filter(|&c| c != '-').collect();
    if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(&hex, 16).ok().map(Uuid::from_u128)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grave(id: &str) -> Grave {
        Grave {
            id: id.to_owned(),
            owner: "01234567-89ab-cdef-fedc-ba9876543210".to_owned(),
            owner_name: "Steve".to_owned(),
            world: "minecraft:overworld".to_owned(),
            x: 1.5,
            y: 64.0,
            z: -20.25,
            created: 1000,
            expires: 2000,
            items: vec!["{id:\"minecraft:diamond\",count:3}".to_owned()],
            experience: 0,
            display: String::new(),
            label: String::new(),
            hitbox: "11111111-2222-3333-4444-555555555555".to_owned(),
        }
    }

    #[test]
    fn uuid_text_round_trip() {
        let u = Uuid {
            hi: 0x0123_4567_89ab_cdef,
            lo: 0xfedc_ba98_7654_3210,
        };
        let text = format_uuid(u);
        assert_eq!(text, "01234567-89ab-cdef-fedc-ba9876543210");
        assert_eq!(parse_uuid(&text).map(|x| x.to_u128()), Some(u.to_u128()));
        assert_eq!(
            parse_uuid("0123456789abcdefFEDCBA9876543210").map(|x| x.to_u128()),
            Some(u.to_u128())
        );
        assert!(parse_uuid("nope").is_none());
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("soulshale-grave-test-{}", std::process::id()));
        let file = dir.join("graves.json");
        let mut store = Store {
            graves: vec![grave("g1")],
        };
        store.graves[0].experience = 70;
        store.save(&file).expect("save");
        let mut loaded = Store::load(&file).expect("load");
        assert_eq!(loaded, store);
        assert_eq!(loaded.get("g1").map(|g| g.experience), Some(70));
        assert!(
            loaded
                .by_hitbox("11111111-2222-3333-4444-555555555555")
                .is_some()
        );
        assert!(loaded.by_hitbox("").is_none());
        assert_eq!(loaded.get("g1").map(|g| g.items.len()), Some(1));
        assert!(loaded.remove("g1").is_some());
        assert!(store.remove("missing").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_file_is_empty() {
        let file = std::env::temp_dir().join("soulshale-grave-no-such-dir/graves.json");
        assert_eq!(Store::load(&file).expect("load"), Store::default());
    }

    #[test]
    fn old_files_without_experience_load() {
        let dir = std::env::temp_dir().join(format!("soulshale-grave-old-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("graves.json");
        let text = r#"{
            "version": 1,
            "graves": [{
                "id": "g1",
                "owner": "01234567-89ab-cdef-fedc-ba9876543210",
                "owner_name": "Steve",
                "world": "minecraft:overworld",
                "x": 1.0, "y": 64.0, "z": 2.0,
                "created": 1000, "expires": 2000,
                "items": ["{id:\"minecraft:diamond\",count:3}"]
            }]
        }"#;
        std::fs::write(&file, text).unwrap();
        let loaded = Store::load(&file).expect("load");
        assert_eq!(loaded.graves.len(), 1);
        assert_eq!(loaded.graves[0].experience, 0);
        assert_eq!(loaded.graves[0].hitbox, "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_graves_are_dropped_on_load() {
        let dir =
            std::env::temp_dir().join(format!("soulshale-grave-empty-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("graves.json");
        let mut g = grave("g1");
        g.items.clear();
        let text = serde_json::to_string(&File {
            version: FORMAT_VERSION,
            graves: vec![g, grave("g2")],
        })
        .unwrap();
        std::fs::write(&file, text).unwrap();
        let loaded = Store::load(&file).expect("load");
        assert_eq!(loaded.graves.len(), 1);
        assert_eq!(loaded.graves[0].id, "g2");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
