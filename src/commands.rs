//! `LibrarianCommands`: the original's `/reroll` family, ported one subcommand
//! at a time. `setup` builds the same trapped booth out of the same blocks, the
//! sign and the villager included, by running vanilla commands as the console.

use crate::{
    enchantment_names, entity_position, find_matching_enchantment, is_villager, styled,
};
use mod_api::{
    Command, CommandArgumentValue, CommandInvocation, CommandSource, LevelRef,     PlayerRef, ServerHost, Tag,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

/// `GLOWING_VILLAGERS_BY_PLAYER`: the villagers the last `find` highlighted, by
/// the player's UUID, so `clear` and the next `find` can drop that glow again.
static GLOWED: Mutex<Option<BTreeMap<u128, BTreeSet<[i32; 3]>>>> = Mutex::new(None);


/// The usages the original registers, in its order.
pub fn register(event: &mut mod_api::RegisterCommandsEvent<'_>) {
    for usage in [
        "reroll",
        "reroll setup",
        "reroll setup <query:text>",
        "reroll list",
        "reroll list <page:integer>",
        "reroll clear",
        "reroll find <enchantment:text>",
    ] {
        event.commands.push(Command::new(usage));
    }
}

/// `LibrarianCommands.register`'s tree, dispatched from the parsed literals.
pub fn run(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    invocation: &CommandInvocation,
) -> bool {
    let CommandSource::Player { player, .. } = source else {
        return false;
    };
    let player = *player;
    match invocation.literals.get(1).map(String::as_str) {
        Some("setup") => {
            setup(host, player, invocation);
        }
        Some("list") => {
            list(host, player, invocation);
        }
        Some("clear") => {
            clear(host, player);
        }
        Some("find") => {
            find(host, player, invocation);
        }
        _ => help(host, player),
    }
    true
}

fn help(host: &mut dyn ServerHost, player: PlayerRef) {
    let _ = player.tell(
        host,
        styled("green", "[Librarian Filter] Use ")
            .append(styled("yellow", "/reroll setup"))
            .append(styled("green", " to spawn a trapped villager booth, "))
            .append(styled("yellow", "/reroll list"))
            .append(styled("green", " for books, or "))
            .append(styled("yellow", "/reroll find <enchantment>"))
            .append(styled("green", " to locate villagers.")),
    );
}

/// `/reroll setup [query]`: the original's booth, built from the player's
/// position and facing, plus three stacks of emeralds and books.
fn setup(host: &mut dyn ServerHost, player: PlayerRef, invocation: &CommandInvocation) {
    let query = invocation
        .argument("query")
        .and_then(|value| match value {
            CommandArgumentValue::String(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_else(|| "eff".to_owned());
    let Some(level) = level_of(host, player) else {
        return;
    };
    let Some(at) = entity_position(host, player.entity()) else {
        return;
    };
    let target = selector_at(at);
    let creative = selector_with(at, "gamemode=creative");
    if !host
        .commands()
        .run_command(&format!("execute if entity {creative}"))
    {
        let _ = player.tell(
            host,
            styled("red", "This command can only be used in Creative mode."),
        );
        return;
    }
    let facing = player_facing(host, &target).unwrap_or("south");
    let opposite = flip(facing);
    let forward = step(facing);
    let opposite_step = step(opposite);
    let right = step(right_of(facing));
    let left = step(left_of(facing));
    let base = [
        at[0].floor() as i32,
        at[1].floor() as i32,
        at[2].floor() as i32,
    ];
    let shift = |from: [i32; 3], dir: [i32; 3], n: i32| -> [i32; 3] {
        [
            from[0] + dir[0] * n,
            from[1] + dir[1] * n,
            from[2] + dir[2] * n,
        ]
    };
    let workstation = shift(base, forward, 2);
    let villager_pos = shift(base, forward, 3);
    let back = shift(base, forward, 4);
    let up = [0, 1, 0];
    let down = [0, -1, 0];
    // Floor and ceiling: 3x3 from the workstation row to the back wall.
    for d in 2..=4 {
        for lat in -1..=1 {
            let row = shift(shift(base, forward, d), right, lat);
            set_block(host, level, shift(row, down, 1), "minecraft:stone");
            set_block(host, level, shift(row, up, 2), "minecraft:glass");
        }
    }
    // Back wall, two high.
    for lat in -1..=1 {
        let column = shift(back, right, lat);
        set_block(host, level, column, "minecraft:glass");
        set_block(host, level, shift(column, up, 1), "minecraft:glass");
    }
    // Both sides of the villager and of the workstation, two high.
    for row in [villager_pos, workstation] {
        for side in [left, right] {
            let cell = shift(row, side, 1);
            set_block(host, level, cell, "minecraft:glass");
            set_block(host, level, shift(cell, up, 1), "minecraft:glass");
        }
    }
    // The booth's own two cells, then the lectern and its sign.
    for row in [villager_pos, workstation] {
        set_block(host, level, row, "minecraft:air");
        set_block(host, level, shift(row, up, 1), "minecraft:air");
    }
    set_block(
        host,
        level,
        workstation,
        &format!("minecraft:lectern[facing={opposite}]"),
    );
    let sign_pos = shift(workstation, opposite_step, 1);
    set_block(
        host,
        level,
        sign_pos,
        &format!("minecraft:oak_wall_sign[facing={opposite}]"),
    );
    let sign = escape(&query);
    host.commands().run_command(&format!(
            "data merge block {} {} {} {{front_text:{{messages:[\"{sign}\",\"\",\"\",\"\"]}}}}",
            sign_pos[0], sign_pos[1], sign_pos[2]
        ));
    // The villager: librarian, facing the player, its job site the lectern.
    let yaw = yaw_of(opposite);
    host.commands().run_command(
        &format!(
            "summon minecraft:villager {} {} {} {{Rotation:[{yaw}f,0f],VillagerData:{{profession:\"minecraft:librarian\",type:\"minecraft:plains\",level:1}},Brain:{{memories:{{\"minecraft:job_site\":{{value:{{pos:[I;{}, {}, {}],dimension:\"minecraft:overworld\"}}}}}}}}}}",
            villager_pos[0] as f64 + 0.5,
            villager_pos[1] as f64,
            villager_pos[2] as f64 + 0.5,
            workstation[0],
            workstation[1],
            workstation[2]
        ),
    );
    for _ in 0..3 {
        host.commands().run_command(&format!("give {target} minecraft:emerald 64"));
        host.commands().run_command(&format!("give {target} minecraft:book 64"));
    }
    let _ = player.tell(
        host,
        styled(
            "green",
            format!(
                "Setup complete! Spawned an enclosed villager facing workstation with sign [\"{query}\"]. Right-click workstation to reroll trade!"
            ),
        ),
    );
}

/// `/reroll list [page]`: seven enchantments a page, as the original prints them.
fn list(host: &mut dyn ServerHost, player: PlayerRef, invocation: &CommandInvocation) {
    let Some(level) = level_of(host, player) else {
        return;
    };
    let requested = invocation
        .argument("page")
        .and_then(|value| match value {
            CommandArgumentValue::Integer(page) => Some(*page),
            _ => None,
        })
        .unwrap_or(1);
    let mut names = enchantment_names(host, level);
    if names.is_empty() {
        let _ = player.tell(host, styled("red", "No enchantments found in registry."));
        return;
    }
    names.sort_by(|a, b| {
        let a = a.0.rsplit(':').next().unwrap_or(&a.0);
        let b = b.0.rsplit(':').next().unwrap_or(&b.0);
        a.cmp(b)
    });
    let page_size = 7usize;
    let total_pages = names.len().div_ceil(page_size);
    let page = requested.max(1).min(total_pages as i32) as usize;
    let start = (page - 1) * page_size;
    let end = (start + page_size).min(names.len());
    let _ = player.tell(
        host,
        styled(
            "gold",
            format!("=== Librarian Filter: Available Enchantments (Page {page}/{total_pages}) ==="),
        ),
    );
    for (id, max_level, display) in &names[start..end] {
        let path = id.rsplit(':').next().unwrap_or(id);
        // The server cannot read an enchantment's `max_level`, so a level and a
        // price are shown only when the registry answered; otherwise a `?`.
        let max_text = max_level
            .map(|max| max.to_string())
            .unwrap_or_else(|| "?".to_owned());
        let cost_text = max_level
            .map(|max| format!("{}", crate::core::lowest_price(path, max, max, false)))
            .unwrap_or_else(|| "?".to_owned());
        let short = short_type(path);
        let desc = display.clone().unwrap_or_else(|| path.to_owned());
        let _ = player.tell(
            host,
            styled("yellow", " * Type: ")
                .append(styled("white", format!("\"{short}\"")))
                .append(styled("gray", format!(" (or \"{path}\") ")))
                .append(styled("dark_gray", "-> "))
                .append(styled("green", format!("{desc} {max_text}")))
                .append(styled("gold", format!(" [{cost_text} Emeralds]"))),
        );
    }
    let _ = player.tell(host, styled("gray", "----------------------------------------"));
    let _ = player.tell(
        host,
        styled(
            "gray",
            format!("Page {page} of {total_pages} (use /reroll list <page>)"),
        ),
    );
}

/// `/reroll clear`: drop the glow the last `find` added for this player.
fn clear(host: &mut dyn ServerHost, player: PlayerRef) {
    let removed = clear_previous_glow(host, player);
    let _ = player.tell(
        host,
        styled(
            "green",
            format!("Removed glowing effect from {removed} previously highlighted villager(s)."),
        ),
    );
}

/// `/reroll find <enchantment>`: glow every villager within 96 blocks that sells
/// a book of that enchantment, for thirty seconds.
fn find(host: &mut dyn ServerHost, player: PlayerRef, invocation: &CommandInvocation) {
    let Some(query) = invocation
        .argument("enchantment")
        .and_then(|value| match value {
            CommandArgumentValue::String(text) => Some(text.clone()),
            _ => None,
        })
    else {
        return;
    };
    clear_previous_glow(host, player);
    let Some(level) = level_of(host, player) else {
        return;
    };
    let Some((id, _, _)) = find_matching_enchantment(host, level, &[query.clone()]) else {
        let _ = player.tell(
            host,
            styled("red", format!("No enchantment found matching: \"{query}\"")),
        );
        return;
    };
    let display = id
        .rsplit(':')
        .next()
        .and_then(|path| host.translate(&format!("enchantment.minecraft.{path}")))
        .unwrap_or_else(|| id.clone());
    let Some(at) = entity_position(host, player.entity()) else {
        return;
    };
    let min = [at[0] - 96.0, at[1] - 96.0, at[2] - 96.0];
    let max = [at[0] + 96.0, at[1] + 96.0, at[2] + 96.0];
    let entities: Vec<(mod_api::EntityRef, [f64; 3])> = {
        let Some(backend) = mod_api::backend_of(host) else {
            return;
        };
        let Some(all) = backend.level_all_entities(level) else {
            return;
        };
        all.iter()
            .filter_map(|entity| backend.entity_position(*entity).map(|pos| (*entity, pos)))
            .filter(|(_, pos)| crate::in_box(*pos, min, max))
            .collect()
    };
    let mut glowing: BTreeSet<[i32; 3]> = BTreeSet::new();
    let mut count = 0;
    for (entity, pos) in entities {
        if !is_villager(host, entity) {
            continue;
        }
        let Some(merchant) = host.merchant(entity) else {
            continue;
        };
        let Some(offers) = merchant.offers(host) else {
            continue;
        };
        let sells = offers.iter().any(|offer| {
            stored_enchantments(&offer.result)
                .is_some_and(|levels| levels.iter().any(|level_id| level_id == &id))
        });
        if !sells {
            continue;
        }
        if let Some(effect) = host.effect_key("minecraft:glowing") {
            if let Some(living) = host.living(entity) {
                let glow = mod_api::ActiveEffect::new(effect, 600, 0, false, false, false);
                let _ = living.add_effect(host, &glow);
            }
        }
        glowing.insert([
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        ]);
        count += 1;
    }
    if count == 0 {
        let _ = player.tell(
            host,
            styled(
                "red",
                format!("No nearby librarians found offering {display} (searched 96-block radius)."),
            ),
        );
        return;
    }
    let Some(key) = player.entity().uuid(host) else {
        return;
    };
    if let Ok(mut guard) = GLOWED.lock() {
        guard.get_or_insert_with(BTreeMap::new).insert(key, glowing);
    }
    let _ = player.tell(
        host,
        styled(
            "green",
            format!("Found {count} librarian(s) offering {display}! Previous glow cleared; new ones glowing for 30s."),
        ),
    );
}

/// `clearPreviousGlow`: take the glow off every villager this player lit before.
fn clear_previous_glow(host: &mut dyn ServerHost, player: PlayerRef) -> usize {
    let Some(key) = player.entity().uuid(host) else {
        return 0;
    };
    let Some(previous) = GLOWED
        .lock()
        .ok()
        .and_then(|mut guard| guard.as_mut().and_then(|map| map.remove(&key)))
    else {
        return 0;
    };
    // Dropped through `/effect clear` on each remembered cell: the server host
    // has no `remove_effect`, and vanilla's own command is that call.
    let mut removed = 0;
    for at in previous {
        if host.commands().run_command(&format!(
                "effect clear @e[type=minecraft:villager,x={},y={},z={},distance=..2] minecraft:glowing",
                at[0], at[1], at[2]
            )) {
            removed += 1;
        }
    }
    removed
}

/// `getSuggestedShortType`: the path up to its first underscore.
fn short_type(path: &str) -> String {
    match path.split_once('_') {
        Some((head, _)) if !head.is_empty() => head.to_owned(),
        _ => path.to_owned(),
    }
}

/// The stored enchantment ids of an enchanted book, as `ItemEnchantments` lists them.
fn stored_enchantments(stack: &mod_api::ItemStack) -> Option<Vec<String>> {
    let components = stack.components()?;
    let patch = Tag::Compound(components.as_nbt().clone());
    let Tag::Compound(levels) = patch.get("minecraft:stored_enchantments")? else {
        return None;
    };
    Some(
        levels
            .keys()
            .map(|key| key.to_string_lossy().to_string())
            .collect(),
    )
}

fn level_of(host: &mut dyn ServerHost, player: PlayerRef) -> Option<LevelRef> {
    let backend = mod_api::backend_of(host)?;
    backend.entity_level(player.entity())
}

fn set_block(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3], state: &str) -> bool {
    let Some(block_state) = host.block_state_id(state) else {
        return false;
    };
    level
        .set_block(
            host,
            at,
            block_state,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false)
}


fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// A one-player selector that resolves to the player standing at `at`, so a
/// console-issued command can name it without a profile lookup.
fn selector_at(at: [f64; 3]) -> String {
    format!(
        "@a[x={},y={},z={},distance=..1,limit=1,sort=nearest]",
        at[0], at[1], at[2]
    )
}

/// The same selector with one more term inside its own brackets.
fn selector_with(at: [f64; 3], term: &str) -> String {
    let base = selector_at(at);
    format!("{},{term}]", base.trim_end_matches(']'))
}

/// The horizontal facing of the player, read from its own saved rotation.
fn player_facing(host: &mut dyn ServerHost, target: &str) -> Option<&'static str> {
    let reply = host
        .commands()
        .run_command_with_output(&format!("data get entity {target} Rotation"));
    if !reply.success {
        return None;
    }
    let line = reply.feedback.join(" ");
    let start = line.find('[')? + 1;
    let rest = &line[start..];
    let end = rest.find([',', ']'])?;
    let yaw: f64 = rest[..end].trim().trim_end_matches('f').parse().ok()?;
    Some(direction_of(yaw))
}

fn direction_of(yaw: f64) -> &'static str {
    let yaw = yaw.rem_euclid(360.0);
    if yaw < 45.0 || yaw >= 315.0 {
        "south"
    } else if yaw < 135.0 {
        "west"
    } else if yaw < 225.0 {
        "north"
    } else {
        "east"
    }
}

fn flip(facing: &str) -> &'static str {
    match facing {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        _ => "east",
    }
}

fn step(facing: &str) -> [i32; 3] {
    match facing {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "east" => [1, 0, 0],
        _ => [-1, 0, 0],
    }
}

fn right_of(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "south" => "west",
        "east" => "south",
        _ => "north",
    }
}

fn left_of(facing: &str) -> &'static str {
    match facing {
        "north" => "west",
        "south" => "east",
        "east" => "north",
        _ => "south",
    }
}

fn yaw_of(facing: &str) -> i32 {
    match facing {
        "south" => 0,
        "west" => 90,
        "north" => 180,
        _ => 270,
    }
}
