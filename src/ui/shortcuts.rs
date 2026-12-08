use super::{Actions, Insert};
use crate::settings::Alignment;
use eframe::egui::{Context, Key, Modifiers};

pub fn handle(ctx: &Context, a: &mut Actions, document_history: bool) {
    let editing_text = ctx.wants_keyboard_input();
    ctx.input_mut(|i| {
        let ctrl = Modifiers::COMMAND;
        let shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let mut hit = |m: Modifiers, k: Key| i.consume_key(m, k);

        // Los atajos con Shift van primero.
        if hit(shift, Key::S) {
            a.save_as = true;
        }
        if hit(shift, Key::Enter) {
            a.insert = Some(Insert::SceneBreak);
        }
        if hit(ctrl, Key::Enter) {
            a.insert = Some(Insert::PageBreak);
        }
        a.new_doc |= hit(ctrl, Key::N);
        a.open |= hit(ctrl, Key::O);
        a.save |= hit(ctrl, Key::S);
        a.export |= hit(ctrl, Key::M);
        a.find_replace |= hit(ctrl, Key::H);
        a.toggle_pages |= hit(shift, Key::P);
        a.toggle_focus |= hit(Modifiers::NONE, Key::F11);

        // Rehacer siempre (Ctrl+Y / Ctrl+Shift+Z). Ctrl+Z del texto lo maneja
        // el TextEdit cuando hay un campo con foco; si no, va al historial del proyecto.
        if document_history {
            a.redo |= hit(shift, Key::Z) || hit(ctrl, Key::Y);
            if !editing_text {
                a.undo |= hit(ctrl, Key::Z);
            }
        }

        for (key, align) in [
            (Key::L, Alignment::Left),
            (Key::E, Alignment::Center),
            (Key::R, Alignment::Right),
            (Key::J, Alignment::Justify),
        ] {
            if hit(ctrl, key) {
                a.align = Some(align);
            }
        }
        for (key, insert) in [
            (Key::G, Insert::Dash),
            (Key::Num1, Insert::Quotes),
            (Key::Num2, Insert::DoubleQuotes),
            (Key::Num3, Insert::Angles),
            (Key::Num4, Insert::Ellipsis),
        ] {
            if hit(ctrl, key) {
                a.insert = Some(insert);
            }
        }
        if hit(ctrl, Key::Plus) || hit(ctrl, Key::Equals) {
            a.zoom_step += 1;
        }
        if hit(ctrl, Key::Minus) {
            a.zoom_step -= 1;
        }
    });
}
