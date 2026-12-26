// A tab that shows one task at a time. It shows a view with a command, settings, a status item,
// how to change tasks, and how to keep something.

const day = (offset = 0) => {
  const d = new Date();
  d.setDate(d.getDate() + offset);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
};

/** @param {import("../../../standard/plugin/ox-plugin").Ox} ox */
export default function activate(ox) {
  const doneToday = () => {
    const kept = ox.storage.get("done");
    return kept?.day === day() ? kept.count : 0;
  };

  ox.registerView("task-focus", (el) => {
    el.classList.add("task-focus");
    let skipped = 0;
    let stopped = false;
    let latest = 0;

    const button = (label, run) => {
      const b = document.createElement("button");
      b.className = "btn";
      b.textContent = label;
      b.addEventListener("click", async () => {
        try {
          await run();
        } catch (e) {
          ox.ui.notice(String(e.message ?? e), "error");
        }
        await show();
      });
      return b;
    };

    async function show() {
      const mine = ++latest;
      let tasks;
      try {
        tasks = await ox.tasks.query(ox.settings().query);
      } catch (e) {
        el.textContent = `The query in the options does not work: ${e.message}`;
        return;
      }
      // A newer call, or the tab closed, while the tasks were read.
      if (stopped || mine !== latest) return;
      const what = document.createElement("div");
      what.className = "task-focus-task";
      if (!tasks.length) {
        what.textContent = "Nothing left to do";
        el.replaceChildren(what);
        return;
      }
      const task = tasks[skipped % tasks.length];
      what.textContent = task.description;
      const from = document.createElement("a");
      from.className = "task-focus-from";
      from.textContent = [task.path, task.due && `due ${task.due}`].filter(Boolean).join(" · ");
      from.addEventListener("click", () => ox.ui.open(task.path, { where: "tab", line: task.line }));
      const buttons = document.createElement("div");
      buttons.className = "task-focus-buttons";
      buttons.append(
        button("Done", async () => {
          await ox.tasks.toggle(task);
          await ox.storage.set("done", { day: day(), count: doneToday() + 1 });
        }),
        button("Tomorrow", () => ox.tasks.setDate(task, "due", day(1))),
        button("Next", () => void skipped++),
      );
      el.replaceChildren(what, from, buttons);
    }

    void show();
    const stops = [ox.notes.onChange(() => void show()), ox.onSettingsChange(() => void show())];
    return () => {
      stopped = true;
      for (const stop of stops) stop();
    };
  });

  ox.registerCommand("task-focus:open", () => ox.ui.openView("task-focus"));

  ox.registerStatusItem("done", {
    render: () => (ox.settings().show_count && doneToday() ? { text: `${doneToday()} done today`, title: "Completed in Task focus" } : null),
    onClick: () => ox.ui.openView("task-focus"),
  });
}
