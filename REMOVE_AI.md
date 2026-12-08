# Quitar el asistente de escritura (IA)

Todo el asistente está aislado. Hay dos formas de quitarlo.

## Opción A: desactivarlo (sin tocar código)

- En Preferencias: desmarcar **Activar asistente (Ollama local)**. Desaparece el botón, la entrada del menú Ver y el panel.
- O compilar sin la feature: `cargo build --release --no-default-features` (agregar `--features dev-channel` si es el build dev). El código del asistente ni se compila.

## Opción B: borrarlo del todo

1. Borrar la carpeta `src/ai/` (mod.rs, panel.rs, ollama.rs, prompt.rs).
2. Borrar este archivo `REMOVE_AI.md`.
3. `Cargo.toml`, en `[features]`: borrar la línea `ai-assistant = []` (y su comentario) y dejar `default = []`.
4. Borrar estas 5 líneas de gancho (cada una va precedida de una línea
   `#[cfg(all(feature = "ai-assistant", not(target_arch = "wasm32")))]` que también se borra):
   - `src/main.rs`: `mod ai;`
   - `src/app.rs`: `crate::ai::show_panel(ctx, &mut self.view, &mut self.doc);` (dentro de `ViewMode::Workspace`, después de `ui::notes::show_panel`)
   - `src/ui/menu.rs`: `crate::ai::menu_entry(ui);` (menú Ver)
   - `src/ui/toolbar.rs`: `crate::ai::toolbar_button(ui, view);`
   - `src/ui/preferences.rs`: `crate::ai::preferences_section(ui);`
5. Opcional: borrar `ai_assistant.json` junto al ejecutable (preferencias del asistente).

No se tocó `settings.rs`, `document.rs`, `i18n.rs` ni `editor.rs`: el asistente solo usa funciones ya existentes del editor
(`selection`, `set_selection`, `byte_at`, `push_editor_undo_point`).

Después: `cargo check`.

## Resúmenes dentro del `.novel`

`src/ai_sidecar.rs` (fuera de `src/ai/`) guarda la sección oculta `ai_summaries` del `.novel` como datos opacos.
Se queda aunque se borre el asistente: así los proyectos conservan sus resúmenes. Lo usan `src/app.rs`
(`ai_sidecar::install/snapshot/clear`) y `src/novel_format.rs` (campo `ai_summaries`).
