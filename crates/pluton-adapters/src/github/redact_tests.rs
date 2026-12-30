//! Cada regla de tapado, con un centinela construido aquí: en el repositorio no hay nada con formato de credencial.

use pluton_domain::detail::NoCode;

use super::{MASK, Snippet, Source, Span, snippet};

/// Corto y sin forma de credencial: solo lo tapan las columnas y las repeticiones.
const PLAIN: &str = "Sentinel-value";

fn span(line: u32, start: u32, end: u32) -> Span {
    Span {
        start_line: line,
        end_line: line,
        start_column: Some(start),
        end_column: Some(end),
    }
}

/// La ubicación de `secret` como la da GitHub en líneas ASCII: base 1 y final excluido.
fn at(text: &str, secret: &str) -> Span {
    let offset = text.find(secret).unwrap();
    let line = text[..offset].matches('\n').count() + 1;
    let column = offset - text[..offset].rfind('\n').map_or(0, |end| end + 1) + 1;
    span(
        u32::try_from(line).unwrap(),
        u32::try_from(column).unwrap(),
        u32::try_from(column + secret.len()).unwrap(),
    )
}

fn source<'a>(path: &'a str, bytes: &'a [u8], target: Span) -> Source<'a> {
    Source {
        path,
        bytes,
        target,
        others: &[],
        title: None,
        expand: 0,
    }
}

fn show(path: &str, text: &str, target: Span) -> Snippet {
    snippet(&source(path, text.as_bytes(), target)).unwrap()
}

fn texts(shown: &Snippet) -> Vec<&str> {
    shown.lines.iter().map(|line| line.text.as_str()).collect()
}

fn all(shown: &Snippet) -> String {
    texts(shown).join("\n")
}

/// Una clave inventada de 39 caracteres, sin prefijo de ningún servicio.
fn long_key() -> String {
    "Ab1".repeat(13)
}

#[test]
fn the_real_column_case_masks_the_value_and_keeps_the_quotes() {
    // 26 caracteres delante, `start_column` 27 y `end_column` 66.
    let key = long_key();
    let text = format!("          \"current_key\": \"{key}\"\n");
    let target = span(1, 27, 66);

    let shown = show("app/google-services.json", &text, target);

    assert_eq!(
        texts(&shown),
        [format!("          \"current_key\": \"{MASK}\"")]
    );
    assert!(shown.lines[0].flagged);
    assert_eq!(shown.lines[0].number, 1);
}

#[test]
fn columns_alone_hide_a_value_nothing_else_would_catch() {
    let text = format!("greet(\"{PLAIN}\") // hi\n");

    let shown = show("src/main.rs", &text, at(&text, PLAIN));

    assert_eq!(texts(&shown), [format!("greet(\"{MASK}\") // hi")]);
}

#[test]
fn a_secret_too_short_to_search_for_is_still_hidden_by_its_columns() {
    let text = "greet(\"abc\")\n";

    let shown = show("x.rs", text, at(text, "abc"));

    assert_eq!(texts(&shown), [format!("greet(\"{MASK}\")")]);
}

#[test]
fn columns_at_the_start_and_at_the_end_of_the_line() {
    for text in [format!("{PLAIN} tail\n"), format!("head {PLAIN}\n")] {
        let shown = show("notes.txt", &text, at(&text, PLAIN));

        assert!(!all(&shown).contains("Sentinel"), "{}", all(&shown));
        assert!(!all(&shown).contains("value"), "{}", all(&shown));
    }
}

#[test]
fn a_column_off_by_one_still_hides_the_whole_word() {
    let text = format!("x = greet \"{PLAIN}\" end\n");
    let exact = at(&text, PLAIN);
    let (start, end) = (exact.start_column.unwrap(), exact.end_column.unwrap());

    for target in [span(1, start + 1, end + 1), span(1, start - 1, end - 1)] {
        let shown = show("notes.txt", &text, target);

        assert!(!all(&shown).contains("Sentinel"), "{}", all(&shown));
    }
}

#[test]
fn columns_that_do_not_fit_hide_the_whole_line() {
    let text = format!("    greet(\"{PLAIN}\")\n");
    let broken = [
        span(1, 0, 5),
        span(1, 9, 9),
        span(1, 12, 5),
        span(1, 500, 600),
        span(1, 5, 500),
        Span {
            start_column: None,
            ..span(1, 1, 2)
        },
    ];

    for target in broken {
        let shown = show("src/main.rs", &text, target);

        assert_eq!(texts(&shown), [format!("    {MASK}")], "{target:?}");
    }
}

#[test]
fn a_line_that_is_not_ascii_is_hidden_whole() {
    for text in [
        format!("saludo(\"ñandú\", \"{PLAIN}\")\n"),
        format!("saludo(\"🔑\", \"{PLAIN}\")\n"),
        format!("\u{feff}greet(\"{PLAIN}\")\n"),
    ] {
        let shown = show("src/main.rs", &text, span(1, 9, 20));

        assert_eq!(texts(&shown), [MASK], "{text}");
    }
}

#[test]
fn tabs_count_as_one_column_and_crlf_is_not_part_of_the_line() {
    let text = format!("one\r\n\t\tgreet(\"{PLAIN}\")\r\nthree\r\n");

    let shown = show("src/main.rs", &text, at(&text, PLAIN));

    assert_eq!(
        texts(&shown),
        ["one", &format!("\t\tgreet(\"{MASK}\")"), "three"]
    );
}

#[test]
fn lone_carriage_returns_or_a_line_out_of_range_give_nothing() {
    for (text, target) in [
        ("a\rb\n", span(1, 1, 2)),
        ("a\nb\n", span(3, 1, 2)),
        ("a\nb\n", span(0, 1, 2)),
        (
            "a\nb\n",
            Span {
                start_line: 2,
                end_line: 1,
                ..span(1, 1, 2)
            },
        ),
    ] {
        let result = snippet(&source("x.txt", text.as_bytes(), target));

        assert_eq!(result.unwrap_err(), NoCode::Mismatch, "{text:?} {target:?}");
    }
}

#[test]
fn a_secret_over_several_lines_hides_them_all() {
    let text = format!("a\nfirst {PLAIN}\nplainmiddle\nlast one\nb\nagain plainmiddle\n");
    let target = Span {
        start_line: 2,
        end_line: 4,
        ..span(2, 1, 2)
    };

    let shown = show("x.txt", &text, target);

    assert_eq!(
        texts(&shown),
        ["a", MASK, MASK, MASK, "b", &format!("again {MASK}")]
    );
    assert_eq!(shown.lines.iter().filter(|line| line.flagged).count(), 3);
}

#[test]
fn repetitions_are_hidden_everywhere_in_the_fragment() {
    let text = format!("a = \"{PLAIN}\"\nlog(\"prefix-{PLAIN}-suffix\")\n# {PLAIN}\n");

    let shown = show("x.py", &text, at(&text, PLAIN));

    assert!(!all(&shown).contains(PLAIN), "{}", all(&shown));
    assert_eq!(shown.lines[2].text, format!("# {MASK}"));
}

#[test]
fn every_known_location_of_the_same_content_is_hidden() {
    let other = "Another-one";
    let text = format!("greet(\"{PLAIN}\")\ngreet(\"{other}\")\n");
    let others = [at(&text, other)];
    let bytes = text.as_bytes();

    let shown = snippet(&Source {
        others: &others,
        ..source("x.rs", bytes, at(&text, PLAIN))
    })
    .unwrap();

    assert_eq!(
        texts(&shown),
        [format!("greet(\"{MASK}\")"), format!("greet(\"{MASK}\")")]
    );
    assert!(!shown.lines[1].flagged);
}

#[test]
fn neighbours_that_look_like_credentials_are_hidden() {
    let random = "q7".repeat(10);
    let prefixed = format!("{}{}", "ghp", "_abc");
    let text = format!(
        "greet(\"{PLAIN}\")\n\"password\": \"hunter\",\nPLAIN_API_KEY = short\nsee {random} here\n\
         call {prefixed}\nsetPassword(\"abcd\")\nurl = postgres://admin:hunter@db.example.test/app\n"
    );

    let shown = snippet(&Source {
        expand: 1,
        ..source("src/config.py", text.as_bytes(), at(&text, PLAIN))
    })
    .unwrap();

    assert_eq!(
        texts(&shown)[1..],
        [
            format!("\"password\": \"{MASK}\","),
            format!("PLAIN_API_KEY = {MASK}"),
            format!("see {MASK} here"),
            format!("call {MASK}"),
            format!("setPassword(\"{MASK}\")"),
            format!("url = postgres://{MASK}@db.example.test/app"),
        ]
    );
}

#[test]
fn a_secrets_file_shows_names_and_no_value() {
    let text = format!("# note abc\nNAME=abc\nexport OTHER: def\n\ngreet={PLAIN}\nstray\n");

    let shown = show("config/.env.local", &text, at(&text, PLAIN));

    assert_eq!(
        texts(&shown),
        [
            format!("NAME={MASK}"),
            format!("export OTHER:{MASK}"),
            String::new(),
            format!("greet={MASK}"),
            MASK.to_owned(),
        ]
    );
    let whole = show("config/.env.local", &text, at(&text, "note"));
    assert_eq!(whole.lines[0].text, MASK);
}

#[test]
fn a_key_file_keeps_only_the_markers() {
    let begin = format!("-----BEGIN {} KEY-----", "PRIVATE");
    let end = format!("-----END {} KEY-----", "PRIVATE");
    let text = format!("{begin}\nabcd\nefgh=\n{end}\n");
    let target = Span {
        start_line: 2,
        end_line: 2,
        ..span(2, 1, 5)
    };

    let shown = show("server.pem", &text, target);

    assert_eq!(texts(&shown), [begin.as_str(), MASK, MASK, end.as_str()]);
}

#[test]
fn a_key_opened_before_the_fragment_is_still_hidden() {
    let begin = format!("-----BEGIN {} KEY-----", "PRIVATE");
    let body = "abcd\n".repeat(8);
    let text = format!("{begin}\n{body}greet(\"{PLAIN}\")\n");

    let shown = show("x.rs", &text, at(&text, PLAIN));

    assert!(!all(&shown).contains("abcd"), "{}", all(&shown));
}

#[test]
fn multiline_values_of_a_sensitive_name_are_hidden() {
    let text = format!(
        "greet(\"{PLAIN}\")\npassword: |\n  one two\n  three\nnext: 1\ntoken = \"\"\"\nfour five\n\"\"\"\n"
    );

    let shown = snippet(&Source {
        expand: 1,
        ..source("x.yaml", text.as_bytes(), at(&text, PLAIN))
    })
    .unwrap();

    let shown = all(&shown);
    for word in ["one two", "three", "four five"] {
        assert!(!shown.contains(word), "{shown}");
    }
    assert!(shown.contains("next: 1"), "{shown}");
}

#[test]
fn a_minified_line_is_hidden_whole() {
    let long = "a();".repeat(200);
    let text = format!("{long}greet(\"{PLAIN}\")\n{long}\n");

    let shown = show("app.min.js", &text, at(&text, PLAIN));

    // También la vecina: cortarla podría partir una credencial y ocultársela a las reglas.
    assert_eq!(texts(&shown), [MASK, MASK]);
}

#[test]
fn binary_or_huge_content_gives_nothing() {
    for bytes in [&b"a\0b\n"[..], &[0xff, 0xfe, b'a']] {
        let result = snippet(&source("x.bin", bytes, span(1, 1, 2)));

        assert_eq!(result.unwrap_err(), NoCode::Binary);
    }
    let text = "a\n".repeat(200);
    let target = Span {
        end_line: 100,
        ..span(1, 1, 2)
    };

    let result = snippet(&source("x.txt", text.as_bytes(), target));

    assert_eq!(result.unwrap_err(), NoCode::TooLarge);
}

#[test]
fn more_lines_come_in_steps_and_are_masked_too() {
    let mut text = "row\n".repeat(150);
    text = [
        text,
        format!("greet(\"{PLAIN}\")\n"),
        "row\n".repeat(19),
        format!("late {PLAIN}\n"),
        "row\n".repeat(150),
    ]
    .concat();
    let target = at(&text, PLAIN);
    let step = |expand| {
        snippet(&Source {
            expand,
            ..source("x.txt", text.as_bytes(), target)
        })
        .unwrap()
    };

    let first = step(0);
    assert_eq!((first.lines.len(), first.more_lines), (7, true));
    let second = step(1);
    assert_eq!((second.lines.len(), second.more_lines), (47, true));
    assert!(!all(&second).contains(PLAIN), "{}", all(&second));
    assert!(all(&second).contains(&format!("late {MASK}")));
    // Hay un tope, se pida lo que se pida, y nunca llega al archivo entero.
    let last = step(u32::MAX);
    assert_eq!((last.lines.len(), last.more_lines), (207, false));
}

#[test]
fn the_commit_title_is_masked_with_the_same_rules() {
    let text = format!("greet(\"{PLAIN}\")\n");
    let random = "z9".repeat(10);
    let title = format!("fix: drop {PLAIN} and {random}");

    let shown = snippet(&Source {
        title: Some(&title),
        ..source("x.rs", text.as_bytes(), at(&text, PLAIN))
    })
    .unwrap();

    assert_eq!(
        shown.title.as_deref(),
        Some(format!("fix: drop {MASK} and {MASK}").as_str())
    );
    assert!(!format!("{shown:?}").contains("Sentinel"));
}

#[test]
fn a_quoted_value_over_several_lines_in_a_secrets_file_is_hidden_whole() {
    let text = format!("greet={PLAIN}\nX=\"abc\ndef=\nghi\"\n");

    let shown = show(".env", &text, at(&text, PLAIN));

    assert_eq!(
        texts(&shown),
        [
            format!("greet={MASK}"),
            format!("X={MASK}"),
            MASK.to_owned(),
            MASK.to_owned()
        ]
    );
}

#[test]
fn a_short_quoted_secret_on_an_unreadable_line_is_hidden_where_it_repeats() {
    let text = "saludo(\"ñ\", \"abcd\")\nagain abcd\n";

    let shown = show("x.rs", text, span(1, 9, 20));

    assert_eq!(texts(&shown), [MASK.to_owned(), format!("again {MASK}")]);
}

#[test]
fn a_minified_secret_line_with_too_many_words_gives_nothing() {
    let words: Vec<String> = (0..600)
        .map(|index| format!("word-number-{index}"))
        .collect();
    let text = format!("{}\n", words.join(" "));

    let result = snippet(&source("app.min.js", text.as_bytes(), span(1, 1, 2)));

    assert_eq!(result.unwrap_err(), NoCode::TooLarge);
}

#[test]
fn an_end_column_that_were_inclusive_would_not_leave_the_last_character() {
    // El relleno `=` no es parte de una palabra: solo lo alcanza el byte de margen.
    let text = "greet(abc=)\n";

    let shown = show("x.rs", text, span(1, 7, 10));

    assert_eq!(texts(&shown), [format!("greet({MASK})")]);
}

#[test]
fn in_a_workflow_only_fixed_words_and_names_of_secrets_are_shown() {
    let long = "9f86d081".repeat(5);
    let text = [
        "permissions:",
        "  id-token: write",
        "  secrets: inherit",
        "  token: ${{ secrets.DEPLOY_TOKEN }}",
        "  token: ${{ github.token }}",
        &format!("  token: {long}"),
        &format!("  token: ${{{{ secrets.X }}}}{long}"),
        &format!("  token: ${{{{ secrets.X || '{long}' }}}}"),
        "  password: hunter2hunter2",
        "  password: write hunter2hunter2",
        "  run: tool --password hunter2",
        &format!("  run: curl {} bob:hunter2 https://example.com", "-u"),
        "  - name: DB_PASSWORD",
        "    value: hunter2",
    ]
    .join("\n");

    let lines = super::whole(".github/workflows/ci.yml", text.as_bytes())
        .ok()
        .unwrap();

    let shown: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(shown[1], "  id-token: write");
    assert_eq!(shown[2], "  secrets: inherit");
    assert_eq!(shown[3], "  token: ${{ secrets.DEPLOY_TOKEN }}");
    assert_eq!(shown[4], "  token: ${{ github.token }}");
    for line in &shown[5..] {
        assert!(!line.contains(&long) && !line.contains("hunter2"), "{line}");
    }
}

#[test]
fn a_token_written_where_its_name_goes_is_not_shown() {
    // Construidos aquí: ninguno es una credencial.
    let tokens = [
        format!("{}{}", "ghp_", "Ab1".repeat(12)),
        format!("{}{}", "AKIA", "EXAMPLE".repeat(2)),
    ];
    for token in tokens {
        let text = format!(
            "a: ${{{{ secrets.{token} }}}}\n{token}: true\nid-token: write\ndeploy: ${{{{ secrets.DEPLOY_TOKEN }}}}"
        );
        let lines = super::whole(".github/workflows/ci.yml", text.as_bytes())
            .ok()
            .unwrap();
        assert!(lines.iter().all(|line| !line.text.contains(&token)));
        assert_eq!(lines[2].text, "id-token: write");
        assert_eq!(lines[3].text, "deploy: ${{ secrets.DEPLOY_TOKEN }}");
    }
}
