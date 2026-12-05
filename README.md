# nrc-lua

《洛克王国：世界》Lua 字节码工具。输入标准 Lua 5.4 字节码，输出游戏使用的 MLE 容器或裸游戏字节码主体。

## 构建

Rust 环境由 [rust-overlay](https://github.com/oxalica/rust-overlay) 提供。

```bash
nix develop
cargo build --release
```

也可以直接构建：

```bash
nix build .#default
./result/bin/nrc-lua version
```

不在 Nix 环境中时，需要自备最新稳定版 Rust；所需工具链版本由 flake 固定。

## 使用

先准备标准 Lua 5.4 字节码。可由 Lua 5.4.7 或更高版本的 `luac` 从源码编译得到。

```bash
nrc-lua encode FadeComponent.std.luac FadeComponent.luac
```

默认输出 MLE 容器。输出裸游戏字节码主体：

```bash
nrc-lua encode FadeComponent.std.luac FadeComponent.luac --raw
```

将生成的游戏字节码按原虚拟路径放入覆盖 pak。

## 命令

| 命令 | 作用 |
| --- | --- |
| `encode` | 标准 Lua 5.4 字节码转换为游戏字节码 |
| `version` | 输出版本与对应的游戏版本 |
| `help` | 输出帮助 |

### encode

```bash
nrc-lua encode <标准字节码> <游戏字节码> [--raw] [--block-size N] [--seed 0x...] [--version N]
```

默认输出 MLE 容器，块大小为 256，种子随机生成，容器版本为 1。`--raw` 输出裸游戏字节码主体，此时块大小、种子与容器版本不参与输出。

### version

```bash
nrc-lua version
```

对应的游戏版本由 `src/lib.rs` 中的 `GAME_VERSION` 常量指定，目前留空，显示为“未填写”。

## 格式

容器与字节码格式见 [docs/nrc-format.md](docs/nrc-format.md)。

## 许可

GPL-3.0-only
