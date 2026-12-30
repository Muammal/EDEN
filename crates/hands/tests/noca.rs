//! Needs NOCA in EdenData and a desktop: cargo test -p eden-hands --test noca -- --ignored

use eden_hands::noca::{installed, Action, Noca, View};
use eden_hands::windows_open::find;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

struct Practice(Child, PathBuf);

impl Drop for Practice {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

fn practice() -> Practice {
    let folder = std::env::temp_dir().join(format!("eden-practice-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let program = folder.join("practiceform.exe");
    let script = format!(
        "Add-Type -Path '{}' -OutputAssembly '{}' -OutputType WindowsApplication \
         -ReferencedAssemblies System.Windows.Forms,System.Drawing",
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/form.cs"),
        program.display()
    );
    let built = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .status()
        .unwrap();
    assert!(built.success());
    let child = Command::new(program)
        .arg(folder.join("log"))
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    Practice(child, folder)
}

#[test]
#[ignore = "needs NOCA and a desktop"]
fn finds_the_window_after_every_start() {
    let data = PathBuf::from(std::env::var("USERPROFILE").unwrap()).join("EdenData");
    let program = installed(&data).expect("NOCA is not installed");
    let _form = practice();
    let window = find("practice form").unwrap();
    for _ in 0..6 {
        let noca = Noca::start(&program, &data).unwrap();
        let first = noca.roots(window.pid).unwrap().len();
        let start = Instant::now();
        noca.root(&window).unwrap();
        println!("listed at once: {first}, found after {:?}", start.elapsed());
    }
}

#[test]
#[ignore = "needs NOCA and a desktop"]
fn operates_a_window_in_the_background() {
    let data = PathBuf::from(std::env::var("USERPROFILE").unwrap()).join("EdenData");
    let program = installed(&data).expect("NOCA is not installed");
    let form = practice();
    let window = find("practice form").unwrap();
    assert_eq!(window.program, "practiceform");

    let start = Instant::now();
    let noca = Noca::start(&program, &data).unwrap();
    println!("started in {:?}", start.elapsed());
    let root = noca.root(&window).unwrap();
    let item = |view: &View, name: &str| {
        let found = view
            .items
            .iter()
            .find(|i| i.name == name && !i.actions.is_empty());
        found.unwrap_or_else(|| panic!("no {name}")).clone()
    };

    let start = Instant::now();
    let view = noca.look(&root).unwrap();
    println!(
        "looked in {:?}, {} items",
        start.elapsed(),
        view.items.len()
    );
    let password = item(&view, "Password");
    assert!(password.protected && password.value.is_empty());
    noca.act(&view, &item(&view, "Name"), &Action::Type("Ada".into()))
        .unwrap();

    // The view is out of date now, so acting on it again must fail.
    let error = noca
        .act(&view, &item(&view, "Save draft"), &Action::Press)
        .unwrap_err();
    assert_eq!(error.to_string(), "the window changed in the meantime");

    for name in ["Large text", "Save draft"] {
        let view = noca.look(&root).unwrap();
        noca.act(&view, &item(&view, name), &Action::Press).unwrap();
    }
    let view = noca.look(&root).unwrap();
    assert!(view.items.iter().any(|i| i.name == "Saved Ada"));
    println!("list: {:?}", item(&view, "Items"));
    println!(
        "scroll: {:?}",
        noca.act(&view, &item(&view, "Items"), &Action::Scroll("down"))
    );

    let view = noca.look(&root).unwrap();
    noca.act(&view, &item(&view, "More"), &Action::Press)
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    // A dialog is part of the window it belongs to.
    let start = Instant::now();
    let view = noca.look(&root).unwrap();
    println!("looked at the dialog in {:?}", start.elapsed());
    assert_eq!(item(&view, "More options").role, "window");
    noca.act(&view, &item(&view, "Use defaults"), &Action::Press)
        .unwrap();
    std::thread::sleep(Duration::from_millis(300));

    let log = std::fs::read_to_string(form.1.join("log")).unwrap();
    assert_eq!(log, "saved Ada, large True\ndefaults\n");
    let start = Instant::now();
    drop(noca);
    println!("stopped in {:?}", start.elapsed());
    assert_eq!(
        std::fs::read_dir(data.join("cache/noca")).unwrap().count(),
        0
    );
}
