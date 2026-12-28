//! Las familias instaladas, según fontconfig.

use std::collections::BTreeSet;
use std::process::{Command, Stdio};

use pluton_domain::preferences::is_font_name;

/// Más de las que nadie va a recorrer en una lista.
const MAX_FAMILIES: usize = 2000;
/// `FC_MONO` y `FC_CHARCELL`.
const MONOSPACE: [&str; 2] = ["100", "110"];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FontFamilies {
    pub all: Vec<String>,
    pub monospace: Vec<String>,
}

fn parse(listing: &str) -> FontFamilies {
    let mut all = BTreeSet::new();
    let mut monospace = BTreeSet::new();
    for line in listing.lines() {
        let (name, spacing) = line.split_once('\t').unwrap_or((line, ""));
        if !is_font_name(name) {
            continue;
        }
        all.insert(name);
        if MONOSPACE.contains(&spacing) {
            monospace.insert(name);
        }
    }
    let owned = |set: BTreeSet<&str>| {
        set.into_iter()
            .take(MAX_FAMILIES)
            .map(str::to_owned)
            .collect()
    };
    FontFamilies {
        all: owned(all),
        monospace: owned(monospace),
    }
}

/// Vacío si no hay `fc-list`. Bloquea: se llama desde un hilo que pueda esperar.
#[must_use]
pub fn installed_fonts() -> FontFamilies {
    let listed = Command::new("fc-list")
        .arg("--format=%{family[0]}\t%{spacing}\n")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match listed {
        Ok(output) if output.status.success() => parse(&String::from_utf8_lossy(&output.stdout)),
        _ => FontFamilies::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn lists_each_family_once_and_marks_the_monospace_ones() {
        let found = parse("Example Sans\t\nExample Mono\t100\nExample Sans\t\nbad\"name\t\n\t\n");

        assert_eq!(found.all, ["Example Mono", "Example Sans"]);
        assert_eq!(found.monospace, ["Example Mono"]);
    }
}
