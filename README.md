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

1. **Install:** Run the installer (English, Spanish or Portuguese; no administrator rights needed) or unzip the portable version and open Babylon.
2. **Pick a project:** On the start screen, open a recent project or create a new one from a template (blank, light novel or worldbuilding), then give it a name.
3. **Choose your language:** Babylon starts in English. Change it any time in **Preferences**.
4. **Write:** Pick a section on the left, open or create items, and start typing. Save with `Ctrl + S`.

## How to use Babylon

### Organize your project

Your project has four sections: **Story**, **Characters**, **Worldbuilding** and **Resources**. Open any item and it appears as a tab, so you can jump between a chapter, a character sheet and a world note without losing your place.

### Switch between views

Use the vertical bar on the left:

* **Workspace:** Write on the page.
* **Tower:** See your project as a 3D board built from your papers. Pick a paper to see its card at the bottom.

### Write and format

Open the panels with the buttons in the top-right corner of the menu bar:

* **Left-click** a panel button to show or hide it.
* **Right-click** it to float the panel or dock it back. A small dot marks a floating panel.

In the format panel you can set page size and margins, font, size, line spacing, indentation, alignment, header and footer, and see your statistics (pages, words, characters).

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

### Work with several tabs at once

Split the editor into two panes (side by side or stacked), drag tabs between them, or use the ⋮ menu on a pane to choose which tab it shows. Each pane keeps its own zoom; zooming affects the pane under your cursor.

### Header and footer

In the format panel you can add a header, subtitle and footer. These placeholders are replaced automatically: `{pagina}` (page number), `{total}` (total pages) and `{titulo}` (title).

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