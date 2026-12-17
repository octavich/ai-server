use super::*;

const EN: [(&str, &str); 13] = [
    ("Test API", "Send a short request to Qwen4"),
    ("Benchmark", "Generate up to 128 tokens"),
    ("Live logs", "Ctrl+C stops the stream"),
    ("GPU and memory", "Inspect nvidia-smi and free"),
    ("Models", "List local models"),
    ("Diagnostics", "Check network, disk, GPU and API"),
    ("Service status", "Inspect systemd status"),
    ("Start server", "Start the service"),
    ("Restart server", "Active requests will end"),
    ("Stop server", "API will go offline"),
    ("Verify weights", "Stops service to check files"),
    ("Update engine", "Update and restart service"),
    ("Reveal API key", "Key will appear on screen"),
];

const WHITE: u8 = 255;
const DIM: u8 = 146;
const ICE: u8 = 159;
const HOT: u8 = 216;
const FOCUS: u8 = 1;
const FLASH: u8 = 2;
const DARK: u8 = 0;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Cell(char, u8, u8);
pub(super) struct Frame {
    pub rows: Vec<Vec<Cell>>,
    w: usize,
}
impl Frame {
    fn put(&mut self, x: usize, y: usize, text: &str, c: u8) {
        if let Some(row) = self.rows.get_mut(y) {
            for (cell, ch) in row.iter_mut().skip(x).zip(text.chars()) {
                *cell = Cell(ch, c, 16)
            }
        }
    }
    fn right(&mut self, pad: usize, y: usize, text: &str, c: u8) {
        self.put(
            self.w.saturating_sub(pad + text.chars().count()),
            y,
            text,
            c,
        )
    }
    fn rule(&mut self, y: usize, pad: usize) {
        self.put(pad, y, &"-".repeat(self.w - pad * 2), 60)
    }
    // Sample twice per terminal row to keep the disk round on a monospace grid.
    fn disk(&mut self, left: usize, top: usize, bottom: usize, t: f32, fine: bool) {
        let width = self.w - left;
        let height = bottom - top;
        let scale = (width as f32 / 5.4).min(height as f32 / 2.72);
        for j in 0..height {
            for i in 0..width {
                let x = (i as f32 - width as f32 * 0.52) / (2. * scale);
                let y = (j as f32 - height as f32 * 0.47) / scale;
                let hash = (i as u32).wrapping_mul(374761393) ^ (j as u32).wrapping_mul(668265263);
                let hash = (hash ^ (hash >> 13)).wrapping_mul(1274126177);
                let noise = (hash % 1000) as f32 / 1000.;
                let sample = |y: f32| {
                    let (u, v) = (x * 0.976 - y * 0.218, x * 0.218 + y * 0.976);
                    let r = u.hypot(v);
                    if r < 0.54 {
                        return (16, 0);
                    }
                    let arc = if v < 0. { 0.87 } else { 0.59 };
                    let bend = (arc * arc - u * u).max(0.).sqrt();
                    let line = if v < 0. {
                        v + bend * 0.94
                    } else {
                        v - bend * 0.98
                    };
                    let dist = line.abs();
                    let phase = line * 76. + u * 2.8 - t * 1.7;
                    let ripple = (phase.sin() + 0.55 * (phase * 1.7 + t * 1.2).sin()) * 0.23;
                    let fade = (1.49 - u.abs() * 0.76).clamp(0., 1.);
                    let disk = (-dist / (0.14 + u.abs() * 0.045)).exp()
                        * (0.86 + noise * 0.26 + ripple)
                        * fade;
                    let ring = (-(r - 0.54) * 24.).exp();
                    let haze = (-dist * 3.).exp() * fade * 0.13;
                    let lum = (disk * 1.1 + ring * 0.98 + haze) * (1. - u * 0.22);
                    let a = (lum * 10.).clamp(0., 10.) as usize;
                    let colors = if v > 0. {
                        [16, 233, 53, 89, 125, 167, 209, 215, 222, 230, 255]
                    } else {
                        [16, 233, 17, 54, 55, 99, 105, 147, 189, 195, 255]
                    };
                    (colors[a], a)
                };
                let (upper, a) = sample(y);
                let (lower, b) = sample(y + 0.5 / scale);
                let cell = if a + b == 0 {
                    if x.hypot(y) < 0.56 {
                        continue;
                    }
                    if hash % 103 == 1 {
                        Cell('+', if (t + x * 8.).sin() > 0.6 { ICE } else { 103 }, 16)
                    } else if hash % 17 == 4 {
                        Cell('.', if hash.is_multiple_of(5) { 103 } else { 60 }, 16)
                    } else {
                        continue;
                    }
                } else if fine {
                    Cell('▀', upper, lower)
                } else {
                    Cell(
                        b" .:;+=x%#@@ "[a.max(b)] as char,
                        if a > b { upper } else { lower },
                        16,
                    )
                };
                self.rows[top + j][left + i] = cell;
            }
        }
    }
}
impl Ui {
    pub(super) fn text<'a>(&self, en: &'a str, ru: &'a str) -> &'a str {
        if self.ru {
            ru
        } else {
            en
        }
    }
    fn style(&self, c: u8) -> String {
        if !self.color {
            return if c == FOCUS || c == FLASH {
                "\x1b[0;7m"
            } else {
                "\x1b[0m"
            }
            .into();
        }
        if self.rich {
            return match c {
                FOCUS => "\x1b[0;38;5;16;48;5;159m".into(),
                FLASH => "\x1b[0;38;5;16;48;5;255m".into(),
                _ => format!("\x1b[0;48;5;16;38;5;{c}m"),
            };
        }
        match c {
            FOCUS => "\x1b[0;30;46m".into(),
            FLASH => "\x1b[0;30;47m".into(),
            _ => format!(
                "\x1b[0;40;{}m",
                match c {
                    ICE | 225 => 96,
                    114 => 92,
                    203 | 209 | 89 | 125 | 167 => 91,
                    216 | 223 | 230 => 93,
                    54 | 61 | 99 | 55 | 105 => 94,
                    141 | 183 => 95,
                    60 | 17 | 233 => 90,
                    WHITE => 97,
                    _ => 37,
                }
            ),
        }
    }
    pub(super) fn render(&self, w: usize, h: usize, s: &Snapshot, t: f32) -> Frame {
        let mut f = Frame {
            rows: vec![vec![Cell(' ', DARK, 16); w]; h],
            w,
        };
        let tr = |en, ru| self.text(en, ru);
        if w < 38 || h < 12 {
            f.put(
                0,
                0,
                tr(
                    "Resize to 38x12   q quit",
                    "Увеличь окно до 38x12   q выход",
                ),
                WHITE,
            );
            return f;
        }
        let pad = (w / 32).clamp(1, 7);
        let wide = w >= 72 && h >= 18;
        let roomy = wide && h >= 30;
        let top = usize::from(roomy);
        let status = match s.service.as_str() {
            "active" if s.ready => (114, tr("API ONLINE", "API ГОТОВ")),
            "active" => (HOT, tr("API NOT READY", "API НЕ ГОТОВ")),
            "failed" => (203, tr("SERVICE FAILED", "СБОЙ СЛУЖБЫ")),
            "inactive" => (203, tr("STOPPED", "ОСТАНОВЛЕН")),
            "activating" => (HOT, tr("STARTING", "ЗАПУСК")),
            "deactivating" => (HOT, tr("STOPPING", "ОСТАНОВКА")),
            "" => (DIM, tr("CHECKING", "ПРОВЕРКА")),
            _ => (HOT, tr("NO DATA", "НЕТ ДАННЫХ")),
        };
        f.put(
            pad,
            top,
            if wide {
                "B E T E L G E U S E"
            } else {
                "BETELGEUSE"
            },
            WHITE,
        );
        f.right(pad, top, status.1, status.0);
        if w >= 90 {
            f.put(w / 2 - 8, top, "127.0.0.1:8080/v1", DIM)
        }
        let stats = if wide { h - 6 } else { 1 };
        let missing = if s.service.is_empty() { "..." } else { "N/A" };
        let (gpu, vram) = match s.gpu {
            Some([used, total, pct, temp]) => (
                format!("{pct}%  {temp} C"),
                format!("{:.1}/{:.1}GiB", used as f64 / 1024., total as f64 / 1024.),
            ),
            None => (missing.into(), missing.into()),
        };
        let ram = s
            .ram
            .map(|(used, total)| {
                format!(
                    "{:.1}/{:.1}GiB",
                    used as f64 / 1048576.,
                    total as f64 / 1048576.
                )
            })
            .unwrap_or_else(|| missing.into());
        let col = (w - pad * 2) / 3;
        if wide {
            f.rule(top + 1, pad);
            f.rule(stats, pad);
            for (i, (name, val)) in [("GPU", gpu), ("VRAM", vram), ("RAM", ram)]
                .into_iter()
                .enumerate()
            {
                let x = pad + col * i;
                f.put(x, stats + 1, name, DIM);
                f.put(x + 6, stats + 1, &val, WHITE);
                let ratio = match i {
                    0 => s.gpu.map(|v| v[2] as f32 / 100.),
                    1 => s.gpu.map(|v| v[0] as f32 / v[1].max(1) as f32),
                    _ => s.ram.map(|(u, t)| u as f32 / t.max(1) as f32),
                };
                let length = col - 4;
                f.put(
                    x,
                    stats + 2,
                    &if self.rich { "─" } else { "." }.repeat(length),
                    103,
                );
                if let Some(value) = ratio {
                    f.put(
                        x,
                        stats + 2,
                        &if self.rich { "━" } else { "=" }
                            .repeat((value.clamp(0., 1.) * length as f32).round() as usize),
                        if value > 0.9 { HOT } else { ICE },
                    )
                }
            }
        } else {
            f.put(pad, 1, "Qwen4-35B-A3B", DIM);
            f.right(pad, 1, &format!("GPU {gpu}"), ICE);
            f.put(pad, 2, &format!("VRAM {vram}  RAM {ram}"), DIM);
        }
        let base = if wide {
            top + if h <= 25 { 2 } else { 3 }
        } else {
            4
        };
        let end = if wide {
            stats - usize::from(h > 25)
        } else {
            h - 3
        };
        let avail = end - base;
        let menu = if wide {
            (w * 32 / 100).clamp(27, 44)
        } else {
            w - pad * 2
        };
        if wide {
            f.disk(menu + pad + 1, top + 2, stats, t, self.rich && self.color);
            f.right(pad, stats - 1, "Qwen4-35B-A3B", WHITE);
        }
        let grouped = avail >= 16;
        let double = avail >= 31;
        let count = avail.min(ACTIONS.len());
        let first = self
            .index
            .saturating_sub(count / 2)
            .min(ACTIONS.len() - count);
        let mut row = base
            + (avail.saturating_sub(if double {
                31
            } else if avail >= 18 {
                18
            } else {
                16
            })) / 2;
        for (i, action) in ACTIONS.iter().enumerate().skip(first).take(count) {
            if grouped && [0, 7, 10].contains(&i) {
                let heading = match i {
                    0 => tr("OBSERVE", "МОНИТОРИНГ"),
                    7 => tr("SERVICE", "СЛУЖБА"),
                    _ => tr("MAINTENANCE", "ОБСЛУЖИВАНИЕ"),
                };
                if avail >= 18 && i != 0 {
                    row += 1
                }
                f.put(pad, row, heading, ICE);
                row += 1;
            }
            let label = if self.ru { action.1 } else { EN[i].0 };
            let selected = self.index == i;
            let elapsed = self.changed.elapsed().as_millis();
            let color = if selected {
                if self.motion && elapsed < 64 {
                    FLASH
                } else {
                    FOCUS
                }
            } else {
                WHITE
            };
            if selected {
                f.put(pad, row, &" ".repeat(menu), color);
                if self.motion && elapsed < 160 && self.rich {
                    let n = ((menu as f64) * (1. - (1. - elapsed as f64 / 160.).powi(3))) as usize;
                    f.put(pad + n, row, &" ".repeat((menu - n).min(4)), FLASH);
                }
            }
            f.put(pad + 1, row, if selected { ">" } else { " " }, color);
            f.put(pad + 3, row, label, color);
            let cmd = action.0;
            if menu >= label.chars().count() + cmd.len() + 6 {
                f.put(
                    pad + menu - 1 - cmd.len(),
                    row,
                    cmd,
                    if selected { color } else { 103 },
                )
            }
            row += if double { 2 } else { 1 };
        }
        let action = ACTIONS[self.index];
        let desc = if self.ru { action.2 } else { EN[self.index].1 };
        if self.help {
            for n in base..end {
                f.put(pad, n, &" ".repeat(menu), DARK)
            }
            let keys = [
                tr("KEYBOARD", "КЛАВИШИ"),
                tr("Up/Down   Select", "Вверх/вниз   Выбор"),
                tr("Home/End  First/last", "Home/End  Начало/конец"),
                tr("Tab       Next group", "Tab       Другая группа"),
                tr("Enter     Run", "Enter     Выполнить"),
                tr("L         Language", "L         Язык"),
                tr("M         Motion", "M         Анимация"),
                tr("Esc       Back", "Esc       Назад"),
            ];
            let short = [
                tr("Up/Down select  Enter run", "Вверх/вниз выбор  Enter пуск"),
                tr("M motion    L language", "M анимация    L язык"),
                tr("Tab group    Esc back", "Tab группа    Esc назад"),
            ];
            let show: &[&str] = if avail < 8 { &short } else { &keys };
            for (i, k) in show.iter().take(avail).enumerate() {
                f.put(pad, base + i, k, WHITE)
            }
        }
        f.rule(h - 3, pad);
        if self.help {
            f.put(pad, h - 2, tr("Esc  Back", "Esc  Назад"), ICE)
        } else {
            f.put(pad, h - 2, desc, if self.confirm { HOT } else { WHITE });
            if w >= 62 {
                f.right(pad, h - 2, &format!("ai {}", action.0), ICE)
            }
        }
        let foot = if self.help {
            tr("L  RU", "L  EN")
        } else if self.confirm {
            tr("Y confirm   Esc cancel", "Y подтвердить   Esc отменить")
        } else if w >= 72 {
            tr(
                "Up/Down select    Enter run    M motion    L RU    ? help    Q quit",
                "Вверх/вниз выбор   Enter запуск   M эффект   L EN   ? помощь   Q выход",
            )
        } else {
            tr(
                "Enter run  M  L RU  ? help  Q quit",
                "Enter пуск  M  L EN  ? помощь  Q",
            )
        };
        f.put(pad, h - 1, foot, DIM);
        if w >= 84 && !self.help {
            f.right(pad, h - 1, &format!("{:02} / 13", self.index + 1), DIM)
        }
        f
    }
    pub(super) fn draw(
        &self,
        out: &mut impl Write,
        new: &Frame,
        old: Option<&Frame>,
    ) -> io::Result<()> {
        let mut bytes = Vec::new();
        for (y, row) in new.rows.iter().enumerate() {
            let prev = old.and_then(|f| f.rows.get(y));
            let mut pos = None;
            let mut ink = None;
            for (x, &cell) in row.iter().enumerate() {
                if prev.and_then(|r| r.get(x)) == Some(&cell) {
                    continue;
                }
                if pos != Some(x) {
                    queue!(bytes, MoveTo(x as u16, y as u16))?
                }
                if ink != Some((cell.1, cell.2)) {
                    queue!(bytes, Print(self.style(cell.1)))?;
                    if cell.2 != 16 {
                        queue!(bytes, Print(format!("\x1b[48;5;{}m", cell.2)))?;
                    }
                    ink = Some((cell.1, cell.2))
                }
                queue!(bytes, Print(cell.0))?;
                pos = Some(x + 1)
            }
        }
        out.write_all(&bytes)?;
        out.flush()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fits() {
        for (w, h) in [
            (38, 12),
            (72, 18),
            (80, 24),
            (100, 29),
            (110, 30),
            (168, 53),
        ] {
            for ru in [true, false] {
                for (index, a) in ACTIONS.iter().enumerate() {
                    let ui = Ui {
                        index,
                        confirm: false,
                        help: false,
                        ru,
                        motion: false,
                        color: false,
                        rich: false,
                        changed: Instant::now(),
                    };
                    let frame = ui.render(w, h, &Snapshot::default(), 0.);
                    let label = if ru { a.1 } else { EN[index].0 };
                    assert!(
                        frame.rows.iter().any(|r| r
                            .iter()
                            .map(|c| c.0)
                            .collect::<String>()
                            .contains(&format!("> {label}"))),
                        "{w}x{h} {label}"
                    );
                }
            }
        }
    }
}
