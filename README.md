# Babylon

<p align="center">
  <img src="source/babylon-banner.png" alt="Babylon Banner" width="100%">
</p>

<p align="center">
  <b>English</b> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português</a>
</p>

> **Babylon** *(v1.0.0 Alpha)* — An ambitious text editor for worldbuilding and complex storytelling. Organize and visualize your world through a Tower of Babel built from the ground up with sheets of paper you write yourself.

Babylon is made for writing light novels and long-form projects. Keep your story, characters, worldbuilding, notes and resources in one place, write on an adjustable page, draw the maps of your world, and export clean text when you're done.

**Status:** v1.0.0 Alpha. Development is active, so formats, shortcuts and features may change.

## Features

### Writing

* **Page-based editor:** write on a real page with adjustable size and margins, font, size, line spacing, letter spacing, indentation, alignment, large drop caps, and header/footer with placeholders for page number, total pages and title. Live statistics show pages, words and characters.
* **Inline formatting marks:** type `**bold**`, `//italic//`, `__underline__` and `~~strikethrough~~` directly, add page breaks with `===`, and align paragraphs with `:i:`, `:c:`, `:d:` or `:j:`.
* **Featured images:** place an image from your resources as a featured picture or as a full page.
* **Find and replace** (`Ctrl + H`), undo/redo, and shortcuts for dashes, quotation marks, page breaks and scene separators.
* **Zoom anchored to the cursor or selection:** zooming keeps the view on your text cursor or selection instead of jumping to the top of the page. Each pane keeps its own zoom.
* **Split panes:** work with one, two (side by side or stacked), three or four panes. Drag tabs between panes.
* **Focus mode:** hide distractions with `F11`.

### Project organization

* **Project tree (Workbench):** Story (prologue, chapters, epilogue), Characters, Worldbuilding, Drafts, Outline, Notes and Resources, plus a trash. Every open item gets its own tab.
* **Project templates:** Blank project, Light novel (first chapter, protagonist sheet and world entry ready) or World bible (character sheets and world entries).
* **Sticky notes:** attach notes to a point in your text.
* **Resources:** keep images and reference files inside the project.
* **Board view:** see the whole project as papers pinned to a board and connected by threads. Switch the arrangement between Layers, Grid and By type, scroll to zoom, and click a paper to jump to it.
* **Publication preview:** a book-like preview with front cover, title page, contents, chapters and back cover. Title, author, tagline, synopsis, publisher and year are saved inside the project.
* **`.novel` projects:** one file holds your chapters, characters, worldbuilding, maps, open tabs and page settings. Babylon remembers your last 8 projects and asks before closing with unsaved changes.
* **Export:** `File → Export` (`Ctrl + M`) produces clean text with no formatting marks, alignment tags or page breaks.

### AI writing assistant

* **Rewrite proposals:** select a passage, a chapter or the whole novel and describe what you want. The assistant answers with proposals you can compare side by side with the original.
* **Large selections:** long selections are split by paragraphs, so each part gets its own proposal. Repeated sentences and duplicate proposals are filtered out.
* **You stay in control:** the document only changes when you click **Apply**. **Discard** rejects the proposal.
* **Automatic summaries:** when you open a project, Babylon summarizes every document in order, from the first to the last. The summaries are stored in a hidden section inside the `.novel` file that only the assistant reads, so they aren't regenerated each time you open the project.
* **Private and local:** everything runs on your computer through [Ollama](https://ollama.com). The assistant can be switched off in **Preferences**, and the rest of Babylon works without it.

### Cartography

* **Antique vignette maps:** fractal coastlines, ink outlines, ripples in the sea, a parchment vignette, an old frame, a compass rose, rhumb lines and an optional nautical grid.
* **Terrain brush:** add or subtract land and sculpt the coast; set coast roughness, islets, sea ripples and vignette strength.
* **Ink-outline stamps:** mountains, ranges, hills, trees, forests, castles, towers, towns, ships, crowns, banners and skulls, placed one by one or scattered with a brush.
* **Labels:** styles for regions, places and seas, with frames (cartouche, ribbon and scroll).
* **Title scroll:** the map title appears on an elegant paper scroll above the sheet, so it never covers the map. Add an optional subtitle.
* **Sheet sizes:** Portrait, Landscape, Large landscape and Large portrait. Changing the size doesn't stretch or shrink your map.
* **Map workbench:** a left panel lists every map in the project, with rename, duplicate and delete. **New map** offers templates (Empty, Island, Continent and Archipelago) with a preview and a new-seed button.
* **Two views:** **Normal** for editing and **Multiple view**, which shows each map on an elegant paper card with its title.
* **Maps in World:** maps appear in the project tree under **Worldbuilding**. Clicking one opens a read-only preview in the main tab without leaving the editor, and **Edit in Cartography** takes you to the map editor.

### Customization

* **Languages:** English, Spanish and Portuguese, switchable at any time in **Preferences**.
* **Themes:** Babylon, Dark, Midnight and Light, or set your own colors.
* **Fonts:** copy `.ttf` or `.otf` files into the `fonts/` folder next to Babylon to use them in your manuscript.
* **Panels:** show, hide or float the left and right panels.
* **Updates:** Babylon tells you when a new version is available. You can turn this off in Preferences.

## Screenshots

<p align="center">
  <img src="docs/screenshots/editor-workspace.png" alt="Writing editor with the project tree and format panel" width="100%"><br>
  <i>Writing editor with the project tree on the left and the format panel on the right.</i>
</p>

<p align="center">
  <img src="docs/screenshots/split-panes.png" alt="Two editor panes side by side" width="100%"><br>
  <i>Split panes: two documents side by side.</i>
</p>

<p align="center">
  <img src="docs/screenshots/themes-dark.png" alt="Dark theme" width="100%"><br>
  <i>Dark theme.</i>
</p>

<p align="center">
  <img src="docs/screenshots/board-view.png" alt="Board view with papers connected by threads" width="100%"><br>
  <i>Board view: your project as papers connected by threads.</i>
</p>

<p align="center">
  <img src="docs/screenshots/publication-preview.png" alt="Publication preview showing a book cover" width="100%"><br>
  <i>Publication preview with cover, contents and chapters.</i>
</p>

<p align="center">
  <img src="docs/screenshots/ai-assistant.png" alt="AI writing assistant showing a proposal compared with the original text" width="100%"><br>
  <i>AI writing assistant: a proposal compared with the original, applied only when you click Apply.</i>
</p>

<p align="center">
  <img src="docs/screenshots/cartography-editor.png" alt="Cartography editor with an antique vignette map" width="100%"><br>
  <i>Cartography editor: antique vignette map with a title scroll above the sheet.</i>
</p>

<p align="center">
  <img src="docs/screenshots/map-workbench-multiple-view.png" alt="Map workbench in multiple view" width="100%"><br>
  <i>Map workbench, multiple view.</i>
</p>

<p align="center">
  <img src="docs/screenshots/new-map-templates.png" alt="New map dialog with templates" width="100%"><br>
  <i>New map with templates and sheet sizes.</i>
</p>

<p align="center">
  <img src="docs/screenshots/world-map-preview.png" alt="Read-only map preview in the main tab" width="100%"><br>
  <i>Read-only map preview from the Worldbuilding category.</i>
</p>

## AI requirements

The AI assistant and the automatic summaries run locally with [Ollama](https://ollama.com). Start Ollama and install the models:

```bash
ollama pull qwen2.5:7b   # chat and writing proposals
ollama pull qwen3:8b     # summaries
```

Without Ollama, the rest of Babylon works normally. The quality of proposals on large selections depends on the size of the model you use.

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

Your project has sections for **Story**, **Characters**, **Worldbuilding**, **Drafts**, **Outline**, **Notes** and **Resources**. Click `+` next to a section to add an item. Every open item appears as a tab, so you can jump between a chapter, a character sheet and a world note without losing your place.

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

Change the **Layout** option in the bottom bar to split the editor into two panes (side by side or stacked), three or four. Drag tabs between panes, or use the ⋮ menu on a pane to choose which tab it shows. Each pane keeps its own zoom; zooming affects the pane under your cursor.

<p align="center">
  <img src="source/examples/usage/en/example_4.png" alt="Two panes side by side" width="100%">
</p>

### Switch between views

Use the vertical bar on the left:

* **Workspace:** Write on the page.
* **Board:** See your project as a board of papers connected by threads. Scroll to zoom in and out, and click a paper to travel to it.
* **Preview publication:** See your book with cover, contents and chapters, and edit its details.
* **Cartography:** Draw and manage the maps of your world.
* **AI assistant:** Open the writing assistant panel.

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

* Projects are saved as `.novel` files, which keep your chapters, characters, worldbuilding, maps, open tabs and page settings together.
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

### Search, view and focus

| Shortcut | Action |
| ----- | ----- |
| `Ctrl + H` | Find and replace |
| `Ctrl + +/-` or `Ctrl + wheel` | Zoom the page |
| `F11` / `Esc` | Enter / exit focus mode |

## Build from source

Install the **Rust** toolchain and run:

```bash
cargo run --release
```

To build without the AI assistant: `cargo build --release --no-default-features` (see `REMOVE_AI.md`).

To create the portable `.zip` and the installer on Windows (requires Inno Setup):

```powershell
.\build-release.ps1
```

## Project status

* **Stage:** v1.0.0 Alpha. Development is active, so formats, shortcuts and features may change.
* **Creator:** Metal
* **License:** MIT
