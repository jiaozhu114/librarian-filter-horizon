# Librarian Filter for Horizon

English | [中文](README.zh.md)

A Horizon port of the Fabric mod **`librarian-filter`** (*Easy librarian trade mod*)
by **IGxxD!** — <https://github.com/gulab9762/Librarian-filter> — CC0-1.0,
behaviour for behaviour.

## What it does

A librarian sells enchanted books, and most of them are not the one you want.
This mod lets a sign next to a lectern name the enchantment you are after;
right-clicking the lectern rewrites that librarian's book trade into one selling
exactly that enchantment, at the original's lowest price.

No commands, no saved data: the wish lives on the sign, as in the original.

## How to use it

1. Put a **lectern** down and make a **librarian** claim it as its job site.
2. Place a **sign** on one of the lectern's sides (or above/below it).
3. Write the enchantment on the sign — the id (`sharpness`), the English name,
   or the localised name in the server's language (`锋利` when the server
   language is Chinese). Add a level after a space, dash, underscore or colon
   (`sharpness 5`, `sharpness_5`).
4. Right-click the lectern. The librarian's book trade becomes a book of that
   enchantment at the lowest price, and the villager glows for ten seconds to
   confirm it.

Failures (no villager, wrong profession, already traded at this level, no
matching enchantment) are said in red chat and sound the villager's "no".

## Matching and pricing, as the original

- The enchantment is matched against the registry path, the `minecraft:` id and
  the localised name. The localised name is read at run time with
  `host.translate("enchantment.minecraft.<path>")` — the server's language layer,
  so Chinese names need a Chinese server language. Nothing from Minecraft's data
  is copied into this mod.
- The price is the original's own `LOWEST_PRICES_FOR_MAX_LEVEL` table at the
  enchantment's maximum level, and `2 + 3 * level` (doubled inside
  `minecraft:double_trade_price`, clamped to 1..=64) otherwise.
- The trade replaces the first enchanted-book offer among the last two, else the
  last offer, else appends — `applyEnchantedBookTrade`'s rule.
- A villager with no profession becomes a librarian, as the original does.

## Differences from the original

| | Original (Fabric) | This port (Horizon) |
|---|---|---|
| Happy/angry villager particles | `HAPPY_VILLAGER` / `ANGRY_VILLAGER` | not sent: the Horizon server API has no public particle key |
| `/reroll` command family | `/reroll` help, `setup`, `query`, `list`, `page`, `clear`, `find` | not ported; the sign + right-click workflow (the original's main path) is the only entry point |
| Enchantment name source | `Enchantment.description()` (client language) | `host.translate("enchantment.minecraft.<path>")` (server language) |
| Blank-stripped query | `pathClean.contains("")` matches everything for a non-ASCII query | guarded: an empty stripped query does not match |

## Building

```sh
cargo horizon-mod build --wasm
cargo horizon-mod check target/horizon-mod/librarian_filter.hmod
```

The SDK is pinned in `Cargo.toml`'s `[package.metadata.horizon] sdk` and is
fetched into `.horizon/sdk/` by `cargo horizon-mod`.

## Credits

- **IGxxD!** — the original `librarian-filter` (*Easy librarian trade mod*),
  repository owner `gulab9762`: <https://github.com/gulab9762/Librarian-filter>.
  The original is released under **CC0-1.0** (public domain); this port
  reproduces its behaviour in Rust and credits it here.
- The Horizon project — the mod API this is written against.

## Licence

This port is **CC0-1.0**, matching the original. See `LICENSE`.
