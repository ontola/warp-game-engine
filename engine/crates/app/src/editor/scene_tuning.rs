//! Live controls supplied by a game scene. Defaults are also the
//! comparison baseline used for visual change marks and editor handoffs.
use render::debug_ui::{
    DebugAction, DebugControl, DebugKey, DebugModel, DebugResponse, DebugUi, DebugValue,
};
use serde_json::json;
use std::collections::HashMap;
use std::io::Write;

pub(crate) const WINDOW_ID: u64 = 0x5343_454e_4500_0000;
const ACTION: u32 = crate::debug::GAME_IDS;
const SAVE: u32 = crate::debug::GAME_IDS + 1;
const FIRST: u32 = crate::debug::GAME_IDS + 2;

pub struct SceneControl<L = &'static str> {
    pub label: L,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}
pub struct SceneTuning {
    game: &'static str,
    pub title: &'static str,
    specs: Vec<SceneControl<String>>,
    values: Vec<f64>,
    choices: HashMap<usize, Vec<String>>,
    action_label: Option<String>,
    action_pending: bool,
    notice: String,
    pub(crate) ui: DebugUi,
    model: DebugModel,
}
impl SceneTuning {
    pub fn new(game: &'static str, title: &'static str, specs: &'static [SceneControl]) -> Self {
        Self::from_controls(
            game,
            title,
            specs
                .iter()
                .map(|s| SceneControl {
                    label: s.label.to_owned(),
                    default: s.default,
                    min: s.min,
                    max: s.max,
                    step: s.step,
                })
                .collect(),
        )
    }
    pub fn from_controls(
        game: &'static str,
        title: &'static str,
        specs: Vec<SceneControl<String>>,
    ) -> Self {
        let mut tuning = Self {
            model: Default::default(),
            ui: DebugUi::for_window(WINDOW_ID, 12, title),
            game,
            title,
            values: specs.iter().map(|p| p.default).collect(),
            specs,
            choices: HashMap::new(),
            action_label: None,
            action_pending: false,
            notice: String::new(),
        };
        tuning.refresh();
        tuning
    }
    pub fn value(&self, index: usize) -> f64 {
        self.values[index]
    }
    pub fn is_open(&self) -> bool {
        self.ui.open
    }
    pub fn replace_controls(&mut self, specs: Vec<SceneControl<String>>, values: Vec<f64>) {
        assert_eq!(specs.len(), values.len());
        self.ui.cancel_interaction();
        self.specs = specs;
        self.values = values;
        self.choices.clear();
        self.notice.clear();
        self.refresh();
    }
    /// Display a zero-based integral control as named choices. Reapply after
    /// replacing the controls. Values and defaults remain numeric indices.
    pub fn set_choices(&mut self, index: usize, labels: &[&str]) {
        let spec = &self.specs[index];
        assert!(!labels.is_empty());
        assert_eq!((spec.min, spec.max, spec.step), (0., (labels.len() - 1) as f64, 1.));
        assert!(spec.default.fract() == 0. && (spec.min..=spec.max).contains(&spec.default));
        assert!(self.values[index].is_finite());
        self.choices.insert(index, labels.iter().map(|&s| s.to_owned()).collect());
        self.set_value(index, self.values[index]);
    }
    pub fn set_value(&mut self, index: usize, value: f64) {
        self.apply(DebugAction::SetNumber {
            id: FIRST + index as u32,
            value,
        });
    }
    /// Add or relabel the scene's single button below its settings.
    pub fn set_action(&mut self, label: &str) {
        self.action_label = Some(label.to_owned());
        self.refresh();
    }
    /// True if the button was pressed since the last call.
    pub fn take_action(&mut self) -> bool {
        std::mem::take(&mut self.action_pending)
    }
    pub fn set_visible(&mut self, open: bool) {
        self.ui.open = open;
        self.ui.cancel_interaction();
    }
    fn handle(&mut self, response: DebugResponse) -> bool {
        if let Some(action) = response.action {
            self.apply(action);
        }
        response.consumed
    }
    pub(crate) fn key(&mut self, key: DebugKey, size: [u32; 2]) -> bool {
        let response = self.ui.on_key(key, size, &self.model);
        self.handle(response)
    }
    pub(crate) fn press(&mut self, down: bool, size: [u32; 2]) {
        let response = if down {
            self.ui.on_pointer_down(size, &self.model)
        } else {
            self.ui.pointer_up()
        };
        self.handle(response);
    }
    pub(crate) fn scroll(&mut self, lines: f32, size: [u32; 2]) {
        self.ui.on_scroll(lines, size, &self.model);
    }
    pub(crate) fn tick(&mut self, dt: f64, size: [u32; 2]) {
        let response = self.ui.tick(dt, size, &self.model);
        self.handle(response);
    }
    pub(crate) fn draw(&mut self, hud: &mut render::hud::HudDrawList) {
        self.ui.draw(hud, &self.model);
    }
    fn refresh(&mut self) {
        let controls = &mut self.model.controls;
        controls.clear();
        for (i, (spec, &value)) in self.specs.iter().zip(&self.values).enumerate() {
            let choices = self.choices.get(&i);
            let label = if (value - spec.default).abs() > 1e-8 {
                let original = match choices {
                    Some(labels) => labels[spec.default as usize].clone(),
                    None => format!("{:.2}", spec.default),
                };
                format!("* {} (was {})", spec.label, original)
            } else {
                spec.label.clone()
            };
            controls.push(DebugControl {
                id: FIRST + i as u32,
                label,
                menu: None,
                enabled: true,
                advanced: false,
                value: match choices {
                    Some(labels) => DebugValue::Choice {
                        index: value as usize,
                        labels: labels.clone(),
                    },
                    None => DebugValue::Number {
                        value,
                        min: spec.min,
                        max: spec.max,
                        step: spec.step,
                        decimals: 2,
                        unit: String::new(),
                    },
                },
                help: "Adjust live. Changed values show their original setting.".into(),
            });
        }
        if let Some(label) = &self.action_label {
            controls.push(DebugControl {
                id: ACTION,
                menu: None,
                enabled: true,
                advanced: false,
                value: DebugValue::Button,
                label: label.clone(),
                help: String::new(),
            });
        }
        controls.push(DebugControl {
            id: SAVE,
            menu: None,
            enabled: true,
            advanced: false,
            value: DebugValue::Button,
            label: if self.notice.is_empty() {
                "Save changes for LLM".into()
            } else {
                self.notice.clone()
            },
            help: "Save the changes to build/editor-changes and copy the JSON to the clipboard."
                .into(),
        });
        self.model.status = Some("A star marks a change from the default.".into());
    }
    pub fn apply(&mut self, action: DebugAction) {
        match action {
            DebugAction::SetNumber { id, value } if id >= FIRST && value.is_finite() => {
                let i = (id - FIRST) as usize;
                if let Some(spec) = self.specs.get(i) {
                    let value = if self.choices.contains_key(&i) { value.round() } else { value };
                    self.values[i] = value.clamp(spec.min, spec.max);
                    self.notice.clear();
                }
            }
            DebugAction::SetChoice { id, index } if id >= FIRST => {
                let i = (id - FIRST) as usize;
                if self.choices.get(&i).is_some_and(|labels| index < labels.len()) {
                    self.values[i] = index as f64;
                    self.notice.clear();
                }
            }
            DebugAction::ResetDefaults => {
                for (v, spec) in self.values.iter_mut().zip(&self.specs) {
                    *v = spec.default;
                }
                self.notice.clear();
            }
            DebugAction::Activate { id: ACTION } if self.action_label.is_some() => {
                self.action_pending = true;
                return;
            }
            DebugAction::Activate { id: SAVE } => {
                self.notice = match self.save() {
                    Ok(true) => "Saved and copied · save again".into(),
                    Ok(false) => "Saved to build/editor-changes".into(),
                    Err(e) => {
                        eprintln!("editor handoff: {e}");
                        "Save failed · retry".into()
                    }
                };
            }
            _ => return,
        }
        self.refresh();
    }
    /// Read-only schema and current values in editor order.
    pub fn snapshot(&self) -> serde_json::Value {
        let controls: Vec<_> = self.specs.iter().zip(&self.values).enumerate().map(|(i, (spec, value))| {
            let mut control = json!({
                "label": spec.label, "value": value, "default": spec.default,
                "min": spec.min, "max": spec.max, "step": spec.step,
            });
            if let Some(labels) = self.choices.get(&i) {
                control["choices"] = json!(labels);
            }
            control
        }).collect();
        json!({"game": self.game, "title": self.title, "controls": controls})
    }

    /// MCP input schema. Use the editor index because labels can repeat.
    pub fn inspection_schema(&self) -> serde_json::Value {
        let options: Vec<_> = self.specs.iter().enumerate()
            .map(|(index, spec)| json!({"const": index, "title": spec.label}))
            .collect();
        let properties = if options.is_empty() { json!({}) } else {
            json!({"index": {"type": "integer", "oneOf": options}})
        };
        json!({"type": "object", "properties": properties, "additionalProperties": false})
    }

    pub fn inspect(&self, args: &serde_json::Value) -> Result<serde_json::Value, String> {
        let fields = args.as_object().ok_or("expected an object")?;
        if fields.is_empty() { return Ok(self.snapshot()); }
        if fields.len() != 1 { return Err("only index is supported".into()); }
        let index = args["index"].as_u64().and_then(|i| usize::try_from(i).ok())
            .filter(|&i| i < self.specs.len()).ok_or("invalid scene control index")?;
        Ok(self.snapshot()["controls"][index].take())
    }

    fn report(&self) -> serde_json::Value {
        let changes: Vec<_> = self
            .specs
            .iter()
            .zip(&self.values)
            .filter(|(s, v)| (s.default - **v).abs() > 1e-8)
            .map(|(s, v)| json!({"parameter":s.label,"before":s.default,"after":v}))
            .collect();
        json!({"game":self.game,"scene_editor":self.title,"changes":changes})
    }
    fn save(&self) -> std::io::Result<bool> {
        let dir = std::path::Path::new("build/editor-changes");
        std::fs::create_dir_all(dir)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = dir.join(format!("{}-{stamp}-{}.json", self.game, std::process::id()));
        let text = serde_json::to_string_pretty(&self.report())?;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        f.write_all(text.as_bytes())?;
        f.flush()?;
        println!("Editor changes saved to {}", path.display());
        Ok(crate::clipboard::set(&text))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scene_controls_have_an_independent_window_and_keyboard_state() {
        use render::hud::HudDrawList;
        let size = [1280, 720];
        let mut hud = HudDrawList::new(size);
        let mut graphics = DebugUi::default();
        graphics.open = true;
        graphics.draw(&mut hud, &DebugModel::default());
        let mut scene = SceneTuning::new(
            "racer",
            "Handling",
            &[SceneControl {
                label: "Steering",
                default: 1.,
                min: 0.,
                max: 2.,
                step: 0.1,
            }],
        );
        assert!(hud.text.iter().all(|t| !t.text.contains("Steering")));
        scene.set_visible(true);
        scene.draw(&mut hud);
        let titles: Vec<_> = hud
            .text
            .iter()
            .filter(|t| t.text.contains("F1 Dev Mode"))
            .collect();
        assert_eq!(titles.len(), 2);
        assert!(titles[0].text.contains("F2   Graphics"));
        assert!(titles[1].text.contains("F12   Handling"));
        assert!(titles[1].position[0] < titles[0].position[0]);
        let ids: std::collections::HashSet<_> = hud.text.iter().map(|t| t.id).collect();
        assert_eq!(ids.len(), hud.text.len());
        scene.key(DebugKey::Right, size);
        assert_eq!(scene.value(0), 1.1);
        scene.key(DebugKey::Close, size);
        assert!(!scene.ui.open && graphics.open);
    }

    #[test]
    fn scene_action_is_consumed_once_and_leaves_settings_unchanged() {
        let mut t = SceneTuning::new(
            "example",
            "Camera",
            &[SceneControl {
                label: "Speed",
                default: 1.,
                min: 0.,
                max: 2.,
                step: 0.1,
            }],
        );
        let before = t.snapshot();
        t.apply(DebugAction::Activate { id: ACTION });
        assert!(!t.take_action());
        t.set_action("Home");
        assert_eq!(t.model.controls[1].label, "Home");
        assert_eq!(t.model.controls[2].id, SAVE);
        t.set_visible(true);
        t.key(DebugKey::Down, [1280, 720]);
        t.key(DebugKey::Enter, [1280, 720]);
        assert!(t.take_action());
        assert!(!t.take_action());
        assert_eq!(t.snapshot(), before);
        assert_eq!(t.report()["changes"], json!([]));
    }

    #[test]
    fn named_choices_wrap_and_keep_numeric_indices() {
        let mut t = SceneTuning::new(
            "example",
            "Trees",
            &[SceneControl {
                label: "Species",
                default: 0.,
                min: 0.,
                max: 2.,
                step: 1.,
            }],
        );
        t.set_choices(0, &["Oak", "Birch", "Pine"]);
        t.set_visible(true);
        t.key(DebugKey::Left, [1280, 720]);
        assert_eq!(t.value(0), 2.);
        assert_eq!(t.model.controls[0].label, "* Species (was Oak)");
        let control = t.inspect(&json!({"index": 0})).unwrap();
        assert_eq!(control["choices"], json!(["Oak", "Birch", "Pine"]));
        assert_eq!(control["value"], 2.);
        t.set_value(0, 0.6);
        t.apply(DebugAction::SetChoice { id: FIRST, index: 3 });
        assert_eq!(t.value(0), 1.);
        t.apply(DebugAction::ResetDefaults);
        assert_eq!(t.model.controls[0].label, "Species");
        assert!(matches!(t.model.controls[0].value, DebugValue::Choice { index: 0, .. }));
    }

    #[test]
    fn replacing_controls_removes_choices_at_reused_indices() {
        let spec = || SceneControl {
            label: "Mode".to_owned(),
            default: 0.,
            min: 0.,
            max: 1.,
            step: 1.,
        };
        let mut t = SceneTuning::from_controls("example", "Effects", vec![spec()]);
        t.set_choices(0, &["Off", "On"]);
        t.replace_controls(vec![spec()], vec![1.]);
        t.set_value(0, 0.3);
        t.apply(DebugAction::SetChoice { id: FIRST, index: 0 });
        assert_eq!(t.value(0), 0.3);
        assert!(t.snapshot()["controls"][0].get("choices").is_none());
        assert!(matches!(t.model.controls[0].value, DebugValue::Number { .. }));
    }

    #[test]
    fn live_edit_marks_reports_and_reverts() {
        let mut t = SceneTuning::new(
            "example",
            "Effects",
            &[SceneControl {
                label: "Glow",
                default: 1.,
                min: 0.,
                max: 2.,
                step: 0.1,
            }],
        );
        t.apply(DebugAction::SetNumber {
            id: FIRST,
            value: 1.5,
        });
        assert_eq!(t.snapshot()["controls"][0], json!({
            "label": "Glow", "value": 1.5, "default": 1., "min": 0., "max": 2., "step": 0.1
        }));
        assert_eq!(t.inspection_schema()["properties"]["index"]["oneOf"][0],
            json!({"const": 0, "title": "Glow"}));
        assert_eq!(t.inspect(&json!({})).unwrap(), t.snapshot());
        assert_eq!(t.inspect(&json!({"index": 0})).unwrap()["value"], 1.5);
        for bad in [json!({"index": 1}), json!({"index": -1}), json!({"value": 2})] {
            assert!(t.inspect(&bad).is_err());
        }
        assert!(t.model.controls[0].label.starts_with("* Glow"));
        assert_eq!(
            t.report()["changes"][0],
            json!({"parameter":"Glow","before":1.,"after":1.5})
        );
        t.apply(DebugAction::SetNumber {
            id: FIRST,
            value: 1.,
        });
        assert_eq!(t.model.controls[0].label, "Glow");
        assert_eq!(t.report()["changes"], json!([]));
    }
}
