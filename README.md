# Babylon

<p align="center">
  <img src="source/babylon-banner.png" alt="Babylon Banner" width="100%">
</p>

<p align="center">
  <b>English</b> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português</a>
</p>

> **Babylon** *(Pre-Alpha)* — An ambitious text editor for worldbuilding and complex storytelling. Organize and visualize your world through a Tower of Babel built from the ground up with sheets of paper you write yourself.

Babylon is made for writing light novels and long-form projects. Keep your story, characters, worldbuilding and resources in one place, write on an adjustable page, and export clean text when you're done.

## Getting started

### 1. Install

Run the installer, or unzip the portable version and open Babylon. No administrator rights are needed.

1. **Choose the installer language:** English, Spanish or Portuguese.
2. **Read the license agreement.** Next stays disabled until you accept.
3. **Select "I accept the agreement"** and click **Next** to continue.

<p align="center">
  <img src="source/examples/installation/en/installation_1.png" alt="Installer language selection" width="32%">
  <img src="source/examples/installation/en/installation_2.png" alt="License agreement, not accepted" width="32%">
  <img src="source/examples/installation/en/installation_3.png" alt="License agreement, accepted" width="32%">
</p>

### 2. Pick a project

On the start screen, open a recent project or create a new one.

<p align="center">
  <img src="source/examples/usage/en/example_1.png" alt="Project Studio start screen" width="80%">
</p>

### 3. Choose a template

Blank project, Light novel (first chapter, protagonist sheet and world entry ready) or World bible (character sheets and world entries). Then give your project a name.

<p align="center">
  <img src="source/examples/usage/en/example_2.png" alt="Template selection" width="80%">
</p>

### 4. Choose your language and write

Babylon starts in English. Change it any time in **Preferences**. Then pick a section on the left, create items with `+`, and start typing. Save with `Ctrl + S`.

## How to use Babylon

### Organize your project

Your project has four sections: **Story**, **Characters**, **Worldbuilding** and **Resources**. Click `+` next to a section to add an item. Every open item appears as a tab, so you can jump between a chapter, a character sheet and a world note without losing your place.

### Write and format

Write directly on the page. Use the format panel on the right to set page size and margins, font, size, line spacing, letter spacing, indentation, alignment, header and footer, and to see your statistics (pages, words, characters).

<p align="center">
  <img src="source/examples/usage/en/example_3.png" alt="Editor with page and format panel" width="100%">
</p>

Open or hide the side panels with the two buttons in the top-right corner of the menu bar:

* **Left-click** to show or hide a panel.
* **Right-click** to float it or dock it back. A small dot marks a floating panel.

Use the **Insert** menu or the shortcuts below to add quotation marks, dashes, page breaks and scene separators.

### Formatting marks

Type these directly in your text:

| What you want | How to type it |
| ----- | ----- |
| Bold | `**bold**` |
| Italic | `//italic//` |
| Underline | `__underline__` |
| Strikethrough | `~~strikethrough~~` |
| Page break | `===` on its own line |
| Paragraph alignment | Start the paragraph with `:i:` (left), `:c:` (center), `:d:` (right) or `:j:` (justified) |

### Header and footer

In the format panel you can add a header, subtitle and footer. These placeholders are replaced automatically: `{pagina}` (page number), `{total}` (total pages) and `{titulo}` (title).

### Work with several tabs at once

Change the **Layout** option in the bottom bar to split the editor into two panes (side by side or stacked). Drag tabs between panes, or use the ⋮ menu on a pane to choose which tab it shows. Each pane keeps its own zoom; zooming affects the pane under your cursor.

<p align="center">
  <img src="source/examples/usage/en/example_4.png" alt="Two panes side by side" width="100%">
</p>

### Switch between views

Use the vertical bar on the left:

* **Workspace:** Write on the page.
* **Board:** See your project as a board of papers connected by threads. Scroll to zoom in and out, and click a paper to travel to it.

<p align="center">
  <img src="source/examples/usage/en/example_5.png" alt="Board overview" width="100%">
</p>

When you select a paper, a card appears at the bottom with its title and section. Click **Open in editor** to edit it, or **Overview** (or press `Esc`) to go back to the full board.

<p align="center">
  <img src="source/examples/usage/en/example_6.png" alt="Board zoomed in on a paper" width="100%">
</p>

### Export

Choose **File → Export** (`Ctrl + M`) to get clean text, with no formatting marks, alignment tags or page breaks, ready to publish or paste elsewhere.

### Customize

* **Themes:** In **Preferences**, choose Dark, Midnight or Light, or set your own colors.
* **Fonts:** Copy `.ttf` or `.otf` files into the `fonts/` folder next to Babylon to use them in your manuscript.
* **Updates:** Babylon tells you when a new version is available. You can turn this off in Preferences.
* **Focus mode:** Press `F11` to hide distractions and `Esc` to come back.

### Your files

* Projects are saved as `.novel` files, which keep your chapters, characters, worldbuilding, open tabs and page settings together.
* Old text projects still open, and their saved settings are picked up automatically.
* Babylon remembers your last 8 projects and removes any that no longer exist.
* If you try to close with unsaved changes, Babylon asks first.

## Keyboard shortcuts

### Files and export

| Shortcut | Action |
| ----- | ----- |
| `Ctrl + N` / `Ctrl + O` / `Ctrl + S` | New / Open / Save |
| `Ctrl + Shift + S` | Save as |
| `Ctrl + M` | Export clean text |

### Formatting, punctuation and structure

| Shortcut | Action |
| ----- | ----- |
| `Ctrl + L` / `Ctrl + E` / `Ctrl + R` / `Ctrl + J` | Align left / center / right / justified |
| `Tab` | Manual indent |
| `Ctrl + G` | Insert em dash (`—`) |
| `Ctrl + 1` .. `Ctrl + 4` | Insert `「」`, `『』`, `«»`, `…` |
| `Ctrl + Enter` | Insert page break (`===`) |
| `Ctrl + Shift + Enter` | Insert scene separator |

### View and focus

| Shortcut | Action |
| ----- | ----- |
| `Ctrl + +/-` or `Ctrl + wheel` | Zoom the page |
| `F11` / `Esc` | Enter / exit focus mode |

## Build from source

Install the **Rust** toolchain and run:

```bash
cargo run --release
```

To create the portable `.zip` and the installer on Windows (requires Inno Setup):

```powershell
.\build-release.ps1
```

## Project status

* **Stage:** Pre-Alpha. Development is active, so formats, shortcuts and features may change.
* **Creator:** Metal
* **License:** MIT