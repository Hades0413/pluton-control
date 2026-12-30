use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use pluton_application::Context;
use pluton_application::ports::ConfigRepository;
use std::collections::BTreeMap;

use pluton_domain::config::{ConfigProblem, ProblemKind};
use pluton_domain::interface::{Module, SavedView, ViewScreen};
use pluton_domain::preferences::{Density, Language, PreferenceChange, Preferences, Theme};

use pluton_domain::labels::{Label, LabelRules, Scope};
use pluton_domain::notice::{NoticeClass, QuietHours};
use pluton_domain::preferences::NoticePreferences;

use super::{ConfigWriteError, LabelsEdit, LoadedPreferences, LocalConfig, config_dir};

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "pluton-config-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn config(&self) -> LocalConfig {
        LocalConfig::new(Some(self.0.clone()))
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn broken(config: &LocalConfig) -> ConfigProblem {
    config.load_labels().unwrap_err()
}

#[test]
fn the_directory_follows_xdg() {
    let home = Some(Path::new("/home/example"));

    assert_eq!(
        config_dir(Some(Path::new("/xdg")), home).unwrap(),
        Path::new("/xdg/pluton-control")
    );
    assert_eq!(
        config_dir(Some(Path::new("relative")), home).unwrap(),
        Path::new("/home/example/.config/pluton-control")
    );
    assert_eq!(config_dir(None, None), None);
}

#[test]
fn missing_files_mean_defaults_and_no_rules() {
    let folder = Folder::new();
    let config = folder.config();

    assert_eq!(config.load_labels().unwrap(), LabelRules::default());
    assert_eq!(config.load_preferences(), LoadedPreferences::default());
    assert_eq!(
        LocalConfig::new(None).load_labels().unwrap(),
        LabelRules::default()
    );
}

#[test]
fn creates_commented_files_without_touching_what_is_there() {
    let folder = Folder::new();
    let config = LocalConfig::new(Some(folder.0.join("sub")));

    config.create_missing().unwrap();

    assert_eq!(mode(&folder.0.join("sub/labels.toml")), 0o600);
    assert_eq!(config.load_labels().unwrap(), LabelRules::default());
    assert_eq!(config.load_preferences(), LoadedPreferences::default());

    folder.write("sub/config.toml", "theme = \"light\" # mine\n");
    folder.write("sub/labels.toml", "exclude = [\"example-owner\"]\n");
    fs::set_permissions(
        folder.0.join("sub/labels.toml"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    config.create_missing().unwrap();

    assert_eq!(folder.read("sub/config.toml"), "theme = \"light\" # mine\n");
    assert_eq!(
        folder.read("sub/labels.toml"),
        "exclude = [\"example-owner\"]\n"
    );
    assert_eq!(mode(&folder.0.join("sub/labels.toml")), 0o600);
}

#[test]
fn the_examples_in_the_templates_are_valid_once_uncommented() {
    for template in [super::labels::TEMPLATE, super::preferences::TEMPLATE] {
        let uncommented: String = template
            .lines()
            .filter_map(|line| line.strip_prefix("# "))
            .filter(|line| line.starts_with('[') || line.starts_with('"') || line.contains(" = "))
            .flat_map(|line| [line, "\n"])
            .collect();
        if template.contains("exclude =") {
            let rules = super::labels::parse(&uncommented).unwrap();
            assert_eq!((rules.excluded.len(), rules.labels.len()), (2, 2));
        } else {
            assert_eq!(super::preferences::parse(&uncommented).problems, []);
        }
    }
}

#[test]
fn reads_labels_and_exclusions() {
    let folder = Folder::new();
    folder.write(
        "labels.toml",
        "exclude = [\"hidden\", \"example-org/secret.lab\"]\n[labels]\n\"example-org\" = [\"Work\"]\n\"example-org/tool\" = [\"client\"]\n",
    );

    let rules = folder.config().load_labels().unwrap();

    assert!(rules.is_owner_excluded("HIDDEN"));
    assert!(rules.is_excluded("example-org", "secret.lab"));
    assert_eq!(rules.labels_for("example-org", "tool").len(), 2);
}

#[tokio::test]
async fn any_mistake_in_labels_leaves_no_rules_and_says_where() {
    let cases = [
        ("exclude = [\"a\"", ProblemKind::Syntax, 1),
        ("\n\nexlude = [\"a\"]\n", ProblemKind::UnknownKey, 3),
        ("[label]\n\"a\" = [\"work\"]\n", ProblemKind::UnknownKey, 1),
        ("exclude = \"a\"\n", ProblemKind::InvalidValue, 1),
        (
            "exclude = [\n  \"a\",\n  \"a/*\",\n]\n",
            ProblemKind::InvalidValue,
            3,
        ),
        ("exclude = [\n  3,\n]\n", ProblemKind::InvalidValue, 2),
        (
            "[labels]\n\"a\" = [\"wrok\"]\n",
            ProblemKind::InvalidValue,
            2,
        ),
        ("[labels]\n\"a\" = []\n", ProblemKind::InvalidValue, 2),
        (
            "[labels]\nexclude = [\"a/b\"]\n",
            ProblemKind::InvalidValue,
            2,
        ),
        (
            "[labels]\n\"a b\" = [\"work\"]\n",
            ProblemKind::InvalidValue,
            2,
        ),
    ];
    for (text, kind, line) in cases {
        let folder = Folder::new();
        folder.write("labels.toml", text);
        let config = folder.config();

        let problem = broken(&config);

        assert_eq!((problem.kind, problem.line), (kind, Some(line)), "{text:?}");
        assert!(config.label_rules(&Context::local()).await.is_err());
    }
}

#[test]
fn unreadable_labels_leave_no_rules() {
    let folder = Folder::new();
    let path = folder.0.join("labels.toml");
    let config = folder.config();

    symlink(folder.0.join("nowhere"), &path).unwrap();
    assert_eq!(broken(&config).kind, ProblemKind::Unreadable);
    fs::remove_file(&path).unwrap();

    fs::create_dir(&path).unwrap();
    assert_eq!(broken(&config).kind, ProblemKind::Unreadable);
    fs::remove_dir(&path).unwrap();

    fs::write(&path, [0xff, 0xfe]).unwrap();
    assert_eq!(broken(&config).kind, ProblemKind::Unreadable);

    fs::write(&path, "#".repeat(300 * 1024)).unwrap();
    assert_eq!(broken(&config).kind, ProblemKind::Unreadable);

    fs::write(&path, "").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    // Como root los permisos no impiden leer.
    if fs::read(&path).is_err() {
        assert_eq!(broken(&config).kind, ProblemKind::Unreadable);
    }
}

#[test]
fn a_linked_labels_file_is_read_and_never_changed() {
    let folder = Folder::new();
    folder.write("real.toml", "exclude = [\"hidden\"]\n");
    fs::set_permissions(
        folder.0.join("real.toml"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    symlink(folder.0.join("real.toml"), folder.0.join("labels.toml")).unwrap();
    let config = folder.config();

    config.create_missing().unwrap();

    assert!(config.load_labels().unwrap().is_owner_excluded("hidden"));
    assert_eq!(mode(&folder.0.join("real.toml")), 0o644);
}

#[test]
fn exclusions_already_seen_do_not_vanish_with_the_file() {
    let folder = Folder::new();
    folder.write("labels.toml", "exclude = [\"hidden\"]\n");
    let config = folder.config();
    let other = config.clone();
    assert!(config.load_labels().is_ok());

    fs::remove_file(folder.0.join("labels.toml")).unwrap();
    assert_eq!(broken(&other).kind, ProblemKind::Disappeared);
    other.create_missing().unwrap();
    assert!(!folder.0.join("labels.toml").exists());

    folder.write("labels.toml", "");
    assert_eq!(broken(&config).kind, ProblemKind::Disappeared);

    // Quitarlas a propósito: el archivo sigue ahí, con o sin comentarios.
    folder.write("labels.toml", "# nada\n");
    assert!(config.load_labels().is_ok());
    fs::remove_file(folder.0.join("labels.toml")).unwrap();
    assert!(config.load_labels().is_ok());
}

#[test]
fn an_invalid_value_is_reported_and_the_rest_applies() {
    let folder = Folder::new();
    folder.write(
        "config.toml",
        "theme = \"pink\"\nlanguage = \"en\"\nfont_size = 40\ndensity = \"compact\"\nnew_thing = true\nfont_ui = 3\n",
    );

    let loaded = folder.config().load_preferences();

    assert_eq!(
        loaded.preferences,
        Preferences {
            language: Language::English,
            density: Density::Compact,
            ..Preferences::default()
        }
    );
    let found: Vec<_> = loaded
        .problems
        .iter()
        .map(|problem| (problem.key.as_deref().unwrap(), problem.kind, problem.line))
        .collect();
    assert_eq!(
        found,
        [
            ("theme", ProblemKind::InvalidValue, Some(1)),
            ("font_size", ProblemKind::InvalidValue, Some(3)),
            ("new_thing", ProblemKind::UnknownKey, Some(5)),
            ("font_ui", ProblemKind::InvalidValue, Some(6)),
        ]
    );
}

#[test]
fn saving_keeps_comments_unknown_keys_and_other_values() {
    let folder = Folder::new();
    folder.write(
        "config.toml",
        "# mine\ntheme = \"pink\" # why\n\n# keep me\nfuture_key = 1\n[future]\nx = 2\n",
    );
    let config = folder.config();

    config
        .save_preference(&PreferenceChange::Theme(Theme::System))
        .unwrap();
    config
        .save_preference(&PreferenceChange::FontUi(Some("Example Sans".to_owned())))
        .unwrap();

    assert_eq!(
        folder.read("config.toml"),
        "# mine\ntheme = \"system\" # why\n\n# keep me\nfuture_key = 1\nfont_ui = \"Example Sans\"\n[future]\nx = 2\n"
    );

    config.reset_preferences().unwrap();

    assert_eq!(
        folder.read("config.toml"),
        "# mine\ntheme = \"hades\" # why\n\n# keep me\nfuture_key = 1\nfont_ui = \"\"\n[future]\nx = 2\n"
    );
    assert_eq!(
        config.load_preferences().preferences,
        Preferences::default()
    );
}

#[test]
fn the_first_save_starts_from_the_commented_file() {
    let folder = Folder::new();
    let config = folder.config();

    config
        .save_preference(&PreferenceChange::FontSize(16))
        .unwrap();

    let written = folder.read("config.toml");
    assert!(written.contains("# theme = "), "{written}");
    assert_eq!(config.load_preferences().preferences.font_size, 16);
}

#[test]
fn a_file_that_cannot_be_understood_is_not_overwritten() {
    for text in ["theme = \n", "[theme]\nmine = true\n"] {
        let folder = Folder::new();
        folder.write("config.toml", text);

        let saved = folder
            .config()
            .save_preference(&PreferenceChange::Theme(Theme::Light));

        assert!(matches!(saved, Err(ConfigWriteError::Unsafe)), "{text:?}");
        assert_eq!(folder.read("config.toml"), text);
    }
    let folder = Folder::new();
    let saved = folder
        .config()
        .save_preference(&PreferenceChange::FontSize(99));
    assert!(matches!(saved, Err(ConfigWriteError::InvalidValue)));
}

#[test]
fn saving_through_a_link_keeps_the_link_and_the_permissions() {
    let folder = Folder::new();
    folder.write("dotfiles.toml", "# linked\n");
    fs::set_permissions(
        folder.0.join("dotfiles.toml"),
        fs::Permissions::from_mode(0o640),
    )
    .unwrap();
    symlink(folder.0.join("dotfiles.toml"), folder.0.join("config.toml")).unwrap();

    folder
        .config()
        .save_preference(&PreferenceChange::Theme(Theme::Dark))
        .unwrap();

    assert!(folder.0.join("config.toml").is_symlink());
    assert!(folder.read("dotfiles.toml").contains("theme = \"dark\""));
    assert_eq!(mode(&folder.0.join("dotfiles.toml")), 0o640);
}

#[test]
fn simultaneous_writers_do_not_lose_changes_or_leave_leftovers() {
    let folder = Folder::new();
    let changes = [
        PreferenceChange::Theme(Theme::Light),
        PreferenceChange::Language(Language::English),
        PreferenceChange::Density(Density::Compact),
        PreferenceChange::FontSize(18),
    ];

    thread::scope(|scope| {
        for change in &changes {
            // Cada escritor con su propia instancia, como dos procesos: el cerrojo es del sistema.
            let config = folder.config();
            scope.spawn(move || {
                for _ in 0..25 {
                    config.save_preference(change).unwrap();
                }
            });
        }
    });

    let preferences = folder.config().load_preferences().preferences;
    assert_eq!(
        preferences,
        Preferences {
            theme: Theme::Light,
            language: Language::English,
            density: Density::Compact,
            font_size: 18,
            ..Preferences::default()
        }
    );
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
}

fn owner(name: &str) -> Scope {
    Scope::Owner(name.to_owned())
}

fn one_repo(owner: &str, name: &str) -> Scope {
    Scope::Repo {
        owner: owner.to_owned(),
        name: name.to_owned(),
    }
}

const WRITTEN: &str = r#"# Mis reglas
exclude = [
  # lo viejo
  "example-org/old", # ya no
  "example-user/tmp",
]

# Etiquetas
[labels]
"example-org" = ["work"] # empresa
"#;

#[test]
fn edits_keep_comments_and_order() {
    let folder = Folder::new();
    folder.write("labels.toml", WRITTEN);
    let config = folder.config();

    let done = config.edit_labels(&LabelsEdit::Exclude(one_repo("example-org", "new")));
    assert!(done.unwrap());
    assert_eq!(
        folder.read("labels.toml"),
        WRITTEN.replace(
            "  \"example-user/tmp\",\n",
            "  \"example-user/tmp\",\n  \"example-org/new\",\n"
        )
    );
    config
        .edit_labels(&LabelsEdit::SetLabels(
            one_repo("example-org", "new"),
            vec![Label::Client],
        ))
        .unwrap();
    config
        .edit_labels(&LabelsEdit::SetLabels(
            owner("Example-Org"),
            vec![Label::Client],
        ))
        .unwrap();
    let text = folder.read("labels.toml");
    assert!(
        text.contains("\"example-org\" = [\"client\"] # empresa"),
        "{text}"
    );
    assert!(
        text.contains("\"example-org/new\" = [\"client\"]"),
        "{text}"
    );

    config
        .edit_labels(&LabelsEdit::Include(one_repo("example-org", "old")))
        .unwrap();
    let text = folder.read("labels.toml");
    assert!(!text.contains("\"example-org/old\""), "{text}");
    for comment in ["# Mis reglas", "# lo viejo", "# Etiquetas", "# empresa"] {
        assert!(text.contains(comment), "{comment}: {text}");
    }
    let rules = config.load_labels().unwrap();
    assert!(!rules.is_excluded("example-org", "old"));
    assert!(rules.is_excluded("example-org", "new"));
    assert!(rules.is_excluded("example-user", "tmp"));
}

#[test]
fn the_first_exclusion_and_label_start_from_the_commented_file() {
    let folder = Folder::new();
    let config = folder.config();
    config.create_missing().unwrap();
    let template = folder.read("labels.toml");

    config
        .edit_labels(&LabelsEdit::Exclude(owner("example-org")))
        .unwrap();
    config
        .edit_labels(&LabelsEdit::SetLabels(
            owner("example-user"),
            vec![Label::Work],
        ))
        .unwrap();

    let text = folder.read("labels.toml");
    for line in template.lines() {
        assert!(text.contains(line), "{line}: {text}");
    }
    let rules = config.load_labels().unwrap();
    assert!(rules.is_owner_excluded("example-org"));
    assert_eq!(rules.labels_for("example-user", "any"), [Label::Work]);
    assert_eq!(mode(&folder.0.join("labels.toml")), 0o600);
}

#[test]
fn a_broken_labels_file_is_never_written() {
    let folder = Folder::new();
    let broken = "exclude = [\"example-org\"]\nexclud = 1\n";
    folder.write("labels.toml", broken);

    let refused = folder
        .config()
        .edit_labels(&LabelsEdit::Exclude(owner("example-user")));

    assert!(
        matches!(refused, Err(ConfigWriteError::Broken)),
        "{refused:?}"
    );
    assert_eq!(folder.read("labels.toml"), broken);
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
}

#[test]
fn what_an_owner_entry_covers_is_said_and_not_rewritten() {
    let folder = Folder::new();
    let written = "exclude = [\"Example-Org\", \"example-user/tmp\"]\n";
    folder.write("labels.toml", written);
    let config = folder.config();
    let repo = one_repo("example-org", "tool");

    for change in [LabelsEdit::Exclude(repo.clone()), LabelsEdit::Include(repo)] {
        let refused = config.edit_labels(&change);
        assert!(
            matches!(refused, Err(ConfigWriteError::CoveredByOwner)),
            "{refused:?}"
        );
    }
    // Lo ya excluido no se repite ni cambia nada.
    let again = config.edit_labels(&LabelsEdit::Exclude(one_repo("Example-User", "TMP")));
    assert!(!again.unwrap());
    assert_eq!(folder.read("labels.toml"), written);
}

#[test]
fn a_commented_label_is_not_removed_with_its_comment() {
    let folder = Folder::new();
    folder.write("labels.toml", WRITTEN);

    let refused = folder
        .config()
        .edit_labels(&LabelsEdit::SetLabels(owner("example-org"), vec![]));

    assert!(
        matches!(refused, Err(ConfigWriteError::Unsafe)),
        "{refused:?}"
    );
    assert_eq!(folder.read("labels.toml"), WRITTEN);
}

#[test]
fn notification_preferences_round_trip_and_survive_a_reset() {
    let folder = Folder::new();
    let config = folder.config();
    let quiet = QuietHours {
        from: 22 * 60,
        to: 8 * 60 + 5,
    };
    for change in [
        PreferenceChange::Notices(false),
        PreferenceChange::MutedNotices(vec![NoticeClass::LeakedSecret, NoticeClass::Token]),
        PreferenceChange::NoticeRepoNames(true),
        PreferenceChange::QuietHours(Some(quiet)),
    ] {
        config.save_preference(&change).unwrap();
    }
    config.reset_preferences().unwrap();

    let loaded = config.load_preferences();

    assert_eq!(loaded.problems, []);
    assert_eq!(
        loaded.preferences.notices,
        NoticePreferences {
            enabled: false,
            muted: vec![NoticeClass::LeakedSecret, NoticeClass::Token],
            repo_names: true,
            quiet: Some(quiet),
        }
    );
    assert!(folder.read("config.toml").contains("\"22:00-08:05\""));
    folder.write(
        "config.toml",
        "quiet_hours = \"25:00-08:00\"\nmuted_notices = [\"ci\", \"x\"]\n",
    );
    let loaded = config.load_preferences();
    assert_eq!(loaded.problems.len(), 2);
    assert_eq!(loaded.preferences.notices.quiet, None);
    assert_eq!(loaded.preferences.notices.muted, [NoticeClass::BrokenCi]);
}

#[test]
fn what_the_interface_remembers_is_written_read_back_and_reset() {
    let folder = Folder::new();
    let config = folder.config();
    let view = SavedView {
        name: "Mine \"quoted\"".to_owned(),
        screen: ViewScreen::Repos,
        filters: BTreeMap::from([("search".to_owned(), "a # b\\".to_owned())]),
    };
    for change in [
        PreferenceChange::SelectedOwner("example-org".to_owned()),
        PreferenceChange::PageSize(50),
        PreferenceChange::ShowHelp(false),
        PreferenceChange::StartScreen(Module::Ci),
        PreferenceChange::ModuleOrder(vec![Module::Ci, Module::Today]),
        PreferenceChange::HiddenModules(vec![Module::Repos]),
        PreferenceChange::SavedViews(vec![view.clone()]),
    ] {
        config.save_preference(&change).unwrap();
    }

    let loaded = config.load_preferences();
    assert_eq!(loaded.problems.len(), 0);
    let interface = loaded.preferences.interface;
    assert_eq!(interface.selected_owner, "example-org");
    assert_eq!((interface.page_size, interface.show_help), (50, false));
    assert_eq!(interface.start_screen, Module::Ci);
    assert_eq!(interface.module_order, [Module::Ci, Module::Today]);
    assert_eq!(interface.hidden_modules, [Module::Repos]);
    assert_eq!(interface.views, std::slice::from_ref(&view));

    config.reset_preferences().unwrap();
    let interface = config.load_preferences().preferences.interface;
    assert_eq!((interface.page_size, interface.show_help), (25, true));
    assert_eq!(interface.start_screen, Module::Today);
    assert!(interface.module_order.is_empty() && interface.hidden_modules.is_empty());
    // Ni el propietario ni las vistas son apariencia.
    assert_eq!(interface.selected_owner, "example-org");
    assert_eq!(interface.views, [view]);
}

#[test]
fn what_cannot_be_understood_is_warned_and_the_rest_is_kept() {
    let folder = Folder::new();
    folder.write(
        "config.toml",
        r#"page_size = 7
hidden_modules = ["today", "repos", "unknown"]
module_order = ["ci", "ci"]
selected_owner = "not a name"
saved_views = [
  { name = "Good", screen = "today", filters = { only = "critical" } },
  { name = "", screen = "today" },
  { name = "Elsewhere", screen = "nowhere" },
]
"#,
    );

    let loaded = folder.config().load_preferences();

    let interface = loaded.preferences.interface;
    assert_eq!(interface.page_size, 25);
    assert_eq!(interface.hidden_modules, [Module::Repos]);
    assert_eq!(interface.module_order, [Module::Ci]);
    assert_eq!(interface.selected_owner, "");
    assert_eq!(interface.views.len(), 1);
    assert_eq!(loaded.problems.len(), 5);
}

#[test]
fn a_theme_is_a_file_name_and_the_computer_stays_off_unless_asked() {
    let folder = Folder::new();
    folder.write(
        "config.toml",
        "custom_theme = \"../fuera\"\nmy_pc = \"yes\"\n",
    );

    let loaded = folder.config().load_preferences();

    assert_eq!(loaded.preferences, Preferences::default());
    assert!(!loaded.preferences.my_pc);
    let keys: Vec<_> = loaded
        .problems
        .iter()
        .filter_map(|problem| problem.key.as_deref())
        .collect();
    assert_eq!(keys, ["custom_theme", "my_pc"]);
}

#[test]
fn a_menu_saved_before_the_new_sections_is_still_good() {
    let folder = Folder::new();
    folder.write(
        "config.toml",
        "module_order = [\"ci\", \"today\", \"settings\"]\n",
    );
    let loaded = folder.config().load_preferences();
    assert_eq!(loaded.problems.len(), 0);
    assert_eq!(
        loaded.preferences.interface.module_order,
        [Module::Ci, Module::Today, Module::Settings]
    );

    folder.write(
        "config.toml",
        "module_order = [\"pulls\", \"guide\"]\nhidden_modules = [\"pulls\", \"guide\"]\nstart_screen = \"guide\"\n",
    );
    let loaded = folder.config().load_preferences();
    assert_eq!(loaded.problems.len(), 0);
    assert_eq!(
        loaded.preferences.interface.hidden_modules,
        [Module::Pulls, Module::Guide]
    );
}
