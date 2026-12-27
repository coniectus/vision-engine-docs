use super::*;
use std::time::{Duration, Instant};

const BASE: &str = "production/ads/page";
fn md(s: &str) -> String {
    clean(s, BASE)
}
#[track_caller]
fn same(source: &str, want: &str) {
    let got = md(source);
    assert_eq!(got, want, "\n--- source\n{source}\n--- got\n{got}\n---");
    assert_eq!(leaks(&got), [], "{got}");
    assert_eq!(md(&got), got, "cleaning twice changes the text");
}

#[test]
fn a_program_page_keeps_its_words() {
    let page = "import Card from '../../includes/card.md'\n\
        export const LINK = 'https://example.com/x';\n\
        export const Card2 = ({ title }) => (\n  <div>{title}</div>\n);\n\n\
        {/* a note */}\n\n<>\n  <Hero title=\"Build it\" description=\"Then share it.\" style={{ a: 1 }}>\n  </Hero>\n</>\n\n\
        Read{' '}<b>this</b> and [that]({LINK}).";
    let got = md(page);
    for word in ["**Build it**", "Then share it.", "Read **this** and"] {
        assert!(got.contains(word), "{word} in\n{got}")
    }
    for word in ["const", "=>", "style", "a note", "import", "{"] {
        assert!(!got.contains(word), "{word} in\n{got}")
    }
}
#[test]
fn comments_between_definitions_are_program() {
    same(
        "export const a = 'x';\n// Sits over media.\nconst b = {\n  c: 1\n};\n\nText.",
        "Text.",
    )
}
#[test]
fn markup_inside_program_strings_is_read() {
    let got = md("export const cards = [\n  { title: 'One', description: 'Get a <code>MeshPart</code> now.' },\n];\n");
    assert_eq!(got, "**One**\n\nGet a `MeshPart` now.")
}
#[test]
fn a_page_that_is_only_program_is_interactive() {
    let body = "  const x = [1, 2, 3].map((n) => n * 2);\n".repeat(60);
    let source = format!("export const Demo = () => {{\n{body}  return <Canvas run={{x}} />;\n}};\n\n<Demo />\n\nTry it.");
    let got = page(&source, BASE, &|_| None);
    assert!(got.interactive);
    assert_eq!(got.text, "Try it.");
    assert!(!page("Try it, `x => 1`.", BASE, &|_| None).interactive)
}
#[test]
fn parts_of_pages_are_put_in() {
    let part = |path: &str| (path == "includes/note").then_some("Costs {props.price} Robux.");
    let got = page(
        "import Note from '../../includes/note.md'\n\n<Note price=\"5\" />",
        BASE,
        &part,
    );
    assert_eq!(got.text, "Costs 5 Robux.")
}
#[test]
fn links_become_full_addresses() {
    same(
        "See [this](../games/start.md#top \"T\").",
        "See [this](https://create.roblox.com/docs/production/games/start#top).",
    );
    same("See [this][1] and [that][].\n\n[1]: ./a.md\n[that]: https://example.com/b", "See [this](https://create.roblox.com/docs/production/ads/a) and [that](https://example.com/b).");
    same(
        "<a href=\"/docs/x\">x <b>y</b></a>",
        "[x **y**](https://create.roblox.com/docs/x)",
    )
}
#[test]
fn entities_and_escapes_are_signs() {
    same(
        "A&nbsp;&amp; B &rarr; C &#8212; &quot;D&quot;",
        "A & B \u{2192} C \u{2014} \"D\"",
    );
    same("It costs \\$5 or \\{x\\}.", "It costs $5 or {x}.");
    same(
        "$\n\\textbf{P}_1 \\times t^{2}\n$\n\nIt costs $5 and $6.",
        "P\\_1 \u{d7} t^2\n\nIt costs $5 and $6.",
    );
    same("Use `&amp;` in code.", "Use `&amp;` in code.");
    same("A****B", "AB")
}
#[test]
fn formulas_are_words() {
    same(
        "$\\left(1-t\\right)^{3}\\textbf{P}+\\frac{a}{b}$",
        "(1-t)^3 P+a / b",
    )
}
#[test]
fn headings_stay_headings_only_where_they_can() {
    same("<div>\n\n## Title\n\n</div>\nText", "## Title\n\nText");
    same("- ### Item\n- two", "- **Item**\n- two");
    same("<h3>Title</h3>", "### Title")
}
#[test]
fn alerts_tabs_and_accordions() {
    same(
        "<Alert severity=\"warning\">\nTake care.\n</Alert>",
        "> [!WARNING]\n> Take care.",
    );
    same("<Alert>\nTake care.\n</Alert>", "> [!INFO]\n> Take care.");
    same(
        "<Tabs>\n<TabItem label=\"Mac\">\nOne.\n</TabItem>\n</Tabs>",
        "**Mac**\n\nOne.",
    );
    same("<BaseAccordion>\n<AccordionSummary>Why?</AccordionSummary>\n<AccordionDetails>So.</AccordionDetails>\n</BaseAccordion>", "**Why?**\n\nSo.")
}
#[test]
fn tables_lose_empty_rows_and_columns() {
    same(
        "<table><thead><tr><th>A</th><th></th><th>B</th></tr></thead><tbody><tr><td>1<br/>2</td><td></td><td>`x|y`</td></tr><tr><td></td><td></td><td></td></tr></tbody></table>",
        "| A | B |\n| --- | --- |\n| 1<br>2 | `x\\|y` |",
    );
    same(
        "| A | B |\n| --- | --- |\n| 1<br/>2 | `Class.Part` |",
        "| A | B |\n| --- | --- |\n| 1<br>2 | `Class.Part` |",
    )
}
#[test]
fn bare_names_read_like_words() {
    same(
        "Use Datatype.Content and Class.Part.Size|size, or Enum.KeyCode.A.",
        "Use Content and size, or Enum.KeyCode.A.",
    );
    same(
        "Use `Class.Part.Size|size` here.",
        "Use `Class.Part.Size|size` here.",
    )
}
#[test]
fn neighbouring_keys_stay_apart() {
    same("Press <kbd>W</kbd><kbd>A</kbd>.", "Press `W` `A`.");
    same("Press <kbd>`</kbd> now.", "Press `` ` `` now.")
}
#[test]
fn correct_texts_stay_as_they_are() {
    for text in [
        "The pattern `\"[%z\\x01-\\x7F\\xC2-\\xF4][\\x80-\\xBF]*\"`, which matches one.",
        "A `**` wildcard follows a `*` wildcard (for example, `A.*.**.X`).",
        "The ` key.",
        "Text\n\n```lua\n-- <Integer> {x} &amp; Class.Part\nlocal a = [[ <b> ]]\n```\n\nMore",
        "1. One\n\n   ```lua\n   print(1)\n   ```\n\n2. Two",
        "Values where a < b and b > c.",
    ] {
        assert_eq!(md(text), text)
    }
}

const FILE: &str = "https://prod.docsiteassets.roblox.com/assets";
#[test]
fn every_type_of_media_stays() {
    for (end, what) in [
        ("png", 0),
        ("jpg", 0),
        ("jpeg", 0),
        ("webp", 0),
        ("svg", 0),
        ("gif", 1),
        ("mp4", 2),
        ("webm", 2),
        ("mp3", 3),
        ("ogg", 3),
    ] {
        let want = format!("![A b]({FILE}/x/y.{end})");
        let tags = match what {
            0 | 1 => vec![format!("<img src=\"../../assets/x/y.{end}\" alt=\"A b\" />"), format!("![A b](/assets/x/y.{end})")],
            2 => vec![format!("<video controls src=\"/assets/x/y.{end}\" alt=\"A b\"></video>")],
            _ => vec![format!("<audio controls alt=\"A b\">\n<source src=\"../../assets/x/y.{end}\" type=\"audio/mpeg\">\n</audio>")],
        };
        for tag in tags {
            same(&tag, &want);
            let n = media(&md(&tag));
            assert_eq!(
                [n.pictures, n.animations, n.videos, n.sounds, n.youtube],
                [0, 1, 2, 3, 4].map(|i| usize::from(i == what)),
                "{tag}"
            )
        }
    }
}
#[test]
fn youtube_films_have_one_address() {
    for url in [
        "https://www.youtube-nocookie.com/embed/dVmnD5pn3QI?si=abc",
        "https://www.youtube.com/embed/dVmnD5pn3QI",
        "https://www.youtube.com/watch?v=dVmnD5pn3QI&amp;t=3",
    ] {
        let source = format!("<iframe width=\"560\" src=\"{url}\" title=\"YouTube video player\" allowfullscreen></iframe>");
        same(
            &source,
            "![](https://www.youtube-nocookie.com/embed/dVmnD5pn3QI)",
        );
        assert_eq!(media(&md(&source)).youtube, 1)
    }
}
#[test]
fn refused_media_leave_their_caption() {
    for url in [
        "https://example.com/assets/x.png",
        "http://prod.docsiteassets.roblox.com/assets/x.png",
        "https://prod.docsiteassets.roblox.com.example.com/assets/x.png",
        "https://prod.docsiteassets.roblox.com/assets/../x.png",
        "../../../assets/x.png",
        "/assets/../../x.png",
        "/assets/%2e%2e/x.png",
        "//example.com/assets/x.png",
        "/assets/x.exe",
        "javascript:alert(1)//assets/x.png",
        "data:image/png;base64,AA",
        "https://www.youtube.com/embed/short",
        "https://www.youtube.com/redirect?q=x",
    ] {
        let got = page(
            &format!("<img src=\"{url}\" alt=\"A cat\" />"),
            BASE,
            &|_| None,
        );
        assert_eq!(
            (got.text.as_str(), got.refused.len()),
            ("A cat", 1),
            "{url}"
        );
        assert_eq!(md(&format!("![A cat]({url})")), "A cat", "{url}")
    }
}
#[test]
fn media_stand_alone_or_in_their_place() {
    let p = |n: &str| format!("![]({FILE}/{n}.png)");
    let (a, b) = (p("a"), p("b"));
    let img = |n: &str| format!("<img src=\"/assets/{n}.png\" />");
    let (x, y) = (img("a"), img("b"));
    same(
        &format!("Text\n{x}\n{y}\nMore"),
        &format!("Text\n\n{a}\n\n{b}\n\nMore"),
    );
    same(&format!("Press {x} now."), &format!("Press {a} now."));
    same(
        &format!("| A | B |\n| --- | --- |\n| {x} | c |"),
        &format!("| A | B |\n| --- | --- |\n| {a} | c |"),
    );
    same(
        &format!("1. One\n{x}\n2. Two\n\n   {y}\n\n3. Three"),
        &format!("1. One\n\n   {a}\n\n2. Two\n\n   {b}\n\n3. Three"),
    );
    same(&format!("- {x}\n- c"), &format!("- {a}\n\n- c"))
}
#[test]
fn a_caption_is_shown_once() {
    let figure = |alt: &str| {
        format!("<figure>\n<img src=\"/assets/a.png\"{alt} />\n<figcaption>The **red** `Class.Part|parts`</figcaption>\n</figure>")
    };
    let named = format!("![]({FILE}/a.png \"caption\")\n\nThe **red** `Class.Part|parts`");
    for alt in ["", " alt=\"The red parts\"", " alt=\" the RED  parts. \""] {
        same(&figure(alt), &named)
    }
    let other = format!("![Mine]({FILE}/a.png)\n\nThe **red** `Class.Part|parts`");
    same(&figure(" alt=\"Mine\""), &other);
    assert_eq!(media(&named).pictures, 1);
    assert_eq!(plain(&named), "The red `parts`");
    same(
        "<img src=\"/assets/a.png\" />",
        &format!("![]({FILE}/a.png)"),
    );
    // One caption for two pictures names neither.
    let two = md("<figure><img src=\"/assets/a.png\" /><img src=\"/assets/b.png\" /><figcaption>Both</figcaption></figure>");
    assert!(!two.contains("caption\""), "{two}")
}
#[test]
fn first_bytes_tell_the_type() {
    use media::{format, Kind};
    let mp4 = |brand: &str| [b"\0\0\0\x20ftyp", brand.as_bytes(), b"\0\0\0\0"].concat();
    let riff = |kind: &str| [b"RIFF\x10\0\0\0", kind.as_bytes(), b"fmt "].concat();
    for (bytes, kind, name) in [
        (b"ID3\x04\0".to_vec(), Kind::Sound, "audio/mpeg"),
        (vec![0xff, 0xfb, 0x90, 0x64], Kind::Sound, "audio/mpeg"),
        (b"OggS\0\x02".to_vec(), Kind::Sound, "audio/ogg"),
        (riff("WAVE"), Kind::Sound, "audio/wav"),
        (mp4("M4A "), Kind::Sound, "audio/mp4"),
        (mp4("isom"), Kind::Video, "video/mp4"),
        (mp4("qt  "), Kind::Video, "video/quicktime"),
        (vec![0x1a, 0x45, 0xdf, 0xa3, 1], Kind::Video, "video/webm"),
        (b"\x89PNG\r\n\x1a\n\0".to_vec(), Kind::Picture, "image/png"),
        (vec![0xff, 0xd8, 0xff, 0xe0], Kind::Picture, "image/jpeg"),
        (riff("WEBP"), Kind::Picture, "image/webp"),
        (b"GIF89a\x01".to_vec(), Kind::Animation, "image/gif"),
        (
            b"<?xml version=\"1.0\"?>\n<!-- a --><svg xmlns=\"x\">".to_vec(),
            Kind::Picture,
            "image/svg+xml",
        ),
    ] {
        assert_eq!(format(&bytes), Some((kind, name)), "{name}")
    }
    for bytes in [
        &b"<!DOCTYPE html><html><svg></svg>"[..],
        b"<html><svg>",
        b"{\"error\":1}",
        b"MZ\x90\0",
        b"\0\0\0\x20",
        b"RIFF",
        &[0xff, 0xff, 0xff, 0xff],
        b"",
    ] {
        assert_eq!(format(bytes), None, "{bytes:?}")
    }
}
#[test]
fn plain_text_has_no_markup() {
    let text = md("> x\n\n**Bold** `Class.Part.Size|size` in [a page](/docs/a) ![pic](/assets/a.png)\n\n| A | B |\n| --- | --- |\n| 1<br/>2 | c |");
    let got = plain(&text);
    assert!(got.contains("Bold `size` in a page"), "{got}");
    let target = |_: &str, name: &str| (name == "Part").then(|| "class-Part.md".to_string());
    assert_eq!(
        linked_names(
            "A `Class.Part.Size|size`, a `Class.Other` and `x`.",
            &target
        ),
        "A [`size`](class-Part.md), a `Other` and `x`."
    );
    assert!(
        !["![", "](", "**", "<br>", "Class."]
            .iter()
            .any(|s| got.contains(s)),
        "{got}"
    );
    assert_eq!(
        line(&format!("![]({FILE}/a.png)\n\nFirst\nsecond.\n\nThird.")),
        "First second."
    );
    assert_eq!(
        plain("```lua\nlocal a = b[1] * 2\n```"),
        "local a = b[1] * 2"
    )
}

fn random(state: &mut u64) -> usize {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 8) as usize
}
#[test]
fn hostile_texts_end_without_a_panic() {
    let bits = [
        "<",
        ">",
        "</",
        "/>",
        "{",
        "}",
        "[",
        "]",
        "](",
        ")",
        "![",
        "`",
        "```",
        "~~~\n",
        "\n",
        "\n\n",
        "    ",
        "- ",
        "1. ",
        "|",
        " | ",
        "\\",
        "&",
        "&amp;",
        "&lt;",
        "$",
        "\\text{",
        "*",
        "**",
        "****",
        "#",
        "## ",
        "<b>",
        "</b>",
        "<table>",
        "<tr>",
        "<td>",
        "</td>",
        "<img src=\"",
        "\"",
        "'",
        "<!--",
        "-->",
        "<figure>",
        "<figcaption>",
        "export const a = ",
        "import x from ",
        "=> ",
        "{' '}",
        "{/*",
        "*/}",
        "//",
        "Class.",
        "Class.Part|",
        "Enum.",
        "\u{1}",
        "\u{2}",
        "\u{1}0\u{1}",
        "\u{e9}",
        "\u{1f600}",
        "a",
        "word ",
        "<Tabs title={",
        "src=",
        "../",
        "/assets/a.png",
        "[a]: /b\n",
        "> ",
        "<br/>",
        "<svg>",
        "<style>",
        "\r\n",
        "\t",
        "\0",
        "<li>",
        "<ul>",
        "rowspan=\"9\"",
    ];
    for seed in 1..=3000u64 {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let len = random(&mut state) % 60;
        let text: String = (0..len)
            .map(|_| bits[random(&mut state) % bits.len()])
            .collect();
        let ran = std::panic::catch_unwind(|| {
            let got = md(&text);
            plain(&got);
            line(&got);
            media(&got);
            names(&got);
            leaks(&got);
            assert!(!got.contains(['\u{1}', '\u{2}']), "a mark is left");
        });
        assert!(ran.is_ok(), "seed {seed}: {text:?}")
    }
}
/// 1 MB each. The limit for a build without optimization is ten times that of a release build.
#[test]
fn large_hostile_texts_end_in_time() {
    let limit = Duration::from_secs(if cfg!(debug_assertions) { 10 } else { 1 });
    let bits = [
        "<",
        "[",
        "{",
        "`",
        "![",
        "](",
        "<a ",
        "<b>",
        "{'",
        "<!--",
        "<table><tr><td>",
        "- ",
        "> ",
        "**",
        "$",
        "\\",
        "&",
        "| ",
        "(",
        "[a](",
        "<Tabs a={",
        "export const a = {\n",
        "\n\n```\n",
        "[a][",
        "a` ",
        "Class.A.",
        "![a](/assets/",
        "<div>\n",
        "<img src=\"",
        "{/*",
        "`a\n",
        "<ul><li>",
        "x",
    ];
    std::thread::scope(|scope| {
        for start in 0..4 {
            scope.spawn(move || {
                for bit in bits.iter().skip(start).step_by(4) {
                    let text = bit.repeat(1_000_000 / bit.len());
                    let start = Instant::now();
                    let got = md(&text);
                    let read = start.elapsed();
                    plain(&got);
                    media(&got);
                    names(&got);
                    let all = start.elapsed();
                    if std::env::var_os("VW_TIMES").is_some() {
                        println!("{bit:?} {read:?} {all:?}")
                    }
                    assert!(all < limit, "{bit:?} took {all:?}, cleaning {read:?}")
                }
            });
        }
    })
}
