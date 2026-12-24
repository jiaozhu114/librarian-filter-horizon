# Librarian Filter for Horizon

[English](README.md) | 中文

**`librarian-filter`**（*Easy librarian trade mod*，简易图书管理员交易模组）的 Horizon 移植版，原作者 **IGxxD!** — <https://github.com/gulab9762/Librarian-filter> — CC0-1.0，逐行为复刻。

## 它做什么

图书管理员会卖附魔书，但大多数都不是你想要的。这个模组让你在讲台旁边立一块告示牌，写上你想要的附魔；右键点击讲台，就会把那个图书管理员的附魔书交易改写成只卖这一种附魔的书，价格按原模组的最低价。

没有命令，没有存档数据：愿望就写在告示牌上，和原模组一样。

## 怎么用

1. 放一个**讲台**，让一个**图书管理员**认领它作为工作站点。
2. 在讲台的一侧（或上方/下方）放一块**告示牌**。
3. 在告示牌上写附魔——id（`sharpness`）、英文名，或服务器语言下的本地化名称（服务器语言是中文时写 `锋利`）。在空格、连字符、下划线或冒号后面加等级（`sharpness 5`、`sharpness_5`）。
4. 右键点击讲台。图书管理员的附魔书交易就变成该附魔的书，按最低价出售，村民会发光十秒表示确认。

失败时（没有村民、职业不对、这一级已经交易过、没有匹配的附魔）会在聊天栏用红字提示，并播放村民的「不行」音效。

## 匹配与定价，与原模组一致

- 附魔按注册表路径、`minecraft:` id 和本地化名称匹配。本地化名称在运行时通过 `host.translate("enchantment.minecraft.<path>")` 读取——走服务器的语言层，所以中文名需要服务器语言是中文。这个模组不复制任何 Minecraft 数据。
- 价格用原模组自己的 `LOWEST_PRICES_FOR_MAX_LEVEL` 表（按附魔最高等级），否则用 `2 + 3 * level`（在 `minecraft:double_trade_price` 下翻倍，钳制到 1..=64）。
- 交易替换最后两个报价中第一个附魔书报价，否则替换最后一个报价，否则追加——`applyEnchantedBookTrade` 的规则。
- 没有职业的村民会变成图书管理员，和原模组一样。

## 与原模组的差异

| | 原模组（Fabric） | 本移植（Horizon） |
|---|---|---|
| 村民的高兴/生气粒子 | `HAPPY_VILLAGER` / `ANGRY_VILLAGER` | 不发送：Horizon 服务器 API 没有公开的粒子键 |
| `/reroll` 命令族 | `/reroll` help、`setup`、`query`、`list`、`page`、`clear`、`find` | 未移植；告示牌 + 右键流程（原模组的主要路径）是唯一入口 |
| 附魔名称来源 | `Enchantment.description()`（客户端语言） | `host.translate("enchantment.minecraft.<path>")`（服务器语言） |
| 去空白后的查询 | `pathClean.contains("")` 对非 ASCII 查询匹配一切 | 已加保护：去空白后为空的查询不匹配 |

## 构建

```sh
cargo horizon-mod build --wasm
cargo horizon-mod check target/horizon-mod/librarian_filter.hmod
```

SDK 固定在 `Cargo.toml` 的 `[package.metadata.horizon] sdk` 里，由 `cargo horizon-mod` 拉取到 `.horizon/sdk/`。

## 致谢

- **IGxxD!** — 原模组 `librarian-filter`（*Easy librarian trade mod*），仓库所有者 `gulab9762`：<https://github.com/gulab9762/Librarian-filter>。原模组以 **CC0-1.0**（公有领域）发布；本移植用 Rust 复现其行为并在此署名。
- Horizon 项目 — 本模组所针对的模组 API。

## 许可

本移植为 **CC0-1.0**，与原模组一致。见 `LICENSE`。
