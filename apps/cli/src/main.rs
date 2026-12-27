//! `pluton`: los mismos casos de uso que la app de escritorio, en la terminal.

use std::io::{self, Write};

use anyhow::Context;
use clap::Parser;
use pluton_adapters::BuildInfo;
use pluton_application::GetAppInfo;
use pluton_contract::AppInfoDto;

/// Plutón Control en la terminal.
#[derive(Parser)]
#[command(name = "pluton", version)]
struct Cli {
    /// Salida en JSON.
    #[arg(long)]
    json: bool,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let info = AppInfoDto::from(GetAppInfo::new(BuildInfo).execute());
    write_info(&mut io::stdout().lock(), &info, cli.json).context("no se pudo escribir la salida")
}

fn write_info(out: &mut impl Write, info: &AppInfoDto, json: bool) -> anyhow::Result<()> {
    if json {
        serde_json::to_writer(&mut *out, info)?;
        writeln!(out)?;
    } else {
        writeln!(out, "{} {}", info.name, info.version)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::write_info;
    use pluton_contract::AppInfoDto;

    fn render(json: bool) -> String {
        let info = AppInfoDto {
            name: "name".to_owned(),
            version: "1.2.3".to_owned(),
        };
        let mut out = Vec::new();
        write_info(&mut out, &info, json).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn writes_text_by_default() {
        assert_eq!(render(false), "name 1.2.3\n");
    }

    #[test]
    fn writes_json_when_asked() {
        assert_eq!(render(true), "{\"name\":\"name\",\"version\":\"1.2.3\"}\n");
    }
}
