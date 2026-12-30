//! Sin crear ningún icono: solo lo que decide qué se vería.

use std::time::Duration;

use pluton_contract::{DataStatusDto, ErrorCodeDto, IconColorDto, TodayReportDto};
use pluton_domain::preferences::Language;

use tokio::time::Instant;

use super::{Rescue, Status, pixels, status, texts, until_stale};

const ALL: [Status; 6] = [
    Status::Ok,
    Status::Attention,
    Status::Urgent,
    Status::Incomplete,
    Status::Config,
    Status::Unavailable,
];

fn report(icon: IconColorDto, updated_at: Option<i64>, now: i64) -> TodayReportDto {
    TodayReportDto {
        items: vec![],
        priorities: vec![],
        all_good: false,
        icon,
        data: DataStatusDto {
            hidden_owners: 0,
            generated_at: now,
            updated_at,
            complete: true,
            pending_repos: 0,
            gaps: Vec::new(),
            sources: vec![],
        },
        postponed: vec![],
        postponed_count: 0,
        postponed_readable: true,
    }
}

#[test]
fn the_colour_comes_from_the_core_and_failures_are_never_green() {
    let of = |icon| status(Ok(&report(icon, None, 0)));

    assert_eq!(of(IconColorDto::Green), Status::Ok);
    assert_eq!(of(IconColorDto::Red), Status::Urgent);
    assert_eq!(of(IconColorDto::Yellow), Status::Incomplete);
    assert_eq!(status(Err(ErrorCodeDto::Config)), Status::Config);
    assert_eq!(status(Err(ErrorCodeDto::Data)), Status::Unavailable);
}

#[test]
fn it_looks_again_when_the_data_would_go_stale() {
    let after = |updated_at, now| until_stale(&report(IconColorDto::Green, updated_at, now));

    // Como el núcleo: los repositorios parados se consultan cada hora, y hay margen para las tandas.
    assert_eq!(after(Some(0), 75 * 60 - 30), Duration::from_secs(31));
    assert_eq!(after(Some(0), 0), Duration::from_secs(300));
    assert_eq!(after(Some(0), 10_000), Duration::from_secs(300));
    assert_eq!(after(None, 0), Duration::from_secs(300));
}

#[test]
fn the_shapes_differ_without_colour() {
    let outline =
        |status| -> Vec<bool> { pixels(status).chunks(4).map(|pixel| pixel[3] > 0).collect() };
    let drawing = |status| -> Vec<u32> {
        pixels(status)
            .chunks(4)
            .map(|p| (u32::from(p[0]) * 3 + u32::from(p[1]) * 6 + u32::from(p[2])) / 10)
            .collect()
    };

    assert_ne!(outline(Status::Ok), outline(Status::Attention));
    assert_ne!(outline(Status::Ok), outline(Status::Urgent));
    assert_ne!(outline(Status::Attention), outline(Status::Urgent));
    assert_eq!(outline(Status::Attention), outline(Status::Incomplete));
    assert_ne!(drawing(Status::Attention), drawing(Status::Incomplete));
    assert_eq!(pixels(Status::Ok).len(), 32 * 32 * 4);
}

#[test]
fn every_state_has_a_description_in_both_languages() {
    for language in [Language::Spanish, Language::English] {
        for state in ALL {
            let texts = texts(language, state, 0);

            // Sin traducción saldría la clave.
            assert!(texts.status.contains(' '), "{state:?}: {}", texts.status);
            assert_ne!(texts.open, "open");
            assert_ne!(texts.quit, "quit");
        }
    }
    assert_ne!(
        texts(Language::Spanish, Status::Ok, 0).status,
        texts(Language::English, Status::Ok, 0).status
    );
}

#[test]
fn a_window_is_never_left_without_a_way_back() {
    let start = Instant::now();
    let later = |secs| start + Duration::from_secs(secs);

    // Arranque visible sin bandeja: no hay nada que rescatar.
    let mut rescue = Rescue::new(false, start);
    rescue.tray(false, false, true, start);
    assert!(!rescue.due(later(3600)));

    // Arranque oculto: se espera a la bandeja y, si no llega, se enseña.
    let mut rescue = Rescue::new(true, start);
    rescue.tray(false, false, false, start);
    assert!(!rescue.due(later(9)));
    assert!(rescue.due(later(10)));

    // Arranque oculto sin posibilidad de bandeja: ya.
    let mut rescue = Rescue::new(true, start);
    rescue.tray(false, false, true, start);
    assert!(rescue.due(start));

    // Arranque oculto con bandeja: se queda oculta.
    let mut rescue = Rescue::new(true, start);
    rescue.tray(true, true, false, start);
    assert_eq!(rescue.deadline(), None);

    // La bandeja desaparece: un margen y, con la pantalla bloqueada, se aplaza.
    rescue.tray(false, true, false, later(100));
    assert!(!rescue.due(later(104)));
    assert!(rescue.due(later(105)));
    assert!(!rescue.surface(true, later(105)));
    assert!(rescue.due(later(135)));
    rescue.tray(true, true, false, later(140));
    assert!(!rescue.due(later(999)));
    rescue.tray(false, true, false, later(200));
    assert!(rescue.surface(false, later(205)));
    assert_eq!(rescue.deadline(), None);
}

#[test]
fn what_is_postponed_does_not_change_the_icon_but_the_text_says_it() {
    let one = texts(Language::Spanish, Status::Ok, 1).status;
    let many = texts(Language::English, Status::Urgent, 3).status;

    assert!(one.ends_with("· 1 pospuesto"), "{one}");
    assert!(many.ends_with("· 3 postponed"), "{many}");
}
