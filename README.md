# nrc-lua

《洛克王国：世界》Lua 字节码工具。输入标准 Lua 5.4 字节码，输出游戏使用的 MLE 容器或裸游戏字节码主体。

## 构建

```bash
cargo build --release
```

## 使用

先准备标准 Lua 5.4 字节码。可由 Lua 5.4.7 或更高版本的 `luac` 从源码编译得到。

```bash
nrc-lua encode FadeComponent.std.luac FadeComponent.luac
```

默认输出 MLE 容器，块大小为 256，种子随机生成，容器版本为 1。`--raw` 输出裸游戏字节码主体。其余参数见 `nrc-lua --help`。

将生成的游戏字节码按原虚拟路径放入覆盖 pak。

## 格式

容器与字节码格式见 [docs/nrc-format.md](docs/nrc-format.md)。

## 许可

GPL-3.0-only
