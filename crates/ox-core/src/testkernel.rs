//! A stand-in Jupyter kernel that speaks ipywidgets, for tests without Python (`ox test-kernel
//! --widgets`, and the core's own tests). It knows three programs:
//!
//! - `widgets` shows a slider and an Output widget. Moving the slider prints `n = <value>` into
//!   the Output widget, as `interact` would: the kernel sets the Output's `msg_id` to the
//!   slider's message, prints, and sets it back.
//! - `html` shows an HTML widget whose value has a script and an event handler in it.
//! - `anywidget` shows an anywidget: a button counting its clicks (`count`), its code in `_esm`.
//!
//! Updates are echoed as ipywidgets 8 echoes them, and the widget control comm answers
//! `request_states`. Any other code is printed back, as jupyter-zmq-client's test kernel does.

use jupyter_protocol::{
    CodeMirrorMode, CommId, CommMsg, CommOpen, ConnectionInfo, DisplayData, ExecuteInput,
    ExecuteReply, ExecutionCount, InterruptReply, IoPubWelcome, JupyterMessage,
    JupyterMessageContent, KernelInfoReply, LanguageInfo, Media, MediaType, ReplyStatus,
    ShutdownReply, Status, StreamContent,
};
use jupyter_zmq_client as jz;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const VERSION: &str = "2.1.0";

/// The anywidget's code: a button that counts its clicks.
const COUNTER: &str = "export default { render({ model, el }) { const b = document.createElement('button'); b.className = 'counter'; const show = () => (b.textContent = `count ${model.get('count')}`); b.onclick = () => { model.set('count', model.get('count') + 1); model.save_changes(); }; model.on('change:count', show); show(); el.append(b); } };";

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

fn kernel_info() -> KernelInfoReply {
    KernelInfoReply {
        status: ReplyStatus::Ok,
        protocol_version: "5.3".into(),
        implementation: "ox-widgets".into(),
        implementation_version: "1".into(),
        language_info: LanguageInfo {
            name: "python".into(),
            version: "3".into(),
            mimetype: Some("text/x-python".into()),
            file_extension: Some(".py".into()),
            pygments_lexer: None,
            codemirror_mode: Some(CodeMirrorMode::Simple("python".into())),
            nbconvert_exporter: None,
        },
        banner: "Ox's stand-in widget kernel".into(),
        help_links: vec![],
        debugger: false,
        error: None,
    }
}

struct Kernel {
    count: usize,
    /// Widget models by ID: (model name, module, state).
    models: BTreeMap<String, (String, String, Map<String, Value>)>,
    /// The page's widget control comm.
    control: Option<String>,
    shown: usize,
}

impl Kernel {
    /// Open a model as ipywidgets 8 does: with its view's class and the attributes every
    /// widget has (layouts and styles have views in the base module; DOM widgets have classes,
    /// a tooltip and `tabbable`).
    fn comm_open(
        &mut self,
        id: &str,
        name: &str,
        module: &str,
        state: Value,
        parent: &JupyterMessage,
    ) -> JupyterMessage {
        let mut state = obj(state);
        let version = |m: &str| match m {
            "@jupyter-widgets/output" => "1.0.0",
            "anywidget" => "~0.9.*",
            _ => "2.0.0",
        };
        let (view, view_module) = match name {
            "LayoutModel" => ("LayoutView".to_string(), "@jupyter-widgets/base"),
            n if n.ends_with("StyleModel") => ("StyleView".to_string(), "@jupyter-widgets/base"),
            n => (n.replace("Model", "View"), module),
        };
        let dom = !(name == "LayoutModel" || name.ends_with("StyleModel"));
        for (k, v) in [
            ("_model_name", json!(name)),
            ("_model_module", json!(module)),
            ("_model_module_version", json!(version(module))),
            ("_view_name", json!(view)),
            ("_view_module", json!(view_module)),
            ("_view_module_version", json!(version(view_module))),
            ("_view_count", Value::Null),
        ] {
            state.insert(k.into(), v);
        }
        if dom {
            for (k, v) in [
                ("_dom_classes", json!([])),
                ("tabbable", Value::Null),
                ("tooltip", Value::Null),
            ] {
                state.entry(k).or_insert(v);
            }
        }
        self.models
            .insert(id.into(), (name.into(), module.into(), state.clone()));
        let mut m: JupyterMessage = CommOpen {
            comm_id: CommId(id.into()),
            target_name: crate::widgets::TARGET.into(),
            data: obj(json!({ "state": state, "buffer_paths": [] })),
            target_module: None,
        }
        .as_child_of(parent);
        m.metadata = json!({ "version": VERSION });
        m
    }

    fn comm_msg(id: &str, data: Value, parent: &JupyterMessage) -> JupyterMessage {
        let mut m = CommMsg {
            comm_id: CommId(id.into()),
            data: obj(data),
        }
        .as_child_of(parent);
        m.metadata = json!({ "version": VERSION });
        m
    }

    fn view(id: &str, text: &str, parent: &JupyterMessage) -> JupyterMessage {
        DisplayData::new(Media::new(vec![
            MediaType::Other((
                crate::widgets::VIEW_MIME.into(),
                json!({ "model_id": id, "version_major": 2, "version_minor": 0 }),
            )),
            MediaType::Plain(text.into()),
        ]))
        .as_child_of(parent)
    }

    /// What a shell message makes the kernel send: on iopub, then on shell.
    fn handle(&mut self, msg: &JupyterMessage) -> (Vec<JupyterMessage>, Vec<JupyterMessage>) {
        let mut iopub = vec![];
        let mut shell = vec![];
        match &msg.content {
            JupyterMessageContent::KernelInfoRequest(_) => {
                shell.push(kernel_info().as_child_of(msg))
            }
            JupyterMessageContent::ExecuteRequest(req) => {
                self.count += 1;
                let count = ExecutionCount(self.count);
                iopub.push(
                    ExecuteInput {
                        code: req.code.clone(),
                        execution_count: count,
                    }
                    .as_child_of(msg),
                );
                if req.code.trim() == "widgets" {
                    self.shown += 1;
                    let n = self.shown;
                    let (lay, sty, sl, lay2, out) = (
                        format!("lay{n}"),
                        format!("sty{n}"),
                        format!("slider{n}"),
                        format!("outlay{n}"),
                        format!("out{n}"),
                    );
                    iopub.push(self.comm_open(
                        &lay,
                        "LayoutModel",
                        "@jupyter-widgets/base",
                        json!({}),
                        msg,
                    ));
                    iopub.push(self.comm_open(
                        &sty,
                        "SliderStyleModel",
                        "@jupyter-widgets/controls",
                        json!({ "description_width": "", "handle_color": null }),
                        msg,
                    ));
                    iopub.push(self.comm_open(&sl, "IntSliderModel", "@jupyter-widgets/controls", json!({
                        "value": 3, "min": 0, "max": 10, "step": 1, "description": "n", "description_allow_html": false,
                        "orientation": "horizontal", "readout": true, "readout_format": "d",
                        "continuous_update": true, "disabled": false, "behavior": "drag-tap",
                        "layout": format!("IPY_MODEL_{lay}"), "style": format!("IPY_MODEL_{sty}"),
                    }), msg));
                    iopub.push(self.comm_open(
                        &lay2,
                        "LayoutModel",
                        "@jupyter-widgets/base",
                        json!({}),
                        msg,
                    ));
                    iopub.push(self.comm_open(
                        &out,
                        "OutputModel",
                        "@jupyter-widgets/output",
                        json!({
                            "msg_id": "", "outputs": [], "layout": format!("IPY_MODEL_{lay2}"),
                        }),
                        msg,
                    ));
                    iopub.push(Self::view(
                        &sl,
                        "IntSlider(value=3, description='n', max=10)",
                        msg,
                    ));
                    iopub.push(Self::view(&out, "Output()", msg));
                } else if req.code.trim() == "html" {
                    self.shown += 1;
                    let n = self.shown;
                    let (lay, sty, h) =
                        (format!("hlay{n}"), format!("hsty{n}"), format!("html{n}"));
                    iopub.push(self.comm_open(
                        &lay,
                        "LayoutModel",
                        "@jupyter-widgets/base",
                        json!({}),
                        msg,
                    ));
                    iopub.push(self.comm_open(&sty, "HTMLStyleModel", "@jupyter-widgets/controls", json!({ "background": null, "description_width": "", "font_size": null, "text_color": null }), msg));
                    iopub.push(self.comm_open(&h, "HTMLModel", "@jupyter-widgets/controls", json!({
                        "value": "<b>bold</b><img src=\"x\" onerror=\"window.__oxPwned=1\"><script>window.__oxPwned=2</script><a href=\"javascript:window.__oxPwned=3\">link</a>",
                        "description": "", "description_allow_html": false, "placeholder": "\u{200b}",
                        "layout": format!("IPY_MODEL_{lay}"), "style": format!("IPY_MODEL_{sty}"),
                    }), msg));
                    iopub.push(Self::view(&h, "HTML(value='<b>bold</b>…')", msg));
                } else if req.code.trim() == "anywidget" {
                    self.shown += 1;
                    let a = format!("any{}", self.shown);
                    iopub.push(self.comm_open(
                        &a,
                        "AnyModel",
                        "anywidget",
                        json!({ "_esm": COUNTER, "_css": "", "count": 1 }),
                        msg,
                    ));
                    iopub.push(Self::view(&a, "Counter()", msg));
                } else {
                    iopub.push(StreamContent::stdout(&req.code).as_child_of(msg));
                }
                shell.push(
                    ExecuteReply {
                        status: ReplyStatus::Ok,
                        execution_count: count,
                        payload: vec![],
                        user_expressions: None,
                        error: None,
                    }
                    .as_child_of(msg),
                );
            }
            JupyterMessageContent::CommOpen(c) => {
                if c.target_name == "jupyter.widget.control" {
                    self.control = Some(c.comm_id.0.clone());
                }
            }
            JupyterMessageContent::CommMsg(c) => {
                let id = c.comm_id.0.as_str();
                let method = c.data.get("method").and_then(Value::as_str).unwrap_or("");
                if Some(id) == self.control.as_deref() && method == "request_states" {
                    let states: Map<String, Value> = self
                        .models
                        .iter()
                        .map(|(id, (name, module, state))| {
                            let v = state
                                .get("_model_module_version")
                                .cloned()
                                .unwrap_or(json!(""));
                            (
                                id.clone(),
                                json!({ "model_name": name, "model_module": module,
                                                  "model_module_version": v, "state": state }),
                            )
                        })
                        .collect();
                    iopub.push(Self::comm_msg(
                        id,
                        json!({ "method": "update_states", "states": states, "buffer_paths": [] }),
                        msg,
                    ));
                } else if method == "update"
                    && let Some(Value::Object(st)) = c.data.get("state")
                    && let Some((name, _, state)) = self.models.get_mut(id)
                {
                    for (k, v) in st {
                        state.insert(k.clone(), v.clone());
                    }
                    iopub.push(Self::comm_msg(
                        id,
                        json!({ "method": "echo_update", "state": st, "buffer_paths": [] }),
                        msg,
                    ));
                    // The slider drives the Output widget beside it, as `interact` does.
                    if name == "IntSliderModel"
                        && let Some(value) = st.get("value")
                    {
                        let out = id.replace("slider", "out");
                        let mid = msg.header.msg_id.clone();
                        iopub.push(Self::comm_msg(&out, json!({ "method": "update", "state": { "msg_id": mid }, "buffer_paths": [] }), msg));
                        iopub.push(
                            StreamContent::stdout(&format!("n = {value}\n")).as_child_of(msg),
                        );
                        iopub.push(Self::comm_msg(&out, json!({ "method": "update", "state": { "msg_id": "" }, "buffer_paths": [] }), msg));
                    }
                }
            }
            JupyterMessageContent::CommClose(c) => {
                self.models.remove(&c.comm_id.0);
            }
            _ => {}
        }
        (iopub, shell)
    }
}

/// Run the kernel with the connection file `conn` until it is told to shut down.
pub fn run(conn: &std::path::Path) -> Result<(), String> {
    let text = std::fs::read_to_string(conn).map_err(|e| e.to_string())?;
    let info: ConnectionInfo = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(serve(info)).map_err(|e| e.to_string())
}

async fn serve(info: ConnectionInfo) -> jz::Result<()> {
    let session = uuid::Uuid::new_v4().to_string();
    let mut heartbeat = jz::create_kernel_heartbeat_connection(&info).await?;
    let (mut shell_w, mut shell_r) = jz::create_kernel_shell_connection(&info, &session)
        .await?
        .split();
    let mut control = jz::create_kernel_control_connection(&info, &session).await?;
    let _stdin = jz::create_kernel_stdin_connection(&info, &session).await?;
    let mut iopub = jz::create_kernel_iopub_xpub_connection(&info, &session).await?;
    tokio::spawn(async move { while heartbeat.single_heartbeat().await.is_ok() {} });
    let mut k = Kernel {
        count: 0,
        models: BTreeMap::new(),
        control: None,
        shown: 0,
    };
    loop {
        tokio::select! {
            m = shell_r.read() => {
                let m = m?;
                iopub.send(Status::busy().as_child_of(&m)).await?;
                let (pub_msgs, replies) = k.handle(&m);
                for x in pub_msgs { iopub.send(x).await?; }
                for x in replies { shell_w.send(x).await?; }
                iopub.send(Status::idle().as_child_of(&m)).await?;
            }
            m = control.read() => {
                let m = m?;
                match &m.content {
                    JupyterMessageContent::KernelInfoRequest(_) => control.send(kernel_info().as_child_of(&m)).await?,
                    JupyterMessageContent::InterruptRequest(_) => control.send(InterruptReply::new().as_child_of(&m)).await?,
                    JupyterMessageContent::ShutdownRequest(r) => {
                        let reply = ShutdownReply { restart: r.restart, status: ReplyStatus::Ok, error: None };
                        control.send(reply.as_child_of(&m)).await?;
                        return Ok(());
                    }
                    _ => {}
                }
            }
            s = iopub.recv_subscription() => {
                if let Ok(jz::SubscriptionEvent::Subscribe(topic)) = s {
                    iopub.send(IoPubWelcome::new(topic).into()).await?;
                }
            }
        }
    }
}
