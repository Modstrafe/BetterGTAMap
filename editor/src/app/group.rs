//! Several props chosen at once, the handles on them, the list of what is in
//! the property, the clipboard, and unsaved work kept for after a crash.

use super::*;
use crate::arrange::{self, Line, Repeat};
use crate::recovery::{Keeper, Kept};
use std::collections::HashSet;
use vodka_view3d::{Gizmo, Grip, Handle};

/// What is chosen beside [`EditorApp::sel`], and how props are treated here.
/// None of it is saved with the property.
#[derive(Default)]
pub(super) struct Group {
    /// The keys of the others, true only while the first one is the first.
    others: (Option<u64>, Vec<u64>),
    /// Not drawn and not clicked.
    pub hidden: HashSet<u64>,
    /// Drawn, but neither clicked nor moved.
    pub fixed: HashSet<u64>,
    /// Where each was when a handle was taken hold of.
    taken: Vec<(u64, [f64; 3], f64)>,
    middle: [f64; 3],
    repeat: Repeat,
    /// A corner of the frame being drawn in the plan, metres.
    pub frame: Option<[f64; 2]>,
    find: String,
}

/// Unsaved work kept aside.
#[derive(Default)]
pub(super) struct Safety {
    keeper: Option<Keeper>,
    /// What an earlier run left; asked about once.
    pub found: Option<Kept>,
    warned: bool,
}

impl EditorApp {
    pub(super) fn cur_props(&self) -> &[Prop] {
        self.cur.and_then(|c| self.store.as_ref()?.premises.get(c)).map_or(&[], |d| &d.data.props)
    }

    fn first_key(&self) -> Option<u64> {
        match self.sel {
            Sel::Prop(i) => self.cur_props().get(i).map(|p| p.key),
            _ => None,
        }
    }

    /// Every chosen prop, the first one first.
    pub(super) fn chosen(&self) -> Vec<usize> {
        let Sel::Prop(first) = self.sel else { return Vec::new() };
        let props = self.cur_props();
        if first >= props.len() {
            return Vec::new();
        }
        let mut all = vec![first];
        if self.group.others.0 == self.first_key() {
            all.extend(self.group.others.1.iter().filter_map(|k| props.iter().position(|p| p.key == *k)).filter(|i| *i != first));
        }
        all
    }

    /// Only this, and no others with it.
    pub(super) fn choose_one(&mut self, what: Sel) {
        self.sel = what;
        self.group.others = Default::default();
    }

    /// The chosen ones that may be moved.
    pub(super) fn loose(&self) -> Vec<usize> {
        let props = self.cur_props();
        self.chosen().into_iter().filter(|i| !self.group.fixed.contains(&props[*i].key)).collect()
    }

    pub(super) fn choose(&mut self, of: &[usize]) {
        let keys: Vec<u64> = of.iter().filter_map(|i| self.cur_props().get(*i)).map(|p| p.key).collect();
        self.sel = of.first().map_or(Sel::None, |i| Sel::Prop(*i));
        self.group.others = (keys.first().copied(), keys.into_iter().skip(1).collect());
    }

    /// Ctrl and a click: in, or out again.
    pub(super) fn choose_also(&mut self, i: usize) {
        let mut all = self.chosen();
        match all.iter().position(|k| *k == i) {
            Some(at) => {
                all.remove(at);
            }
            None => all.push(i),
        }
        self.choose(&all);
    }

    pub(super) fn choose_all(&mut self) {
        let all: Vec<usize> = (0..self.cur_props().len()).filter(|i| self.can_click(*i)).collect();
        self.choose(&all);
    }

    pub(super) fn can_click(&self, i: usize) -> bool {
        self.cur_props().get(i).is_some_and(|p| !self.group.hidden.contains(&p.key) && !self.group.fixed.contains(&p.key))
    }

    /// A prop was dragged by `by`: the others chosen with it go along. One that
    /// is fixed goes back.
    pub(super) fn drag_along(&mut self, i: usize, by: [f64; 3]) {
        let of: Vec<usize> = self.loose().into_iter().filter(|k| *k != i).collect();
        let held = self.cur_props().get(i).is_some_and(|p| self.group.fixed.contains(&p.key));
        let Some(d) = self.cur_doc() else { return };
        if held {
            arrange::shift(&mut d.data.props, &[i], by.map(|v| -v));
        } else {
            arrange::shift(&mut d.data.props, &of, by);
        }
    }

    pub(super) fn shift_chosen(&mut self, by: [f64; 3]) {
        let of = self.loose();
        if let Some(d) = self.cur_doc() {
            arrange::shift(&mut d.data.props, &of, by);
        }
    }

    pub(super) fn turn_chosen(&mut self, degrees: f64) {
        let of = self.loose();
        let Some(d) = self.cur_doc() else { return };
        if let Some(m) = arrange::middle(&d.data.props, &of) {
            arrange::turn(&mut d.data.props, &of, m, degrees);
        }
    }

    pub(super) fn delete_chosen(&mut self) {
        let mut of = self.loose();
        of.sort_unstable();
        if let Some(d) = self.cur_doc() {
            for i in of.iter().rev() {
                d.data.props.remove(*i);
            }
        }
        self.sel = Sel::None;
    }

    /// Adds these and chooses them.
    pub(super) fn add_chosen(&mut self, new: Vec<Prop>) {
        let Some(d) = self.cur_doc() else { return };
        let from = d.data.props.len();
        d.data.props.extend(new);
        let all: Vec<usize> = (from..d.data.props.len()).collect();
        self.choose(&all);
    }

    pub(super) fn duplicate_chosen(&mut self) {
        let of = self.chosen();
        let mut copy: Vec<Prop> = of.iter().map(|i| self.cur_props()[*i].duplicate()).collect();
        let all: Vec<usize> = (0..copy.len()).collect();
        arrange::shift(&mut copy, &all, [0.5, -0.5, 0.0]);
        self.add_chosen(copy);
    }

    // ---- the clipboard

    pub(super) fn copy(&mut self, ctx: &egui::Context) {
        let of = self.chosen();
        if !of.is_empty() {
            ctx.copy_text(arrange::to_text(self.cur_props(), &of));
            self.say(format!("Copied {}", count(of.len())));
        }
    }

    /// Puts props from the clipboard where the mouse points, else into the
    /// middle of the view, arranged as they were.
    pub(super) fn paste(&mut self, text: &str, ctx: &egui::Context) {
        let Some(mut new) = arrange::from_text(text) else {
            self.say_error("There are no props on the clipboard");
            return;
        };
        let all: Vec<usize> = (0..new.len()).collect();
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        let target = if self.settings.plan_view {
            let c = self.view.center;
            Some([c[0], c[1], -1.0])
        } else {
            let rect = self.view3d.rect();
            let at = pointer.filter(|p| rect.contains(*p)).unwrap_or(rect.center());
            let place = self.cur_doc().map_or([0.0; 3], |d| d.data.position);
            self.stand(&self.view3d.ray(at), place).map(scene3d::drop_offset)
        };
        if let (Some(t), Some(m)) = (target, arrange::middle(&new, &all)) {
            arrange::shift(&mut new, &all, [t[0] - m[0], t[1] - m[1], t[2] - m[2]]);
        }
        self.say(format!("Pasted {}", count(new.len())));
        self.add_chosen(new);
    }

    // ---- the handles in the 3D view

    pub(super) fn handles(&self) -> Option<Gizmo> {
        if self.tool != Tool::Select || self.move_place || self.top_view.is_some() {
            return None;
        }
        let m = arrange::middle(self.cur_props(), &self.loose())?;
        // While one is held they stay where it was taken.
        let m = if self.view3d.held().is_some() { self.group.middle } else { m };
        Some(Gizmo { at: scene3d::prop_origin(m), turns: true })
    }

    pub(super) fn follow_handle(&mut self, g: Grip, fine: bool) {
        if g.phase == DragPhase::Started {
            let of = self.loose();
            let props = self.cur_props();
            let taken = of.iter().map(|i| (props[*i].key, props[*i].offset, props[*i].heading)).collect();
            let middle = arrange::middle(props, &of).unwrap_or_default();
            (self.group.taken, self.group.middle) = (taken, middle);
            if let Some(d) = self.cur_doc() {
                d.commit();
            }
            return;
        }
        let step = if fine { 0.01 } else { 0.1 };
        let by = g.by.map(|v| geom::snap(v as f64, step));
        let turn = geom::snap(g.turn as f64, if fine { 1.0 } else { 15.0 });
        let (taken, middle) = (self.group.taken.clone(), self.group.middle);
        let Some(d) = self.cur_doc() else { return };
        let props = &mut d.data.props;
        let mut of = Vec::new();
        for (key, offset, heading) in taken {
            if let Some(i) = props.iter().position(|p| p.key == key) {
                (props[i].offset, props[i].heading) = (offset, heading);
                of.push(i);
            }
        }
        if g.handle == Handle::Turn {
            if turn != 0.0 {
                arrange::turn(props, &of, middle, turn);
            }
        } else {
            arrange::shift(props, &of, by);
        }
    }

    // ---- panels

    /// Every prop of the property, to find, hide and fix them.
    pub(super) fn contents_panel(&mut self, ui: &mut Ui) {
        let total = self.cur_props().len();
        let hidden = self.cur_props().iter().filter(|p| self.group.hidden.contains(&p.key)).count();
        let title = if hidden > 0 { format!("Contents ({total}, {hidden} hidden)") } else { format!("Contents ({total})") };
        let chosen = self.chosen();
        let mut click = None;
        let mut go = None;
        ui.scope(|ui| {
            section(ui, &title, None);
            ui.add(egui::TextEdit::singleline(&mut self.group.find).hint_text("Find in this property").desired_width(f32::INFINITY));
            let needle = self.group.find.trim().to_lowercase();
            let props = self.cur.and_then(|c| self.store.as_ref()?.premises.get(c)).map_or(&[][..], |d| &d.data.props);
            let rows: Vec<(usize, u64, &str)> = props
                .iter()
                .enumerate()
                .map(|(i, p)| (i, p.key, if p.label.is_empty() { p.model.as_str() } else { p.label.as_str() }))
                .filter(|(i, _, name)| needle.is_empty() || name.to_lowercase().contains(&needle) || props[*i].model.to_lowercase().contains(&needle))
                .collect();
            let group = &mut self.group;
            ui.horizontal_wrapped(|ui| {
                if ui.button("Show all").clicked() {
                    group.hidden.clear();
                }
                if ui.button("Hide chosen").on_hover_text("Only in the editor: the property keeps them").clicked() {
                    group.hidden.extend(chosen.iter().map(|i| props[*i].key));
                }
                if ui.button("Hide others").clicked() {
                    group.hidden = props.iter().enumerate().filter(|(i, _)| !chosen.contains(i)).map(|(_, p)| p.key).collect();
                }
            });
            let height = ui.spacing().interact_size.y;
            egui::ScrollArea::vertical().id_salt("contents_rows").auto_shrink([false, false]).show_rows(ui, height, rows.len(), |ui, range| {
                for (i, key, name) in &rows[range] {
                    ui.horizontal(|ui| {
                        let mut shown = !group.hidden.contains(key);
                        if ui.checkbox(&mut shown, "").on_hover_text("Show it in the editor").changed() {
                            if shown {
                                group.hidden.remove(key)
                            } else {
                                group.hidden.insert(*key)
                            };
                        }
                        let mut fixed = group.fixed.contains(key);
                        if ui.toggle_value(&mut fixed, "Fix").on_hover_text("Fixed: a click in the view goes past it and nothing moves it").changed() {
                            if fixed {
                                group.fixed.insert(*key)
                            } else {
                                group.fixed.remove(key)
                            };
                        }
                        let r = ui
                            .add(egui::Button::selectable(chosen.contains(i), *name).truncate())
                            .on_hover_text("Click: choose. Ctrl+click: choose also. Double click: go there");
                        if r.double_clicked() {
                            go = Some(*i);
                        } else if r.clicked() {
                            click = Some(*i);
                        }
                    });
                }
            });
        });
        if let Some(i) = click {
            if ui.input(|i| i.modifiers.command) {
                self.choose_also(i)
            } else {
                self.choose(&[i])
            }
        }
        if let Some(i) = go {
            self.go_to(Target::Prop(i));
        }
    }

    /// What can be done with several props; `false` when not several are chosen.
    pub(super) fn group_panel(&mut self, ui: &mut Ui) -> bool {
        let all = self.chosen();
        if all.len() < 2 {
            return false;
        }
        section(ui, &format!("{} props chosen", all.len()), None);
        let fixed = all.len() - self.loose().len();
        if fixed > 0 {
            ui.label(egui::RichText::new(format!("{fixed} of them fixed: they stay")).color(AMBER).small());
        }
        let of = self.loose();
        let Some(middle) = arrange::middle(self.cur_props(), &of) else { return true };
        let mut at = middle;
        let mut turn = 0.0;
        egui::Grid::new("group_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label("Middle").on_hover_text("Metres from the place's position; moves them together");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut at[0]).speed(0.05).fixed_decimals(2).prefix("x "));
                ui.add(egui::DragValue::new(&mut at[1]).speed(0.05).fixed_decimals(2).prefix("y "));
                ui.add(egui::DragValue::new(&mut at[2]).speed(0.02).fixed_decimals(2).prefix("z "));
            });
            ui.end_row();
            ui.label("Turn").on_hover_text("As one piece, about the middle");
            ui.horizontal(|ui| {
                for (text, by) in [("-90", -90.0), ("-15", -15.0), ("+15", 15.0), ("+90", 90.0)] {
                    if ui.button(text).clicked() {
                        turn = by;
                    }
                }
            });
            ui.end_row();
        });
        let mut line = None;
        let mut act = None;
        ui.label(egui::RichText::new("Like the first one chosen").color(WEAK).small());
        ui.horizontal_wrapped(|ui| {
            for (text, what) in [("Same x", Line::East), ("Same y", Line::North), ("Same height", Line::Height), ("Same heading", Line::Heading)] {
                if ui.button(text).clicked() {
                    line = Some(what);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (text, hint) in [
                ("Spread evenly", "Equal steps between the two outermost"),
                ("Put all down", "Each one onto what is under it"),
                ("Duplicate all", "Ctrl+D"),
                ("Delete all", "Delete key"),
            ] {
                if ui.button(text).on_hover_text(hint).clicked() {
                    act = Some(text);
                }
            }
        });
        if at != middle {
            self.shift_chosen([at[0] - middle[0], at[1] - middle[1], at[2] - middle[2]]);
        }
        if turn != 0.0 {
            self.turn_chosen(turn);
        }
        if let (Some(what), Some(d)) = (line, self.cur_doc()) {
            arrange::line_up(&mut d.data.props, &all.iter().copied().filter(|i| *i == all[0] || of.contains(i)).collect::<Vec<_>>(), what);
        }
        match act {
            Some("Spread evenly") => {
                if let Some(d) = self.cur_doc() {
                    arrange::spread(&mut d.data.props, &of);
                }
            }
            Some("Put all down") => self.put_down(),
            Some("Duplicate all") => self.duplicate_chosen(),
            Some("Delete all") => self.delete_chosen(),
            _ => {}
        }
        self.repeat_panel(ui);
        true
    }

    /// A row or a curve of copies, for one prop as well as for several.
    pub(super) fn repeat_panel(&mut self, ui: &mut Ui) {
        let mut go = false;
        egui::CollapsingHeader::new("Repeat").id_salt("repeat").show(ui, |ui| {
            let r = &mut self.group.repeat;
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::DragValue::new(&mut r.times).range(1..=100).suffix(" copies"));
                ui.add(egui::DragValue::new(&mut r.step[0]).speed(0.05).fixed_decimals(2).prefix("x "));
                ui.add(egui::DragValue::new(&mut r.step[1]).speed(0.05).fixed_decimals(2).prefix("y "));
                ui.add(egui::DragValue::new(&mut r.step[2]).speed(0.05).fixed_decimals(2).prefix("z "));
                ui.add(egui::DragValue::new(&mut r.turn).range(-180.0..=180.0).speed(1.0).suffix(" deg"))
                    .on_hover_text("From one to the next: a row becomes a curve");
                go = ui.button("Make copies").clicked();
            });
        });
        if go {
            let of = self.chosen();
            let new = arrange::repeated(self.cur_props(), &of, &self.group.repeat);
            self.say(format!("Added {}", count(new.len())));
            self.add_chosen(new);
        }
    }

    // ---- unsaved work

    /// A folder was opened: is there unsaved work of an earlier run?
    pub(super) fn safety_open(&mut self, folder: &Path) {
        self.safety = Safety::default();
        let Some(dir) = settings::app_dir() else { return };
        let keeper = Keeper::new(&dir.join("recovery"), folder);
        self.safety.found = keeper.found();
        self.safety.keeper = Some(keeper);
    }

    pub(super) fn safety_tick(&mut self, now: Instant) {
        // Not over what was found, until the person has decided about it.
        if self.safety.found.is_some() {
            return;
        }
        let (Some(k), Some(store)) = (&mut self.safety.keeper, &self.store) else { return };
        if let Err(e) = k.keep(store, now) {
            if !std::mem::replace(&mut self.safety.warned, true) {
                self.say_error(e);
            }
        }
    }

    /// Saved or thrown away on purpose.
    pub(super) fn safety_forget(&mut self) {
        if let Some(k) = &mut self.safety.keeper {
            k.forget();
        }
        self.safety.found = None;
    }

    /// Asks about what was found.
    pub(super) fn safety_question(&mut self, ctx: &egui::Context) {
        let Some(kept) = &self.safety.found else { return };
        let names = kept.names().join(", ");
        let n = kept.count();
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("recovery")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading("Unsaved work was found");
            ui.label(format!("The editor ended without saving {n} file(s): {names}."));
            ui.label(egui::RichText::new("Restored work is not written to the files until you save it.").color(WEAK).small());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Restore it").clicked() {
                    answer = Some(true);
                }
                if ui.button("Throw it away").clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => {
                if let (Some(kept), Some(store)) = (self.safety.found.take(), self.store.as_mut()) {
                    kept.restore(store);
                    if self.cur.is_none() && !store.premises.is_empty() {
                        self.cur = Some(0);
                    }
                    self.fix_selection();
                    self.say(format!("Restored {n} file(s); they are not saved yet"));
                }
            }
            Some(false) => self.safety_forget(),
            None => {}
        }
    }
}

fn count(n: usize) -> String {
    format!("{n} prop{}", if n == 1 { "" } else { "s" })
}
