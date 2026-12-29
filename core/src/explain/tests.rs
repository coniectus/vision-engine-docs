use super::*;
use std::sync::LazyLock;

static LIBRARY: LazyLock<Catalog> = LazyLock::new(crate::search::tests::library);

/// The small library of the tests has no sentences, so these are told to it.
static TOLD: LazyLock<Catalog> = LazyLock::new(|| {
    crate::search::tests::library_with(|docs| {
        for page in docs {
            match (page.kind.as_str(), page.name.as_str()) {
                ("class", "DataStoreService") => {
                    page.summary = "It can only be used by the server.".into()
                }
                ("class", "Players") => {
                    for m in page.members.iter_mut().filter(|m| m.name == "LocalPlayer") {
                        m.description = "This property is only defined for LocalScripts.".into()
                    }
                }
                ("datatype", "Instance") => {
                    for m in page.members.iter_mut().filter(|m| m.name == "new") {
                        let say = |summary: &str| crate::creator_docs::DocParam {
                            summary: summary.into(),
                            ..Default::default()
                        };
                        m.parameters =
                            vec![say("The class."), say("It is not recommended to use it.")]
                    }
                }
                _ => (),
            }
        }
    })
});
fn told(text: &str) -> Value {
    TOLD.explain(text, "").unwrap()
}
fn on(text: &str, side: &str) -> Value {
    LIBRARY.explain(text, side).unwrap()
}
fn list<'a>(v: &'a Value, key: &str) -> Vec<(u64, &'a str)> {
    let all = v[key].as_array().unwrap().iter();
    all.map(|m| (m["line"].as_u64().unwrap(), m["text"].as_str().unwrap()))
        .collect()
}
fn said(text: &str) -> Vec<String> {
    list(&on(text, ""), "lines")
        .into_iter()
        .map(|l| l.1.to_string())
        .collect()
}

#[test]
fn a_mistake_is_shown_where_it_has_to_be_repaired() {
    for (text, line, says) in [
        (
            "local function open()\n\tprint(1)\n\nprint(2)",
            1,
            "`function` block is never closed",
        ),
        (
            "print(1)\nlabel.Text = string.upper(\"a\"\nprint(2)",
            2,
            "`(` opened here",
        ),
        ("local t = {\n\tA = 1\n\tB = 2,\n}", 2, "comma"),
        ("local t = {\n\tA = 1,\n", 1, "`{` opened here"),
        ("if a = 1 then\nend", 1, "write `==`"),
        ("if a\n\tprint(1)\nend", 1, "needs `then`"),
        ("for i = 1, 5\n\tprint(i)\nend", 1, "needs `do`"),
        ("local s = \"open\nprint(s)", 1, "never closed"),
        (
            "if a then\n\tb()\nelse if c then\n\td()\nend",
            3,
            "`elseif` as one word",
        ),
        ("if a != b then\nend", 1, "`~=`"),
        ("if a && b then\nend", 1, "`and`"),
        ("local end = 1", 1, "reserved word"),
        ("print(1)\nend", 2, "extra `end`"),
        ("// a remark", 1, "start with `--`"),
        // Brackets inside a remark or a text are no brackets.
        (
            "--[[ ( ]]\nlocal a = [[ { ]]\nlocal b = f(1",
            3,
            "`(` opened here",
        ),
        (
            "local part = script.Parent\npart.Touched:Conect(print)",
            2,
            "`Connect`",
        ),
        (
            "local h = x:FindFirstChildOfClass(\"Humanoid\")\nh.WalkSpead = 1",
            2,
            "`WalkSpeed`",
        ),
        (
            "local p = Instance.new(\"Parth\")",
            1,
            "no class named \"Parth\"",
        ),
        (
            "local p = Instance.new(\"Players\")",
            1,
            "cannot be created",
        ),
        ("local P = game:GetService(\"Player\")", 1, "\"Players\""),
        ("local m = Enum.Material.Neo", 1, "`Enum.Material.Neon`"),
        ("local m = Enum.Materal", 1, "`Enum.Material`"),
        ("print(math.randon(1, 6))", 1, "`math.random`"),
        (
            "local d = workspace.FindFirstChild(\"Door\")",
            1,
            "Use a colon",
        ),
        (
            "local p = Instance.new(\"Part\")\nlocal r = p:Destroy()",
            2,
            "gives back nothing",
        ),
    ] {
        let found = on(text, "");
        let found = list(&found, "mistakes");
        assert!(
            found.len() == 1 && found[0].0 == line && found[0].1.contains(says),
            "{text}\n{found:?}"
        );
    }
}

#[test]
fn a_script_that_works_has_no_mistake() {
    for text in [
        "",
        "-- only a remark",
        "local door = workspace.Door\ndoor.Handle.Transparency = 0.5\ndoor.Shine.Value = 3",
        "local Tools = require(script.Parent.Tools)\nTools.Anything(1)\nTools.x.y.z = 2",
        "local v = script.Parent.Value\nv.Changed:Connect(function(new) print(new) end)",
        "local f = workspace:FindFirstChild(\"F\")\nif f and f:IsA(\"BasePart\") then f.Anchored = true end",
        "local part = Instance.new(\"Part\")\npart = nil\npart.Whatever = 1",
        // The script's own names win over the built-in ones.
        "function print() end\nmath = {}\nmath.anything()\nprint()",
        "local math = {}\nmath.anything()",
        "for _, p in game:GetService(\"Players\"):GetPlayers() do print(p.Name) end",
    ] {
        let found = on(text, "");
        assert_eq!(list(&found, "mistakes"), [], "{text}");
    }
}

#[test]
fn every_kind_of_line_gets_a_plain_sentence() {
    for (text, wanted) in [
        (
            "local Players = game:GetService(\"Players\")",
            "`Players` gets the Players service.",
        ),
        (
            "local p = Instance.new(\"Part\", workspace)",
            "`p` gets a new Part placed inside the Workspace.",
        ),
        (
            "local a = b or 5",
            "`a` gets `b`, or 5 if that is nil or false.",
        ),
        (
            "local a, b",
            "Makes the local variables `a`, `b`, with no value yet.",
        ),
        (
            "local a = script.Parent",
            "`a` gets the object this script is inside.",
        ),
        (
            "while true do end",
            "Repeats the lines inside forever, until something stops the loop or the script.",
        ),
        (
            "for i = 10, 1, -1 do end",
            "Repeats the lines inside with `i` counting from 10 to 1, stepping by minus 1.",
        ),
        (
            "for _, v in ipairs(list) do end",
            "Goes through every item in `list`, with `v` as the item.",
        ),
        ("print(\"hi\")", "Shows \"hi\" in the Output window."),
        (
            "warn(`no {x}`)",
            "Shows the text \"no {x}\" (braces filled in) in the Output window as a warning.",
        ),
        (
            "local part = Instance.new(\"Accessory\")\npart.Parent = nil",
            "Takes `part` out of the game's tree of objects.",
        ),
        (
            "return {}",
            "Gives an empty table to any script that requires this module.",
        ),
        ("local function f() return end", "Stops the function here."),
        ("local s = 0\ns += 2", "Adds 2 to `s`."),
        (
            "local f = workspace:FindFirstChild(\"Door\")",
            "`f` gets the child named \"Door\" of the Workspace, or nil if there is none.",
        ),
        ("local s = \"take a Orange\"", "`s` gets \"take a Orange\"."),
        (
            "local s = Instance.new(\"Accessory\")",
            "`s` gets a new Accessory.",
        ),
        (
            "local s = Instance.new(\"Atmosphere\")",
            "`s` gets a new Atmosphere.",
        ),
        (
            "local s = workspace:FindFirstChildWhichIsA(\"Accessory\")",
            "`s` gets the first child of the Workspace that is an Accessory, or nil.",
        ),
    ] {
        let said = said(text);
        assert!(
            said.iter().any(|s| s.starts_with(wanted)),
            "{text}\n{said:#?}"
        );
    }
}

#[test]
fn an_event_says_when_it_runs_and_what_it_hands_over() {
    let text = "local pad = Instance.new(\"Part\")\npad.Touched:Connect(function(hit)\n\tprint(hit.Name)\nend)";
    let found = on(text, "");
    let line = &found["lines"][1];
    let says = line["text"].as_str().unwrap();
    assert!(says.starts_with("Each time the Touched event of `pad` fires, runs the function on lines 2 to 4. `hit` is the otherPart (a BasePart)."), "{says}");
    let pages = line["pages"].as_array().unwrap();
    assert!(
        pages.contains(&json!({"kind":"class","name":"BasePart","member":"Touched"})),
        "{pages:?}"
    );
    // A function given by name is explained where it is written.
    let text = "local function hit(part)\n\tprint(part)\nend\nworkspace.Pad.Touched:Connect(hit)";
    assert!(
        said(text)[0].contains("runs each time BasePart.Touched fires (connected on line 4)")
            || said(text)[0].contains("the Touched event fires (connected on line 4)"),
        "{:?}",
        said(text)
    );
}

#[test]
fn what_roblox_replaced_names_what_to_use_now() {
    let found = on("local v = Instance.new(\"BodyVelocity\")", "");
    let old = &found["old"][0];
    assert_eq!(
        (&old["line"], &old["name"]),
        (&json!(1), &json!("BodyVelocity"))
    );
    let found = on(
        "local p = Instance.new(\"Part\")\np.Touched:connect(print)",
        "",
    );
    assert_eq!(found["old"][0]["now"], "RBXScriptSignal.Connect");
    assert_eq!(list(&found, "mistakes"), []);
}

#[test]
fn nothing_after_a_grammar_error_is_guessed() {
    let found = on("local a = 1\nlocal b = = 2\nmath.randon()\nlocal c = 3", "");
    assert_eq!(list(&found, "lines"), [(1, "`a` gets 1.")]);
    assert_eq!(list(&found, "mistakes").len(), 1);
}

#[test]
fn a_script_cut_anywhere_never_breaks_it() {
    const WHOLE: &str = "local Players = game:GetService(\"Players\")\r\nlocal größe = {1, a = 'é', [2] = `{x}ß`}\nif größe[1] ~= #größe then\n\tfor i, v in pairs(größe) do v:Destroy() end\nelseif not x then repeat x += 1 until x > 2\nelse --[==[ ü ]==]\n\tlocal f: (number) -> string? = function(...) return ... end\nend\nPlayers.PlayerAdded:Connect(function(p) p.leaderstats.Ä.Value //= 2 end)\n";
    assert_eq!(
        list(&on(WHOLE, ""), "mistakes").len(),
        1,
        "a letter outside ASCII is no name"
    );
    let cuts: Vec<_> = (0..WHOLE.len())
        .filter(|n| WHOLE.is_char_boundary(*n))
        .collect();
    std::thread::scope(|s| {
        for part in cuts.chunks(cuts.len().div_ceil(3)) {
            s.spawn(move || {
                for end in part {
                    on(&WHOLE[..*end], ["server", "client", "?"][end % 3]);
                    on(&WHOLE[*end..], "");
                }
            });
        }
    });
}
#[test]
fn giant_and_strange_scripts_never_break_it() {
    let deep = |open: &str, close: &str| {
        format!("local a = {}1{}", open.repeat(90_000), close.repeat(90_000))
    };
    for text in [
        "\0\u{1}\u{7f}".to_string(),
        "\u{feff}print(1)".into(),
        "\u{202e}print(1)".into(),
        "\"".into(),
        "[[".into(),
        "--[[".into(),
        "local s = \"\\".into(),
        "local s = \"\\0\\255\"".into(),
        "\n".repeat(100_000),
        deep("(", ")"),
        deep("{", "}"),
        format!("local a = 1{}", " + 1".repeat(40_000)),
        format!("local a = {}1", "-".repeat(100_000)),
        format!("local a = {}1", "not ".repeat(40_000)),
        "if a then ".repeat(15_000),
        format!("local a = b{}", ".c".repeat(90_000)),
        format!("local a = b{}", "()".repeat(90_000)),
    ] {
        on(&text, "server");
    }
    let long = LIBRARY.explain(&"a".repeat(LONGEST + 1), "").unwrap_err();
    assert_eq!(long.code, "long");
}

/// The words of the terms are true: what a person pastes here stays on the computer.
#[test]
fn a_script_never_leaves_the_computer() {
    struct Nobody;
    impl crate::fetch::Network for Nobody {
        fn get(&self, url: &str, _: &std::sync::atomic::AtomicU8) -> Result<Vec<u8>, ApiError> {
            panic!("asked for {url}")
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.sqlite");
    let api = crate::api::Api::with_network(&path, std::sync::Arc::new(Nobody)).unwrap();
    const MARK: &str = "zq_only_in_this_script";
    let text = format!("local {MARK} = game:HttpGet(\"https://example.com\")\nprint({MARK})");
    let found = api.call("explain", json!({"text": text}), |_| {}).unwrap();
    assert_eq!(found["lines"].as_array().unwrap().len(), 2);
    drop(api);
    // Nor is it written into the library or beside it.
    for file in std::fs::read_dir(dir.path()).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        assert!(!bytes.windows(MARK.len()).any(|w| w == MARK.as_bytes()));
    }
}

#[test]
fn what_belongs_to_the_screen_of_a_player_is_no_work_for_the_server() {
    for text in [
        "local gui = game:GetService(\"StarterGui\")\ngui:SetCore(\"SendNotification\", {Title = \"Hello\"})",
        "local view = 1\nlocal camera = workspace.CurrentCamera",
        "local Players = game:GetService(\"Players\")\nPlayers.PlayerAdded:Connect(function(player) local mouse = player:GetMouse() end)",
    ] {
        let found = on(text, "server");
        let mistakes = list(&found, "mistakes");
        assert_eq!(mistakes.len(), 1, "{text}\n{mistakes:?}");
        assert_eq!(mistakes[0].0, 2);
        assert!(mistakes[0].1.contains("only works on the client"));
        for side in ["client", ""] {
            assert_eq!(list(&on(text, side), "mistakes"), [], "{text}");
        }
    }
}

#[test]
fn a_script_that_needs_both_sides_is_found_without_being_asked() {
    let server = "local store = game:GetService(\"DataStoreService\"):GetDataStore(\"Coins\")";
    let client = "local player = game:GetService(\"Players\").LocalPlayer";
    let found = told(&format!("{server}\n{client}"));
    let mistakes = list(&found, "mistakes");
    assert_eq!((mistakes.len(), mistakes[0].0), (1, 2), "{mistakes:?}");
    assert!(mistakes[0].1.contains("in line 1 only works on the server"));
    assert!(found["only"].is_null());
    // One side alone is said, and is no mistake.
    let found = told(client);
    assert_eq!(list(&found, "mistakes"), []);
    let only = found["only"]["text"].as_str().unwrap();
    assert!(only.contains("a LocalScript") && only.contains("line 1"));
    // A module or a script that asks where it runs can hold both.
    for end in [
        "return {}",
        "print(game:GetService(\"RunService\"):IsServer())",
    ] {
        let found = told(&format!("{server}\n{client}\n{end}"));
        assert_eq!(list(&found, "mistakes"), [], "{end}");
        assert!(found["only"].is_null());
    }
}

#[test]
fn a_value_of_the_wrong_kind_is_found_and_a_doubtful_one_is_not() {
    for (text, says) in [
        (
            "local part = workspace.Part\npart.Anchored = \"yes\"",
            "takes true or false",
        ),
        (
            "local f = Instance.new(\"Frame\")\nf.Size = \"big\"",
            "takes a UDim2",
        ),
        (
            "local a = 1\nscript.Parent.Parent = \"Door\"",
            "takes an object",
        ),
        (
            "local part = game.Workspace.Part\npart.anchored = true",
            "`Anchored`",
        ),
    ] {
        let found = on(text, "");
        let mistakes = list(&found, "mistakes");
        assert!(
            mistakes.len() == 1 && mistakes[0].0 == 2 && mistakes[0].1.contains(says),
            "{text}\n{mistakes:?}"
        );
    }
    for text in [
        "local part = workspace.Part\npart.Anchored = other()",
        "local part = Instance.new(\"Part\")\npart.Size = Vector3.new(1, 1, 1)",
        "local label = Instance.new(\"TextLabel\")\nlabel.Text = 5",
        "local part = workspace.Part\npart.Parent = nil",
    ] {
        assert_eq!(list(&on(text, ""), "mistakes"), [], "{text}");
    }
}

#[test]
fn the_second_value_of_a_new_object_gets_its_own_advice() {
    let found = told("local p = Instance.new(\"Part\", workspace)");
    let old = &found["old"][0];
    assert!(old["now"].is_null() && old["name"] == "");
    assert!(old["text"].as_str().unwrap().contains("Set `Parent`"));
}

#[test]
fn a_misspelled_part_of_a_service_is_found_and_a_child_is_not() {
    for (text, near) in [
        (
            "game:GetService(\"Players\").PlayerAdedd:Connect(print)",
            "PlayerAdded",
        ),
        (
            "local p = game:GetService(\"Players\").LoclaPlayer",
            "LocalPlayer",
        ),
        (
            "local all = game:GetService(\"Players\"):GetPlayesr()",
            "GetPlayers",
        ),
    ] {
        let found = on(text, "");
        let mistakes = list(&found, "mistakes");
        assert!(
            mistakes.len() == 1 && mistakes[0].1.contains(near),
            "{text}\n{mistakes:?}"
        );
    }
    for text in [
        "local a = workspace.Lobby.Door",
        "local a = workspace.Terrains",
        "local a = game:GetService(\"ReplicatedStorage\").Remotes.Buy",
        "local a = game:GetService(\"Players\").Bob",
    ] {
        assert_eq!(list(&on(text, ""), "mistakes"), [], "{text}");
    }
}

#[test]
fn a_type_of_the_script_wins_over_a_class_of_the_same_name() {
    let text = "export type DataStore = { key: string }\nlocal function new(): DataStore\n\tlocal self = {} :: DataStore\n\tself.key = \"a\"\n\treturn self\nend\nlocal store: DataStore = new()\nstore.key = \"b\"";
    assert_eq!(list(&on(text, ""), "mistakes"), []);
}
