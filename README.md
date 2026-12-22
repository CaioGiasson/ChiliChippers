<p align="center"><img src="logos/logo-4-pimenta-chip-v2.svg" width="140" alt="ChiliChippers logo: a chili pepper with chip pins"></p>

<h1 align="center">ChiliChippers</h1>

<p align="center"><b>English</b> · <a href="README.pt-BR.md">Português</a></p>

<p align="center"><b>Chill your chips.</b><br>A hardware monitor for Windows that lives in the system tray, keeps its history in a fixed-size file and warns you when something runs hot.</p>

<p align="center">
  <img alt="Version 0.1.2" src="https://img.shields.io/badge/version-0.1.2-c0392b">
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4">
  <img alt="Built with Rust" src="https://img.shields.io/badge/Rust-pure%20Win32-b7410e">
  <img alt="650 KB executable" src="https://img.shields.io/badge/executable-650%20KB-2e7d32">
  <a href="https://github.com/CaioGiasson/ChiliChippers/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/CaioGiasson/ChiliChippers/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <img alt="MIT license" src="https://img.shields.io/badge/license-MIT-555">
</p>

## Download

A single file. There is no installer: download it, double-click it and it is already measuring.

<!-- Keep only the 10 most recent versions here, newest at the top. Older ones remain on the Releases page and in CHANGELOG.md. -->

| Version | Released | Download | Checksum |
|---|---|---|---|
| **0.1.2** | 2026-12-18 | [chilichippers.exe](https://github.com/CaioGiasson/ChiliChippers/releases/download/v0.1.2/chilichippers.exe) (654 KB) | [SHA256SUMS.txt](https://github.com/CaioGiasson/ChiliChippers/releases/download/v0.1.2/SHA256SUMS.txt) |
| 0.1.1 | 2026-12-18 | [chilichippers.exe](https://github.com/CaioGiasson/ChiliChippers/releases/download/v0.1.1/chilichippers.exe) (650 KB) | [SHA256SUMS.txt](https://github.com/CaioGiasson/ChiliChippers/releases/download/v0.1.1/SHA256SUMS.txt) |
| 0.1.0 | 2026-12-17 | [chilichippers.exe](https://github.com/CaioGiasson/ChiliChippers/releases/download/v0.1.0/chilichippers.exe) (650 KB) | [SHA256SUMS.txt](https://github.com/CaioGiasson/ChiliChippers/releases/download/v0.1.0/SHA256SUMS.txt) |

Every version is on the [Releases page](https://github.com/CaioGiasson/ChiliChippers/releases). What changed in each one is in [CHANGELOG.md](CHANGELOG.md) (the changelog and LOG_FORMAT.md are in Portuguese). Versions follow [semantic versioning](#versioning).

On the first run, Windows may show the blue "Windows protected your PC" screen. This happens with any program that lacks a paid digital signature. Click **More info** and then **Run anyway**. If you would rather not trust the prebuilt binary, [build your own copy](#building-your-own-copy): all of the code is here.

### How to verify the downloaded file

No published executable is built on a personal computer: each version is built by GitHub Actions from the version tag, by the workflow in [.github/workflows/release.yml](.github/workflows/release.yml), and published together with a provenance attestation.

To check that the file has not been altered, compare the output of this command with the contents of that version's `SHA256SUMS.txt`:

```powershell
Get-FileHash .\chilichippers.exe -Algorithm SHA256
```

To check that it really was built by GitHub from this repository, use the [GitHub CLI](https://cli.github.com):

```powershell
gh attestation verify .\chilichippers.exe --repo CaioGiasson/ChiliChippers
```

### Why there is no digital signature yet, and the plan

The executable is not signed with a code signing certificate. That is why SmartScreen warns on the first run, and why the administrator prompt, which only appears if you turn on the CPU temperature sensor, says "Unknown publisher".

What you have instead today is the checksum and the provenance attestation above. They prove more than a signature does about *where the file came from* (this repository, this tag, built by GitHub and not on someone's computer), but Windows does not look at them, so the warnings stay.

The options, as checked in December 2026:

| Option | Cost | What it takes | Status |
|---|---|---|---|
| [SignPath Foundation](https://signpath.org/terms) | Free for open source projects | A published code signing policy, builds made by the CI, two-factor authentication for the maintainers and approval of each signing request. The certificate names SignPath Foundation as the publisher. | First choice. Not applied for yet. |
| [Azure Artifact Signing](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options) (formerly Trusted Signing) | About US$10 a month | Identity validation by Microsoft. For individual developers it is only open in the USA and Canada. | Only if that restriction is lifted. |
| An OV certificate from a certificate authority | About US$150 to 300 a year | Identity validation and a key kept in a hardware token or a cloud HSM. | Fallback. |

The plan, tracked in [issue #5](https://github.com/CaioGiasson/ChiliChippers/issues/5):

1. Publish the project's code signing policy and apply to SignPath Foundation.
2. Sign in [release.yml](.github/workflows/release.yml), between the build and the attestation, so that the attestation covers the signed file.
3. Say in this README and in the changelog from which version on the executables are signed. From then on, `Get-AuthenticodeSignature .\chilichippers.exe` answers `Valid`.

A signature will not make the SmartScreen warning disappear on day one: reputation is built per publisher, over weeks of downloads. What changes immediately is that the publisher gets a name and that the reputation carries over from one version to the next, instead of starting from zero with every new file.

## Next steps
What is planned. Each item has a public [issue](https://github.com/CaioGiasson/ChiliChippers/issues), where the progress and the discussion happen:

- **macOS version** ([#11](https://github.com/CaioGiasson/ChiliChippers/issues/11))
- **Linux version** ([#12](https://github.com/CaioGiasson/ChiliChippers/issues/12))
- **Signed executable** ([#5](https://github.com/CaioGiasson/ChiliChippers/issues/5))
- **Windows 11 tested, with the result recorded** ([#6](https://github.com/CaioGiasson/ChiliChippers/issues/6))
- **CPU temperature on AMD processors** ([#7](https://github.com/CaioGiasson/ChiliChippers/issues/7))
- **Sensors validated on AMD and Intel graphics and on laptops** ([#8](https://github.com/CaioGiasson/ChiliChippers/issues/8))
- **History chart inside the program** ([#9](https://github.com/CaioGiasson/ChiliChippers/issues/9))
- **More alert rules** ([#10](https://github.com/CaioGiasson/ChiliChippers/issues/10))

For macOS and Linux, part of the groundwork is already done. The history format, the alerts and the configuration do not depend on Windows (`crates/cc-logfmt` and `crates/cc-core`), and sensor reading is isolated in `crates/cc-platform`. What remains is to rewrite, for each system, that sensor reading and the interface (tray, settings window, peek overlay and alert notice), which today calls the Windows API directly, in `crates/chilichippers`.

## At a glance

| | |
|---|---|
| **Light** | About 9 MB of memory and 0.03% of one CPU core with the default settings. |
| **No installation** | A 650 KB `.exe`, with no installer and no administrator prompt. |
| **History that does not grow** | The file is created at the size you chose; when it fills up, the oldest data gives way to the newest. |
| **Auditable** | MIT license, three dependencies, a documented file format, no data sent anywhere. |

<p align="center">
  <img src="docs/img/demo.gif" width="600" alt="Animated walkthrough: the settings window on the first run, the Sensors tab, an alert being set up, the alert notice, the Peek tab and the peek overlay">
</p>

<p align="center"><sub>Six screens captured from the running program, 3 seconds each: first run, sensors, setting up an alert, the alert firing, the peek settings and the peek overlay.</sub></p>

<p align="center">
  <img src="docs/img/sensores.png" width="520" alt="Settings window, Sensors tab: one row per sensor, with read interval, save interval, summary and the peek option">
</p>

<p align="center">
  <img src="docs/img/espiadinha.png" alt="Peek overlay: a black panel in a terminal font showing CPU, GPU memory, GPU temperature, GPU usage and RAM">
  &nbsp;&nbsp;&nbsp;
  <img src="docs/img/alerta.png" alt="Alert notice: a red panel near the tray listing the active alerts">
</p>

<p align="center"><sub>Left, the peek overlay. Right, the alert notice. The interface is available in Portuguese and in English.</sub></p>

## What it does

| Feature | How it works |
|---|---|
| **Rolling history** | Saves the measurements to a file with a maximum size that you choose (100 MB by default). When it fills up, the oldest values give way to the new ones. The window shows how many days fit with the sensors you have turned on. |
| **Two rates per sensor** | "Read every" is how often the value is measured. "Save every" is how often it goes into the history, summarized as an average, minimum or maximum. Example: reading every 5 s and saving every 60 s with the average takes 12 measurements per minute and saves one, the average of the 12. |
| **Alerts** | You choose the sensor, the value that triggers the alert and the value that clears it. When it fires, a sound plays once and a notice appears near the tray, without taking keyboard focus away from what you are doing. |
| **Peek** | A keyboard shortcut shows a black panel with the current values; the same shortcut hides it. You choose which sensors appear, the screen corner, the monitor and the font size. |
| **Export** | CSV (opens in Excel) or a copy of the binary file, whose format is documented in [LOG_FORMAT.md](LOG_FORMAT.md), along with a ready-made prompt for asking an AI to analyze the history. |

### Sensors

| Sensor | On by default |
|---|---|
| Battery charge | no |
| CPU frequency | no |
| CPU temperature (needs the PawnIO driver, [see below](#cpu-temperature)) | no |
| CPU usage (each core) | no |
| CPU usage (total) | yes |
| Disk read and write (each drive) | no |
| Disk space used (each drive) | yes |
| GPU memory in use | no |
| GPU temperature | yes |
| GPU usage | no |
| Memory - Committed (RAM plus page file promised to programs) | yes |
| Memory - Used (physical RAM) | yes |
| Network upload and download | no |

The GPU numbers come from Windows itself (the same ones Task Manager shows), so they work for NVIDIA, AMD and Intel without installing anything from the vendor.

## How to use it

1. Download `chilichippers.exe` from the [table above](#download) and keep it in a folder of your own, for example `Documents\ChiliChippers`.
2. Double-click it. The settings window opens and the program is already recording with the defaults.
3. If you want it to start along with Windows, check the option at the top of the **General** tab and click **Apply**.
4. Close the window. The program keeps running in the tray: look for the chili pepper icon near the clock (it may be behind the small **^** arrow).

### Day to day

- **Running the program** opens the settings window. When Windows starts it at login, it goes straight to the tray.
- **Double-clicking** the tray icon also opens the settings.
- **Right-clicking** the icon: Settings..., Peek at current values, Export history (CSV)..., Exit.
- Nothing changes until you click **Apply**.

### Setting up an alert

On the **Alerts** tab, each row is one alert:

1. Choose the sensor.
2. Choose "goes above" or "drops below".
3. In **Alert at**, the value that triggers it. In **Clear at**, the value that ends the alert.
4. In **Readings**, how many measurements in a row beyond the limit are required (3 by default), so that a single spike does not raise an alert.

Set **Clear at** a little below **Alert at** (or a little above it, for "drops below" alerts). Example: alert when the GPU temperature goes above 90, clear when it falls below 80. With both values equal, a temperature hovering between 89 and 91 would fire the alert again and again.

Values use the unit shown on the row: %, °C, MHz, MiB (memory), MiB/s (disk) or B/s (network, in bytes per second).

### Setting up the peek overlay

On the **Peek** tab, click the shortcut field and press the combination you want (for example Ctrl+Alt+P). Choose the corner, monitor and font size, and use **Test** to see the result right away. The sensors that appear are the ones checked in the **Peek** column of the **Sensors** tab.

Rows come in alphabetical order. To change it, hold a row of the peek overlay itself with the mouse and drag it up or down: the order is saved. A click without dragging closes the overlay, and the **Alphabetical order** button on the tab undoes the chosen order.

### CPU temperature

This is the only sensor that does not work on its own. Windows only gives the processor temperature to a driver installed in the system kernel, and ChiliChippers has no driver of its own (that requires a company and a paid certificate). It uses [PawnIO](https://pawnio.eu), an open source driver maintained by someone else, the same one used by LibreHardwareMonitor and FanControl.

That is why the sensor ships turned off. When you check it and click **Apply**:

1. A notice explains what changes. If you answer **No**, nothing is altered.
2. If PawnIO is not installed yet, the program asks how to install it: **Yes** makes ChiliChippers download the official installer (version 2.2.0, from the author's GitHub), check the file and open it; **No** opens pawnio.eu so you can install it yourself. After installing, click **Apply** again.
3. The program asks to restart as administrator.

What you need to know before accepting:

- The driver runs in the Windows kernel and is installed with administrator permission.
- With the sensor on, ChiliChippers runs as administrator and Windows asks for confirmation when it starts. With "Start with Windows" checked, it uses a scheduled task to start without asking at every login.
- Once installed, the driver can be used by any program running as administrator, including to change processor power limits. ChiliChippers only reads three temperature registers.
- Games with anti-cheat have blocked PawnIO: in 2025 FACEIT said the driver's certificate also signed cheat software. The author declared the problem solved in 2026, without independent confirmation.
- Only Intel processors are read in this version.

To undo this, uncheck the sensor and click **Apply**. PawnIO is removed through "Apps & features" in Windows.

### Where the data lives

By default in `%APPDATA%\ChiliChippers` (paste that into the File Explorer address bar):

- `chilichippers.toml`: the settings, as text.
- `history.cclog`: the history.

On the **General** tab you can switch to a folder of your own or to portable mode, in which both files sit next to the `.exe` (useful on a USB drive).

### Exporting the history

On the **General** tab, choose the CSV period in the two date fields and click **Export history as CSV**. The suggested period is the last week. Each date has a checkbox: unchecked, that end stays open (both unchecked export everything). Days follow the computer's clock and are included whole, from the first to the last. The status line shows how many records were written. The copy of the binary file is always the whole history.

### Exporting from the command line

```powershell
.\chilichippers.exe --export-csv history.csv
```

```powershell
.\chilichippers.exe --export-csv december.csv --from 2026-12-01 --to 2026-12-31
```

`--from` and `--to` are optional and take a `YYYY-MM-DD` date, in the computer's local time; without them, the whole history is exported. It works whether the program is running or not. The exit code is 0 when the file was written and 1 when the history could not be read, the destination could not be created or the period is invalid.

### When the history cannot be written

The history is the reason the program exists, so a write failure never stops the measuring, and it is never silent. While something is wrong, the tooltip of the tray icon (hover the mouse over the chili pepper) reads **"ChiliChippers: cannot write the history log"** instead of the slogan.

| Situation | What happens | What is lost | When it recovers |
|---|---|---|---|
| The file cannot be opened or created at startup (held by another program, no permission, folder missing) | The program runs without a history. Alerts and the peek overlay keep working. | Everything measured while it lasts. The existing file is not touched. | The next time the program starts, or when you click **Apply**. |
| The file exists but is not a readable history (damaged header, or made by an incompatible version) | It is kept under the name `history.bad-<number>` and a new, empty history is created. | Nothing is deleted: the old file stays in the folder. | Immediately. |
| A write fails while running (a removed USB drive in portable mode, for example) | That save is skipped and the tray tooltip shows the warning. | The values of that save only. | By itself: every following save tries again, and the tooltip goes back to normal when one succeeds. |
| The disk is full | Nothing: the file is created at its full size up front and never grows. A full disk only prevents creating the file (the first row) or resizing it, and then **Apply** answers "Could not save". | Nothing that was already recorded. | After freeing space, click **Apply** again. |
| Power loss or a forced shutdown | Saved values are handed to Windows right away and forced to the disk every 5 minutes (`flush_interval_s` in `chilichippers.toml`). | Up to those last minutes, plus at most one half-written record, which is discarded on reading. | On the next start. |

To investigate afterwards, export the CSV and look at the `event` rows: every run begins with `start` and ends with `clean_stop`, so a `start` that does not follow a `clean_stop` marks a run that was cut short, and `gap` marks a stretch with no readings: the computer was suspended, or the clock was moved forward by more than 5 seconds, which the program cannot tell apart from a suspension.

## Technical decisions

The choices that shaped the program, each with its reason and, where there is one, the price paid for it. The full record of requirements and of the alternatives considered is in [docs/refinement](docs/refinement) (in Portuguese).

- **Direct Win32, no UI framework.** The tray, the tabbed window, the global shortcut and the overlay panels are calls to the Windows API. That is what keeps the executable at 650 KB and memory at 9 MB. The price: every control is positioned by hand, and the interface will have to be rewritten for another operating system.
- **A custom history format, binary and circular.** 16-byte records in a fixed-size file, each with a CRC. A power loss in the middle of a write damages at most one record, which the reader discards. There is no "current position" pointer to corrupt: the order comes from a counter in each record. A database or an ever-growing text log would have been less work, but neither gives a file with a hard size limit that survives a power cut with no repair step. The price: the format needs its own documentation and its own reader ([LOG_FORMAT.md](LOG_FORMAT.md)), and the whole size is reserved on disk from the first run.
- **GPU without a vendor library.** Temperature, usage and memory come from the Windows graphics kernel (D3DKMT), the same path Task Manager uses. One code path for NVIDIA, AMD and Intel, without administrator rights.
- **Cost measured, not estimated.** Each sensor had its cost measured in isolation in the final executable. Two optimizations came out of that: the GPU only queries the engines that have already done work, and the network only queries the physical interfaces instead of scanning the whole table (from 1.7 ms to 0.08 ms per reading).
- **Alerts with hysteresis and a sustain count.** One value to trigger, another to clear and a minimum number of readings in a row, so that a single spike or a value hovering at the limit does not turn into a queue of notices.
- **A core that does not know the operating system.** The file format (`cc-logfmt`) and the summarizing of readings, the alerts and the configuration (`cc-core`) do not know Windows exists. Everything that reads sensors is in a single crate, which would be swapped out for Linux or macOS. It is also what lets most of the automated tests exercise the logic alone, with no window and no sensor.
- **Readings scheduled on a monotonic clock.** The next reading is scheduled on a clock that never goes backwards; the wall clock is only used to stamp what gets saved. A daylight-saving change, a time zone change or a clock sync therefore neither skips nor repeats a reading. Comparing the two clocks at each wake-up is also how the program notices that the computer was suspended (it records a `gap` and does not average readings from before and after) or that the clock was changed: a small step, or any step backwards, is recorded as `clock_jump`; a step forward of more than 5 seconds looks the same as a suspension and is recorded as `gap`.
- **Third-party driver only with consent.** The only sensor that depends on a kernel driver ships turned off, explains the risks before it is turned on, downloads the installer into a folder created for that download, checks its SHA-256 and keeps the file locked from that check until Windows starts it, so that another program cannot swap it in between.
- **Every `unsafe` block justified.** Calling the Windows API requires `unsafe`; each block has a `SAFETY` comment stating the condition that makes it correct, and clippy rejects a block without one.
- **Automated checks and releases.** Every change goes through clippy, the tests and the integration script on GitHub Actions, and every version is built there, with a provenance attestation.
- **Tested at three levels.** 87 automated tests in the code: 86 run with `cargo test`, and one, which downloads a file from the internet, only runs on request. Nine of the 86 feed the history reader and the settings reader with damaged files and out-of-range values produced by a fixed-seed generator. On top of that, [a script drives the real executable](tests/windows/README.md) through 16 scenarios and 72 checks, from the first run to a history file that cannot be opened.

### How the code is organized

| Folder | Contents |
|---|---|
| `crates/cc-logfmt` | The history file format. Depends on nothing. |
| `crates/cc-core` | Sensors, summarizing of readings, alerts, configuration, export. Does not depend on Windows. |
| `crates/cc-platform` | Everything that talks to Windows to read sensors. |
| `crates/chilichippers` | The program: tray, settings window, alert notice, peek overlay. |
| `third_party/pawnio` | The PawnIO module embedded in the executable, with its origin, license and SHA-256. |
| `tests/windows` | The integration script that drives the real executable, the resource measurement script and the manual test procedures. |
| `.github/workflows` | The automated checks (clippy, tests, build, integration script) and the publishing of versions. |
| `docs/refinement` | The product refinement: requirements, technical decisions and delivery plan. |
| `assets`, `logos` | The icon, the logo and the brand rules. |

External dependencies: `windows-sys` (the declarations of the Windows functions, maintained by Microsoft), `serde` and `toml` (reading the configuration file).

ChiliChippers does not send anything anywhere. The only network access is downloading the PawnIO installer, and only when you ask for it after the CPU temperature notice; the code is in [crates/chilichippers/src/driver.rs](crates/chilichippers/src/driver.rs).

### Measured cost

Measured on 2026-12-18 by [tests/windows/benchmark.ps1](tests/windows/benchmark.ps1), on a Xeon E5-2690 v3 (24 logical processors) running Windows 10 22H2. The program sits in the tray for 15 seconds and is then measured for 60 seconds:

| Configuration | CPU (of one core) | Working set | Private memory |
|---|---|---|---|
| Default (5 sensors, read every 5 s) | 0.03% | 9.3 MB | 1.9 MB |
| All 14 sensors that need no driver, read every 5 s | 0.10% | 9.4 MB | 2.2 MB |

The CPU figure is the processor time the process used divided by the duration, so it is a share of one core, not of the whole machine. The working set is what the process occupies in RAM, including Windows libraries it shares with other programs; private memory is what belongs to this process alone.

To repeat the measurement on your machine (it prints the processor and the Windows version next to the numbers, and never touches your settings or what starts with Windows):

```powershell
powershell -ExecutionPolicy Bypass -File tests\windows\benchmark.ps1
```
## Building your own copy

You do not need to know how to program. It takes three installs and one command. Set aside about 20 minutes, most of it waiting for downloads.

**1. Open PowerShell.** Press the Windows key, type `powershell` and press Enter.

**2. Install Microsoft's build tools** (they are free; the download is a few GB):

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive"
```

**3. Install Rust**, the language the program is written in:

```powershell
winget install Rustlang.Rustup
```

**4. Close PowerShell and open it again**, so that it picks up what was installed.

**5. Download the code.** On this page, click the green **Code** button and then **Download ZIP**. Extract the file and go into the folder, replacing the path with the place where you extracted it:

```powershell
cd C:\path\to\ChiliChippers
```

**6. Build:**

```powershell
cargo build --release
```

The first time, Rust downloads a few small libraries and the build takes about a minute. When it finishes, a line starting with `Finished` appears.

**7. The program is at `target\release\chilichippers.exe`.** Copy it wherever you like.

If something goes wrong:

- *"cargo is not recognized"*: you skipped step 4, or the Rust installation failed. Run `rustc --version` to check.
- *"linker `link.exe` not found"*: the tools from step 2 were not fully installed. Run the command from step 2 again.
- *"rc.exe not found" warning*: the program builds and works, it just has no icon in File Explorer.

To run the automated tests (86 tests, about 20 seconds after the build):

```powershell
cargo test --workspace
```

One more test checks the download-and-verify path against a real file on GitHub (84 KB). It is skipped by default so that the tests never need the internet:

```powershell
cargo test -p chilichippers -- --ignored
```

To drive the executable you have just built through the integration scenarios (about one minute; it works in a temporary folder and does not touch your settings or what starts with Windows):

```powershell
powershell -ExecutionPolicy Bypass -File tests\windows\integration.ps1
```

## Versioning

Versions follow [semantic versioning](https://semver.org/), in the form `MAJOR.MINOR.PATCH`:

- **PATCH** goes up when there are only fixes.
- **MINOR** goes up when new functionality is added without breaking what exists.
- **MAJOR** goes up when a change prevents a new version from reading the configuration or the history of an earlier one.

While the version starts with `0.`, the program is in initial development and a MINOR version may bring incompatible changes.

Each version has a Git tag (`v0.1.0`), a [Release](https://github.com/CaioGiasson/ChiliChippers/releases) with the executable built by GitHub Actions and its SHA-256, and an entry in [CHANGELOG.md](CHANGELOG.md).

### Compatibility of settings and history

Both files carry a version number of their own, separate from the program's: `schema_version` in `chilichippers.toml` and `version_major.version_minor` in the header of `history.cclog`. Both are at their first version (`1` and `1.0`), so no conversion has been needed yet and there is no conversion code. These are the rules the program follows today and the ones future versions will keep.

**Settings (`chilichippers.toml`)**

- **New options do not change the schema.** They arrive as optional keys with a default. A file written by an older version works in a newer one (missing keys get the default), and a file written by a newer version works in an older one (unknown keys are ignored). One caveat: **Apply** rewrites the file with the keys that version knows, so going back to an older version and clicking **Apply** drops the newer options.
- **A change that removes a key or changes its meaning raises `schema_version`**, and with it the MAJOR version of the program. The version that makes the change converts the file on its first start and keeps the original next to it as `chilichippers.toml.v<old number>`.
- **An older program that finds a newer `schema_version` does not guess.** It runs with the defaults, says so in the tray tooltip and leaves the file alone, exactly as it does with a file it cannot parse. The file is only replaced if you click **Apply**, and in that case the newer file is first kept next to it as `chilichippers.toml.v<number>`.

**History (`history.cclog`)**

- **`version_minor` goes up for additions an older reader can skip**: a new sensor or unit code, or a use for bytes that are reserved today. An older program keeps reading and writing the file, and shows a sensor it does not know as `unknown` in the CSV.
- **`version_major` goes up when the layout changes.** A program never writes into a file of a major version it does not know: it keeps the file as `history.bad-<number>` and starts a new history, so nothing is destroyed by installing an older or a newer version by mistake.
- **A version that raises `version_major` ships with the conversion** of the previous format, and the description of every format that was ever published stays in [LOG_FORMAT.md](LOG_FORMAT.md).
- **Resizing is not a format change.** Changing the size keeps the newest records that fit, in the same format.
- **The CSV export is the long-term copy.** Its columns are documented in [LOG_FORMAT.md](LOG_FORMAT.md); a new column is only ever added at the end.

## Known limitations

- **CPU temperature** depends on the PawnIO driver and on administrator rights ([section above](#cpu-temperature)), and only reads Intel processors ([#7](https://github.com/CaioGiasson/ChiliChippers/issues/7)). Tested on a Xeon E5-2690 v3.
- **Fan speed** is not measured.
- **GPU temperature** depends on the card's driver reporting it to Windows (drivers from 2018 onward, Windows 10 version 1803 or newer). If the card does not report it, the sensor simply does not appear.
- **CPU frequency** does not show turbo: the value stops at the nominal frequency.
- **The executable has no digital signature**, hence the SmartScreen warning on the first run. The plan is [above](#why-there-is-no-digital-signature-yet-and-the-plan).
- Tested on Windows 10 with an NVIDIA card. Windows 11, AMD and Intel cards, laptops (battery) and displays scaled above 100% use the same code paths, but have not been tested yet ([#6](https://github.com/CaioGiasson/ChiliChippers/issues/6), [#8](https://github.com/CaioGiasson/ChiliChippers/issues/8)). The machines and scenarios that were tested are recorded in [tests/windows/README.md](tests/windows/README.md).
- The window has 8 alert rows. For more than that, you have to edit `chilichippers.toml` (the extra rules are preserved; [#10](https://github.com/CaioGiasson/ChiliChippers/issues/10)).

## License

[MIT](LICENSE). The executable embeds one third-party file, the PawnIO module in `third_party/pawnio`, which has its own license (LGPL-2.1-or-later): the details are in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt), which ships with every published version. The name and the logo follow the rules in [logos/BRAND.md](logos/BRAND.md).
