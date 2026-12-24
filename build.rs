use cxx_qt_build::{CxxQtBuilder, QmlModule};
use std::process::Command;

/// (major, minor) того Qt, з яким збираємо. None, якщо qmake не відповів.
fn qt_version() -> Option<(u32, u32)> {
    let candidates = match std::env::var("QMAKE") {
        Ok(qmake) => vec![qmake],
        Err(_) => vec!["qmake6".to_string(), "qmake".to_string()],
    };
    candidates.iter().find_map(|qmake| {
        let out = Command::new(qmake).args(["-query", "QT_VERSION"]).output().ok()?;
        let text = String::from_utf8(out.stdout).ok()?;
        let mut parts = text.trim().split('.').map(|n| n.parse::<u32>());
        match (parts.next()?.ok()?, parts.next()?.ok()?) {
            // qmake без суфікса може виявитись від Qt 5
            version @ (6.., _) => Some(version),
            _ => None,
        }
    })
}

fn main() {
    println!("cargo::rerun-if-env-changed=QMAKE");
    // QtCore.Settings з'явився в Qt 6.5; Qt.labs.settings у нових версіях
    // застарілий і сипле попередженнями, тож беремо його лише для старих.
    let settings = match qt_version() {
        Some(version) if version < (6, 5) => "qml/settings-qt64/AppSettings.qml",
        _ => "qml/settings-qt65/AppSettings.qml",
    };

    CxxQtBuilder::new_qml_module(
        QmlModule::new("osc.chatbox")
            .qml_file("qml/main.qml")
            .qml_file(settings),
    )
    .qt_module("Network")
    .files(["src/cxxqt_object.rs"])
    .build();
}
