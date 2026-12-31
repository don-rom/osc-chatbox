use super::Module;
use crate::osc::TEXT_LIMIT;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Скільки тримати останній рядок, якщо дочірній процес замовк (наприклад
/// завис або його вбили). Штатно рядок прибирає команда "clear" від бота.
const LINE_TTL: Duration = Duration::from_secs(12);
/// Скільки рядків stderr тримати для показу помилки в UI.
const STDERR_KEEP: usize = 12;
/// Скільки рядків чекають на показ. Кожен займає один тик (1.5 с), тож без
/// межі текст відставав би від мовлення дедалі більше.
const QUEUE_MAX: usize = 8;
/// Те саме, коли фрази навмисно тримаються довше: черга не має відставати від
/// мовлення більше, ніж приблизно на стільки.
const LAG_MAX_SECS: u64 = 30;
/// Тик приходить не рівно за 1.5 с. Без запасу «3 с» часом ставали б 4.5.
const TICK_SLACK: Duration = Duration::from_millis(100);
/// Місце під мітку «🌐 [UK➔EN] » і дужки оригіналу при склеюванні фраз.
const FORMAT_RESERVE: usize = 20;

#[derive(Clone, Default, PartialEq)]
pub struct TranslatorConfig {
    pub project_dir: String,
    pub src_lang: String,
    pub dest_lang: String,
    pub device: String,
    pub model: String,
    pub mode: String,
    pub threshold: i32,
}

struct Line {
    tr: String,
    src: String,
    /// false — Google недоступний, `tr` це той самий оригінал.
    translated: bool,
    /// Коли рядок став поточним.
    since: Instant,
    /// Коли рядок уперше пішов у чатбокс.
    shown_at: Option<Instant>,
}

enum Pending {
    Line(Line),
    Clear,
}

impl Shared {
    fn push_line(&mut self, line: Line) {
        if self.line.is_none() && self.queue.is_empty() {
            self.line = Some(line);
            return;
        }
        while self.waiting_lines() >= self.queue_max() {
            self.queue.pop_front();
        }
        self.queue.push_back(Pending::Line(line));
    }

    fn waiting_lines(&self) -> usize {
        self.queue.iter().filter(|p| matches!(p, Pending::Line(_))).count()
    }

    fn queue_max(&self) -> usize {
        match LAG_MAX_SECS.checked_div(self.hold.as_secs()) {
            Some(n) => (n as usize).clamp(2, QUEUE_MAX),
            None => QUEUE_MAX,
        }
    }

    /// Поточного рядка немає або він провисів належний час.
    fn current_done(&self) -> bool {
        self.line.as_ref().is_none_or(|l| {
            l.shown_at.is_some_and(|t| t.elapsed() + TICK_SLACK >= self.hold)
        })
    }

    /// Доклеїти до рядка наступні з черги, доки все вміщується в чатбокс: коли
    /// фрази чекають, показати дві разом краще, ніж відставати чи губити.
    fn join_waiting(&mut self, line: &mut Line) {
        let len = |l: &Line| {
            l.tr.chars().count() + if self.show_original { l.src.chars().count() } else { 0 }
        };
        loop {
            let next = self.queue.iter().position(|p| matches!(p, Pending::Line(_)));
            let Some(i) = next else { return };
            let Pending::Line(l) = &self.queue[i] else { return };
            let fits = len(line) + len(l) + 2 + FORMAT_RESERVE <= TEXT_LIMIT;
            if !(line.translated && l.translated && fits) {
                return;
            }
            // Разом із рядком забираємо й «clear», що стояли перед ним.
            if let Some(Pending::Line(l)) = self.queue.drain(..=i).next_back() {
                line.tr = format!("{} {}", line.tr, l.tr);
                line.src = format!("{} {}", line.src, l.src).trim().to_string();
            }
        }
    }

    fn push_clear(&mut self) {
        if self.queue.is_empty() && self.current_done() {
            self.line = None;
        } else {
            self.queue.push_back(Pending::Clear);
        }
    }

    /// Перейти до наступного рядка, якщо поточний уже показано.
    fn advance(&mut self) {
        while self.current_done() {
            match self.queue.pop_front() {
                Some(Pending::Line(mut line)) => {
                    if !self.hold.is_zero() {
                        self.join_waiting(&mut line);
                    }
                    line.since = Instant::now();
                    self.line = Some(line);
                }
                // Якщо далі вже чекає новий рядок, порожній чатбокс між ними
                // лише забрав би в нього тик.
                Some(Pending::Clear) => self.line = None,
                None => break,
            }
        }
    }
}

#[derive(Default)]
struct Shared {
    /// Рядок, який зараз у чатбоксі (або піде туди на наступному тику).
    line: Option<Line>,
    /// Те, що прийшло, поки поточний рядок ще не показано. Бот віддає рядки
    /// частіше, ніж іде тик, і без черги новий затирав би непоказаний.
    queue: VecDeque<Pending>,
    /// Скільки щонайменше тримати кожен рядок; нуль — до наступного тику.
    hold: Duration,
    show_original: bool,
    translate_down: bool,
    backend: String,
    mic_live: bool,
    stderr_tail: Vec<String>,
    exited: Option<String>,
}

pub struct TranslatorModule {
    enabled: bool,
    show_original: bool,
    show_lang_tag: bool,
    hold: Duration,
    cfg: TranslatorConfig,
    /// Конфіг, з яким реально запущено дитину. Якщо відрізняється — перезапуск.
    running_cfg: Option<TranslatorConfig>,
    child: Option<Child>,
    shared: Arc<Mutex<Shared>>,
    last_error: String,
}

impl TranslatorModule {
    pub fn new() -> Self {
        Self {
            enabled: false,
            show_original: true,
            show_lang_tag: true,
            hold: Duration::ZERO,
            cfg: TranslatorConfig::default(),
            running_cfg: None,
            child: None,
            shared: Arc::new(Mutex::new(Shared::default())),
            last_error: String::new(),
        }
    }

    pub fn set_config(&mut self, cfg: TranslatorConfig) {
        self.cfg = cfg;
    }

    pub fn set_show_original(&mut self, v: bool) {
        self.show_original = v;
    }

    pub fn set_show_lang_tag(&mut self, v: bool) {
        self.show_lang_tag = v;
    }

    pub fn set_hold_secs(&mut self, secs: u64) {
        self.hold = Duration::from_secs(secs);
    }

    fn python(dir: &str) -> PathBuf {
        Path::new(dir).join("venv/bin/python")
    }

    fn script(dir: &str) -> PathBuf {
        Path::new(dir).join("translate_bot.py")
    }

    /// Чи схожа тека на робочу копію VRC-Translator.
    pub fn check_project_dir(dir: &str) -> Result<(), String> {
        if dir.trim().is_empty() {
            return Err("не вказано теку VRC-Translator".to_string());
        }
        let py = Self::python(dir);
        let sc = Self::script(dir);
        if !sc.is_file() {
            return Err(format!("не знайдено {}", sc.display()));
        }
        if !py.is_file() {
            return Err(format!("не знайдено інтерпретатор {}", py.display()));
        }
        Ok(())
    }

    /// Рядок стану для UI.
    pub fn status_text(&self) -> String {
        if !self.enabled {
            return "вимкнено".to_string();
        }
        if !self.last_error.is_empty() {
            return self.last_error.clone();
        }
        let sh = match self.shared.lock() {
            Ok(sh) => sh,
            Err(_) => return "стан недоступний".to_string(),
        };
        if let Some(ref why) = sh.exited {
            return format!("процес завершився: {why}");
        }
        if self.child.is_none() {
            return "не запущено".to_string();
        }
        if sh.backend.is_empty() {
            return "завантаження моделі...".to_string();
        }
        let mic = if sh.mic_live {
            "мікрофон увімкнено"
        } else {
            "мікрофон вимкнено — перемкни в грі (V)"
        };
        if sh.translate_down {
            return format!("немає зв'язку з Google Translate — показую оригінал · {mic}");
        }
        format!("{} · {}", sh.backend, mic)
    }

    /// Останній розпізнаний рядок — для попереднього перегляду в UI.
    pub fn preview(&self) -> String {
        self.shared
            .lock()
            .ok()
            .and_then(|sh| sh.line.as_ref().map(|l| format!("{}\n{}", l.tr, l.src)))
            .unwrap_or_default()
    }

    pub fn stderr_tail(&self) -> String {
        self.shared
            .lock()
            .map(|sh| sh.stderr_tail.join("\n"))
            .unwrap_or_default()
    }

    /// Запускає або перезапускає дочірній процес відповідно до конфігурації.
    /// Викликати з apply_settings — метод ідемпотентний і дешевий.
    pub fn sync_process(&mut self) {
        let want = self.enabled;
        let cfg_changed = self.running_cfg.as_ref() != Some(&self.cfg);

        if !want {
            self.stop_child();
            return;
        }
        if self.child.is_some() && !cfg_changed {
            return; // уже працює з тим самим конфігом
        }
        self.stop_child();
        if let Err(e) = self.spawn() {
            self.last_error = e;
        }
    }

    fn spawn(&mut self) -> Result<(), String> {
        Self::check_project_dir(&self.cfg.project_dir)?;
        self.last_error.clear();
        *self.shared.lock().map_err(|_| "стан заблоковано")? = Shared::default();

        let dir = self.cfg.project_dir.clone();
        let mut cmd = Command::new(Self::python(&dir));
        cmd.arg("-u") // без буферизації, інакше рядки приходять пачками
            .arg(Self::script(&dir))
            .arg("12.0")
            .arg(&self.cfg.src_lang)
            .arg(&self.cfg.dest_lang)
            .arg(self.cfg.threshold.to_string())
            .arg(&self.cfg.model)
            .arg(&self.cfg.mode)
            .arg(&self.cfg.device)
            .current_dir(&dir)
            .env("OSC_CHATBOX_PIPE", "1")
            // Бекенди parakeet/gpu тягнуть спільні бібліотеки з whisper-cpp —
            // без цього шляху дочірній процес мовчки відкотиться на CPU.
            .env(
                "LD_LIBRARY_PATH",
                format!(
                    "{}:{}",
                    Path::new(&dir).join("whisper-cpp").display(),
                    std::env::var("LD_LIBRARY_PATH").unwrap_or_default()
                ),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        unsafe {
            // Той самий урок, що й у самому боті: без PDEATHSIG дитина
            // переживає батька і далі тримає модель у відеопам'яті.
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("не вдалось запустити перекладач: {e}"))?;

        let stdout = child.stdout.take().ok_or("немає stdout у дочірнього процесу")?;
        let stderr = child.stderr.take().ok_or("немає stderr у дочірнього процесу")?;

        let shared = Arc::clone(&self.shared);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                handle_message(&shared, &line);
            }
            if let Ok(mut sh) = shared.lock() {
                sh.exited.get_or_insert_with(|| "потік даних закрито".to_string());
            }
        });

        let shared = Arc::clone(&self.shared);
        std::thread::spawn(move || {
            // stderr читаємо обов'язково: якщо його не вичитувати, буфер
            // заповниться і дочірній процес зависне на власному print().
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Ok(mut sh) = shared.lock() {
                    if sh.stderr_tail.len() >= STDERR_KEEP {
                        sh.stderr_tail.remove(0);
                    }
                    sh.stderr_tail.push(strip_ansi(&line));
                }
            }
        });

        self.child = Some(child);
        self.running_cfg = Some(self.cfg.clone());
        Ok(())
    }

    fn stop_child(&mut self) {
        self.running_cfg = None;
        let Some(mut child) = self.child.take() else {
            return;
        };
        // SIGTERM, а не kill(): у бота є atexit-прибирання parakeet-serve.
        unsafe {
            libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }
        if let Ok(mut sh) = self.shared.lock() {
            sh.line = None;
            sh.queue.clear();
            sh.backend.clear();
        }
    }
}

impl Drop for TranslatorModule {
    fn drop(&mut self) {
        self.stop_child();
    }
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn handle_message(shared: &Arc<Mutex<Shared>>, raw: &str) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
        return; // не наш рядок — просто ігноруємо
    };
    let Ok(mut sh) = shared.lock() else { return };
    match v.get("t").and_then(|t| t.as_str()) {
        Some("line") => {
            let tr = v.get("tr").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let src = v.get("src").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if !tr.is_empty() || !src.is_empty() {
                // Старіший перекладач поля "ok" не шле — вважаємо перекладеним.
                let translated = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(true);
                sh.push_line(Line {
                    tr,
                    src,
                    translated,
                    since: Instant::now(),
                    shown_at: None,
                });
            }
        }
        Some("clear") => sh.push_clear(),
        Some("status") => {
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            match v.get("state").and_then(|x| x.as_str()) {
                Some("ready") => sh.backend = text.to_string(),
                Some("mic") => sh.mic_live = text == "live",
                Some("translate") => sh.translate_down = text == "down",
                // Бот пояснює, чому завершується, — це корисніше за код виходу.
                Some("error") => sh.exited = Some(text.to_string()),
                _ => {}
            }
        }
        _ => {}
    }
}

impl Module for TranslatorModule {
    fn name(&self) -> &str {
        "Translator"
    }

    fn enabled(&self) -> bool {
        self.enabled
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    fn tick(&mut self) -> Option<String> {
        if !self.enabled {
            return None;
        }
        // Помітити смерть дитини, щоб UI не показував «працює».
        if let Some(child) = self.child.as_mut() {
            if let Ok(Some(st)) = child.try_wait() {
                let why = format!("код {}", st.code().unwrap_or(-1));
                if let Ok(mut sh) = self.shared.lock() {
                    sh.exited.get_or_insert(why);
                    sh.line = None;
                    sh.queue.clear();
                }
                self.child = None;
                self.running_cfg = None;
            }
        }

        let mut sh = self.shared.lock().ok()?;
        sh.hold = self.hold;
        sh.show_original = self.show_original;
        sh.advance();
        let line = sh.line.as_mut()?;
        // Показ починається на тик пізніше за `since`, тож із запасом: інакше
        // довго триманий рядок зникав би перед самою зміною.
        if line.since.elapsed() > LINE_TTL.max(self.hold + Duration::from_secs(2)) {
            return None;
        }
        line.shown_at.get_or_insert_with(Instant::now);
        if !line.translated {
            return Some(format!("⚠ [{}] {}", self.cfg.src_lang.to_uppercase(), line.src));
        }

        let mut out = String::new();
        if self.show_lang_tag {
            out.push_str(&format!(
                "🌐 [{}➔{}] ",
                self.cfg.src_lang.to_uppercase(),
                self.cfg.dest_lang.to_uppercase()
            ));
        }
        out.push_str(&line.tr);
        if self.show_original && !line.src.is_empty() {
            let original = format!("\n↳ ({})", line.src);
            // Не влазить — краще без оригіналу, ніж обрізаний посередині.
            if out.chars().count() + original.chars().count() <= TEXT_LIMIT {
                out.push_str(&original);
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared() -> Arc<Mutex<Shared>> {
        Arc::new(Mutex::new(Shared::default()))
    }

    fn line(tr: &str, src: &str) -> Line {
        Line {
            tr: tr.into(),
            src: src.into(),
            translated: true,
            since: Instant::now(),
            shown_at: None,
        }
    }

    fn module() -> TranslatorModule {
        let mut m = TranslatorModule::new();
        m.set_enabled(true);
        m.set_show_original(false);
        m.set_show_lang_tag(false);
        m
    }

    fn say(m: &TranslatorModule, text: &str) {
        handle_message(&m.shared, &format!(r#"{{"t":"line","tr":"{text}","src":"x"}}"#));
    }

    #[test]
    fn fast_lines_are_all_shown() {
        let mut m = module();
        for text in ["1", "2", "3"] {
            say(&m, text);
        }
        handle_message(&m.shared, r#"{"t":"clear"}"#);
        let seen: Vec<_> = (0..4).map(|_| m.tick()).collect();
        assert_eq!(
            seen,
            vec![Some("1".into()), Some("2".into()), Some("3".into()), None]
        );
    }

    #[test]
    fn clear_between_phrases_does_not_cost_a_tick() {
        let mut m = module();
        say(&m, "1");
        handle_message(&m.shared, r#"{"t":"clear"}"#);
        say(&m, "2");
        assert_eq!(m.tick().unwrap(), "1");
        assert_eq!(m.tick().unwrap(), "2");
        assert_eq!(m.tick().unwrap(), "2", "рядок стоїть, доки його не приберуть");
    }

    #[test]
    fn queue_is_bounded_and_keeps_the_newest() {
        let mut m = module();
        for i in 0..50 {
            say(&m, &i.to_string());
        }
        let seen: Vec<_> = (0..QUEUE_MAX + 1).filter_map(|_| m.tick()).collect();
        assert_eq!(seen.len(), QUEUE_MAX + 1);
        assert_eq!(seen.last().unwrap(), "49");
    }

    /// Ніби поточний рядок уже провисів стільки секунд.
    fn age(m: &TranslatorModule, secs: u64) {
        let mut sh = m.shared.lock().unwrap();
        sh.line.as_mut().unwrap().shown_at = Instant::now().checked_sub(Duration::from_secs(secs));
    }

    #[test]
    fn held_line_waits_before_next_or_clear() {
        let mut m = module();
        m.set_hold_secs(4);
        say(&m, "1");
        assert_eq!(m.tick().unwrap(), "1");
        say(&m, "2");
        assert_eq!(m.tick().unwrap(), "1", "ще не провисів 4 с");
        age(&m, 4);
        assert_eq!(m.tick().unwrap(), "2");
        handle_message(&m.shared, r#"{"t":"clear"}"#);
        assert_eq!(m.tick().unwrap(), "2", "clear теж чекає");
        age(&m, 4);
        assert_eq!(m.tick(), None);
    }

    #[test]
    fn waiting_lines_are_joined_when_they_fit() {
        let mut m = module();
        m.set_hold_secs(4);
        say(&m, "0");
        m.tick();
        let long = "а".repeat(TEXT_LIMIT - FORMAT_RESERVE);
        for text in ["1", "2", &long] {
            say(&m, text);
        }
        age(&m, 4);
        assert_eq!(m.tick().unwrap(), "1 2");
        age(&m, 4);
        assert_eq!(m.tick().unwrap(), long);
    }

    #[test]
    fn longest_hold_has_no_blank_tick() {
        let mut m = module();
        m.set_hold_secs(15);
        say(&m, "1");
        // Рядок прийшов одразу після тику, тож показали його на 1.5 с пізніше.
        m.shared.lock().unwrap().line.as_mut().unwrap().since =
            Instant::now().checked_sub(Duration::from_millis(15_500)).unwrap();
        age(&m, 14);
        assert_eq!(m.tick().unwrap(), "1", "ще не провисів 15 с");
    }

    #[test]
    fn long_hold_shortens_the_queue() {
        let mut m = module();
        m.set_hold_secs(10);
        say(&m, "0");
        m.tick();
        for _ in 0..20 {
            say(&m, "x");
        }
        assert_eq!(m.shared.lock().unwrap().waiting_lines(), 3);
    }

    #[test]
    fn untranslated_line_is_marked() {
        let mut m = module();
        m.set_config(TranslatorConfig {
            src_lang: "uk".into(),
            ..Default::default()
        });
        handle_message(&m.shared, r#"{"t":"line","tr":"Привіт","src":"Привіт","ok":false}"#);
        assert_eq!(m.tick().unwrap(), "⚠ [UK] Привіт");
    }

    #[test]
    fn bot_error_is_reported() {
        let m = module();
        handle_message(&m.shared, r#"{"t":"status","state":"error","text":"немає звуку"}"#);
        assert_eq!(m.status_text(), "процес завершився: немає звуку");
    }

    #[test]
    fn parses_line_and_clear() {
        let sh = shared();
        handle_message(
            &sh,
            r#"{"t":"line","tr":"Hello","src":"Привіт","i":1,"n":1,"final":true}"#,
        );
        {
            let g = sh.lock().unwrap();
            let l = g.line.as_ref().expect("рядок мав з'явитись");
            assert_eq!(l.tr, "Hello");
            assert_eq!(l.src, "Привіт");
        }
        sh.lock().unwrap().line.as_mut().unwrap().shown_at = Some(Instant::now());
        handle_message(&sh, r#"{"t":"clear"}"#);
        assert!(sh.lock().unwrap().line.is_none(), "clear має прибрати рядок");
    }

    #[test]
    fn parses_status() {
        let sh = shared();
        handle_message(&sh, r#"{"t":"status","state":"ready","text":"Parakeet (GPU)"}"#);
        handle_message(&sh, r#"{"t":"status","state":"mic","text":"live"}"#);
        let g = sh.lock().unwrap();
        assert_eq!(g.backend, "Parakeet (GPU)");
        assert!(g.mic_live);
    }

    #[test]
    fn survives_garbage_and_quotes() {
        let sh = shared();
        // не JSON — має просто ігноруватись, а не панікувати
        handle_message(&sh, "Traceback (most recent call last):");
        handle_message(&sh, "");
        assert!(sh.lock().unwrap().line.is_none());

        // лапки й скіски всередині тексту — саме через це тут serde_json,
        // а не саморобний розбір
        handle_message(
            &sh,
            r#"{"t":"line","tr":"say \"hi\" \\ ok","src":"скажи «привіт»"}"#,
        );
        let g = sh.lock().unwrap();
        assert_eq!(g.line.as_ref().unwrap().tr, r#"say "hi" \ ok"#);
    }

    #[test]
    fn formats_chatbox_line() {
        let mut m = TranslatorModule::new();
        m.set_enabled(true);
        m.set_config(TranslatorConfig {
            src_lang: "uk".into(),
            dest_lang: "en".into(),
            ..Default::default()
        });
        m.shared.lock().unwrap().line = Some(line("Hello", "Привіт"));

        m.set_show_original(true);
        m.set_show_lang_tag(true);
        assert_eq!(m.tick().unwrap(), "🌐 [UK➔EN] Hello\n↳ (Привіт)");

        m.set_show_original(false);
        assert_eq!(m.tick().unwrap(), "🌐 [UK➔EN] Hello");

        m.set_show_lang_tag(false);
        assert_eq!(m.tick().unwrap(), "Hello");
    }

    #[test]
    fn original_is_dropped_when_it_does_not_fit() {
        let mut m = module();
        m.set_show_original(true);
        m.shared.lock().unwrap().line = Some(line(&"a".repeat(80), &"б".repeat(80)));
        assert_eq!(m.tick().unwrap(), "a".repeat(80));
    }

    #[test]
    fn stale_line_is_dropped() {
        let mut m = TranslatorModule::new();
        m.set_enabled(true);
        let mut old = line("стара", "стара");
        old.since = Instant::now() - LINE_TTL - Duration::from_secs(1);
        m.shared.lock().unwrap().line = Some(old);
        assert!(m.tick().is_none(), "простроченим рядком не світимо");
    }

    #[test]
    fn rejects_bad_project_dir() {
        assert!(TranslatorModule::check_project_dir("").is_err());
        assert!(TranslatorModule::check_project_dir("/nope/nothing").is_err());
    }

    #[test]
    fn strips_terminal_colors_from_log() {
        assert_eq!(strip_ansi("\u{1b}[0;32m[Parakeet]\u{1b}[0m готовий"), "[Parakeet] готовий");
    }
}
