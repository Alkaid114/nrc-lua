use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use nrc_lua::{ContainerInfo, DEFAULT_BLOCK_SIZE, Error, GAME_VERSION, MleOptions};

/// 《洛克王国：世界》Lua 字节码工具
#[derive(Parser)]
#[command(name = "nrc-lua", disable_help_subcommand = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// 标准 Lua 5.4 字节码转换为游戏字节码
    Encode(EncodeArgs),
}

#[derive(Args)]
struct EncodeArgs {
    /// 标准 Lua 5.4 字节码
    input: PathBuf,

    /// 游戏字节码
    output: PathBuf,

    /// 输出裸游戏字节码主体
    #[arg(long)]
    raw: bool,

    /// MLE 块大小
    #[arg(
        long,
        default_value_t = DEFAULT_BLOCK_SIZE as u16,
        value_parser = parse_block_size
    )]
    block_size: u16,

    /// MLE 种子（十进制或 0x 前缀十六进制）
    #[arg(long, value_parser = parse_seed)]
    seed: Option<u64>,

    /// MLE 容器版本
    #[arg(long, default_value_t = 1)]
    version: u8,
}

fn main() -> ExitCode {
    let matches = cli_command().get_matches();
    let cli = match Cli::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(error) => error.exit(),
    };

    let Some(command) = cli.command else {
        let _ = cli_command().print_help();
        println!();
        return ExitCode::SUCCESS;
    };

    let result = match command {
        Command::Encode(args) => encode(args),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("错误：{error}");
            if std::env::var("NRC_LUA_DEBUG").as_deref() == Ok("1") {
                eprintln!("{error:?}");
            }
            ExitCode::FAILURE
        }
    }
}

fn cli_command() -> clap::Command {
    let version: &'static str = Box::leak(version_text().into_boxed_str());
    Cli::command().version(version)
}

fn version_text() -> String {
    if GAME_VERSION.is_empty() {
        format!("{}\n游戏版本：未填写", env!("CARGO_PKG_VERSION"))
    } else {
        format!("{}\n游戏版本：{GAME_VERSION}", env!("CARGO_PKG_VERSION"))
    }
}

fn encode(args: EncodeArgs) -> Result<(), Error> {
    let seed = match args.seed {
        Some(value) => value,
        None => random_seed()?,
    };

    let standard = fs::read(&args.input)
        .map_err(|error| Error::new(format!("无法读取 {}：{error}", args.input.display())))?;

    let (game, info) = if args.raw {
        let body = nrc_lua::encode_body(&standard)?;
        (body, ContainerInfo::NrcBody)
    } else {
        nrc_lua::encode_mle(
            &standard,
            MleOptions {
                block_size: usize::from(args.block_size),
                seed,
                version: args.version,
            },
        )?
    };

    fs::write(&args.output, &game)
        .map_err(|error| Error::new(format!("无法写入 {}：{error}", args.output.display())))?;

    println!("容器：{}", info.describe());
    println!(
        "已编码：{}（{} 字节）→ {}（{} 字节）。",
        args.input.display(),
        standard.len(),
        args.output.display(),
        game.len()
    );
    Ok(())
}

fn random_seed() -> Result<u64, Error> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes)
        .map_err(|error| Error::new(format!("无法生成随机种子：{error}")))?;
    Ok(u64::from_le_bytes(bytes))
}

fn parse_seed(value: &str) -> Result<u64, String> {
    let parsed = if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16)
    } else {
        value.parse()
    };

    parsed.map_err(|_| format!("种子不是无符号整数：{value}。"))
}

fn parse_block_size(value: &str) -> Result<u16, String> {
    let parsed: u16 = value
        .parse()
        .map_err(|_| format!("块大小不是 0 到 65535 之间的整数：{value}。"))?;

    if parsed == 0 {
        return Err("块大小必须大于零。".to_owned());
    }

    Ok(parsed)
}
