use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode as Key, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Print, ResetColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    env,
    io::{self, Write},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

const ACTIONS: [(&str, &str, &str); 13] = [
    ("test", "Проверить API", "Отправить короткий запрос модели"),
    (
        "benchmark",
        "Замерить скорость",
        "Сгенерировать до 128 токенов",
    ),
    ("logs", "Журнал", "Ctrl+C завершает просмотр"),
    ("stats", "Видеокарта и память", "Показать nvidia-smi и free"),
    ("models", "Модели", "Показать загруженные файлы"),
    ("doctor", "Диагностика", "Проверить сеть, диск, GPU и API"),
    ("status", "Состояние службы", "Показать отчёт systemd"),
    ("start", "Запустить", "Запустить службу"),
    ("restart", "Перезапустить", "Активные запросы прервутся"),
    ("stop", "Остановить", "API станет недоступен"),
    ("repair", "Проверить веса", "Остановка и проверка файлов"),
    ("update", "Обновить движок", "Обновление с перезапуском"),
    ("key", "Показать ключ", "Ключ будет виден на экране"),
];
#[derive(Default, Clone, PartialEq)]
struct Snapshot {
    service: String,
    ready: bool,
    gpu: Option<[u32; 4]>,
    ram: Option<(u64, u64)>,
}
fn output(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}
fn memory(s: &str) -> Option<(u64, u64)> {
    let read = |name: &str| -> Option<u64> {
        s.lines()
            .find(|l| l.starts_with(name))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    };
    let total = read("MemTotal:")?;
    Some((total.checked_sub(read("MemAvailable:")?)?, total))
}
fn gpu(s: &str) -> Option<[u32; 4]> {
    let mut fields = s.lines().next()?.split(',').map(|n| n.trim().parse().ok());
    Some([
        fields.next()??,
        fields.next()??,
        fields.next()??,
        fields.next()??,
    ])
}
fn sample() -> Snapshot {
    let mut service = output("systemctl", &["is-active", "ai-server"]);
    if service.is_empty() {
        service = "unknown".into();
    }
    let ready = output(
        "curl",
        &[
            "--noproxy",
            "*",
            "-s",
            "--max-time",
            "1",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code}",
            "http://127.0.0.1:8080/health",
        ],
    ) == "200";
    let ram = memory(&std::fs::read_to_string("/proc/meminfo").unwrap_or_default());
    let gpu = gpu(&output(
        "nvidia-smi",
        &[
            "--query-gpu=memory.used,memory.total,utilization.gpu,temperature.gpu",
            "--format=csv,noheader,nounits",
        ],
    ));
    Snapshot {
        service,
        ready,
        gpu,
        ram,
    }
}
struct Screen;
impl Screen {
    fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let screen = Self;
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            Hide,
            Clear(ClearType::All)
        )?;
        Ok(screen)
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), ResetColor, Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}
struct Ui {
    ru: bool,
    help: bool,
    index: usize,
    confirm: bool,
    motion: bool,
    rich: bool,
    color: bool,
    changed: Instant,
}
mod view;
fn confirm_required(cmd: &str) -> bool {
    matches!(
        cmd,
        "start" | "restart" | "stop" | "repair" | "update" | "key"
    )
}
fn action(ui: &Ui, cmd: &str) -> io::Result<()> {
    let _guard = Screen::enter()?;
    execute!(io::stdout(), Show)?;
    terminal::disable_raw_mode()?;
    println!("ai {cmd}\n");
    let result = Command::new("/usr/local/bin/ai").arg(cmd).status();
    match result {
        Err(e) => println!("{} {e}", ui.text("Launch failed", "Ошибка запуска")),
        Ok(s) if !s.success() => println!("{s}  {}", ui.text("See ai logs", "См. ai logs")),
        _ => (),
    }
    println!("\n{}", ui.text("Enter - back", "Enter - вернуться"));
    io::stdin().read_line(&mut String::new())?;
    Ok(())
}
fn main() -> io::Result<()> {
    // Ctrl+C should interrupt journalctl or curl, then return to the menu.
    signal_hook::flag::register(
        signal_hook::consts::SIGINT,
        Arc::new(std::sync::atomic::AtomicBool::new(false)),
    )?;
    let term = env::var("TERM").unwrap_or_default();
    let mut ui = Ui {
        ru: match env::var("AI_LANG").as_deref() {
            Ok("ru") => true,
            Ok("en") => false,
            _ => env::var_os("SSH_CONNECTION").is_some() || env::var_os("SSH_TTY").is_some(),
        },
        help: false,
        index: 0,
        confirm: false,
        motion: env::var_os("AI_NO_MOTION").is_none(),
        rich: term.contains("256") || term.contains("kitty"),
        color: env::var_os("NO_COLOR").is_none(),
        changed: Instant::now(),
    };
    let state = Arc::new(Mutex::new(Snapshot::default()));
    let data = state.clone();
    thread::spawn(move || loop {
        let next = sample();
        *data.lock().unwrap() = next;
        thread::sleep(Duration::from_secs(3));
    });
    let start = Instant::now();
    let mut screen = Screen::enter()?;
    let mut last = None;
    let mut size = (0, 0);
    loop {
        let (w, h) = terminal::size()?;
        if w < 38 || h < 12 {
            ui.confirm = false;
        }
        let frame = ui.render(
            w as usize,
            h as usize,
            &state.lock().unwrap(),
            if ui.motion {
                start.elapsed().as_secs_f32()
            } else {
                0.
            },
        );
        if size != (w, h) {
            size = (w, h);
            last = None;
        }
        ui.draw(&mut io::stdout(), &frame, last.as_ref())?;
        last = Some(frame);
        if !event::poll(Duration::from_millis(if !ui.motion {
            600
        } else if ui.changed.elapsed().as_millis() < 160 {
            33
        } else {
            135
        }))? {
            continue;
        }
        let Event::Key(k) = event::read()? else {
            continue;
        };
        if k.kind == KeyEventKind::Release {
            continue;
        }
        if k.code == Key::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            break;
        }
        let key = match k.code {
            Key::Char(c) => Key::Char(match c.to_lowercase().next().unwrap_or(c) {
                'й' => 'q',
                'ь' => 'm',
                'д' => 'l',
                'о' => 'j',
                'л' => 'k',
                'н' => 'y',
                'т' => 'n',
                other => other,
            }),
            other => other,
        };
        if ui.confirm {
            match key {
                Key::Char('y') => ui.confirm = false,
                Key::Esc | Key::Char('n') | Key::Char('q') => {
                    ui.confirm = false;
                    continue;
                }
                _ => continue,
            }
        } else if key == Key::Char('?') || ui.help {
            if key == Key::Char('l') {
                ui.ru = !ui.ru
            } else {
                ui.help = !ui.help
            }
            continue;
        } else {
            let old = ui.index;
            match key {
                Key::Tab => {
                    ui.index = match ui.index {
                        0..=6 => 7,
                        7..=9 => 10,
                        _ => 0,
                    }
                }
                Key::Char('l') => ui.ru = !ui.ru,
                Key::Esc | Key::Char('q') => break,
                Key::Char('m') => ui.motion = !ui.motion,
                Key::Up | Key::Char('k') => {
                    ui.index = (ui.index + ACTIONS.len() - 1) % ACTIONS.len()
                }
                Key::Down | Key::Char('j') => ui.index = (ui.index + 1) % ACTIONS.len(),
                Key::Home => ui.index = 0,
                Key::End => ui.index = ACTIONS.len() - 1,
                Key::Enter if w >= 38 && h >= 12 => {
                    if confirm_required(ACTIONS[ui.index].0) {
                        ui.confirm = true;
                        continue;
                    }
                }
                _ => continue,
            }
            if old != ui.index {
                ui.changed = Instant::now()
            }
            if k.code != Key::Enter {
                continue;
            }
        }
        drop(screen);
        action(&ui, ACTIONS[ui.index].0)?;
        screen = Screen::enter()?;
        last = None;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn telemetry() {
        assert_eq!(gpu("8182, 12288, 43, 70\n"), Some([8182, 12288, 43, 70]));
        assert_eq!(gpu("N/A"), None);
        assert_eq!(
            memory("MemTotal: 120 kB\nMemAvailable: 20 kB"),
            Some((100, 120))
        );
        assert_eq!(memory(""), None);
    }
    #[test]
    fn guard_actions() {
        for cmd in ["key", "stop", "start", "restart", "update", "repair"] {
            assert!(confirm_required(cmd));
        }
        assert!(!confirm_required("logs"));
    }
}
