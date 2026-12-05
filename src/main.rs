use std::collections::{HashMap, HashSet};
use std::fs;

use nrc_lua::{ContainerInfo, DEFAULT_BLOCK_SIZE, Error, GAME_VERSION, MleOptions};

const GENERAL_HELP: &str = r#"nrc-lua — 《洛克王国：世界》Lua 字节码工具

用法：
  nrc-lua <命令> [参数]

命令：
  encode     标准 Lua 5.4 字节码转换为游戏字节码
  version    输出版本
  help       输出帮助

使用 nrc-lua help <命令> 查看单个命令的用法。
"#;

const ENCODE_HELP: &str = r#"encode <标准字节码> <游戏字节码> [--raw] [--block-size N] [--seed 0x...] [--version N]

将标准 Lua 5.4 字节码编码为游戏字节码。默认输出 MLE 容器；
--raw 输出裸游戏字节码主体。默认块大小为 256，种子随机生成，容器版本为 1。
"#;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(run(&arguments));
}

fn run(arguments: &[String]) -> i32 {
    let Some(command) = arguments.first().map(String::as_str) else {
        print!("{GENERAL_HELP}");
        return 0;
    };

    let rest = &arguments[1..];

    if matches!(command, "help" | "-h" | "--help") {
        if rest.is_empty() {
            print!("{GENERAL_HELP}");
            return 0;
        }

        match command_help(&rest[0]) {
            Some(help) => {
                print!("{help}");
                return 0;
            }
            None => {
                eprintln!("错误：未知命令：{}。", rest[0]);
                return 2;
            }
        }
    }

    if matches!(command, "version" | "-V" | "--version") {
        print_version();
        return 0;
    }

    let result = match command {
        "encode" => encode_command(rest),
        _ => {
            eprintln!("错误：未知命令：{command}。");
            eprintln!();
            print!("{GENERAL_HELP}");
            return 2;
        }
    };

    match result {
        Ok(()) => 0,
        Err(CommandError::Usage(message)) => {
            eprintln!("错误：{message}");
            eprintln!();
            eprintln!("{ENCODE_HELP}");
            2
        }
        Err(CommandError::Runtime(error)) => {
            eprintln!("错误：{error}");
            if std::env::var("NRC_LUA_DEBUG").as_deref() == Ok("1") {
                eprintln!("{error:?}");
            }
            1
        }
    }
}

fn command_help(command: &str) -> Option<&'static str> {
    match command {
        "encode" => Some(ENCODE_HELP),
        _ => None,
    }
}

fn print_version() {
    println!("nrc-lua {}", env!("CARGO_PKG_VERSION"));
    if GAME_VERSION.is_empty() {
        println!("游戏版本：未填写");
    } else {
        println!("游戏版本：{GAME_VERSION}");
    }
}

fn encode_command(arguments: &[String]) -> Result<(), CommandError> {
    let parsed = Arguments::parse(
        arguments,
        &["--block-size", "--seed", "--version"],
        &["--raw"],
    )
    .map_err(CommandError::Usage)?;

    let input = parsed
        .positional(0, "标准字节码")
        .map_err(CommandError::Usage)?;
    let output = parsed
        .positional(1, "游戏字节码")
        .map_err(CommandError::Usage)?;

    let block_size = match parsed
        .usize_option("--block-size")
        .map_err(CommandError::Usage)?
    {
        Some(value) if (1..=usize::from(u16::MAX)).contains(&value) => value,
        Some(_) => {
            return Err(CommandError::Usage(
                "选项 --block-size 必须在 1 到 65535 之间。".to_owned(),
            ));
        }
        None => DEFAULT_BLOCK_SIZE,
    };

    let seed = match parsed.u64_option("--seed").map_err(CommandError::Usage)? {
        Some(value) => value,
        None => random_seed()?,
    };

    let version = parsed
        .u8_option("--version")
        .map_err(CommandError::Usage)?
        .unwrap_or(1);

    let standard = read_file(input)?;

    let (game, info) = if parsed.flag("--raw") {
        let body = nrc_lua::encode_body(&standard)?;
        (body, ContainerInfo::NrcBody)
    } else {
        nrc_lua::encode_mle(
            &standard,
            MleOptions {
                block_size,
                seed,
                version,
            },
        )?
    };

    write_file(output, &game)?;

    println!("容器：{}", info.describe());
    println!(
        "已编码：{input}（{} 字节）→ {output}（{} 字节）。",
        standard.len(),
        game.len()
    );
    Ok(())
}

fn random_seed() -> Result<u64, CommandError> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes)
        .map_err(|error| Error::new(format!("无法生成随机种子：{error}")))?;
    Ok(u64::from_le_bytes(bytes))
}

fn read_file(path: &str) -> Result<Vec<u8>, CommandError> {
    fs::read(path)
        .map_err(|error| CommandError::Runtime(Error::new(format!("无法读取 {path}：{error}"))))
}

fn write_file(path: &str, data: &[u8]) -> Result<(), CommandError> {
    fs::write(path, data)
        .map_err(|error| CommandError::Runtime(Error::new(format!("无法写入 {path}：{error}"))))
}

enum CommandError {
    Usage(String),
    Runtime(Error),
}

impl From<Error> for CommandError {
    fn from(error: Error) -> Self {
        Self::Runtime(error)
    }
}

/// 命令行参数解析结果。选项使用长名称，位置参数按出现顺序保存。
struct Arguments {
    positionals: Vec<String>,
    options: HashMap<String, String>,
    flags: HashSet<String>,
}

impl Arguments {
    fn parse(
        arguments: &[String],
        value_options: &[&str],
        flag_options: &[&str],
    ) -> Result<Self, String> {
        let value_set: HashSet<&str> = value_options.iter().copied().collect();
        let flag_set: HashSet<&str> = flag_options.iter().copied().collect();
        let mut result = Self {
            positionals: Vec::new(),
            options: HashMap::new(),
            flags: HashSet::new(),
        };

        let mut index = 0;
        while index < arguments.len() {
            let argument = &arguments[index];

            if argument == "--" {
                result
                    .positionals
                    .extend_from_slice(&arguments[index + 1..]);
                break;
            }

            if !argument.starts_with("--") {
                result.positionals.push(argument.clone());
                index += 1;
                continue;
            }

            let (name, value) = match argument.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (argument.as_str(), None),
            };

            if flag_set.contains(name) {
                if value.is_some() {
                    return Err(format!("选项 {name} 不接受取值。"));
                }
                if !result.flags.insert(name.to_owned()) {
                    return Err(format!("选项重复：{name}。"));
                }
            } else if value_set.contains(name) {
                let value = match value {
                    Some(value) => value,
                    None => {
                        index += 1;
                        if index >= arguments.len() {
                            return Err(format!("选项 {name} 缺少取值。"));
                        }
                        arguments[index].clone()
                    }
                };

                if result.options.insert(name.to_owned(), value).is_some() {
                    return Err(format!("选项重复：{name}。"));
                }
            } else {
                return Err(format!("未知选项：{name}。"));
            }

            index += 1;
        }

        Ok(result)
    }

    fn positional(&self, index: usize, description: &str) -> Result<&str, String> {
        self.positionals
            .get(index)
            .map(String::as_str)
            .ok_or_else(|| format!("缺少参数：{description}。"))
    }

    fn option(&self, name: &str) -> Option<&str> {
        self.options.get(name).map(String::as_str)
    }

    fn flag(&self, name: &str) -> bool {
        self.flags.contains(name)
    }

    fn usize_option(&self, name: &str) -> Result<Option<usize>, String> {
        let Some(value) = self.option(name) else {
            return Ok(None);
        };

        value
            .parse()
            .map(Some)
            .map_err(|_| format!("选项 {name} 的取值不是整数：{value}。"))
    }

    /// 读取无符号整数选项。支持十进制与 `0x` 前缀的十六进制。
    fn u64_option(&self, name: &str) -> Result<Option<u64>, String> {
        let Some(value) = self.option(name) else {
            return Ok(None);
        };

        let parsed = if let Some(hex) = value
            .strip_prefix("0x")
            .or_else(|| value.strip_prefix("0X"))
        {
            u64::from_str_radix(hex, 16)
        } else {
            value.parse()
        };

        parsed
            .map(Some)
            .map_err(|_| format!("选项 {name} 的取值不是无符号整数：{value}。"))
    }

    fn u8_option(&self, name: &str) -> Result<Option<u8>, String> {
        let Some(value) = self.option(name) else {
            return Ok(None);
        };

        value
            .parse()
            .map(Some)
            .map_err(|_| format!("选项 {name} 的取值不是 0 到 255 之间的整数：{value}。"))
    }
}
