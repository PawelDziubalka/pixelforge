//! Parallel changes to one file must all survive, also when they come from separate processes.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const N: usize = 16;

fn start(home: &Path, tool: &str, args: &Value) -> Child {
    Command::new(env!("CARGO_BIN_EXE_pixelforge"))
        .args(["call", tool, &args.to_string()])
        .env("PIXELFORGE_HOME", home)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn finish(c: Child) {
    let out = c.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

fn temp_home(name: &str) -> PathBuf {
    let t = std::env::temp_dir().join(format!("pixelforge_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&t).unwrap();
    t
}

fn read(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn parallel_draws_on_one_sprite_all_survive() {
    let home = temp_home("draws");
    finish(start(&home, "sprite_new", &json!({"name": "s", "w": N, "h": 1})));
    let draws: Vec<Child> = (0..N)
        .map(|x| {
            let ops = json!([{"op": "px", "c": "0", "points": [[x, 0]]}]);
            start(&home, "sprite_draw", &json!({"sprite": "s", "ops": ops}))
        })
        .collect();
    draws.into_iter().for_each(finish);
    let s = read(&home.join("sprites/s.pf.json"));
    assert_eq!(s["frames"][0]["layers"][0]["rows"][0], "0".repeat(N));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn parallel_atlases_all_reach_the_manifest() {
    let home = temp_home("manifest");
    for i in 0..N {
        let ops = json!([{"op": "px", "c": "0", "points": [[0, 0]]}]);
        finish(start(
            &home,
            "sprite_new",
            &json!({"name": format!("s{i}"), "w": 4, "h": 4}),
        ));
        finish(start(
            &home,
            "sprite_draw",
            &json!({"sprite": format!("s{i}"), "ops": ops}),
        ));
    }
    let packs: Vec<Child> = (0..N)
        .map(|i| {
            let args = json!({"atlas": format!("a{i}"), "sources": [format!("s{i}")], "out_dir": "atlas",
                              "manifest": "manifest.json"});
            start(&home, "atlas_pack", &args)
        })
        .collect();
    packs.into_iter().for_each(finish);
    assert_eq!(
        read(&home.join("out/manifest.json"))["atlases"]
            .as_object()
            .unwrap()
            .len(),
        N
    );
    std::fs::remove_dir_all(&home).unwrap();
}
