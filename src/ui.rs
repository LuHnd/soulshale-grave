//! The chest menu and the HUD widget built for a gravestone.

use serde_json::json;
use soulshale_plugin::prelude::ItemStack;
use soulshale_ui_sdk::{Fallback, MenuSlot, MenuSpec, UiText, Widget};

use crate::messages::{self, Messages, fill};
use crate::snbt;
use crate::store::Grave;
use crate::{ICON_FONT, Icons, MENU_ID, OWNER};

/// Slots 0..=44 (rows 1–5) show the items; the last row holds the buttons. A player's inventory
/// holds at most 41 stacks, so the 45 item slots fit in one page.
pub const ITEM_SLOTS: usize = 45;
pub const SLOT_TAKE_ALL: u32 = 45;
pub const SLOT_INFO: u32 = 49;
pub const SLOT_CLOSE: u32 = 53;

/// The `generic_9x6` chest menu of a gravestone: one clickable slot per stored stack, "Take all",
/// an info paper with the gravestone model and "Close". Its context is the gravestone id.
pub fn grave_menu(grave: &Grave, m: &Messages) -> MenuSpec {
    let title = fill(m.menu_title, &[("owner", &grave.owner_name)]);
    let mut spec = MenuSpec::new(MENU_ID)
        .context(grave.id.clone())
        .title(UiText::color(title, "gold").bold())
        .layout("generic_9x6");
    for (index, snbt) in grave.items.iter().take(ITEM_SLOTS).enumerate() {
        let item = describe_item(snbt, m);
        // No custom `name` for a plain known item: the client then shows the vanilla localized
        // item name in its own language. A custom name, enchantments and wear are shown in the
        // slot itself; taking the stack still gives back the exact stored stack.
        let mut lore = item.lore;
        lore.push(UiText::color(m.click_to_take, "gray"));
        let mut slot = MenuSlot::new(index as u32, item.id)
            .count(item.count.clamp(1, 64))
            .lore(lore)
            .glint(item.glint)
            .button(take_button(index, snbt));
        if let Some(name) = item.name {
            slot = slot.name(name);
        }
        spec = spec.slot(slot);
    }
    let inside =
        messages::items_with_xp(&messages::items(grave.items.len(), m), grave.experience, m);
    let info = fill(m.menu_info, &[("items", &inside)]);
    spec.slot(
        MenuSlot::new(SLOT_TAKE_ALL, "minecraft:chest")
            .name(UiText::color(m.take_all, "gold").bold())
            .button("take_all"),
    )
    .slot(
        MenuSlot::new(SLOT_INFO, "minecraft:paper")
            .item_model(format!("{OWNER}:gravestone"))
            .name(UiText::color(info, "gray")),
    )
    .slot(
        MenuSlot::new(SLOT_CLOSE, "minecraft:barrier")
            .name(UiText::color(m.close, "red"))
            .button("close"),
    )
}

/// The hash of a stored stack's SNBT in its take button: a quick double click sends the old
/// button again after the list shifted, and the mismatch makes it a harmless no-op.
pub fn item_token(snbt: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in snbt.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// The button id of the stack at `index` (`take:<index>:<16 hex digits of its token>`).
pub fn take_button(index: usize, snbt: &str) -> String {
    format!("take:{index}:{:016x}", item_token(snbt))
}

/// Parses a button made by [`take_button`].
pub fn parse_take_button(button: &str) -> Option<(usize, u64)> {
    let rest = button.strip_prefix("take:")?;
    let (index, token) = rest.split_once(':')?;
    if index.is_empty() || token.len() != 16 {
        return None;
    }
    Some((index.parse().ok()?, u64::from_str_radix(token, 16).ok()?))
}

/// The HUD waypoint widget: the compass arrow (or the grave icon when the gravestone is in
/// another world), the distance and, when given, the compass bearing (`315° NW`). Shown only
/// with the resource pack loaded.
pub fn hud_widget(
    icons: Option<Icons>,
    arrow: Option<usize>,
    text: String,
    bearing: Option<String>,
) -> Widget {
    let mut parts = Vec::with_capacity(3);
    if let Some(icons) = icons {
        match arrow {
            Some(index) => parts.push(UiText::icon(icons.arrows[index % 16], ICON_FONT)),
            None => parts.push(UiText::icon(icons.grave, ICON_FONT)),
        }
    }
    let color = if arrow.is_some() { "#FFD166" } else { "gray" };
    parts.push(UiText::color(format!(" {text}"), color).bold());
    if let Some(bearing) = bearing {
        parts.push(UiText::color(format!("  ·  {bearing}"), "gray"));
    }
    Widget::new()
        .priority(50)
        .max_rows(1)
        .fallback(Fallback::None)
        .line(UiText::join(parts))
}

struct ItemView {
    id: String,
    count: u32,
    name: Option<UiText>,
    lore: Vec<UiText>,
    glint: bool,
}

/// The item shown in a menu slot: its base item id, count, custom name if it has one, and lore
/// lines for its enchantments and wear. The `soulshale-ui` menu slot takes a base item plus a
/// name and lore, not a whole stack, so the full components are read and rendered here; taking
/// the stack still gives back the exact stored stack.
fn describe_item(snbt: &str, m: &Messages) -> ItemView {
    match ItemStack::from_snbt(snbt) {
        Ok(stack) => {
            let id = stack
                .kind()
                .ok()
                .and_then(|key| key.name().ok())
                .unwrap_or_else(|| "minecraft:paper".to_owned());
            let count = stack.count().unwrap_or(1).max(1);
            let name = stack
                .component("minecraft:custom_name")
                .ok()
                .and_then(|raw| snbt::text_component_json(&raw))
                .map(UiText::json);
            let mut lore = Vec::new();
            let mut glint = false;
            for component in ["minecraft:enchantments", "minecraft:stored_enchantments"] {
                let Ok(raw) = stack.component(component) else {
                    continue;
                };
                let list = snbt::enchantments(&raw);
                if !list.is_empty() {
                    glint = true;
                }
                for (path, level) in list {
                    lore.push(enchant_line(&path, level));
                }
            }
            if let Ok(raw) = stack.component("minecraft:enchantment_glint_override")
                && snbt::bool_value(&raw) == Some(true)
            {
                glint = true;
            }
            if let Ok(raw) = stack.component("minecraft:damage")
                && let Some(damage) = snbt::int_value(&raw)
                && damage > 0
            {
                lore.push(UiText::color(
                    fill(m.lore_damage, &[("damage", &damage.to_string())]),
                    "gray",
                ));
            }
            ItemView {
                id,
                count,
                name,
                lore,
                glint,
            }
        }
        Err(_) => ItemView {
            id: "minecraft:barrier".to_owned(),
            count: 1,
            name: Some(UiText::color(m.unknown_item, "white")),
            lore: Vec::new(),
            glint: false,
        },
    }
}

/// One enchantment line: the client's own localized enchantment name (`enchantment.minecraft.`
/// + path) with its level in Roman numerals (`V`, `III`, ...), grey.
fn enchant_line(path: &str, level: i64) -> UiText {
    UiText::json(json!({
        "translate": format!("enchantment.minecraft.{path}"),
        "color": "gray",
        "extra": [{"text": format!(" {}", roman(level))}]
    }))
}

fn roman(level: i64) -> String {
    match level {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        6 => "VI",
        7 => "VII",
        8 => "VIII",
        9 => "IX",
        10 => "X",
        other => return other.to_string(),
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grave() -> Grave {
        Grave {
            id: "g1".to_owned(),
            owner: "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".to_owned(),
            owner_name: "Steve".to_owned(),
            world: "minecraft:overworld".to_owned(),
            x: 0.0,
            y: 64.0,
            z: 0.0,
            created: 1,
            expires: 0,
            items: vec![
                "{id:\"minecraft:diamond\",count:3}".to_owned(),
                "{id:\"minecraft:diamond_pickaxe\",count:1}".to_owned(),
            ],
            experience: 0,
            display: String::new(),
            label: String::new(),
            hitbox: String::new(),
        }
    }

    #[test]
    fn menu_is_localized() {
        // Unit tests have no host, so `ItemStack::from_snbt` fails and slots fall back to the
        // localized "Unknown item" name; the menu chrome is what this test checks.
        let ru = grave_menu(&grave(), &crate::messages::RU).to_json();
        assert!(ru.contains("Надгробие Steve"));
        assert!(ru.contains("Забрать всё"));
        assert!(ru.contains("Закрыть"));
        assert!(ru.contains("Нажми, чтобы забрать"));
        assert!(ru.contains("Внутри: 2 предмета"));
        assert!(ru.contains("Неизвестный предмет"));
        let en = grave_menu(&grave(), &crate::messages::EN).to_json();
        assert!(en.contains("Grave of Steve"));
        assert!(en.contains("Take all"));
        assert!(en.contains("Close"));
        assert!(en.contains("Click to take"));
        assert!(en.contains("Inside: 2 items"));
        assert!(en.contains("Unknown item"));
    }

    #[test]
    fn menu_has_items_and_buttons() {
        let spec = grave_menu(&grave(), &crate::messages::EN);
        let json = spec.to_json();
        assert!(json.contains("\"id\":\"grave\""));
        assert!(json.contains("\"context\":\"g1\""));
        assert!(json.contains(&format!(
            "\"button\":\"{}\"",
            take_button(0, &grave().items[0])
        )));
        assert!(json.contains(&format!(
            "\"button\":\"{}\"",
            take_button(1, &grave().items[1])
        )));
        assert!(json.contains("\"button\":\"take_all\""));
        assert!(json.contains("\"button\":\"close\""));
        // 2 items + take all + info + close.
        assert_eq!(spec.slots.len(), 5);
    }

    #[test]
    fn menu_shows_experience() {
        let mut g = grave();
        g.experience = 70;
        let en = grave_menu(&g, &crate::messages::EN).to_json();
        assert!(en.contains("Inside: 2 items · 70 XP"));
        let ru = grave_menu(&g, &crate::messages::RU).to_json();
        assert!(ru.contains("Внутри: 2 предмета · 70 опыта"));
    }

    #[test]
    fn take_buttons_carry_the_stack_token() {
        let a = take_button(2, "{id:\"minecraft:apple\",count:1}");
        let b = take_button(2, "{id:\"minecraft:apple\",count:2}");
        assert_ne!(a, b);
        assert_eq!(
            parse_take_button(&a),
            Some((2, item_token("{id:\"minecraft:apple\",count:1}")))
        );
        assert_eq!(parse_take_button("take:0"), None);
        assert_eq!(parse_take_button("take:x:0000000000000000"), None);
        assert_eq!(parse_take_button("take:0:zzzzzzzzzzzzzzzz"), None);
        assert_eq!(parse_take_button("take_all"), None);
    }

    #[test]
    fn enchantment_lines_use_client_translation_keys() {
        let line = enchant_line("sharpness", 5).to_json();
        assert!(line.contains("\"translate\":\"enchantment.minecraft.sharpness\""));
        assert!(line.contains("\"text\":\" V\""));
        assert_eq!(roman(1), "I");
        assert_eq!(roman(4), "IV");
        assert_eq!(roman(5), "V");
        assert_eq!(roman(10), "X");
        assert_eq!(roman(12), "12");
    }

    #[test]
    fn hud_widget_has_icon_and_text() {
        let icons = Icons {
            grave: '\u{E000}',
            arrows: std::array::from_fn(|i| char::from_u32(0xE001 + i as u32).unwrap()),
        };
        let json = hud_widget(
            Some(icons),
            Some(14),
            "10 m".to_owned(),
            Some("315° NW".to_owned()),
        )
        .to_json();
        // Arrow 14 sits at U+E001 + 14 = U+E00F.
        assert!(json.contains('\u{E00F}'));
        assert!(json.contains("10 m"));
        assert!(json.contains("315° NW"));
        assert!(json.contains("soulshale-grave:icons"));
        let other = hud_widget(Some(icons), None, "Grave: world_nether".to_owned(), None).to_json();
        assert!(other.contains('\u{E000}'));
        let plain = hud_widget(None, Some(0), "10 m".to_owned(), None).to_json();
        assert!(plain.contains("10 m"));
        assert!(!plain.contains("°"));
    }
}
