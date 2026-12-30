//! Lo que la persona apunta y elige para el auditor, el calendario y la limpieza. Junto a lo demás decidido: no es
//! caché ni configuración. **Nunca lleva el valor de una clave** (el caso de uso rechaza lo que lo parezca).

#![expect(
    clippy::unused_async_trait_impl,
    reason = "los puertos son asíncronos y estos archivos pequeños se leen al momento"
)]

use std::collections::BTreeSet;

use pluton_application::Context;
use pluton_application::ports::{DataError, ExpirationStore, Planning, PlanningStore};
use pluton_domain::archive::{DEFAULT_MONTHS, MONTH_CHOICES};
use pluton_domain::audit::{AuditRule, RuleLevel, RuleSettings};
use pluton_domain::expiry::{Date, Expiration};
use pluton_domain::id::RepoId;
use serde::{Deserialize, Serialize};

use super::LocalState;

const PLANNING: &str = "planning.json";
const EXPIRATIONS: &str = "expirations.json";

#[derive(Serialize, Deserialize, Default)]
struct PlanningFile {
    #[serde(default)]
    rules: Vec<(String, String)>,
    #[serde(default)]
    kept: Vec<u64>,
    #[serde(default)]
    months: u16,
}

#[derive(Serialize, Deserialize, Default)]
struct ExpirationsFile {
    #[serde(default)]
    entries: Vec<Record>,
}

#[derive(Serialize, Deserialize)]
struct Record {
    id: u32,
    name: String,
    date: String,
    #[serde(default)]
    purpose: String,
    #[serde(default)]
    renew_at: String,
    notice_days: u16,
}

fn level_code(level: RuleLevel) -> &'static str {
    match level {
        RuleLevel::Important => "important",
        RuleLevel::Recommended => "recommended",
        RuleLevel::Off => "off",
    }
}

fn planning_of(file: PlanningFile) -> Planning {
    let mut rules = RuleSettings::default();
    for (rule, level) in &file.rules {
        let level = [RuleLevel::Important, RuleLevel::Recommended, RuleLevel::Off]
            .into_iter()
            .find(|&each| level_code(each) == level);
        if let (Some(rule), Some(level)) = (AuditRule::from_key(rule), level) {
            rules.set(rule, level);
        }
    }
    Planning {
        rules,
        kept: file.kept.into_iter().map(RepoId).collect::<BTreeSet<_>>(),
        months: if MONTH_CHOICES.contains(&file.months) {
            file.months
        } else {
            DEFAULT_MONTHS
        },
    }
}

fn planning_file(planning: &Planning) -> PlanningFile {
    PlanningFile {
        rules: planning
            .rules
            .0
            .iter()
            .map(|(rule, &level)| (rule.key().to_owned(), level_code(level).to_owned()))
            .collect(),
        kept: planning.kept.iter().map(|repo| repo.0).collect(),
        months: planning.months,
    }
}

fn entries_of(file: ExpirationsFile) -> Vec<Expiration> {
    file.entries
        .into_iter()
        .filter_map(|record| {
            Some(Expiration {
                id: record.id,
                date: Date::parse(&record.date)?,
                name: record.name,
                purpose: record.purpose,
                renew_at: record.renew_at,
                notice_days: record.notice_days,
            })
        })
        .collect()
}

fn expirations_file(entries: &[Expiration]) -> ExpirationsFile {
    ExpirationsFile {
        entries: entries
            .iter()
            .map(|entry| Record {
                id: entry.id,
                name: entry.name.clone(),
                date: entry.date.to_string(),
                purpose: entry.purpose.clone(),
                renew_at: entry.renew_at.clone(),
                notice_days: entry.notice_days,
            })
            .collect(),
    }
}

impl PlanningStore for LocalState {
    async fn planning(&self, _ctx: &Context) -> Result<Planning, DataError> {
        Ok(planning_of(self.read(PLANNING)?))
    }

    async fn update_planning<T: Send>(
        &self,
        _ctx: &Context,
        change: impl FnOnce(&mut Planning) -> T + Send,
    ) -> Result<T, DataError> {
        self.rewrite(PLANNING, |file: PlanningFile| {
            let mut planning = planning_of(file);
            let result = change(&mut planning);
            (planning_file(&planning), result)
        })
    }
}

impl ExpirationStore for LocalState {
    async fn expirations(&self, _ctx: &Context) -> Result<Vec<Expiration>, DataError> {
        Ok(entries_of(self.read(EXPIRATIONS)?))
    }

    async fn update_expirations<T: Send>(
        &self,
        _ctx: &Context,
        change: impl FnOnce(&mut Vec<Expiration>) -> T + Send,
    ) -> Result<T, DataError> {
        // Una entrada con una fecha que no existe no se puede reescribir: queda en la copia.
        let loses = |file: &ExpirationsFile| {
            file.entries
                .iter()
                .any(|record| Date::parse(&record.date).is_none())
        };
        self.rewrite_keeping(EXPIRATIONS, loses, |file| {
            let mut entries = entries_of(file);
            let result = change(&mut entries);
            (expirations_file(&entries), result)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use pluton_application::Context;
    use pluton_application::ports::{ExpirationStore, PlanningStore};
    use pluton_domain::audit::{AuditRule, RuleLevel};
    use pluton_domain::expiry::{Date, Expiration};
    use pluton_domain::id::RepoId;

    use super::LocalState;

    #[tokio::test]
    async fn an_entry_with_an_impossible_date_is_backed_up_before_it_is_dropped() {
        let dir = std::env::temp_dir().join(format!("pluton-bad-date-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let written = r#"{"version":1,"entries":[
            {"id":1,"name":"Dominio de ejemplo","date":"2027-02-30","notice_days":14},
            {"id":2,"name":"Certificado","date":"2027-02-01","notice_days":14}]}"#;
        fs::write(dir.join("expirations.json"), written).unwrap();
        let state = LocalState::new(Some(dir.clone()));
        let ctx = Context::local();

        state.update_expirations(&ctx, |_| ()).await.unwrap();
        // El siguiente guardado ya no pierde nada y no pisa la copia.
        state.update_expirations(&ctx, |_| ()).await.unwrap();

        let kept = state.expirations(&ctx).await.unwrap();
        assert_eq!(kept.iter().map(|each| each.id).collect::<Vec<_>>(), [2]);
        let copy = fs::read_to_string(dir.join("expirations.json.bak")).unwrap();
        assert_eq!(copy, written);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn what_is_written_is_read_again_and_only_by_its_owner() {
        let dir = std::env::temp_dir().join(format!("pluton-planning-{}", std::process::id()));
        let state = LocalState::new(Some(dir.clone()));
        let ctx = Context::local();
        assert_eq!(state.planning(&ctx).await.unwrap().months, 6);
        let entry = Expiration {
            id: 1,
            name: "Dominio de ejemplo".to_owned(),
            date: Date::parse("2028-02-29").unwrap(),
            purpose: "web".to_owned(),
            renew_at: "https://example.test".to_owned(),
            notice_days: 30,
        };

        let saved = entry.clone();
        state
            .update_expirations(&ctx, move |entries| entries.push(saved))
            .await
            .unwrap();
        state
            .update_planning(&ctx, |planning| {
                planning.rules.set(AuditRule::Readme, RuleLevel::Off);
                planning.kept.insert(RepoId(7));
                planning.months = 12;
            })
            .await
            .unwrap();

        let again = LocalState::new(Some(dir.clone()));
        assert_eq!(again.expirations(&ctx).await.unwrap(), [entry]);
        let planning = again.planning(&ctx).await.unwrap();
        assert_eq!(planning.rules.level(AuditRule::Readme), RuleLevel::Off);
        assert!(planning.kept.contains(&RepoId(7)));
        assert_eq!(planning.months, 12);
        for name in ["planning.json", "expirations.json"] {
            let mode = fs::metadata(dir.join(name)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
