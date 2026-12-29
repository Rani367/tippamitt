//! One real run, for a person to start by hand:
//! `LIVE_WEIGHTS=x.gguf LIVE_PROJECTOR=mmproj.gguf cargo test -p engine --test live -- --ignored --nocapture`
//! Set `LIVE_ENGINE=llama` to skip Splash, and `LIVE_DRAFT` to a DFlash2 folder to use a draft.

use contract::{Message, Planner, Request, Speaker, Turn};
use engine::{
    Catalogue, Engine, EngineKind, Hardware, ModelPaths, Setup, Status, launch::Folders,
    select::Programs,
};
use std::path::PathBuf;

#[tokio::test]
#[ignore = "needs a model on disk, an installed engine and about 20 GB of free memory"]
async fn a_real_engine_plans_a_step_and_reuses_its_cache() {
    let path = |name| std::env::var_os(name).map(PathBuf::from);
    let weights = path("LIVE_WEIGHTS").expect("set LIVE_WEIGHTS");
    let (projector, draft) = (path("LIVE_PROJECTOR"), path("LIVE_DRAFT"));
    let mut model =
        ModelPaths::local(&weights, projector.as_deref(), draft.as_deref(), 1000).unwrap();
    if std::env::var_os("LIVE_ENGINE").is_some_and(|e| e == "llama") {
        model.engines = vec![EngineKind::Llama];
    }
    let dir = tempfile::tempdir().unwrap();
    let folders = Folders {
        run: dir.path().join("run"),
        data: dir.path().join("data"),
        log: dir.path().join("engine.log"),
    };
    let programs = Programs::homebrew(env!("CARGO_BIN_EXE_engine-guard").into());
    let hardware = Hardware::probe(dir.path()).unwrap();
    let catalogue = Catalogue::built_in().unwrap();
    let profile = catalogue.profile(hardware.tier()).unwrap().clone();
    let engine = Engine::start(Setup::new(programs, folders, model, hardware, profile))
        .await
        .unwrap();
    println!("{} {:?}", engine.kind(), engine.fallback_reason());

    let rules = "You operate a Mac by emitting JSON steps. Use refs exactly as shown.\n".repeat(60);
    let message = |speaker, text: &str| Message {
        speaker,
        text: text.into(),
        image_png: None,
    };
    let mut request = Request {
        messages: vec![
            message(Speaker::System, &rules),
            message(
                Speaker::User,
                "SCREEN\nr1 button \"Save\"\nr2 button \"Close\"\nTASK click Save",
            ),
        ],
        schema: Some(Turn::schema()),
        max_tokens: 300,
        think: false,
        prefill_only: true,
    };
    let warm = engine.run(request.clone(), &|_| {}).await.unwrap();
    request.prefill_only = false;
    let step = engine.run(request, &|_| {}).await.unwrap();
    println!("{:?}\n{:?}\n{}", warm.timing, step.timing, step.text);
    assert!(step.timing.cached_tokens > step.timing.prompt_tokens / 2);
    let turn: Turn = serde_json::from_str(&step.text).unwrap();
    assert_eq!(turn.steps[0].target(), Some(contract::Ref(1)));
    assert_eq!(engine.stop().await, Status::Stopped);
}
