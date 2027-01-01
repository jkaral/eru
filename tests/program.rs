//! Runs the real `eru` program the way people and AI apps do, on made-up notes in a temporary folder.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use lopdf::{Document, Stream, dictionary};
use serde_json::{Value, json};

/// Far more than anything here needs. It only decides how long a broken eru takes to fail.
const PATIENCE: Duration = Duration::from_secs(60);

/// A computer with eru on it: a notes folder, and eru's own settings and data.
struct Computer {
    dir: tempfile::TempDir,
}

impl Computer {
    /// With these notes, and no handwriting reader, so every system gives the same answers.
    fn with_notes(notes: &[(&str, &str)]) -> Self {
        let pc = Computer {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir(pc.notes()).unwrap();
        for (name, text) in notes {
            pc.write(name, text);
        }
        let config = pc.home().join("config");
        std::fs::create_dir_all(&config).unwrap();
        let settings = json!({
            "folders": [],
            "data_dir": pc.home().join("data"),
            "reader": { "backend": "none" },
        });
        let settings = toml::to_string(&settings).unwrap();
        std::fs::write(config.join("config.toml"), settings).unwrap();
        let notes = pc.notes();
        pc.eru(&["init", notes.to_str().unwrap()]);
        pc
    }

    fn home(&self) -> PathBuf {
        self.dir.path().join("eru")
    }

    fn notes(&self) -> PathBuf {
        self.dir.path().join("notes")
    }

    fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        let file = self.notes().join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_eru"));
        command.args(args).env("ERU_HOME", self.home());
        // Tests never ask GitHub for the newest version.
        command.env("ERU_LATEST", "http://127.0.0.1:1");
        command
    }

    /// Run a command to its end, and return what it said.
    fn eru(&self, args: &[&str]) -> String {
        let Output {
            status,
            stdout,
            stderr,
        } = self.command(args).output().unwrap();
        let stderr = String::from_utf8_lossy(&stderr);
        assert!(status.success(), "`eru {}` failed: {stderr}", args[0]);
        String::from_utf8(stdout).unwrap()
    }
}

/// Stops the program when a test ends, also when it fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Every line a program prints, as it arrives.
fn lines(out: ChildStdout) -> Receiver<String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    rx
}

/// An AI app that started `eru serve`.
struct App {
    said: Receiver<String>,
    ask: ChildStdin,
    id: u64,
    _eru: Running,
}

impl App {
    fn connect(pc: &Computer) -> Self {
        let mut eru = pc
            .command(&["serve"])
            // Leaves the notes alone in the background, so a test decides when they are read.
            .env("ERU_CHECK", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut app = App {
            said: lines(eru.stdout.take().unwrap()),
            ask: eru.stdin.take().unwrap(),
            id: 0,
            _eru: Running(eru),
        };
        let hello = app.request(
            "initialize",
            json!({ "protocolVersion": "2025-06-18", "capabilities": {},
                    "clientInfo": { "name": "test", "version": "1" } }),
        );
        assert_eq!(hello["serverInfo"]["name"], "eru");
        app.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        app
    }

    fn send(&mut self, message: Value) {
        writeln!(self.ask, "{message}").unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let id = self.id;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let line = self.said.recv_timeout(PATIENCE);
            let line = line.unwrap_or_else(|e| panic!("no answer to {method}: {e}"));
            // One stray line on standard output breaks the connection to every AI app.
            let message: Value = serde_json::from_str(&line)
                .unwrap_or_else(|_| panic!("eru printed something that isn't MCP: {line}"));
            if message["id"] == id {
                assert!(message["error"].is_null(), "{method}: {message}");
                return message["result"].clone();
            }
        }
    }

    /// The text of a tool's answer.
    fn call(&mut self, tool: &str, arguments: Value) -> String {
        let answer = self.request(
            "tools/call",
            json!({ "name": tool, "arguments": arguments }),
        );
        assert_ne!(answer["isError"], true, "{tool}: {answer}");
        let parts = answer["content"].as_array().unwrap();
        parts.iter().filter_map(|c| c["text"].as_str()).collect()
    }

    fn search(&mut self, query: &str) -> String {
        self.call("search_notes", json!({ "query": query }))
    }
}

/// eru's window, started the way the desktop app does it.
struct Window {
    said: Receiver<String>,
    port: u16,
    eru: Running,
}

impl Window {
    fn open(pc: &Computer) -> Self {
        Self::start(pc.command(&["ui", "--app"]))
    }

    fn start(mut command: Command) -> Self {
        let mut eru = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let said = lines(eru.stdout.take().unwrap());
        let eru = Running(eru);
        let first = said.recv_timeout(PATIENCE).expect("eru didn't start");
        let port = first
            .strip_prefix("eru is running at http://127.0.0.1:")
            .and_then(|p| p.parse().ok());
        Window {
            said,
            port: port.unwrap_or_else(|| panic!("the desktop app can't read this: {first}")),
            eru,
        }
    }

    /// Press a button that needs nothing else.
    fn press(&self, path: &str) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let host = format!("Host: 127.0.0.1:{}", self.port);
        write!(stream, "POST {path} HTTP/1.1\r\n{host}\r\n\r\n").unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 200"), "{path}: {answer}");
    }

    /// Ask for something, and return the status and the answer.
    fn get(&self, path: &str, headers: &str) -> (u16, String) {
        let host = format!("Host: 127.0.0.1:{}\r\n", self.port);
        self.get_as(&host, path, headers)
    }

    fn get_as(&self, host: &str, path: &str, headers: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\n{host}{headers}\r\n").unwrap();
        let mut answer = vec![];
        stream.read_to_end(&mut answer).unwrap();
        let answer = String::from_utf8_lossy(&answer);
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, body.to_string())
    }

    fn json(&self, path: &str) -> Value {
        let (status, body) = self.get(path, "");
        assert_eq!(status, 200, "{path}: {body}");
        serde_json::from_str(&body).unwrap()
    }
}

/// Wait until something is true, and fail when it never is.
fn eventually(what: &str, mut is_true: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_true() {
        assert!(start.elapsed() < PATIENCE, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn an_ai_app_finds_and_reads_indexed_notes() {
    let pc = Computer::with_notes(&[(
        "BIO 110/Cells.md",
        "# Cells\n\nMitochondria make most of the ATP.\n\nRibosomes build proteins.\n",
    )]);
    let pdf = std::fs::read("tests/fixtures/hello.pdf").unwrap();
    pc.write("CS 201/Hello.pdf", pdf);
    pc.eru(&["index"]);

    let mut app = App::connect(&pc);
    let found = app.search("mitochondria");
    assert!(found.contains("Cells"), "{found}");
    assert!(!found.contains("Hello"), "{found}");
    // The whole page, not only the part that matched.
    let page = app.call("read_notes", json!({ "notebook": "Cells" }));
    assert!(page.contains("Ribosomes build proteins"), "{page}");
    let pdf = app.call("read_notes", json!({ "notebook": "Hello" }));
    assert!(pdf.contains("Hello eru notes"), "{pdf}");
}

#[test]
fn an_ai_app_that_leaves_something_out_still_gets_an_answer() {
    let pc = Computer::with_notes(&[
        ("Bio/Cells.md", "# Cells\n\nRibosomes build proteins."),
        (
            "Art/Colours.md",
            "# Colours\n\nRed and green are opposites.",
        ),
    ]);
    pc.eru(&["index"]);
    let mut app = App::connect(&pc);
    // Not "nothing", when it only looked in one place.
    let said = app.call(
        "search_notes",
        json!({ "query": "ribosomes", "notebook": "Art" }),
    );
    assert!(said.contains("but page 1 of Bio/Cells does"), "{said}");
    let question = json!({ "question": "What builds proteins?", "answer": "Ribosomes" });
    let questions = json!({ "notebook": "Cells", "questions": [question] });
    let said = app.call("save_questions", questions);
    assert!(said.contains(r#""saved":1"#), "{said}");
    let pages = json!({ "notebook": "Cells", "first_page": 3, "last_page": 1 });
    let said = app.call("read_notes", pages);
    assert!(said.contains("Ribosomes"), "{said}");
}

/// Slides have figures that aren't in their text.
#[test]
fn an_ai_app_sees_a_typed_page_when_it_asks() {
    let pc = Computer::with_notes(&[("CS 201/Notes.md", "Hello again")]);
    let words = "The nephron filters blood in the kidney, and the loop of Henle keeps the water";
    let mut pdf = Document::with_version("1.5");
    let group = pdf.new_object_id();
    let text = format!("BT /F1 12 Tf 60 700 Td ({words}) Tj ET 60 300 300 300 re f");
    let text = pdf.add_object(Stream::new(dictionary! {}, text.into_bytes()));
    let font = dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" };
    let page = pdf.add_object(dictionary! {
        "Type" => "Page", "Parent" => group, "Contents" => text,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
    });
    let pages = dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 };
    pdf.objects.insert(group, pages.into());
    let root = pdf.add_object(dictionary! { "Type" => "Catalog", "Pages" => group });
    pdf.trailer.set("Root", root);
    pc.write("CS 201/Hello.pdf", "");
    pdf.save(pc.notes().join("CS 201/Hello.pdf")).unwrap();
    pc.eru(&["index"]);
    let mut app = App::connect(&pc);
    let mut pictures = |tool: &str, arguments: Value| {
        let call = json!({ "name": tool, "arguments": arguments });
        let answer = app.request("tools/call", call);
        let parts = answer["content"].as_array().unwrap().clone();
        parts.iter().filter(|c| c["type"] == "image").count()
    };
    let read = |notebook, look| json!({ "notebook": notebook, "include_images": look });
    assert_eq!(pictures("read_notes", read("Hello", true)), 1);
    assert_eq!(pictures("read_notes", read("Notes", true)), 0);
    assert_eq!(pictures("read_notes", json!({ "notebook": "Hello" })), 0);
    let find = json!({ "query": "nephron", "include_image": true });
    assert_eq!(pictures("search_notes", find), 1);
    std::fs::remove_file(pc.notes().join("CS 201/Hello.pdf")).unwrap();
    assert_eq!(pictures("read_notes", read("Hello", true)), 0);
}

#[test]
fn the_terminal_says_what_happened() {
    let pc = Computer::with_notes(&[("BIO/Cells.md", "# Cells\nThe smallest unit of life.")]);
    assert_eq!(
        pc.eru(&["index"]).trim(),
        "1 page changed, 1 page in total."
    );
    let said = pc.eru(&["drive", "sync"]);
    assert!(
        said.contains("0 files changed.") && said.contains("eru drive login"),
        "{said}"
    );
}

#[test]
fn a_command_is_not_followed_by_the_programs_own_notes() {
    let pc = Computer::with_notes(&[("BIO/Cells.md", "# Cells\nThe smallest unit of life.")]);
    let said = |pc: &Computer| {
        let out = pc.command(&["index"]).env_remove("ERU_LOG").output();
        String::from_utf8(out.unwrap().stderr).unwrap()
    };
    let first = said(&pc);
    assert!(first.contains("Reading notebooks… 1 of 1"), "{first}");
    assert!(
        !first.contains("INFO") && !first.contains('\u{1b}'),
        "{first}"
    );
    let again = said(&pc);
    assert!(!again.contains("0 of 0"), "{again}");
}

/// Many people keep a whole course in one Markdown file, which is one page to eru.
#[test]
fn an_ai_app_reads_a_very_long_note_to_its_end() {
    let chapter = |n: usize| {
        let filler = "The lecture went over this slowly, with an example. ".repeat(40);
        format!("## Chapter {n}\n\nThe answer to exercise {n} is fact{n}é.\n\n{filler}\n\n")
    };
    let course: String = (1..=60).map(chapter).collect();
    let pc = Computer::with_notes(&[("Course.md", &course)]);
    pc.eru(&["index"]);
    let mut app = App::connect(&pc);

    let mut read = String::new();
    let mut part = json!(1);
    while !part.is_null() {
        let answer = app.call("read_notes", json!({ "notebook": "Course", "part": part }));
        assert!(answer.len() < 100_000, "{}", answer.len());
        let answer: Value = serde_json::from_str(&answer).unwrap();
        read += answer["pages"][0]["text"].as_str().unwrap();
        assert_ne!(answer["next_part"], part, "it never ends");
        part = answer["next_part"].clone();
    }
    assert_eq!(read.trim(), course.trim());

    // Search says where to read on.
    let found: Value = serde_json::from_str(&app.search("fact57é")).unwrap();
    assert_eq!(found[0]["part"], json!(4), "{found}");
    let args = json!({ "notebook": "Course", "part": found[0]["part"] });
    assert!(app.call("read_notes", args).contains("fact57é"));
}

#[test]
fn an_ai_app_is_offered_every_tool_and_prompt() {
    let pc = Computer::with_notes(&[]);
    let mut app = App::connect(&pc);
    let mut names = |method: &str, list: &str| {
        let answer = app.request(method, json!({}));
        let all = answer[list].as_array().unwrap().iter();
        let mut names: Vec<String> = all.map(|t| t["name"].as_str().unwrap().into()).collect();
        names.sort();
        names
    };
    // Apps remember these names, and people allow them one by one: renaming one is a breaking change.
    assert_eq!(
        names("tools/list", "tools"),
        [
            "get_lessons",
            "get_recent_study_activity",
            "get_study_overview",
            "get_weak_spots",
            "list_notebooks",
            "mark_reviewed",
            "read_notes",
            "save_confidence",
            "save_lessons",
            "save_questions",
            "save_reading",
            "search_notes",
        ]
    );
    assert_eq!(names("prompts/list", "prompts").len(), 3);
}

/// The plugin for Claude tells it which tools to use.
#[test]
fn the_plugin_only_names_tools_that_exist() {
    let pc = Computer::with_notes(&[]);
    let tools = App::connect(&pc).request("tools/list", json!({}))["tools"].to_string();
    let skill = include_str!("../plugin/skills/quiz-me/SKILL.md");
    let named: Vec<&str> = skill
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|n| n.contains('_') && !n.starts_with("mcp__"))
        .collect();
    assert!(named.len() > 5, "{named:?}");
    for name in named {
        assert!(tools.contains(&format!("\"name\":\"{name}\"")), "{name}");
    }
}

#[test]
fn changed_and_deleted_notes_are_followed() {
    let pc = Computer::with_notes(&[
        ("Physics.md", "Inertia keeps things moving."),
        ("Chemistry.md", "Covalent bonds share electrons."),
    ]);
    pc.eru(&["index"]);
    // Another length too: eru compares size and time, and some disks keep time in whole seconds.
    pc.write("Physics.md", "Torque turns things around an axis.");
    std::fs::remove_file(pc.notes().join("Chemistry.md")).unwrap();
    pc.eru(&["index"]);

    let mut app = App::connect(&pc);
    assert!(app.search("torque").contains("Physics"));
    assert!(app.search("inertia").starts_with("No notes matched"));
    assert!(app.search("covalent").starts_with("No notes matched"));
}

#[test]
fn notes_stay_when_their_drive_is_missing() {
    let pc = Computer::with_notes(&[("Physics.md", "Inertia keeps things moving.")]);
    pc.eru(&["index"]);
    std::fs::rename(pc.notes(), pc.dir.path().join("unplugged")).unwrap();
    pc.eru(&["index"]);
    assert!(App::connect(&pc).search("inertia").contains("Physics"));
}

#[test]
fn what_an_ai_app_saves_is_there_the_next_time() {
    let pc = Computer::with_notes(&[("Trees.md", "Red-black trees stay balanced.")]);
    pc.eru(&["index"]);
    App::connect(&pc).call(
        "save_confidence",
        json!({ "notebook": "Trees", "topic": "Rotations", "confidence": 30 }),
    );
    // A page that isn't there would stay a weak spot for ever.
    let wrong = App::connect(&pc).request(
        "tools/call",
        json!({ "name": "save_confidence", "arguments":
            { "notebook": "Trees", "topic": "Heaps", "confidence": 30, "page": 9 } }),
    );
    assert_eq!(wrong["isError"], true, "{wrong}");
    let weak = App::connect(&pc).call("get_weak_spots", json!({}));
    assert!(weak.contains("Rotations"), "{weak}");
    assert!(!weak.contains("Heaps"), "{weak}");
}

#[test]
fn the_overview_names_what_the_student_got_wrong() {
    let pc = Computer::with_notes(&[("Trees.md", "Red-black trees stay balanced.")]);
    pc.eru(&["index"]);
    let mut app = App::connect(&pc);
    for (topic, confidence) in [("Deleting", 15), ("Rotations", 95)] {
        let how = json!({ "notebook": "Trees", "topic": topic, "confidence": confidence });
        app.call("save_confidence", how);
    }
    let overview: Value = serde_json::from_str(&app.call("get_study_overview", json!({}))).unwrap();
    let topics = overview["topics_not_solid_yet"].as_array().unwrap();
    assert_eq!(topics.len(), 1, "{topics:?}");
    assert_eq!(topics[0]["topic"], "Deleting");
}

/// Two courses, of which one is studied. The other one was left alone the longest.
#[test]
fn ai_apps_hear_about_the_courses_studied_now_first() {
    let (old, new) = ("History 2024/Venice", "Biology/Osmosis");
    let pc = Computer::with_notes(&[
        ("History 2024/Venice.md", "# Venice\n\nWhy trade by sea??\n"),
        ("Biology/Osmosis.md", "# Osmosis\n\nWhy does water move??\n"),
    ]);
    for (name, days) in [(old, 40), (new, 20)] {
        let file = pc.notes().join(format!("{name}.md"));
        let file = std::fs::File::options().write(true).open(file).unwrap();
        let then = std::time::SystemTime::now() - Duration::from_secs(days * 86400);
        file.set_modified(then).unwrap();
    }
    let config = pc.home().join("config/config.toml");
    let settings = std::fs::read_to_string(&config).unwrap();
    let mut settings: toml::Table = settings.parse().unwrap();
    let plan: toml::Table = "areas = [{ name = \"Biology\" }]".parse().unwrap();
    settings.insert("plan".into(), plan.into());
    std::fs::write(&config, settings.to_string()).unwrap();
    pc.eru(&["index"]);

    let mut app = App::connect(&pc);
    let mut ask = |tool: &str, about: Value| -> Value {
        serde_json::from_str(&app.call(tool, about)).unwrap()
    };
    let names = |list: &Value| -> Vec<String> {
        let list = list.as_array().unwrap().iter();
        list.map(|x| x["notebook"].as_str().unwrap().to_string())
            .collect()
    };
    let activity = ask("get_recent_study_activity", json!({}));
    assert_eq!(names(&activity["not_reviewed_recently"]), [new, old]);
    for (notebook, topic) in [(new, "Osmosis"), (old, "Venice")] {
        let score = json!({ "notebook": notebook, "topic": topic, "confidence": 30 });
        ask("save_confidence", score);
    }
    let weak = ask("get_weak_spots", json!({}));
    assert_eq!(names(&weak["pages"]), [new, old]);
    assert_eq!(names(&weak["topics_not_solid_yet"]), [new, old]);
    let overview = ask("get_study_overview", json!({}));
    assert_eq!(names(&overview["topics_not_solid_yet"]), [new]);
}

#[test]
fn a_question_from_an_ai_app_waits_in_the_window() {
    let pc = Computer::with_notes(&[("Trees.md", "Red-black trees stay balanced.")]);
    pc.eru(&["index"]);
    let ask = |page| {
        App::connect(&pc).call(
            "save_questions",
            json!({ "notebook": "Trees", "questions": [
                { "page": page, "question": "Why colours?", "answer": "To stay balanced" }] }),
        )
    };
    let said = ask(7);
    assert!(
        said.contains("no page 7. Its last page is 1.") && !said.contains("under Review"),
        "{said}"
    );
    assert!(ask(1).contains("\"saved\":1"));
    let window = Window::open(&pc);
    let (_, round) = window.get("/api/practise?notebook=Trees", "");
    let round: Value = serde_json::from_str(&round).unwrap();
    assert_eq!(round["cards"][0]["heading"], "Why colours?");
    assert_eq!(round["cards"][0]["question"]["answer"], "To stay balanced");
}

#[test]
fn the_window_shows_notes_written_while_it_is_open() {
    let pc = Computer::with_notes(&[("Physics.md", "Inertia keeps things moving.")]);
    let window = Window::open(&pc);
    let finds = |word: &str| {
        let hits = window.json(&format!("/api/search?q={word}"));
        !hits["hits"].as_array().unwrap().is_empty()
    };
    eventually("the first notes are read", || finds("inertia"));
    pc.write("Biology.md", "Osmosis moves water.");
    eventually("a new note is read", || finds("osmosis"));
    assert_eq!(window.json("/api/state")["counts"]["pages"], 2);
}

/// Linux replaces the program while it runs. Windows can't, and a Mac keeps its old path.
#[cfg(target_os = "linux")]
#[test]
fn the_window_stays_whole_when_an_update_replaces_eru() {
    let pc = Computer::with_notes(&[("Physics.md", "Inertia keeps things moving.")]);
    let built = std::path::Path::new(env!("CARGO_BIN_EXE_eru"));
    let installed = built.with_file_name(format!("eru-installed-{}", std::process::id()));
    std::fs::hard_link(built, &installed).unwrap();
    let mut command = Command::new(&installed);
    command.args(["ui", "--app"]).env("ERU_HOME", pc.home());
    command.env("ERU_LATEST", "http://127.0.0.1:1");
    let window = Window::start(command);
    let before = window.get("/api/state", "").0;
    std::fs::remove_file(&installed).unwrap();
    std::fs::hard_link(built, &installed).unwrap();
    let after = window.get("/api/state", "");
    std::fs::remove_file(&installed).unwrap();
    assert_eq!(before, 200);
    assert_eq!(after.0, 200, "{}", after.1);
}

#[test]
fn the_button_reads_notes_when_google_drive_does_not_work() {
    let pc = Computer::with_notes(&[("Physics.md", "Inertia keeps things moving.")]);
    let settings = pc.home().join("config/config.toml");
    let drive = "\n[drive]\nclient_id = \"\"\nclient_secret = \"\"\n\
                 folders = [{ id = \"1\", name = \"GoodNotes\" }]\n";
    let with_drive = std::fs::read_to_string(&settings).unwrap() + drive;
    std::fs::write(&settings, with_drive).unwrap();
    // A sign-in that can't be read fails the same way as no internet, without needing any.
    std::fs::create_dir_all(pc.home().join("data")).unwrap();
    std::fs::write(pc.home().join("data/google-token.json"), "?").unwrap();

    let window = Window::open(&pc);
    window.press("/api/index");
    // Keep the answer that was waited for: eru looks for changed notes by itself too, and may
    // have started on that by the time someone asks again.
    let mut message = String::new();
    eventually("the button is done", || {
        message = window.json("/api/state")["index"]["message"].to_string();
        message.contains("Google Drive could")
    });
    assert!(
        message.contains("up to date") || message.contains("Done"),
        "{message}"
    );
}

#[test]
fn the_window_answers_only_its_own_page() {
    let pc = Computer::with_notes(&[]);
    let window = Window::open(&pc);
    let status = |headers: &str| window.get("/api/state", headers).0;
    assert_eq!(status(""), 200);
    assert_eq!(status("Origin: https://example.com\r\n"), 403);
    assert_eq!(status("Sec-Fetch-Site: cross-site\r\n"), 403);
    let other = window.get_as("Host: example.com\r\n", "/api/state", "");
    assert_eq!(other.0, 403);
}

#[test]
fn the_desktop_app_can_follow_the_window_and_stop_it() {
    let pc = Computer::with_notes(&[]);
    let mut window = Window::open(&pc);
    let mut said = vec![];
    while !said.iter().any(|l: &String| l.starts_with("status ")) {
        said.push(window.said.recv_timeout(PATIENCE).expect("no status"));
    }
    assert!(said.iter().any(|l| l == "always-on false"), "{said:?}");
    // The app is gone, whatever the reason: nothing may be left running.
    drop(window.eru.0.stdin.take());
    eventually("eru stops with the app", || {
        window.eru.0.try_wait().unwrap().is_some()
    });
}

#[test]
fn the_desktop_app_installs_a_newer_version_when_asked() {
    // Answers like GitHub's page of the latest release.
    let github = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", github.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in github.incoming().map_while(Result::ok) {
            let _ = stream.read(&mut [0; 2048]);
            let to = "https://github.com/jkaral/eru/releases/tag/v99.1.0";
            let _ = write!(
                stream,
                "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
        }
    });
    let pc = Computer::with_notes(&[]);
    let mut command = pc.command(&["ui", "--app"]);
    for proxy in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        command.env_remove(proxy).env_remove(proxy.to_lowercase());
    }
    command.env("ERU_LATEST", address);
    let mut window = Window::start(command);
    let update = |window: &Window| window.json("/api/state")["update"].clone();
    eventually("eru finds the newer version", || {
        update(&window)["newer"] == "99.1.0"
    });
    assert_eq!(update(&window)["installs"], false);

    let mut app = window.eru.0.stdin.take().unwrap();
    writeln!(app, "updates yes").unwrap();
    eventually("the app can install it", || {
        update(&window)["installs"] == true
    });
    window.press("/api/update");
    while window.said.recv_timeout(PATIENCE).expect("no update") != "update now" {}
    writeln!(app, "update 40").unwrap();
    eventually("the page shows how far it is", || {
        update(&window)["progress"] == 40
    });
    writeln!(app, "update-failed no internet").unwrap();
    eventually("the page says what went wrong", || {
        let u = update(&window);
        u["problem"] == "no internet" && u["progress"].is_null()
    });
}
