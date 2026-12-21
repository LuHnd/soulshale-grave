//! The visual side of a gravestone: the pack assets (the item model of the gravestone, the HUD
//! arrow icons), the SNBT of the entities that draw it, and the arrow math for the HUD line.

use serde_json::json;
use soulshale_ui_sdk::Error as UiError;
use soulshale_ui_sdk::icons::IconsService;
use soulshale_ui_sdk::pack::PackService;

use crate::Icons;

/// The 16×16 opaque face textures of the 3D gravestone model (`textures/item/...` in the pack).
const GRAVESTONE_FRONT_PNG: &[u8] = include_bytes!("../assets/gravestone_front.png");
const GRAVESTONE_SIDE_PNG: &[u8] = include_bytes!("../assets/gravestone_side.png");
const GRAVESTONE_TOP_PNG: &[u8] = include_bytes!("../assets/gravestone_top.png");
const GRAVESTONE_BASE_PNG: &[u8] = include_bytes!("../assets/gravestone_base.png");

/// Icon font glyphs: `grave` first, then `arrow_0` (ahead, clockwise) to `arrow_15`, one per
/// 22.5° of a full turn (supersampled 10×10 PNGs, so the diagonals stay smooth).
pub const ICON_FILES: [(&str, &[u8]); 17] = [
    ("grave", include_bytes!("../assets/icons/grave.png")),
    ("arrow_0", include_bytes!("../assets/icons/arrow_0.png")),
    ("arrow_1", include_bytes!("../assets/icons/arrow_1.png")),
    ("arrow_2", include_bytes!("../assets/icons/arrow_2.png")),
    ("arrow_3", include_bytes!("../assets/icons/arrow_3.png")),
    ("arrow_4", include_bytes!("../assets/icons/arrow_4.png")),
    ("arrow_5", include_bytes!("../assets/icons/arrow_5.png")),
    ("arrow_6", include_bytes!("../assets/icons/arrow_6.png")),
    ("arrow_7", include_bytes!("../assets/icons/arrow_7.png")),
    ("arrow_8", include_bytes!("../assets/icons/arrow_8.png")),
    ("arrow_9", include_bytes!("../assets/icons/arrow_9.png")),
    ("arrow_10", include_bytes!("../assets/icons/arrow_10.png")),
    ("arrow_11", include_bytes!("../assets/icons/arrow_11.png")),
    ("arrow_12", include_bytes!("../assets/icons/arrow_12.png")),
    ("arrow_13", include_bytes!("../assets/icons/arrow_13.png")),
    ("arrow_14", include_bytes!("../assets/icons/arrow_14.png")),
    ("arrow_15", include_bytes!("../assets/icons/arrow_15.png")),
];

/// Registers the icons in the `icons` font of `owner` (10 px glyphs, a 10×10 PNG each).
pub fn register_icons(service: IconsService, owner: &str) -> Result<Icons, UiError> {
    let mut chars = Vec::with_capacity(ICON_FILES.len());
    for (name, png) in ICON_FILES {
        chars.push(service.register(owner, "icons", name, png, 10)?.ch);
    }
    let mut arrows = ['?'; 16];
    arrows.copy_from_slice(&chars[1..17]);
    Ok(Icons {
        grave: chars[0],
        arrows,
    })
}

/// Contributes the gravestone item model (`items/gravestone.json`, the 3D
/// `models/item/gravestone.json` and its four textures) to the shared pack. `Ok(false)` when
/// the same bytes were already there.
pub fn put_pack(pack: PackService, owner: &str) -> Result<bool, UiError> {
    let items = format!(
        "{{\"model\":{{\"type\":\"minecraft:model\",\"model\":\"{owner}:item/gravestone\"}}}}"
    );
    let model = gravestone_model(owner);
    let files: Vec<(String, Vec<u8>)> = vec![
        (
            format!("assets/{owner}/items/gravestone.json"),
            items.into_bytes(),
        ),
        (
            format!("assets/{owner}/models/item/gravestone.json"),
            model.into_bytes(),
        ),
        (
            format!("assets/{owner}/textures/item/gravestone_front.png"),
            GRAVESTONE_FRONT_PNG.to_vec(),
        ),
        (
            format!("assets/{owner}/textures/item/gravestone_side.png"),
            GRAVESTONE_SIDE_PNG.to_vec(),
        ),
        (
            format!("assets/{owner}/textures/item/gravestone_top.png"),
            GRAVESTONE_TOP_PNG.to_vec(),
        ),
        (
            format!("assets/{owner}/textures/item/gravestone_base.png"),
            GRAVESTONE_BASE_PNG.to_vec(),
        ),
    ];
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, data)| (path.as_str(), data.as_slice()))
        .collect();
    pack.put(owner, &refs)
}

/// The 3D item model of the gravestone: a mossy plinth, a slab body with the inscription on
/// the front and back, a narrower upper tier and a small cap — four cuboids in the 0..16 item
/// model space (about 0.9 block tall and 0.7 block wide in the world).
fn gravestone_model(owner: &str) -> String {
    let face = |key: &str| json!({"uv": [0, 0, 16, 16], "texture": format!("#{key}")});
    let body_faces = json!({
        "north": face("front"),
        "south": face("front"),
        "east": face("side"),
        "west": face("side"),
        "up": face("top"),
        "down": face("side")
    });
    let base_faces = json!({
        "north": face("base"),
        "south": face("base"),
        "east": face("base"),
        "west": face("base"),
        "up": face("top"),
        "down": face("base")
    });
    let model = json!({
        "textures": {
            "particle": format!("{owner}:item/gravestone_front"),
            "front": format!("{owner}:item/gravestone_front"),
            "side": format!("{owner}:item/gravestone_side"),
            "top": format!("{owner}:item/gravestone_top"),
            "base": format!("{owner}:item/gravestone_base")
        },
        "elements": [
            {"name": "base", "from": [1.5, 0, 4.5], "to": [14.5, 2, 11.5], "faces": base_faces},
            {"name": "body", "from": [2.5, 2, 6.25], "to": [13.5, 11, 9.75], "faces": body_faces},
            {"name": "upper", "from": [4, 11, 6.25], "to": [12, 13, 9.75], "faces": body_faces},
            {"name": "cap", "from": [5.5, 13, 6.25], "to": [10.5, 14.5, 9.75], "faces": body_faces}
        ],
        "display": {
            "gui": {"rotation": [30, 225, 0], "scale": [0.75, 0.75, 0.75]}
        }
    });
    model.to_string()
}

/// Escapes `text` for a double-quoted SNBT string.
pub fn snbt_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// The saved data of the `minecraft:item_display` that shows the gravestone: a paper with the
/// pack's 3D `gravestone` item model, standing on the ground at the death spot.
///
/// The item model's cuboids span -0.5..+0.4 vertically around the entity origin, so
/// `translation y 0.5` puts the plinth on the ground. `billboard: "fixed"` keeps the model
/// standing in place (it does not turn to follow the viewer); the inscription is on both wide
/// faces, so it reads from either side. `brightness` keeps it readable at night.
pub fn item_display_nbt(owner: &str) -> String {
    format!(
        "{{item:{{id:\"minecraft:paper\",count:1,components:{{\"minecraft:item_model\":\"{owner}:gravestone\"}}}},\
         billboard:\"fixed\",\
         transformation:{{translation:[0.0f,0.5f,0.0f],scale:[1.0f,1.0f,1.0f],\
         left_rotation:[0.0f,0.0f,0.0f,1.0f],right_rotation:[0.0f,0.0f,0.0f,1.0f]}},\
         brightness:{{sky:10b,block:10b}},\
         shadow_radius:0.3f,view_range:0.5f}}"
    )
}

/// The label above a gravestone as an NBT text component: a compound the `text_display`
/// `text` field takes directly. In 26.4 `text` is a native NBT component, not a JSON string:
/// a quoted JSON string shows up literally as `{"color":"gold","text":"Steve"}` in the world.
pub fn label_nbt(name: &str) -> String {
    format!("{{text:\"{}\",color:\"gold\"}}", snbt_escape(name))
}

/// The saved data of the `minecraft:text_display` that floats the owner's name above the
/// gravestone. `label` is an NBT text component, as [`label_nbt`] gives.
pub fn text_display_nbt(label: &str) -> String {
    format!(
        "{{text:{label},billboard:\"vertical\",alignment:\"center\",background:0,shadow:false,\
         see_through:false,view_range:0.5f}}"
    )
}

/// The saved data of the `minecraft:interaction` hitbox around a gravestone.
pub fn interaction_nbt() -> &'static str {
    "{width:0.9f,height:1.2f,response:1b}"
}

/// The arrow glyph pointing from a player at `player_yaw` towards `(dx, dz)` relative to it:
/// 0 is ahead, 1 is 22.5° clockwise (ahead-right), 4 right, 8 behind, ... up to 15.
///
/// Minecraft yaw grows clockwise seen from above (0 faces +Z, 90 faces -X); the facing vector is
/// `(-sin yaw, cos yaw)` in `(x, z)`.
pub fn arrow_index(player_yaw: f32, dx: f64, dz: f64) -> usize {
    if dx == 0.0 && dz == 0.0 {
        return 0;
    }
    let target_yaw = (-dx).atan2(dz).to_degrees();
    let mut rel = target_yaw - f64::from(player_yaw);
    rel = (rel + 540.0).rem_euclid(360.0) - 180.0;
    ((rel / 22.5).round() as i32).rem_euclid(16) as usize
}

/// The compass bearing of `(dx, dz)` from the player: degrees clockwise from north (0..360) and
/// the nearest of the 16 compass points (0 = N, 4 = E, 8 = S, 12 = W), whose localized name is
/// in `Messages::cardinals`. North is `-Z`, east `+X`.
pub fn bearing(dx: f64, dz: f64) -> (u16, usize) {
    // Minecraft yaw of a direction: 0 faces +Z (south), its compass bearing is yaw + 180°.
    let target_yaw = (-dx).atan2(dz).to_degrees();
    let degrees = (target_yaw + 180.0).rem_euclid(360.0);
    let rounded = (degrees.round() as i32).rem_euclid(360) as u16;
    let point = ((degrees + 11.25).rem_euclid(360.0) / 22.5).floor() as usize % 16;
    (rounded, point)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_directions() {
        // Facing +Z (south, yaw 0): ahead is +Z, right is west (-X), left is east (+X).
        assert_eq!(arrow_index(0.0, 0.0, 10.0), 0);
        assert_eq!(arrow_index(0.0, -10.0, 0.0), 4);
        assert_eq!(arrow_index(0.0, 0.0, -10.0), 8);
        assert_eq!(arrow_index(0.0, 10.0, 0.0), 12);
        // 45° steps land on even arrows, e.g. ahead-right (west-south in world terms).
        assert_eq!(arrow_index(0.0, -10.0, 10.0), 2);
        assert_eq!(arrow_index(0.0, -10.0, -10.0), 6);
        assert_eq!(arrow_index(0.0, 10.0, -10.0), 10);
        assert_eq!(arrow_index(0.0, 10.0, 10.0), 14);
        // 22.5° steps give the odd arrows: a target 22.5° clockwise of the facing.
        let (dx, dz) = (-22.5_f64.to_radians().sin(), 22.5_f64.to_radians().cos());
        assert_eq!(arrow_index(0.0, dx, dz), 1);
        // Turning the player turns the arrow with them: facing east (+X, yaw -90), a grave
        // straight +X is ahead.
        assert_eq!(arrow_index(-90.0, 10.0, 0.0), 0);
        // Wrapping across ±180°: facing north (yaw 180), a grave to the east is to the right.
        assert_eq!(arrow_index(180.0, 10.0, 0.0), 4);
        // Right on the spot: ahead.
        assert_eq!(arrow_index(123.0, 0.0, 0.0), 0);
    }

    #[test]
    fn compass_bearings() {
        // World directions: north is -Z, east +X, south +Z, west -X. Point indices:
        // 0 N, 2 NE, 4 E, 6 SE, 8 S, 10 SW, 12 W, 14 NW.
        assert_eq!(bearing(0.0, -10.0), (0, 0));
        assert_eq!(bearing(10.0, 0.0), (90, 4));
        assert_eq!(bearing(0.0, 10.0), (180, 8));
        assert_eq!(bearing(-10.0, 0.0), (270, 12));
        assert_eq!(bearing(10.0, -10.0), (45, 2));
        assert_eq!(bearing(-10.0, -10.0), (315, 14));
        assert_eq!(bearing(10.0, 10.0), (135, 6));
        assert_eq!(bearing(-10.0, 10.0), (225, 10));
        // Near the 360° seam the rounded degrees wrap to 0..359, the point stays N.
        assert_eq!(bearing(1.0, -100.0), (1, 0));
    }

    #[test]
    fn snbt_strings() {
        assert_eq!(snbt_escape("a\"b\\c\n"), "a\\\"b\\\\c\\n");
        assert_eq!(label_nbt("Steve"), "{text:\"Steve\",color:\"gold\"}");
        let nbt = text_display_nbt(&label_nbt("Steve"));
        assert!(nbt.starts_with("{text:{text:\"Steve\",color:\"gold\"},"));
        assert!(nbt.contains("billboard:\"vertical\""));
        assert!(
            item_display_nbt("soulshale-grave")
                .contains("\"minecraft:item_model\":\"soulshale-grave:gravestone\"")
        );
        assert!(item_display_nbt("soulshale-grave").contains("billboard:\"fixed\""));
    }

    #[test]
    fn gravestone_model_is_3d() {
        let model: serde_json::Value =
            serde_json::from_str(&gravestone_model("soulshale-grave")).expect("valid model JSON");
        let elements = model["elements"].as_array().expect("elements");
        assert_eq!(elements.len(), 4);
        assert!(elements.iter().all(|part| part["faces"].is_object()));
        assert_eq!(
            model["textures"]["front"].as_str(),
            Some("soulshale-grave:item/gravestone_front")
        );
        for (name, png) in [
            ("front", GRAVESTONE_FRONT_PNG),
            ("side", GRAVESTONE_SIDE_PNG),
            ("top", GRAVESTONE_TOP_PNG),
            ("base", GRAVESTONE_BASE_PNG),
        ] {
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "{name} is a PNG");
        }
    }
}
