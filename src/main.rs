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
    (
        "doctor",
        "Диагностика",
        "Проверить сеть, диск, драйвер и API",
    ),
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
    let service = output("systemctl", &["is-active", "ai-server"]);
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
    index: usize,
    confirm: bool,
    motion: bool,
    rich: bool,
    color: bool,
    changed: Instant,
}
impl Ui {
    fn ink(&self, n: u8) -> String {
        if !self.color {
            return String::new();
        }
        if self.rich {
            format!("\x1b[38;5;{n}m")
        } else {
            format!(
                "\x1b[{}m",
                match n {
                    114 => 92,
                    203 => 91,
                    180 | 215 | 216 | 222 | 229 => 93,
                    109 | 110 => 96,
                    _ => 97,
                }
            )
        }
    }
    fn lines(&self, width: usize, height: usize, s: &Snapshot, t: f32) -> Vec<String> {
        let w = width.saturating_sub(4).min(98);
        if w < 34 || height < 12 {
            return vec!["Увеличь окно до 38x12   q выход"
                .chars()
                .take(width.saturating_sub(1))
                .collect()];
        }
        let mut lines = vec![];
        let amber = self.ink(215);
        let muted = self.ink(110);
        let white = self.ink(255);
        let reset = "\x1b[0m";
        let status = match s.service.as_str() {
            "active" if s.ready => (114, "API готов"),
            "active" => (222, "API не готов"),
            "inactive" => (203, "Остановлен"),
            "failed" => (203, "Ошибка службы"),
            "activating" => (222, "Запускается"),
            "deactivating" => (222, "Остановка"),
            "" => (110, "Проверка…"),
            _ => (203, "Нет данных"),
        };
        let title = "BETELGEUSE";
        let gap = w - title.len() - status.1.chars().count();
        lines.push(format!(
            "{amber}\x1b[1m{title}{:gap$}{}{}{reset}",
            "",
            self.ink(status.0),
            status.1
        ));
        let (load, vram) = match s.gpu {
            Some([used, total, pct, temp]) => (
                format!("GPU    {pct}%   {temp}°C"),
                format!(
                    "VRAM   {:.1} / {:.1} GiB",
                    used as f64 / 1024.,
                    total as f64 / 1024.
                ),
            ),
            None => ("GPU    —".into(), "VRAM   —".into()),
        };
        let ram = match s.ram {
            Some((used, total)) => format!(
                "RAM    {:.1} / {:.1} GiB",
                used as f64 / 1048576.,
                total as f64 / 1048576.
            ),
            None => "RAM    —".into(),
        };
        let tall = height >= 21;
        let facts = if tall {
            vec![
                "Qwen4-35B-A3B".into(),
                "127.0.0.1:8080/v1".into(),
                String::new(),
                load,
                vram,
                ram,
            ]
        } else {
            vec!["Qwen4-35B-A3B".into(), load, vram, ram]
        };
        for (y, f) in facts.iter().enumerate() {
            let mut line = format!("{}{f}", if y == 0 { &white } else { &muted });
            if tall && w >= 54 {
                line.push_str(&" ".repeat(26 - f.chars().count()));
                let span = w - 26;
                let mut prev = 0;
                for x in 0..span {
                    let dx = (x as f32 - span as f32 * 0.53) / 2.;
                    let dy = y as f32 - 2.5;
                    let d = dx.hypot(dy);
                    let turbulence = (dx * 1.7 + t * 0.7).sin() + (dy * 2.2 - t).cos();
                    let (n, ch) = if d < 2.66 + 0.13 * turbulence {
                        if turbulence > 0.5 {
                            (229, '@')
                        } else if turbulence > -0.6 {
                            (222, '#')
                        } else {
                            (215, '%')
                        }
                    } else if d < 3.7 + 0.35 * turbulence {
                        (216, '+')
                    } else if d < 6. && (d * 2. - t + turbulence).cos() > 0.45 {
                        (180, '.')
                    } else if (x * 31 + y * 71 + x * y * 7) % 29 == 3 {
                        (
                            109,
                            if (t + x as f32).sin() > 0.75 {
                                '+'
                            } else {
                                '.'
                            },
                        )
                    } else {
                        (0, ' ')
                    };
                    if n != 0 && n != prev {
                        line.push_str(&self.ink(n));
                        prev = n
                    }
                    line.push(ch)
                }
            }
            lines.push(line)
        }
        let rule = || format!("{muted}{}", "─".repeat(w));
        lines.push(rule());
        let count = (height - lines.len() - 3).min(ACTIONS.len());
        let first = self
            .index
            .saturating_sub(count / 2)
            .min(ACTIONS.len() - count);
        for (i, (cmd, label, _)) in ACTIONS.iter().enumerate().skip(first).take(count) {
            let active = i == self.index;
            let gap = w - label.chars().count() - cmd.len() - 7;
            let focus = if !self.color {
                "\x1b[7m"
            } else if !self.rich {
                "\x1b[30;43m"
            } else if self.motion && self.changed.elapsed().as_millis() < 70 {
                "\x1b[38;5;16;48;5;229m"
            } else if self.motion && self.changed.elapsed().as_millis() < 145 {
                "\x1b[38;5;16;48;5;222m"
            } else {
                "\x1b[38;5;16;48;5;215m"
            };
            let (a, b, p) = if active {
                (focus, focus, ">")
            } else {
                (white.as_str(), muted.as_str(), " ")
            };
            lines.push(format!("{a} {p} {label}{:gap$}{b}ai {cmd} {reset}", ""));
        }
        lines.push(rule());
        let (_, _, desc) = ACTIONS[self.index];
        let hint = if self.confirm {
            format!("! {desc}")
        } else {
            desc.into()
        };
        lines.push(format!(
            "{amber}{}",
            hint.chars().take(w).collect::<String>()
        ));
        let footer = if self.confirm {
            String::from("y подтвердить   Esc отменить")
        } else if w >= 57 {
            format!(
                "↑↓ выбор   Enter открыть   m анимация   q выход   {:02}/13",
                self.index + 1
            )
        } else {
            format!("↑↓  Enter  m  q выход   {:02}/13", self.index + 1)
        };
        lines.push(format!("{muted}{footer}"));
        lines
    }
}
fn confirm_required(cmd: &str) -> bool {
    matches!(
        cmd,
        "start" | "restart" | "stop" | "repair" | "update" | "key"
    )
}
fn action(cmd: &str) -> io::Result<()> {
    let _guard = Screen::enter()?;
    execute!(io::stdout(), Show)?;
    terminal::disable_raw_mode()?;
    println!("ai {cmd}\n");
    let result = Command::new("/usr/local/bin/ai").arg(cmd).status();
    match result {
        Err(e) => println!("Ошибка запуска: {e}"),
        Ok(s) if !s.success() => println!("Команда завершилась: {s}"),
        _ => (),
    }
    println!("\nEnter — вернуться");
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
    let mut last = Vec::new();
    let mut size = (0, 0);
    loop {
        let (w, h) = terminal::size()?;
        if w < 38 || h < 12 {
            ui.confirm = false;
        }
        let lines = ui.lines(
            w as usize,
            h as usize,
            &state.lock().unwrap(),
            if ui.motion {
                start.elapsed().as_secs_f32()
            } else {
                0.
            },
        );
        let mut out = io::stdout();
        let bg = if !ui.color {
            ""
        } else if ui.rich {
            "\x1b[48;5;16m"
        } else {
            "\x1b[40m"
        };
        if size != (w, h) {
            queue!(out, Print(bg), Clear(ClearType::All))?;
            size = (w, h);
            last.clear()
        }
        let x = w.saturating_sub(98) / 2;
        let y = h.saturating_sub(lines.len() as u16) / 2;
        for (i, line) in lines.iter().enumerate() {
            if last.get(i) != Some(line) {
                queue!(
                    out,
                    MoveTo(if w >= 38 { x.max(2) } else { 0 }, y + i as u16),
                    ResetColor,
                    Print(bg),
                    Clear(ClearType::UntilNewLine),
                    Print(line),
                    ResetColor
                )?;
            }
        }
        out.flush()?;
        last = lines;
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
        if ui.confirm {
            ui.confirm = false;
            if k.code != Key::Char('y') {
                continue;
            }
        } else {
            let old = ui.index;
            match k.code {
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
        action(ACTIONS[ui.index].0)?;
        screen = Screen::enter()?;
        last.clear();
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
    fn menu_fits() {
        for (width, height) in [(38, 12), (80, 24), (56, 21), (120, 32)] {
            for (index, _) in ACTIONS.iter().enumerate() {
                let ui = Ui {
                    index,
                    confirm: false,
                    motion: false,
                    color: false,
                    rich: false,
                    changed: Instant::now(),
                };
                let rows = ui.lines(width, height, &Snapshot::default(), 0.);
                assert!(rows.len() <= height);
                assert!(rows
                    .iter()
                    .any(|row| row.contains(&format!("> {}", ACTIONS[index].1))));
                for row in rows {
                    assert!(
                        row.replace("\x1b[7m", "")
                            .replace("\x1b[0m", "")
                            .replace("\x1b[1m", "")
                            .chars()
                            .count()
                            <= width - 4,
                        "{row}"
                    );
                }
            }
        }
    }
    #[test]
    fn guard_actions() {
        for cmd in ["key", "stop", "start", "restart", "update", "repair"] {
            assert!(confirm_required(cmd));
        }
        assert!(!confirm_required("logs"));
    }
}
