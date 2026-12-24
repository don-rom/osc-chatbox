mod cxxqt_object;
mod modules;
mod orchestrator;
mod osc;
pub mod smalltext;

use cxx_qt::casting::Upcast;
use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QQmlEngine, QString, QUrl};
use std::pin::Pin;

fn main() {
    let mut app = QGuiApplication::new();

    if let Some(ref mut app_pin) = app.as_mut() {
        app_pin
            .as_mut()
            .set_organization_name(&QString::from("osc-chatbox"));
        app_pin
            .as_mut()
            .set_organization_domain(&QString::from("osc-chatbox"));
    }

    let mut engine = QQmlApplicationEngine::new();

    if let Some(mut engine) = engine.as_mut() {
        // До Qt 6.5 цього шляху немає серед типових, і AppSettings не знаходиться.
        engine
            .as_mut()
            .add_import_path(&QString::from("qrc:/qt/qml"));
        // Без цього програма після помилки в QML лишалась працювати без вікна.
        engine
            .as_mut()
            .on_object_creation_failed(|_, _| {
                eprintln!("osc-chatbox: не вдалося завантажити інтерфейс, див. помилку вище");
                std::process::exit(1);
            })
            .release();
        engine.load(&QUrl::from("qrc:/qt/qml/osc/chatbox/qml/main.qml"));
    }

    if let Some(engine) = engine.as_mut() {
        let engine: Pin<&mut QQmlEngine> = engine.upcast_pin();
        engine
            .on_quit(|_| {
                println!("Shutting down.");
            })
            .release();
    }

    if let Some(app) = app.as_mut() {
        app.exec();
    }
}
