# Домашний сервер Qwen4 для MacBook

Arch Linux без графики на отдельном NVMe. Windows остаётся на своём диске. После загрузки Arch сервер работает без входа в систему. На Mac адрес API — **http://127.0.0.1:8080/v1**, имя модели — **qwen4-35b-a3b**. Пока запущена Windows, этот сервер недоступен.

Профиль рассчитан на RTX 3060 12 ГБ, i5-12400F и 16 ГБ DDR4. [Betelgeuse](https://github.com/Betelgeuse-AI/Betelgeuse/releases/tag/v0.10.0) 0.10.0, [Qwen4 UD-IQ4_XS](https://github.com/Betelgeuse-AI/Betelgeuse/blob/v0.10.0/docs/models.md), 4096 токенов на запрос вместе с ответом, 6 потоков. Кэш экспертов выбирает движок. Примерно 32 ГБ весов и дополнительная модель Sagittarius-A для ускорения, если доступна. Скорость на конкретном ПК нужно измерить. Проверка на реальном ПК ещё предстоит.

## Меню в терминале

![Полноэкранное меню Betelgeuse в терминале](docs/terminal.gif)

[Запись тестового сеанса 128×38](docs/terminal-design.md) с демонстрационными показателями. В терминале с 256 цветами светящийся диск рисуется полублоками. В стандартной консоли Linux используется ASCII.

В локальной консоли по умолчанию выбран английский, в сеансе SSH — русский. Меню определяет SSH по SSH_CONNECTION или SSH_TTY. Если в tmux язык определился неверно или шрифт не поддерживает кириллицу, нажми L либо запусти `AI_LANG=en ai` или `AI_LANG=ru ai`. Язык вывода внешних системных программ задаётся отдельно.

На сервере выполни `ai`. С Mac можно сразу открыть меню командой `ssh -4 -t octavich@ai.local ai`. Если SSH не находит команду, укажи полный путь `/usr/local/bin/ai`. Для нового сервера интерфейс устанавливается автоматически.

**Если сервер уже установлен**, обнови только CLI в терминале Arch. Веса, параметры SSH, ключ API и работающая служба останутся на месте.

```sh
d=$(mktemp -d) && curl -fsSL --retry 3 https://raw.githubusercontent.com/octavich/ai-server/main/install.sh -o "$d/install.sh" && sudo bash "$d/install.sh" --cli-only && ai
```

Вверху отображается готовность API. Внизу видны загрузка и температура GPU, объём занятой видеопамяти и оперативной памяти. Проверки идут в фоне примерно каждые три секунды. Пока идёт первая проверка, видны три точки. N/A означает отсутствие данных. Во время первой загрузки весов API ещё недоступен, открой «Журнал».

| Клавиша | Действие |
|---|---|
| ↑ ↓ или k j | Выбрать строку |
| Home / End | Перейти в начало или конец |
| Enter | Выполнить команду |
| y / Esc | Подтвердить или отменить изменение службы или показ ключа |
| Ctrl+C, затем Enter | Выйти из журнала и вернуться в меню |
| Tab | Перейти к следующей группе |
| L | Сменить язык меню |
| ? | Открыть справку |
| M | Переключить анимацию диска и подсветки |
| q или Esc | Закрыть меню |

Минимальный размер 38×12, для полной шапки и всех команд подойдёт 80×24. Используй `AI_NO_MOTION=1 ai` для запуска без анимации или `NO_COLOR=1 ai` для системных цветов. Прямые подкоманды работают как раньше. Без интерактивного терминала `ai` печатает справку. Команда `ai update` обновляет движок Betelgeuse, для самого меню используй `--cli-only`.

TUI написан на Rust с Crossterm. Установщик проверяет SHA256 готового бинарника Linux x86-64. Для разработки запусти `cargo test --locked` и `cargo run --locked`. Действия из меню вызывают установленную команду /usr/local/bin/ai. Для сборки релиза с установленной целью musl выполни

```sh
CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld cargo build --locked --release --target x86_64-unknown-linux-musl
```

## Выбери схему установки

- **Windows и Arch на одном SSD** — [ручная разметка 120 ГБ, LUKS, MSI и GRUB](DUAL-BOOT.md). Выполни общие проверки ниже. В разделе 4 выбирай столбец «Общий SSD». **Авторазметка уничтожит Windows.**
- **Отдельный пустой SSD** — следуй разделам 1–4 и столбцу «Пустой SSD».
- **Arch уже установлен** — переходи к разделу 5. [Ошибки загрузки, nouveau и 404](DUAL-BOOT.md#если-установка-остановилась).

## 1. Выбери диск в Windows

**Авторазметка сотрёт весь выбранный диск.** Если оба SSD свободны, возьми 1 ТБ в слоте платы. Если на нём есть Windows, EFI или данные, выбирай полностью свободный 512 ГБ. Его хватит с запасом. Плата расширения должна поддерживать загрузку NVMe через UEFI. Не ориентируйся на номера дисков.

1. Сохрани важные файлы на отдельный носитель. В Windows нажми Win+R, введи `msinfo32`. Режим BIOS должен быть UEFI. Для Legacy/CSM остановись до разметки, этот сценарий рассчитан на UEFI.
2. Открой PowerShell от администратора и выполни

```powershell
Get-Disk | Format-Table Number,FriendlyName,SerialNumber,PartitionStyle,IsBoot,IsSystem,Size
Get-Partition | Format-Table DiskNumber,PartitionNumber,DriveLetter,Type,Size
manage-bde -status C:
```

3. Сфотографируй результат. Запиши модель и серийный номер целевого SSD. В `diskmgmt.msc` проверь расположение C: и EFI. Для авторазметки исключи все диски с IsBoot=True, IsSystem=True, разделами EFI/System, Recovery или нужными файлами. Для общего SSD разрешена только ручная разметка свободного промежутка.
4. При BitLocker или шифровании устройства [сохрани ключ восстановления](https://aka.ms/myrecoverykey) вне ПК и проверь идентификатор. Перед изменением UEFI приостанови защиту BitLocker через панель управления. Не очищай TPM и ключи Secure Boot. После проверки загрузки Windows возобнови защиту и проверь статус. [Пояснения Microsoft](https://support.microsoft.com/en-us/servicing/os/secure-boot/2026/03/secure-boot-troubleshooting-guide).
5. Отключи быстрый запуск Windows через электропитание → действия кнопок питания → изменение недоступных параметров → снять «Включить быстрый запуск». Для установки приготовь монитор, клавиатуру и пароль домашнего Wi-Fi. Монитор подключи к RTX 3060, у 12400F нет встроенной графики.

При установке рядом с Windows подготовь нераспределённое место [по инструкции для общего SSD](DUAL-BOOT.md) до загрузки с флешки.

## 2. Загрузка с флешки

1. Скачай [официальный ISO Arch Linux](https://archlinux.org/download/) и [Rufus](https://rufus.ie/). Сверь SHA256 ISO с опубликованным на странице загрузки командой `Get-FileHash ПУТЬ_К_ISO -Algorithm SHA256`.
2. В Rufus выбери ненужную флешку от 4 ГБ, ISO Arch, «Старт», режим DD, если спросят. Флешка будет стёрта.
3. Выключи ПК полностью. Самый надёжный способ исключить чужой диск — при отключённом питании временно отсоединить остальные накопители при установке на отдельный SSD, если умеешь это делать. Запиши порядок загрузки UEFI.
4. Зайди в UEFI через Del/F2. Для стандартного ISO отключи Secure Boot, оставь UEFI, не меняй режим контроллера дисков. Это снижает защиту загрузки и может повлиять на игры с античитом. Возврат Secure Boot потребует настройки подписей Arch. В Boot Menu (часто F8/F11/F12) выбери UEFI USB → Arch Linux install medium. Дождись приглашения root.

## 3. Интернет и повторная проверка диска

Вводи команды по одной. В примере замени wlan0 на имя из device list, а My WiFi на свою сеть. При вводе пароля символов может быть не видно.

```sh
test -d /sys/firmware/efi && echo UEFI
lsblk -o NAME,SIZE,MODEL,SERIAL,FSTYPE,LABEL,MOUNTPOINTS
rfkill unblock wifi
iwctl
```

Если UEFI не напечатано, перезагрузись в правильном режиме. Внутри iwctl выполни

```text
device list
station wlan0 scan
station wlan0 get-networks
station wlan0 connect "My WiFi"
exit
```

Если адаптер не виден, попробуй USB-модем телефона и выясни модель через `lspci -k` или `lsusb`. Для постоянной работы потребуется действующее сетевое подключение.

```sh
curl -I https://archlinux.org
timedatectl set-ntp true
lsblk -o NAME,SIZE,MODEL,SERIAL,FSTYPE,PARTTYPE
archinstall
```

1 ТБ обычно отображается как 931,5 GiB, 512 ГБ как 476,9 GiB. Сверь серийник с фотографией. Если есть сомнение, остановись. Linux может назвать любой диск nvme0n1.

## 4. Archinstall по пунктам

Ориентир — [меню версии 4.5](https://github.com/archlinux/archinstall/blob/4.5/archinstall/lib/global_menu.py). Стрелки перемещают курсор, Enter открывает и подтверждает, Space отмечает пункты при множественном выборе. Для возврата используй Back или подсказку внизу экрана.

| Настройка | Пустой SSD | Общий SSD |
|---|---|---|
| Disk configuration → Partitioning | Use a best-effort default partition layout только на проверенном пустом SSD | [Manual partitioning](DUAL-BOOT.md), только в нераспределённой области |
| Разделы | ext4, separate /home → No, проверь EFI /boot и корень / | В примере новый FAT32 /boot 2 ГиБ и ext4 / на остатке. Учитывай ограничения двух EFI |
| Disk encryption | Выключено для автоматического старта | По желанию LUKS только для нового /, после перезагрузки потребуется пароль |
| Bootloader | systemd-boot, UKI выключен | GRUB, UKI выключен, [нюансы MSI и --removable](DUAL-BOOT.md#msi-и-grub) |

### Общие настройки

| Пункт | Что выбрать |
|---|---|
| Archinstall language | English, чтобы совпали названия |
| Locales | Keyboard us, en_US.UTF-8, UTF-8 |
| Mirrors and repositories | Ближайшие работающие зеркала, стандартные репозитории |
| Swap | zram включить |
| Kernels | Только linux |
| Additional firmware | Стандартные настройки, оставь linux-firmware |
| Hostname | ai |
| Authentication | User account → Add user → octavich → длинный уникальный пароль → superuser/sudo Yes → сохранить. Root password можно оставить пустым для заблокированного root |
| Profile → Type | Minimal. Не выбирай Desktop, Xorg или графические драйверы |
| Applications | Оставь по умолчанию, звук не нужен |
| Network configuration | **Use Network Manager (default backend)**. Не выбирай Copy ISO или standalone iwd |
| Pacman | По умолчанию |
| Additional packages | `sudo curl intel-ucode linux-firmware nano` |
| Timezone | Europe/Moscow |
| Automatic time sync (NTP) | Yes |

Выбери Install. **До последнего подтверждения** проверь список операций форматирования. На отдельном SSD форматировать можно только выбранный пустой диск. На общем SSD проверь, что форматирование касается только двух новых разделов в выделенной области. Любое удаление или форматирование существующих разделов Windows — повод отменить установку. После успеха выбери Exit и выполни `poweroff`, либо выключи через меню. Извлеки USB, подключи обратно снятые диски при обесточенном ПК.

Для GRUB на общем SSD следуй [инструкции MSI](DUAL-BOOT.md#msi-и-grub). Для systemd-boot на отдельном SSD поставь Linux Boot Manager первым в UEFI. Windows запускай через разовое Boot Menu → Windows Boot Manager. Отдельные EFI позволяют загружаться независимо, Windows может отсутствовать в меню systemd-boot. Если запись Windows пропала, проверь подключение диска и UEFI Boot Menu. Не форматируй EFI. Проверь Windows и BitLocker, затем загрузи Arch.

## 5. Первый вход в Arch

Войди как octavich. Подключись к основной домашней сети, где находится Mac. Изоляция клиентов гостевой сети должна быть выключена.

```sh
sudo nmcli radio wifi on
nmcli device wifi list
sudo nmcli --ask device wifi connect "My WiFi"
nmcli connection show --active
curl -I https://github.com
```

Пароль запрашивается отдельно. NetworkManager обычно сохраняет подключение. При необходимости включи `sudo nmcli connection modify "My WiFi" connection.autoconnect yes`, подставив имя профиля из списка.

**Одна команда установки** на уже установленной системе, не с флешки

```sh
d=$(mktemp -d) && curl -fL --retry 3 https://raw.githubusercontent.com/octavich/ai-server/main/install.sh -o "$d/install.sh" && sudo bash "$d/install.sh" && sudo reboot
```

Если при ручном вводе получаешь 404, проверь имя файла — `install.sh`, включая n. Можно выполнить по одной строке в пустой папке, переходя к следующей только после успеха предыдущей.

```sh
curl -fLO https://raw.githubusercontent.com/octavich/ai-server/main/install.sh
sudo bash install.sh
sudo reboot
```

Если доступ к репозиторию ограничен, открой его на Mac под своей учётной записью и скачай ZIP через Code → Download ZIP. Распакуй архив, скопируй install.sh на отдельную флешку FAT32. В Arch найди раздел флешки через `lsblk -f`, подставь его путь вместо /dev/sdX1 и выполни

```sh
sudo mkdir -p /mnt/ai-usb
sudo mount -o ro /dev/sdX1 /mnt/ai-usb
sudo bash /mnt/ai-usb/install.sh && sudo umount /mnt/ai-usb && sudo reboot
```

Для раздела 6 возьми mac.sh из того же архива вместо загрузки через curl. Интернет на Arch всё равно потребуется для пакетов, движка и весов.

Команда из одной строки запускает [скрипт](install.sh) с правами root, выполняет полное обновление Arch и перезагружает ПК при успехе. Скрипт предназначен для свежей системы. Он устанавливает nvidia-open, nvidia-utils, SSH, Avahi и движок с проверкой SHA256, задаёт имя ai, ограничивает SSH указанным пользователем из частных IPv4-сетей, отключает гибернацию и автоматический сон при простое. Ручной suspend остаётся доступен. Разметку и загрузчик скрипт не меняет.

Если включён LUKS с паролем, сначала разблокируй диск на ПК. После загрузки Arch скачивание идёт автоматически, вход не требуется. Для наблюдения войди и выполни

```sh
ai logs
```

Жди **API test OK**. Ctrl+C закрывает просмотр журнала. Узнай адрес и отпечаток SSH на ПК

```sh
ip -4 -br address
ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub
ai test
```

## 6. Подключение MacBook

Скачай [mac.sh](mac.sh) и установи туннель в Терминале Mac без sudo

```sh
mkdir -p ~/Documents/ai-server
cd ~/Documents/ai-server
curl -fL https://raw.githubusercontent.com/octavich/ai-server/main/mac.sh -o mac.sh
bash mac.sh install octavich@ai.local
```

Сверь SHA256 отпечатка с экраном ПК перед вводом yes. Введи пароль пользователя Arch при подключении и при запросе sudo. Если ai.local не находится, замени его на IPv4 ПК и закрепи адрес в DHCP роутера. Скрипт создаёт отдельный ключ SSH только для туннеля, пользовательский LaunchAgent с переподключением и выводит секрет API. Сохрани его в связке ключей. Повторный просмотр — `ssh -4 -t octavich@ai.local '/usr/local/bin/ai key'`. Администрирование по паролю остаётся доступно в частной сети. Не пробрасывай порты на роутере.

| В клиенте на Mac | Значение |
|---|---|
| Provider | OpenAI Compatible |
| Base URL | `http://127.0.0.1:8080/v1` |
| API key | Вывод ai key |
| Model | `qwen4-35b-a3b` |

Проверка на Mac в стандартном zsh, ключ не попадёт в историю команд

```zsh
read -rs 'AI_KEY?API key: '; echo
printf 'Authorization: Bearer %s\n' "$AI_KEY" | curl -fsS -H @- -H 'Content-Type: application/json' http://127.0.0.1:8080/v1/chat/completions -d '{"model":"qwen4-35b-a3b","messages":[{"role":"user","content":"Сколько будет 6 на 7?"}],"max_tokens":128}'
unset AI_KEY
```

Отключение автотуннеля — `bash ~/Documents/ai-server/mac.sh remove`. Для отзыва ключа удали строку с комментарием ai-tunnel из ~/.ssh/authorized_keys на ПК. При занятом порте проверь `lsof -nP -iTCP:8080 -sTCP:LISTEN`. Журнал — `tail ~/Library/Logs/ai-tunnel.log`.

## 7. Включение с Mac

[WoWLAN](https://wireless.docs.kernel.org/en/latest/en/users/documentation/wowlan.html) зависит от адаптера, драйвера, питания и роутера. Сначала проверяй **сон**, пока находишься рядом. Не рассчитывай на включение полностью выключенного ПК через Wi-Fi.

1. На Arch выполни `nmcli device`, найди подключённый интерфейс wifi. Подставь его вместо wlp3s0 в `ai wake wlp3s0`. При отсутствии поддержки magic packet команда остановится. Если поддержка есть, перезагрузи ПК, проверь `ip addr show wlp3s0`, запиши текущий адрес link/ether и IPv4 brd.
2. На ПК выполни `sudo systemctl suspend`. Подожди полминуты.
3. На Mac в той же сети подставь свои значения вместо примеров

```sh
bash ~/Documents/ai-server/mac.sh wake AA:BB:CC:DD:EE:FF 192.168.1.255
```

4. Подожди восстановления туннеля и проверь `ssh -4 octavich@ai.local '/usr/local/bin/ai status'`. Если не проснулся, кратко нажми кнопку питания. Если после сна CUDA выдаёт ошибку, выполни `ai restart` или перезагрузи ПК. Для постоянной доступности можно просто оставлять Arch включённым.
5. Для запуска после выключения лучше Ethernet до роутера. Mac может оставаться на Wi-Fi. В UEFI включи Wake on LAN / Power On by PCI-E и отключи ErP, если он обесточивает сетевую карту. Подключи кабель, выполни `ai wake enp3s0` с реальным именем, используй MAC и brd проводного интерфейса. Проверь сначала сон, затем выключение из Arch. Поддержка S5 зависит от платы и сетевой карты. Загрузка пойдёт по умолчанию UEFI.

## 8. Управление и восстановление

Вход с Mac — `ssh -4 octavich@ai.local`. Внутри сеанса

| Команда | Действие |
|---|---|
| ai status, ai logs | Состояние и журнал |
| ai stats, ai models | Память, температура GPU, список моделей |
| ai start, ai stop, ai restart | Управление службой до следующей загрузки |
| ai doctor, ai test, ai benchmark | Сеть, драйвер и готовность, запрос, замер до 128 токенов |
| ai repair | Перепроверить и докачать веса через Hugging Face, повторить тест |
| ai update | Поставить последний стабильный движок с GitHub, проверить хеш релиза и перезапустить. Новая версия может менять параметры |
| ai update 0.10.0 | Вернуться на исходную версию движка |
| sudo pacman -Syu | Обновить Arch. После обновления ядра или NVIDIA перезагрузи ПК |

При сбое загрузки проверь `nmcli device`, `df -h /var/lib`, `sudo journalctl -u ai-server -b -n 80`. После нескольких ошибок подряд служба останавливается. После восстановления сети выполни `ai repair`. Для проблем NVIDIA проверь `nvidia-smi`, `uname -r`, `pacman -Q linux nvidia-open nvidia-utils`. Если экран пустой, проверь SSH и вход через Ctrl+Alt+F3. Отключай монитор только после проверки холодного старта, Wi-Fi, SSH и ответа с Mac.

[Archinstall](https://man.archlinux.org/man/archinstall.1) · [Настройки NetworkManager](https://www.networkmanager.dev/docs/api/latest/nm-settings-nmcli.html) · [Исходники CLI Betelgeuse](https://github.com/Betelgeuse-AI/Betelgeuse/blob/v0.10.0/tools/ux/betelgeuse.py)
