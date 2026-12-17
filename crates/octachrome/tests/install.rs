//! Installing: one command sets up a machine and the `octachrome` command (docs/features.md §G).
use std::process::Command;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

// F-G06: scripts/install.sh and scripts/run.sh are valid bash, `run.sh -h` lists the commands of `octachrome`, and the one
// install command that the installer prints in its header is, letter for letter, the one the README, the manual, the home
// page, the home page's Copy button and architecture.md give. (The whole install is tried by hand on a new machine: §Manual review.)
#[test]
fn f_g06_one_install_command_everywhere() {
    if Command::new("bash").arg("--version").output().is_err() {
        eprintln!("no bash on this machine: the scripts are not checked here");
        return;
    }
    let root = root();
    for script in ["scripts/install.sh", "scripts/run.sh"] {
        let out = Command::new("bash").arg("-n").arg(script).current_dir(&root).output().expect("runs");
        assert!(out.status.success(), "{script} is not valid bash:\n{}", String::from_utf8_lossy(&out.stderr));
    }
    let help = Command::new("bash").args(["scripts/run.sh", "-h"]).current_dir(&root).output().expect("runs");
    let help = String::from_utf8_lossy(&help.stdout);
    for cmd in ["octachrome sim", "octachrome hw-test", "octachrome usb-reset", "octachrome build"] {
        assert!(help.contains(cmd), "run.sh -h names `{cmd}`:\n{help}");
    }
    let installer = std::fs::read_to_string(root.join("scripts/install.sh")).unwrap();
    let one = installer
        .lines()
        .find_map(|l| l.trim_start_matches('#').trim().starts_with("curl ").then(|| l.trim_start_matches('#').trim().to_string()))
        .expect("the installer's header gives the install command");
    assert!(one.ends_with("scripts/install.sh | bash"), "{one}");
    for doc in ["README.md", "guide/manual.tpl.html", "guide/index.tpl.html", "docs/architecture.md", "CHANGELOG.md"] {
        let text = std::fs::read_to_string(root.join(doc)).unwrap().replace("&#124;", "|");
        assert!(text.contains(&one), "{doc} gives the install command `{one}`");
    }
    let home = std::fs::read_to_string(root.join("guide/index.tpl.html")).unwrap();
    assert!(home.contains(&format!("writeText(\"{one}\")")), "the Copy button copies the install command");
}
