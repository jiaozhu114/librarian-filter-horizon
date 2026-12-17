//! Librarian Filter for Horizon — a port of the Fabric mod `librarian-filter`
//! (*Easy librarian trade mod*) by IGxxD! (github.com/gulab9762/Librarian-filter).
//!
//! The original is CC0-1.0 (public domain); this port credits it and carries the
//! same licence. Behaviour follows the published jar one function at a time; see
//! `core.rs` for the price table, the level parser and the match ranking.

mod commands;
mod core;

use core::{lowest_price, match_priority, offer_slot, split_query_and_level};
use mod_api::{
    backend_of, Flow, Hand, Hooks, HostSide, LevelRef, MerchantRef, ServerHost, Tag, Text,
};
use std::sync::OnceLock;

/// `ParticleTypes.HAPPY_VILLAGER` and `ParticleTypes.ANGRY_VILLAGER`, requested
/// once at registration and used where the original calls `sendParticles`.
static HAPPY_VILLAGER: OnceLock<mod_api::ParticleKey> = OnceLock::new();
static ANGRY_VILLAGER: OnceLock<mod_api::ParticleKey> = OnceLock::new();

#[derive(Default)]
pub struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut mod_api::RegisterCommandsEvent<'_>) {
        commands::register(event);
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::RunModCommandEvent<'_>,
    ) -> Flow {
        if commands::run(host, event.source, event.command) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        let _ = HAPPY_VILLAGER.set(r.particle_key("minecraft:happy_villager"));
        let _ = ANGRY_VILLAGER.set(r.particle_key("minecraft:angry_villager"));
    }

    /// `UseBlockCallback` in the original: a right click on a lectern whose
    /// attached sign names an enchantment rewrites the villager's book trade.
    fn right_click_block(
        &self,
        host: HostSide<'_>,
        event: &mut mod_api::RightClickBlockEvent<'_>,
    ) -> Flow {
        if event.click.hand != Hand::Main {
            return Flow::Continue;
        }
        let clicked = event.click.pos;
        if let HostSide::Client(client) = host {
            // The original answers SUCCESS on the client too, so the client
            // predicts no lectern screen when a sign names an enchantment.
            let Some(player) = client.player(event.click.player) else {
                return Flow::Continue;
            };
            let Some(backend) = backend_of(client) else {
                return Flow::Continue;
            };
            let Some(level) = backend.entity_level(player.entity()) else {
                return Flow::Continue;
            };
            return if find_sign(client, level, clicked)
                .is_some_and(|sign| !sign_lines(client, level, sign).is_empty())
            {
                *event.cancellation_result = mod_api::InteractionResult::Success;
                Flow::Cancel
            } else {
                Flow::Continue
            };
        }
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let Some(player) = host.player(event.click.player) else {
            return Flow::Continue;
        };
        let Some(backend) = backend_of(host) else {
            return Flow::Continue;
        };
        let Some(level) = backend.entity_level(player.entity()) else {
            return Flow::Continue;
        };
        let pos = event.click.pos;

        let Some(sign_pos) = find_sign(host, level, pos) else {
            return Flow::Continue;
        };
        let lines = sign_lines(host, level, sign_pos);
        if lines.is_empty() {
            return Flow::Continue;
        }
        let Some((villager_entity, villager)) = find_assigned_villager(host, level, pos) else {
            send_failure(host, player, level, None, pos, "No villager found with this lectern as their job station.");
            *event.cancellation_result = mod_api::InteractionResult::Success;
        return Flow::Cancel;
        };

        let profession = villager.profession(host).unwrap_or_default();
        if profession == "minecraft:none" {
            villager.set_profession(host, "minecraft:librarian");
        }
        let profession = villager.profession(host).unwrap_or_default();
        if profession != "minecraft:librarian" {
            send_failure(
                host,
                player,
                level,
                Some(villager_entity),
                pos,
                "Workstation must belong to a Librarian.",
            );
            *event.cancellation_result = mod_api::InteractionResult::Success;
        return Flow::Cancel;
        }
        if has_traded_for_current_level(host, villager) {
            send_failure(
                host,
                player,
                level,
                Some(villager_entity),
                pos,
                "Villager has already been traded with at their current level.",
            );
            *event.cancellation_result = mod_api::InteractionResult::Success;
        return Flow::Cancel;
        }

        let Some((enchantment, resolved_level, datapack_max_level)) =
            find_matching_enchantment(host, level, &lines)
        else {
            let summary = lines.join(", ");
            send_failure(
                host,
                player,
                level,
                Some(villager_entity),
                pos,
                &format!("No matching enchantment found for: {summary}"),
            );
            *event.cancellation_result = mod_api::InteractionResult::Success;
        return Flow::Cancel;
        };
        // Neither the sign nor the datapack names a level: ask for one rather
        // than guess an enchantment's maximum.
        let Some(enchantment_level) = resolved_level else {
            send_failure(
                host,
                player,
                level,
                Some(villager_entity),
                pos,
                "Cannot determine this enchantment's maximum level; write the level on the sign (for example: sharpness 5).",
            );
            *event.cancellation_result = mod_api::InteractionResult::Success;
        return Flow::Cancel;
        };
        let max_level = datapack_max_level.unwrap_or(0);

        if !apply_enchanted_book_trade(host, villager, &enchantment, enchantment_level, max_level) {
            send_failure(
                host,
                player,
                level,
                Some(villager_entity),
                pos,
                "Failed to update villager trades.",
            );
            *event.cancellation_result = mod_api::InteractionResult::Success;
        return Flow::Cancel;
        }
        let path = enchantment
            .rsplit_once(':')
            .map(|(_, path)| path)
            .unwrap_or(&enchantment);
        let name = host
            .translate(&format!("enchantment.minecraft.{path}"))
            .unwrap_or_else(|| path.to_owned());
        let price = lowest_price(
            path,
            max_level,
            enchantment_level,
            double_trade_price(host, &enchantment),
        );
        send_success(host, player, level, villager_entity, &name, enchantment_level, price);
        Flow::Cancel
    }
}

/// `LibrarianCore.sendSuccess`: the villager's yes sound, 200 ticks of glowing,
/// and the green chat line. The original's happy-villager particles have no
/// server-side key in this API, so they are not sent.
fn send_success(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    level: LevelRef,
    entity: mod_api::EntityRef,
    name: &str,
    enchantment_level: u32,
    price: i32,
) {
    // `sendSuccess` in order: the happy particles, the yes sound, the glow,
    // then the green line.
    if let Some(at) = entity_position(host, entity) {
        let at = [at[0], at[1] + 1.0, at[2]];
        spawn_particles(host, level, HAPPY_VILLAGER.get().copied(), at, [0.5; 3], 15);
        let _ = level.play_sound(
            host,
            "minecraft:entity.villager.yes",
            at,
            mod_api::SoundSource::Neutral,
            1.0,
            1.0,
        );
    }
    if let Some(effect) = host.effect_key("minecraft:glowing") {
        let glow = mod_api::ActiveEffect::new(effect, 200, 0, false, false, false);
        if let Some(living) = host.living(entity) {
            let _ = living.add_effect(host, &glow);
        }
    }
    let _ = player.tell(
        host,
        Text::literal(format!(
            "[Librarian Filter] Updated trade to: {name} {enchantment_level} ({price} Emeralds - Lowest Price)"
        ))
        .with_style(green_style()),
    );
}

fn send_failure(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    level: LevelRef,
    entity: Option<mod_api::EntityRef>,
    pos: [i32; 3],
    reason: &str,
) {
    // `sendFailure`: around the villager when one was found, else the fallback
    // position, each with its own count and spread.
    let villager_at = entity
        .and_then(|entity| entity_position(host, entity))
        .map(|at| [at[0], at[1] + 1.0, at[2]]);
    let (at, spread, count) = match villager_at {
        Some(at) => (at, [0.4; 3], 8),
        None => (
            [
                pos[0] as f64 + 0.5,
                pos[1] as f64 + 1.0,
                pos[2] as f64 + 0.5,
            ],
            [0.3; 3],
            5,
        ),
    };
    spawn_particles(host, level, ANGRY_VILLAGER.get().copied(), at, spread, count);
    let _ = level.play_sound(
        host,
        "minecraft:entity.villager.no",
        at,
        mod_api::SoundSource::Neutral,
        1.0,
        1.0,
    );
    let _ = player.tell(
        host,
        Text::literal(format!("[Librarian Filter] {reason}")).with_style(red_style()),
    );
}

/// `ServerLevel.sendParticles`: `count` particles around `at`, every offset a
/// Gaussian times `spread`, `speed` scaling their motion.
fn spawn_particles(
    host: &mut dyn ServerHost,
    level: LevelRef,
    key: Option<mod_api::ParticleKey>,
    at: [f64; 3],
    spread: [f64; 3],
    count: i32,
) {
    let Some(key) = key else {
        return;
    };
    let options = mod_api::ParticleOptions::simple(key);
    let _ = level.send_particles(host, &options, None, at, spread, 0.02, count);
}

pub(crate) fn styled(color: &str, text: impl Into<String>) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(color.to_owned());
    Text::literal(text).with_style(style)
}

fn green_style() -> mod_api::text::TextStyle {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some("green".to_owned());
    style
}

fn red_style() -> mod_api::text::TextStyle {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some("red".to_owned());
    style
}

/// An entity's feet position, when the host answers.
pub(crate) fn entity_position(host: &dyn mod_api::Host, entity: mod_api::EntityRef) -> Option<[f64; 3]> {
    backend_of(host)?.entity_position(entity)
}

/// `LibrarianCore.findAttachedSign`: the lectern's own block entity must be
/// there and a sign around it. A sign with text wins over an empty one, as the
/// original prefers one whose lines are not all blank.
fn find_sign(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    // Read each cell's block state instead of listing block entities: the
    // server-side entity listing does not always carry a wall sign next to the
    // lectern, while the state read does.
    let name_at = |at: [i32; 3]| -> Option<String> {
        level
            .block_state(host, at)
            .and_then(|state| host.block_state_string(state))
            .map(|text| {
                text.split('[')
                    .next()
                    .unwrap_or(&text)
                    .to_owned()
            })
    };
    if name_at(pos).as_deref() != Some("minecraft:lectern") {
        return None;
    }
    let is_sign = |id: &str| {
        id == "minecraft:sign" || id == "minecraft:hanging_sign" || id.ends_with("_sign")
    };
    let mut fallback = None;
    for dir in facing_dirs(host, level, pos) {
        let candidate = [pos[0] + dir[0], pos[1] + dir[1], pos[2] + dir[2]];
        let Some(name) = name_at(candidate) else {
            continue;
        };
        if !is_sign(&name) {
            continue;
        }
        if fallback.is_none() {
            fallback = Some(candidate);
        }
        if !sign_lines(host, level, candidate).is_empty() {
            return Some(candidate);
        }
    }
    fallback
}

/// The cells `LibrarianCore.findAttachedSign` visits, in its order: the way the
/// lectern faces, its opposite, the clockwise and counter-clockwise sides, then
/// above and below.
fn facing_dirs(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let mut dirs = Vec::new();
    if let Some(state) = level.block_state(host, pos) {
        if let Some(text) = host.block_state_string(state) {
            let facing = text
                .split("facing=")
                .nth(1)
                .and_then(|rest| rest.split(|c| c == ',' || c == ']').next());
            if let Some(dir) = facing.and_then(facing_offset) {
                dirs.push(dir);
                dirs.push([-dir[0], -dir[1], -dir[2]]);
                dirs.push(clockwise(dir));
                dirs.push(clockwise([-dir[0], -dir[1], -dir[2]]));
            }
        }
    }
    dirs.push([0, 1, 0]);
    dirs.push([0, -1, 0]);
    // A lectern with no readable `facing` still gets every neighbour, so the
    // search never comes up empty on a server that cannot describe the state.
    for dir in [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]] {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

fn facing_offset(facing: &str) -> Option<[i32; 3]> {
    Some(match facing {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "east" => [1, 0, 0],
        "west" => [-1, 0, 0],
        _ => return None,
    })
}

/// The horizontal direction one step clockwise seen from above.
fn clockwise(dir: [i32; 3]) -> [i32; 3] {
    match dir {
        [0, _, -1] => [1, 0, 0],
        [1, _, 0] => [0, 0, 1],
        [0, _, 1] => [-1, 0, 0],
        [-1, _, 0] => [0, 0, -1],
        _ => dir,
    }
}

/// `LibrarianCore.getSignLines`: the front text's non-empty lines, else the back's.
fn sign_lines(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3]) -> Vec<String> {
    let Some(data) = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(host))
    else {
        return Vec::new();
    };
    let root = Tag::Compound(data);
    for key in ["front_text", "back_text"] {
        let Some(Tag::Compound(text)) = root.get(key) else {
            continue;
        };
        let text_tag = Tag::Compound(text.clone());
        let Some(Tag::List(messages)) = text_tag.get("messages") else {
            continue;
        };
        let lines: Vec<String> = messages
            .iter()
            .filter_map(|message| match message {
                Tag::String(line) => {
                    let line = line.to_string_lossy().trim().to_owned();
                    (!line.is_empty()).then_some(line)
                }
                _ => None,
            })
            .collect();
        if !lines.is_empty() {
            return lines;
        }
    }
    Vec::new()
}

/// `LibrarianCore.findAssignedVillager`: the villager whose job site is this
/// lectern; else the only villager within 16 blocks; else the closest one.
fn find_assigned_villager(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<(mod_api::EntityRef, MerchantRef)> {
    // `AABB(lecternPos).inflate(16.0)` is [pos - 16, pos + 17].
    let min = [pos[0] as f64 - 16.0, pos[1] as f64 - 16.0, pos[2] as f64 - 16.0];
    let max = [pos[0] as f64 + 17.0, pos[1] as f64 + 17.0, pos[2] as f64 + 17.0];
    let near: Vec<(mod_api::EntityRef, [f64; 3])> = {
        let backend = backend_of(host)?;
        let entities = backend.level_all_entities(level)?;
        entities
            .iter()
            .filter_map(|entity| backend.entity_position(*entity).map(|at| (*entity, at)))
            .filter(|(_, at)| in_box(*at, min, max))
            .collect()
    };
    let mut candidates: Vec<(f64, bool, mod_api::EntityRef, MerchantRef)> = Vec::new();
    for (entity, at) in near {
        let Some(merchant) = host.merchant(entity) else {
            continue;
        };
        // A wandering trader is a merchant too, so keep only villagers, whose
        // saved data carries `VillagerData`; the original asks for Villager.class.
        if !is_villager(host, entity) {
            continue;
        }
        if let Some(living) = host.living(entity) {
            if living.alive(host) != Some(true) {
                continue;
            }
        }
        let dx = at[0] - pos[0] as f64 - 0.5;
        let dy = at[1] - pos[1] as f64 - 0.5;
        let dz = at[2] - pos[2] as f64 - 0.5;
        let assigned = job_site_of(host, entity) == Some(pos);
        candidates.push((dx * dx + dy * dy + dz * dz, assigned, entity, merchant));
    }
    // The original's order: their job site is this lectern; else the only
    // villager in range; else the closest one within 4 blocks (its
    // `distanceToSqr(...) <= 16.0`).
    if let Some((_, _, entity, merchant)) = candidates.iter().find(|(_, assigned, _, _)| *assigned) {
        return Some((*entity, *merchant));
    }
    if candidates.len() == 1 {
        return candidates
            .first()
            .map(|(_, _, entity, merchant)| (*entity, *merchant));
    }
    candidates
        .iter()
        .filter(|(distance, _, _, _)| *distance <= 16.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, _, entity, merchant)| (*entity, *merchant))
}

/// The lectern a villager's brain remembers as its job site
/// (`MemoryModuleType.JOB_SITE`), as the original reads it.
fn job_site_of(host: &mut dyn ServerHost, entity: mod_api::EntityRef) -> Option<[i32; 3]> {
    let data = entity.nbt(host)?;
    let root = Tag::Compound(data);
    let Some(Tag::Compound(brain)) = root.get("Brain") else {
        return None;
    };
    let brain = Tag::Compound(brain.clone());
    let Some(Tag::Compound(memories)) = brain.get("memories") else {
        return None;
    };
    let memories = Tag::Compound(memories.clone());
    let Some(Tag::Compound(job)) = memories.get("minecraft:job_site") else {
        return None;
    };
    let job = Tag::Compound(job.clone());
    let Some(Tag::Compound(value)) = job.get("value") else {
        return None;
    };
    let value = Tag::Compound(value.clone());
    let Some(Tag::IntArray(at)) = value.get("pos") else {
        return None;
    };
    (at.len() == 3).then(|| [at[0], at[1], at[2]])
}

/// Whether `at` lies inside the inclusive bounds.
pub(crate) fn in_box(at: [f64; 3], min: [f64; 3], max: [f64; 3]) -> bool {
    at[0] >= min[0]
        && at[0] <= max[0]
        && at[1] >= min[1]
        && at[1] <= max[1]
        && at[2] >= min[2]
        && at[2] <= max[2]
}

/// Whether the entity's saved data is a villager's (`Villager.class`).
pub(crate) fn is_villager(host: &mut dyn ServerHost, entity: mod_api::EntityRef) -> bool {
    let Some(data) = entity.nbt(host) else {
        return false;
    };
    let root = Tag::Compound(data);
    root.get("VillagerData").is_some()
}

/// `LibrarianCore.hasTradedForCurrentLevel`: any offer used at least once.
fn has_traded_for_current_level(host: &dyn mod_api::Host, villager: MerchantRef) -> bool {
    villager
        .offers(host)
        .is_some_and(|offers| offers.iter().any(|offer| offer.uses > 0))
}

/// `LibrarianCore.findMatchingEnchantment`: the first sign line that names an
/// enchantment, with the level the line asks for (else the maximum).
pub(crate) fn find_matching_enchantment(
    host: &dyn ServerHost,
    level: LevelRef,
    lines: &[String],
) -> Option<(String, Option<u32>, Option<u32>)> {
    let names = enchantment_names(host, level);
    for line in lines {
        let (query, requested) = split_query_and_level(line);
        if query.is_empty() {
            continue;
        }
        let mut best: Option<(u8, usize, String, Option<u32>, Option<u32>)> = None;
        for (id, max_level, display) in &names {
            let path = id.rsplit(':').next().unwrap_or(id);
            let desc = display.as_deref().unwrap_or("");
            let Some(priority) = match_priority(&query, path, desc) else {
                continue;
            };
            // `requestedLevel in [min, max] ? requested : max`: the max clamps a
            // written level only when the datapack answered. Without either, the
            // level stays unknown and the caller asks for one.
            let level = match requested {
                Some(level) if level >= 1 => Some(match max_level {
                    Some(max) => (level as u32).min(*max),
                    None => level as u32,
                }),
                _ => *max_level,
            };
            let candidate = (priority, path.len(), id.clone(), level, *max_level);
            let better = best.as_ref().is_none_or(|current| {
                candidate.0 < current.0
                    || (candidate.0 == current.0 && candidate.1 < current.1)
            });
            if better {
                best = Some(candidate);
            }
        }
        if let Some((_, _, id, level, max_level)) = best {
            return Some((id, level, max_level));
        }
    }
    None
}

/// Every enchantment id with its maximum level (read from the datapack, `None`
/// when that read does not answer) and its localised name (read from the
/// server's language layer, `None` when the key has no text). Nothing from the
/// game's data is baked into this mod: it is read from the player's own files.
pub(crate) fn enchantment_names(
    host: &dyn ServerHost,
    level: LevelRef,
) -> Vec<(String, Option<u32>, Option<String>)> {
    let Some(entries) = host.registry_entries("minecraft:enchantment") else {
        return Vec::new();
    };
    entries
        .into_iter()
        .map(|id| {
            let name = id.to_string();
            let path = name.rsplit(':').next().unwrap_or(&name);
            let max_level = enchantment_max_level(host, level, &name);
            let display = host.translate(&format!("enchantment.minecraft.{path}"));
            (name, max_level, display)
        })
        .collect()
}

/// `Enchantment.getMaxLevel()` from the datapack registry, `None` when the read
/// does not answer.
fn enchantment_max_level(host: &dyn ServerHost, level: LevelRef, id: &str) -> Option<u32> {
    level
        .datapack_handle(host, "minecraft:enchantment", id)
        .ok()
        .and_then(|handle| level.datapack_read(host, &handle).ok())
        .and_then(|values| {
            values.into_iter().find_map(|(name, value)| {
                if name != "max_level" {
                    return None;
                }
                match value {
                    mod_api::DatapackValue::Int(level) if level > 0 => Some(level as u32),
                    _ => None,
                }
            })
        })
}

/// `LibrarianCore.applyEnchantedBookTrade`: replace the first enchanted book
/// among the last two offers (else the last offer, else append) with a book of
/// `enchantment` at `level`, paid in emeralds at the lowest price plus one book.
fn apply_enchanted_book_trade(
    host: &mut dyn ServerHost,
    villager: MerchantRef,
    enchantment: &str,
    level: u32,
    max_level: u32,
) -> bool {
    let offers = villager.offers(host).unwrap_or_default();
    let is_book: Vec<bool> = offers
        .iter()
        .map(|offer| {
            find_item(host, "minecraft:enchanted_book") == Some(offer.result.item())
        })
        .collect();
    let slot = offer_slot(&is_book);

    let Some(emerald) = find_item(host, "minecraft:emerald") else {
        return false;
    };
    let Some(book) = find_item(host, "minecraft:book") else {
        return false;
    };
    let Some(book_result) = find_item(host, "minecraft:enchanted_book") else {
        return false;
    };
    let Some(mut result) = mod_api::ItemStack::new(book_result, 1) else {
        return false;
    };
    let stored = Tag::compound([(enchantment, Tag::Int(level as i32))]);
    let components = Tag::compound([("minecraft:stored_enchantments", stored)]);
    let Tag::Compound(components) = components else {
        return false;
    };
    if result.set_components(components).is_err() {
        return false;
    }

    let Some(cost_b) = mod_api::ItemStack::new(book, 1) else {
        return false;
    };
    let price = lowest_price(
        enchantment.rsplit(':').next().unwrap_or(enchantment),
        max_level,
        level,
        double_trade_price(host, enchantment),
    ) as u32;
    let Some(cost_a) = mod_api::ItemStack::new(emerald, price.max(1)) else {
        return false;
    };
    let offer = mod_api::MerchantOffer::new(
        mod_api::ItemCost::new(cost_a),
        Some(mod_api::ItemCost::new(cost_b)),
        result,
        12,
        1,
        0.05,
    );
    match slot {
        Some(index) => villager
            .set_offer(host, index as u32, offer)
            .unwrap_or(false),
        None => villager.add_offer(host, offer).unwrap_or(false),
    }
}

/// `LibrarianCore.getLowestPrice`'s `holder.is(EnchantmentTags.DOUBLE_TRADE_PRICE)`
/// arm: treasure enchantments cost twice as much below their maximum level.
fn double_trade_price(host: &dyn mod_api::Host, id: &str) -> bool {
    let Some(entry) = host.registry_entry("minecraft:enchantment", id) else {
        return false;
    };
    host.registry_entry_in_tag(&entry, "minecraft:double_trade_price")
        .unwrap_or(false)
}

/// The item key `id` names, from the startup registry.
fn find_item(host: &dyn mod_api::Host, id: &str) -> Option<mod_api::ItemKey> {
    host.item_key(&mod_api::Identifier::parse_namespaced(id)?)
}
