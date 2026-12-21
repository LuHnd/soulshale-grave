//! What players read, per `language` of `config.toml` (`en` or `ru`). Errors are plain text;
//! colors and buttons are added where the texts are used. `{key}` placeholders are filled by
//! `fill`; counts and world names have their own helpers so both languages read naturally.

/// How a language forms plurals (`items`) — English has two forms, Russian three.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plural {
    English,
    Russian,
}

#[derive(Debug)]
pub struct Messages {
    pub plural: Plural,
    /// The 16 compass points from north clockwise: N, NNE, NE, ... NNW.
    pub cardinals: [&'static str; 16],
    pub players_only: &'static str,
    /// `{x}`, `{y}`, `{z}`
    pub death_note: &'static str,
    pub no_graves: &'static str,
    pub grave_list_header: &'static str,
    /// `{x}`, `{y}`, `{z}`, `{world}`, `{items}`, `{time}`
    pub grave_list_entry: &'static str,
    /// `{x}`, `{y}`, `{z}`, `{world}`, `{items}` — a gravestone that never expires.
    pub grave_list_entry_forever: &'static str,
    /// `{hours}`, `{minutes}`
    pub time_format: &'static str,
    /// `{owner}`
    pub menu_title: &'static str,
    /// `{items}` — already pluralized: "3 items" / "3 предмета".
    pub menu_info: &'static str,
    pub click_to_take: &'static str,
    pub take_all: &'static str,
    pub close: &'static str,
    pub unknown_item: &'static str,
    /// `{owner}`
    pub not_owner: &'static str,
    pub looted_title: &'static str,
    pub looted_subtitle: &'static str,
    /// `{xp}` — shown instead of `looted_subtitle` when experience was returned too.
    pub looted_subtitle_xp: &'static str,
    /// `{points}` — one piece of the item summary, e.g. `70 XP` / `70 опыта`.
    pub xp_label: &'static str,
    /// `{damage}` — a stored stack's wear shown in its menu slot.
    pub lore_damage: &'static str,
    /// `{distance}`
    pub hud_distance: &'static str,
    /// `{degrees}`, `{cardinal}`
    pub hud_bearing: &'static str,
    /// `{world}`
    pub hud_other_world: &'static str,
    pub world_overworld: &'static str,
    pub world_nether: &'static str,
    pub world_end: &'static str,
    /// Plural forms of "N items" with `{count}`.
    pub item_one: &'static str,
    pub item_few: &'static str,
    pub item_many: &'static str,
    pub admin_usage: &'static str,
    /// `{count}`
    pub admin_list_header: &'static str,
    /// `{id}`, `{owner}`, `{x}`, `{y}`, `{z}`, `{world}`, `{items}`, `{time}`
    pub admin_list_entry: &'static str,
    /// Same as `admin_list_entry` without `{time}`.
    pub admin_list_entry_forever: &'static str,
    pub admin_no_graves: &'static str,
    /// `{id}`
    pub admin_grave_not_found: &'static str,
    /// `{id}`, `{ids}`
    pub admin_ambiguous: &'static str,
    /// `{id}`, `{owner}`, `{items}`
    pub admin_removed: &'static str,
    /// `{count}`
    pub admin_purged: &'static str,
    /// `{world}`, `{id}`
    pub admin_world_not_loaded: &'static str,
    /// `{id}`, `{owner}`
    pub admin_teleported: &'static str,
    pub admin_tp_failed: &'static str,
}

pub const EN: Messages = Messages {
    plural: Plural::English,
    cardinals: [
        "N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW",
        "NW", "NNW",
    ],
    players_only: "This command can only be used by players!",
    death_note: "Your items are in a gravestone at {x}, {y}, {z}.",
    no_graves: "You have no gravestones.",
    grave_list_header: "Your gravestones:",
    grave_list_entry: "  {x}, {y}, {z} ({world}) — {items}, time left: {time}",
    grave_list_entry_forever: "  {x}, {y}, {z} ({world}) — {items}, never expires",
    time_format: "{hours}h {minutes}m",
    menu_title: "Grave of {owner}",
    menu_info: "Inside: {items}",
    click_to_take: "Click to take",
    take_all: "Take all",
    close: "Close",
    unknown_item: "Unknown item",
    not_owner: "This gravestone belongs to {owner}.",
    looted_title: "Gravestone emptied",
    looted_subtitle: "Everything is back in your inventory.",
    looted_subtitle_xp: "Everything is back in your inventory, including {xp}.",
    xp_label: "{points} XP",
    lore_damage: "Damage: {damage}",
    hud_distance: "{distance} m",
    hud_bearing: "{degrees}° {cardinal}",
    hud_other_world: "Grave: {world}",
    world_overworld: "Overworld",
    world_nether: "The Nether",
    world_end: "The End",
    item_one: "{count} item",
    item_few: "{count} items",
    item_many: "{count} items",
    admin_usage: "Usage: /graveadmin list [player] | tp <id> | remove <id> | purge <player|all>",
    admin_list_header: "Gravestones ({count}):",
    admin_list_entry: "  {id} | {owner} | {x}, {y}, {z} ({world}) | {items} | time left: {time}",
    admin_list_entry_forever: "  {id} | {owner} | {x}, {y}, {z} ({world}) | {items} | never expires",
    admin_no_graves: "No gravestones found.",
    admin_grave_not_found: "Gravestone {id} was not found.",
    admin_ambiguous: "Several gravestones match {id}: {ids}.",
    admin_removed: "Removed gravestone {id} of {owner} ({items}).",
    admin_purged: "Removed gravestones: {count}.",
    admin_world_not_loaded: "The world {world} of gravestone {id} is not loaded.",
    admin_teleported: "Teleported to gravestone {id} of {owner}.",
    admin_tp_failed: "Could not teleport to the gravestone.",
};

pub const RU: Messages = Messages {
    plural: Plural::Russian,
    cardinals: [
        "С", "ССВ", "СВ", "ВСВ", "В", "ВЮВ", "ЮВ", "ЮЮВ", "Ю", "ЮЮЗ", "ЮЗ", "ЗЮЗ", "З", "ЗСЗ",
        "СЗ", "ССЗ",
    ],
    players_only: "Эту команду могут использовать только игроки!",
    death_note: "Твои вещи остались в надгробии на координатах {x}, {y}, {z}.",
    no_graves: "У тебя нет надгробий.",
    grave_list_header: "Твои надгробия:",
    grave_list_entry: "  {x}, {y}, {z} ({world}) — {items}, осталось: {time}",
    grave_list_entry_forever: "  {x}, {y}, {z} ({world}) — {items}, не исчезнет",
    time_format: "{hours} ч {minutes} мин",
    menu_title: "Надгробие {owner}",
    menu_info: "Внутри: {items}",
    click_to_take: "Нажми, чтобы забрать",
    take_all: "Забрать всё",
    close: "Закрыть",
    unknown_item: "Неизвестный предмет",
    not_owner: "Это надгробие принадлежит игроку {owner}.",
    looted_title: "Надгробие пусто",
    looted_subtitle: "Все вещи вернулись в инвентарь.",
    looted_subtitle_xp: "Все вещи вернулись в инвентарь, включая {xp}.",
    xp_label: "{points} опыта",
    lore_damage: "Повреждение: {damage}",
    hud_distance: "{distance} м",
    hud_bearing: "{degrees}° {cardinal}",
    hud_other_world: "Надгробие: {world}",
    world_overworld: "Верхний мир",
    world_nether: "Нижний мир",
    world_end: "Край",
    item_one: "{count} предмет",
    item_few: "{count} предмета",
    item_many: "{count} предметов",
    admin_usage: "Использование: /graveadmin list [игрок] | tp <id> | remove <id> | purge <игрок|all>",
    admin_list_header: "Надгробия ({count}):",
    admin_list_entry: "  {id} | {owner} | {x}, {y}, {z} ({world}) | {items} | осталось: {time}",
    admin_list_entry_forever: "  {id} | {owner} | {x}, {y}, {z} ({world}) | {items} | не исчезнет",
    admin_no_graves: "Надгробий не найдено.",
    admin_grave_not_found: "Надгробие {id} не найдено.",
    admin_ambiguous: "Под {id} подходит несколько надгробий: {ids}.",
    admin_removed: "Надгробие {id} игрока {owner} удалено ({items}).",
    admin_purged: "Удалено надгробий: {count}.",
    admin_world_not_loaded: "Мир {world} надгробия {id} не загружен.",
    admin_teleported: "Телепорт к надгробию {id} игрока {owner}.",
    admin_tp_failed: "Не удалось телепортироваться к надгробию.",
};

/// The messages of a language, or `None` for an unknown one.
pub fn by_language(language: &str) -> Option<&'static Messages> {
    match language {
        "en" => Some(&EN),
        "ru" => Some(&RU),
        _ => None,
    }
}

/// `template` with each `{key}` replaced by its value, in one pass: a value that contains
/// `{key}` stays as it is.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let value = after.find('}').and_then(|end| {
            let (_, value) = values.iter().find(|(key, _)| *key == &after[..end])?;
            Some((end, value))
        });
        match value {
            Some((end, value)) => {
                out.push_str(value);
                rest = &after[end + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `count` items in the language of `m`: "1 item" / "3 items", "1 предмет" / "2 предмета" /
/// "5 предметов".
pub fn items(count: usize, m: &Messages) -> String {
    let template = match m.plural {
        Plural::English => {
            if count == 1 {
                m.item_one
            } else {
                m.item_many
            }
        }
        Plural::Russian => {
            let last_two = count % 100;
            let last = count % 10;
            if last == 1 && last_two != 11 {
                m.item_one
            } else if (2..=4).contains(&last) && !(12..=14).contains(&last_two) {
                m.item_few
            } else {
                m.item_many
            }
        }
    };
    fill(template, &[("count", &count.to_string())])
}

/// "N items" with the experience kept in the gravestone appended when there is some:
/// `2 items · 70 XP` / `2 предмета · 70 опыта`.
pub fn items_with_xp(items: &str, xp: u64, m: &Messages) -> String {
    if xp == 0 {
        return items.to_owned();
    }
    let xp = fill(m.xp_label, &[("points", &xp.to_string())]);
    format!("{items} · {xp}")
}

/// A readable world name: the vanilla dimensions get localized names, extra worlds keep the
/// folder / dimension key they are saved under.
pub fn world_label(key: &str, m: &Messages) -> String {
    match key {
        "minecraft:overworld" => m.world_overworld.to_owned(),
        "minecraft:the_nether" => m.world_nether.to_owned(),
        "minecraft:the_end" => m.world_end.to_owned(),
        other => other.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_placeholders() {
        assert_eq!(
            fill(EN.death_note, &[("x", "10"), ("y", "64"), ("z", "-3")]),
            "Your items are in a gravestone at 10, 64, -3."
        );
        assert_eq!(fill(RU.menu_title, &[("owner", "Стив")]), "Надгробие Стив");
        // A value that looks like a placeholder stays as it is.
        assert_eq!(
            fill(RU.not_owner, &[("owner", "{x}")]),
            "Это надгробие принадлежит игроку {x}."
        );
    }

    #[test]
    fn item_plurals() {
        assert_eq!(items(1, &EN), "1 item");
        assert_eq!(items(2, &EN), "2 items");
        assert_eq!(items(11, &EN), "11 items");
        assert_eq!(items(1, &RU), "1 предмет");
        assert_eq!(items(2, &RU), "2 предмета");
        assert_eq!(items(4, &RU), "4 предмета");
        assert_eq!(items(5, &RU), "5 предметов");
        assert_eq!(items(11, &RU), "11 предметов");
        assert_eq!(items(12, &RU), "12 предметов");
        assert_eq!(items(14, &RU), "14 предметов");
        assert_eq!(items(21, &RU), "21 предмет");
        assert_eq!(items(22, &RU), "22 предмета");
        assert_eq!(items(25, &RU), "25 предметов");
        assert_eq!(items(112, &RU), "112 предметов");
    }

    #[test]
    fn experience_texts() {
        assert_eq!(items_with_xp("2 items", 0, &EN), "2 items");
        assert_eq!(items_with_xp("2 items", 70, &EN), "2 items · 70 XP");
        assert_eq!(
            items_with_xp("2 предмета", 70, &RU),
            "2 предмета · 70 опыта"
        );
        assert_eq!(
            fill(EN.looted_subtitle_xp, &[("xp", "70 XP")]),
            "Everything is back in your inventory, including 70 XP."
        );
        assert_eq!(
            fill(RU.looted_subtitle_xp, &[("xp", "70 опыта")]),
            "Все вещи вернулись в инвентарь, включая 70 опыта."
        );
        assert!(EN.admin_list_entry.contains("{id}"));
        assert!(RU.admin_usage.contains("/graveadmin"));
    }

    #[test]
    fn world_names_and_cardinals() {
        assert_eq!(world_label("minecraft:overworld", &EN), "Overworld");
        assert_eq!(world_label("minecraft:the_nether", &RU), "Нижний мир");
        assert_eq!(world_label("minecraft:the_end", &EN), "The End");
        assert_eq!(world_label("my_world", &RU), "my_world");
        assert_eq!(EN.cardinals[0], "N");
        assert_eq!(EN.cardinals[8], "S");
        assert_eq!(RU.cardinals[0], "С");
        assert_eq!(RU.cardinals[4], "В");
        assert_eq!(RU.cardinals[8], "Ю");
        assert_eq!(RU.cardinals[12], "З");
        assert_eq!(RU.cardinals.len(), 16);
    }

    #[test]
    fn languages() {
        assert_eq!(by_language("ru").map(|m| m.take_all), Some("Забрать всё"));
        assert_eq!(by_language("en").map(|m| m.take_all), Some("Take all"));
        assert!(by_language("de").is_none());
    }
}
