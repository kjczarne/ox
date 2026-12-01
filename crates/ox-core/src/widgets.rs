//! ipywidgets: the state of a kernel's widgets, kept from the comm messages the core relays
//! between the kernel and the editor (kernel.rs). It is saved in the notebook as JupyterLab
//! saves it (`metadata.widgets`), so widgets show when no kernel runs. Output widgets capture
//! the outputs of the code run inside them here, as JupyterLab's page does: the core sees every
//! message first, so the outputs never reach the cell.

use base64::Engine;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// The saved state's MIME type, the key under `metadata.widgets`.
pub const STATE_MIME: &str = "application/vnd.jupyter.widget-state+json";
/// An output that shows a widget.
pub const VIEW_MIME: &str = "application/vnd.jupyter.widget-view+json";
/// The comm target of widget models.
pub const TARGET: &str = "jupyter.widget";

/// One widget model: its class, its state, and the binary parts of its state by path.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub name: String,
    pub module: String,
    pub version: String,
    pub state: Map<String, Value>,
    pub buffers: Vec<(Vec<Value>, Vec<u8>)>,
}

impl Model {
    fn is_output(&self) -> bool {
        self.name == "OutputModel" && self.module == "@jupyter-widgets/output"
    }

    /// Apply a state update (`state` and `buffer_paths` of a comm message, with its buffers).
    fn apply(&mut self, state: &Map<String, Value>, paths: &[Vec<Value>], buffers: &[Vec<u8>]) {
        for (k, v) in state {
            // A key set again replaces the binary parts it had.
            self.buffers
                .retain(|(p, _)| p.first().and_then(Value::as_str) != Some(k.as_str()));
            self.state.insert(k.clone(), v.clone());
        }
        for (p, b) in paths.iter().zip(buffers) {
            if let Some(Value::String(k)) = p.first()
                && p.len() == 1
            {
                self.state.remove(k);
            }
            match self.buffers.iter_mut().find(|(q, _)| q == p) {
                Some(slot) => slot.1 = b.clone(),
                None => self.buffers.push((p.clone(), b.clone())),
            }
        }
    }
}

/// What the code inside an Output widget printed or showed.
#[derive(Debug)]
pub enum Captured {
    Stream {
        name: String,
        text: String,
    },
    /// An nbformat output (display data, a result, an error).
    Output(Value),
    Clear {
        wait: bool,
    },
}

/// A kernel's widgets.
#[derive(Default, Debug)]
pub struct Widgets {
    models: HashMap<String, Model>,
    /// Output widgets capturing: the message whose outputs they take → the widget.
    captures: HashMap<String, String>,
    /// Output widgets whose captured outputs are not yet sent.
    dirty: HashSet<String>,
    /// Output widgets cleared with `wait=True`: cleared when the next output comes.
    clear_wait: HashSet<String>,
}

/// A comm message's `buffer_paths`.
fn buffer_paths(data: &Map<String, Value>) -> Vec<Vec<Value>> {
    data.get("buffer_paths")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|p| p.as_array().cloned()).collect())
        .unwrap_or_default()
}

impl Widgets {
    pub fn len(&self) -> usize {
        self.models.len()
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&Model> {
        self.models.get(id)
    }

    /// A widget model opened (by the kernel, or by the page).
    pub fn open(&mut self, comm_id: &str, data: &Map<String, Value>, buffers: &[Vec<u8>]) {
        let state = data
            .get("state")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let s = |k: &str| {
            state
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let mut m = Model {
            name: s("_model_name"),
            module: s("_model_module"),
            version: s("_model_module_version"),
            state: Map::new(),
            buffers: vec![],
        };
        m.apply(&state, &buffer_paths(data), buffers);
        self.models.insert(comm_id.to_string(), m);
        self.track_capture(comm_id);
    }

    /// A comm message for a widget. `from_kernel`: sent by the kernel (else by the page).
    /// Returns the message's data as it should reach the page: an Output widget's outputs
    /// echoed back by the kernel are left out, since the core captured them and sends its own.
    pub fn message(
        &mut self,
        comm_id: &str,
        data: &Map<String, Value>,
        buffers: &[Vec<u8>],
        from_kernel: bool,
    ) -> Option<Map<String, Value>> {
        let method = data.get("method").and_then(Value::as_str).unwrap_or("");
        let Some(m) = self.models.get_mut(comm_id) else {
            return Some(data.clone());
        };
        if method != "update" && method != "echo_update" {
            return Some(data.clone());
        }
        let mut data = data.clone();
        if from_kernel
            && method == "echo_update"
            && m.is_output()
            && let Some(Value::Object(st)) = data.get_mut("state")
        {
            st.remove("outputs");
            st.remove("msg_id");
        }
        let state = data
            .get("state")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        m.apply(&state, &buffer_paths(&data), buffers);
        if state.contains_key("msg_id") {
            self.track_capture(comm_id);
        }
        if state.contains_key("outputs") {
            self.clear_wait.remove(comm_id);
        }
        let empty = data
            .get("state")
            .and_then(Value::as_object)
            .is_some_and(|s| s.is_empty())
            && buffers.is_empty();
        (!empty || method == "update").then_some(data)
    }

    pub fn close(&mut self, comm_id: &str) {
        self.models.remove(comm_id);
        self.captures.retain(|_, c| c != comm_id);
        self.dirty.remove(comm_id);
        self.clear_wait.remove(comm_id);
    }

    /// An Output widget's `msg_id` changed: it captures that message's outputs, or stops.
    fn track_capture(&mut self, comm_id: &str) {
        let Some(m) = self.models.get(comm_id).filter(|m| m.is_output()) else {
            return;
        };
        let id = m
            .state
            .get("msg_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.captures.retain(|_, c| c != comm_id);
        if !id.is_empty() {
            self.captures.insert(id, comm_id.to_string());
        }
    }

    /// The Output widget taking the outputs of message `parent`, if one does.
    pub fn capturing(&self, parent: &str) -> Option<String> {
        self.captures.get(parent).cloned()
    }

    /// Add what the code inside an Output widget printed or showed to its outputs.
    pub fn capture(&mut self, comm_id: &str, c: Captured) {
        let Some(m) = self.models.get_mut(comm_id) else {
            return;
        };
        let outs = m
            .state
            .entry("outputs")
            .or_insert_with(|| Value::Array(vec![]));
        if !outs.is_array() {
            *outs = Value::Array(vec![]);
        }
        let Value::Array(outs) = outs else { return };
        if let Captured::Clear { wait } = c {
            if wait {
                self.clear_wait.insert(comm_id.to_string());
            } else {
                outs.clear();
                self.clear_wait.remove(comm_id);
                self.dirty.insert(comm_id.to_string());
            }
            return;
        }
        if self.clear_wait.remove(comm_id) {
            outs.clear();
        }
        match c {
            Captured::Stream { name, text } => {
                let last = outs.last_mut().filter(|o| {
                    o.get("output_type").and_then(Value::as_str) == Some("stream")
                        && o.get("name").and_then(Value::as_str) == Some(name.as_str())
                });
                match last.and_then(|o| o.get_mut("text")) {
                    Some(Value::String(t)) => crate::kernel::append_stream(t, &text),
                    _ => {
                        let mut t = String::new();
                        crate::kernel::append_stream(&mut t, &text);
                        outs.push(json!({ "output_type": "stream", "name": name, "text": t }));
                    }
                }
            }
            Captured::Output(o) => outs.push(o),
            Captured::Clear { .. } => {}
        }
        self.dirty.insert(comm_id.to_string());
    }

    /// Output widgets whose captured outputs changed since this was last called, with their
    /// outputs, to send to the kernel and the page.
    pub fn take_dirty(&mut self) -> Vec<(String, Value)> {
        let mut out: Vec<(String, Value)> = self
            .dirty
            .drain()
            .filter_map(|id| {
                let outs = self.models.get(&id)?.state.get("outputs")?.clone();
                Some((id, outs))
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// The widget state to save in a notebook whose outputs show the widgets `roots`: those
    /// widgets and every model they refer to (layouts, styles, children, widgets shown inside
    /// Output widgets), plus the links between them. Each comes from the live models, else
    /// from `old`, the state saved before (for outputs of an earlier kernel). anywidget code
    /// (`_esm`) is left out. None when there is nothing to save.
    pub fn saved(&self, roots: &[String], old: Option<&Value>) -> Option<Value> {
        let old = old.and_then(|o| o.get("state")).and_then(Value::as_object);
        let mut out = Map::new();
        let mut seen = HashSet::new();
        let mut todo: Vec<String> = roots.to_vec();
        while let Some(id) = todo.pop() {
            if !seen.insert(id.clone()) {
                continue;
            }
            let entry = match self.models.get(&id) {
                Some(m) => saved_model(m),
                None => match old.and_then(|o| o.get(&id)) {
                    Some(e) => e.clone(),
                    None => continue,
                },
            };
            let mut refs = vec![];
            if let Some(st) = entry.get("state") {
                model_refs(st, &mut refs);
            }
            todo.extend(refs);
            out.insert(id, entry);
        }
        // Links made in the page (`jslink`) refer to the widgets, not the other way round.
        for (id, m) in &self.models {
            if (m.name == "LinkModel" || m.name == "DirectionalLinkModel") && !out.contains_key(id)
            {
                let mut refs = vec![];
                model_refs(&Value::Object(m.state.clone()), &mut refs);
                if !refs.is_empty() && refs.iter().all(|r| out.contains_key(r)) {
                    out.insert(id.clone(), saved_model(m));
                }
            }
        }
        if out.is_empty() {
            return None;
        }
        Some(json!({ "state": out, "version_major": 2, "version_minor": 0 }))
    }
}

/// A model as JupyterLab saves it.
fn saved_model(m: &Model) -> Value {
    let mut state = m.state.clone();
    state.remove("_esm");
    let mut v = json!({
        "model_module": m.module, "model_module_version": m.version, "model_name": m.name,
        "state": state,
    });
    if !m.buffers.is_empty() {
        let b64 = base64::engine::general_purpose::STANDARD;
        v["buffers"] = m
            .buffers
            .iter()
            .map(|(p, b)| json!({ "data": b64.encode(b), "encoding": "base64", "path": p }))
            .collect();
    }
    v
}

/// The models a state refers to: `IPY_MODEL_<id>` references, and widgets shown in outputs
/// (an Output widget's).
pub fn model_refs(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => {
            if let Some(id) = s.strip_prefix("IPY_MODEL_") {
                out.push(id.to_string());
            }
        }
        Value::Array(a) => a.iter().for_each(|x| model_refs(x, out)),
        Value::Object(m) => {
            if let Some(id) = m
                .get(VIEW_MIME)
                .and_then(|v| v.get("model_id"))
                .and_then(Value::as_str)
            {
                out.push(id.to_string());
            }
            m.values().for_each(|x| model_refs(x, out));
        }
        _ => {}
    }
}

/// Binary buffers sent as base64 (in events and RPC calls).
pub fn encode_buffers(buffers: &[Vec<u8>]) -> Vec<String> {
    let b64 = base64::engine::general_purpose::STANDARD;
    buffers.iter().map(|b| b64.encode(b)).collect()
}

pub fn decode_buffers(v: Option<&Value>) -> Result<Vec<Vec<u8>>, String> {
    let b64 = base64::engine::general_purpose::STANDARD;
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|s| {
                    b64.decode(s.as_str().unwrap_or(""))
                        .map_err(|e| format!("a buffer is not base64: {e}"))
                })
                .collect()
        })
        .unwrap_or(Ok(vec![]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    fn slider(value: i64) -> Map<String, Value> {
        obj(json!({ "state": {
            "_model_name": "IntSliderModel", "_model_module": "@jupyter-widgets/controls",
            "_model_module_version": "2.0.0", "value": value,
            "layout": "IPY_MODEL_lay", "style": "IPY_MODEL_sty" }, "buffer_paths": [] }))
    }

    fn plain(name: &str) -> Map<String, Value> {
        obj(
            json!({ "state": { "_model_name": name, "_model_module": "@jupyter-widgets/base",
                               "_model_module_version": "2.0.0" } }),
        )
    }

    #[test]
    fn state_follows_updates_from_both_sides() {
        let mut w = Widgets::default();
        w.open("s", &slider(1), &[]);
        let up = obj(json!({ "method": "update", "state": { "value": 5 }, "buffer_paths": [] }));
        assert!(w.message("s", &up, &[], false).is_some());
        assert_eq!(w.get("s").unwrap().state["value"], 5);
        let echo = obj(json!({ "method": "echo_update", "state": { "value": 7 } }));
        w.message("s", &echo, &[], true);
        assert_eq!(w.get("s").unwrap().state["value"], 7);
        // Binary parts replace the keys they stand for, and are replaced in turn.
        let img = obj(json!({ "method": "update", "state": {}, "buffer_paths": [["value"]] }));
        w.message("s", &img, &[vec![1, 2, 3]], true);
        let m = w.get("s").unwrap();
        assert!(!m.state.contains_key("value"));
        assert_eq!(m.buffers, vec![(vec![json!("value")], vec![1, 2, 3])]);
        w.message("s", &up, &[], true);
        assert!(w.get("s").unwrap().buffers.is_empty());
        w.close("s");
        assert!(w.is_empty());
    }

    #[test]
    fn output_widgets_capture_what_runs_inside_them() {
        let mut w = Widgets::default();
        let out = obj(json!({ "state": { "_model_name": "OutputModel",
            "_model_module": "@jupyter-widgets/output", "_model_module_version": "1.0.0",
            "msg_id": "", "outputs": [] } }));
        w.open("o", &out, &[]);
        assert_eq!(w.capturing("m1"), None);
        // `with out:` sets the message being run; its outputs go to the widget.
        let set = |id: &str| obj(json!({ "method": "update", "state": { "msg_id": id } }));
        w.message("o", &set("m1"), &[], true);
        assert_eq!(w.capturing("m1").as_deref(), Some("o"));
        let stream = |t: &str| Captured::Stream {
            name: "stdout".into(),
            text: t.into(),
        };
        w.capture("o", stream("a\n"));
        w.capture("o", stream("b\n"));
        w.capture(
            "o",
            Captured::Output(json!({ "output_type": "display_data", "data": { "text/plain": "x" }, "metadata": {} })),
        );
        let d = w.take_dirty();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].1[0]["text"], "a\nb\n");
        assert_eq!(d[0].1[1]["output_type"], "display_data");
        assert!(w.take_dirty().is_empty());
        // The kernel echoes the outputs the core sent: the page does not get them back.
        let echo = obj(json!({ "method": "echo_update", "state": { "outputs": [] } }));
        assert_eq!(w.message("o", &echo, &[], true), None);
        assert_eq!(
            w.get("o").unwrap().state["outputs"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        // clear_output(wait=True) clears when the next output comes.
        w.capture("o", Captured::Clear { wait: true });
        assert!(w.take_dirty().is_empty());
        w.capture("o", stream("c"));
        assert_eq!(
            w.take_dirty()[0].1,
            json!([{ "output_type": "stream", "name": "stdout", "text": "c" }])
        );
        // Leaving `with out:` stops the capture.
        w.message("o", &set(""), &[], true);
        assert_eq!(w.capturing("m1"), None);
    }

    #[test]
    fn saved_state_has_what_the_outputs_show() {
        let mut w = Widgets::default();
        w.open("s", &slider(3), &[]);
        w.open("lay", &plain("LayoutModel"), &[]);
        w.open("sty", &plain("SliderStyleModel"), &[]);
        w.open("unshown", &slider(9), &[]);
        let link = obj(json!({ "state": { "_model_name": "LinkModel",
            "_model_module": "@jupyter-widgets/controls", "_model_module_version": "2.0.0",
            "source": ["IPY_MODEL_s", "value"], "target": ["IPY_MODEL_s", "max"] } }));
        w.open("link", &link, &[]);
        let any = obj(
            json!({ "state": { "_model_name": "AnyModel", "_model_module": "anywidget",
            "_model_module_version": "~0.9.*", "_esm": "export default {}", "count": 1 } }),
        );
        w.open("any", &any, &[]);
        let s = w.saved(&["s".into(), "any".into()], None).unwrap();
        let ids: HashSet<&str> = s["state"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(ids, HashSet::from(["s", "lay", "sty", "link", "any"]));
        assert_eq!(s["version_major"], 2);
        assert_eq!(s["state"]["s"]["model_name"], "IntSliderModel");
        assert_eq!(s["state"]["s"]["state"]["value"], 3);
        assert!(s["state"]["any"]["state"].get("_esm").is_none());
        // A widget of an earlier kernel keeps its saved state; one not shown is dropped.
        let w2 = Widgets::default();
        let again = w2.saved(&["s".into(), "gone".into()], Some(&s)).unwrap();
        assert_eq!(again["state"].as_object().unwrap().len(), 3);
        assert_eq!(w2.saved(&[], Some(&s)), None);
        // Binary parts are saved as base64, as JupyterLab saves them.
        let mut w3 = Widgets::default();
        let img = obj(json!({ "state": { "_model_name": "ImageModel",
            "_model_module": "@jupyter-widgets/controls", "_model_module_version": "2.0.0" },
            "buffer_paths": [["value"]] }));
        w3.open("i", &img, &[b"PNG".to_vec()]);
        let s3 = w3.saved(&["i".into()], None).unwrap();
        assert_eq!(
            s3["state"]["i"]["buffers"],
            json!([{ "data": "UE5H", "encoding": "base64", "path": ["value"] }])
        );
        assert_eq!(
            decode_buffers(Some(&json!(["UE5H"]))).unwrap(),
            vec![b"PNG".to_vec()]
        );
    }

    #[test]
    fn references_inside_outputs_count() {
        let mut refs = vec![];
        model_refs(
            &json!({ "children": ["IPY_MODEL_a", "IPY_MODEL_b"], "outputs": [
                { "output_type": "display_data", "data": { VIEW_MIME: { "model_id": "c", "version_major": 2 } } }
            ], "description": "IPY_MODEL is not a reference" }),
            &mut refs,
        );
        refs.sort();
        assert_eq!(refs, ["a", "b", "c"]);
    }
}
