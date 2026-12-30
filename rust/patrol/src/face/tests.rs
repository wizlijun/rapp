use super::*;

/// Tony A as the spec's example card (§2.2), sealed fields left out.
pub(crate) fn tony() -> Value {
    json!({
        "v": 1, "id": "hf-abcdefgh", "device": "591813612", "names": [{"name": "托尼 A", "from": "2026-12-30"}], "status": "draft", "version": 1,
        "style": {"key": "squad-3d-v1"},
        "body": {"sex": "male", "age": [30, 35], "origin": "east_asia", "skin": 4, "undertone": "warm", "face_shape": "square",
            "eyes": "medium, dark brown, monolid", "height": "short", "build": "sturdy", "frame": "medium"},
        "slow": {"hair": {"silhouette": "buzz cut", "color": "black"}, "facial_hair": null, "glasses": null,
            "mark": {"kind": "scar", "where": "left brow", "how": "thin, pale"}, "emblems": ["a palm-sized bipedal robot sitting on the left shoulder"]},
        "color": "#7B4FB0", "bearing": "quiet smile, direct gaze"
    })
}

/// 小布, sealed: blue, a side part, a hairpin, tall and lean.
pub(crate) fn xiaobu() -> Value {
    let mut c = tony();
    c["id"] = json!("hf-xiaobu22");
    c["device"] = json!("183996212");
    c["names"] = json!([{"name": "小布", "from": "2026-12-28"}]);
    c["status"] = json!("sealed");
    c["color"] = json!("#2F6FB5");
    c["slow"]["hair"] = json!({"silhouette": "side part", "color": "brown"});
    c["slow"]["mark"] = json!({"kind": "hairpin"});
    c["slow"]["emblems"] = json!(["a clipboard"]);
    c["body"]["height"] = json!("tall");
    c["body"]["build"] = json!("lean");
    c
}

const SEVEN: [&str; 7] = ["#2F6FB5", "#2F5D3A", "#7A5230", "#C0392B", "#1F9AA0", "#D9772B", "#D9A520"];

#[test]
fn the_spec_card_is_a_card() {
    assert_eq!(check(&tony()), Ok(()));
    let bad = |f: &dyn Fn(&mut Value), why: &str| {
        let mut c = tony();
        f(&mut c);
        let e = check(&c).unwrap_err();
        assert!(e.contains(why), "{e} / {why}");
    };
    bad(&|c| c["slow"]["hair"]["silhouette"] = json!(""), "slow.hair.silhouette");
    bad(&|c| c["color"] = json!("purple"), "#RRGGBB");
    bad(&|c| c["status"] = json!("done"), "status");
    bad(&|c| c["names"] = json!([]), "names");
    bad(&|c| c["body"]["skin"] = json!(11), "skin");
    bad(&|c| c["body"]["age"] = json!([40, 30]), "age");
    bad(&|c| c["slow"]["emblems"] = json!([]), "emblems");
    bad(&|c| c["slow"]["emblems"] = json!(["a", "b", "c"]), "emblems");
    bad(&|c| c["id"] = json!("591813612"), "id");
    bad(&|c| c["color"] = json!("#8A8A8A"), "灰");
    bad(&|c| c["color"] = json!("#000010"), "太暗");
}

#[test]
fn hues_as_the_round_table_has_them() {
    let (h, s, _) = hue_sat("#FF0000").unwrap();
    assert_eq!((h.round(), s), (0.0, 1.0));
    assert_eq!(hue_sat("#00FF00").unwrap().0.round(), 120.0);
    assert_eq!(hue_sat("#7B4FB0").unwrap().0.round(), 267.0);
    assert!(hue_sat("#8A8A8A").unwrap().1 < GREY, "the Recruit's grey is no colour");
    assert_eq!(hue_sat("#12345"), None);
    assert_eq!(hue_gap(350.0, 10.0), 20.0);
    assert_eq!(hue_gap(10.0, 200.0), 170.0);
}

#[test]
fn a_main_colour_keeps_away_from_the_seven() {
    let taken: Vec<String> = SEVEN.iter().map(|c| c.to_string()).chain(["#8A8A8A".to_string()]).collect();
    let c = pick_color(&taken).unwrap();
    assert_eq!(check_color(&c), Ok(()), "{c}");
    let h = hue_sat(&c).unwrap().0;
    for t in SEVEN {
        assert!(hue_gap(h, hue_sat(t).unwrap().0) >= AWAY, "{c} near {t}");
    }
    assert_eq!(pick_color(&taken), Some(c), "the same colours, the same answer");
    assert_eq!(pick_color(&[]).map(|c| hue_sat(&c).unwrap().0.round()), Some(270.0), "nothing taken: a purple");
    let full: Vec<String> = (0..12).map(|i| hex_of(f64::from(i * 30), 0.6, 0.5)).collect();
    assert_eq!(pick_color(&full), None, "every 30°: no room");
}

/// 峻哥 12-30 (F0): two main colours are told apart when their hues are 30° apart or their lightness 0.12 apart.
#[test]
fn near_in_hue_but_apart_in_lightness() {
    let base = hex_of(200.0, 0.5, 0.40);
    let (h0, _, l0) = hue_sat(&base).unwrap();
    let near = |c: &str| clashes(&json!({"color": c}), &[], &[("小布".into(), base.clone())]);
    // 20° and 0.15 lighter: told apart.
    let light = hex_of(220.0, 0.5, 0.55);
    let (h, _, l) = hue_sat(&light).unwrap();
    assert!(hue_gap(h, h0) < AWAY && (l - l0).abs() >= LIGHT_AWAY, "{light}");
    assert!(near(&light).is_empty(), "{:?}", near(&light));
    // 20° and only 0.05 lighter: too near, and it says both and what is wanted.
    let close = hex_of(220.0, 0.5, 0.45);
    let why = near(&close);
    assert_eq!(why, ["主色和小布太近：色相只差 20°，明度只差 0.05；要色相差 30° 以上，或者明度差 0.12 以上"], "{close}");
    // 40° apart in hue, the same lightness: told apart.
    assert!(near(&hex_of(240.0, 0.5, 0.40)).is_empty());
    assert_eq!(color_clash("小布", &base, &base).map(|_| ()), Some(()), "the same colour");
}

/// The seven cards of F0 (sotvault `2026-12-30-host-face/cards/`): by hue alone six pairs were too near; with lightness three.
#[test]
fn the_seven_by_hue_or_lightness() {
    let seven = [("小布", "#2F6FB5"), ("森·太一", "#2F5D3A"), ("老布", "#7A5230"), ("小红B", "#C0392B"), ("老庇", "#1F9AA0"), ("高桥·健二", "#D9772B"), ("小三", "#D9A520")];
    let mut near = Vec::new();
    for (i, (a, ca)) in seven.iter().enumerate() {
        for (b, cb) in &seven[i + 1..] {
            if color_clash(b, ca, cb).is_some() {
                near.push(format!("{a}×{b}"));
            }
        }
    }
    assert_eq!(near, ["小布×老庇", "小红B×高桥·健二", "高桥·健二×小三"]);
}

/// The seven of F0 as cards: each one's device, colour and the points that tell them apart (sotvault
/// `2026-12-30-host-face/cards/`, shortened).
fn the_seven() -> Vec<Value> {
    [
        ("183996212", "小布", "#2F6FB5", "spiky", "none", "a headset", "medium", "lean"),
        ("250068177", "森·太一", "#2F5D3A", "swept back to one side", "none", "a tube on the back", "tallest", "lean"),
        ("297283213", "老布", "#7A5230", "slicked back", "none", "brass keys", "medium", "stocky"),
        ("343758121", "小红B", "#C0392B", "long waves", "white streak", "headphones", "short", "slim"),
        ("462920235", "老庇", "#1F9AA0", "buzz", "none", "goggles", "tall", "burly"),
        ("537063009", "高桥·健二", "#D9772B", "high bun", "big earring", "a drone", "medium-short", "athletic"),
        ("785642303", "小三", "#D9A520", "chin bob", "none", "a pencil", "shortest", "petite"),
    ]
    .into_iter()
    .map(|(device, name, color, hair, mark, emblem, height, build)| {
        let mut c = draft_of(tony());
        c["device"] = json!(device);
        c["names"] = json!([{"name": name, "from": "2026-12-28"}]);
        c["color"] = json!(color);
        c["slow"]["hair"]["silhouette"] = json!(hair);
        c["slow"]["mark"] = if mark == "none" { Value::Null } else { json!({"kind": mark}) };
        c["slow"]["emblems"] = json!([emblem]);
        (c["body"]["height"], c["body"]["build"]) = (json!(height), json!(build));
        c
    })
    .collect()
}

/// 森·太一 12-31: the owner settled the seven of F0 (colours kept, told apart by marks and hair), so a colour too near
/// between two of them is said, not refused; every two of them can be drafted, settled or still drafting.
#[test]
fn the_seven_draft_each_with_each() {
    let seven = the_seven();
    for a in &seven {
        for b in &seven {
            if a["device"] == b["device"] {
                continue;
            }
            let mut there = b.clone();
            (there["id"], there["status"]) = (json!(new_id(b["device"].as_str().unwrap().as_bytes())), json!("picked"));
            let doc = put(&json!(null), &there);
            let me = a["device"].as_str().unwrap();
            let (_, card) = draft_into(&doc, a.clone(), me, &[], NOW, b"s").unwrap_or_else(|e| panic!("{} with {}: {e:?}", a["names"][0]["name"], b["names"][0]["name"]));
            let noted = card["drafted"]["noted"].as_array().map(Vec::len).unwrap_or(0);
            let near = color_clash("", a["color"].as_str().unwrap(), b["color"].as_str().unwrap()).is_some();
            assert_eq!(noted, usize::from(near), "{card}");
            if near {
                let n = card["drafted"]["noted"][0].as_str().unwrap();
                assert!(n.starts_with("东家定过，照收：主色和") && n.contains("色相只差"), "{n}");
            }
        }
    }
    // All seven one after another, the others still drafting: none refused, three pairs said.
    let mut doc = json!(null);
    let mut said = 0;
    for (i, c) in seven.iter().enumerate() {
        let (d, card) = draft_into(&doc, c.clone(), c["device"].as_str().unwrap(), &[], NOW, format!("s{i}").as_bytes()).unwrap();
        said += card["drafted"]["noted"].as_array().map_or(0, Vec::len);
        doc = d;
    }
    assert_eq!((cards(&doc).len(), said), (7, 3));
    // Their packs' colours given by hand (`--avoid`) are the same seven colours.
    let packs: Vec<(String, String)> = seven[1..].iter().map(|c| (name_of(c), c["color"].as_str().unwrap().to_string())).collect();
    let (_, card) = draft_into(&json!(null), seven[0].clone(), "183996212", &packs, NOW, b"s").unwrap();
    assert_eq!(card["drafted"]["noted"].as_array().unwrap().len(), 1, "小布 × 老庇");
}

/// Only the seven, each with the colour the owner settled: a new Host near one of them is refused as before, and one of
/// the seven gone off its own colour is too.
#[test]
fn a_new_host_near_the_seven_is_refused() {
    let seven = the_seven();
    let mut doc = json!(null);
    for (i, c) in seven.iter().enumerate() {
        let mut c = c.clone();
        (c["id"], c["status"]) = (json!(new_id(format!("{i}").as_bytes())), json!("sealed"));
        doc = put(&doc, &c);
    }
    let mut new = draft_of(three());
    new["color"] = json!("#3A78C0");
    match draft_into(&doc, new, "591813612", &[], NOW, b"s") {
        Err(Fail::Clash(why)) => {
            assert!(why.iter().any(|w| w.contains("主色和小布太近")), "{why:?}");
            assert!(!why.iter().any(|w| w.contains("东家定过")), "{why:?}");
        }
        r => panic!("{r:?}"),
    }
    // By hand too: a pack colour of the seven does not let a new Host near it.
    let mut new = draft_of(three());
    new["color"] = json!("#3A78C0");
    assert!(matches!(draft_into(&json!(null), new, "591813612", &[("小布".into(), "#2F6FB5".into())], NOW, b"s"), Err(Fail::Clash(_))));
    // 老庇 drafting a colour other than its own, near 小布: refused.
    let mut off = seven[4].clone();
    off["color"] = json!("#1F90A8");
    let doc = put(&json!(null), &{
        let mut b = seven[0].clone();
        (b["id"], b["status"]) = (json!("hf-xiaobu22"), json!("sealed"));
        b
    });
    assert!(matches!(draft_into(&doc, off, "462920235", &[], NOW, b"s"), Err(Fail::Clash(_))));
}

#[test]
fn a_draft_like_xiaobu_is_told_what_clashes() {
    let others = vec![("小布".to_string(), xiaobu())];
    assert!(clashes(&tony(), &others, &[]).is_empty(), "told apart");
    let mut c = tony();
    c["color"] = json!("#3F7FC5");
    let why = clashes(&c, &others, &[]);
    assert_eq!(why.len(), 1, "{why:?}");
    assert!(why[0].starts_with("主色和小布太近"), "{why:?}");
    let mut c = tony();
    c["slow"]["hair"]["silhouette"] = json!("Side  Part");
    assert_eq!(clashes(&c, &others, &[]), ["发型和小布一样（side part）"]);
    let mut c = tony();
    c["slow"]["mark"] = json!({"kind": "Hairpin"});
    c["slow"]["emblems"] = json!(["a clipboard"]);
    c["body"]["height"] = json!("tall");
    assert!(clashes(&c, &others, &[]).is_empty(), "the build differs");
    c["body"]["build"] = json!("lean");
    assert_eq!(clashes(&c, &others, &[]), ["记号、标志物和身高体格都和小布一样：至少改一样"]);
    assert_eq!(clashes(&tony(), &[], &[("老布的包".into(), "#7040A0".into())]).len(), 1, "a pack's colour is kept away from too");
}

fn three() -> Value {
    let mut c = tony();
    c["options"] = json!([
        {"slow": {"hair": {"silhouette": "buzz cut", "color": "black"}, "mark": {"kind": "scar"}}},
        {"slow": {"hair": {"silhouette": "short curls", "color": "black"}, "mark": {"kind": "round glasses"}, "emblems": ["a robot on the shoulder", "a wrench"]}},
        {"slow": {"hair": {"silhouette": "middle part", "color": "black"}, "mark": {"kind": "grey streak"}}, "body": {"build": "slim"}}
    ]);
    c
}

#[test]
fn three_candidates_differ_and_merge() {
    let c = three();
    assert!(option_clashes(&c).is_empty(), "{:?}", option_clashes(&c));
    let two = merged(&c, 2).unwrap();
    assert_eq!(two["slow"]["hair"]["silhouette"], "short curls");
    assert_eq!(two["slow"]["emblems"].as_array().unwrap().len(), 2);
    assert_eq!(two["body"]["height"], "short", "what the option does not say is the card's");
    assert_eq!(merged(&c, 3).unwrap()["body"]["build"], "slim");
    assert_eq!(merged(&c, 4), None);
    assert_eq!(merged(&c, 0), None);
    assert_eq!(merged(&tony(), 1), Some(tony()), "no options: itself");
    let mut alike = three();
    alike["options"][1]["slow"] = json!({"hair": {"silhouette": "buzz cut", "color": "black"}, "mark": {"kind": "scar"}, "emblems": ["a wrench"]});
    assert_eq!(option_clashes(&alike), ["第 1 个和第 2 个候选太像：发型、记号、标志物三样里至少两样要不同"]);
}

#[test]
fn the_brief_says_the_memory_points() {
    let b = brief(&tony());
    for must in ["buzz cut", "#7B4FB0", "scar", "robot", "squad-3d-v1", "no helmet"] {
        assert!(b["en"].as_str().unwrap().contains(must), "{must}");
    }
    for must in ["buzz cut", "#7B4FB0", "不戴头盔", "原创"] {
        assert!(b["zh"].as_str().unwrap().contains(must), "{must}");
    }
}

#[test]
fn ids_are_the_cards_own() {
    let a = new_id(b"591813612 1");
    assert!(is_id(&a), "{a}");
    assert_ne!(a, new_id(b"591813612 2"));
    assert_eq!(a, new_id(b"591813612 1"));
    for no in ["591813612", "hf-ABCDEFGH", "hf-abcdefg", "hf-abcdefg1", "xx-abcdefgh"] {
        assert!(!is_id(no), "{no}");
    }
}

const NOW: &str = "2026-12-30T11:20:00+09:00";

fn draft_of(card: Value) -> Value {
    let mut c = card;
    for k in ["id", "status", "version", "color", "device"] {
        c.as_object_mut().unwrap().remove(k);
    }
    c
}

#[test]
fn a_draft_gets_its_number_and_colour_and_twice_is_once() {
    let doc = json!({"v": 1, "cards": {"hf-xiaobu22": xiaobu()}});
    let (doc, card) = draft_into(&doc, draft_of(three()), "591813612", &[], NOW, b"seed").unwrap();
    assert!(is_id(card["id"].as_str().unwrap()));
    assert_eq!((card["status"].clone(), card["device"].clone(), card["version"].clone()), (json!("draft"), json!("591813612"), json!(1)));
    let color = card["color"].as_str().unwrap();
    assert!(hue_gap(hue_sat(color).unwrap().0, hue_sat("#2F6FB5").unwrap().0) >= AWAY, "{color}");
    assert!(card["options"][0]["brief"]["en"].is_string());
    assert_eq!(card["drafted"]["by"], "591813612");
    // The same again (another seed): the same number, still two cards.
    let (doc2, again) = draft_into(&doc, draft_of(three()), "591813612", &[], NOW, b"other").unwrap();
    assert_eq!(again["id"], card["id"]);
    assert_eq!(doc2["cards"].as_object().unwrap().len(), 2);
    assert_eq!(cards(&doc2).len(), 2);
    assert_eq!(card_of(&doc2, "591813612").unwrap()["id"], card["id"]);
}

#[test]
fn a_draft_that_clashes_or_is_sealed_is_refused() {
    let doc = json!({"v": 1, "cards": {"hf-xiaobu22": xiaobu()}});
    let mut c = draft_of(tony());
    c["color"] = json!("#2F70C0");
    c["slow"]["hair"]["silhouette"] = json!("side part");
    match draft_into(&doc, c, "591813612", &[], NOW, b"s") {
        Err(Fail::Clash(why)) => {
            assert!(why.iter().any(|w| w.starts_with("主色和小布太近")), "{why:?}");
            assert!(why.iter().any(|w| w.starts_with("发型和小布一样")), "{why:?}");
        }
        r => panic!("{r:?}"),
    }
    assert_eq!(draft_into(&doc, draft_of(tony()), "183996212", &[], NOW, b"s").unwrap_err(), Fail::Code("sealed"));
    let mut elsewhere = draft_of(tony());
    elsewhere["device"] = json!("111");
    assert!(matches!(draft_into(&doc, elsewhere, "591813612", &[], NOW, b"s"), Err(Fail::Usage(_))));
    let mut broken = draft_of(three());
    broken["options"][1]["slow"]["emblems"] = json!([]);
    match draft_into(&doc, broken, "591813612", &[], NOW, b"s") {
        Err(Fail::Usage(e)) => assert!(e.starts_with("第 2 个候选：") && e.contains("emblems"), "{e}"),
        r => panic!("{r:?}"),
    }
}

#[test]
fn from_draft_to_sealed() {
    let (_, card) = draft_into(&json!(null), draft_of(three()), "591813612", &[], NOW, b"s").unwrap();
    assert_eq!(seal_into(card.clone(), NOW).unwrap_err(), Fail::Code("state"));
    assert!(matches!(candidates_into(card.clone(), &["a".into()], "785642303", NOW), Err(Fail::Usage(_))), "three options, three pictures");
    let card = candidates_into(card, &["a".into(), "b".into(), "c".into()], "785642303", NOW).unwrap();
    assert_eq!((card["status"].clone(), card["candidates"][2]["sha256"].clone()), (json!("candidates"), json!("c")));
    assert!(matches!(pick_into(card.clone(), 4, None, NOW), Err(Fail::Usage(_))));
    let card = pick_into(card, 2, Some("2，头发再短一点"), NOW).unwrap();
    assert_eq!((card["status"].clone(), card["slow"]["hair"]["silhouette"].clone()), (json!("picked"), json!("short curls")));
    assert_eq!(card["picked"]["words"], "2，头发再短一点");
    assert_eq!(check(&card), Ok(()), "the picked card is a whole card");
    assert_eq!(review_into(card.clone(), true, None, "1", NOW).unwrap_err(), Fail::Code("no_sheets"));
    let sheets = json!({"face": {"sha256": "f"}, "turn": {"sha256": "t"}, "full": {"sha256": "u"}});
    assert!(matches!(sheets_into(card.clone(), json!({"face": {"sha256": "f"}}), "785642303", NOW), Err(Fail::Usage(_))));
    let card = sheets_into(card, sheets, "785642303", NOW).unwrap();
    assert_eq!(card["status"], "picked", "not checked yet");
    assert_eq!(review_into(card.clone(), true, None, "785642303", NOW).unwrap_err(), Fail::Code("self_review"), "not the painter");
    assert_eq!(review_into(card.clone(), true, None, "591813612", NOW).unwrap_err(), Fail::Code("self_review"), "not the Host itself");
    let failed = review_into(card.clone(), false, Some("手多了一指"), "183996212", NOW).unwrap();
    assert_eq!((failed["status"].clone(), failed["review"]["ok"].clone()), (json!("picked"), json!(false)));
    // Passed after the owner's pick: sealed at once (onboard spec §8.2), and sealing it by hand is too late.
    let card = review_into(card, true, None, "183996212", NOW).unwrap();
    assert_eq!(card["status"], "sealed");
    assert_eq!(card["sealed"], json!({"at": NOW, "by": "owner", "via": "pick"}));
    assert_eq!(seal_into(card.clone(), NOW).unwrap_err(), Fail::Code("state"));
    assert_eq!(card["history"][0]["change"], "定脸");
    assert_eq!(card["history"][0]["sheets"]["face"], "f");
    let f = ls_face(&card);
    assert_eq!((f["ready"].clone(), f["face_sha256"].clone()), (json!(true), json!("f")));
    assert_eq!(f["get"], "rapp host face get 591813612");
    assert!(!f.to_string().contains("data"), "no picture in chat ls");
}

/// Round-table data spec 2026-12-31 §3.1: whose the voice is to store, and that no other step loses or forges it.
#[test]
fn a_voice_on_the_card() {
    let v = |sha: &str| json!({"sha256": sha, "mime": "audio/wav", "size": 9});
    let c = voice_into(tony(), v("a"), "591813612", false, NOW).unwrap();
    assert_eq!(c["voice"], json!({"sha256": "a", "mime": "audio/wav", "size": 9, "at": NOW, "by": "591813612"}));
    assert_eq!(voice_into(tony(), v("a"), "785642303", false, NOW).unwrap_err(), Fail::Code("owner only"), "another's Host");
    // Drafted again it stays; one written into a draft by hand does not count.
    let doc = put(&json!(null), &c);
    let mut again = draft_of(three());
    again["voice"] = v("forged");
    let (_, c) = draft_into(&doc, again.clone(), "591813612", &[], NOW, b"s").unwrap();
    assert_eq!(c["voice"]["sha256"], "a");
    assert!(draft_into(&json!(null), again, "591813612", &[], NOW, b"s").unwrap().1.get("voice").is_none());
    // Sealed: the owner's only; the history has a line when it is another sample, none for the same again.
    let mut c = c;
    c["status"] = json!("sealed");
    assert_eq!(voice_into(c.clone(), v("b"), "591813612", false, NOW).unwrap_err(), Fail::Code("owner only"));
    let same = voice_into(c.clone(), v("a"), "1", true, NOW).unwrap();
    assert!(same["history"].is_null(), "{same}");
    let c = voice_into(c, v("b"), "1", true, NOW).unwrap();
    assert_eq!((c["voice"]["by"].clone(), c["history"][0]["change"].clone(), c["history"][0]["voice"].clone()), (json!("owner"), json!("换声音"), json!("a")));
}

#[test]
fn sounds_are_told_by_their_first_bytes() {
    let long = |b: &[u8]| [b, &[0u8; 16]].concat();
    for (b, want) in [
        (&b"RIFF\x00\x00\x00\x00WAVE"[..], Some(("audio/wav", "wav"))),
        (b"ID3\x03", Some(("audio/mpeg", "mp3"))),
        (b"\xff\xfb\x90\x00", Some(("audio/mpeg", "mp3"))),
        (b"\x00\x00\x00\x20ftypM4A ", Some(("audio/mp4", "m4a"))),
        (b"OggS", Some(("audio/ogg", "ogg"))),
        (b"RIFF\x00\x00\x00\x00WEBP", None),
        (b"\xff\xd8\xff\xe0", None),
        (b"\xff\xf1\x50\x80", None),
        (b"\x00\x00\x00\x20ftypheic", None),
        (b"hello", None),
    ] {
        assert_eq!(sound_of(&long(b)), want, "{b:?}");
    }
    assert_eq!(sound_of(b""), None);
    assert_eq!((sound_ext("audio/ogg"), sound_ext("image/png")), (Some("ogg"), None));
}

#[test]
fn broken_documents_read_as_no_cards() {
    for doc in [json!(null), json!("x"), json!({"cards": []}), json!({"cards": {"hf-abcdefgh": 3}}), json!({"cards": {"hf-abcdefgh": {"id": "hf-other22", "device": "1", "status": "draft"}}})] {
        assert!(cards(&doc).is_empty(), "{doc}");
    }
    let doc = json!({"cards": {"hf-abcdefgh": tony(), "bad": {"x": 1}}});
    assert_eq!(cards(&doc).len(), 1);
    assert_eq!(ls_row(&tony())["points"]["hair"], "buzz cut");
    assert_eq!(ls_face(&tony())["ready"], false);
    let mut retired = tony();
    retired["status"] = json!("retired");
    assert_eq!(card_of(&json!({"cards": {"hf-abcdefgh": retired}}), "591813612"), None);
}

#[test]
fn review_pass_seals_after_pick() {
    let (_, card) = draft_into(&json!(null), draft_of(three()), "591813612", &[], NOW, b"s").unwrap();
    let card = candidates_into(card, &["a".into(), "b".into(), "c".into()], "785642303", NOW).unwrap();
    let card = pick_into(card, 1, None, NOW).unwrap();
    let card = sheets_into(card, json!({"face": {"sha256": "f"}, "turn": {"sha256": "t"}, "full": {"sha256": "u"}}), "785642303", NOW).unwrap();
    let failed = review_into(card.clone(), false, Some("手多了一指"), "183996212", NOW).unwrap();
    assert_eq!((failed["status"].clone(), failed["sealed"].clone()), (json!("picked"), Value::Null), "not passed: back to the painter");
    let later = "2026-12-30T12:00:00+09:00";
    let sealed = review_into(card, true, None, "183996212", later).unwrap();
    assert_eq!((sealed["status"].clone(), sealed["sealed"]["via"].clone(), sealed["sealed"]["at"].clone()), (json!("sealed"), json!("pick"), json!(later)));
    assert_eq!(sealed["history"], json!([{"version": 1, "at": later, "by": "owner", "change": "定脸", "why": "入职", "sheets": {"face": "f"}}]));
    assert_eq!(sealed["review"]["ok"], true, "the review is kept");
    // A card with sheets but no pick on it (written before picks were kept) waits for the owner's seal as before.
    let mut old = sealed.clone();
    for k in ["picked", "sealed", "history"] {
        old.as_object_mut().unwrap().remove(k);
    }
    old["status"] = json!("picked");
    let old = review_into(old, true, None, "183996212", NOW).unwrap();
    assert_eq!(old["status"], "sheets");
    assert_eq!(seal_into(old, NOW).unwrap()["sealed"], json!({"at": NOW, "by": "owner"}));
}

#[test]
fn draft_keeps_the_voice() {
    let round = json!({"version": 2, "candidates": [{"n": 1, "sha256": "v1"}], "picked": null, "history": [{"version": 1, "sha256": "a"}]});
    let sample = json!({"sha256": "a", "mime": "audio/wav", "size": 9, "at": NOW, "by": "owner"});
    let doc = json!({"v": 1, "cards": {"hf-xiaobu22": xiaobu()}});
    let (doc, card) = draft_into(&doc, draft_of(three()), "591813612", &[], NOW, b"seed").unwrap();
    let mut card = card;
    (card["voice_round"], card["voice"]) = (round.clone(), sample.clone());
    let doc = put(&doc, &card);
    let (doc, again) = draft_into(&doc, draft_of(three()), "591813612", &[], NOW, b"other").unwrap();
    assert_eq!((again["voice_round"].clone(), again["voice"].clone()), (round.clone(), sample.clone()), "a new draft is of the looks: the voice stays");
    let (_, twice) = draft_into(&doc, draft_of(three()), "591813612", &[], NOW, b"third").unwrap();
    assert_eq!(twice["voice_round"], round, "twice");
    // A draft that says something of a voice of its own: not taken.
    let mut d = draft_of(three());
    d["voice_round"] = json!({"version": 9});
    let (_, mine) = draft_into(&doc, d, "591813612", &[], NOW, b"fourth").unwrap();
    assert_eq!(mine["voice_round"], round);
}

#[test]
fn the_hosts_own_sample_never_replaces_the_owners() {
    let (_, card) = draft_into(&json!(null), draft_of(three()), "591813612", &[], NOW, b"s").unwrap();
    let mine = json!({"sha256": "m", "mime": "audio/wav", "size": 9});
    let card = voice_into(card, mine.clone(), "591813612", false, NOW).unwrap();
    let card = voice_into(card, json!({"sha256": "m2", "mime": "audio/wav", "size": 9}), "591813612", false, NOW).unwrap();
    assert_eq!(card["voice"]["by"], "591813612", "its own, before the seal");
    let card = voice_into(card, json!({"sha256": "o", "mime": "audio/wav", "size": 9}), "591813612", true, NOW).unwrap();
    assert_eq!(voice_into(card.clone(), mine, "591813612", false, NOW).unwrap_err(), Fail::Code("voice_picked"), "the owner's stays");
    assert_eq!(voice_into(card, json!({"sha256": "o3", "mime": "audio/wav", "size": 9}), "250068177", true, NOW).unwrap()["voice"]["sha256"], "o3", "the owner may");
}
