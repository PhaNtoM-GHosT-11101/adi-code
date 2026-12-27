<div align="center">

# ◈ ADI Code

**Blazing-fast, low-RAM native Rust desktop IDE for LeetCode.**  
No Electron. No browser lag. Just **12 MB** of pure native speed.

[![CI](https://github.com/PhaNtoM-GHosT-11101/adi-code/actions/workflows/ci.yml/badge.svg)](https://github.com/PhaNtoM-GHosT-11101/adi-code/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)](https://www.rust-lang.org/)
[![UI](https://img.shields.io/badge/UI-egui%20%2F%20eframe%20(glow)-56d4dd)](https://github.com/emilk/egui)
[![Binary](https://img.shields.io/badge/Binary-~12%20MB-38d39f)](#-why-adi-code)
[![License: MIT](https://img.shields.io/badge/License-MIT-a371f7.svg)](LICENSE)
[![PRs Welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)](CONTRIBUTING.md)

</div>

---

## ⚡ Why ADI Code?

Solving LeetCode in a browser tab eats hundreds of megabytes of RAM and stutters on every edit. **ADI Code** connects straight to LeetCode's API using your own session cookies and gives you a native, VS Code-inspired coding experience in a single stripped binary.

| | Browser LeetCode | Electron Apps | **ADI Code** |
|---|---|---|---|
| **Binary Size** | Browser required | ~150–250 MB | **~12 MB** |
| **RAM Usage** | ~400–900 MB | ~250–500 MB | **~25–45 MB** |
| **Problem Bank** | Network-heavy pagination | Varies | **Instant local cache (3,500+)** |
| **Diagrams** | Browser-cached | Webview | **Native async image cache + zoom** |
| **Integrated Terminal** | No | Heavy | **Built-in shell + Python scratchpad** |
| **AI Mentor & Logs** | Paid add-ons / none | None | **Gemini AI answers, code review & `.md`/`.csv`/`.json` logs** |
| **Editor Readability** | Basic highlighting | Varies | **Per-variable colors, rainbow brackets, indent guides & `1.48×` spacing** |
| **Themes & Transparency** | Basic Dark/Light | Plugins | **8 themes + live opacity slider** |

---

## ✨ Features

### Code Editor (VS Code Ergonomics)
- **Semantic syntax highlighting & per-variable colors** — every variable gets a deterministic theme-harmonized color, plus distinct colors for **keywords**, **functions**, **types/classes**, **parameters**, **properties**, **operators**, **strings**, **f-string `{expr}`**, **comments**, and **numbers**
- **Interactive coding arena** — live active-variable HUD pill (`● nums ×4`), occurrence highlighting across the file, **rainbow brackets** with active matching-pair glow, **4-space vertical indent guides**, **active-line highlight bar**, generous **1.48× line spacing**, inline **color legend**, `−/+` font controls, **`Var Colors` / `Guides` toggles**, and one-click **`Tidy`** formatting
- **Smart auto-indent on `Enter`** — preserves indentation and auto-indents **+4 spaces** after `:` (Python) or `{` (brace languages)
- **Multi-line `Tab` / `Shift+Tab`** indent & dedent (cleanly consumes `Tab` — no double-tabbing or overwritten selections!) + **Smart `Backspace`** (snaps back to 4-space stops & deletes empty pairs)
- **Auto-closing pairs & selection wrapping** for `()`, `[]`, `{}`, `""`, `''` (plus overtype closing delimiters & `{|}` Enter expansion)
- **Move lines** (`Alt+Up` / `Alt+Down`), **Comment toggle** (`Ctrl+/`), **Duplicate block** (`Ctrl+D`), **Delete block** (`Ctrl+Shift+K`)
- **Command Palette (`Ctrl+Shift+P`)** — fuzzy-search every action and theme
- **Debounced auto-saved drafts** per problem & language (`~/.local/share/adi-code/drafts/`)

### LeetCode Integration
- **One-request Question Bank sync** with local caching (`~/.cache/adi-code/`) and virtualized scrolling through **3,500+ problems**
- **📅 Daily Challenge button** in the top bar — one click jumps straight into today's LeetCode Daily
- **Algorithm Snippets menu** — instant templates for Binary Search, BFS (Grid), DFS/Backtracking, Sliding Window, Union-Find, Dijkstra, Trie, and Memoized DP
- **Filters**: search `#id`/title/slug (`Ctrl+K`), Difficulty (`Easy`/`Medium`/`Hard`), Status (`Todo`/`Solved`/`Attempted`/`★ Starred`), Free-only toggle, and **Random** picker
- **Rich Problem Statements**: properly formatted `<pre>` example cards with highlighted `Input:` / `Output:` / `Explanation:`, inline `code` pills, bullet/numbered lists, and Unicode math superscripts (`10⁴`, `-2³¹`, `numsᵢ`)
- **Inline Diagrams**: downloads LeetCode tree/graph/matrix `<img>` diagrams in the background, caches them locally, scales cleanly, and opens a **click-to-zoom viewer** (`Esc` to close)
- **Run & Submit** with live polling, pass/fail per testcase, stdout, expected vs actual output, compile/runtime errors, and runtime/memory percentiles
- **Hints**, **Submissions history**, **Bookmarks (`★`)**, and **auto-saved personal Notes** per problem
- **✨ Gemini AI Solutions (On-Demand)**: dedicated **Answer** tab that generates an approach, complexity badges, step-by-step guide, edge cases, and syntax-highlighted solution code **only when you click `✨ Generate Answer`** (never wastes API quota automatically) — cached locally with one-click **Copy Code** and **Insert → Editor**
- **🔍 AI Code Check & Topic Coach**: click **Check** (or **Explain Error with AI** after a failing Run/Submit) to analyze your written code, pinpoint exact mistakes, explain why they happen, teach the underlying DSA topic/pattern, and apply a suggested fix
- **📝 Exportable Practice Log**: automatically records every Run, Submit, and AI Check (question #, code written, errors, explanations, topic notes, runtime/memory) and exports cleanly to **Markdown (`.md`)**, **CSV (`.csv`)**, or **JSON (`.json`)** right to `~/Downloads`
- **Solved breakdown & visual polish** — 3-segment stacked **Easy/Medium/Hard** progress bar, rounded `E`/`M`/`H` stat & difficulty pills, hover row highlights with a crisp left accent bar, sleek slim floating scrollbars, and built-in **Interview Stopwatch Timer**

### Integrated Terminal & Python Practice
- **`Terminal` tab (`Ctrl+\``)**: run bash commands or `python3 -c "..."` right inside ADI Code with command history (`↑`/`↓`), colored stdout/stderr, elapsed ms, and timeout protection (10s)
- **`Python Scratchpad` tab**: dedicated syntax-highlighted practice editor with side-by-side local execution (8s timeout)
- **`⚡ Local` / `F5`**: run your active Python solution locally in milliseconds without hitting LeetCode servers
- **`Pop Out ↗`**: open your system terminal (`$TERMINAL`, `foot`, `kitty`, `alacritty`, or `ghostty`) directly into a full `python3` REPL

### Personalization & Window Control
- **8 Built-in Themes**: *Omarchy Midnight*, *Tokyo Night*, *Catppuccin Mocha*, *Gruvbox Dark*, *Nord Frost*, *Dracula*, *Solarized Dark*, *Light Paper*
- **Live Window Transparency** (`65%–100%`) with transparent framebuffer clear (works great with Hyprland / Omarchy blur)
- **Every panel is resizable & toggleable**: Question Bank, Problem Statement, Editor, and Console/Terminal — plus `Reset Layout`
- **Per-Segment `Ctrl + Scroll` Zoom**: hover over *any* panel and `Ctrl + Scroll` zooms **only that panel** (`Ctrl + 0` resets it)

---

## 🚀 Quick Install

### Linux / Omarchy (binary + icon + desktop launcher)

```bash
git clone https://github.com/PhaNtoM-GHosT-11101/adi-code.git
cd adi-code
chmod +x install.sh
./install.sh
```

This builds the stripped release binary, installs it to `~/.local/bin/adi-code`, generates the icon, and adds **ADI Code** to your application launcher.

### Build from source (any platform)

```bash
cargo build --release
./target/release/adi-code
```

---

## 🔑 Connecting Your LeetCode Account

> **Privacy:** Your cookies are stored **only locally** on your machine at `~/.config/adi-code/config.json`. Never share your `LEETCODE_SESSION` cookie publicly.

1. Sign in to [leetcode.com](https://leetcode.com) in your browser.
2. Open DevTools (`F12`) → **Application** (Chrome/Brave) or **Storage** (Firefox) → **Cookies** → `https://leetcode.com`.
3. Copy the **full** values of:
   - `LEETCODE_SESSION` *(long 3-part JWT with two dots `header.payload.signature`)*
   - `csrftoken` *(32-character alphanumeric token)*
   *(Tip: or copy the full `Cookie:` header from the Network tab and use **Quick Paste** in the Connect popup.)*
4. Click **Save & Verify** — ADI Code checks your session, loads your solved stats, and syncs the question bank.

### ✨ Configuring Gemini AI Solutions

1. Open **Account** (top-right) → **Gemini AI Solutions**.
2. Paste your Google AI Studio Gemini API key *(or export `GEMINI_API_KEY` in your shell)*.
3. Choose a model (`gemini-2.5-flash` default). Generation is **strictly button-only** — Gemini is **never** called automatically when opening a problem or switching languages; it runs only when you click **`✨ Generate Answer`** or **`🔍 Check`**.
4. Generated answers are cached locally in `~/.local/share/adi-code/ai_solutions/`, and your API key is stored locally only in `~/.config/adi-code/config.json` (`0600` permissions).

---

## ⌨️ Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl + Shift + P` | Open Command Palette |
| `Ctrl + Enter` | Run testcases on LeetCode |
| `Ctrl + Shift + Enter` | Submit solution to LeetCode |
| `F5` | Run active Python editor locally |
| `Ctrl + K` | Search Question Bank |
| `Ctrl + B` | Toggle Question Bank |
| `Ctrl + \`` | Open Integrated Terminal |
| `Ctrl + S` | Save draft & notes immediately |
| `Tab` / `Shift + Tab` | Indent / dedent line(s) by 4 spaces |
| `Ctrl + /` | Toggle line comment (`# ` / `// `) |
| `Ctrl + D` | Duplicate current line |
| `Ctrl + Shift + K` | Delete current line |
| `Enter` | Smart auto-indent (`+4` after `:` or `{`) |
| `Backspace` | Smart dedent (4 spaces) |
| `Ctrl + Scroll` | Zoom **only** the hovered panel |
| `Ctrl + 0` | Reset hovered panel zoom |
| `Esc` | Close palette / zoom / modal |

---

## 🎨 Themes

Switch live from **`🎨 Theme`** in the top bar or via the Command Palette (`Ctrl+Shift+P`):

- **Omarchy Midnight** *(default)* — deep obsidian, electric cyan, violet
- **Tokyo Night**
- **Catppuccin Mocha**
- **Gruvbox Dark**
- **Nord Frost**
- **Dracula**
- **Solarized Dark**
- **Light Paper**

---

## 🏗️ Architecture

```mermaid
flowchart LR
    UI["app.rs (egui/eframe UI)"] --> API["api.rs (LeetCode GraphQL & REST)"]
    UI --> AI["ai.rs (Gemini AI answers & code review)"]
    UI --> Log["log.rs (Practice log & .md/.csv/.json export)"]
    UI --> Editor["editor.rs (Auto-indent, pairs, shortcuts)"]
    UI --> Syntax["syntax.rs (Semantic variable colors & brackets)"]
    UI --> HTML["html.rs (Rich blocks + Unicode math)"]
    UI --> Img["images.rs (Async diagram cache)"]
    UI --> Term["terminal.rs (Local Python & shell)"]
    UI --> Theme["theme.rs (8 themes + opacity)"]
    API --> Cache["cache.rs (~/.cache/adi-code)"]
    UI --> Config["config.rs (~/.config/adi-code)"]
```

```text
src/
├── main.rs       # eframe/glow entrypoint, transparency, app_id
├── app.rs        # Layout, panels, status bar, command palette, per-pane zoom
├── api.rs        # LeetCode GraphQL/REST client (auth, bank, detail, run, submit)
├── ai.rs         # Google Gemini AI solutions, code review & topic coach
├── log.rs        # Persistent practice log & Markdown/CSV/JSON export
├── editor.rs     # VS Code-style auto-indent, Tab/Shift+Tab, pairs, comments
├── syntax.rs     # Semantic variable colors, rainbow brackets, f-strings & spacing
├── html.rs       # Rich HTML parser (inline code, examples, math, diagrams)
├── images.rs     # Background diagram downloader & disk cache
├── terminal.rs   # Timeout-guarded local Python 3 & bash runner
├── theme.rs      # 8 curated themes + transparency engine
├── cache.rs      # Local JSON caching for instant startup
├── config.rs     # Config, cookie header parser, drafts, notes
├── models.rs     # Core data types
├── snippets.rs   # Built-in algorithm template snippets
└── tests         # Unit tests via `cargo test`
```

---

## 🗺️ Roadmap

- [x] **Daily Challenge one-click button** in the top bar
- [x] **Algorithm template snippets library** (Binary Search, BFS/DFS, Sliding Window, Union-Find, Dijkstra, Trie, DP)
- [x] **Gemini AI Answer tab** (on-demand button-triggered solutions, complexity, steps, edge cases & local cache)
- [x] **AI Code Check & Topic Coach** (pinpoint mistakes, explain why, teach the topic & apply fixes)
- [x] **Exportable Practice Log** (auto-logs Runs, Submits & AI Checks to `.md` / `.csv` / `.json`)
- [x] **Interactive Coding Arena** (per-variable colors, rainbow brackets, occurrence highlight, indent guides & `1.48×` spacing)
- [x] **GitHub Actions CI** with `cargo check`, `cargo test`, and release builds
- [ ] **Vim keybinding mode** (Normal / Insert / Visual motions)
- [ ] **Local test runner with expected outputs** (offline mode for travel coding)
- [ ] **Submission Diff Viewer** (side-by-side compare accepted vs failed submissions)
- [ ] **AUR / Homebrew packaging**

---

## 🤝 Contributing

PRs, bug reports, and theme suggestions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) to get started.

## 📄 License

Distributed under the [MIT License](LICENSE).

<div align="center">

*Note: ADI Code is an unofficial open-source desktop client and is not affiliated with LeetCode.*  
**If ADI Code saves you RAM and lag, consider giving it a ⭐!**

</div>
