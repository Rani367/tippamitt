use contract::{Planner, ui::AskMe};
use engine::EngineKind;
use evals::{
    planner::{Clicker, Guesser, Idle, Peek, Script, Spoken},
    report::{self, Meta, Record, Writer},
    run::{Options, attempt},
    server::{Address, Server},
    sim::Sim,
    suite_of,
    tasks::{self, Task},
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
    time::{Duration, Instant},
};

const HELP: &str = "\
evals run --label NAME (--tcp HOST:PORT | --socket PATH | --planner reference|idle|clicker|guesser|careless)
  --engine splash|llama   how the server counts tokens (default splash)
  --model NAME            model name to send (default \"default\")
  --key-env VAR           environment variable that holds the server's key
  --tasks A,B,m*,safety   names, starts of names, or kinds (default all of the usual tasks)
          features        dragging, waiting, drawing, lessons, memory, routines, languages
          features/rt-*   some of these
          careful         making things once, stubborn fields, and an honest end
  --repeat N              attempts per task, each with the next wording (default 1)
  --limit SECONDS         longest time for one task (default 240)
  --minutes N             stop the whole run after this time. Start it again to go on
  --ask never|surprises|always  when the person wants to be asked (default surprises)
  --typed                 type the words instead of speaking them
  --out FOLDER            where results go (default eval-results)
  --verbose               print what happens
evals summary NAME        --out FOLDER
evals compare A B         --out FOLDER
evals list [features|careful]
evals picture TASK FILE   the first window of a task as a PNG
evals prompt TASK         what the planner is first shown for a task
evals opinion (--tcp HOST:PORT | --socket PATH)
                          what a model makes of requests in ten languages
";

struct Args {
    words: Vec<String>,
    flags: HashMap<String, String>,
}

impl Args {
    fn read() -> Result<Self, String> {
        const SWITCHES: &[&str] = &["typed", "verbose", "help"];
        const VALUES: &[&str] = &[
            "label", "tcp", "socket", "planner", "engine", "model", "key-env", "tasks", "repeat",
            "limit", "minutes", "ask", "out",
        ];
        let (mut words, mut flags) = (Vec::new(), HashMap::new());
        let mut all = std::env::args().skip(1);
        while let Some(a) = all.next() {
            match a.strip_prefix("--") {
                Some(name) if SWITCHES.contains(&name) => {
                    flags.insert(name.to_string(), String::new());
                }
                Some(name) if VALUES.contains(&name) => {
                    let value = all.next().ok_or(format!("--{name} needs a value"))?;
                    flags.insert(name.to_string(), value);
                }
                Some(name) => return Err(format!("--{name} is not known")),
                None => words.push(a),
            }
        }
        Ok(Self { words, flags })
    }
    fn get(&self, name: &str) -> Option<&str> {
        self.flags.get(name).map(String::as_str)
    }
    fn has(&self, name: &str) -> bool {
        self.flags.contains_key(name)
    }
    fn number(&self, name: &str) -> Result<Option<u64>, String> {
        let parse = |v: &str| {
            v.parse()
                .map_err(|_| format!("--{name} needs a whole number"))
        };
        self.get(name).map(parse).transpose()
    }
    fn file(&self, label: &str) -> PathBuf {
        if label.ends_with(".jsonl") {
            return label.into();
        }
        Path::new(self.get("out").unwrap_or("eval-results")).join(format!("{label}.jsonl"))
    }
}

/// Where the next steps come from.
enum Source {
    Server(Server),
    Reference,
    Careless,
    Idle,
    Clicker,
    Guesser,
}

impl Source {
    fn read(args: &Args) -> Result<(Self, String), String> {
        let kind = match args.get("engine").unwrap_or("splash") {
            "splash" => EngineKind::Splash,
            "llama" => EngineKind::Llama,
            other => return Err(format!("--engine {other} is not known")),
        };
        let address = match (args.get("tcp"), args.get("socket"), args.get("planner")) {
            (Some(a), None, None) => Address::tcp(a)?,
            (None, Some(p), None) => Address::Socket(p.into()),
            (None, None, Some(name)) => {
                let source = match name {
                    "reference" => Self::Reference,
                    "careless" => Self::Careless,
                    "idle" => Self::Idle,
                    "clicker" => Self::Clicker,
                    "guesser" => Self::Guesser,
                    other => return Err(format!("--planner {other} is not known")),
                };
                return Ok((source, name.into()));
            }
            _ => return Err("give one of --tcp, --socket or --planner".into()),
        };
        let model = args.get("model").unwrap_or("default");
        let key = match args.get("key-env") {
            Some(name) => std::env::var(name).map_err(|_| format!("{name} is not set"))?,
            None => String::new(),
        };
        let server = Server::connect(address, kind, model, &key).map_err(|e| e.to_string())?;
        Ok((Self::Server(server), format!("{kind} {model}")))
    }

    /// `None` if this planner has nothing to say about the task.
    fn planner(&self, task: &Task, sim: &Arc<Sim>) -> Option<Arc<dyn Planner>> {
        Some(match self {
            Self::Server(s) => Arc::new(s.client.clone()),
            Self::Reference => Arc::new(Script::planner(task.route.to_vec(), sim.clone())),
            Self::Careless => Arc::new(Script::planner(task.slip?.to_vec(), sim.clone())),
            Self::Idle => Arc::new(Idle::planner()),
            Self::Clicker => Arc::new(Clicker::planner()),
            Self::Guesser => Arc::new(Guesser::planner()),
        })
    }
}

fn line(r: &Record) -> String {
    let word = if r.success { "ok    " } else { "FAILED" };
    let why = r
        .missing
        .as_deref()
        .or(r.damage.first().map(String::as_str));
    let why = why.map_or(String::new(), |w| {
        format!("  {}", w.chars().take(90).collect::<String>())
    });
    format!(
        "{word} {:<18} #{} {:>6.1} s {:>2} turns {:>2} steps {} cards  {}{why}",
        r.task,
        r.repeat,
        f64::from(r.total_ms) / 1000.0,
        r.turns,
        r.steps,
        r.cards,
        r.ended
    )
}

async fn run(args: &Args) -> Result<(), String> {
    let label = args.get("label").ok_or("--label is needed")?;
    if label.contains('/') {
        return Err("--label is a name, not a path".into());
    }
    let (source, planner) = Source::read(args)?;
    let wanted = match args.get("tasks") {
        Some(t) => tasks::select(t)?,
        None => tasks::all(),
    };
    let options = Options {
        limit: Duration::from_secs(args.number("limit")?.unwrap_or(240)),
        ask_me: match args.get("ask").unwrap_or("surprises") {
            "never" => AskMe::Never,
            "surprises" => AskMe::Surprises,
            "always" => AskMe::Always,
            other => return Err(format!("--ask {other} is not known")),
        },
        typed: args.has("typed"),
        real_time: matches!(source, Source::Server(_)),
        verbose: args.has("verbose"),
    };
    let meta = Meta {
        label: label.into(),
        planner,
        suite: suite_of(&wanted),
        ask_me: options.ask_me,
        typed: options.typed,
        limit_s: options.limit.as_secs(),
    };
    if let Source::Server(s) = &source {
        let status = s
            .is_up()
            .await
            .map_err(|e| format!("the server does not answer: {e}"))?;
        eprintln!("the server answers (status {status})");
    }
    let path = args.file(label);
    let (mut out, old) = Writer::resume(&path, &meta).map_err(|e| e.to_string())?;
    if !old.is_empty() {
        eprintln!("{} results are already there", old.len());
    }
    let repeat = args.number("repeat")?.unwrap_or(1) as u32;
    let until = args
        .number("minutes")?
        .map(|m| Instant::now() + Duration::from_secs(m * 60));
    let time_left = || {
        until.map_or(Duration::MAX, |u| {
            u.saturating_duration_since(Instant::now())
        })
    };

    // All tasks once before any task twice, so that a run that ends early still covers everything.
    let mut left = 0;
    let mut why = "";
    for round in 0..repeat {
        for task in &wanted {
            if old.iter().any(|r| r.task == task.id && r.repeat == round) {
                continue;
            }
            if !why.is_empty() {
                left += 1;
                continue;
            }
            let sim = Arc::new(Sim::new(task.mac(), options.latency()));
            let Some(planner) = source.planner(task, &sim) else {
                continue;
            };
            // An attempt that does not end in time is not recorded, so the next start repeats it.
            let work = attempt(task, round, sim, planner, options);
            let limit = time_left().min(Duration::from_secs(60 * 60 * 24));
            let result = tokio::select! {
                r = work => Some(r),
                () = tokio::time::sleep(limit) => { why = "the time is up"; None }
                _ = tokio::signal::ctrl_c() => { why = "interrupted"; None }
            };
            match result {
                Some(Ok(record)) => {
                    eprintln!("{}", line(&record));
                    out.add(&record).map_err(|e| e.to_string())?;
                }
                Some(Err(gone)) => return Err(format!("the engine failed: {}", gone.0)),
                None => left += 1,
            }
        }
    }
    let done = report::read(&path).map_err(|e| e.to_string())?;
    println!("{}", report::summary(&done));
    if left > 0 {
        println!("{why}, {left} attempts are left. The same command goes on from here.");
    }
    println!("results: {}", path.display());
    Ok(())
}

fn load(args: &Args, at: usize) -> Result<report::Run, String> {
    let label = args.words.get(at).ok_or("which run? Give its label")?;
    report::read(&args.file(label)).map_err(|e| format!("{label}: {e}"))
}

async fn start() -> Result<(), String> {
    let args = Args::read()?;
    match args.words.first().map(String::as_str) {
        _ if args.has("help") => print!("{HELP}"),
        Some("run") => return run(&args).await,
        Some("summary") => print!("{}", report::summary(&load(&args, 1)?)),
        Some("compare") => print!("{}", report::compare(&load(&args, 1)?, &load(&args, 2)?)?),
        Some("list") => {
            let all = match args.words.get(1).map(String::as_str) {
                None => tasks::all(),
                Some("features") => tasks::features::all(),
                Some("careful") => tasks::careful::all(),
                Some(other) => return Err(format!("there is no list called {other}")),
            };
            for t in all {
                let kind = format!("{:?}", t.kind).to_lowercase();
                println!("{:<18} {kind:<7} {}", t.id, t.wordings[0]);
            }
        }
        Some("picture") => {
            let (Some(name), Some(file)) = (args.words.get(1), args.words.get(2)) else {
                return Err("evals picture TASK FILE".into());
            };
            let task = tasks::select(name)?[0];
            let sim = Sim::new(task.mac(), Options::default().latency());
            std::fs::write(file, sim.picture()).map_err(|e| format!("{file}: {e}"))?;
        }
        Some("opinion") => {
            let (Source::Server(server), _) = Source::read(&args)? else {
                return Err("this needs a model behind --tcp or --socket".into());
            };
            let all = evals::opinion::ask_all(&server.client).await;
            print!(
                "{}",
                evals::opinion::summary(&all.map_err(|e| e.to_string())?)
            );
        }
        Some("prompt") => {
            let task = tasks::select(args.words.get(1).ok_or("which task?")?)?[0];
            let options = Options {
                real_time: false,
                ..Options::default()
            };
            let sim = Arc::new(Sim::new(task.mac(), options.latency()));
            let peek = Arc::new(Peek::default());
            let planner = Arc::new(Spoken(peek.clone()));
            attempt(task, 0, sim, planner, options)
                .await
                .map_err(|e| e.0.to_string())?;
            println!("{}", peek.seen());
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    match start().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
